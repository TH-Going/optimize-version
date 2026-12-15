use crate::db::Database;
use crate::engine::daily_review::sentiment_score_and_label;
use crate::models::{
    DailyBoardRow, DailySentiment, ImportSummary, ScreenerRunResult, StockPickRow,
};
use crate::tdx_local::market_of;
use calamine::{open_workbook_auto, Data, Reader};
use chrono::Local;
use once_cell::sync::Lazy;
use regex::Regex;
use rust_xlsxwriter::{Color, Format, FormatAlign, Workbook};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

static RE_DATE_IN_NOTE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(\d{4}-\d{2}-\d{2})").unwrap());

fn cell_str(d: &Data) -> String {
    match d {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => {
            if (f.fract()).abs() < 1e-9 {
                format!("{}", *f as i64)
            } else {
                format!("{}", f)
            }
        }
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => dt.to_string(),
        Data::DateTimeIso(s) => s.clone(),
        Data::DurationIso(s) => s.clone(),
        Data::Error(_) => String::new(),
    }
}

fn cell_f64(d: &Data) -> Option<f64> {
    match d {
        Data::Float(f) => Some(*f),
        Data::Int(i) => Some(*i as f64),
        Data::String(s) => {
            let t = s.trim().trim_end_matches('%');
            if t.is_empty() || t == "-" || t == "—" {
                None
            } else {
                t.parse::<f64>().ok()
            }
        }
        _ => None,
    }
}

fn cell_i64(d: &Data) -> Option<i64> {
    cell_f64(d).map(|f| f.round() as i64)
}

fn norm_date_str(s: &str) -> String {
    let t = s.trim();
    if t.len() == 8 && t.chars().all(|c| c.is_ascii_digit()) {
        format!("{}-{}-{}", &t[0..4], &t[4..6], &t[6..8])
    } else if t.len() >= 10 && &t[4..5] == "-" {
        t[..10].to_string()
    } else {
        t.to_string()
    }
}

