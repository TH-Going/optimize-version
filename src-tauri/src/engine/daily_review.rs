use crate::db::Database;
use crate::engine::factor::run_factor_screener;
use crate::engine::indicators::{calc_limit_down_price, calc_limit_up_price};
use crate::engine::patterns::{backfill_all_returns, run_pattern_screener};
use crate::feed::MarketFeed;
use crate::models::{
    AppSettings, DailyBoardRow, DailySentiment, FactorWeights, PatternConfig, ScreenerRequest,
};
use crate::tdx_local::{is_a_share_all, is_a_share_hs, TdxLocal};
use chrono::Local;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

pub fn sentiment_score_and_label(limit_up: i64, limit_down: i64, broken_rate: f64) -> (f64, String) {
    let raw = 50.0
        + (limit_up as f64 / 10.0).min(20.0)
        - (limit_down as f64 / 5.0).min(20.0)
        - (broken_rate / 5.0).min(15.0);
    let score = raw.round().clamp(0.0, 100.0);
    let label = if score < 30.0 {
        "偏弱/退潮"
    } else if score < 45.0 {
        "分歧"
    } else if score < 65.0 {
        "修复/回暖"
    } else if score < 80.0 {
        "活跃"
    } else {
        "亢奋/高潮"
    };
    (score, label.to_string())
}

/// 通过通达信本地全市场个股日线推算情绪（含 ST 5% / 双创 20% / 北交 30% + Half-Up 精确舍入）
fn compute_local_sentiment(tdx: &TdxLocal, target_date: &str) -> Option<DailySentiment> {
    let names = tdx.names_map();
    let codes = tdx.list_local_codes(true);
    if codes.is_empty() {
        return None;
    }

    struct StockDayStat {
        is_hs: bool,
        up: bool,
        down: bool,
        flat: bool,
        amount: f64,
        is_zt: bool,
        is_dt: bool,
        is_broken: bool,
        streak: i64,
    }

    let stats: Vec<StockDayStat> = codes
        .par_iter()
        .filter_map(|code| {
            let p = tdx.day_path(code);
            let bars = tdx.read_day_file(&p, Some(15));
            if bars.len() < 2 {
                return None;
            }
            let cur = &bars[bars.len() - 1];
            let prev = &bars[bars.len() - 2];
            if cur.date != target_date || prev.close <= 0.0 {
                return None;
            }
            let name = names.get(code).map(|s| s.as_str()).unwrap_or("");
            let zt_p = calc_limit_up_price(prev.close, code, name);
            let dt_p = calc_limit_down_price(prev.close, code, name);

            let is_zt = cur.close >= zt_p - 0.005;
            let is_dt = cur.close <= dt_p + 0.005;
            let is_broken = !is_zt && cur.high >= zt_p - 0.005;

            let mut streak = 0i64;
            if is_zt {
                streak = 1;
                for idx in (1..bars.len() - 1).rev() {
                    let c_bar = &bars[idx];
                    let p_bar = &bars[idx - 1];
                    if p_bar.close <= 0.0 {
                        break;
                    }
                    let zp = calc_limit_up_price(p_bar.close, code, name);
                    if c_bar.close >= zp - 0.005 {
                        streak += 1;
                    } else {
                        break;
                    }
                }
            }

            let is_hs = is_a_share_hs(code);
            let up = cur.close > prev.close + 1e-6;
            let down = cur.close < prev.close - 1e-6;
            let flat = !up && !down;

            Some(StockDayStat {
                is_hs,
                up,
                down,
                flat,
                amount: cur.amount,
                is_zt,
                is_dt,
                is_broken,
                streak,
            })
        })
        .collect();

    if stats.is_empty() {
        return None;
    }

    let mut limit_up = 0i64;
    let mut limit_down = 0i64;
    let mut broken_board = 0i64;
    let mut max_board = 0i64;
    let mut up_count = 0i64;
    let mut down_count = 0i64;
    let mut flat_count = 0i64;
    let mut total_amount = 0.0f64;

    for s in stats {
        if s.is_zt {
            limit_up += 1;
            if s.streak > max_board {
                max_board = s.streak;
            }
        }
        if s.is_dt {
            limit_down += 1;
        }
        if s.is_broken {
            broken_board += 1;
        }
        if s.is_hs {
            if s.up {
                up_count += 1;
            } else if s.down {
                down_count += 1;
            } else if s.flat {
                flat_count += 1;
            }
            total_amount += s.amount;
        }
    }

    let denom = limit_up + broken_board;
    let broken_rate = if denom > 0 {
        (broken_board as f64 / denom as f64 * 100.0 * 100.0).round() / 100.0
    } else {
        0.0
    };
    let (score, label) = sentiment_score_and_label(limit_up, limit_down, broken_rate);
    let total_hs = up_count + down_count;
    let up_ratio = if total_hs > 0 {
        (up_count as f64 / total_hs as f64 * 100.0 * 10.0).round() / 10.0
    } else {
        0.0
    };

    Some(DailySentiment {
        trade_date: target_date.to_string(),
        limit_up,
        limit_down,
        broken_board,
        broken_rate,
        max_board,
        up_count,
        down_count,
        flat_count,
        total_amount,
        sentiment_score: score,
        sentiment_label: label,
        up_ratio,
        data_source: "通达信(本地日线)".to_string(),
        fetched_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        is_locked: false,
        prev_score_diff: None,
    })
}

