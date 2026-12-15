use crate::db::Database;
use crate::engine::indicators::{
    best_board_name, calc_limit_up_price, clamp, ma, macd_series, pct_rank, pct_rank_opt,
    prepare_market_and_pool, rsi, PoolStock,
};
use crate::feed::MarketFeed;
use crate::models::{
    ChartMarker, KlineBar, PatternAnnotation, PatternConfig, ScreenerRequest, ScreenerRunResult,
    StockPickRow,
};
use crate::tdx_local::TdxLocal;
use chrono::Local;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub struct PatternMatch {
    pub pattern_id: String,
    pub pattern_name: String,
    pub pattern_score: f64,
    pub run_start: String,
    pub run_end: String,
    pub run_gain: f64,
    pub run_days: usize,
    pub pull_days: usize,
    pub retrace: f64,
    pub shrink: f64,
    pub start_type: String,
    pub signals: Vec<String>,
    pub annotation: PatternAnnotation,
}

fn mean(vals: &[f64]) -> f64 {
    if vals.is_empty() {
        0.0
    } else {
        vals.iter().sum::<f64>() / vals.len() as f64
    }
}

fn hist_up(closes: &[f64]) -> bool {
    if closes.len() < 36 {
        return false;
    }
    let m = macd_series(closes);
    let n = m.len();
    n >= 2 && m[n - 1].2 > m[n - 2].2
}

pub fn pattern_display_name(pid: &str) -> &'static str {
    match pid {
        "pullback_stop" => "放量回调止跌",
        "platform_breakout" => "平台突破放量",
        "ma_pullback" => "均线多头回踩",
        "limit_up_retrace" => "涨停回马枪",
        _ => "放量回调止跌",
    }
}

pub fn detect_pattern(kl: &[KlineBar], code: &str, name: &str, cfg: &PatternConfig) -> Option<PatternMatch> {
    match cfg.pattern_id.as_str() {
        "platform_breakout" => detect_platform_breakout(kl, cfg),
        "ma_pullback" => detect_ma_pullback(kl, cfg),
        "limit_up_retrace" => detect_limit_up_retrace(kl, code, name, cfg),
        _ => detect_pullback_stop(kl, cfg),
    }
}