/// 导入旧版 8 页签 `板块每日记录.xlsx` 到 SQLite
pub fn import_legacy_workbook(db: &Database, path: &Path) -> anyhow::Result<ImportSummary> {
    let mut wb = open_workbook_auto(path)?;
    let sheets = wb.sheet_names();

    let mut sentiment_map: HashMap<String, DailySentiment> = HashMap::new();
    let mut board_rows_by_date: HashMap<String, Vec<DailyBoardRow>> = HashMap::new();
    let mut latest_date_hint = Local::now().format("%Y-%m-%d").to_string();

    // 1. 情绪逐日（含多年/多日历史）
    if sheets.iter().any(|s| s == "情绪逐日") {
        if let Ok(range) = wb.worksheet_range("情绪逐日") {
            let mut rows = range.rows();
            if let Some(hdr) = rows.next() {
                let idx = header_index(hdr);
                for r in rows {
                    let td = get_str(r, &idx, "数据日期");
                    if td.is_empty() {
                        continue;
                    }
                    let td = norm_date_str(&td);
                    latest_date_hint = td.clone();
                    let lu = get_i64(r, &idx, "涨停家数").unwrap_or(0);
                    let ld = get_i64(r, &idx, "跌停家数").unwrap_or(0);
                    let bb = get_i64(r, &idx, "炸板家数").unwrap_or(0);
                    let br = get_f64(r, &idx, "炸板率").unwrap_or(0.0);
                    let mb = get_i64(r, &idx, "最高连板").unwrap_or(0);
                    let up = get_i64(r, &idx, "上涨家数").unwrap_or(0);
                    let dn = get_i64(r, &idx, "下跌家数").unwrap_or(0);
                    let fl = get_i64(r, &idx, "平盘家数").unwrap_or(0);
                    let amt_yi = get_f64(r, &idx, "两市成交额(亿)").unwrap_or(0.0);
                    let (calc_sc, calc_lbl) = sentiment_score_and_label(lu, ld, br);
                    let sc = get_f64(r, &idx, "情绪分").unwrap_or(calc_sc);
                    let lbl = {
                        let s = get_str(r, &idx, "情绪标签");
                        if s.is_empty() { calc_lbl } else { s }
                    };
                    let ur = get_f64(r, &idx, "上涨占比(%)").unwrap_or_else(|| {
                        if up + dn > 0 {
                            (up as f64 / (up + dn) as f64 * 100.0 * 10.0).round() / 10.0
                        } else {
                            0.0
                        }
                    });
                    sentiment_map.insert(
                        td.clone(),
                        DailySentiment {
                            trade_date: td,
                            limit_up: lu,
                            limit_down: ld,
                            broken_board: bb,
                            broken_rate: br,
                            max_board: mb,
                            up_count: up,
                            down_count: dn,
                            flat_count: fl,
                            total_amount: amt_yi * 1e8,
                            sentiment_score: sc,
                            sentiment_label: lbl,
                            up_ratio: ur,
                            data_source: "导入历史表".to_string(),
                            fetched_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
                            is_locked: false,
                            prev_score_diff: None,
                        },
                    );
                }
            }
        }
    }

    // 2. 每日情绪（补充数据源与精确取数时间）
    if sheets.iter().any(|s| s == "每日情绪") {
        if let Ok(range) = wb.worksheet_range("每日情绪") {
            let mut rows = range.rows();
            if let Some(hdr) = rows.next() {
                let idx = header_index(hdr);
                for r in rows {
                    let td = get_str(r, &idx, "数据日期");
                    if td.is_empty() {
                        continue;
                    }
                    let td = norm_date_str(&td);
                    latest_date_hint = td.clone();
                    let lu = get_i64(r, &idx, "涨停家数").unwrap_or(0);
                    let ld = get_i64(r, &idx, "跌停家数").unwrap_or(0);
                    let bb = get_i64(r, &idx, "炸板家数").unwrap_or(0);
                    let br = get_f64(r, &idx, "炸板率").unwrap_or(0.0);
                    let mb = get_i64(r, &idx, "最高连板").unwrap_or(0);
                    let up = get_i64(r, &idx, "上涨家数").unwrap_or(0);
                    let dn = get_i64(r, &idx, "下跌家数").unwrap_or(0);
                    let fl = get_i64(r, &idx, "平盘家数").unwrap_or(0);
                    let amt = get_f64(r, &idx, "两市成交额").unwrap_or(0.0);
                    let sc = get_f64(r, &idx, "情绪分").unwrap_or(50.0);
                    let lbl = get_str(r, &idx, "情绪标签");
                    let ds = get_str(r, &idx, "数据源");
                    let ft = get_str(r, &idx, "取数时间");
                    let ur = if up + dn > 0 {
                        (up as f64 / (up + dn) as f64 * 100.0 * 10.0).round() / 10.0
                    } else {
                        0.0
                    };
                    sentiment_map.insert(
                        td.clone(),
                        DailySentiment {
                            trade_date: td,
                            limit_up: lu,
                            limit_down: ld,
                            broken_board: bb,
                            broken_rate: br,
                            max_board: mb,
                            up_count: up,
                            down_count: dn,
                            flat_count: fl,
                            total_amount: amt,
                            sentiment_score: sc,
                            sentiment_label: lbl,
                            up_ratio: ur,
                            data_source: if ds.is_empty() { "导入历史表".to_string() } else { ds },
                            fetched_at: if ft.is_empty() {
                                Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
                            } else {
                                ft
                            },
                            is_locked: false,
                            prev_score_diff: None,
                        },
                    );
                }
            }
        }
    }

    let sentiment_days = sentiment_map.len();
    for (_, item) in sentiment_map {
        db.upsert_sentiment(&item, true)?;
    }

    // 3. 板块明细
    let mut board_count = 0usize;
    if sheets.iter().any(|s| s == "板块明细") {
        if let Ok(range) = wb.worksheet_range("板块明细") {
            let mut rows = range.rows();
            if let Some(hdr) = rows.next() {
                let idx = header_index(hdr);
                for r in rows {
                    let td = norm_date_str(&get_str(r, &idx, "数据日期"));
                    let bname = get_str(r, &idx, "板块名称");
                    if td.is_empty() || bname.is_empty() {
                        continue;
                    }
                    let btype = get_str(r, &idx, "类型");
                    let rank = get_i64(r, &idx, "排名").unwrap_or(1);
                    let pct = get_f64(r, &idx, "涨跌幅").unwrap_or(0.0);
                    let amt = get_f64(r, &idx, "成交额").unwrap_or(0.0);
                    let main_net = get_f64(r, &idx, "主力净流入");
                    let leader = get_str(r, &idx, "领涨股");
                    let ds = get_str(r, &idx, "数据源");
                    board_rows_by_date.entry(td.clone()).or_default().push(DailyBoardRow {
                        trade_date: td,
                        board_type: if btype.is_empty() { "概念".to_string() } else { btype },
                        rank,
                        board_name: bname,
                        pct,
                        amount: amt,
                        main_net,
                        leader_stock: leader,
                        data_source: if ds.is_empty() { "导入历史表".to_string() } else { ds },
                    });
                    board_count += 1;
                }
            }
        }
    }
    for (td, rows) in board_rows_by_date {
        db.replace_daily_boards(&td, &rows)?;
    }

    let mut screen_runs = 0usize;
    let mut screen_items = 0usize;

    // 4. 形态选股（第1行注释，第2行表头）
    if sheets.iter().any(|s| s == "形态选股") {
        if let Ok(range) = wb.worksheet_range("形态选股") {
            let mut rows_iter = range.rows();
            let note = rows_iter
                .next()
                .and_then(|r| r.first())
                .map(cell_str)
                .unwrap_or_default();
            let td = RE_DATE_IN_NOTE
                .captures(&note)
                .map(|c| c[1].to_string())
                .unwrap_or_else(|| latest_date_hint.clone());
            if let Some(hdr) = rows_iter.next() {
                let idx = header_index(hdr);
                let mut had_any = false;
                for r in rows_iter {
                    let code = format!("{:0>6}", get_str(r, &idx, "代码"));
                    let name = get_str(r, &idx, "名称");
                    if code == "000000" || name.is_empty() {
                        continue;
                    }
                    had_any = true;
                    let rank = get_i64(r, &idx, "排名").unwrap_or(1) as usize;
                    let price = get_f64(r, &idx, "现价").unwrap_or(0.0);
                    let pct = get_f64(r, &idx, "涨幅%").unwrap_or(0.0);
                    let score = get_f64(r, &idx, "综合分").unwrap_or(0.0);
                    let p_score = get_f64(r, &idx, "形态分").unwrap_or(0.0);
                    let f_theme = get_f64(r, &idx, "题材分").unwrap_or(50.0);
                    let f_flow = get_f64(r, &idx, "资金分").unwrap_or(50.0);
                    let retrace = get_f64(r, &idx, "回撤%");
                    let shrink = get_f64(r, &idx, "缩量%");
                    let run_gain = get_f64(r, &idx, "段涨幅%");
                    let pull_days = get_i64(r, &idx, "回调天数").map(|v| v as usize);
                    let start_type = get_str(r, &idx, "启动方式");
                    let sigs: Vec<String> = get_str(r, &idx, "止跌信号")
                        .split('、')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    let best_board = get_str(r, &idx, "所属题材");
                    let main_net = get_f64(r, &idx, "主力净额(亿)").unwrap_or(0.0) * 1e8;
                    let float_cap = get_f64(r, &idx, "流通市值(亿)").unwrap_or(0.0) * 1e8;
                    let turnover = get_f64(r, &idx, "换手%").unwrap_or(0.0);

                    let row = StockPickRow {
                        rank,
                        code,
                        name,
                        price,
                        pct,
                        score,
                        f_theme,
                        f_flow,
                        f_trend: p_score,
                        f_quality: 50.0,
                        f_risk: 50.0,
                        main_net,
                        main_ratio: 0.0,
                        flow_5d: 0.0,
                        flow_days_up: 0,
                        float_cap,
                        mcap: float_cap,
                        turnover,
                        amount: 0.0,
                        pe: None,
                        pb: None,
                        gain_5d: 0.0,
                        gain_60d: 0.0,
                        dist_high_60d: 0.0,
                        rsi14: None,
                        best_board: best_board.clone(),
                        concepts: vec![],
                        industries: vec![],
                        reason: format!("【导入形态选股】{} · 题材 {}", start_type, best_board),
                        pattern_id: Some("pullback_stop".to_string()),
                        pattern_name: Some("放量回调止跌".to_string()),
                        pattern_score: Some(p_score),
                        run_start: None,
                        run_end: None,
                        run_gain,
                        run_days: None,
                        pull_days,
                        retrace,
                        shrink,
                        start_type: Some(start_type),
                        signals: sigs,
                        annotation: None,
                    };
                    db.upsert_imported_pick_row(
                        &td,
                        "pattern",
                        "放量回调止跌",
                        &row,
                        None,
                        None,
                        None,
                        &Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
                    )?;
                    screen_items += 1;
                }
                if had_any {
                    screen_runs += 1;
                }
            }
        }
    }

    // 5. 五因子选股（第1行注释，第2行表头）
    if sheets.iter().any(|s| s == "五因子选股") {
        if let Ok(range) = wb.worksheet_range("五因子选股") {
            let mut rows_iter = range.rows();
            let note = rows_iter
                .next()
                .and_then(|r| r.first())
                .map(cell_str)
                .unwrap_or_default();
            let td = RE_DATE_IN_NOTE
                .captures(&note)
                .map(|c| c[1].to_string())
                .unwrap_or_else(|| latest_date_hint.clone());
            if let Some(hdr) = rows_iter.next() {
                let idx = header_index(hdr);
                let mut had_any = false;
                for r in rows_iter {
                    let code = format!("{:0>6}", get_str(r, &idx, "代码"));
                    let name = get_str(r, &idx, "名称");
                    if code == "000000" || name.is_empty() {
                        continue;
                    }
                    had_any = true;
                    let rank = get_i64(r, &idx, "排名").unwrap_or(1) as usize;
                    let price = get_f64(r, &idx, "现价").unwrap_or(0.0);
                    let pct = get_f64(r, &idx, "涨跌幅%").unwrap_or(0.0);
                    let score = get_f64(r, &idx, "综合分").unwrap_or(0.0);
                    let f_theme = get_f64(r, &idx, "题材分").unwrap_or(50.0);
                    let f_flow = get_f64(r, &idx, "资金分").unwrap_or(50.0);
                    let f_trend = get_f64(r, &idx, "趋势分").unwrap_or(50.0);
                    let f_quality = get_f64(r, &idx, "质量分").unwrap_or(50.0);
                    let f_risk = get_f64(r, &idx, "风险分").unwrap_or(50.0);
                    let main_net = get_f64(r, &idx, "主力净额(万)").unwrap_or(0.0) * 1e4;
                    let float_cap = get_f64(r, &idx, "流通市值(亿)").unwrap_or(0.0) * 1e8;
                    let turnover = get_f64(r, &idx, "换手%").unwrap_or(0.0);
                    let amount = get_f64(r, &idx, "成交额(万)").unwrap_or(0.0) * 1e4;
                    let best_board = get_str(r, &idx, "所属板块");
                    let reason = get_str(r, &idx, "入选理由");

                    let row = StockPickRow {
                        rank,
                        code,
                        name,
                        price,
                        pct,
                        score,
                        f_theme,
                        f_flow,
                        f_trend,
                        f_quality,
                        f_risk,
                        main_net,
                        main_ratio: 0.0,
                        flow_5d: 0.0,
                        flow_days_up: 0,
                        float_cap,
                        mcap: float_cap,
                        turnover,
                        amount,
                        pe: None,
                        pb: None,
                        gain_5d: 0.0,
                        gain_60d: 0.0,
                        dist_high_60d: 0.0,
                        rsi14: None,
                        best_board,
                        concepts: vec![],
                        industries: vec![],
                        reason,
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
                    };
                    db.upsert_imported_pick_row(
                        &td,
                        "factor",
                        "均衡",
                        &row,
                        None,
                        None,
                        None,
                        &Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
                    )?;
                    screen_items += 1;
                }
                if had_any {
                    screen_runs += 1;
                }
            }
        }
    }

    Ok(ImportSummary {
        sentiment_days,
        board_rows: board_count,
        screen_runs,
        screen_items,
        message: format!(
            "导入完成：情绪 {} 天、板块明细 {} 条、选股榜单 {} 批（{} 只）",
            sentiment_days, board_count, screen_runs, screen_items
        ),
    })
}