/// 纯在线闭环推算市场情绪（新浪全 A 快照 + 涨停股近 15 日 K 线推算最高连板）
async fn compute_online_sentiment(
    feed: &MarketFeed,
    cancel: &CancellationToken,
) -> anyhow::Result<DailySentiment> {
    let snap = feed.fetch_snapshot(true, true, Some(cancel)).await;
    if snap.is_empty() {
        anyhow::bail!("在线全市场快照为空，无法生成当日情绪");
    }

    let mut limit_up_codes = Vec::new();
    let mut limit_up = 0i64;
    let mut limit_down = 0i64;
    let mut broken_board = 0i64;
    let mut up_count = 0i64;
    let mut down_count = 0i64;
    let mut flat_count = 0i64;
    let mut total_amount = 0.0f64;

    for s in &snap {
        if !is_a_share_all(&s.code) {
            continue;
        }
        let prev_c = s.prev_close.unwrap_or_else(|| {
            if (1.0 + s.pct / 100.0).abs() > 1e-6 {
                s.price / (1.0 + s.pct / 100.0)
            } else {
                s.price
            }
        });
        let zt_p = calc_limit_up_price(prev_c, &s.code, &s.name);
        let dt_p = calc_limit_down_price(prev_c, &s.code, &s.name);
        let is_zt = s.price >= zt_p - 0.005;
        let is_dt = s.price <= dt_p + 0.005;
        let is_broken = !is_zt && s.high.map(|h| h >= zt_p - 0.005).unwrap_or(false);

        if is_zt {
            limit_up += 1;
            limit_up_codes.push((s.code.clone(), s.name.clone()));
        }
        if is_dt {
            limit_down += 1;
        }
        if is_broken {
            broken_board += 1;
        }

        if is_a_share_hs(&s.code) {
            if s.pct > 0.0001 {
                up_count += 1;
            } else if s.pct < -0.0001 {
                down_count += 1;
            } else {
                flat_count += 1;
            }
            total_amount += s.amount;
        }
    }

    // 针对涨停个股抽样/全量查近 15 日 K 线计算最高连板（上限 80 只防止过高请求）
    let mut max_board = if limit_up > 0 { 1 } else { 0 };
    let mut trade_date = Local::now().format("%Y-%m-%d").to_string();
    for (idx, (code, name)) in limit_up_codes.into_iter().take(80).enumerate() {
        if cancel.is_cancelled() {
            break;
        }
        let kl = feed.fetch_kline_net(&code, 18, true, Some(cancel)).await;
        if kl.len() >= 2 {
            if idx == 0 {
                if let Some(last) = kl.last() {
                    trade_date = last.date.clone();
                }
            }
            let mut streak = 0i64;
            for i in (1..kl.len()).rev() {
                if kl[i - 1].close <= 0.0 {
                    break;
                }
                let zp = calc_limit_up_price(kl[i - 1].close, &code, &name);
                if kl[i].close >= zp - 0.005 {
                    streak += 1;
                } else {
                    break;
                }
            }
            if streak > max_board {
                max_board = streak;
            }
        }
    }

    let denom = limit_up + broken_board;
    let broken_rate = if denom > 0 {
        (broken_board as f64 / denom as f64 * 100.0 * 100.0).round() / 100.0
    } else {
        0.0
    };
    let (score, label) = sentiment_score_and_label(limit_up, limit_down, broken_rate);
    let total_hs = up_count + down_count;
    let up_ratio = if total_hs > 0 {
        (up_count as f64 / total_hs as f64 * 100.0 * 10.0).round() / 10.0
    } else {
        0.0
    };

    Ok(DailySentiment {
        trade_date,
        limit_up,
        limit_down,
        broken_board,
        broken_rate,
        max_board,
        up_count,
        down_count,
        flat_count,
        total_amount,
        sentiment_score: score,
        sentiment_label: label,
        up_ratio,
        data_source: "新浪/腾讯(纯在线)".to_string(),
        fetched_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        is_locked: false,
        prev_score_diff: None,
    })
}

