pub mod commands;
pub mod db;
pub mod engine;
pub mod feed;
pub mod io_excel;
pub mod models;
pub mod paths;
pub mod scheduler;
pub mod tdx_local;
pub mod updater;

use crate::commands::AppState;
use crate::db::Database;
use crate::engine::daily_review::run_daily_pipeline;
use crate::feed::MarketFeed;
use crate::io_excel::export_legacy_8sheet_workbook;
use crate::paths::AppPaths;
use crate::tdx_local::{auto_detect_tdx_root, TdxLocal};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_notification::NotificationExt;
use tokio_util::sync::CancellationToken;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("info")
        .try_init();

    let paths = Arc::new(AppPaths::init().expect("初始化应用目录失败"));
    let _ = paths.cleanup_old_cache(7);
    let detected_tdx = auto_detect_tdx_root();
    let db = Arc::new(Database::open(&paths, detected_tdx).expect("初始化 SQLite 数据库失败"));

    let state = AppState {
        db: db.clone(),
        paths: paths.clone(),
        active_cancel: Mutex::new(None),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_process::init())
        .manage(state)
        .setup(move |app| {
            let show_item = MenuItem::with_id(app, "show", "显示主窗口", true, None::<&str>)?;
            let daily_item = MenuItem::with_id(app, "daily_run", "立即执行今日复盘", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "退出程序", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &daily_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("五行智能选股 · 板块 · 情绪 · 选股终端")
                .on_menu_event({
                    let db_ref = db.clone();
                    let paths_ref = paths.clone();
                    move |app_handle, event| match event.id.as_ref() {
                        "show" => {
                            if let Some(win) = app_handle.get_webview_window("main") {
                                let _ = win.unminimize();
                                let _ = win.show();
                                let _ = win.set_focus();
                            }
                        }
                        "daily_run" => {
                            let app_c = app_handle.clone();
                            let db_c = db_ref.clone();
                            let paths_c = paths_ref.clone();
                            tauri::async_runtime::spawn(async move {
                                let Ok(settings) = db_c.get_settings(&paths_c) else { return };
                                let Ok(feed) = MarketFeed::new(&paths_c.cache_dir, &settings.http_proxy) else {
                                    return;
                                };
                                let tdx = TdxLocal::new(&settings.tdx_root).map(Arc::new);
                                let cancel = CancellationToken::new();
                                if let Ok(msg) = run_daily_pipeline(
                                    &db_c,
                                    Arc::new(feed),
                                    tdx,
                                    &settings,
                                    "all",
                                    "托盘触发",
                                    &cancel,
                                    |_, _, _| {},
                                )
                                .await
                                {
                                    let _ = app_c.emit("daily:completed", msg.clone());
                                    let _ = app_c
                                        .notification()
                                        .builder()
                                        .title("五行智能选股 · 每日复盘完成")
                                        .body(msg)
                                        .show();
                                }
                            });
                        }
                        "quit" => {
                            app_handle.exit(0);
                        }
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app_handle = tray.app_handle();
                        if let Some(win) = app_handle.get_webview_window("main") {
                            let _ = win.unminimize();
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            tray_builder.build(app)?;

            // 若以 --minimized 启动（开机自启），自动隐藏窗口驻留托盘
            if std::env::args().any(|a| a == "--minimized") {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.hide();
                }
            }

            // 启动应用内盘后定时调度器
            scheduler::spawn_scheduler(app.handle().clone(), db.clone(), paths.clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                let min_to_tray = state
                    .db
                    .get_settings(&state.paths)
                    .map(|s| s.minimize_to_tray)
                    .unwrap_or(true);
                if min_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_settings,
            commands::save_app_settings,
            commands::detect_tdx_directory,
            commands::list_client_blocks_cmd,
            commands::list_strategy_profiles,
            commands::save_strategy_profile,
            commands::delete_strategy_profile,
            commands::get_dashboard_overview,
            commands::cancel_active_task,
            commands::run_screener_cmd,
            commands::run_daily_pipeline_cmd,
            commands::get_stock_detail,
            commands::list_board_dates,
            commands::list_boards_cmd,
            commands::get_hotspots_cmd,
            commands::get_concept_rank_matrix,
            commands::get_gain_matrix,
            commands::get_board_members_cmd,
            commands::list_sentiments_cmd,
            commands::save_manual_sentiment,
            commands::toggle_sentiment_lock,
            commands::list_screen_runs_cmd,
            commands::get_run_rows_cmd,
            commands::get_performance_summary_cmd,
            commands::backfill_returns_cmd,
            commands::list_watchlist_groups_cmd,
            commands::create_watchlist_group_cmd,
            commands::delete_watchlist_group_cmd,
            commands::list_watchlist_items_cmd,
            commands::add_watchlist_item_cmd,
            commands::update_watchlist_note_cmd,
            commands::remove_watchlist_item_cmd,
            commands::refresh_watchlist_quotes_cmd,
            commands::import_sample_data_cmd,
            commands::import_legacy_excel_cmd,
            commands::import_legacy_csv_cmd,
            commands::export_legacy_8sheet_cmd,
            commands::export_screener_excel_cmd,
            commands::export_tdx_ebk_cmd,
            commands::check_data_health_cmd,
            commands::clear_cache_cmd,
            commands::backup_database_cmd,
            commands::get_app_paths_cmd,
            commands::list_job_logs_cmd,
            commands::check_update_cmd,
            commands::install_update_cmd,
        ])
        .run(tauri::generate_context!())
        .expect("运行五行智能选股终端失败");
}

pub fn run_cli_daily(only: &str, export_excel: bool) -> anyhow::Result<()> {
    let paths = Arc::new(AppPaths::init()?);
    let detected_tdx = auto_detect_tdx_root();
    let db = Arc::new(Database::open(&paths, detected_tdx)?);
    let settings = db.get_settings(&paths)?;
    let feed = Arc::new(MarketFeed::new(&paths.cache_dir, &settings.http_proxy)?);
    let tdx = TdxLocal::new(&settings.tdx_root).map(Arc::new);
    let cancel = CancellationToken::new();

    let rt = tokio::runtime::Runtime::new()?;
    let summary = rt.block_on(async {
        run_daily_pipeline(&db, feed, tdx, &settings, only, "CLI无界面", &cancel, |pct, msg, log| {
            println!("[{:>5.1}%] {}", pct, log.unwrap_or(msg));
        })
        .await
    })?;
    println!("执行完成: {}", summary);

    if export_excel {
        let target = Path::new(&settings.export_dir).join("板块每日记录.xlsx");
        let saved = export_legacy_8sheet_workbook(&db, &target)?;
        println!("已导出 8 页签工作簿: {}", saved.display());
    }
    Ok(())
}
