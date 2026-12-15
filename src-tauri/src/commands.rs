use crate::db::Database;
use crate::engine::daily_review::{run_daily_pipeline, sentiment_score_and_label};
use crate::engine::factor::run_factor_screener;
use crate::engine::patterns::{backfill_all_returns, run_pattern_screener};
use crate::feed::MarketFeed;
use crate::io_excel::{
    export_legacy_8sheet_workbook, export_screener_excel, export_tdx_ebk,
    import_legacy_pattern_csv, import_legacy_workbook,
};
use crate::models::*;
use crate::paths::AppPaths;
use crate::tdx_local::{auto_detect_tdx_root, load_client_blocks, TdxLocal};
use crate::updater::{check_github_update, install_tauri_update};
use chrono::Local;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;
use tokio_util::sync::CancellationToken;

pub struct AppState {
    pub db: Arc<Database>,
    pub paths: Arc<AppPaths>,
    pub active_cancel: Mutex<Option<CancellationToken>>,
}

impl AppState {
    fn reset_cancel(&self) -> CancellationToken {
        let mut guard = self.active_cancel.lock().unwrap();
        if let Some(old) = guard.take() {
            old.cancel();
        }
        let tok = CancellationToken::new();
        *guard = Some(tok.clone());
        tok
    }

    fn clear_cancel(&self) {
        let mut guard = self.active_cancel.lock().unwrap();
        *guard = None;
    }
}

fn emit_progress(app: &AppHandle, task_id: &str, pct: f64, msg: &str, log_line: Option<&str>) {
    let _ = app.emit(
        "task:progress",
        TaskProgressEvent {
            task_id: task_id.to_string(),
            pct,
            message: msg.to_string(),
            log_line: log_line.map(|s| s.to_string()),
        },
    );
}