/// 一键执行每日复盘闭环（板块榜 + 情绪 + 可选形态/五因子选股 + 历史收益回填）
pub async fn run_daily_pipeline<F>(
    db: &Database,
    feed: Arc<MarketFeed>,
    tdx: Option<Arc<TdxLocal>>,
    settings: &AppSettings,
    run_mode: &str, // "all" | "boards" | "pattern" | "factor"
    trigger_type: &str,
    cancel: &CancellationToken,
    mut on_progress: F,
) -> anyhow::Result<String>
where
    F: FnMut(f64, &str, Option<&str>),
{
    let started_at = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let mut summary_bits = Vec::new();

    // 1. 板块榜与情绪闭环
    if matches!(run_mode, "all" | "boards") {
        on_progress(5.0, "采集每日板块涨幅榜与市场情绪…", Some("开始采集今日板块榜与情绪"));
        let today = Local::now().format("%Y-%m-%d").to_string();
        let mut trade_date = today.clone();
        let mut board_rows: Vec<DailyBoardRow> = Vec::new();

        // 优先本地通达信当日板块指数
        if let Some(ref local) = tdx {
            if let Some((dt, inds, cons)) = local.local_board_top10() {
                if dt == today || !inds.is_empty() {
                    trade_date = dt;
                    board_rows.extend(inds);
                    board_rows.extend(cons);
                    on_progress(
                        15.0,
                        "通达信本地板块榜采集完成",
                        Some(&format!("本地板块榜（{}）：{} 条", trade_date, board_rows.len())),
                    );
                }
            }
        }

        // 无本地或非当日时使用新浪板块榜
        if board_rows.is_empty() {
            let mut cons = feed.fetch_board_list("class", Some(cancel)).await;
            let mut inds = feed.fetch_board_list("hangye", Some(cancel)).await;
            cons.sort_by(|a, b| b.pct.partial_cmp(&a.pct).unwrap_or(std::cmp::Ordering::Equal));
            inds.sort_by(|a, b| b.pct.partial_cmp(&a.pct).unwrap_or(std::cmp::Ordering::Equal));

            for (i, b) in inds.into_iter().take(10).enumerate() {
                board_rows.push(DailyBoardRow {
                    trade_date: trade_date.clone(),
                    board_type: "行业".to_string(),
                    rank: (i + 1) as i64,
                    board_name: b.name,
                    pct: (b.pct * 100.0).round() / 100.0,
                    amount: b.amount,
                    main_net: None,
                    leader_stock: b.leader,
                    data_source: "新浪财经(在线)".to_string(),
                });
            }
            for (i, b) in cons.into_iter().take(10).enumerate() {
                board_rows.push(DailyBoardRow {
                    trade_date: trade_date.clone(),
                    board_type: "概念".to_string(),
                    rank: (i + 1) as i64,
                    board_name: b.name,
                    pct: (b.pct * 100.0).round() / 100.0,
                    amount: b.amount,
                    main_net: None,
                    leader_stock: b.leader,
                    data_source: "新浪财经(在线)".to_string(),
                });
            }
        }

        if !board_rows.is_empty() {
            db.replace_daily_boards(&trade_date, &board_rows)?;
            summary_bits.push(format!("板块榜 {} 条", board_rows.len()));
        }

        // 情绪推算
        on_progress(22.0, "计算市场情绪与涨跌停广度…", None);
        let sentiment = if let Some(ref local) = tdx {
            if let Some(local_s) = compute_local_sentiment(local, &trade_date) {
                local_s
            } else {
                compute_online_sentiment(&feed, cancel).await?
            }
        } else {
            compute_online_sentiment(&feed, cancel).await?
        };
        db.upsert_sentiment(&sentiment, false)?;
        summary_bits.push(format!(
            "情绪 {:.0}分({}) 涨停{} 跌停{} 炸板{}",
            sentiment.sentiment_score,
            sentiment.sentiment_label,
            sentiment.limit_up,
            sentiment.limit_down,
            sentiment.broken_board
        ));
    }

    // 读取预设配置用于无界面选股
    let profiles = db.list_profiles(None)?;
    let default_weights = profiles
        .iter()
        .find(|p| p.kind == "factor" && p.name == settings.default_preset)
        .and_then(|p| serde_json::from_str::<FactorWeights>(&p.config_json).ok())
        .unwrap_or_default();
    let default_pattern = profiles
        .iter()
        .find(|p| p.kind == "pattern")
        .and_then(|p| serde_json::from_str::<PatternConfig>(&p.config_json).ok())
        .unwrap_or_default();

    // 2. 形态选股
    if matches!(run_mode, "all" | "pattern") && !cancel.is_cancelled() {
        let req = ScreenerRequest {
            mode: "pattern".to_string(),
            strategy_name: "放量回调止跌".to_string(),
            weights: default_weights.clone(),
            pattern_cfg: default_pattern.clone(),
            top_n: settings.top_n,
            candidate_pool: settings.candidate_pool,
            min_float_cap_yi: settings.min_float_cap_yi,
            max_float_cap_yi: settings.max_float_cap_yi,
            min_amount_wan: settings.min_amount_wan,
            exclude_st: settings.exclude_st,
            exclude_limit_up: settings.exclude_limit_up,
            allow_loss: settings.allow_loss,
            max_gain_5d: settings.max_gain_5d,
            require_hot: settings.require_hot,
            kline_source: settings.kline_source.clone(),
            client_block: String::new(),
            concept_boards: settings.concept_boards,
            industry_boards: settings.industry_boards,
            force_refresh: false,
            save_run: true,
        };
        let res = run_pattern_screener(
            feed.clone(),
            tdx.clone(),
            &req,
            &settings.client_config_dir,
            cancel,
            |p, m, l| on_progress(30.0 + p * 0.30, m, l),
        )
        .await?;
        let params_json = serde_json::to_string(&req)?;
        db.save_screener_run(&res, &params_json)?;
        summary_bits.push(format!("形态命中 {}/{} 只", res.rows.len(), res.total_matched));
    }

    // 3. 五因子选股
    if matches!(run_mode, "all" | "factor") && !cancel.is_cancelled() {
        let req = ScreenerRequest {
            mode: "factor".to_string(),
            strategy_name: settings.default_preset.clone(),
            weights: default_weights,
            pattern_cfg: default_pattern,
            top_n: settings.top_n,
            candidate_pool: settings.candidate_pool,
            min_float_cap_yi: settings.min_float_cap_yi,
            max_float_cap_yi: settings.max_float_cap_yi,
            min_amount_wan: settings.min_amount_wan,
            exclude_st: settings.exclude_st,
            exclude_limit_up: settings.exclude_limit_up,
            allow_loss: settings.allow_loss,
            max_gain_5d: settings.max_gain_5d,
            require_hot: settings.require_hot,
            kline_source: settings.kline_source.clone(),
            client_block: String::new(),
            concept_boards: settings.concept_boards,
            industry_boards: settings.industry_boards,
            force_refresh: false,
            save_run: true,
        };
        let res = run_factor_screener(
            feed.clone(),
            tdx.clone(),
            &req,
            &settings.client_config_dir,
            cancel,
            |p, m, l| on_progress(62.0 + p * 0.30, m, l),
        )
        .await?;
        let params_json = serde_json::to_string(&req)?;
        db.save_screener_run(&res, &params_json)?;
        summary_bits.push(format!("五因子选股 {} 只", res.rows.len()));
    }

    // 4. 历史选股收益回填
    on_progress(95.0, "回填历史选股次日/5日/10日涨幅…", None);
    let filled = backfill_all_returns(db, &feed, tdx.as_deref()).await.unwrap_or(0);
    if filled > 0 {
        summary_bits.push(format!("回填收益 {} 条", filled));
    }

    let summary = summary_bits.join(" · ");
    db.log_job(trigger_type, "success", &summary, &started_at)?;
    on_progress(100.0, "每日复盘闭环完成", Some(&summary));
    Ok(summary)
}

#[allow(dead_code)]
fn _unused(_: HashMap<String, i64>) {}