/// 导入旧版 `形态库.csv`（25 列 UTF-8 BOM CSV）
pub fn import_legacy_pattern_csv(db: &Database, path: &Path) -> anyhow::Result<ImportSummary> {
    let bytes = fs::read(path)?;
    let txt = String::from_utf8_lossy(&bytes);
    let txt_clean = txt.trim_start_matches('\u{feff}');
    let mut rdr = csv::Reader::from_reader(txt_clean.as_bytes());
    let headers = rdr.headers()?.clone();
    let idx: HashMap<String, usize> = headers
        .iter()
        .enumerate()
        .map(|(i, h)| (h.trim().to_string(), i))
        .collect();

    let mut count = 0usize;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    for rec in rdr.records() {
        let rec = rec?;
        let get = |k: &str| -> String {
            idx.get(k)
                .and_then(|&i| rec.get(i))
                .unwrap_or("")
                .trim()
                .to_string()
        };
        let get_f = |k: &str| -> Option<f64> {
            let s = get(k);
            if s.is_empty() { None } else { s.parse::<f64>().ok() }
        };
        let td = norm_date_str(&get("记录日"));
        let code = format!("{:0>6}", get("代码"));
        let name = get("名称");
        if td.is_empty() || name.is_empty() {
            continue;
        }
        let n1 = get_f("次日涨幅%");
        let n5 = get_f("5日涨幅%");
        let p_score = get_f("形态分").unwrap_or(0.0);
        let row = StockPickRow {
            rank: (count + 1),
            code,
            name,
            price: get_f("现价").unwrap_or(0.0),
            pct: get_f("涨幅%").unwrap_or(0.0),
            score: get_f("综合分").unwrap_or(0.0),
            f_theme: get_f("主题分").unwrap_or(50.0),
            f_flow: get_f("资金分").unwrap_or(50.0),
            f_trend: p_score,
            f_quality: 50.0,
            f_risk: 50.0,
            main_net: get_f("主力净额(亿)").unwrap_or(0.0) * 1e8,
            main_ratio: 0.0,
            flow_5d: 0.0,
            flow_days_up: 0,
            float_cap: get_f("流通市值(亿)").unwrap_or(0.0) * 1e8,
            mcap: 0.0,
            turnover: get_f("换手%").unwrap_or(0.0),
            amount: 0.0,
            pe: None,
            pb: None,
            gain_5d: 0.0,
            gain_60d: 0.0,
            dist_high_60d: 0.0,
            rsi14: None,
            best_board: get("所属题材"),
            concepts: vec![],
            industries: vec![],
            reason: get("理由"),
            pattern_id: Some("pullback_stop".to_string()),
            pattern_name: Some("放量回调止跌".to_string()),
            pattern_score: Some(p_score),
            run_start: Some(get("上涨段起点")).filter(|s| !s.is_empty()),
            run_end: Some(get("上涨段终点")).filter(|s| !s.is_empty()),
            run_gain: get_f("段涨幅%"),
            run_days: get_f("段天数").map(|x| x as usize),
            pull_days: get_f("回调天数").map(|x| x as usize),
            retrace: get_f("回撤%"),
            shrink: get_f("缩量%"),
            start_type: Some(get("启动方式")).filter(|s| !s.is_empty()),
            signals: get("止跌信号")
                .split('/')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            annotation: None,
        };
        db.upsert_imported_pick_row(&td, "pattern", "放量回调止跌", &row, n1, n5, None, &now)?;
        count += 1;
    }

    Ok(ImportSummary {
        sentiment_days: 0,
        board_rows: 0,
        screen_runs: if count > 0 { 1 } else { 0 },
        screen_items: count,
        message: format!("导入形态库 CSV 完成：{} 条历史记录", count),
    })
}

