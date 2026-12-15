use crate::feed::{MarketFeed, OnlineBoard};
use crate::models::{BoardTag, HotBoardSummary, ScreenerRequest};
use crate::tdx_local::{board_limit_pct, is_st_name, load_client_blocks, RawSnapshot, TdxLocal};
use rust_decimal::prelude::*;
use rust_decimal::{Decimal, RoundingStrategy};
use std::collections::{HashMap, HashSet};
use tokio_util::sync::CancellationToken;

pub const STYLE_TOKENS: &[&str] = &[
    "重仓", "参股", "持股", "增持", "减持", "融资融券", "沪深300", "中证", "上证", "深证",
    "创业板指", "科创", "微盘", "低价", "高价", "破净", "高送转", "昨日", "涨停", "跌停",
    "次新", "QFII", "社保", "保险", "基金", "券商", "MSCI", "标普", "富时", "证金", "汇金",
    "举牌", "预增", "预盈", "扭亏", "业绩", "并购", "重组",
];

pub fn clamp(x: f64, lo: f64, hi: f64) -> f64 {
    x.max(lo).min(hi)
}

/// 金融级十进制 Half-Up 四舍五入到分（避免 IEEE754 银行家舍入把 8.305 舍为 8.30）
pub fn round_half_up_2(val: f64) -> f64 {
    let Some(dec) = Decimal::from_f64(val) else {
        return (val * 100.0).round() / 100.0;
    };
    dec.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
        .to_f64()
        .unwrap_or(val)
}

pub fn calc_limit_up_price(prev_close: f64, code: &str, name: &str) -> f64 {
    let lim = board_limit_pct(code, name) / 100.0;
    round_half_up_2(prev_close * (1.0 + lim))
}

pub fn calc_limit_down_price(prev_close: f64, code: &str, name: &str) -> f64 {
    let lim = board_limit_pct(code, name) / 100.0;
    round_half_up_2(prev_close * (1.0 - lim))
}

pub fn fill_none_median(values: &[Option<f64>]) -> Vec<f64> {
    let mut good: Vec<f64> = values.iter().filter_map(|&v| v).collect();
    let med = if good.is_empty() {
        0.0
    } else {
        good.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let m = good.len();
        if m % 2 == 1 {
            good[m / 2]
        } else {
            (good[m / 2 - 1] + good[m / 2]) / 2.0
        }
    };
    values.iter().map(|v| v.unwrap_or(med)).collect()
}

