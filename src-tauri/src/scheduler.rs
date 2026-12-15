use crate::db::Database;
use crate::engine::daily_review::run_daily_pipeline;
use crate::feed::MarketFeed;
use crate::io_excel::export_legacy_8sheet_workbook;
use crate::paths::AppPaths;
use crate::tdx_local::TdxLocal;
use chrono::{Datelike, Local, Weekday};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;
use tokio_util::sync::CancellationToken;

pub fn spawn_scheduler(
    app: AppHandle,
    db: Arc<Database>,
    paths: Arc<AppPaths>,
) {
    tauri::async_runtime::spawn(async move {
        let mut last_triggered_date = String::new();
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            let Ok(settings) = db.get_settings(&paths) else {
                continue;
            };
            if !settings.scheduler_enabled {
                continue;
            }
            let now = Local::now();
            if matches!(now.weekday(), Weekday::Sat | Weekday::Sun) {
                continue;
            }
            let today = now.format("%Y-%m-%d").to_string();
            if last_triggered_date == today {
                continue;
            }
            let hm = now.format("%H:%M").to_string();
            if hm != settings.scheduler_time.trim() {
                continue;
            }
            last_triggered_date = today.clone();

            let feed = match MarketFeed::new(&paths.cache_dir, &settings.http_proxy) {
                Ok(f) => Arc::new(f),
                Err(_) => continue,
            };
            let tdx = TdxLocal::new(&settings.tdx_root).map(Arc::new);
            let cancel = CancellationToken::new();

            match run_daily_pipeline(
                &db,
                feed,
                tdx,
                &settings,
                "all",
                "定时盘后",
                &cancel,
                |pct, msg, log_line| {
                    let _ = app.emit(
                        "task:progress",
                        crate::models::TaskProgressEvent {
                            task_id: "daily_scheduler".to_string(),
                            pct,
                            message: msg.to_string(),
                            log_line: log_line.map(|s| s.to_string()),
                        },
                    );
                },
            )
            .await
            {
                Ok(summary) => {
                    let export_path = Path::new(&settings.export_dir).join("板块每日记录.xlsx");
                    let _ = export_legacy_8sheet_workbook(&db, &export_path);
                    let _ = app.emit("daily:completed", summary.clone());
                    let _ = app
                        .notification()
                        .builder()
                        .title("五行智能选股 · 盘后复盘完成")
                        .body(summary)
                        .show();
                }
                Err(e) => {
                    let started = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                    let _ = db.log_job("定时盘后", "error", &e.to_string(), &started);
                    let _ = app
                        .notification()
                        .builder()
                        .title("五行智能选股 · 盘后任务异常")
                        .body(e.to_string())
                        .show();
                }
            }
        }
    });
}