fn header_index(hdr: &[Data]) -> HashMap<String, usize> {
    hdr.iter()
        .enumerate()
        .map(|(i, c)| (cell_str(c), i))
        .collect()
}

fn get_str(row: &[Data], idx: &HashMap<String, usize>, col: &str) -> String {
    idx.get(col)
        .and_then(|&i| row.get(i))
        .map(cell_str)
        .unwrap_or_default()
}

fn get_f64(row: &[Data], idx: &HashMap<String, usize>, col: &str) -> Option<f64> {
    idx.get(col).and_then(|&i| row.get(i)).and_then(cell_f64)
}

fn get_i64(row: &[Data], idx: &HashMap<String, usize>, col: &str) -> Option<i64> {
    idx.get(col).and_then(|&i| row.get(i)).and_then(cell_i64)
}

fn display_width(s: &str) -> f64 {
    s.chars()
        .map(|ch| if ch as u32 > 127 { 2.1 } else { 1.1 })
        .sum()
}

/// 导出 100% 兼容原版 8 页签的 `板块每日记录.xlsx`
pub fn export_legacy_8sheet_workbook(db: &Database, target_path: &Path) -> anyhow::Result<PathBuf> {
    let mut wb = Workbook::new();

    let fmt_hdr = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0xF2F2F2))
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter);
    let fmt_center = Format::new()
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter);
    let fmt_left = Format::new()
        .set_align(FormatAlign::Left)
        .set_align(FormatAlign::VerticalCenter);
    let fmt_red = Format::new()
        .set_font_color(Color::RGB(0xC00000))
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter);
    let fmt_green = Format::new()
        .set_font_color(Color::RGB(0x008000))
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter);
    let fmt_top3 = Format::new()
        .set_bold()
        .set_font_color(Color::RGB(0xC00000))
        .set_background_color(Color::RGB(0xFFF2CC))
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter);
    let fmt_note = Format::new().set_font_size(9).set_font_color(Color::RGB(0x808080));

    // 1. 概念排名对比
    {
        let ws = wb.add_worksheet();
        ws.set_name("概念排名对比")?;
        let matrix = db.get_concept_rank_matrix()?;
        let mut heads = vec![
            "板块名称".to_string(),
            "上榜次数".to_string(),
            "最好排名".to_string(),
            "平均排名".to_string(),
            "较上日".to_string(),
        ];
        heads.extend(matrix.dates.clone());
        let mut col_w: Vec<f64> = heads.iter().map(|h| display_width(h)).collect();
        for (c, h) in heads.iter().enumerate() {
            ws.write_string_with_format(0, c as u16, h, &fmt_hdr)?;
        }
        for (ri, r) in matrix.rows.iter().enumerate() {
            let row_idx = (ri + 1) as u32;
            ws.write_string_with_format(row_idx, 0, &r.board_name, &fmt_left)?;
            ws.write_number_with_format(row_idx, 1, r.hit_count as f64, &fmt_center)?;
            ws.write_number_with_format(row_idx, 2, r.best_rank as f64, &fmt_center)?;
            ws.write_number_with_format(row_idx, 3, r.avg_rank, &fmt_center)?;
            let diff_fmt = if r.prev_diff_text.starts_with('▲') {
                &fmt_red
            } else if r.prev_diff_text.starts_with('▼') {
                &fmt_green
            } else {
                &fmt_center
            };
            ws.write_string_with_format(row_idx, 4, &r.prev_diff_text, diff_fmt)?;
            col_w[0] = col_w[0].max(display_width(&r.board_name));
            col_w[4] = col_w[4].max(display_width(&r.prev_diff_text));
            for (di, rk) in r.ranks_by_date.iter().enumerate() {
                if let Some(v) = rk {
                    let f = if *v <= 3 { &fmt_top3 } else { &fmt_center };
                    ws.write_number_with_format(row_idx, (5 + di) as u16, *v as f64, f)?;
                }
            }
        }
        for (c, w) in col_w.iter().enumerate() {
            ws.set_column_width(c as u16, (w + 3.0).clamp(9.0, 42.0))?;
        }
        ws.set_freeze_panes(1, 1)?;
    }

    // 2. 情绪逐日
    let sentiments = db.list_sentiments(0)?;
    {
        let ws = wb.add_worksheet();
        ws.set_name("情绪逐日")?;
        let heads = [
            "数据日期", "涨停家数", "跌停家数", "炸板家数", "炸板率", "最高连板",
            "上涨家数", "下跌家数", "平盘家数", "两市成交额(亿)", "情绪分", "情绪标签", "上涨占比(%)",
        ];
        for (c, h) in heads.iter().enumerate() {
            ws.write_string_with_format(0, c as u16, *h, &fmt_hdr)?;
            ws.set_column_width(c as u16, (display_width(h) + 4.0).max(11.0))?;
        }
        for (ri, s) in sentiments.iter().enumerate() {
            let r = (ri + 1) as u32;
            ws.write_string_with_format(r, 0, &s.trade_date, &fmt_center)?;
            ws.write_number_with_format(r, 1, s.limit_up as f64, &fmt_center)?;
            ws.write_number_with_format(r, 2, s.limit_down as f64, &fmt_center)?;
            ws.write_number_with_format(r, 3, s.broken_board as f64, &fmt_center)?;
            ws.write_number_with_format(r, 4, s.broken_rate, &fmt_center)?;
            ws.write_number_with_format(r, 5, s.max_board as f64, &fmt_center)?;
            ws.write_number_with_format(r, 6, s.up_count as f64, &fmt_center)?;
            ws.write_number_with_format(r, 7, s.down_count as f64, &fmt_center)?;
            ws.write_number_with_format(r, 8, s.flat_count as f64, &fmt_center)?;
            ws.write_number_with_format(r, 9, (s.total_amount / 1e8 * 100.0).round() / 100.0, &fmt_center)?;
            ws.write_number_with_format(r, 10, s.sentiment_score, &fmt_center)?;
            ws.write_string_with_format(r, 11, &s.sentiment_label, &fmt_center)?;
            ws.write_number_with_format(r, 12, s.up_ratio, &fmt_center)?;
        }
        ws.set_freeze_panes(1, 1)?;
    }

    // 3. 涨幅对比
    {
        let ws = wb.add_worksheet();
        ws.set_name("涨幅对比")?;
        let gm = db.get_gain_matrix()?;
        let mut heads = vec!["类型".to_string(), "板块名称".to_string()];
        heads.extend(gm.dates.clone());
        let mut col_w: Vec<f64> = heads.iter().map(|h| display_width(h)).collect();
        for (c, h) in heads.iter().enumerate() {
            ws.write_string_with_format(0, c as u16, h, &fmt_hdr)?;
        }
        for (ri, r) in gm.rows.iter().enumerate() {
            let row_idx = (ri + 1) as u32;
            ws.write_string_with_format(row_idx, 0, &r.board_type, &fmt_center)?;
            ws.write_string_with_format(row_idx, 1, &r.board_name, &fmt_left)?;
            col_w[1] = col_w[1].max(display_width(&r.board_name));
            for (di, g) in r.gains_by_date.iter().enumerate() {
                if let Some(v) = g {
                    let f = if *v > 0.0 { &fmt_red } else if *v < 0.0 { &fmt_green } else { &fmt_center };
                    ws.write_number_with_format(row_idx, (2 + di) as u16, *v, f)?;
                }
            }
        }
        for (c, w) in col_w.iter().enumerate() {
            ws.set_column_width(c as u16, (w + 3.0).clamp(10.0, 40.0))?;
        }
        ws.set_freeze_panes(1, 2)?;
    }

    // 4. 板块明细
    {
        let ws = wb.add_worksheet();
        ws.set_name("板块明细")?;
        let rows = db.list_boards(None, None)?;
        let heads = [
            "数据日期", "类型", "榜单", "排名", "板块名称", "涨跌幅", "成交额", "主力净流入", "领涨股", "数据源",
        ];
        let mut col_w: Vec<f64> = heads.iter().map(|h| display_width(h)).collect();
        for (c, h) in heads.iter().enumerate() {
            ws.write_string_with_format(0, c as u16, *h, &fmt_hdr)?;
        }
        for (ri, b) in rows.iter().enumerate() {
            let r = (ri + 1) as u32;
            ws.write_string_with_format(r, 0, &b.trade_date, &fmt_center)?;
            ws.write_string_with_format(r, 1, &b.board_type, &fmt_center)?;
            ws.write_string_with_format(r, 2, "涨幅前10", &fmt_center)?;
            ws.write_number_with_format(r, 3, b.rank as f64, if b.rank <= 3 { &fmt_top3 } else { &fmt_center })?;
            ws.write_string_with_format(r, 4, &b.board_name, &fmt_left)?;
            let pf = if b.pct > 0.0 { &fmt_red } else if b.pct < 0.0 { &fmt_green } else { &fmt_center };
            ws.write_number_with_format(r, 5, b.pct, pf)?;
            ws.write_number_with_format(r, 6, b.amount, &fmt_center)?;
            if let Some(mn) = b.main_net {
                ws.write_number_with_format(r, 7, mn, &fmt_center)?;
            }
            ws.write_string_with_format(r, 8, &b.leader_stock, &fmt_left)?;
            ws.write_string_with_format(r, 9, &b.data_source, &fmt_center)?;
            col_w[4] = col_w[4].max(display_width(&b.board_name));
            col_w[9] = col_w[9].max(display_width(&b.data_source));
        }
        for (c, w) in col_w.iter().enumerate() {
            ws.set_column_width(c as u16, (w + 3.0).clamp(9.0, 36.0))?;
        }
        ws.set_freeze_panes(1, 1)?;
    }

    // 5. 每日情绪（最新单日快照）
    {
        let ws = wb.add_worksheet();
        ws.set_name("每日情绪")?;
        let heads = [
            "涨停家数", "跌停家数", "炸板家数", "炸板率", "最高连板", "上涨家数",
            "下跌家数", "平盘家数", "两市成交额", "情绪分", "情绪标签", "数据日期", "数据源", "取数时间",
        ];
        for (c, h) in heads.iter().enumerate() {
            ws.write_string_with_format(0, c as u16, *h, &fmt_hdr)?;
            ws.set_column_width(c as u16, (display_width(h) + 5.0).max(11.0))?;
        }
        if let Some(s) = sentiments.first() {
            ws.write_number_with_format(1, 0, s.limit_up as f64, &fmt_center)?;
            ws.write_number_with_format(1, 1, s.limit_down as f64, &fmt_center)?;
            ws.write_number_with_format(1, 2, s.broken_board as f64, &fmt_center)?;
            ws.write_number_with_format(1, 3, s.broken_rate, &fmt_center)?;
            ws.write_number_with_format(1, 4, s.max_board as f64, &fmt_center)?;
            ws.write_number_with_format(1, 5, s.up_count as f64, &fmt_center)?;
            ws.write_number_with_format(1, 6, s.down_count as f64, &fmt_center)?;
            ws.write_number_with_format(1, 7, s.flat_count as f64, &fmt_center)?;
            ws.write_number_with_format(1, 8, s.total_amount, &fmt_center)?;
            ws.write_number_with_format(1, 9, s.sentiment_score, &fmt_center)?;
            ws.write_string_with_format(1, 10, &s.sentiment_label, &fmt_center)?;
            ws.write_string_with_format(1, 11, &s.trade_date, &fmt_center)?;
            ws.write_string_with_format(1, 12, &s.data_source, &fmt_center)?;
            ws.write_string_with_format(1, 13, &s.fetched_at, &fmt_center)?;
            ws.set_column_width(13, 22.0)?;
        }
        ws.set_freeze_panes(1, 0)?;
    }

    // 6. 热点追踪
    {
        let ws = wb.add_worksheet();
        ws.set_name("热点追踪")?;
        let hotspots = db.compute_hotspots()?;
        let heads = [
            "首次上榜日", "最近上榜日", "连续上榜天数", "累计上榜次数",
            "最佳排名", "阶段", "板块名称", "类型", "数据日期",
        ];
        let mut col_w: Vec<f64> = heads.iter().map(|h| display_width(h)).collect();
        for (c, h) in heads.iter().enumerate() {
            ws.write_string_with_format(0, c as u16, *h, &fmt_hdr)?;
        }
        for (ri, h) in hotspots.iter().enumerate() {
            let r = (ri + 1) as u32;
            ws.write_string_with_format(r, 0, &h.first_date, &fmt_center)?;
            ws.write_string_with_format(r, 1, &h.last_date, &fmt_center)?;
            ws.write_number_with_format(r, 2, h.consecutive_days as f64, &fmt_center)?;
            ws.write_number_with_format(r, 3, h.total_hits as f64, &fmt_center)?;
            ws.write_number_with_format(r, 4, h.best_rank as f64, &fmt_center)?;
            ws.write_string_with_format(r, 5, &h.stage, &fmt_center)?;
            ws.write_string_with_format(r, 6, &h.board_name, &fmt_left)?;
            ws.write_string_with_format(r, 7, &h.board_type, &fmt_center)?;
            ws.write_string_with_format(r, 8, &h.last_date, &fmt_center)?;
            col_w[6] = col_w[6].max(display_width(&h.board_name));
        }
        for (c, w) in col_w.iter().enumerate() {
            ws.set_column_width(c as u16, (w + 3.0).clamp(11.0, 36.0))?;
        }
        ws.set_freeze_panes(1, 0)?;
    }

    // 7. 形态选股
    {
        let ws = wb.add_worksheet();
        ws.set_name("形态选股")?;
        let pat_latest = db.get_latest_rows_by_mode("pattern", None)?;
        let note = match &pat_latest {
            Some((b, rows)) => format!(
                "{} · 生成 {} · 命中 {} 只（按综合分排序）",
                b.strategy_name, b.created_at, rows.len()
            ),
            None => "形态选股 · 暂无记录".to_string(),
        };
        ws.write_string_with_format(0, 0, &note, &fmt_note)?;
        let heads = [
            "排名", "代码", "名称", "现价", "涨幅%", "综合分", "形态分", "题材分", "资金分",
            "回撤%", "缩量%", "段涨幅%", "回调天数", "启动方式", "止跌信号", "所属题材",
            "主力净额(亿)", "流通市值(亿)", "换手%",
        ];
        for (c, h) in heads.iter().enumerate() {
            ws.write_string_with_format(1, c as u16, *h, &fmt_hdr)?;
            ws.set_column_width(c as u16, (display_width(h) + 3.0).clamp(8.0, 38.0))?;
        }
        if let Some((_, rows)) = pat_latest {
            for (ri, x) in rows.iter().enumerate() {
                let r = (ri + 2) as u32;
                ws.write_number_with_format(r, 0, (ri + 1) as f64, &fmt_center)?;
                ws.write_string_with_format(r, 1, &x.code, &fmt_center)?;
                ws.write_string_with_format(r, 2, &x.name, &fmt_left)?;
                ws.write_number_with_format(r, 3, x.price, &fmt_center)?;
                let pf = if x.pct > 0.0 { &fmt_red } else if x.pct < 0.0 { &fmt_green } else { &fmt_center };
                ws.write_number_with_format(r, 4, (x.pct * 100.0).round() / 100.0, pf)?;
                ws.write_number_with_format(r, 5, x.score, &fmt_center)?;
                ws.write_number_with_format(r, 6, x.pattern_score.unwrap_or(x.f_trend), &fmt_center)?;
                ws.write_number_with_format(r, 7, x.f_theme, &fmt_center)?;
                ws.write_number_with_format(r, 8, x.f_flow, &fmt_center)?;
                ws.write_number_with_format(r, 9, x.retrace.unwrap_or(0.0), &fmt_center)?;
                ws.write_number_with_format(r, 10, x.shrink.unwrap_or(0.0), &fmt_center)?;
                ws.write_number_with_format(r, 11, x.run_gain.unwrap_or(0.0), &fmt_center)?;
                ws.write_number_with_format(r, 12, x.pull_days.unwrap_or(0) as f64, &fmt_center)?;
                ws.write_string_with_format(r, 13, x.start_type.as_deref().unwrap_or(""), &fmt_center)?;
                ws.write_string_with_format(r, 14, &x.signals.join("、"), &fmt_left)?;
                ws.write_string_with_format(r, 15, &x.best_board, &fmt_left)?;
                ws.write_number_with_format(r, 16, (x.main_net / 1e8 * 100.0).round() / 100.0, &fmt_center)?;
                ws.write_number_with_format(r, 17, (x.float_cap / 1e8 * 10.0).round() / 10.0, &fmt_center)?;
                ws.write_number_with_format(r, 18, (x.turnover * 100.0).round() / 100.0, &fmt_center)?;
            }
            ws.set_column_width(14, 34.0)?;
            ws.set_column_width(15, 16.0)?;
        }
        ws.set_freeze_panes(2, 2)?;
    }

    // 8. 五因子选股
    {
        let ws = wb.add_worksheet();
        ws.set_name("五因子选股")?;
        let fac_latest = db.get_latest_rows_by_mode("factor", None)?;
        let note = match &fac_latest {
            Some((b, rows)) => format!("五因子综合({}) · 生成 {} · 榜单 {} 只", b.strategy_name, b.created_at, rows.len()),
            None => "五因子选股 · 暂无记录".to_string(),
        };
        ws.write_string_with_format(0, 0, &note, &fmt_note)?;
        let heads = [
            "排名", "代码", "名称", "现价", "涨跌幅%", "综合分", "题材分", "资金分", "趋势分",
            "质量分", "风险分", "主力净额(万)", "流通市值(亿)", "换手%", "成交额(万)", "所属板块", "入选理由",
        ];
        for (c, h) in heads.iter().enumerate() {
            ws.write_string_with_format(1, c as u16, *h, &fmt_hdr)?;
            ws.set_column_width(c as u16, (display_width(h) + 3.0).clamp(8.0, 56.0))?;
        }
        if let Some((_, rows)) = fac_latest {
            for (ri, x) in rows.iter().enumerate() {
                let r = (ri + 2) as u32;
                ws.write_number_with_format(r, 0, (ri + 1) as f64, &fmt_center)?;
                ws.write_string_with_format(r, 1, &x.code, &fmt_center)?;
                ws.write_string_with_format(r, 2, &x.name, &fmt_left)?;
                ws.write_number_with_format(r, 3, x.price, &fmt_center)?;
                let pf = if x.pct > 0.0 { &fmt_red } else if x.pct < 0.0 { &fmt_green } else { &fmt_center };
                ws.write_number_with_format(r, 4, (x.pct * 100.0).round() / 100.0, pf)?;
                ws.write_number_with_format(r, 5, x.score, &fmt_center)?;
                ws.write_number_with_format(r, 6, x.f_theme, &fmt_center)?;
                ws.write_number_with_format(r, 7, x.f_flow, &fmt_center)?;
                ws.write_number_with_format(r, 8, x.f_trend, &fmt_center)?;
                ws.write_number_with_format(r, 9, x.f_quality, &fmt_center)?;
                ws.write_number_with_format(r, 10, x.f_risk, &fmt_center)?;
                ws.write_number_with_format(r, 11, (x.main_net / 1e4 * 10.0).round() / 10.0, &fmt_center)?;
                ws.write_number_with_format(r, 12, (x.float_cap / 1e8 * 10.0).round() / 10.0, &fmt_center)?;
                ws.write_number_with_format(r, 13, (x.turnover * 100.0).round() / 100.0, &fmt_center)?;
                ws.write_number_with_format(r, 14, (x.amount / 1e4).round(), &fmt_center)?;
                ws.write_string_with_format(r, 15, &x.best_board, &fmt_left)?;
                ws.write_string_with_format(r, 16, &x.reason, &fmt_left)?;
            }
            ws.set_column_width(16, 60.0)?;
        }
        ws.set_freeze_panes(2, 2)?;
    }

    save_workbook_with_lock_fallback(&mut wb, target_path)
}

