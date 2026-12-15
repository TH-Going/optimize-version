use crate::engine::indicators::{
    best_board_name, clamp, ma, macd, pct_rank, pct_rank_opt, prepare_market_and_pool, rsi, PoolStock,
};
use crate::feed::MarketFeed;
use crate::models::{KlineBar, ScreenerRequest, ScreenerRunResult, StockPickRow};
use crate::tdx_local::TdxLocal;
use chrono::Local;
use std::collections::HashMap;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
struct TrendDetail {
    ma20: Option<f64>,
    ma60: Option<f64>,
    dif: Option<f64>,
    dea: Option<f64>,
    t3: f64,
    rsi: Option<f64>,
    dist_high: f64,
}

fn calc_trend_raw(kl: &[KlineBar]) -> (f64, TrendDetail) {
    let closes: Vec<f64> = kl.iter().map(|b| b.close).collect();
    let vols: Vec<f64> = kl.iter().map(|b| b.vol).collect();
    let n = closes.len();
    let c = closes[n - 1];
    let ma20 = ma(&closes, 20);
    let ma60 = ma(&closes, 60);
    let macd_res = macd(&closes);
    let (dif, dea, _) = macd_res
        .map(|(d, da, h)| (Some(d), Some(da), Some(h)))
        .unwrap_or((None, None, None));

    let high20 = if n > 21 {
        closes[n - 21..n - 1].iter().copied().fold(0.0, f64::max)
    } else {
        closes[..n - 1].iter().copied().fold(0.0, f64::max)
    };
    let high60 = closes[n.saturating_sub(60)..]
        .iter()
        .copied()
        .fold(0.0, f64::max);

    let prev5_vol_avg = if n >= 6 {
        vols[n - 6..n - 1].iter().sum::<f64>() / 5.0
    } else {
        0.0
    };
    let vol_ratio = if prev5_vol_avg > 0.0 {
        vols[n - 1] / prev5_vol_avg
    } else {
        1.0
    };
    let rsi_val = rsi(&closes, 14);
    let gain60 = if n >= 61 && closes[n - 61] > 0.0 {
        c / closes[n - 61] - 1.0
    } else {
        0.0
    };

    let t1 = if ma20.map(|m| c > m).unwrap_or(false) { 1.0 } else { 0.0 };
    let t2 = if matches!((ma20, ma60), (Some(m20), Some(m60)) if m20 > m60) {
        1.0
    } else {
        0.0
    };
    let t3 = if high20 > 0.0 {
        clamp((c / high20 - 1.0) * 8.0, 0.0, 1.0)
    } else {
        0.0
    };
    let t4 = if matches!((dif, dea), (Some(d), Some(da)) if d > da && d > 0.0) {
        1.0
    } else {
        0.0
    };
    let t5 = clamp((vol_ratio - 0.9) / 1.6, 0.0, 1.0);
    let t6 = clamp(gain60 / 0.45, 0.0, 1.0) * if gain60 > 0.9 { 0.4 } else { 1.0 };
    let t7 = if matches!(rsi_val, Some(rv) if (50.0..=78.0).contains(&rv)) {
        1.0
    } else {
        0.0
    };
    let dist_high = if high60 > 0.0 {
        (c / high60 - 1.0) * 100.0
    } else {
        0.0
    };

    let raw = 0.20 * t1 + 0.16 * t2 + 0.20 * t3 + 0.14 * t4 + 0.12 * t5 + 0.12 * t6 + 0.06 * t7;
    (
        raw,
        TrendDetail {
            ma20,
            ma60,
            dif,
            dea,
            t3,
            rsi: rsi_val,
            dist_high,
        },
    )
}

