use crate::models::{DailyBoardRow, KlineBar};
use encoding_rs::GB18030;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

pub fn market_of(code: &str) -> &'static str {
    let c = format!("{:0>6}", code);
    let p3 = &c[..3];
    if matches!(
        p3,
        "920" | "430" | "830" | "831" | "832" | "833" | "834" | "835" | "836" | "837" | "838" | "839"
    ) {
        return "bj";
    }
    match c.chars().next().unwrap_or('0') {
        '6' | '5' | '9' => "sh",
        '0' | '1' | '2' | '3' => "sz",
        '4' | '8' => "bj",
        _ => "sz",
    }
}

pub fn is_a_share_hs(code: &str) -> bool {
    code.len() == 6
        && matches!(
            &code[..3],
            "600" | "601" | "603" | "605" | "688" | "689" | "000" | "001" | "002" | "003" | "300" | "301"
        )
}

pub fn is_a_share_all(code: &str) -> bool {
    is_a_share_hs(code) || (code.len() == 6 && market_of(code) == "bj")
}

pub fn is_st_name(name: &str) -> bool {
    let upper = name.to_uppercase();
    upper.contains("ST") || name.contains('退')
}

pub fn board_limit_pct(code: &str, name: &str) -> f64 {
    if is_st_name(name) {
        return 5.0;
    }
    if code.len() >= 3 && matches!(&code[..3], "300" | "301" | "688" | "689") {
        return 20.0;
    }
    if market_of(code) == "bj" {
        return 30.0;
    }
    10.0
}

pub fn auto_detect_tdx_root() -> String {
    let drives = ["D:", "C:", "E:", "F:", "G:"];
    let names = [
        "股票软件",
        "new_tdx",
        "tdx",
        "通达信",
        "zd_zs",
        "jcb_tdx",
        "Program Files\\new_tdx",
        "Program Files (x86)\\new_tdx",
    ];
    for d in drives {
        for n in names {
            let p = PathBuf::from(format!("{}\\{}", d, n));
            if TdxLocal::is_valid_dir(&p) {
                return p.to_string_lossy().to_string();
            }
        }
    }
    String::new()
}

#[derive(Debug, Clone)]
pub struct TdxBoardMeta {
    pub code: String,
    pub name: String,
    pub board_type: String, // "行业" | "概念"
}

#[derive(Debug, Clone)]
pub struct RawSnapshot {
    pub code: String,
    pub name: String,
    pub price: f64,
    pub pct: f64,
    pub open: Option<f64>,
    pub high: Option<f64>,
    pub low: Option<f64>,
    pub prev_close: Option<f64>,
    pub volume: f64,
    pub amount: f64,
    pub turnover: Option<f64>,
    pub pe: Option<f64>,
    pub pb: Option<f64>,
    pub mcap: f64,
    pub float_cap: f64,
}

#[derive(Debug, Clone)]
pub struct TdxLocal {
    pub root: PathBuf,
    pub vipdoc: PathBuf,
    pub hq_cache: PathBuf,
}

impl TdxLocal {
    pub fn new<P: AsRef<Path>>(root: P) -> Option<Self> {
        let root_path = root.as_ref().to_path_buf();
        if !Self::is_valid_dir(&root_path) {
            return None;
        }
        Some(Self {
            vipdoc: root_path.join("vipdoc"),
            hq_cache: root_path.join("T0002").join("hq_cache"),
            root: root_path,
        })
    }

    pub fn is_valid_dir(root: &Path) -> bool {
        if !root.is_dir() {
            return false;
        }
        let v = root.join("vipdoc");
        v.join("sh").join("lday").is_dir() && v.join("sz").join("lday").is_dir()
    }

    pub fn day_path(&self, code: &str) -> PathBuf {
        let c = format!("{:0>6}", code);
        let m = market_of(&c);
        self.vipdoc
            .join(m)
            .join("lday")
            .join(format!("{}{}.day", m, c))
    }

    pub fn latest_index_date(&self) -> Option<String> {
        let bars = self.read_day_file(&self.vipdoc.join("sh").join("lday").join("sh000001.day"), Some(2));
        bars.last().map(|b| b.date.clone())
    }