pub fn export_screener_excel(res: &ScreenerRunResult, target_path: &Path) -> anyhow::Result<PathBuf> {
    let mut wb = Workbook::new();
    let fmt_title = Format::new().set_bold().set_font_size(14);
    let fmt_sub = Format::new().set_font_size(9).set_font_color(Color::RGB(0x707070));
    let fmt_hdr = Format::new()
        .set_bold()
        .set_font_color(Color::White)
        .set_background_color(Color::RGB(0x1F4E79))
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter);
    let fmt_center = Format::new().set_align(FormatAlign::Center).set_align(FormatAlign::VerticalCenter);
    let fmt_left = Format::new().set_align(FormatAlign::Left).set_align(FormatAlign::VerticalCenter);
    let fmt_red = Format::new().set_font_color(Color::RGB(0xC00000)).set_align(FormatAlign::Center);
    let fmt_green = Format::new().set_font_color(Color::RGB(0x008000)).set_align(FormatAlign::Center);

    {
        let ws = wb.add_worksheet();
        ws.set_name("选股结果")?;
        ws.write_string_with_format(0, 0, &format!("五行智能选股 · {}", res.strategy_name), &fmt_title)?;
        ws.write_string_with_format(
            1,
            0,
            &format!(
                "生成时间：{}   全市场：{} 只   股票池：{} 只   涨/跌：{}/{}   成交额：{:.0} 亿",
                res.created_at, res.snap_count, res.pool_count, res.up_count, res.down_count, res.market_amount_yi
            ),
            &fmt_sub,
        )?;

        let heads = [
            "排名", "代码", "名称", "现价", "涨跌幅%", "综合分", "题材分", "资金分", "趋势/形态",
            "质量分", "风险分", "主力净额(万)", "主力占比%", "5日净流入(万)", "流通市值(亿)",
            "换手%", "成交额(万)", "所属板块", "入选理由",
        ];
        let widths = [7.0, 9.0, 11.0, 9.0, 9.0, 9.0, 9.0, 9.0, 10.0, 9.0, 9.0, 13.0, 10.0, 14.0, 12.0, 9.0, 12.0, 18.0, 68.0];
        for (c, (h, w)) in heads.iter().zip(widths.iter()).enumerate() {
            ws.write_string_with_format(3, c as u16, *h, &fmt_hdr)?;
            ws.set_column_width(c as u16, *w)?;
        }
        for (ri, x) in res.rows.iter().enumerate() {
            let r = (ri + 4) as u32;
            ws.write_number_with_format(r, 0, x.rank as f64, &fmt_center)?;
            ws.write_string_with_format(r, 1, &x.code, &fmt_center)?;
            ws.write_string_with_format(r, 2, &x.name, &fmt_left)?;
            ws.write_number_with_format(r, 3, x.price, &fmt_center)?;
            let pf = if x.pct > 0.0 { &fmt_red } else if x.pct < 0.0 { &fmt_green } else { &fmt_center };
            ws.write_number_with_format(r, 4, (x.pct * 100.0).round() / 100.0, pf)?;
            ws.write_number_with_format(r, 5, x.score, &fmt_center)?;
            ws.write_number_with_format(r, 6, x.f_theme, &fmt_center)?;
            ws.write_number_with_format(r, 7, x.f_flow, &fmt_center)?;
            ws.write_number_with_format(r, 8, x.f_trend, &fmt_center)?;
            ws.write_number_with_format(r, 9, x.f_quality, &fmt_center)?;
            ws.write_number_with_format(r, 10, x.f_risk, &fmt_center)?;
            ws.write_number_with_format(r, 11, (x.main_net / 1e4 * 10.0).round() / 10.0, &fmt_center)?;
            ws.write_number_with_format(r, 12, (x.main_ratio * 100.0).round() / 100.0, &fmt_center)?;
            ws.write_number_with_format(r, 13, (x.flow_5d / 1e4 * 10.0).round() / 10.0, &fmt_center)?;
            ws.write_number_with_format(r, 14, (x.float_cap / 1e8 * 10.0).round() / 10.0, &fmt_center)?;
            ws.write_number_with_format(r, 15, (x.turnover * 100.0).round() / 100.0, &fmt_center)?;
            ws.write_number_with_format(r, 16, (x.amount / 1e4).round(), &fmt_center)?;
            ws.write_string_with_format(r, 17, &x.best_board, &fmt_left)?;
            ws.write_string_with_format(r, 18, &x.reason, &fmt_left)?;
        }
        ws.set_freeze_panes(4, 2)?;
    }

    {
        let ws2 = wb.add_worksheet();
        ws2.set_name("热点板块")?;
        ws2.write_string_with_format(0, 0, "概念板块", &fmt_hdr)?;
        ws2.write_string_with_format(0, 1, "涨跌幅%", &fmt_hdr)?;
        ws2.write_string_with_format(0, 2, "板块主力净流入(亿)", &fmt_hdr)?;
        ws2.write_string_with_format(0, 3, "热度分", &fmt_hdr)?;
        for (i, b) in res.hot_concepts.iter().take(15).enumerate() {
            let r = (i + 1) as u32;
            ws2.write_string_with_format(r, 0, &b.name, &fmt_left)?;
            ws2.write_number_with_format(r, 1, (b.pct * 100.0).round() / 100.0, &fmt_center)?;
            ws2.write_number_with_format(r, 2, (b.main_net / 1e8 * 100.0).round() / 100.0, &fmt_center)?;
            ws2.write_number_with_format(r, 3, b.heat_score.round(), &fmt_center)?;
        }
        ws2.set_column_width(0, 18.0)?;
        ws2.set_column_width(1, 10.0)?;
        ws2.set_column_width(2, 20.0)?;
        ws2.set_column_width(3, 10.0)?;
    }

    save_workbook_with_lock_fallback(&mut wb, target_path)
}

