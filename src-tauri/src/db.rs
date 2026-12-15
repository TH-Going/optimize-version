use crate::models::*;
use crate::paths::AppPaths;
use chrono::Local;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct Database {
    conn: Mutex<Connection>,
    pub db_path: PathBuf,
}

impl Database {
    pub fn open(paths: &AppPaths, detected_tdx_root: String) -> anyhow::Result<Self> {
        let conn = Connection::open(&paths.db_path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;
            PRAGMA busy_timeout = 5000;
            ",
        )?;
        let db = Self {
            conn: Mutex::new(conn),
            db_path: paths.db_path.clone(),
        };
        db.init_schema()?;
        db.seed_defaults(paths, detected_tdx_root)?;
        Ok(db)
    }

    pub fn open_at(db_path: &Path, default_export_dir: &str) -> anyhow::Result<Self> {
        if let Some(p) = db_path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;
            ",
        )?;
        let db = Self {
            conn: Mutex::new(conn),
            db_path: db_path.to_path_buf(),
        };
        db.init_schema()?;
        db.seed_defaults_inner(default_export_dir, String::new())?;
        Ok(db)
    }

    fn init_schema(&self) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS app_settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS strategy_profiles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL UNIQUE,
                kind TEXT NOT NULL,
                is_builtin INTEGER NOT NULL DEFAULT 0,
                description TEXT NOT NULL DEFAULT '',
                config_json TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS daily_sentiment (
                trade_date TEXT PRIMARY KEY,
                limit_up INTEGER NOT NULL DEFAULT 0,
                limit_down INTEGER NOT NULL DEFAULT 0,
                broken_board INTEGER NOT NULL DEFAULT 0,
                broken_rate REAL NOT NULL DEFAULT 0,
                max_board INTEGER NOT NULL DEFAULT 0,
                up_count INTEGER NOT NULL DEFAULT 0,
                down_count INTEGER NOT NULL DEFAULT 0,
                flat_count INTEGER NOT NULL DEFAULT 0,
                total_amount REAL NOT NULL DEFAULT 0,
                sentiment_score REAL NOT NULL DEFAULT 50,
                sentiment_label TEXT NOT NULL DEFAULT '',
                up_ratio REAL NOT NULL DEFAULT 0,
                data_source TEXT NOT NULL DEFAULT '',
                fetched_at TEXT NOT NULL DEFAULT '',
                is_locked INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS daily_boards (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                trade_date TEXT NOT NULL,
                board_type TEXT NOT NULL,
                rank INTEGER NOT NULL,
                board_name TEXT NOT NULL,
                pct REAL NOT NULL DEFAULT 0,
                amount REAL NOT NULL DEFAULT 0,
                main_net REAL,
                leader_stock TEXT NOT NULL DEFAULT '',
                data_source TEXT NOT NULL DEFAULT '',
                UNIQUE(trade_date, board_type, board_name)
            );
            CREATE INDEX IF NOT EXISTS idx_daily_boards_date ON daily_boards(trade_date, board_type, rank);
            CREATE INDEX IF NOT EXISTS idx_daily_boards_name ON daily_boards(board_name, trade_date);

            CREATE TABLE IF NOT EXISTS board_members_cache (
                board_name TEXT NOT NULL,
                board_type TEXT NOT NULL,
                trade_date TEXT NOT NULL,
                members_json TEXT NOT NULL,
                PRIMARY KEY (board_name, board_type)
            );

            CREATE TABLE IF NOT EXISTS screen_runs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                trade_date TEXT NOT NULL,
                mode TEXT NOT NULL,
                strategy_name TEXT NOT NULL,
                params_json TEXT NOT NULL DEFAULT '{}',
                meta_json TEXT NOT NULL DEFAULT '{}',
                total_matched INTEGER NOT NULL DEFAULT 0,
                kline_mode_used TEXT NOT NULL DEFAULT 'net',
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_screen_runs_date ON screen_runs(trade_date DESC, id DESC);

            CREATE TABLE IF NOT EXISTS screen_results (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                run_id INTEGER NOT NULL REFERENCES screen_runs(id) ON DELETE CASCADE,
                trade_date TEXT NOT NULL,
                mode TEXT NOT NULL,
                strategy_name TEXT NOT NULL,
                rank_num INTEGER NOT NULL,
                code TEXT NOT NULL,
                name TEXT NOT NULL,
                price REAL NOT NULL DEFAULT 0,
                pct REAL NOT NULL DEFAULT 0,
                score REAL NOT NULL DEFAULT 0,
                f_theme REAL NOT NULL DEFAULT 0,
                f_flow REAL NOT NULL DEFAULT 0,
                f_trend REAL NOT NULL DEFAULT 0,
                f_quality REAL NOT NULL DEFAULT 0,
                f_risk REAL NOT NULL DEFAULT 0,
                main_net REAL NOT NULL DEFAULT 0,
                main_ratio REAL NOT NULL DEFAULT 0,
                flow_5d REAL NOT NULL DEFAULT 0,
                float_cap REAL NOT NULL DEFAULT 0,
                turnover REAL NOT NULL DEFAULT 0,
                amount REAL NOT NULL DEFAULT 0,
                best_board TEXT NOT NULL DEFAULT '',
                reason TEXT NOT NULL DEFAULT '',
                extra_json TEXT NOT NULL DEFAULT '{}',
                next_1d_pct REAL,
                next_5d_pct REAL,
                next_10d_pct REAL,
                UNIQUE(trade_date, mode, strategy_name, code)
            );
            CREATE INDEX IF NOT EXISTS idx_screen_results_run ON screen_results(run_id, rank_num);
            CREATE INDEX IF NOT EXISTS idx_screen_results_perf ON screen_results(trade_date, mode, code);

            CREATE TABLE IF NOT EXISTS watchlist_groups (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL UNIQUE,
                sort_order INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS watchlist_items (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                group_id INTEGER NOT NULL REFERENCES watchlist_groups(id) ON DELETE CASCADE,
                code TEXT NOT NULL,
                name TEXT NOT NULL DEFAULT '',
                added_price REAL NOT NULL DEFAULT 0,
                current_price REAL,
                current_pct REAL,
                note TEXT NOT NULL DEFAULT '',
                added_date TEXT NOT NULL,
                UNIQUE(group_id, code)
            );

            CREATE TABLE IF NOT EXISTS job_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                trigger_type TEXT NOT NULL,
                status TEXT NOT NULL,
                summary TEXT NOT NULL,
                started_at TEXT NOT NULL,
                finished_at TEXT NOT NULL
            );
            "#,
        )?;
        Ok(())
    }

    fn seed_defaults(&self, paths: &AppPaths, detected_tdx_root: String) -> anyhow::Result<()> {
        let export_dir = paths.default_export_dir.to_string_lossy().to_string();
        self.seed_defaults_inner(&export_dir, detected_tdx_root)
    }

    fn seed_defaults_inner(&self, export_dir: &str, detected_tdx_root: String) -> anyhow::Result<()> {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let conn = self.conn.lock().unwrap();

        let existing_settings: Option<String> = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'settings'",
                [],
                |r| r.get(0),
            )
            .optional()?;

        if existing_settings.is_none() {
            let def = AppSettings::default_with_export(export_dir.to_string(), detected_tdx_root);
            let json = serde_json::to_string(&def)?;
            conn.execute(
                "INSERT INTO app_settings (key, value) VALUES ('settings', ?1)",
                params![json],
            )?;
        }

        // 内置五因子方案
        let factor_presets = [
            (
                "均衡",
                "五维均衡配置：题材 25% · 资金 28% · 趋势 27% · 质量 10% · 风险 10%",
                FactorWeights {
                    theme: 0.25,
                    flow: 0.28,
                    trend: 0.27,
                    quality: 0.10,
                    risk: 0.10,
                },
            ),
            (
                "进攻",
                "强题材与强资金驱动：题材 34% · 资金 31% · 趋势 25% · 质量 4% · 风险 6%",
                FactorWeights {
                    theme: 0.34,
                    flow: 0.31,
                    trend: 0.25,
                    quality: 0.04,
                    risk: 0.06,
                },
            ),
            (
                "稳健",
                "重视估值质量与趋势防守：题材 16% · 资金 20% · 趋势 26% · 质量 28% · 风险 10%",
                FactorWeights {
                    theme: 0.16,
                    flow: 0.20,
                    trend: 0.26,
                    quality: 0.28,
                    risk: 0.10,
                },
            ),
        ];

        for (name, desc, w) in factor_presets {
            let cfg_json = serde_json::to_string(&w)?;
            conn.execute(
                "INSERT OR IGNORE INTO strategy_profiles (name, kind, is_builtin, description, config_json, updated_at)
                 VALUES (?1, 'factor', 1, ?2, ?3, ?4)",
                params![name, desc, cfg_json, now],
            )?;
        }

        // 内置 4 套经典形态模板
        let pattern_presets = [
            (
                "放量回调止跌",
                "大阳/倍量启动 → 上涨15%-55% → 缩量回调不破前低 → 多信号止跌转强",
                PatternConfig {
                    pattern_id: "pullback_stop".to_string(),
                    ..PatternConfig::default()
                },
            ),
            (
                "平台突破放量",
                "20-45日窄幅箱体震荡蓄势 → 今日放量突破箱体上沿 → 均线多头支撑",
                PatternConfig {
                    pattern_id: "platform_breakout".to_string(),
                    box_days: 25,
                    box_max_amp: 0.18,
                    breakout_vol_mult: 1.6,
                    ..PatternConfig::default()
                },
            ),
            (
                "均线多头回踩",
                "MA10 > MA20 > MA60 多头排列 → 缩量回踩均线支撑带 → 止跌收阳",
                PatternConfig {
                    pattern_id: "ma_pullback".to_string(),
                    ma_fast: 10,
                    ma_slow: 20,
                    ma_trend: 60,
                    ma_tol_pct: 0.025,
                    ..PatternConfig::default()
                },
            ),
            (
                "涨停回马枪",
                "近10日曾现精准涨停 → 2-8日缩量温和回踩不破涨停板底 → 企稳再起",
                PatternConfig {
                    pattern_id: "limit_up_retrace".to_string(),
                    limit_lookback: 10,
                    min_pull_days: 2,
                    max_pull_days: 8,
                    ..PatternConfig::default()
                },
            ),
        ];

        for (name, desc, cfg) in pattern_presets {
            let cfg_json = serde_json::to_string(&cfg)?;
            conn.execute(
                "INSERT OR IGNORE INTO strategy_profiles (name, kind, is_builtin, description, config_json, updated_at)
                 VALUES (?1, 'pattern', 1, ?2, ?3, ?4)",
                params![name, desc, cfg_json, now],
            )?;
        }

        // 默认自选分组
        for (idx, gname) in ["核心主线", "形态跟踪", "备选观察"].iter().enumerate() {
            conn.execute(
                "INSERT OR IGNORE INTO watchlist_groups (name, sort_order) VALUES (?1, ?2)",
                params![gname, idx as i64],
            )?;
        }

        Ok(())
    }

    // ------------------------------------------------------------ 设置
    pub fn get_settings(&self, paths: &AppPaths) -> anyhow::Result<AppSettings> {
        let conn = self.conn.lock().unwrap();
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'settings'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(txt) = raw {
            if let Ok(mut s) = serde_json::from_str::<AppSettings>(&txt) {
                if s.github_repo.trim().is_empty() || s.github_repo.contains("YOUR_GITHUB_USER") {
                    s.github_repo = "TH-Going/optimize-version".to_string();
                }
                return Ok(s);
            }
        }
        Ok(AppSettings::default_with_export(
            paths.default_export_dir.to_string_lossy().to_string(),
            String::new(),
        ))
    }

    pub fn save_settings(&self, settings: &AppSettings) -> anyhow::Result<()> {
        let json = serde_json::to_string(settings)?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES ('settings', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![json],
        )?;
        Ok(())
    }

    // ------------------------------------------------------------ 策略方案
    pub fn list_profiles(&self, kind: Option<&str>) -> anyhow::Result<Vec<StrategyProfile>> {
        let conn = self.conn.lock().unwrap();
        let sql = match kind {
            Some(_) => "SELECT id, name, kind, is_builtin, description, config_json, updated_at FROM strategy_profiles WHERE kind = ?1 ORDER BY is_builtin DESC, id ASC",
            None => "SELECT id, name, kind, is_builtin, description, config_json, updated_at FROM strategy_profiles ORDER BY kind ASC, is_builtin DESC, id ASC",
        };
        let mut stmt = conn.prepare(sql)?;
        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<StrategyProfile> {
            Ok(StrategyProfile {
                id: r.get(0)?,
                name: r.get(1)?,
                kind: r.get(2)?,
                is_builtin: r.get::<_, i64>(3)? != 0,
                description: r.get(4)?,
                config_json: r.get(5)?,
                updated_at: r.get(6)?,
            })
        };
        let rows: Vec<StrategyProfile> = if let Some(k) = kind {
            stmt.query_map(params![k], map_row)?
                .collect::<Result<Vec<_>, _>>()?
        } else {
            stmt.query_map([], map_row)?
                .collect::<Result<Vec<_>, _>>()?
        };
        Ok(rows)
    }

    pub fn save_profile(
        &self,
        name: &str,
        kind: &str,
        description: &str,
        config_json: &str,
    ) -> anyhow::Result<()> {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO strategy_profiles (name, kind, is_builtin, description, config_json, updated_at)
             VALUES (?1, ?2, 0, ?3, ?4, ?5)
             ON CONFLICT(name) DO UPDATE SET
               description = excluded.description,
               config_json = excluded.config_json,
               updated_at = excluded.updated_at",
            params![name, kind, description, config_json, now],
        )?;
        Ok(())
    }

    pub fn delete_profile(&self, id: i64) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM strategy_profiles WHERE id = ?1 AND is_builtin = 0",
            params![id],
        )?;
        Ok(())
    }

    // ------------------------------------------------------------ 情绪表
    pub fn upsert_sentiment(&self, item: &DailySentiment, force_manual: bool) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        let locked: Option<i64> = conn
            .query_row(
                "SELECT is_locked FROM daily_sentiment WHERE trade_date = ?1",
                params![item.trade_date],
                |r| r.get(0),
            )
            .optional()?;
        if !force_manual && locked == Some(1) {
            return Ok(());
        }
        conn.execute(
            "INSERT INTO daily_sentiment (
                trade_date, limit_up, limit_down, broken_board, broken_rate, max_board,
                up_count, down_count, flat_count, total_amount, sentiment_score,
                sentiment_label, up_ratio, data_source, fetched_at, is_locked
            ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)
            ON CONFLICT(trade_date) DO UPDATE SET
                limit_up = excluded.limit_up,
                limit_down = excluded.limit_down,
                broken_board = excluded.broken_board,
                broken_rate = excluded.broken_rate,
                max_board = excluded.max_board,
                up_count = excluded.up_count,
                down_count = excluded.down_count,
                flat_count = excluded.flat_count,
                total_amount = excluded.total_amount,
                sentiment_score = excluded.sentiment_score,
                sentiment_label = excluded.sentiment_label,
                up_ratio = excluded.up_ratio,
                data_source = excluded.data_source,
                fetched_at = excluded.fetched_at,
                is_locked = excluded.is_locked",
            params![
                item.trade_date,
                item.limit_up,
                item.limit_down,
                item.broken_board,
                item.broken_rate,
                item.max_board,
                item.up_count,
                item.down_count,
                item.flat_count,
                item.total_amount,
                item.sentiment_score,
                item.sentiment_label,
                item.up_ratio,
                item.data_source,
                item.fetched_at,
                if item.is_locked { 1 } else { 0 }
            ],
        )?;
        Ok(())
    }

    pub fn set_sentiment_lock(&self, trade_date: &str, locked: bool) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE daily_sentiment SET is_locked = ?2 WHERE trade_date = ?1",
            params![trade_date, if locked { 1 } else { 0 }],
        )?;
        Ok(())
    }

    pub fn list_sentiments(&self, limit: usize) -> anyhow::Result<Vec<DailySentiment>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT trade_date, limit_up, limit_down, broken_board, broken_rate, max_board,
                    up_count, down_count, flat_count, total_amount, sentiment_score,
                    sentiment_label, up_ratio, data_source, fetched_at, is_locked
             FROM daily_sentiment ORDER BY trade_date ASC",
        )?;
        let mut all = stmt
            .query_map([], |r| {
                Ok(DailySentiment {
                    trade_date: r.get(0)?,
                    limit_up: r.get(1)?,
                    limit_down: r.get(2)?,
                    broken_board: r.get(3)?,
                    broken_rate: r.get(4)?,
                    max_board: r.get(5)?,
                    up_count: r.get(6)?,
                    down_count: r.get(7)?,
                    flat_count: r.get(8)?,
                    total_amount: r.get(9)?,
                    sentiment_score: r.get(10)?,
                    sentiment_label: r.get(11)?,
                    up_ratio: r.get(12)?,
                    data_source: r.get(13)?,
                    fetched_at: r.get(14)?,
                    is_locked: r.get::<_, i64>(15)? != 0,
                    prev_score_diff: None,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        for i in 1..all.len() {
            all[i].prev_score_diff = Some((all[i].sentiment_score - all[i - 1].sentiment_score * 1.0).round());
        }
        all.reverse();
        if limit > 0 && all.len() > limit {
            all.truncate(limit);
        }
        Ok(all)
    }

    // ------------------------------------------------------------ 板块表 & 跨日热点矩阵
    pub fn replace_daily_boards(&self, trade_date: &str, rows: &[DailyBoardRow]) -> anyhow::Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM daily_boards WHERE trade_date = ?1",
            params![trade_date],
        )?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO daily_boards (trade_date, board_type, rank, board_name, pct, amount, main_net, leader_stock, data_source)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            )?;
            for b in rows {
                stmt.execute(params![
                    b.trade_date,
                    b.board_type,
                    b.rank,
                    b.board_name,
                    b.pct,
                    b.amount,
                    b.main_net,
                    b.leader_stock,
                    b.data_source
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list_board_dates(&self) -> anyhow::Result<Vec<String>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT DISTINCT trade_date FROM daily_boards ORDER BY trade_date DESC")?;
        let dates = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        Ok(dates)
    }

    pub fn list_boards(&self, trade_date: Option<&str>, board_type: Option<&str>) -> anyhow::Result<Vec<DailyBoardRow>> {
        let conn = self.conn.lock().unwrap();
        let mut sql = "SELECT trade_date, board_type, rank, board_name, pct, amount, main_net, leader_stock, data_source FROM daily_boards WHERE 1=1".to_string();
        if trade_date.is_some() {
            sql.push_str(" AND trade_date = ?1");
        }
        if board_type.is_some() {
            if trade_date.is_some() {
                sql.push_str(" AND board_type = ?2");
            } else {
                sql.push_str(" AND board_type = ?1");
            }
        }
        sql.push_str(" ORDER BY trade_date DESC, board_type ASC, rank ASC");

        let mut stmt = conn.prepare(&sql)?;
        let mapper = |r: &rusqlite::Row<'_>| -> rusqlite::Result<DailyBoardRow> {
            Ok(DailyBoardRow {
                trade_date: r.get(0)?,
                board_type: r.get(1)?,
                rank: r.get(2)?,
                board_name: r.get(3)?,
                pct: r.get(4)?,
                amount: r.get(5)?,
                main_net: r.get(6)?,
                leader_stock: r.get(7)?,
                data_source: r.get(8)?,
            })
        };

        let out = match (trade_date, board_type) {
            (Some(d), Some(t)) => stmt.query_map(params![d, t], mapper)?.collect::<Result<Vec<_>, _>>()?,
            (Some(d), None) => stmt.query_map(params![d], mapper)?.collect::<Result<Vec<_>, _>>()?,
            (None, Some(t)) => stmt.query_map(params![t], mapper)?.collect::<Result<Vec<_>, _>>()?,
            (None, None) => stmt.query_map([], mapper)?.collect::<Result<Vec<_>, _>>()?,
        };
        Ok(out)
    }

    /// 跨日计算热点主线生命周期（彻底修复旧版连板天数为1的 Bug）
    pub fn compute_hotspots(&self) -> anyhow::Result<Vec<HotspotTrackRow>> {
        let all = self.list_boards(None, None)?;
        if all.is_empty() {
            return Ok(vec![]);
        }

        let mut dates_set = BTreeSet::new();
        for r in &all {
            dates_set.insert(r.trade_date.clone());
        }
        let dates: Vec<String> = dates_set.into_iter().collect(); // 升序
        let latest_date = dates.last().cloned().unwrap_or_default();
        let prev_date = if dates.len() >= 2 {
            Some(dates[dates.len() - 2].clone())
        } else {
            None
        };

        // 按 (board_type, board_name) 分组，映射 date -> (rank, pct)
        let mut by_board: HashMap<(String, String), HashMap<String, (i64, f64)>> = HashMap::new();
        for r in &all {
            by_board
                .entry((r.board_type.clone(), r.board_name.clone()))
                .or_default()
                .insert(r.trade_date.clone(), (r.rank, r.pct));
        }

        let mut out = Vec::new();
        for ((btype, bname), map) in by_board {
            let mut hit_dates: Vec<&String> = map.keys().collect();
            hit_dates.sort();
            let first_date = hit_dates.first().unwrap().to_string();
            let last_date = hit_dates.last().unwrap().to_string();
            let total_hits = map.len() as i64;
            let best_rank = map.values().map(|v| v.0).min().unwrap_or(99);

            // 计算从最新日期（或最近上榜日）往回连续上榜天数
            let latest_entry = map.get(&latest_date).copied();
            let prev_entry = prev_date.as_ref().and_then(|d| map.get(d).copied());

            let mut consecutive_days = 0i64;
            // 从最近一次上榜日在全局 dates 中的位置往前数连续天数
            if let Some(end_idx) = dates.iter().position(|d| d == &last_date) {
                for idx in (0..=end_idx).rev() {
                    if map.contains_key(&dates[idx]) {
                        consecutive_days += 1;
                    } else {
                        break;
                    }
                }
            }

            let rank_change_text = if dates.len() <= 1 {
                "—".to_string()
            } else {
                match (latest_entry, prev_entry) {
                    (Some((lr, _)), Some((pr, _))) => {
                        let diff = pr - lr;
                        if diff > 0 {
                            format!("▲{}", diff)
                        } else if diff < 0 {
                            format!("▼{}", -diff)
                        } else {
                            "持平".to_string()
                        }
                    }
                    (Some(_), None) => "新上榜".to_string(),
                    (None, Some((pr, _))) => format!("掉榜(前{})", pr),
                    (None, None) => "未上榜".to_string(),
                }
            };

            let stage = if latest_entry.is_none() {
                if prev_entry.is_some() {
                    "退潮/掉榜".to_string()
                } else {
                    "休整".to_string()
                }
            } else if consecutive_days == 1 && total_hits == 1 {
                "异动/启动".to_string()
            } else if consecutive_days >= 4 || (consecutive_days >= 3 && latest_entry.map(|x| x.0 <= 3).unwrap_or(false)) {
                "加速/主升".to_string()
            } else if let (Some((lr, _)), Some((pr, _))) = (latest_entry, prev_entry) {
                if lr > pr + 2 {
                    "分歧".to_string()
                } else {
                    "发酵".to_string()
                }
            } else {
                "发酵".to_string()
            };

            out.push(HotspotTrackRow {
                board_name: bname,
                board_type: btype,
                first_date,
                last_date,
                consecutive_days,
                total_hits,
                best_rank,
                latest_rank: latest_entry.map(|x| x.0),
                latest_pct: latest_entry.map(|x| x.1),
                stage,
                rank_change_text,
            });
        }

        // 排序：最新日上榜优先（按排名升序），其次按连续天数、累计次数降序
        out.sort_by(|a, b| {
            let ra = a.latest_rank.unwrap_or(999);
            let rb = b.latest_rank.unwrap_or(999);
            ra.cmp(&rb)
                .then(b.consecutive_days.cmp(&a.consecutive_days))
                .then(b.total_hits.cmp(&a.total_hits))
                .then(a.best_rank.cmp(&b.best_rank))
        });
        Ok(out)
    }

    pub fn get_concept_rank_matrix(&self) -> anyhow::Result<ConceptRankMatrix> {
        let rows = self.list_boards(None, Some("概念"))?;
        let mut dates_set = BTreeSet::new();
        let mut by_name: HashMap<String, HashMap<String, i64>> = HashMap::new();
        for r in &rows {
            dates_set.insert(r.trade_date.clone());
            by_name
                .entry(r.board_name.clone())
                .or_default()
                .insert(r.trade_date.clone(), r.rank);
        }
        let dates: Vec<String> = dates_set.into_iter().collect();
        let latest = dates.last().cloned();
        let prev = if dates.len() >= 2 {
            Some(dates[dates.len() - 2].clone())
        } else {
            None
        };

        let mut matrix_rows = Vec::new();
        for (name, map) in by_name {
            let hit_count = map.len() as i64;
            let best_rank = map.values().copied().min().unwrap_or(99);
            let avg_rank = if hit_count > 0 {
                (map.values().sum::<i64>() as f64 / hit_count as f64 * 10.0).round() / 10.0
            } else {
                0.0
            };
            let lr = latest.as_ref().and_then(|d| map.get(d).copied());
            let pr = prev.as_ref().and_then(|d| map.get(d).copied());
            let prev_diff_text = if dates.len() <= 1 {
                "—".to_string()
            } else {
                match (lr, pr) {
                    (Some(a), Some(b)) => {
                        let d = b - a;
                        if d > 0 {
                            format!("▲{}", d)
                        } else if d < 0 {
                            format!("▼{}", -d)
                        } else {
                            "持平".to_string()
                        }
                    }
                    (Some(_), None) => "新上榜".to_string(),
                    (None, Some(b)) => format!("掉榜(前{})", b),
                    (None, None) => "—".to_string(),
                }
            };
            let ranks_by_date = dates.iter().map(|d| map.get(d).copied()).collect();
            matrix_rows.push(ConceptRankMatrixRow {
                board_name: name,
                hit_count,
                best_rank,
                avg_rank,
                prev_diff_text,
                ranks_by_date,
            });
        }

        matrix_rows.sort_by(|a, b| {
            let ra = a.ranks_by_date.last().and_then(|x| *x).unwrap_or(999);
            let rb = b.ranks_by_date.last().and_then(|x| *x).unwrap_or(999);
            ra.cmp(&rb).then(b.hit_count.cmp(&a.hit_count))
        });

        Ok(ConceptRankMatrix {
            dates,
            rows: matrix_rows,
        })
    }

    pub fn get_gain_matrix(&self) -> anyhow::Result<GainMatrix> {
        let rows = self.list_boards(None, None)?;
        let mut dates_set = BTreeSet::new();
        let mut by_key: HashMap<(String, String), HashMap<String, f64>> = HashMap::new();
        for r in &rows {
            dates_set.insert(r.trade_date.clone());
            by_key
                .entry((r.board_type.clone(), r.board_name.clone()))
                .or_default()
                .insert(r.trade_date.clone(), r.pct);
        }
        let dates: Vec<String> = dates_set.into_iter().collect();
        let mut out = Vec::new();
        for ((btype, bname), map) in by_key {
            let gains_by_date = dates.iter().map(|d| map.get(d).copied()).collect();
            out.push(GainMatrixRow {
                board_type: btype,
                board_name: bname,
                gains_by_date,
            });
        }
        // 按类型（行业在前）和最新日涨跌幅降序排序
        out.sort_by(|a, b| {
            let ta = if a.board_type == "行业" { 0 } else { 1 };
            let tb = if b.board_type == "行业" { 0 } else { 1 };
            let ga = a.gains_by_date.last().and_then(|x| *x).unwrap_or(-999.0);
            let gb = b.gains_by_date.last().and_then(|x| *x).unwrap_or(-999.0);
            ta.cmp(&tb)
                .then(gb.partial_cmp(&ga).unwrap_or(std::cmp::Ordering::Equal))
        });
        Ok(GainMatrix { dates, rows: out })
    }

    pub fn save_board_members_cache(
        &self,
        board_name: &str,
        board_type: &str,
        trade_date: &str,
        members: &[String],
    ) -> anyhow::Result<()> {
        let json = serde_json::to_string(members)?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO board_members_cache (board_name, board_type, trade_date, members_json)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(board_name, board_type) DO UPDATE SET
               trade_date = excluded.trade_date,
               members_json = excluded.members_json",
            params![board_name, board_type, trade_date, json],
        )?;
        Ok(())
    }

    pub fn get_board_members_cache(&self, board_name: &str, board_type: &str) -> anyhow::Result<Option<(String, Vec<String>)>> {
        let conn = self.conn.lock().unwrap();
        let row: Option<(String, String)> = conn
            .query_row(
                "SELECT trade_date, members_json FROM board_members_cache WHERE board_name = ?1 AND board_type = ?2",
                params![board_name, board_type],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((dt, js)) = row {
            let list: Vec<String> = serde_json::from_str(&js).unwrap_or_default();
            return Ok(Some((dt, list)));
        }
        Ok(None)
    }

    // ------------------------------------------------------------ 选股运行记录 & 结果
    pub fn save_screener_run(&self, res: &ScreenerRunResult, params_json: &str) -> anyhow::Result<i64> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let meta_json = serde_json::to_string(&serde_json::json!({
            "snap_count": res.snap_count,
            "pool_count": res.pool_count,
            "up_count": res.up_count,
            "down_count": res.down_count,
            "limit_up_count": res.limit_up_count,
            "limit_down_count": res.limit_down_count,
            "market_amount_yi": res.market_amount_yi,
            "hot_concepts": res.hot_concepts,
            "hot_industries": res.hot_industries,
        }))?;

        tx.execute(
            "INSERT INTO screen_runs (trade_date, mode, strategy_name, params_json, meta_json, total_matched, kline_mode_used, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                res.trade_date,
                res.mode,
                res.strategy_name,
                params_json,
                meta_json,
                res.total_matched as i64,
                res.kline_mode_used,
                res.created_at
            ],
        )?;
        let run_id = tx.last_insert_rowid();

        {
            let mut stmt = tx.prepare(
                "INSERT INTO screen_results (
                    run_id, trade_date, mode, strategy_name, rank_num, code, name,
                    price, pct, score, f_theme, f_flow, f_trend, f_quality, f_risk,
                    main_net, main_ratio, flow_5d, float_cap, turnover, amount,
                    best_board, reason, extra_json
                ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24)
                ON CONFLICT(trade_date, mode, strategy_name, code) DO UPDATE SET
                    run_id = excluded.run_id,
                    rank_num = excluded.rank_num,
                    price = excluded.price,
                    pct = excluded.pct,
                    score = excluded.score,
                    f_theme = excluded.f_theme,
                    f_flow = excluded.f_flow,
                    f_trend = excluded.f_trend,
                    f_quality = excluded.f_quality,
                    f_risk = excluded.f_risk,
                    main_net = excluded.main_net,
                    main_ratio = excluded.main_ratio,
                    flow_5d = excluded.flow_5d,
                    float_cap = excluded.float_cap,
                    turnover = excluded.turnover,
                    amount = excluded.amount,
                    best_board = excluded.best_board,
                    reason = excluded.reason,
                    extra_json = excluded.extra_json",
            )?;

            for r in &res.rows {
                let extra_json = serde_json::to_string(r)?;
                stmt.execute(params![
                    run_id,
                    res.trade_date,
                    res.mode,
                    res.strategy_name,
                    r.rank as i64,
                    r.code,
                    r.name,
                    r.price,
                    r.pct,
                    r.score,
                    r.f_theme,
                    r.f_flow,
                    r.f_trend,
                    r.f_quality,
                    r.f_risk,
                    r.main_net,
                    r.main_ratio,
                    r.flow_5d,
                    r.float_cap,
                    r.turnover,
                    r.amount,
                    r.best_board,
                    r.reason,
                    extra_json
                ])?;
            }
        }
        tx.commit()?;
        Ok(run_id)
    }

    pub fn upsert_imported_pick_row(
        &self,
        trade_date: &str,
        mode: &str,
        strategy_name: &str,
        row: &StockPickRow,
        next_1d: Option<f64>,
        next_5d: Option<f64>,
        next_10d: Option<f64>,
        created_at: &str,
    ) -> anyhow::Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;

        let run_id: i64 = match tx
            .query_row(
                "SELECT id FROM screen_runs WHERE trade_date = ?1 AND mode = ?2 AND strategy_name = ?3 ORDER BY id DESC LIMIT 1",
                params![trade_date, mode, strategy_name],
                |r| r.get(0),
            )
            .optional()?
        {
            Some(id) => id,
            None => {
                tx.execute(
                    "INSERT INTO screen_runs (trade_date, mode, strategy_name, params_json, meta_json, total_matched, kline_mode_used, created_at)
                     VALUES (?1, ?2, ?3, '{}', '{}', 0, 'import', ?4)",
                    params![trade_date, mode, strategy_name, created_at],
                )?;
                tx.last_insert_rowid()
            }
        };

        let extra_json = serde_json::to_string(row)?;
        tx.execute(
            "INSERT INTO screen_results (
                run_id, trade_date, mode, strategy_name, rank_num, code, name,
                price, pct, score, f_theme, f_flow, f_trend, f_quality, f_risk,
                main_net, main_ratio, flow_5d, float_cap, turnover, amount,
                best_board, reason, extra_json, next_1d_pct, next_5d_pct, next_10d_pct
            ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27)
            ON CONFLICT(trade_date, mode, strategy_name, code) DO UPDATE SET
                rank_num = excluded.rank_num,
                score = excluded.score,
                next_1d_pct = COALESCE(excluded.next_1d_pct, screen_results.next_1d_pct),
                next_5d_pct = COALESCE(excluded.next_5d_pct, screen_results.next_5d_pct),
                next_10d_pct = COALESCE(excluded.next_10d_pct, screen_results.next_10d_pct)",
            params![
                run_id,
                trade_date,
                mode,
                strategy_name,
                row.rank as i64,
                row.code,
                row.name,
                row.price,
                row.pct,
                row.score,
                row.f_theme,
                row.f_flow,
                row.f_trend,
                row.f_quality,
                row.f_risk,
                row.main_net,
                row.main_ratio,
                row.flow_5d,
                row.float_cap,
                row.turnover,
                row.amount,
                row.best_board,
                row.reason,
                extra_json,
                next_1d,
                next_5d,
                next_10d
            ],
        )?;

        tx.execute(
            "UPDATE screen_runs SET total_matched = (SELECT COUNT(*) FROM screen_results WHERE run_id = ?1) WHERE id = ?1",
            params![run_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_screen_runs(&self, limit: usize) -> anyhow::Result<Vec<ScreenerRunBrief>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, trade_date, mode, strategy_name, total_matched, kline_mode_used, created_at
             FROM screen_runs ORDER BY trade_date DESC, id DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit as i64], |r| {
                Ok(ScreenerRunBrief {
                    id: r.get(0)?,
                    trade_date: r.get(1)?,
                    mode: r.get(2)?,
                    strategy_name: r.get(3)?,
                    total_matched: r.get::<_, i64>(4)? as usize,
                    kline_mode_used: r.get(5)?,
                    created_at: r.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_run_rows(&self, run_id: i64) -> anyhow::Result<Vec<StockPickRow>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT extra_json FROM screen_results WHERE run_id = ?1 ORDER BY rank_num ASC, score DESC",
        )?;
        let rows = stmt
            .query_map(params![run_id], |r| r.get::<_, String>(0))?
            .filter_map(|js| js.ok().and_then(|s| serde_json::from_str::<StockPickRow>(&s).ok()))
            .collect();
        Ok(rows)
    }

    pub fn get_latest_rows_by_mode(&self, mode: &str, trade_date: Option<&str>) -> anyhow::Result<Option<(ScreenerRunBrief, Vec<StockPickRow>)>> {
        let conn = self.conn.lock().unwrap();
        let brief: Option<ScreenerRunBrief> = if let Some(td) = trade_date {
            conn.query_row(
                "SELECT id, trade_date, mode, strategy_name, total_matched, kline_mode_used, created_at
                 FROM screen_runs WHERE mode = ?1 AND trade_date = ?2 ORDER BY id DESC LIMIT 1",
                params![mode, td],
                |r| {
                    Ok(ScreenerRunBrief {
                        id: r.get(0)?,
                        trade_date: r.get(1)?,
                        mode: r.get(2)?,
                        strategy_name: r.get(3)?,
                        total_matched: r.get::<_, i64>(4)? as usize,
                        kline_mode_used: r.get(5)?,
                        created_at: r.get(6)?,
                    })
                },
            )
            .optional()?
        } else {
            conn.query_row(
                "SELECT id, trade_date, mode, strategy_name, total_matched, kline_mode_used, created_at
                 FROM screen_runs WHERE mode = ?1 ORDER BY trade_date DESC, id DESC LIMIT 1",
                params![mode],
                |r| {
                    Ok(ScreenerRunBrief {
                        id: r.get(0)?,
                        trade_date: r.get(1)?,
                        mode: r.get(2)?,
                        strategy_name: r.get(3)?,
                        total_matched: r.get::<_, i64>(4)? as usize,
                        kline_mode_used: r.get(5)?,
                        created_at: r.get(6)?,
                    })
                },
            )
            .optional()?
        };
        drop(conn);
        if let Some(b) = brief {
            let rows = self.get_run_rows(b.id)?;
            return Ok(Some((b, rows)));
        }
        Ok(None)
    }

    // ------------------------------------------------------------ 胜率回溯
    pub fn list_pending_backfill(&self) -> anyhow::Result<Vec<(i64, String, String, f64, Option<f64>, Option<f64>, Option<f64>)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, code, trade_date, price, next_1d_pct, next_5d_pct, next_10d_pct
             FROM screen_results
             WHERE next_1d_pct IS NULL OR next_5d_pct IS NULL OR next_10d_pct IS NULL
             ORDER BY trade_date DESC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn update_backfill_returns(
        &self,
        id: i64,
        n1: Option<f64>,
        n5: Option<f64>,
        n10: Option<f64>,
    ) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE screen_results SET
               next_1d_pct = COALESCE(?2, next_1d_pct),
               next_5d_pct = COALESCE(?3, next_5d_pct),
               next_10d_pct = COALESCE(?4, next_10d_pct)
             WHERE id = ?1",
            params![id, n1, n5, n10],
        )?;
        Ok(())
    }

    pub fn get_performance_summary(&self, mode_filter: Option<&str>, strategy_filter: Option<&str>) -> anyhow::Result<PerformanceSummary> {
        let conn = self.conn.lock().unwrap();
        let mut sql = "SELECT id, trade_date, code, name, mode, strategy_name, price, pct, score, best_board, reason, extra_json, next_1d_pct, next_5d_pct, next_10d_pct FROM screen_results WHERE 1=1".to_string();
        if mode_filter.is_some() {
            sql.push_str(" AND mode = ?1");
        }
        if strategy_filter.is_some() {
            sql.push_str(if mode_filter.is_some() {
                " AND strategy_name = ?2"
            } else {
                " AND strategy_name = ?1"
            });
        }
        sql.push_str(" ORDER BY trade_date DESC, score DESC");

        let mut stmt = conn.prepare(&sql)?;
        let mapper = |r: &rusqlite::Row<'_>| -> rusqlite::Result<PerfItemRow> {
            let extra_str: String = r.get(11)?;
            let extra = serde_json::from_str::<StockPickRow>(&extra_str).ok();
            Ok(PerfItemRow {
                id: r.get(0)?,
                trade_date: r.get(1)?,
                code: r.get(2)?,
                name: r.get(3)?,
                mode: r.get(4)?,
                strategy_name: r.get(5)?,
                entry_price: r.get(6)?,
                entry_pct: r.get(7)?,
                score: r.get(8)?,
                best_board: r.get(9)?,
                start_type: extra.as_ref().and_then(|e| e.start_type.clone()),
                signals: extra.map(|e| e.signals).unwrap_or_default(),
                next_1d_pct: r.get(12)?,
                next_5d_pct: r.get(13)?,
                next_10d_pct: r.get(14)?,
                reason: r.get(10)?,
            })
        };

        let items = match (mode_filter, strategy_filter) {
            (Some(m), Some(s)) => stmt.query_map(params![m, s], mapper)?.collect::<Result<Vec<_>, _>>()?,
            (Some(m), None) => stmt.query_map(params![m], mapper)?.collect::<Result<Vec<_>, _>>()?,
            (None, Some(s)) => stmt.query_map(params![s], mapper)?.collect::<Result<Vec<_>, _>>()?,
            (None, None) => stmt.query_map([], mapper)?.collect::<Result<Vec<_>, _>>()?,
        };

        fn calc_stats<'a, I: Iterator<Item = f64>>(vals: I) -> (usize, f64, f64, f64) {
            let v: Vec<f64> = vals.collect();
            if v.is_empty() {
                return (0, 0.0, 0.0, 0.0);
            }
            let wins = v.iter().filter(|&&x| x > 0.0).count();
            let win_rate = wins as f64 / v.len() as f64 * 100.0;
            let avg = v.iter().sum::<f64>() / v.len() as f64;
            let pos_sum: f64 = v.iter().filter(|&&x| x > 0.0).sum();
            let neg_sum: f64 = v.iter().filter(|&&x| x < 0.0).map(|x| x.abs()).sum();
            let pf = if neg_sum > 1e-6 {
                pos_sum / neg_sum
            } else if pos_sum > 0.0 {
                9.99
            } else {
                0.0
            };
            (v.len(), win_rate, avg, pf)
        }

        let (filled_1d, win_rate_1d, avg_1d, profit_factor_1d) =
            calc_stats(items.iter().filter_map(|x| x.next_1d_pct));
        let (filled_5d, win_rate_5d, avg_5d, profit_factor_5d) =
            calc_stats(items.iter().filter_map(|x| x.next_5d_pct));
        let (filled_10d, win_rate_10d, avg_10d, _) =
            calc_stats(items.iter().filter_map(|x| x.next_10d_pct));

        let mut by_strat_map: HashMap<String, Vec<&PerfItemRow>> = HashMap::new();
        for it in &items {
            by_strat_map.entry(it.strategy_name.clone()).or_default().push(it);
        }
        let mut by_strategy = Vec::new();
        for (sname, grp) in by_strat_map {
            let (_, wr1, a1, _) = calc_stats(grp.iter().filter_map(|x| x.next_1d_pct));
            let (_, wr5, a5, _) = calc_stats(grp.iter().filter_map(|x| x.next_5d_pct));
            let (_, wr10, a10, _) = calc_stats(grp.iter().filter_map(|x| x.next_10d_pct));
            by_strategy.push(StrategyPerfStat {
                strategy_name: sname,
                count: grp.len(),
                win_rate_1d: wr1,
                avg_1d: a1,
                win_rate_5d: wr5,
                avg_5d: a5,
                win_rate_10d: wr10,
                avg_10d: a10,
            });
        }
        by_strategy.sort_by(|a, b| b.count.cmp(&a.count));

        // 5日收益分布分桶
        let bins = [
            ("<-10%", f64::NEG_INFINITY, -10.0),
            ("-10%~-5%", -10.0, -5.0),
            ("-5%~0%", -5.0, 0.0),
            ("0%~5%", 0.0, 5.0),
            ("5%~10%", 5.0, 10.0),
            ("10%~20%", 10.0, 20.0),
            (">20%", 20.0, f64::INFINITY),
        ];
        let mut distribution_5d = Vec::new();
        for (label, lo, hi) in bins {
            let c = items
                .iter()
                .filter_map(|x| x.next_5d_pct)
                .filter(|&v| v >= lo && v < hi)
                .count();
            distribution_5d.push(ReturnDistBin {
                label: label.to_string(),
                count: c,
            });
        }

        Ok(PerformanceSummary {
            total_picks: items.len(),
            filled_1d,
            win_rate_1d,
            avg_1d,
            profit_factor_1d,
            filled_5d,
            win_rate_5d,
            avg_5d,
            profit_factor_5d,
            filled_10d,
            win_rate_10d,
            avg_10d,
            by_strategy,
            distribution_5d,
            items,
        })
    }

    // ------------------------------------------------------------ 自选观察池
    pub fn list_watchlist_groups(&self) -> anyhow::Result<Vec<WatchlistGroup>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT g.id, g.name, g.sort_order, COUNT(i.id)
             FROM watchlist_groups g
             LEFT JOIN watchlist_items i ON i.group_id = g.id
             GROUP BY g.id
             ORDER BY g.sort_order ASC, g.id ASC",
        )?;
        let out = stmt
            .query_map([], |r| {
                Ok(WatchlistGroup {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    sort_order: r.get(2)?,
                    item_count: r.get::<_, i64>(3)? as usize,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(out)
    }

    pub fn create_watchlist_group(&self, name: &str) -> anyhow::Result<i64> {
        let conn = self.conn.lock().unwrap();
        let max_sort: i64 = conn
            .query_row("SELECT COALESCE(MAX(sort_order), 0) FROM watchlist_groups", [], |r| r.get(0))?;
        conn.execute(
            "INSERT INTO watchlist_groups (name, sort_order) VALUES (?1, ?2)",
            params![name.trim(), max_sort + 1],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn delete_watchlist_group(&self, group_id: i64) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM watchlist_groups WHERE id = ?1", params![group_id])?;
        Ok(())
    }

    pub fn list_watchlist_items(&self, group_id: Option<i64>) -> anyhow::Result<Vec<WatchlistItem>> {
        let conn = self.conn.lock().unwrap();
        let sql = if group_id.is_some() {
            "SELECT i.id, i.group_id, g.name, i.code, i.name, i.added_price, i.current_price, i.current_pct, i.note, i.added_date
             FROM watchlist_items i JOIN watchlist_groups g ON i.group_id = g.id
             WHERE i.group_id = ?1 ORDER BY i.id DESC"
        } else {
            "SELECT i.id, i.group_id, g.name, i.code, i.name, i.added_price, i.current_price, i.current_pct, i.note, i.added_date
             FROM watchlist_items i JOIN watchlist_groups g ON i.group_id = g.id
             ORDER BY g.sort_order ASC, i.id DESC"
        };
        let mut stmt = conn.prepare(sql)?;
        let mapper = |r: &rusqlite::Row<'_>| -> rusqlite::Result<WatchlistItem> {
            let added: f64 = r.get(5)?;
            let cur: Option<f64> = r.get(6)?;
            let since = cur.and_then(|c| {
                if added > 0.0 {
                    Some((c / added - 1.0) * 100.0)
                } else {
                    None
                }
            });
            Ok(WatchlistItem {
                id: r.get(0)?,
                group_id: r.get(1)?,
                group_name: r.get(2)?,
                code: r.get(3)?,
                name: r.get(4)?,
                added_price: added,
                current_price: cur,
                current_pct: r.get(7)?,
                since_add_pct: since,
                note: r.get(8)?,
                added_date: r.get(9)?,
            })
        };
        let out = if let Some(gid) = group_id {
            stmt.query_map(params![gid], mapper)?.collect::<Result<Vec<_>, _>>()?
        } else {
            stmt.query_map([], mapper)?.collect::<Result<Vec<_>, _>>()?
        };
        Ok(out)
    }

    pub fn add_watchlist_item(
        &self,
        group_id: i64,
        code: &str,
        name: &str,
        price: f64,
        pct: Option<f64>,
        note: &str,
    ) -> anyhow::Result<()> {
        let today = Local::now().format("%Y-%m-%d").to_string();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO watchlist_items (group_id, code, name, added_price, current_price, current_pct, note, added_date)
             VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?6, ?7)
             ON CONFLICT(group_id, code) DO UPDATE SET
               name = CASE WHEN excluded.name != '' THEN excluded.name ELSE watchlist_items.name END,
               current_price = excluded.current_price,
               current_pct = COALESCE(excluded.current_pct, watchlist_items.current_pct),
               note = CASE WHEN excluded.note != '' THEN excluded.note ELSE watchlist_items.note END",
            params![group_id, code, name, price, pct, note, today],
        )?;
        Ok(())
    }

    pub fn update_watchlist_note(&self, id: i64, note: &str) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE watchlist_items SET note = ?2 WHERE id = ?1",
            params![id, note],
        )?;
        Ok(())
    }

    pub fn update_watchlist_quotes(&self, quotes: &HashMap<String, (String, f64, f64)>) -> anyhow::Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "UPDATE watchlist_items SET
                   name = CASE WHEN ?2 != '' THEN ?2 ELSE name END,
                   current_price = ?3,
                   current_pct = ?4
                 WHERE code = ?1",
            )?;
            for (code, (name, price, pct)) in quotes {
                stmt.execute(params![code, name, price, pct])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn remove_watchlist_item(&self, id: i64) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM watchlist_items WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ------------------------------------------------------------ 任务日志与总览
    pub fn log_job(&self, trigger_type: &str, status: &str, summary: &str, started_at: &str) -> anyhow::Result<()> {
        let finished_at = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO job_logs (trigger_type, status, summary, started_at, finished_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![trigger_type, status, summary, started_at, finished_at],
        )?;
        Ok(())
    }

    pub fn list_job_logs(&self, limit: usize) -> anyhow::Result<Vec<JobLogEntry>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, trigger_type, status, summary, started_at, finished_at
             FROM job_logs ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit as i64], |r| {
                Ok(JobLogEntry {
                    id: r.get(0)?,
                    trigger_type: r.get(1)?,
                    status: r.get(2)?,
                    summary: r.get(3)?,
                    started_at: r.get(4)?,
                    finished_at: r.get(5)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn has_any_data(&self) -> anyhow::Result<bool> {
        let conn = self.conn.lock().unwrap();
        let c1: i64 = conn.query_row("SELECT COUNT(*) FROM daily_sentiment", [], |r| r.get(0))?;
        let c2: i64 = conn.query_row("SELECT COUNT(*) FROM daily_boards", [], |r| r.get(0))?;
        let c3: i64 = conn.query_row("SELECT COUNT(*) FROM screen_runs", [], |r| r.get(0))?;
        Ok(c1 + c2 + c3 > 0)
    }

    pub fn get_dashboard_overview(&self) -> anyhow::Result<DashboardOverview> {
        let history = self.list_sentiments(60)?;
        let latest_sentiment = history.first().cloned();
        let board_dates = self.list_board_dates()?;
        let latest_trade_date = latest_sentiment
            .as_ref()
            .map(|s| s.trade_date.clone())
            .or_else(|| board_dates.first().cloned());

        let (latest_boards_concept, latest_boards_industry) = if let Some(ref d) = board_dates.first() {
            (
                self.list_boards(Some(d), Some("概念"))?,
                self.list_boards(Some(d), Some("行业"))?,
            )
        } else {
            (vec![], vec![])
        };

        let hotspots = self.compute_hotspots()?;
        let has_data = self.has_any_data()?;

        Ok(DashboardOverview {
            latest_sentiment,
            sentiment_history: history.into_iter().rev().collect(), // 升序供折线图
            latest_boards_concept,
            latest_boards_industry,
            hotspots,
            has_data,
            latest_trade_date,
        })
    }

    pub fn backup_to(&self, dest: &Path) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        drop(conn);
        std::fs::copy(&self.db_path, dest)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(name: &str) -> Database {
        let dir = std::env::temp_dir().join(format!("wuxing_db_test_{}_{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("test.db");
        Database::open_at(&db_path, &dir.to_string_lossy()).unwrap()
    }

    #[test]
    fn test_hotspot_lifecycle_and_locked_sentiment() {
        let db = temp_db("hotspot");
        // Day 1 & Day 2 & Day 3 consecutive hits for "AI算力"
        for (day, rank_ai, pct_ai) in [("2026-12-10", 5, 2.1), ("2026-12-11", 3, 3.4), ("2026-12-14", 1, 4.5)] {
            db.replace_daily_boards(
                day,
                &[
                    DailyBoardRow {
                        trade_date: day.to_string(),
                        board_type: "概念".to_string(),
                        rank: rank_ai,
                        board_name: "AI算力".to_string(),
                        pct: pct_ai,
                        amount: 1e10,
                        main_net: None,
                        leader_stock: String::new(),
                        data_source: "test".to_string(),
                    },
                    DailyBoardRow {
                        trade_date: day.to_string(),
                        board_type: "概念".to_string(),
                        rank: 2,
                        board_name: if day == "2026-12-14" { "机器人" } else { "低空经济" }.to_string(),
                        pct: 2.0,
                        amount: 8e9,
                        main_net: None,
                        leader_stock: String::new(),
                        data_source: "test".to_string(),
                    },
                ],
            )
            .unwrap();
        }

        let hotspots = db.compute_hotspots().unwrap();
        let ai = hotspots.iter().find(|h| h.board_name == "AI算力").unwrap();
        assert_eq!(ai.consecutive_days, 3);
        assert_eq!(ai.total_hits, 3);
        assert_eq!(ai.best_rank, 1);
        assert_eq!(ai.stage, "加速/主升");
        assert_eq!(ai.rank_change_text, "▲2");

        let dropped = hotspots.iter().find(|h| h.board_name == "低空经济").unwrap();
        assert_eq!(dropped.stage, "退潮/掉榜");

        // Test locked sentiment protection
        let manual = DailySentiment {
            trade_date: "2026-12-14".to_string(),
            limit_up: 88,
            limit_down: 3,
            broken_board: 10,
            broken_rate: 10.2,
            max_board: 7,
            up_count: 4000,
            down_count: 1000,
            flat_count: 100,
            total_amount: 1.8e12,
            sentiment_score: 82.0,
            sentiment_label: "亢奋/高潮".to_string(),
            up_ratio: 78.4,
            data_source: "手动精校".to_string(),
            fetched_at: "2026-12-14 16:00:00".to_string(),
            is_locked: true,
            prev_score_diff: None,
        };
        db.upsert_sentiment(&manual, true).unwrap();

        let auto_overwrite = DailySentiment {
            limit_up: 50,
            sentiment_score: 40.0,
            is_locked: false,
            data_source: "自动推算".to_string(),
            ..manual.clone()
        };
        db.upsert_sentiment(&auto_overwrite, false).unwrap();

        let loaded = db.list_sentiments(10).unwrap();
        assert_eq!(loaded[0].limit_up, 88);
        assert!(loaded[0].is_locked);
    }
}