    pub fn count_local_stocks(&self) -> usize {
        let mut count = 0usize;
        for m in ["sh", "sz", "bj"] {
            let dir = self.vipdoc.join(m).join("lday");
            if let Ok(entries) = fs::read_dir(dir) {
                count += entries
                    .flatten()
                    .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("day"))
                    .count();
            }
        }
        count
    }

    fn read_gbk(path: &Path) -> Option<String> {
        let bytes = fs::read(path).ok()?;
        let (decoded, _, _) = GB18030.decode(&bytes);
        Some(decoded.into_owned())
    }

    pub fn names_map(&self) -> HashMap<String, String> {
        let mut map = HashMap::new();
        let p = self.hq_cache.join("infoharbor_ex.code");
        if let Some(txt) = Self::read_gbk(&p) {
            for line in txt.lines() {
                let parts: Vec<&str> = line.split('|').collect();
                if parts.len() >= 2 {
                    let code = parts[0].trim();
                    if !code.is_empty() && code.chars().all(|c| c.is_ascii_digit()) {
                        map.insert(format!("{:0>6}", code), parts[1].trim().to_string());
                    }
                }
            }
        }
        map
    }

    pub fn industry_map(&self) -> HashMap<String, String> {
        let mut tname = HashMap::new();
        for fname in ["tdxzs.cfg", "tdxzs3.cfg"] {
            let p = self.hq_cache.join(fname);
            if let Some(txt) = Self::read_gbk(&p) {
                for line in txt.lines() {
                    let parts: Vec<&str> = line.split('|').collect();
                    if parts.len() >= 6 {
                        let tcode = parts[5].trim();
                        if tcode.starts_with('T') {
                            tname.entry(tcode.to_string()).or_insert_with(|| parts[0].trim().to_string());
                        }
                    }
                }
            }
        }

        let mut cmap = HashMap::new();
        let p = self.hq_cache.join("tdxhy.cfg");
        if let Some(txt) = Self::read_gbk(&p) {
            for line in txt.lines() {
                let parts: Vec<&str> = line.split('|').collect();
                if parts.len() >= 3 {
                    let raw_code = parts[1].trim();
                    let tcode = parts[2].trim();
                    if !raw_code.is_empty() && !tcode.is_empty() {
                        let code = format!("{:0>6}", raw_code);
                        let name = tname.get(tcode).cloned().unwrap_or_else(|| tcode.to_string());
                        cmap.insert(code, name);
                    }
                }
            }
        }
        cmap
    }

    pub fn board_index_metas(&self) -> Vec<TdxBoardMeta> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for fname in ["tdxzs.cfg", "tdxzs3.cfg"] {
            let p = self.hq_cache.join(fname);
            if let Some(txt) = Self::read_gbk(&p) {
                for line in txt.lines() {
                    let parts: Vec<&str> = line.split('|').collect();
                    if parts.len() < 5 {
                        continue;
                    }
                    let name = parts[0].trim();
                    let bcode = parts[1].trim();
                    let cls = parts[2].trim();
                    let level = parts[4].trim();
                    if !bcode.starts_with("88") || !bcode.chars().all(|c| c.is_ascii_digit()) {
                        continue;
                    }
                    // 行业板块只取二级行业 (level == "1")，避免煤炭/电力等一级重复
                    let board_type = if cls == "2" && level == "1" {
                        "行业"
                    } else if cls == "4" {
                        "概念"
                    } else {
                        continue;
                    };
                    if seen.insert((board_type.to_string(), bcode.to_string())) {
                        out.push(TdxBoardMeta {
                            code: bcode.to_string(),
                            name: name.to_string(),
                            board_type: board_type.to_string(),
                        });
                    }
                }
            }
        }
        out
    }

    pub fn find_board_day_file(&self, bcode: &str) -> Option<PathBuf> {
        for m in ["sh", "ds", "sz"] {
            let p1 = self.vipdoc.join(m).join("lday").join(format!("{}{}.day", m, bcode));
            if p1.is_file() {
                return Some(p1);
            }
            let p2 = self.vipdoc.join(m).join("lday").join(format!("{}.day", bcode));
            if p2.is_file() {
                return Some(p2);
            }
        }
        None
    }

    /// 从本地板块指数日线计算最新交易日行业/概念前10名
    pub fn local_board_top10(&self) -> Option<(String, Vec<DailyBoardRow>, Vec<DailyBoardRow>)> {
        let metas = self.board_index_metas();
        if metas.is_empty() {
            return None;
        }
        let target_date = self.latest_index_date()?;

        let results: Vec<(String, String, f64, f64)> = metas
            .par_iter()
            .filter_map(|m| {
                let path = self.find_board_day_file(&m.code)?;
                let bars = self.read_day_file(&path, Some(2));
                if bars.len() < 2 {
                    return None;
                }
                let cur = &bars[bars.len() - 1];
                let prev = &bars[bars.len() - 2];
                if cur.date != target_date || prev.close <= 0.0 {
                    return None;
                }
                let pct = ((cur.close / prev.close - 1.0) * 100.0 * 100.0).round() / 100.0;
                Some((m.board_type.clone(), m.name.clone(), pct, cur.amount))
            })
            .collect();

        if results.is_empty() {
            return None;
        }

        let mut inds: Vec<_> = results.iter().filter(|r| r.0 == "行业").cloned().collect();
        let mut cons: Vec<_> = results.iter().filter(|r| r.0 == "概念").cloned().collect();
        inds.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
        cons.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
        inds.truncate(10);
        cons.truncate(10);

        let ind_rows = inds
            .into_iter()
            .enumerate()
            .map(|(i, (_, name, pct, amt))| DailyBoardRow {
                trade_date: target_date.clone(),
                board_type: "行业".to_string(),
                rank: (i + 1) as i64,
                board_name: name,
                pct,
                amount: amt,
                main_net: None,
                leader_stock: String::new(),
                data_source: "通达信(本地日线)".to_string(),
            })
            .collect();

        let con_rows = cons
            .into_iter()
            .enumerate()
            .map(|(i, (_, name, pct, amt))| DailyBoardRow {
                trade_date: target_date.clone(),
                board_type: "概念".to_string(),
                rank: (i + 1) as i64,
                board_name: name,
                pct,
                amount: amt,
                main_net: None,
                leader_stock: String::new(),
                data_source: "通达信(本地日线)".to_string(),
            })
            .collect();

        Some((target_date, ind_rows, con_rows))
    }

    pub fn read_day_file(&self, path: &Path, limit: Option<usize>) -> Vec<KlineBar> {
        let mut f = match File::open(path) {
            Ok(f) => f,
            Err(_) => return vec![],
        };
        let len = match f.metadata() {
            Ok(m) => m.len() as usize,
            Err(_) => return vec![],
        };
        let n = len / 32;
        if n == 0 {
            return vec![];
        }
        let start = match limit {
            Some(lim) if lim > 0 && lim < n => n - lim,
            _ => 0,
        };
        if start > 0 && f.seek(SeekFrom::Start((start * 32) as u64)).is_err() {
            return vec![];
        }
        let mut buf = Vec::with_capacity((n - start) * 32);
        if f.read_to_end(&mut buf).is_err() {
            return vec![];
        }

        let mut out = Vec::with_capacity(buf.len() / 32);
        for chunk in buf.chunks_exact(32) {
            let date_num = u32::from_le_bytes(chunk[0..4].try_into().unwrap());
            let open_i = u32::from_le_bytes(chunk[4..8].try_into().unwrap());
            let high_i = u32::from_le_bytes(chunk[8..12].try_into().unwrap());
            let low_i = u32::from_le_bytes(chunk[12..16].try_into().unwrap());
            let close_i = u32::from_le_bytes(chunk[16..20].try_into().unwrap());
            let amount = f32::from_le_bytes(chunk[20..24].try_into().unwrap()) as f64;
            let vol = u32::from_le_bytes(chunk[24..28].try_into().unwrap()) as f64;
            if date_num < 19900101 || close_i == 0 {
                continue;
            }
            let y = date_num / 10000;
            let m = (date_num / 100) % 100;
            let d = date_num % 100;
            out.push(KlineBar {
                date: format!("{:04}-{:02}-{:02}", y, m, d),
                open: open_i as f64 / 100.0,
                high: high_i as f64 / 100.0,
                low: low_i as f64 / 100.0,
                close: close_i as f64 / 100.0,
                vol,
                amount,
            });
        }
        out
    }

    pub fn kline(&self, code: &str, days: usize, adjust: bool, name_hint: &str) -> Vec<KlineBar> {
        let p = self.day_path(code);
        let mut bars = self.read_day_file(&p, Some(days + 60));
        if bars.is_empty() {
            return vec![];
        }
        if adjust {
            Self::approx_qfq(&mut bars, code, name_hint);
        }
        if bars.len() > days {
            bars = bars.split_off(bars.len() - days);
        }
        for b in &mut bars {
            b.open = (b.open * 100.0).round() / 100.0;
            b.high = (b.high * 100.0).round() / 100.0;
            b.low = (b.low * 100.0).round() / 100.0;
            b.close = (b.close * 100.0).round() / 100.0;
        }
        bars
    }

    /// 基于除权跳空识别的近似前复权
    pub fn approx_qfq(bars: &mut [KlineBar], code: &str, name_hint: &str) {
        let n = bars.len();
        if n < 2 {
            return;
        }
        let thr = 1.0 - board_limit_pct(code, name_hint) / 100.0 - 0.04;
        let mut factors = vec![1.0f64; n];
        let mut f = 1.0f64;
        for i in (1..n).rev() {
            factors[i] = f;
            let prev_c = bars[i - 1].close;
            let cur_o = bars[i].open;
            if prev_c > 0.0 && cur_o > 0.0 {
                let ratio = cur_o / prev_c;
                if ratio < thr && ratio > 0.1 {
                    f *= ratio;
                }
            }
        }
        factors[0] = f;
        for (b, k) in bars.iter_mut().zip(factors.iter()) {
            if (*k - 1.0).abs() > 1e-9 {
                b.open *= *k;
                b.high *= *k;
                b.low *= *k;
                b.close *= *k;
            }
        }
    }

    /// 枚举本地 A 股代码（按沪深京）
    pub fn list_local_codes(&self, include_bj: bool) -> Vec<String> {
        let markets: &[&str] = if include_bj { &["sh", "sz", "bj"] } else { &["sh", "sz"] };
        let mut codes = Vec::new();
        for m in markets {
            let dir = self.vipdoc.join(m).join("lday");
            if let Ok(entries) = fs::read_dir(dir) {
                for e in entries.flatten() {
                    let fname = e.file_name().to_string_lossy().to_string();
                    if fname.ends_with(".day") && fname.len() == 12 {
                        let code = &fname[2..8];
                        let ok = if include_bj {
                            is_a_share_all(code)
                        } else {
                            is_a_share_hs(code)
                        };
                        if ok {
                            codes.push(code.to_string());
                        }
                    }
                }
            }
        }
        codes
    }
}