/// 横截面百分位排名 (0-100)，并列取平均排名
pub fn pct_rank(values: &[f64]) -> Vec<f64> {
    let n = values.len();
    if n == 0 {
        return vec![];
    }
    if n == 1 {
        return vec![50.0];
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        values[a]
            .partial_cmp(&values[b])
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut ranks = vec![0.0; n];
    let mut i = 0;
    while i < n {
        let mut j = i;
        while j + 1 < n && (values[order[j + 1]] - values[order[i]]).abs() < 1e-12 {
            j += 1;
        }
        let avg = (i + j) as f64 / 2.0;
        for k in i..=j {
            ranks[order[k]] = avg;
        }
        i = j + 1;
    }
    ranks
        .into_iter()
        .map(|r| r / (n - 1) as f64 * 100.0)
        .collect()
}

pub fn pct_rank_opt(values: &[Option<f64>]) -> Vec<f64> {
    let filled = fill_none_median(values);
    pct_rank(&filled)
}

pub fn ma(series: &[f64], n: usize) -> Option<f64> {
    if n == 0 || series.len() < n {
        return None;
    }
    let slice = &series[series.len() - n..];
    Some(slice.iter().sum::<f64>() / n as f64)
}

pub fn ema_series(series: &[f64], n: usize) -> Vec<f64> {
    if series.is_empty() || n == 0 {
        return vec![];
    }
    let k = 2.0 / (n as f64 + 1.0);
    let mut e = series[0];
    let mut out = Vec::with_capacity(series.len());
    for &x in series {
        e = x * k + e * (1.0 - k);
        out.push(e);
    }
    out
}

pub fn macd(closes: &[f64]) -> Option<(f64, f64, f64)> {
    if closes.len() < 35 {
        return None;
    }
    let e12 = ema_series(closes, 12);
    let e26 = ema_series(closes, 26);
    let diffs: Vec<f64> = e12.iter().zip(e26.iter()).map(|(a, b)| a - b).collect();
    let dea = ema_series(&diffs, 9);
    let d = *diffs.last()?;
    let da = *dea.last()?;
    Some((d, da, d - da))
}

pub fn macd_series(closes: &[f64]) -> Vec<(f64, f64, f64)> {
    if closes.is_empty() {
        return vec![];
    }
    let e12 = ema_series(closes, 12);
    let e26 = ema_series(closes, 26);
    let diffs: Vec<f64> = e12.iter().zip(e26.iter()).map(|(a, b)| a - b).collect();
    let dea = ema_series(&diffs, 9);
    diffs
        .into_iter()
        .zip(dea)
        .map(|(d, da)| (d, da, d - da))
        .collect()
}

pub fn rsi(closes: &[f64], n: usize) -> Option<f64> {
    if closes.len() < n + 1 || n == 0 {
        return None;
    }
    let start = closes.len() - n;
    let mut gain = 0.0;
    let mut loss = 0.0;
    for i in start..closes.len() {
        let ch = closes[i] - closes[i - 1];
        if ch > 0.0 {
            gain += ch;
        } else {
            loss += -ch;
        }
    }
    let ag = gain / n as f64;
    let al = loss / n as f64;
    if al <= 1e-12 {
        return Some(100.0);
    }
    Some(100.0 - 100.0 / (1.0 + ag / al))
}

#[derive(Debug, Clone)]
pub struct PoolStock {
    pub snap: RawSnapshot,
    pub amp: f64,
    pub main_net: f64,
    pub main_ratio: Option<f64>,
    pub flow_abs: f64,
    pub concepts: Vec<BoardTag>,
    pub industries: Vec<BoardTag>,
    pub f_theme_pre: f64,
    pub f_flow_pre: f64,
    pub f_quality: f64,
    pub f_risk_pre: f64,
    pub score_pre: f64,
}

pub struct PreparedMarket {
    pub snap_count: usize,
    pub up_count: usize,
    pub down_count: usize,
    pub limit_up_count: usize,
    pub limit_down_count: usize,
    pub market_amount_yi: f64,
    pub hot_concepts: Vec<HotBoardSummary>,
    pub hot_industries: Vec<HotBoardSummary>,
    pub pool: Vec<PoolStock>,
}

fn pick_top_boards(boards: Vec<OnlineBoard>, top_n: usize) -> Vec<OnlineBoard> {
    if boards.is_empty() {
        return vec![];
    }
    let pct_r = pct_rank(&boards.iter().map(|b| b.pct).collect::<Vec<_>>());
    let amt_r = pct_rank(
        &boards
            .iter()
            .map(|b| b.amount.max(1.0).log10())
            .collect::<Vec<_>>(),
    );
    let mut scored: Vec<(f64, OnlineBoard)> = boards
        .into_iter()
        .zip(pct_r.into_iter().zip(amt_r))
        .map(|(b, (p, a))| (0.55 * p + 0.45 * a, b))
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().take(top_n).map(|x| x.1).collect()
}

fn local_industry_online_boards(tdx: &TdxLocal, snap: &[RawSnapshot]) -> Vec<(OnlineBoard, Vec<String>)> {
    let cmap = tdx.industry_map();
    let mut groups: HashMap<String, Vec<&RawSnapshot>> = HashMap::new();
    for s in snap {
        if let Some(ind) = cmap.get(&s.code) {
            groups.entry(ind.clone()).or_default().push(s);
        }
    }
    groups
        .into_iter()
        .map(|(name, members)| {
            let total_cap: f64 = members.iter().map(|m| m.float_cap).sum();
            let pct = if total_cap > 0.0 {
                members.iter().map(|m| m.float_cap * m.pct).sum::<f64>() / total_cap
            } else {
                members.iter().map(|m| m.pct).sum::<f64>() / members.len().max(1) as f64
            };
            let amount: f64 = members.iter().map(|m| m.amount).sum();
            let codes: Vec<String> = members.iter().map(|m| m.code.clone()).collect();
            let board = OnlineBoard {
                node: format!("tdx:{}", name),
                name,
                count: codes.len(),
                pct,
                amount,
                leader: String::new(),
                kind: "industry".to_string(),
            };
            (board, codes)
        })
        .collect()
}

pub async fn prepare_market_and_pool<F>(
    feed: &MarketFeed,
    tdx: Option<&TdxLocal>,
    req: &ScreenerRequest,
    client_config_dir: &str,
    cancel: &CancellationToken,
    mut on_progress: F,
) -> anyhow::Result<PreparedMarket>
where
    F: FnMut(f64, &str, Option<&str>),
{
    on_progress(3.0, "拉取全市场行情快照…", Some("开始获取沪深全 A 快照"));
    let snap = feed.fetch_snapshot(false, req.force_refresh, Some(cancel)).await;
    if snap.is_empty() {
        anyhow::bail!("行情快照获取失败，请检查网络或代理设置");
    }
    if cancel.is_cancelled() {
        anyhow::bail!("任务已取消");
    }

    on_progress(
        12.0,
        "拉取个股主力资金流…",
        Some(&format!("快照获取成功：{} 只个股", snap.len())),
    );
    let flow = feed.fetch_flow(req.force_refresh, Some(cancel)).await;

    on_progress(18.0, "拉取概念与行业板块…", None);
    let raw_concepts = feed.fetch_board_list("class", Some(cancel)).await;
    let filtered_concepts: Vec<OnlineBoard> = raw_concepts
        .into_iter()
        .filter(|b| !STYLE_TOKENS.iter().any(|tok| b.name.contains(tok)))
        .collect();
    let hot_c_boards = pick_top_boards(filtered_concepts, req.concept_boards);

    let mut membership: HashMap<String, Vec<String>> = HashMap::new();
    let hot_i_boards: Vec<OnlineBoard> = if let Some(local) = tdx {
        let pairs = local_industry_online_boards(local, &snap);
        let mut raw_inds = Vec::with_capacity(pairs.len());
        for (b, members) in pairs {
            membership.insert(b.node.clone(), members);
            raw_inds.push(b);
        }
        on_progress(
            20.0,
            "加载本地行业分类成功",
            Some(&format!("行业板块取自通达信本地：{} 个", raw_inds.len())),
        );
        pick_top_boards(raw_inds, req.industry_boards)
    } else {
        let raw_inds = feed.fetch_board_list("hangye", Some(cancel)).await;
        pick_top_boards(raw_inds, req.industry_boards)
    };

    on_progress(22.0, "拉取热门板块成分股…", None);
    let need_nodes: Vec<String> = hot_c_boards
        .iter()
        .chain(hot_i_boards.iter())
        .filter(|b| !membership.contains_key(&b.node))
        .map(|b| b.node.clone())
        .collect();

    for (idx, node) in need_nodes.iter().enumerate() {
        if cancel.is_cancelled() {
            anyhow::bail!("任务已取消");
        }
        let members = feed.fetch_board_members(node, 8, Some(cancel)).await;
        membership.insert(node.clone(), members);
        if idx % 10 == 0 {
            let p = 22.0 + 6.0 * (idx as f64 / need_nodes.len().max(1) as f64);
            on_progress(p, &format!("板块成分 {}/{}", idx + 1, need_nodes.len()), None);
        }
    }

    let calc_hot_summaries = |boards: Vec<OnlineBoard>| -> (Vec<HotBoardSummary>, HashMap<String, Vec<BoardTag>>) {
        if boards.is_empty() {
            return (vec![], HashMap::new());
        }
        let mut nets_ratio = Vec::with_capacity(boards.len());
        let mut nets_abs = Vec::with_capacity(boards.len());
        let mut amts = Vec::with_capacity(boards.len());
        let mut pcts = Vec::with_capacity(boards.len());
        let mut members_vec = Vec::with_capacity(boards.len());
        for b in &boards {
            let mems = membership.get(&b.node).cloned().unwrap_or_default();
            let net: f64 = mems
                .iter()
                .filter_map(|c| flow.get(c))
                .map(|f| f.main_net)
                .sum();
            nets_abs.push(net);
            nets_ratio.push(net / b.amount.max(1.0) * 1e4);
            amts.push(b.amount.max(1.0).log10());
            pcts.push(b.pct);
            members_vec.push(mems);
        }
        let nr = pct_rank(&nets_ratio);
        let ar = pct_rank(&amts);
        let pr = pct_rank(&pcts);
        let raw_heat: Vec<f64> = (0..boards.len())
            .map(|i| 0.45 * pr[i] + 0.35 * nr[i] + 0.20 * ar[i])
            .collect();
        let heat_scores = pct_rank(&raw_heat);

        let mut summaries = Vec::with_capacity(boards.len());
        let mut code_map: HashMap<String, Vec<BoardTag>> = HashMap::new();
        for (i, b) in boards.into_iter().enumerate() {
            let hs = heat_scores[i];
            let tag = BoardTag {
                name: b.name.clone(),
                heat: hs,
                pct: b.pct,
            };
            for c in &members_vec[i] {
                code_map.entry(c.clone()).or_default().push(tag.clone());
            }
            summaries.push(HotBoardSummary {
                name: b.name,
                kind: b.kind,
                pct: b.pct,
                main_net: nets_abs[i],
                amount: b.amount,
                heat_score: hs,
                member_count: members_vec[i].len(),
            });
        }
        summaries.sort_by(|a, b| {
            b.heat_score
                .partial_cmp(&a.heat_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        (summaries, code_map)
    };

    let (hot_concepts, code2concept) = calc_hot_summaries(hot_c_boards);
    let (hot_industries, code2industry) = calc_hot_summaries(hot_i_boards);

    let block_pool: Option<HashSet<String>> = if !req.client_block.trim().is_empty() && !client_config_dir.trim().is_empty() {
        let blocks = load_client_blocks(client_config_dir, 800);
        blocks.get(&req.client_block).map(|v| v.iter().cloned().collect())
    } else {
        None
    };

    let min_fc = req.min_float_cap_yi * 1e8;
    let max_fc = req.max_float_cap_yi * 1e8;
    let min_amt = req.min_amount_wan * 1e4;

    let mut up_count = 0usize;
    let mut down_count = 0usize;
    let mut limit_up_count = 0usize;
    let mut limit_down_count = 0usize;
    let mut total_amt = 0.0f64;

    let mut pool = Vec::new();
    for s in &snap {
        if s.pct > 0.0 {
            up_count += 1;
        } else if s.pct < 0.0 {
            down_count += 1;
        }
        let lim = board_limit_pct(&s.code, &s.name);
        if s.pct >= lim - 0.5 {
            limit_up_count += 1;
        } else if s.pct <= -lim + 0.5 {
            limit_down_count += 1;
        }
        total_amt += s.amount;

        if req.exclude_st && is_st_name(&s.name) {
            continue;
        }
        if let Some(ref bp) = block_pool {
            if !bp.contains(&s.code) {
                continue;
            }
        }
        if s.float_cap < min_fc || s.float_cap > max_fc {
            continue;
        }
        if s.amount < min_amt || s.price < 2.0 {
            continue;
        }
        if req.exclude_limit_up && s.pct >= lim - 0.7 {
            continue;
        }
        if s.pct <= -(lim / 2.0).min(7.0) {
            continue;
        }
        if !req.allow_loss {
            if let Some(pe) = s.pe {
                if pe <= 0.0 {
                    continue;
                }
            }
        }
        let amp = match (s.prev_close, s.high, s.low) {
            (Some(pc), Some(h), Some(l)) if pc > 0.0 => (h - l) / pc * 100.0,
            _ => 0.0,
        };
        let fl = flow.get(&s.code);
        let main_net = fl.map(|f| f.main_net).unwrap_or(0.0);
        let main_ratio = fl.and_then(|f| f.main_ratio);
        let flow_abs = if s.float_cap > 0.0 {
            main_net / s.float_cap * 100.0
        } else {
            0.0
        };
        pool.push(PoolStock {
            snap: s.clone(),
            amp,
            main_net,
            main_ratio,
            flow_abs,
            concepts: code2concept.get(&s.code).cloned().unwrap_or_default(),
            industries: code2industry.get(&s.code).cloned().unwrap_or_default(),
            f_theme_pre: 50.0,
            f_flow_pre: 50.0,
            f_quality: 50.0,
            f_risk_pre: 50.0,
            score_pre: 0.0,
        });
    }

    on_progress(
        30.0,
        "市场池构建完成",
        Some(&format!("全市场 {} 只，符合初筛条件 {} 只", snap.len(), pool.len())),
    );

    Ok(PreparedMarket {
        snap_count: snap.len(),
        up_count,
        down_count,
        limit_up_count,
        limit_down_count,
        market_amount_yi: total_amt / 1e8,
        hot_concepts,
        hot_industries,
        pool,
    })
}

pub fn best_board_name(concepts: &[BoardTag], industries: &[BoardTag]) -> String {
    if let Some(b) = concepts
        .iter()
        .max_by(|a, b| a.heat.partial_cmp(&b.heat).unwrap_or(std::cmp::Ordering::Equal))
    {
        return b.name.clone();
    }
    if let Some(b) = industries
        .iter()
        .max_by(|a, b| a.heat.partial_cmp(&b.heat).unwrap_or(std::cmp::Ordering::Equal))
    {
        return b.name.clone();
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_half_up_limit_prices_and_st() {
        // 8.305 half-up -> 8.31 (avoid IEEE754 banker's rounding 8.30)
        assert!((round_half_up_2(8.305) - 8.31).abs() < 1e-9);
        assert!((calc_limit_up_price(7.55, "600000", "浦发银行") - 8.31).abs() < 1e-9);
        // ST 5%
        assert!((calc_limit_up_price(10.0, "600001", "*ST测试") - 10.50).abs() < 1e-9);
        assert!((calc_limit_down_price(10.0, "600001", "ST测试") - 9.50).abs() < 1e-9);
        // ChiNext / STAR 20%
        assert!((calc_limit_up_price(10.0, "300001", "特锐德") - 12.00).abs() < 1e-9);
        assert!((calc_limit_up_price(10.0, "688001", "华兴源创") - 12.00).abs() < 1e-9);
        // BSE 30%
        assert!((calc_limit_up_price(10.0, "830799", "艾融软件") - 13.00).abs() < 1e-9);
    }

    #[test]
    fn test_pct_rank_ties_and_indicators() {
        let r = pct_rank(&[10.0, 20.0, 20.0, 30.0]);
        assert!((r[0] - 0.0).abs() < 1e-6);
        assert!((r[1] - 50.0).abs() < 1e-6);
        assert!((r[2] - 50.0).abs() < 1e-6);
        assert!((r[3] - 100.0).abs() < 1e-6);

        let closes: Vec<f64> = (1..=45).map(|x| 10.0 + x as f64 * 0.1).collect();
        let (dif, dea, hist) = macd(&closes).unwrap();
        assert!(dif > 0.0 && dea > 0.0 && hist.is_finite());
        let r_val = rsi(&closes, 14).unwrap();
        assert!((r_val - 100.0).abs() < 1e-6);
    }
}
