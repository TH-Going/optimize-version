use directories::{ProjectDirs, UserDirs};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub cache_dir: PathBuf,
    pub log_dir: PathBuf,
    pub backup_dir: PathBuf,
    pub default_export_dir: PathBuf,
}

impl AppPaths {
    /// 初始化应用标准目录：
    /// - 数据/缓存/日志存放于 `%APPDATA%\wuxing-stock-picker`（或 `WUXING_DATA_DIR` 环境变量）
    /// - 导出文件默认存放于 `我的文档\五行智能选股`
    pub fn init() -> anyhow::Result<Self> {
        let data_dir = if let Ok(custom) = std::env::var("WUXING_DATA_DIR") {
            let trimmed = custom.trim();
            if !trimmed.is_empty() {
                PathBuf::from(trimmed)
            } else {
                default_data_dir()
            }
        } else {
            default_data_dir()
        };

        let db_path = data_dir.join("wuxing.db");
        let cache_dir = data_dir.join("cache");
        let log_dir = data_dir.join("logs");
        let backup_dir = data_dir.join("backups");

        let default_export_dir = if let Some(ud) = UserDirs::new() {
            ud.document_dir()
                .unwrap_or_else(|| ud.home_dir())
                .join("五行智能选股")
        } else {
            data_dir.join("exports")
        };

        for dir in [&data_dir, &cache_dir, &log_dir, &backup_dir, &default_export_dir] {
            fs::create_dir_all(dir)?;
        }

        Ok(Self {
            data_dir,
            db_path,
            cache_dir,
            log_dir,
            backup_dir,
            default_export_dir,
        })
    }

    pub fn cleanup_old_cache(&self, max_age_days: u64) -> usize {
        let mut removed = 0usize;
        let cutoff = Duration::from_secs(max_age_days * 24 * 3600);
        let now = SystemTime::now();
        if let Ok(entries) = fs::read_dir(&self.cache_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    if let Ok(meta) = entry.metadata() {
                        if let Ok(modified) = meta.modified() {
                            if let Ok(age) = now.duration_since(modified) {
                                if age > cutoff && fs::remove_file(&path).is_ok() {
                                    removed += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        removed
    }

    pub fn clear_all_cache(&self) -> usize {
        let mut removed = 0usize;
        if let Ok(entries) = fs::read_dir(&self.cache_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() && fs::remove_file(&p).is_ok() {
                    removed += 1;
                }
            }
        }
        removed
    }

    pub fn dir_size_bytes(dir: &Path) -> u64 {
        let mut total = 0u64;
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                if let Ok(meta) = entry.metadata() {
                    if meta.is_file() {
                        total += meta.len();
                    }
                }
            }
        }
        total
    }
}

fn default_data_dir() -> PathBuf {
    if let Some(proj) = ProjectDirs::from("com", "wuxing", "wuxing-stock-picker") {
        // Windows 下 config_dir 与 data_dir 均在 Roaming AppData，优先使用 data_dir
        proj.data_dir().to_path_buf()
    } else {
        PathBuf::from(".wuxing-data")
    }
}