/// 读取外部「五行智投」等客户端自定义板块目录（blockdata.txt + blockstocks.txt）
pub fn load_client_blocks(config_dir: &str, max_stocks: usize) -> HashMap<String, Vec<String>> {
    let mut out = HashMap::new();
    if config_dir.trim().is_empty() {
        return out;
    }
    let dir = Path::new(config_dir);
    let bs_path = dir.join("blockstocks.txt");
    let bd_path = dir.join("blockdata.txt");
    if !bs_path.is_file() || !bd_path.is_file() {
        return out;
    }
    let bd_txt = match fs::read_to_string(&bd_path) {
        Ok(s) => s,
        Err(_) => return out,
    };
    let bs_txt = match fs::read_to_string(&bs_path) {
        Ok(s) => s,
        Err(_) => return out,
    };
    let bd: serde_json::Value = match serde_json::from_str(&bd_txt) {
        Ok(v) => v,
        Err(_) => return out,
    };
    let bs: serde_json::Value = match serde_json::from_str(&bs_txt) {
        Ok(v) => v,
        Err(_) => return out,
    };

    let mut names = HashMap::new();
    let mut stack = vec![&bd];
    while let Some(node) = stack.pop() {
        match node {
            serde_json::Value::Object(map) => {
                if let (Some(c), Some(n)) = (map.get("code"), map.get("name").and_then(|v| v.as_str())) {
                    let code_str = match c {
                        serde_json::Value::String(s) => s.clone(),
                        serde_json::Value::Number(num) => num.to_string(),
                        _ => String::new(),
                    };
                    if !code_str.is_empty() {
                        names.insert(code_str, n.trim().to_string());
                    }
                }
                for v in map.values() {
                    if v.is_object() || v.is_array() {
                        stack.push(v);
                    }
                }
            }
            serde_json::Value::Array(arr) => {
                for v in arr {
                    stack.push(v);
                }
            }
            _ => {}
        }
    }

    if let Some(blocks) = bs.get("result").and_then(|r| r.get("blocks")).and_then(|b| b.as_array()) {
        for blk in blocks {
            let bcode = blk
                .get("code")
                .map(|c| match c {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Number(n) => n.to_string(),
                    _ => String::new(),
                })
                .unwrap_or_default();
            let Some(bname) = names.get(&bcode) else { continue };
            let Some(stocks) = blk.get("stocks").and_then(|s| s.as_array()) else { continue };
            if stocks.is_empty() || stocks.len() > max_stocks {
                continue;
            }
            let entry: &mut Vec<String> = out.entry(bname.clone()).or_default();
            for s in stocks {
                let raw = s
                    .get("code")
                    .map(|c| match c {
                        serde_json::Value::String(st) => st.clone(),
                        serde_json::Value::Number(n) => n.to_string(),
                        _ => String::new(),
                    })
                    .unwrap_or_default();
                let c = format!("{:0>6}", raw.trim());
                if is_a_share_hs(&c) && !entry.contains(&c) {
                    entry.push(c);
                }
            }
            if entry.is_empty() {
                out.remove(bname);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_day_record(buf: &mut Vec<u8>, date: u32, o: f64, h: f64, l: f64, c: f64, amt: f32, vol: u32) {
        buf.extend_from_slice(&date.to_le_bytes());
        buf.extend_from_slice(&((o * 100.0).round() as u32).to_le_bytes());
        buf.extend_from_slice(&((h * 100.0).round() as u32).to_le_bytes());
        buf.extend_from_slice(&((l * 100.0).round() as u32).to_le_bytes());
        buf.extend_from_slice(&((c * 100.0).round() as u32).to_le_bytes());
        buf.extend_from_slice(&amt.to_le_bytes());
        buf.extend_from_slice(&vol.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
    }

    #[test]
    fn test_day_binary_parse_and_approx_qfq() {
        let dir = std::env::temp_dir().join(format!("wuxing_tdx_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("vipdoc/sh/lday")).unwrap();
        fs::create_dir_all(dir.join("vipdoc/sz/lday")).unwrap();

        let mut raw = Vec::new();
        // 除权前 20.00 -> 除权后开盘 10.00（10送10除权跳空 50%）
        write_day_record(&mut raw, 20261210, 19.8, 20.2, 19.7, 20.0, 1e8, 50000);
        write_day_record(&mut raw, 20261211, 10.0, 10.5, 9.9, 10.2, 1e8, 100000);
        write_day_record(&mut raw, 20261214, 10.2, 10.6, 10.1, 10.5, 1.2e8, 110000);
        fs::write(dir.join("vipdoc/sh/lday/sh600000.day"), raw).unwrap();

        let tdx = TdxLocal::new(&dir).unwrap();
        let bars = tdx.kline("600000", 10, true, "浦发银行");
        assert_eq!(bars.len(), 3);
        assert_eq!(bars[0].date, "2026-12-10");
        // 前复权后 2026-12-10 收盘应约等于 10.00
        assert!((bars[0].close - 10.0).abs() < 0.05);
        assert!((bars[2].close - 10.5).abs() < 0.01);
        let _ = fs::remove_dir_all(&dir);
    }
}