/// 1. 原版核心：放量回调止跌（大阳/倍量启动 → 一段上涨 → 缩量回调不破前低 → 止跌转强）
pub fn detect_pullback_stop(kl: &[KlineBar], cfg: &PatternConfig) -> Option<PatternMatch> {
    let n = kl.len();
    if n < 70 {
        return None;
    }
    let win = cfg.window.min(n).max(20);
    let kb = &kl[n - win..];
    let m = kb.len();

    let closes: Vec<f64> = kb.iter().map(|b| b.close).collect();
    let highs: Vec<f64> = kb.iter().map(|b| b.high).collect();
    let lows: Vec<f64> = kb.iter().map(|b| b.low).collect();
    let vols: Vec<f64> = kb.iter().map(|b| b.vol).collect();
    let opens: Vec<f64> = kb.iter().map(|b| b.open).collect();

    let mut best: Option<PatternMatch> = None;
    let hi_lo = m.saturating_sub(cfg.max_pull_days + 1).max(1);

    for i2 in (hi_lo..=m - 2).rev() {
        let peak = highs[i2].max(closes[i2]);
        let after_high = highs[i2 + 1..].iter().copied().fold(0.0, f64::max);
        if after_high > peak * 1.012 {
            continue;
        }
        let pull_days = m - 1 - i2;
        if pull_days < cfg.min_pull_days {
            continue;
        }

        let lo_start = i2.saturating_sub(cfg.max_run_days);
        let seg = &lows[lo_start..i2];
        if seg.is_empty() {
            continue;
        }
        let mut base_low = f64::INFINITY;
        let mut base_rel = 0usize;
        for (idx, &v) in seg.iter().enumerate() {
            if v < base_low {
                base_low = v;
                base_rel = idx;
            }
        }
        let base_i = lo_start + base_rel;
        let run_days = i2 - base_i + 1;
        if base_low <= 0.0 || run_days < 3 {
            continue;
        }
        let run_gain = peak / base_low - 1.0;
        if run_gain < cfg.min_run_gain || run_gain > cfg.max_run_gain {
            continue;
        }
        let seg_min = lows[base_i..=i2].iter().copied().fold(f64::INFINITY, f64::min);
        if seg_min < base_low * 0.985 {
            continue;
        }

        // 启动放量：大阳 或 倍量
        let mut big_yang = false;
        let mut vol_surge = false;
        let run_peak_vol = vols[base_i..=i2].iter().copied().fold(0.0, f64::max);
        let pre_start = base_i.saturating_sub(5);
        let pre_vol = mean(&vols[pre_start..base_i]);
        if pre_vol > 0.0 && run_peak_vol >= pre_vol * cfg.vol_mult {
            vol_surge = true;
        }
        for j in (base_i + 1)..=i2 {
            let chg = if closes[j - 1] > 0.0 {
                closes[j] / closes[j - 1] - 1.0
            } else {
                0.0
            };
            let body = (closes[j] - opens[j]).abs() / opens[j].max(1e-6);
            if chg >= cfg.big_body && body >= 0.035 {
                big_yang = true;
            }
        }
        if !big_yang && !vol_surge {
            continue;
        }

        // 回调不破前段
        let mut pull_low = f64::INFINITY;
        let mut pull_low_i = i2 + 1;
        for idx in (i2 + 1)..m {
            if lows[idx] < pull_low {
                pull_low = lows[idx];
                pull_low_i = idx;
            }
        }
        let denom = (peak - base_low).max(1e-6);
        let retrace = (peak - pull_low) / denom;
        if retrace > cfg.max_retrace {
            continue;
        }
        let vol_run = mean(&vols[base_i..=i2]);
        let vol_pull = mean(&vols[i2 + 1..]);
        let shrink = if vol_run > 0.0 { vol_pull / vol_run } else { 1.0 };
        if shrink > cfg.shrink_ratio {
            continue;
        }
        if closes[m - 1] < base_low {
            continue;
        }

        // 5 项止跌信号
        let ma5_now = ma(&closes, 5).unwrap_or(0.0);
        let ma5_prev = if closes.len() >= 6 {
            closes[m - 6..m - 1].iter().sum::<f64>() / 5.0
        } else {
            0.0
        };
        let sig_list = [
            ("不创新低", lows[m - 1] >= pull_low * 0.994),
            ("收盘回升", closes[m - 1] >= closes[m - 2] || closes[m - 1] > opens[m - 1]),
            ("5日线走平上翘", ma5_now >= ma5_prev),
            ("MACD柱回升", hist_up(&closes)),
            ("缩量止跌", vols[m - 1] <= (vol_pull * 0.92).max(1.0)),
        ];
        let signals: Vec<String> = sig_list
            .iter()
            .filter(|x| x.1)
            .map(|x| x.0.to_string())
            .collect();
        if signals.len() < cfg.min_signals {
            continue;
        }

        let s_retrace = 1.0 - retrace / cfg.max_retrace.max(1e-6);
        let s_shrink = 1.0 - shrink.min(1.0);
        let s_signal = (signals.len() as f64 / 5.0).min(1.0);
        let s_gain = (1.0 - (run_gain - 0.25).abs() / 0.30).max(0.0);
        let pat = 100.0 * (0.32 * s_retrace + 0.24 * s_shrink + 0.26 * s_signal + 0.18 * s_gain);

        if best.as_ref().map(|b| pat > b.pattern_score).unwrap_or(true) {
            let start_type = if big_yang { "大阳启动" } else { "倍量启动" }.to_string();
            let markers = vec![
                ChartMarker {
                    date: kb[base_i].date.clone(),
                    position: "belowBar".to_string(),
                    color: "#38BDF8".to_string(),
                    shape: "arrowUp".to_string(),
                    text: format!("启动({:.1}%)", run_gain * 100.0),
                },
                ChartMarker {
                    date: kb[i2].date.clone(),
                    position: "aboveBar".to_string(),
                    color: "#F59E0B".to_string(),
                    shape: "circle".to_string(),
                    text: "高点".to_string(),
                },
                ChartMarker {
                    date: kb[m - 1].date.clone(),
                    position: "belowBar".to_string(),
                    color: "#F04438".to_string(),
                    shape: "arrowUp".to_string(),
                    text: format!("止跌({}/5)", signals.len()),
                },
            ];
            best = Some(PatternMatch {
                pattern_id: "pullback_stop".to_string(),
                pattern_name: "放量回调止跌".to_string(),
                pattern_score: pat,
                run_start: kb[base_i].date.clone(),
                run_end: kb[i2].date.clone(),
                run_gain: run_gain * 100.0,
                run_days,
                pull_days,
                retrace: retrace * 100.0,
                shrink: shrink * 100.0,
                start_type,
                signals,
                annotation: PatternAnnotation {
                    kind: "pullback_stop".to_string(),
                    start_date: Some(kb[base_i].date.clone()),
                    end_date: Some(kb[i2].date.clone()),
                    pull_low_date: Some(kb[pull_low_i].date.clone()),
                    base_price: Some(base_low),
                    peak_price: Some(peak),
                    pull_low_price: Some(pull_low),
                    box_high: None,
                    box_low: None,
                    markers,
                },
            });
        }
    }
    best
}