pub async fn run_factor_screener<F>(
    feed: Arc<MarketFeed>,
    tdx: Option<Arc<TdxLocal>>,
    req: &ScreenerRequest,
    client_config_dir: &str,
    cancel: &CancellationToken,
    mut on_progress: F,
) -> anyhow::Result<ScreenerRunResult>
where
    F: FnMut(f64, &str, Option<&str>),
{
    let mut market = prepare_market_and_pool(
        &feed,
        tdx.as_deref(),
        req,
        client_config_dir,
        cancel,
        |p, m, l| on_progress(p, m, l),
    )
    .await?;

    if market.pool.is_empty() {
        return Ok(ScreenerRunResult {
            run_id: None,
            trade_date: Local::now().format("%Y-%m-%d").to_string(),
            created_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            mode: "factor".to_string(),
            strategy_name: req.strategy_name.clone(),
            snap_count: market.snap_count,
            pool_count: 0,
            total_matched: 0,
            up_count: market.up_count,
            down_count: market.down_count,
            limit_up_count: market.limit_up_count,
            limit_down_count: market.limit_down_count,
            market_amount_yi: market.market_amount_yi,
            kline_mode_used: if tdx.is_some() && req.kline_source != "net" {
                "tdx+net".to_string()
            } else {
                "net".to_string()
            },
            hot_concepts: market.hot_concepts,
            hot_industries: market.hot_industries,
            rows: vec![],
        });
    }

    // 阶段一：横截面初筛
    let w_sum = (req.weights.theme
        + req.weights.flow
        + req.weights.trend
        + req.weights.quality
        + req.weights.risk)
        .max(1e-6);
    let wt = req.weights.theme / w_sum;
    let wf = req.weights.flow / w_sum;
    let wtr = req.weights.trend / w_sum;
    let wq = req.weights.quality / w_sum;
    let wr = req.weights.risk / w_sum;

    let flow_abs_r = pct_rank_opt(&market.pool.iter().map(|s| Some(s.flow_abs)).collect::<Vec<_>>());
    let flow_ratio_r = pct_rank_opt(&market.pool.iter().map(|s| s.main_ratio).collect::<Vec<_>>());

    for (i, s) in market.pool.iter_mut().enumerate() {
        let cs = s.concepts.iter().map(|c| c.heat).fold(0.0, f64::max);
        let is_ = s.industries.iter().map(|c| c.heat).fold(0.0, f64::max);
        let matched = !s.concepts.is_empty() || !s.industries.is_empty();
        let th = if matched { 0.65 * cs + 0.35 * is_ } else { 50.0 };
        let fl = 0.6 * flow_abs_r[i] + 0.4 * flow_ratio_r[i];

        let pe_s = match s.snap.pe {
            Some(pe) if pe > 0.0 => 100.0 * (1.0 - clamp(pe / 80.0, 0.0, 1.0)),
            _ => 30.0,
        };
        let pb_s = match s.snap.pb {
            Some(pb) => 100.0 * (1.0 - clamp(pb / 10.0, 0.0, 1.0)),
            None => 40.0,
        };
        let size_s = 100.0
            * (1.0
                - clamp(
                    (s.snap.float_cap.max(1.0) / 1.5e10).log10().abs() / 1.2,
                    0.0,
                    1.0,
                ));
        let q = 0.45 * pe_s + 0.25 * pb_s + 0.30 * size_s;

        let t = s.snap.turnover.unwrap_or(0.0);
        let turn_s = 100.0 * clamp(1.0 - (t - 8.0).abs() / 22.0, 0.0, 1.0);
        let r = 100.0
            * (0.35 * clamp((s.snap.pct + 5.0) / 12.0, 0.0, 1.0)
                + 0.30 * turn_s / 100.0
                + 0.35 * clamp(s.snap.amount / 5e7, 0.0, 1.0));

        s.f_theme_pre = th;
        s.f_flow_pre = fl;
        s.f_quality = q;
        s.f_risk_pre = r;
        s.score_pre = th * wt + fl * wf + q * wq + r * wr * 0.5;
    }

    let pool_count = market.pool.len();
    market.pool.sort_by(|a, b| {
        b.score_pre
            .partial_cmp(&a.score_pre)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let candidates: Vec<PoolStock> = market.pool.into_iter().take(req.candidate_pool).collect();

    on_progress(
        35.0,
        &format!("拉取 {} 只候选股 320 日 K 线与 5 日资金流…", candidates.len()),
        Some(&format!("进入阶段二确认池：{} 只", candidates.len())),
    );

    // 阶段二：并发获取 K 线与近 5 日资金流
    let sem = Arc::new(tokio::sync::Semaphore::new(8));
    let mut handles = Vec::with_capacity(candidates.len());
    for s in candidates {
        let permit = sem.clone();
        let f_ref = feed.clone();
        let tdx_ref = tdx.clone();
        let k_src = req.kline_source.clone();
        let c_tok = cancel.clone();
        handles.push(tokio::spawn(async move {
            let _p = permit.acquire().await.ok()?;
            if c_tok.is_cancelled() {
                return None;
            }
            let (kl, used_tdx) = f_ref
                .fetch_kline_hybrid(
                    tdx_ref.as_deref(),
                    &k_src,
                    &s.snap.code,
                    320,
                    &s.snap.name,
                    Some(&c_tok),
                )
                .await;
            let fh = f_ref.fetch_flow_history(&s.snap.code, 6, Some(&c_tok)).await;
            Some((s, kl, used_tdx, fh))
        }));
    }

    struct Stage2Item {
        stock: PoolStock,
        kl: Vec<KlineBar>,
        flow_5d: f64,
        flow_days_up: usize,
        trend_raw: f64,
        td: TrendDetail,
        gain_5d: f64,
        gain_60d: f64,
    }

    let mut stage2_rows = Vec::new();
    let mut tdx_hits = 0usize;
    let mut net_hits = 0usize;
    let total_h = handles.len().max(1);
    for (idx, h) in handles.into_iter().enumerate() {
        if cancel.is_cancelled() {
            anyhow::bail!("任务已取消");
        }
        if idx % 15 == 0 {
            let p = 35.0 + 50.0 * (idx as f64 / total_h as f64);
            on_progress(p, &format!("确认日K与资金流 {}/{}", idx + 1, total_h), None);
        }
        if let Ok(Some((s, kl, used_tdx, fh))) = h.await {
            if used_tdx {
                tdx_hits += 1;
            } else {
                net_hits += 1;
            }
            if kl.len() < 120 {
                continue; // 兼作次新股过滤
            }
            let n = kl.len();
            let gain_5d = if n >= 6 && kl[n - 6].close > 0.0 {
                (kl[n - 1].close / kl[n - 6].close - 1.0) * 100.0
            } else {
                0.0
            };
            // 修正原版遗漏：让 max_gain_5d 真正生效（排除短期过热暴涨股）
            if req.max_gain_5d > 0.0 && gain_5d > req.max_gain_5d {
                continue;
            }
            let gain_60d = if n >= 61 && kl[n - 61].close > 0.0 {
                (kl[n - 1].close / kl[n - 61].close - 1.0) * 100.0
            } else {
                0.0
            };
            let flow_5d: f64 = fh.iter().take(5).map(|x| x.main).sum();
            let flow_days_up = fh.iter().take(5).filter(|x| x.main > 0.0).count();
            let (trend_raw, td) = calc_trend_raw(&kl);
            stage2_rows.push(Stage2Item {
                stock: s,
                kl,
                flow_5d,
                flow_days_up,
                trend_raw,
                td,
                gain_5d,
                gain_60d,
            });
        }
    }

    if stage2_rows.is_empty() {
        anyhow::bail!("阶段二确认后无符合条件标的（请检查网络或放宽筛选参数）");
    }

    on_progress(88.0, "五因子横截面打分合成…", None);
    let trend_scores = pct_rank(&stage2_rows.iter().map(|r| r.trend_raw).collect::<Vec<_>>());
    let flow_today_r = pct_rank(&stage2_rows.iter().map(|r| r.stock.flow_abs).collect::<Vec<_>>());
    let flow_ratio_r = pct_rank_opt(
        &stage2_rows
            .iter()
            .map(|r| r.stock.main_ratio)
            .collect::<Vec<_>>(),
    );
    let flow5_r = pct_rank(
        &stage2_rows
            .iter()
            .map(|r| r.flow_5d / r.stock.snap.float_cap.max(1.0) * 100.0)
            .collect::<Vec<_>>(),
    );

    let mut picked: Vec<StockPickRow> = Vec::with_capacity(stage2_rows.len());
    for (i, item) in stage2_rows.into_iter().enumerate() {
        let s = &item.stock;
        let f_theme = s.f_theme_pre;
        if req.require_hot && f_theme < 55.0 {
            continue;
        }
        let f_trend = trend_scores[i];
        let f_flow = 0.35 * flow_today_r[i] + 0.30 * flow_ratio_r[i] + 0.35 * flow5_r[i];
        let f_quality = s.f_quality;

        let r_turn = clamp(1.0 - (s.snap.turnover.unwrap_or(0.0) - 10.0).abs() / 30.0, 0.0, 1.0);
        let r_amp = clamp(1.0 - (s.amp - 6.0).max(0.0) / 14.0, 0.0, 1.0);
        let r_gain5 = clamp(1.0 - (item.gain_5d - 10.0).max(0.0) / 30.0, 0.0, 1.0);
        let r_pct = clamp((s.snap.pct + 6.0) / 13.0, 0.0, 1.0);
        let r_amt = clamp(s.snap.amount / 8e7, 0.0, 1.0);
        let f_risk = clamp(
            100.0 * (0.2 * r_turn + 0.2 * r_amp + 0.25 * r_gain5 + 0.15 * r_pct + 0.2 * r_amt),
            0.0,
            100.0,
        );

        let raw_score =
            f_theme * wt + f_flow * wf + f_trend * wtr + f_quality * wq + f_risk * wr;
        let score = (clamp(raw_score * 1.2, 1.0, 99.0) * 10.0).round() / 10.0;

        // 拼接中文理由
        let mut bits = Vec::new();
        if let Some(bc) = s
            .concepts
            .iter()
            .max_by(|a, b| a.heat.partial_cmp(&b.heat).unwrap_or(std::cmp::Ordering::Equal))
        {
            bits.push(format!(
                "题材「{}」热度分 {:.0}（板块涨跌 {:+.1}%）",
                bc.name, bc.heat, bc.pct
            ));
        } else if let Some(bi) = s
            .industries
            .iter()
            .max_by(|a, b| a.heat.partial_cmp(&b.heat).unwrap_or(std::cmp::Ordering::Equal))
        {
            bits.push(format!("行业「{}」热度 {:.0}", bi.name, bi.heat));
        }
        if s.main_net.abs() > 1.0 {
            bits.push(format!(
                "今日主力净流入 {:.2} 亿（占流通市值 {:+.2}%）",
                s.main_net / 1e8,
                s.flow_abs
            ));
        }
        if item.flow_5d.abs() > 1.0 {
            bits.push(format!(
                "近5日主力累计 {:.2} 亿、{}/5 日为净流入",
                item.flow_5d / 1e8,
                item.flow_days_up
            ));
        }
        let mut flags = Vec::new();
        if item.td.ma20.map(|m| s.snap.price > m).unwrap_or(false) {
            flags.push("站上MA20");
        }
        if matches!((item.td.ma20, item.td.ma60), (Some(m20), Some(m60)) if m20 > m60) {
            flags.push("MA20>MA60");
        }
        if item.td.t3 > 0.0 {
            flags.push("突破20日新高");
        }
        if matches!((item.td.dif, item.td.dea), (Some(d), Some(da)) if d > da) {
            flags.push("MACD多头");
        }
        if !flags.is_empty() {
            bits.push(format!("形态：{}", flags.join("、")));
        }
        bits.push(format!(
            "距60日高点 {:.1}%、RSI {:.0}",
            item.td.dist_high,
            item.td.rsi.unwrap_or(0.0)
        ));
        let pe_str = match s.snap.pe {
            Some(pe) if pe > 0.0 => format!("{:.1}", pe),
            _ => "亏损".to_string(),
        };
        let pb_str = s
            .snap
            .pb
            .map(|pb| format!("{:.2}", pb))
            .unwrap_or_else(|| "-".to_string());
        bits.push(format!(
            "PE {} / PB {} / 流通市值 {:.0} 亿 / 换手 {:.1}%",
            pe_str,
            pb_str,
            s.snap.float_cap / 1e8,
            s.snap.turnover.unwrap_or(0.0)
        ));

        let best_board = best_board_name(&s.concepts, &s.industries);
        let trade_date_guess = item
            .kl
            .last()
            .map(|b| b.date.clone())
            .unwrap_or_else(|| Local::now().format("%Y-%m-%d").to_string());
        let _ = trade_date_guess;

        picked.push(StockPickRow {
            rank: 0,
            code: s.snap.code.clone(),
            name: s.snap.name.clone(),
            price: s.snap.price,
            pct: s.snap.pct,
            score,
            f_theme: f_theme.round(),
            f_flow: f_flow.round(),
            f_trend: f_trend.round(),
            f_quality: f_quality.round(),
            f_risk: f_risk.round(),
            main_net: s.main_net,
            main_ratio: s.main_ratio.unwrap_or(0.0),
            flow_5d: item.flow_5d,
            flow_days_up: item.flow_days_up,
            float_cap: s.snap.float_cap,
            mcap: s.snap.mcap,
            turnover: s.snap.turnover.unwrap_or(0.0),
            amount: s.snap.amount,
            pe: s.snap.pe,
            pb: s.snap.pb,
            gain_5d: item.gain_5d,
            gain_60d: item.gain_60d,
            dist_high_60d: item.td.dist_high,
            rsi14: item.td.rsi,
            best_board,
            concepts: s.concepts.clone(),
            industries: s.industries.clone(),
            reason: bits.join("；"),
            pattern_id: None,
            pattern_name: None,
            pattern_score: None,
            run_start: None,
            run_end: None,
            run_gain: None,
            run_days: None,
            pull_days: None,
            retrace: None,
            shrink: None,
            start_type: None,
            signals: vec![],
            annotation: None,
        });
    }

    picked.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let total_matched = picked.len();
    picked.truncate(req.top_n);
    for (idx, r) in picked.iter_mut().enumerate() {
        r.rank = idx + 1;
    }

    let kline_mode_used = match (tdx_hits > 0, net_hits > 0) {
        (true, false) => "通达信本地".to_string(),
        (true, true) => format!("混合(本地{}/网络{})", tdx_hits, net_hits),
        (false, _) => "纯在线(腾讯/新浪)".to_string(),
    };

    let trade_date = Local::now().format("%Y-%m-%d").to_string();
    on_progress(
        100.0,
        "五因子选股完成",
        Some(&format!("候选 {} 只，输出榜单 {} 只（{}）", total_matched, picked.len(), kline_mode_used)),
    );

    Ok(ScreenerRunResult {
        run_id: None,
        trade_date,
        created_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        mode: "factor".to_string(),
        strategy_name: req.strategy_name.clone(),
        snap_count: market.snap_count,
        pool_count,
        total_matched,
        up_count: market.up_count,
        down_count: market.down_count,
        limit_up_count: market.limit_up_count,
        limit_down_count: market.limit_down_count,
        market_amount_yi: market.market_amount_yi,
        kline_mode_used,
        hot_concepts: market.hot_concepts,
        hot_industries: market.hot_industries,
        rows: picked,
    })
}

#[allow(dead_code)]
fn _unused_hashmap_check(_: HashMap<String, f64>) {}