/// 导出通达信自定义板块 `.ebk` 文件（1=沪, 0=深, 2=京）
pub fn export_tdx_ebk(codes: &[String], target_path: &Path) -> anyhow::Result<PathBuf> {
    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut lines = Vec::with_capacity(codes.len());
    for raw in codes {
        let c = format!("{:0>6}", raw.trim());
        let prefix = match market_of(&c) {
            "sh" => "1",
            "bj" => "2",
            _ => "0",
        };
        lines.push(format!("{}{}", prefix, c));
    }
    fs::write(target_path, lines.join("\r\n"))?;
    Ok(target_path.to_path_buf())
}

fn save_workbook_with_lock_fallback(wb: &mut Workbook, target_path: &Path) -> anyhow::Result<PathBuf> {
    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_path = target_path.with_extension("tmp.xlsx");
    wb.save(&tmp_path)?;
    match fs::rename(&tmp_path, target_path) {
        Ok(_) => Ok(target_path.to_path_buf()),
        Err(_) => {
            let stamp = Local::now().format("%H%M%S").to_string();
            let stem = target_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("export");
            let alt = target_path.with_file_name(format!("{}_锁定{}.xlsx", stem, stamp));
            fs::rename(&tmp_path, &alt)?;
            Ok(alt)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sample_xlsx_roundtrip_and_ebk() {
        let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("sample_board_daily.xlsx");
        assert!(sample.is_file(), "Missing sample_board_daily.xlsx");

        let dir = std::env::temp_dir().join(format!("wuxing_io_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = Database::open_at(&dir.join("io.db"), &dir.to_string_lossy()).unwrap();

        let summary = import_legacy_workbook(&db, &sample).unwrap();
        assert!(summary.sentiment_days >= 1);
        assert!(summary.board_rows >= 20);
        assert!(summary.screen_items >= 50);

        let exported = dir.join("roundtrip_out.xlsx");
        let saved = export_legacy_8sheet_workbook(&db, &exported).unwrap();
        assert!(saved.is_file());

        let wb2 = open_workbook_auto(&saved).unwrap();
        let expected_sheets = vec![
            "概念排名对比",
            "情绪逐日",
            "涨幅对比",
            "板块明细",
            "每日情绪",
            "热点追踪",
            "形态选股",
            "五因子选股",
        ];
        assert_eq!(wb2.sheet_names(), expected_sheets);

        let ebk_path = dir.join("picks.ebk");
        export_tdx_ebk(&["600519".to_string(), "300750".to_string(), "830799".to_string()], &ebk_path).unwrap();
        let ebk_txt = fs::read_to_string(&ebk_path).unwrap();
        assert_eq!(ebk_txt, "1600519\r\n0300750\r\n2830799");

        let _ = fs::remove_dir_all(&dir);
    }
}