/// 2. 平台突破放量：20-45日窄幅箱体震荡 + 今日放量突破箱体上沿 + 均线支撑
pub fn detect_platform_breakout(kl: &[KlineBar], cfg: &PatternConfig) -> Option<PatternMatch> {
    let n = kl.len();
    let box_days = cfg.box_days.clamp(12, 60);
    if n < box_days + 25 {
        return None;
    }
    let closes: Vec<f64> = kl.iter().map(|b| b.close).collect();
    let box_slice = &kl[n - 1 - box_days..n - 1];
    let cur = &kl[n - 1];
    let prev = &kl[n - 2];

    let box_high = box_slice.iter().map(|b| b.high).fold(0.0, f64::max);
    let box_low = box_slice.iter().map(|b| b.low).fold(f64::INFINITY, f64::min);
    if box_low <= 0.0 || box_high <= box_low {
        return None;
    }
    let amp = (box_high - box_low) / box_low;
    if amp > cfg.box_max_amp {
        return None;
    }

    // 今日收盘站稳突破箱体上沿，且前一日尚未大幅远离箱体
    if cur.close <= box_high * 1.002 || cur.close > box_high * 1.12 {
        return None;
    }
    if prev.close > box_high * 1.03 {
        return None;
    }
    if cur.close <= cur.open || cur.close <= prev.close {
        return None;
    }

    let box_vol_avg = box_slice.iter().map(|b| b.vol).sum::<f64>() / box_days as f64;
    if box_vol_avg <= 0.0 {
        return None;
    }
    let vol_ratio = cur.vol / box_vol_avg;
    if vol_ratio < cfg.breakout_vol_mult {
        return None;
    }

    let ma20 = ma(&closes, 20).unwrap_or(0.0);
    let ma60 = ma(&closes, 60).unwrap_or(0.0);
    let mut signals = vec![format!("放量{:.1}x突破箱体", vol_ratio)];
    if cur.close > ma20 {
        signals.push("站上MA20".to_string());
    }
    if ma20 > ma60 {
        signals.push("MA20>MA60".to_string());
    }
    if hist_up(&closes) {
        signals.push("MACD走强".to_string());
    }
    if signals.len() < 2 {
        return None;
    }

    let s_amp = 1.0 - amp / cfg.box_max_amp.max(1e-6);
    let s_vol = clamp((vol_ratio - 1.0) / 2.0, 0.0, 1.0);
    let s_brk = clamp((cur.close / box_high - 1.0) / 0.08, 0.0, 1.0);
    let pat = 100.0 * (0.40 * s_amp + 0.35 * s_vol + 0.25 * s_brk);

    let box_start_date = box_slice.first().map(|b| b.date.clone()).unwrap_or_default();
    let box_end_date = box_slice.last().map(|b| b.date.clone()).unwrap_or_default();
    let markers = vec![
        ChartMarker {
            date: box_start_date.clone(),
            position: "belowBar".to_string(),
            color: "#38BDF8".to_string(),
            shape: "circle".to_string(),
            text: "箱体起点".to_string(),
        },
        ChartMarker {
            date: cur.date.clone(),
            position: "belowBar".to_string(),
            color: "#F04438".to_string(),
            shape: "arrowUp".to_string(),
            text: format!("放量突破({:.1}x)", vol_ratio),
        },
    ];

    Some(PatternMatch {
        pattern_id: "platform_breakout".to_string(),
        pattern_name: "平台突破放量".to_string(),
        pattern_score: pat,
        run_start: box_start_date,
        run_end: box_end_date,
        run_gain: amp * 100.0,
        run_days: box_days,
        pull_days: 0,
        retrace: amp * 100.0,
        shrink: (1.0 / vol_ratio * 100.0).min(100.0),
        start_type: "放量突破".to_string(),
        signals,
        annotation: PatternAnnotation {
            kind: "platform_breakout".to_string(),
            start_date: Some(kl[n - 1 - box_days].date.clone()),
            end_date: Some(cur.date.clone()),
            pull_low_date: None,
            base_price: Some(box_low),
            peak_price: Some(box_high),
            pull_low_price: None,
            box_high: Some(box_high),
            box_low: Some(box_low),
            markers,
        },
    })
}