#[tauri::command]
pub fn get_app_settings(state: State<AppState>) -> Result<AppSettings, String> {
    state.db.get_settings(&state.paths).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_app_settings(
    app: AppHandle,
    state: State<AppState>,
    settings: AppSettings,
) -> Result<(), String> {
    state.db.save_settings(&settings).map_err(|e| e.to_string())?;
    // 同步开机自启状态（若受沙箱或开发模式影响不阻断设置保存）
    let autostart = app.autolaunch();
    if settings.auto_start {
        let _ = autostart.enable();
    } else {
        let _ = autostart.disable();
    }
    Ok(())
}

#[tauri::command]
pub fn detect_tdx_directory() -> String {
    auto_detect_tdx_root()
}

#[tauri::command]
pub fn list_client_blocks_cmd(client_config_dir: String) -> Vec<String> {
    let mut keys: Vec<String> = load_client_blocks(&client_config_dir, 800)
        .into_keys()
        .collect();
    keys.sort();
    keys
}

#[tauri::command]
pub fn list_strategy_profiles(
    state: State<AppState>,
    kind: Option<String>,
) -> Result<Vec<StrategyProfile>, String> {
    state
        .db
        .list_profiles(kind.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_strategy_profile(
    state: State<AppState>,
    name: String,
    kind: String,
    description: String,
    config_json: String,
) -> Result<(), String> {
    state
        .db
        .save_profile(&name, &kind, &description, &config_json)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_strategy_profile(state: State<AppState>, id: i64) -> Result<(), String> {
    state.db.delete_profile(id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_dashboard_overview(state: State<AppState>) -> Result<DashboardOverview, String> {
    state
        .db
        .get_dashboard_overview()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cancel_active_task(state: State<AppState>) -> bool {
    let guard = state.active_cancel.lock().unwrap();
    if let Some(ref tok) = *guard {
        tok.cancel();
        true
    } else {
        false
    }
}

#[tauri::command]
pub async fn run_screener_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    request: ScreenerRequest,
) -> Result<ScreenerRunResult, String> {
    let settings = state
        .db
        .get_settings(&state.paths)
        .map_err(|e| e.to_string())?;
    let feed = Arc::new(
        MarketFeed::new(&state.paths.cache_dir, &settings.http_proxy).map_err(|e| e.to_string())?,
    );
    let tdx = if request.kline_source != "net" {
        TdxLocal::new(&settings.tdx_root).map(Arc::new)
    } else {
        None
    };

    let cancel = state.reset_cancel();
    let app_clone = app.clone();
    let res = if request.mode == "pattern" {
        run_pattern_screener(
            feed,
            tdx,
            &request,
            &settings.client_config_dir,
            &cancel,
            move |p, m, l| emit_progress(&app_clone, "screener", p, m, l),
        )
        .await
    } else {
        run_factor_screener(
            feed,
            tdx,
            &request,
            &settings.client_config_dir,
            &cancel,
            move |p, m, l| emit_progress(&app_clone, "screener", p, m, l),
        )
        .await
    };
    state.clear_cancel();

    let mut out = res.map_err(|e| e.to_string())?;
    if request.save_run && !out.rows.is_empty() {
        let pjson = serde_json::to_string(&request).unwrap_or_else(|_| "{}".to_string());
        let rid = state
            .db
            .save_screener_run(&out, &pjson)
            .map_err(|e| e.to_string())?;
        out.run_id = Some(rid);
    }
    Ok(out)
}

#[tauri::command]
pub async fn run_daily_pipeline_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    run_mode: String,
    also_export_excel: bool,
) -> Result<String, String> {
    let settings = state
        .db
        .get_settings(&state.paths)
        .map_err(|e| e.to_string())?;
    let feed = Arc::new(
        MarketFeed::new(&state.paths.cache_dir, &settings.http_proxy).map_err(|e| e.to_string())?,
    );
    let tdx = if settings.kline_source != "net" {
        TdxLocal::new(&settings.tdx_root).map(Arc::new)
    } else {
        None
    };
    let cancel = state.reset_cancel();
    let app_clone = app.clone();
    let result = run_daily_pipeline(
        &state.db,
        feed,
        tdx,
        &settings,
        &run_mode,
        "手动触发",
        &cancel,
        move |p, m, l| emit_progress(&app_clone, "daily", p, m, l),
    )
    .await;
    state.clear_cancel();

    let mut msg = result.map_err(|e| e.to_string())?;
    if also_export_excel {
        let target = Path::new(&settings.export_dir).join("板块每日记录.xlsx");
        if let Ok(saved) = export_legacy_8sheet_workbook(&state.db, &target) {
            msg.push_str(&format!(" · 已导出 {}", saved.display()));
        }
    }
    let _ = app.emit("daily:completed", msg.clone());
    Ok(msg)
}

#[tauri::command]
pub async fn get_stock_detail(
    state: State<'_, AppState>,
    code: String,
    name_hint: Option<String>,
) -> Result<StockDetailResponse, String> {
    let settings = state
        .db
        .get_settings(&state.paths)
        .map_err(|e| e.to_string())?;
    let feed =
        MarketFeed::new(&state.paths.cache_dir, &settings.http_proxy).map_err(|e| e.to_string())?;
    let tdx = TdxLocal::new(&settings.tdx_root);
    let n_hint = name_hint.unwrap_or_default();
    let (klines, used_tdx) = feed
        .fetch_kline_hybrid(tdx.as_ref(), &settings.kline_source, &code, 180, &n_hint, None)
        .await;
    Ok(StockDetailResponse {
        code,
        name: n_hint,
        klines,
        kline_source: if used_tdx {
            "通达信本地".to_string()
        } else {
            "腾讯/新浪在线".to_string()
        },
        row: None,
    })
}

#[tauri::command]
pub fn list_board_dates(state: State<AppState>) -> Result<Vec<String>, String> {
    state.db.list_board_dates().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_boards_cmd(
    state: State<AppState>,
    trade_date: Option<String>,
    board_type: Option<String>,
) -> Result<Vec<DailyBoardRow>, String> {
    state
        .db
        .list_boards(trade_date.as_deref(), board_type.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_hotspots_cmd(state: State<AppState>) -> Result<Vec<HotspotTrackRow>, String> {
    state.db.compute_hotspots().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_concept_rank_matrix(state: State<AppState>) -> Result<ConceptRankMatrix, String> {
    state.db.get_concept_rank_matrix().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_gain_matrix(state: State<AppState>) -> Result<GainMatrix, String> {
    state.db.get_gain_matrix().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_board_members_cmd(
    state: State<'_, AppState>,
    board_name: String,
    board_type: String,
) -> Result<Vec<BoardMemberRow>, String> {
    let settings = state
        .db
        .get_settings(&state.paths)
        .map_err(|e| e.to_string())?;
    let feed =
        MarketFeed::new(&state.paths.cache_dir, &settings.http_proxy).map_err(|e| e.to_string())?;
    let snap = feed.fetch_snapshot(false, false, None).await;
    let flow = feed.fetch_flow(false, None).await;
    let snap_map: HashMap<String, _> = snap.iter().map(|s| (s.code.clone(), s)).collect();

    let mut codes: Vec<String> = if board_type == "行业" {
        if let Some(tdx) = TdxLocal::new(&settings.tdx_root) {
            let cmap = tdx.industry_map();
            cmap.into_iter()
                .filter(|(_, v)| v == &board_name)
                .map(|(k, _)| k)
                .collect()
        } else {
            vec![]
        }
    } else {
        vec![]
    };

    let today = Local::now().format("%Y-%m-%d").to_string();
    if codes.is_empty() {
        if let Ok(Some((dt, cached))) = state.db.get_board_members_cache(&board_name, &board_type) {
            if dt == today && !cached.is_empty() {
                codes = cached;
            }
        }
    }

    if codes.is_empty() {
        let param = if board_type == "概念" { "class" } else { "hangye" };
        let list = feed.fetch_board_list(param, None).await;
        if let Some(found) = list.into_iter().find(|b| b.name == board_name) {
            codes = feed.fetch_board_members(&found.node, 6, None).await;
            let _ = state
                .db
                .save_board_members_cache(&board_name, &board_type, &today, &codes);
        }
    }

    let mut rows: Vec<BoardMemberRow> = codes
        .into_iter()
        .filter_map(|c| {
            let s = snap_map.get(&c)?;
            let mn = flow.get(&c).map(|f| f.main_net);
            Some(BoardMemberRow {
                code: s.code.clone(),
                name: s.name.clone(),
                price: s.price,
                pct: s.pct,
                amount: s.amount,
                turnover: s.turnover,
                main_net: mn,
                float_cap: s.float_cap,
            })
        })
        .collect();
    rows.sort_by(|a, b| {
        b.pct
            .partial_cmp(&a.pct)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(rows)
}

#[tauri::command]
pub fn list_sentiments_cmd(state: State<AppState>) -> Result<Vec<DailySentiment>, String> {
    state.db.list_sentiments(120).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_manual_sentiment(
    state: State<AppState>,
    mut item: DailySentiment,
) -> Result<(), String> {
    let denom = item.limit_up + item.broken_board;
    item.broken_rate = if denom > 0 {
        (item.broken_board as f64 / denom as f64 * 100.0 * 100.0).round() / 100.0
    } else {
        0.0
    };
    let (sc, lbl) = sentiment_score_and_label(item.limit_up, item.limit_down, item.broken_rate);
    item.sentiment_score = sc;
    item.sentiment_label = lbl;
    let hs = item.up_count + item.down_count;
    item.up_ratio = if hs > 0 {
        (item.up_count as f64 / hs as f64 * 100.0 * 10.0).round() / 10.0
    } else {
        0.0
    };
    item.data_source = "手动精校(已锁定)".to_string();
    item.fetched_at = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    item.is_locked = true;
    state
        .db
        .upsert_sentiment(&item, true)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn toggle_sentiment_lock(
    state: State<AppState>,
    trade_date: String,
    locked: bool,
) -> Result<(), String> {
    state
        .db
        .set_sentiment_lock(&trade_date, locked)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_screen_runs_cmd(state: State<AppState>) -> Result<Vec<ScreenerRunBrief>, String> {
    state.db.list_screen_runs(60).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_run_rows_cmd(
    state: State<AppState>,
    run_id: i64,
) -> Result<Vec<StockPickRow>, String> {
    state.db.get_run_rows(run_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_performance_summary_cmd(
    state: State<AppState>,
    mode_filter: Option<String>,
    strategy_filter: Option<String>,
) -> Result<PerformanceSummary, String> {
    state
        .db
        .get_performance_summary(mode_filter.as_deref(), strategy_filter.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn backfill_returns_cmd(state: State<'_, AppState>) -> Result<usize, String> {
    let settings = state
        .db
        .get_settings(&state.paths)
        .map_err(|e| e.to_string())?;
    let feed =
        MarketFeed::new(&state.paths.cache_dir, &settings.http_proxy).map_err(|e| e.to_string())?;
    let tdx = TdxLocal::new(&settings.tdx_root);
    backfill_all_returns(&state.db, &feed, tdx.as_ref())
        .await
        .map_err(|e| e.to_string())
}

// Watchlist
#[tauri::command]
pub fn list_watchlist_groups_cmd(state: State<AppState>) -> Result<Vec<WatchlistGroup>, String> {
    state.db.list_watchlist_groups().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn create_watchlist_group_cmd(state: State<AppState>, name: String) -> Result<i64, String> {
    state
        .db
        .create_watchlist_group(&name)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_watchlist_group_cmd(state: State<AppState>, group_id: i64) -> Result<(), String> {
    state
        .db
        .delete_watchlist_group(group_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_watchlist_items_cmd(
    state: State<AppState>,
    group_id: Option<i64>,
) -> Result<Vec<WatchlistItem>, String> {
    state
        .db
        .list_watchlist_items(group_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn add_watchlist_item_cmd(
    state: State<AppState>,
    group_id: i64,
    code: String,
    name: String,
    price: f64,
    pct: Option<f64>,
    note: String,
) -> Result<(), String> {
    state
        .db
        .add_watchlist_item(group_id, &code, &name, price, pct, &note)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn update_watchlist_note_cmd(
    state: State<AppState>,
    id: i64,
    note: String,
) -> Result<(), String> {
    state
        .db
        .update_watchlist_note(id, &note)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn remove_watchlist_item_cmd(state: State<AppState>, id: i64) -> Result<(), String> {
    state
        .db
        .remove_watchlist_item(id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn refresh_watchlist_quotes_cmd(state: State<'_, AppState>) -> Result<usize, String> {
    let settings = state
        .db
        .get_settings(&state.paths)
        .map_err(|e| e.to_string())?;
    let feed =
        MarketFeed::new(&state.paths.cache_dir, &settings.http_proxy).map_err(|e| e.to_string())?;
    let snap = feed.fetch_snapshot(true, true, None).await;
    let map: HashMap<String, (String, f64, f64)> = snap
        .into_iter()
        .map(|s| (s.code, (s.name, s.price, s.pct)))
        .collect();
    let count = map.len();
    state
        .db
        .update_watchlist_quotes(&map)
        .map_err(|e| e.to_string())?;
    Ok(count)
}

// 导入/导出
#[tauri::command]
pub fn import_sample_data_cmd(
    app: AppHandle,
    state: State<AppState>,
) -> Result<ImportSummary, String> {
    let mut candidates = vec![];
    if let Ok(res_dir) = app.path().resource_dir() {
        candidates.push(res_dir.join("resources").join("sample_board_daily.xlsx"));
        candidates.push(res_dir.join("sample_board_daily.xlsx"));
    }
    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("sample_board_daily.xlsx"),
    );

    let found = candidates
        .into_iter()
        .find(|p| p.is_file())
        .ok_or_else(|| "未找到内置样例文件 sample_board_daily.xlsx".to_string())?;
    import_legacy_workbook(&state.db, &found).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn import_legacy_excel_cmd(
    state: State<AppState>,
    path: String,
) -> Result<ImportSummary, String> {
    import_legacy_workbook(&state.db, Path::new(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn import_legacy_csv_cmd(
    state: State<AppState>,
    path: String,
) -> Result<ImportSummary, String> {
    import_legacy_pattern_csv(&state.db, Path::new(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn export_legacy_8sheet_cmd(
    state: State<AppState>,
    target_path: Option<String>,
) -> Result<String, String> {
    let settings = state
        .db
        .get_settings(&state.paths)
        .map_err(|e| e.to_string())?;
    let p = match target_path {
        Some(t) if !t.trim().is_empty() => PathBuf::from(t),
        _ => Path::new(&settings.export_dir).join("板块每日记录.xlsx"),
    };
    let saved = export_legacy_8sheet_workbook(&state.db, &p).map_err(|e| e.to_string())?;
    Ok(saved.to_string_lossy().to_string())
}

#[tauri::command]
pub fn export_screener_excel_cmd(
    state: State<AppState>,
    result: ScreenerRunResult,
    target_path: Option<String>,
) -> Result<String, String> {
    let settings = state
        .db
        .get_settings(&state.paths)
        .map_err(|e| e.to_string())?;
    let p = match target_path {
        Some(t) if !t.trim().is_empty() => PathBuf::from(t),
        _ => Path::new(&settings.export_dir).join(format!(
            "选股_{}_{}.xlsx",
            result.strategy_name,
            Local::now().format("%Y%m%d_%H%M%S")
        )),
    };
    let saved = export_screener_excel(&result, &p).map_err(|e| e.to_string())?;
    Ok(saved.to_string_lossy().to_string())
}

#[tauri::command]
pub fn export_tdx_ebk_cmd(
    state: State<AppState>,
    codes: Vec<String>,
    file_name: String,
    target_path: Option<String>,
) -> Result<String, String> {
    let settings = state
        .db
        .get_settings(&state.paths)
        .map_err(|e| e.to_string())?;
    let clean_name = if file_name.trim().is_empty() {
        format!("wuxing_{}.ebk", Local::now().format("%Y%m%d"))
    } else if file_name.ends_with(".ebk") {
        file_name
    } else {
        format!("{}.ebk", file_name)
    };
    let p = match target_path {
        Some(t) if !t.trim().is_empty() => PathBuf::from(t),
        _ => Path::new(&settings.export_dir).join(clean_name),
    };
    let saved = export_tdx_ebk(&codes, &p).map_err(|e| e.to_string())?;
    Ok(saved.to_string_lossy().to_string())
}

// 诊断、缓存、备份、更新、日志
#[tauri::command]
pub async fn check_data_health_cmd(state: State<'_, AppState>) -> Result<DataSourceHealth, String> {
    let settings = state
        .db
        .get_settings(&state.paths)
        .map_err(|e| e.to_string())?;
    let feed =
        MarketFeed::new(&state.paths.cache_dir, &settings.http_proxy).map_err(|e| e.to_string())?;
    let tdx = TdxLocal::new(&settings.tdx_root);
    let cache_size = AppPaths::dir_size_bytes(&state.paths.cache_dir);
    let db_size = std::fs::metadata(&state.paths.db_path)
        .map(|m| m.len())
        .unwrap_or(0);
    let has_data = state.db.has_any_data().unwrap_or(false);
    Ok(feed
        .probe_health(
            tdx.as_ref(),
            &settings.client_config_dir,
            db_size,
            cache_size,
            has_data,
        )
        .await)
}

#[tauri::command]
pub fn clear_cache_cmd(state: State<AppState>) -> usize {
    state.paths.clear_all_cache()
}

#[tauri::command]
pub fn backup_database_cmd(state: State<AppState>, target_path: Option<String>) -> Result<String, String> {
    let p = match target_path {
        Some(t) if !t.trim().is_empty() => PathBuf::from(t),
        _ => state
            .paths
            .backup_dir
            .join(format!("wuxing_backup_{}.db", Local::now().format("%Y%m%d_%H%M%S"))),
    };
    state.db.backup_to(&p).map_err(|e| e.to_string())?;
    Ok(p.to_string_lossy().to_string())
}

#[tauri::command]
pub fn get_app_paths_cmd(state: State<AppState>) -> HashMap<String, String> {
    let mut m = HashMap::new();
    m.insert("data_dir".into(), state.paths.data_dir.to_string_lossy().to_string());
    m.insert("db_path".into(), state.paths.db_path.to_string_lossy().to_string());
    m.insert("cache_dir".into(), state.paths.cache_dir.to_string_lossy().to_string());
    m.insert("log_dir".into(), state.paths.log_dir.to_string_lossy().to_string());
    m.insert("backup_dir".into(), state.paths.backup_dir.to_string_lossy().to_string());
    m.insert(
        "default_export_dir".into(),
        state.paths.default_export_dir.to_string_lossy().to_string(),
    );
    m
}

#[tauri::command]
pub fn list_job_logs_cmd(state: State<AppState>) -> Result<Vec<JobLogEntry>, String> {
    state.db.list_job_logs(50).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn check_update_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<UpdateCheckResult, String> {
    let settings = state
        .db
        .get_settings(&state.paths)
        .map_err(|e| e.to_string())?;
    let ver = app.package_info().version.to_string();
    Ok(check_github_update(&ver, &settings).await)
}

#[tauri::command]
pub async fn install_update_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let settings = state
        .db
        .get_settings(&state.paths)
        .map_err(|e| e.to_string())?;
    install_tauri_update(&app, &settings)
        .await
        .map_err(|e| e.to_string())
}