/// 3. 均线多头回踩：MA10 > MA20 > MA60 且上行 → 缩量回踩均线支撑带 → 止跌收阳
pub fn detect_ma_pullback(kl: &[KlineBar], cfg: &PatternConfig) -> Option<PatternMatch> {
    let n = kl.len();
    if n < cfg.ma_trend.max(60) + 10 {
        return None;
    }
    let closes: Vec<f64> = kl.iter().map(|b| b.close).collect();
    let vols: Vec<f64> = kl.iter().map(|b| b.vol).collect();
    let cur = &kl[n - 1];
    let prev = &kl[n - 2];

    let ma_f = ma(&closes, cfg.ma_fast)?;
    let ma_s = ma(&closes, cfg.ma_slow)?;
    let ma_t = ma(&closes, cfg.ma_trend)?;
    let ma_s_prev5 = ma(&closes[..n - 5], cfg.ma_slow)?;

    if !(ma_f > ma_s && ma_s > ma_t && ma_s > ma_s_prev5) {
        return None;
    }

    // 近 5 日从高点回调，且最新低点或收盘贴近 MA10/MA20 支撑带，且未有效跌破 MA20*0.97
    let recent_high = kl[n - 12..n - 1]
        .iter()
        .map(|b| b.high)
        .fold(0.0, f64::max);
    if recent_high <= cur.close * 1.02 {
        return None;
    }
    let dist_fast = (cur.low - ma_f).abs() / ma_f;
    let dist_slow = (cur.low - ma_s).abs() / ma_s;
    if dist_fast.min(dist_slow) > cfg.ma_tol_pct {
        return None;
    }
    if cur.close < ma_s * 0.985 {
        return None;
    }
    // 止跌收阳或明显下影线企稳
    if !(cur.close >= cur.open || cur.close >= prev.close) {
        return None;
    }

    let vol_prev5 = mean(&vols[n - 6..n - 1]);
    let vol_prev15 = mean(&vols[n - 16..n - 6]);
    let shrink = if vol_prev15 > 0.0 {
        vol_prev5 / vol_prev15
    } else {
        1.0
    };
    if shrink > 1.05 {
        return None;
    }

    let mut signals = vec![
        format!("MA{}>MA{}>MA{}", cfg.ma_fast, cfg.ma_slow, cfg.ma_trend),
        "贴近均线支撑".to_string(),
        "缩量回踩企稳".to_string(),
    ];
    if hist_up(&closes) {
        signals.push("MACD柱回升".to_string());
    }

    let s_align = clamp((ma_f / ma_t - 1.0) / 0.15, 0.0, 1.0);
    let s_touch = 1.0 - (dist_fast.min(dist_slow) / cfg.ma_tol_pct.max(1e-6)).min(1.0);
    let s_shrink = 1.0 - shrink.min(1.0);
    let pat = 100.0 * (0.35 * s_align + 0.35 * s_touch + 0.30 * s_shrink);

    let retrace_pct = (recent_high - cur.low) / recent_high * 100.0;
    let markers = vec![ChartMarker {
        date: cur.date.clone(),
        position: "belowBar".to_string(),
        color: "#F04438".to_string(),
        shape: "arrowUp".to_string(),
        text: "均线企稳".to_string(),
    }];

    Some(PatternMatch {
        pattern_id: "ma_pullback".to_string(),
        pattern_name: "均线多头回踩".to_string(),
        pattern_score: pat,
        run_start: kl[n - 12].date.clone(),
        run_end: cur.date.clone(),
        run_gain: ((recent_high / ma_t - 1.0) * 100.0).max(0.0),
        run_days: 12,
        pull_days: 3,
        retrace: retrace_pct,
        shrink: shrink * 100.0,
        start_type: "多头回踩".to_string(),
        signals,
        annotation: PatternAnnotation {
            kind: "ma_pullback".to_string(),
            start_date: Some(kl[n - 12].date.clone()),
            end_date: Some(cur.date.clone()),
            pull_low_date: Some(cur.date.clone()),
            base_price: Some(ma_s),
            peak_price: Some(recent_high),
            pull_low_price: Some(cur.low),
            box_high: None,
            box_low: None,
            markers,
        },
    })
}

/// 4. 涨停回马枪：近 N 日出现精确涨停板 → 2-8日缩量温和回踩不破涨停实体底 → 企稳转强
pub fn detect_limit_up_retrace(
    kl: &[KlineBar],
    code: &str,
    name: &str,
    cfg: &PatternConfig,
) -> Option<PatternMatch> {
    let n = kl.len();
    let lookback = cfg.limit_lookback.clamp(4, 20);
    if n < lookback + 30 {
        return None;
    }

    // 从最近往前找满足最小回调天数的涨停日
    let mut zt_idx: Option<usize> = None;
    let start_search = n.saturating_sub(lookback + 1).max(1);
    let end_search = n.saturating_sub(cfg.min_pull_days.max(2) + 1);
    for i in (start_search..=end_search).rev() {
        let prev_c = kl[i - 1].close;
        if prev_c <= 0.0 {
            continue;
        }
        let lim_p = calc_limit_up_price(prev_c, code, name);
        if (kl[i].close - lim_p).abs() <= 0.015 || kl[i].close / prev_c >= 1.095 {
            zt_idx = Some(i);
            break;
        }
    }
    let zi = zt_idx?;
    let pull_days = n - 1 - zi;
    if pull_days < cfg.min_pull_days.max(2) || pull_days > cfg.max_pull_days.max(8) {
        return None;
    }

    let zt_bar = &kl[zi];
    let zt_bottom = zt_bar.open.min(kl[zi - 1].close);
    let cur = &kl[n - 1];
    let prev = &kl[n - 2];

    let pull_slice = &kl[zi + 1..];
    let pull_low = pull_slice.iter().map(|b| b.low).fold(f64::INFINITY, f64::min);
    if pull_low < zt_bottom * 0.985 || cur.close < zt_bottom {
        return None;
    }

    let pull_vol = mean(&pull_slice.iter().map(|b| b.vol).collect::<Vec<_>>());
    let shrink = if zt_bar.vol > 0.0 {
        pull_vol / zt_bar.vol
    } else {
        1.0
    };
    if shrink > 0.85 {
        return None;
    }

    // 止跌确认
    if !(cur.close >= cur.open || cur.close >= prev.close) {
        return None;
    }

    let closes: Vec<f64> = kl.iter().map(|b| b.close).collect();
    let mut signals = vec![
        format!("涨停({})后缩量至{:.0}%", &zt_bar.date[5..], shrink * 100.0),
        "回踩不破板底".to_string(),
        "企稳收阳/回升".to_string(),
    ];
    if hist_up(&closes) {
        signals.push("MACD回升".to_string());
    }

    let retrace = (zt_bar.high - pull_low) / (zt_bar.high - zt_bottom).max(1e-6);
    let s_hold = clamp((cur.close - zt_bottom) / (zt_bar.high - zt_bottom).max(1e-6), 0.0, 1.0);
    let s_shrink = 1.0 - shrink.min(1.0);
    let pat = 100.0 * (0.45 * s_shrink + 0.35 * s_hold + 0.20 * (signals.len() as f64 / 4.0));

    let markers = vec![
        ChartMarker {
            date: zt_bar.date.clone(),
            position: "aboveBar".to_string(),
            color: "#F59E0B".to_string(),
            shape: "circle".to_string(),
            text: "涨停板".to_string(),
        },
        ChartMarker {
            date: cur.date.clone(),
            position: "belowBar".to_string(),
            color: "#F04438".to_string(),
            shape: "arrowUp".to_string(),
            text: "回马枪".to_string(),
        },
    ];

    Some(PatternMatch {
        pattern_id: "limit_up_retrace".to_string(),
        pattern_name: "涨停回马枪".to_string(),
        pattern_score: pat,
        run_start: zt_bar.date.clone(),
        run_end: zt_bar.date.clone(),
        run_gain: (zt_bar.close / kl[zi - 1].close - 1.0) * 100.0,
        run_days: 1,
        pull_days,
        retrace: retrace * 100.0,
        shrink: shrink * 100.0,
        start_type: "涨停板".to_string(),
        signals,
        annotation: PatternAnnotation {
            kind: "limit_up_retrace".to_string(),
            start_date: Some(zt_bar.date.clone()),
            end_date: Some(cur.date.clone()),
            pull_low_date: Some(cur.date.clone()),
            base_price: Some(zt_bottom),
            peak_price: Some(zt_bar.high),
            pull_low_price: Some(pull_low),
            box_high: None,
            box_low: None,
            markers,
        },
    })
}

pub async fn run_pattern_screener<F>(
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
            mode: "pattern".to_string(),
            strategy_name: req.strategy_name.clone(),
            snap_count: market.snap_count,
            pool_count: 0,
            total_matched: 0,
            up_count: market.up_count,
            down_count: market.down_count,
            limit_up_count: market.limit_up_count,
            limit_down_count: market.limit_down_count,
            market_amount_yi: market.market_amount_yi,
            kline_mode_used: "none".to_string(),
            hot_concepts: market.hot_concepts,
            hot_industries: market.hot_industries,
            rows: vec![],
        });
    }

    // 题材预分 + 按成交额排序全市场扫描
    for s in &mut market.pool {
        let cs = s.concepts.iter().map(|c| c.heat).fold(0.0, f64::max);
        let is_ = s.industries.iter().map(|c| c.heat).fold(0.0, f64::max);
        let matched = !s.concepts.is_empty() || !s.industries.is_empty();
        s.f_theme_pre = if matched { 0.65 * cs + 0.35 * is_ } else { 50.0 };
    }
    let pool_count = market.pool.len();
    market.pool.sort_by(|a, b| {
        b.snap
            .amount
            .partial_cmp(&a.snap.amount)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let use_tdx_fast = tdx.is_some() && req.kline_source != "net";
    // 无本地通达信时自动优雅降级为纯在线扫描，限制并发上限 320 只以保证响应速度且防 WAF
    let scan_cap = if use_tdx_fast { 4000 } else { 320 };
    let scan_pool: Vec<PoolStock> = market
        .pool
        .into_iter()
        .filter(|s| s.snap.amount >= req.pattern_cfg.min_amount)
        .take(scan_cap)
        .collect();

    on_progress(
        35.0,
        &format!(
            "形态「{}」扫描 {} 只标的（{}）…",
            pattern_display_name(&req.pattern_cfg.pattern_id),
            scan_pool.len(),
            if use_tdx_fast { "通达信本地并行极速" } else { "纯在线并发" }
        ),
        Some(&format!("开始扫描 {} 只标的", scan_pool.len())),
    );

    struct HitItem {
        stock: PoolStock,
        kl: Vec<KlineBar>,
        matched: PatternMatch,
    }

    let mut hits: Vec<HitItem> = Vec::new();
    let kline_mode_used: String;

    if use_tdx_fast {
        let local = tdx.as_ref().unwrap();
        let pcfg = req.pattern_cfg.clone();
        let par_hits: Vec<Option<HitItem>> = scan_pool
            .par_iter()
            .map(|s| {
                if cancel.is_cancelled() {
                    return None;
                }
                let kl = local.kline(&s.snap.code, 120, true, &s.snap.name);
                if kl.len() < 70 || !crate::feed::is_kline_fresh_enough(&kl) {
                    return None;
                }
                let m = detect_pattern(&kl, &s.snap.code, &s.snap.name, &pcfg)?;
                Some(HitItem {
                    stock: s.clone(),
                    kl,
                    matched: m,
                })
            })
            .collect();
        for item in par_hits.into_iter().flatten() {
            hits.push(item);
        }
        kline_mode_used = "通达信本地(极速并行)".to_string();
    } else {
        let sem = Arc::new(tokio::sync::Semaphore::new(8));
        let mut handles = Vec::with_capacity(scan_pool.len());
        let pcfg = req.pattern_cfg.clone();
        for s in scan_pool {
            let permit = sem.clone();
            let f_ref = feed.clone();
            let c_tok = cancel.clone();
            let cfg_clone = pcfg.clone();
            handles.push(tokio::spawn(async move {
                let _p = permit.acquire().await.ok()?;
                if c_tok.is_cancelled() {
                    return None;
                }
                let kl = f_ref.fetch_kline_net(&s.snap.code, 120, true, Some(&c_tok)).await;
                if kl.len() < 70 {
                    return None;
                }
                let m = detect_pattern(&kl, &s.snap.code, &s.snap.name, &cfg_clone)?;
                Some(HitItem {
                    stock: s,
                    kl,
                    matched: m,
                })
            }));
        }
        let total_h = handles.len().max(1);
        for (idx, h) in handles.into_iter().enumerate() {
            if cancel.is_cancelled() {
                anyhow::bail!("任务已取消");
            }
            if idx % 20 == 0 {
                let p = 35.0 + 45.0 * (idx as f64 / total_h as f64);
                on_progress(p, &format!("在线形态扫描 {}/{}", idx + 1, total_h), None);
            }
            if let Ok(Some(hit)) = h.await {
                hits.push(hit);
            }
        }
        kline_mode_used = "纯在线(腾讯/新浪)".to_string();
    }

    on_progress(82.0, &format!("形态命中 {} 只，合成评分…", hits.len()), None);

    if hits.is_empty() {
        return Ok(ScreenerRunResult {
            run_id: None,
            trade_date: Local::now().format("%Y-%m-%d").to_string(),
            created_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            mode: "pattern".to_string(),
            strategy_name: req.strategy_name.clone(),
            snap_count: market.snap_count,
            pool_count,
            total_matched: 0,
            up_count: market.up_count,
            down_count: market.down_count,
            limit_up_count: market.limit_up_count,
            limit_down_count: market.limit_down_count,
            market_amount_yi: market.market_amount_yi,
            kline_mode_used,
            hot_concepts: market.hot_concepts,
            hot_industries: market.hot_industries,
            rows: vec![],
        });
    }

    let flow_net_r = pct_rank(&hits.iter().map(|h| h.stock.flow_abs).collect::<Vec<_>>());
    let flow_ratio_r = pct_rank_opt(
        &hits
            .iter()
            .map(|h| h.stock.main_ratio)
            .collect::<Vec<_>>(),
    );

    let wp = req.pattern_cfg.w_pattern;
    let wt = req.pattern_cfg.w_theme;
    let wf = req.pattern_cfg.w_flow;
    let wsum = (wp + wt + wf).max(1e-6);
    let (wp, wt, wf) = (wp / wsum, wt / wsum, wf / wsum);

    let mut rows: Vec<StockPickRow> = Vec::with_capacity(hits.len());
    for (i, h) in hits.into_iter().enumerate() {
        let s = &h.stock;
        let m = h.matched;
        let f_theme = s.f_theme_pre;
        if (req.require_hot || req.pattern_cfg.require_hot) && f_theme < 55.0 {
            continue;
        }
        let f_flow = 0.6 * flow_net_r[i] + 0.4 * flow_ratio_r[i];
        let f_quality = clamp(100.0 * (1.0 - (m.shrink / 100.0).min(1.0)), 0.0, 100.0);
        let f_risk = clamp(
            100.0 * (0.6 * (1.0 - (m.retrace / 55.0).min(1.0)) + 0.4 * (m.shrink / 100.0).min(1.0)),
            0.0,
            100.0,
        );
        let raw = m.pattern_score * wp + f_theme * wt + f_flow * wf;
        let score = (clamp(raw * 1.12, 1.0, 99.0) * 10.0).round() / 10.0;

        let n = h.kl.len();
        let gain_5d = if n >= 6 && h.kl[n - 6].close > 0.0 {
            (h.kl[n - 1].close / h.kl[n - 6].close - 1.0) * 100.0
        } else {
            0.0
        };
        let gain_60d = if n >= 61 && h.kl[n - 61].close > 0.0 {
            (h.kl[n - 1].close / h.kl[n - 61].close - 1.0) * 100.0
        } else {
            0.0
        };
        let closes: Vec<f64> = h.kl.iter().map(|b| b.close).collect();
        let high60 = closes[n.saturating_sub(60)..].iter().copied().fold(0.0, f64::max);
        let dist_high = if high60 > 0.0 {
            (s.snap.price / high60 - 1.0) * 100.0
        } else {
            0.0
        };
        let rsi14 = rsi(&closes, 14);
        let best_board = best_board_name(&s.concepts, &s.industries);

        let mut bits = vec![
            format!(
                "【{}】起止 {}→{}（{}日、累计 {:.1}%、{}）",
                m.pattern_name, m.run_start, m.run_end, m.run_days, m.run_gain, m.start_type
            ),
            format!(
                "回调 {} 日、回撤 {:.0}%、量能缩至 {:.0}%",
                m.pull_days, m.retrace, m.shrink
            ),
            format!("信号：{}", m.signals.join("、")),
        ];
        if let Some(bc) = s
            .concepts
            .iter()
            .max_by(|a, b| a.heat.partial_cmp(&b.heat).unwrap_or(std::cmp::Ordering::Equal))
        {
            bits.push(format!("题材「{}」热度 {:.0}", bc.name, bc.heat));
        }
        // 修正原版文案误传 main_ratio 为占流通市值的问题
        bits.push(format!(
            "今日主力净流入 {:.2} 亿（占流通市值 {:+.2}%）",
            s.main_net / 1e8,
            s.flow_abs
        ));

        rows.push(StockPickRow {
            rank: 0,
            code: s.snap.code.clone(),
            name: s.snap.name.clone(),
            price: s.snap.price,
            pct: s.snap.pct,
            score,
            f_theme: f_theme.round(),
            f_flow: f_flow.round(),
            f_trend: m.pattern_score.round(),
            f_quality: f_quality.round(),
            f_risk: f_risk.round(),
            main_net: s.main_net,
            main_ratio: s.main_ratio.unwrap_or(0.0),
            flow_5d: 0.0,
            flow_days_up: 0,
            float_cap: s.snap.float_cap,
            mcap: s.snap.mcap,
            turnover: s.snap.turnover.unwrap_or(0.0),
            amount: s.snap.amount,
            pe: s.snap.pe,
            pb: s.snap.pb,
            gain_5d,
            gain_60d,
            dist_high_60d: dist_high,
            rsi14,
            best_board,
            concepts: s.concepts.clone(),
            industries: s.industries.clone(),
            reason: bits.join("；"),
            pattern_id: Some(m.pattern_id),
            pattern_name: Some(m.pattern_name),
            pattern_score: Some((m.pattern_score * 10.0).round() / 10.0),
            run_start: Some(m.run_start),
            run_end: Some(m.run_end),
            run_gain: Some((m.run_gain * 10.0).round() / 10.0),
            run_days: Some(m.run_days),
            pull_days: Some(m.pull_days),
            retrace: Some((m.retrace * 10.0).round() / 10.0),
            shrink: Some((m.shrink * 10.0).round() / 10.0),
            start_type: Some(m.start_type),
            signals: m.signals,
            annotation: Some(m.annotation),
        });
    }

    rows.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let total_matched = rows.len();
    rows.truncate(req.top_n);

    // 仅对 Top N 补拉 5 日资金流
    on_progress(
        88.0,
        &format!("补取前 {} 只近 5 日主力资金流…", rows.len()),
        None,
    );
    for (idx, r) in rows.iter_mut().enumerate() {
        r.rank = idx + 1;
        if cancel.is_cancelled() {
            break;
        }
        let fh = feed.fetch_flow_history(&r.code, 6, Some(cancel)).await;
        if !fh.is_empty() {
            r.flow_5d = fh.iter().take(5).map(|x| x.main).sum();
            r.flow_days_up = fh.iter().take(5).filter(|x| x.main > 0.0).count();
        }
    }

    on_progress(
        100.0,
        "形态选股完成",
        Some(&format!("全市场命中 {} 只，榜单输出 {} 只", total_matched, rows.len())),
    );

    Ok(ScreenerRunResult {
        run_id: None,
        trade_date: Local::now().format("%Y-%m-%d").to_string(),
        created_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        mode: "pattern".to_string(),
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
        rows,
    })
}

/// 自动回填数据库历史选股记录的 次日 / 5日 / 10日 涨跌幅
pub async fn backfill_all_returns(
    db: &Database,
    feed: &MarketFeed,
    tdx: Option<&TdxLocal>,
) -> anyhow::Result<usize> {
    let pending = db.list_pending_backfill()?;
    if pending.is_empty() {
        return Ok(0);
    }

    let mut kl_cache: HashMap<String, Vec<KlineBar>> = HashMap::new();
    let mut updated = 0usize;

    for (id, code, trade_date, _entry_price, old_n1, old_n5, old_n10) in pending {
        if !kl_cache.contains_key(&code) {
            let (kl, _) = feed
                .fetch_kline_hybrid(tdx, "auto", &code, 220, "", None)
                .await;
            kl_cache.insert(code.clone(), kl);
        }
        let kl = &kl_cache[&code];
        if kl.is_empty() {
            continue;
        }
        let Some(pos) = kl.iter().position(|b| b.date == trade_date) else {
            continue;
        };
        let c0 = kl[pos].close;
        if c0 <= 0.0 {
            continue;
        }
        let n1 = if old_n1.is_none() && pos + 1 < kl.len() {
            Some(((kl[pos + 1].close / c0 - 1.0) * 100.0 * 100.0).round() / 100.0)
        } else {
            None
        };
        let n5 = if old_n5.is_none() && pos + 5 < kl.len() {
            Some(((kl[pos + 5].close / c0 - 1.0) * 100.0 * 100.0).round() / 100.0)
        } else {
            None
        };
        let n10 = if old_n10.is_none() && pos + 10 < kl.len() {
            Some(((kl[pos + 10].close / c0 - 1.0) * 100.0 * 100.0).round() / 100.0)
        } else {
            None
        };

        if n1.is_some() || n5.is_some() || n10.is_some() {
            db.update_backfill_returns(id, n1, n5, n10)?;
            updated += 1;
        }
    }
    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_bar(idx: usize, o: f64, h: f64, l: f64, c: f64, vol: f64) -> KlineBar {
        let day = (idx % 28) + 1;
        let mon = (idx / 28) + 1;
        KlineBar {
            date: format!("2026-{:02}-{:02}", mon, day),
            open: o,
            high: h,
            low: l,
            close: c,
            vol,
            amount: vol * c,
        }
    }

    #[test]
    fn test_all_four_patterns_positive_and_negative() {
        // 1. 放量回调止跌
        let mut kl1 = Vec::new();
        for i in 0..74 {
            kl1.push(mk_bar(i, 10.0, 10.2, 9.9, 10.0, 1000.0));
        }
        // 起点放量前先筑底（9.80 为段内最低），随后大阳启动连涨到 12.6
        kl1.push(mk_bar(74, 9.95, 10.1, 9.80, 10.0, 1000.0));
        kl1.push(mk_bar(75, 10.0, 10.7, 9.98, 10.65, 2500.0));
        kl1.push(mk_bar(76, 10.7, 11.4, 10.6, 11.3, 2400.0));
        kl1.push(mk_bar(77, 11.3, 12.1, 11.2, 12.0, 2200.0));
        kl1.push(mk_bar(78, 12.0, 12.7, 11.9, 12.6, 2300.0));
        // 缩量回调 3 天，然后止跌小阳
        kl1.push(mk_bar(79, 12.5, 12.5, 12.0, 12.1, 800.0));
        kl1.push(mk_bar(80, 12.1, 12.2, 11.85, 11.9, 650.0));
        kl1.push(mk_bar(81, 11.9, 12.35, 11.88, 12.3, 550.0));
        let cfg1 = PatternConfig::default();
        let m1 = detect_pullback_stop(&kl1, &cfg1);
        assert!(m1.is_some(), "Should match pullback_stop");
        assert!(!m1.unwrap().annotation.markers.is_empty());

        // 负样本：跌破起点 10.0
        let mut kl1_bad = kl1.clone();
        kl1_bad.last_mut().unwrap().close = 9.5;
        assert!(detect_pullback_stop(&kl1_bad, &cfg1).is_none());

        // 2. 平台突破放量
        let mut kl2 = Vec::new();
        for i in 0..60 {
            let c = 10.0 + ((i % 4) as f64) * 0.12;
            kl2.push(mk_bar(i, c - 0.05, 10.45, 9.90, c, 1000.0));
        }
        kl2.push(mk_bar(60, 10.35, 11.1, 10.3, 11.0, 2300.0));
        let cfg2 = PatternConfig {
            pattern_id: "platform_breakout".to_string(),
            ..PatternConfig::default()
        };
        assert!(detect_platform_breakout(&kl2, &cfg2).is_some());
        let mut kl2_bad = kl2.clone();
        kl2_bad.last_mut().unwrap().vol = 900.0; // 无放量不命中
        assert!(detect_platform_breakout(&kl2_bad, &cfg2).is_none());

        // 3. 均线多头回踩
        let mut kl3 = Vec::new();
        for i in 0..75 {
            let base = 10.0 + i as f64 * 0.12;
            kl3.push(mk_bar(i, base - 0.05, base + 0.15, base - 0.10, base, 1500.0));
        }
        // 冲高后回踩贴近 MA10/MA20 且缩量收阳
        let top = 19.8;
        kl3.push(mk_bar(75, 18.8, top, 18.7, 19.6, 1600.0));
        kl3.push(mk_bar(76, 19.5, 19.5, 18.8, 18.9, 900.0));
        // 计算此刻 MA10 大约在 18.4 左右，令最低价贴近 18.3 并收阳
        kl3.push(mk_bar(77, 18.45, 18.85, 18.30, 18.75, 800.0));
        let cfg3 = PatternConfig {
            pattern_id: "ma_pullback".to_string(),
            ..PatternConfig::default()
        };
        assert!(detect_ma_pullback(&kl3, &cfg3).is_some());

        // 4. 涨停回马枪
        let mut kl4 = Vec::new();
        for i in 0..45 {
            kl4.push(mk_bar(i, 10.0, 10.2, 9.8, 10.0, 1000.0));
        }
        // 涨停 10.00 -> 11.00
        kl4.push(mk_bar(45, 10.1, 11.00, 10.05, 11.00, 5000.0));
        // 3天缩量回踩不破 10.00，第3天收阳企稳
        kl4.push(mk_bar(46, 10.9, 11.1, 10.5, 10.6, 2500.0));
        kl4.push(mk_bar(47, 10.6, 10.7, 10.3, 10.35, 1800.0));
        kl4.push(mk_bar(48, 10.35, 10.65, 10.30, 10.58, 1400.0));
        let cfg4 = PatternConfig {
            pattern_id: "limit_up_retrace".to_string(),
            ..PatternConfig::default()
        };
        assert!(detect_limit_up_retrace(&kl4, "600000", "浦发银行", &cfg4).is_some());
        let mut kl4_bad = kl4.clone();
        kl4_bad.last_mut().unwrap().low = 9.4;
        kl4_bad.last_mut().unwrap().close = 9.5;
        assert!(detect_limit_up_retrace(&kl4_bad, "600000", "浦发银行", &cfg4).is_none());
    }
}
