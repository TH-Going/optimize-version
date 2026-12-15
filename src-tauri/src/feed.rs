use crate::models::{DataSourceHealth, KlineBar};
use crate::tdx_local::{is_a_share_all, is_a_share_hs, market_of, RawSnapshot, TdxLocal};
use chrono::{Local, Timelike};
use encoding_rs::GB18030;
use once_cell::sync::Lazy;
use regex::Regex;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::{Client, Proxy};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

const SINA_LIST: &str =
    "https://vip.stock.finance.sina.com.cn/quotes_service/api/json_v2.php/Market_Center.getHQNodeData";
const SINA_COUNT: &str =
    "https://vip.stock.finance.sina.com.cn/quotes_service/api/json_v2.php/Market_Center.getHQNodeStockCount";
const SINA_FLOW: &str =
    "https://vip.stock.finance.sina.com.cn/quotes_service/api/json_v2.php/MoneyFlow.ssl_bkzj_ssggzj";
const SINA_FLOW_HIS: &str =
    "https://vip.stock.finance.sina.com.cn/quotes_service/api/json_v2.php/MoneyFlow.ssl_qsfx_zjlrqs";
const SINA_BOARD: &str = "https://vip.stock.finance.sina.com.cn/q/view/newFLJK.php";
const TX_KLINE: &str = "https://proxy.finance.qq.com/ifzqgtimg/appstock/app/fqkline/get";
const TX_KLINE_ALT: &str = "https://web.ifzq.gtimg.cn/appstock/app/fqkline/get";
const SINA_KLINE: &str =
    "https://quotes.sina.cn/cn/api/json_v2.php/CN_MarketDataService.getKLineData";

static RE_BOARD_JSON: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?s)=\s*(\{.*\})").unwrap());

#[derive(Debug, Clone)]
pub struct Ipv4OnlyResolver;

impl Resolve for Ipv4OnlyResolver {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let host = name.as_str().to_string();
            let addrs = tokio::net::lookup_host((host.as_str(), 0)).await?;
            let v4: Vec<SocketAddr> = addrs.filter(|a| a.is_ipv4()).collect();
            if v4.is_empty() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("No IPv4 address for {}", host),
                )
                .into());
            }
            let iter: Addrs = Box::new(v4.into_iter());
            Ok(iter)
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlowInfo {
    pub main_net: f64,
    pub main_ratio: Option<f64>,
    pub net_all: f64,
    pub r0_net: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlowHistoryBar {
    pub date: String,
    pub main: f64,
    pub net_all: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineBoard {
    pub node: String,
    pub name: String,
    pub count: usize,
    pub pct: f64,
    pub amount: f64,
    pub leader: String,
    pub kind: String, // "concept" | "industry"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedSnapshotRow {
    code: String,
    name: String,
    price: f64,
    pct: f64,
    open: Option<f64>,
    high: Option<f64>,
    low: Option<f64>,
    prev_close: Option<f64>,
    volume: f64,
    amount: f64,
    turnover: Option<f64>,
    pe: Option<f64>,
    pb: Option<f64>,
    mcap: f64,
    float_cap: f64,
}

impl From<&RawSnapshot> for CachedSnapshotRow {
    fn from(s: &RawSnapshot) -> Self {
        Self {
            code: s.code.clone(),
            name: s.name.clone(),
            price: s.price,
            pct: s.pct,
            open: s.open,
            high: s.high,
            low: s.low,
            prev_close: s.prev_close,
            volume: s.volume,
            amount: s.amount,
            turnover: s.turnover,
            pe: s.pe,
            pb: s.pb,
            mcap: s.mcap,
            float_cap: s.float_cap,
        }
    }
}

impl From<CachedSnapshotRow> for RawSnapshot {
    fn from(s: CachedSnapshotRow) -> Self {
        Self {
            code: s.code,
            name: s.name,
            price: s.price,
            pct: s.pct,
            open: s.open,
            high: s.high,
            low: s.low,
            prev_close: s.prev_close,
            volume: s.volume,
            amount: s.amount,
            turnover: s.turnover,
            pe: s.pe,
            pb: s.pb,
            mcap: s.mcap,
            float_cap: s.float_cap,
        }
    }
}

pub struct MarketFeed {
    client: Client,
    cache_dir: PathBuf,
    sina_pace: Arc<Mutex<Instant>>,
    tx_pace: Arc<Mutex<Instant>>,
}

impl MarketFeed {
    pub fn new(cache_dir: &Path, http_proxy: &str) -> anyhow::Result<Self> {
        let mut builder = Client::builder()
            .dns_resolver(Arc::new(Ipv4OnlyResolver))
            .timeout(Duration::from_secs(12))
            .connect_timeout(Duration::from_secs(6))
            .user_agent(UA);

        let proxy_trimmed = http_proxy.trim();
        if !proxy_trimmed.is_empty() {
            builder = builder.proxy(Proxy::all(proxy_trimmed)?);
        }

        let client = builder.build()?;
        Ok(Self {
            client,
            cache_dir: cache_dir.to_path_buf(),
            sina_pace: Arc::new(Mutex::new(Instant::now() - Duration::from_secs(1))),
            tx_pace: Arc::new(Mutex::new(Instant::now() - Duration::from_secs(1))),
        })
    }

    async fn pace_domain(&self, is_sina: bool, min_gap_ms: u64) {
        let lock = if is_sina { &self.sina_pace } else { &self.tx_pace };
        let mut last = lock.lock().await;
        let elapsed = last.elapsed();
        let target = Duration::from_millis(min_gap_ms);
        if elapsed < target {
            tokio::time::sleep(target - elapsed).await;
        }
        *last = Instant::now();
    }

    async fn get_text(
        &self,
        url: &str,
        query: &[(&str, String)],
        is_sina: bool,
        gbk: bool,
        min_gap_ms: u64,
        retries: usize,
        cancel: Option<&CancellationToken>,
    ) -> Option<String> {
        for attempt in 0..retries {
            if let Some(tok) = cancel {
                if tok.is_cancelled() {
                    return None;
                }
            }
            self.pace_domain(is_sina, min_gap_ms).await;
            let req = self
                .client
                .get(url)
                .query(query)
                .header("Referer", "https://finance.sina.com.cn/")
                .header("Accept", "*/*");
            match req.send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(bytes) = resp.bytes().await {
                        let txt = if gbk {
                            GB18030.decode(&bytes).0.into_owned()
                        } else {
                            String::from_utf8_lossy(&bytes).into_owned()
                        };
                        let trimmed = txt.trim().to_string();
                        if !trimmed.is_empty() {
                            return Some(trimmed);
                        }
                    }
                }
                _ => {}
            }
            if attempt + 1 < retries {
                tokio::time::sleep(Duration::from_millis(350 * (attempt as u64 + 1))).await;
            }
        }
        None
    }

    fn cache_ttl_secs() -> u64 {
        let now = Local::now();
        let closed = now.hour() > 15 || (now.hour() == 15 && now.minute() >= 5);
        if closed {
            24 * 3600
        } else {
            180
        }
    }

    fn cache_path(&self, key: &str) -> PathBuf {
        let day = Local::now().format("%Y%m%d");
        self.cache_dir.join(format!("{}_{}.json", key, day))
    }

    fn load_cache<T: for<'de> Deserialize<'de>>(&self, key: &str, max_age_secs: Option<u64>) -> Option<T> {
        let p = self.cache_path(key);
        if !p.is_file() {
            return None;
        }
        if let Some(ttl) = max_age_secs {
            if let Ok(meta) = fs::metadata(&p) {
                if let Ok(mtime) = meta.modified() {
                    if let Ok(age) = SystemTime::now().duration_since(mtime) {
                        if age.as_secs() > ttl {
                            return None;
                        }
                    }
                }
            }
        }
        let txt = fs::read_to_string(&p).ok()?;
        serde_json::from_str(&txt).ok()
    }

    fn save_cache<T: Serialize>(&self, key: &str, val: &T) {
        let _ = fs::create_dir_all(&self.cache_dir);
        let p = self.cache_path(key);
        if let Ok(txt) = serde_json::to_string(val) {
            let _ = fs::write(p, txt);
        }
    }

    pub fn tx_symbol(code: &str) -> String {
        let c = format!("{:0>6}", code);
        let prefix = if c.starts_with('5') || c.starts_with('6') || c.starts_with('9') {
            "sh"
        } else if market_of(&c) == "bj" {
            "bj"
        } else {
            "sz"
        };
        format!("{}{}", prefix, c)
    }

    fn sym_to_code(sym: &str) -> String {
        let s = sym.trim().to_lowercase();
        if s.len() >= 8 && matches!(&s[..2], "sh" | "sz" | "bj") {
            s[2..].to_string()
        } else {
            format!("{:0>6}", s)
        }
    }

    fn parse_num(v: Option<&serde_json::Value>) -> Option<f64> {
        let val = v?;
        match val {
            serde_json::Value::Number(n) => n.as_f64(),
            serde_json::Value::String(s) => {
                let t = s.trim();
                if t.is_empty() || t == "-" {
                    None
                } else {
                    t.parse::<f64>().ok()
                }
            }
            _ => None,
        }
    }

    pub async fn fetch_snapshot(
        &self,
        include_bj: bool,
        refresh: bool,
        cancel: Option<&CancellationToken>,
    ) -> Vec<RawSnapshot> {
        let cache_key = if include_bj { "snapshot_all" } else { "snapshot" };
        if !refresh {
            if let Some(cached) = self.load_cache::<Vec<CachedSnapshotRow>>(cache_key, Some(Self::cache_ttl_secs())) {
                if !cached.is_empty() {
                    return cached.into_iter().map(Into::into).collect();
                }
            }
        }

        let node = if include_bj { "hs_a" } else { "hs_a" };
        let count_txt = self
            .get_text(
                SINA_COUNT,
                &[("node", node.to_string())],
                true,
                false,
                80,
                2,
                cancel,
            )
            .await;
        let total = count_txt
            .and_then(|s| s.trim_matches('"').parse::<usize>().ok())
            .unwrap_or(5500);
        let pages = ((total + 99) / 100).max(1);

        let sem = Arc::new(tokio::sync::Semaphore::new(6));
        let mut handles = Vec::with_capacity(pages);
        for page in 1..=pages {
            let permit = sem.clone();
            let this_client = self.client.clone();
            let sina_pace = self.sina_pace.clone();
            let c_tok = cancel.cloned();
            handles.push(tokio::spawn(async move {
                let _p = permit.acquire().await.ok()?;
                if let Some(ref t) = c_tok {
                    if t.is_cancelled() {
                        return None;
                    }
                }
                for attempt in 0..3 {
                    {
                        let mut last = sina_pace.lock().await;
                        let elapsed = last.elapsed();
                        if elapsed < Duration::from_millis(55) {
                            tokio::time::sleep(Duration::from_millis(55) - elapsed).await;
                        }
                        *last = Instant::now();
                    }
                    let resp = this_client
                        .get(SINA_LIST)
                        .query(&[
                            ("page", page.to_string()),
                            ("num", "100".to_string()),
                            ("sort", "symbol".to_string()),
                            ("asc", "1".to_string()),
                            ("node", "hs_a".to_string()),
                            ("_s_r_a", "page".to_string()),
                        ])
                        .header("Referer", "https://finance.sina.com.cn/")
                        .send()
                        .await;
                    if let Ok(r) = resp {
                        if r.status().is_success() {
                            if let Ok(rows) = r.json::<Vec<serde_json::Value>>().await {
                                return Some((page, rows));
                            }
                        }
                    }
                    if attempt < 2 {
                        tokio::time::sleep(Duration::from_millis(350 * (attempt as u64 + 1))).await;
                    }
                }
                None
            }));
        }

        let mut paged: Vec<(usize, Vec<serde_json::Value>)> = Vec::new();
        for h in handles {
            if let Ok(Some(res)) = h.await {
                paged.push(res);
            }
        }
        paged.sort_by_key(|x| x.0);

        let mut out = Vec::new();
        for (_, rows) in paged {
            for r in rows {
                let sym = r
                    .get("symbol")
                    .or_else(|| r.get("code"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let code = Self::sym_to_code(sym);
                let ok = if include_bj {
                    is_a_share_all(&code)
                } else {
                    is_a_share_hs(&code)
                };
                if !ok {
                    continue;
                }
                let Some(price) = Self::parse_num(r.get("trade")) else { continue };
                if price <= 0.0 {
                    continue;
                }
                out.push(RawSnapshot {
                    code,
                    name: r
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string(),
                    price,
                    pct: Self::parse_num(r.get("changepercent")).unwrap_or(0.0),
                    open: Self::parse_num(r.get("open")),
                    high: Self::parse_num(r.get("high")),
                    low: Self::parse_num(r.get("low")),
                    prev_close: Self::parse_num(r.get("settlement")),
                    volume: Self::parse_num(r.get("volume")).unwrap_or(0.0),
                    amount: Self::parse_num(r.get("amount")).unwrap_or(0.0),
                    turnover: Self::parse_num(r.get("turnoverratio")),
                    pe: Self::parse_num(r.get("per")),
                    pb: Self::parse_num(r.get("pb")),
                    mcap: Self::parse_num(r.get("mktcap")).unwrap_or(0.0) * 1e4,
                    float_cap: Self::parse_num(r.get("nmc")).unwrap_or(0.0) * 1e4,
                });
            }
        }

        if !out.is_empty() {
            let cached: Vec<CachedSnapshotRow> = out.iter().map(Into::into).collect();
            self.save_cache(cache_key, &cached);
        }
        out
    }

    /// 实测修正口径：新浪资金流接口 `r0_net` 为主力净流入，`r3_net` 为小单（散户）净流入，不再将小单混入主力。
    pub async fn fetch_flow(
        &self,
        refresh: bool,
        cancel: Option<&CancellationToken>,
    ) -> HashMap<String, FlowInfo> {
        if !refresh {
            if let Some(cached) =
                self.load_cache::<HashMap<String, FlowInfo>>("flow", Some(Self::cache_ttl_secs()))
            {
                if !cached.is_empty() {
                    return cached;
                }
            }
        }

        let mut out = HashMap::new();
        for page in 1..=8 {
            if let Some(tok) = cancel {
                if tok.is_cancelled() {
                    break;
                }
            }
            let txt = self
                .get_text(
                    SINA_FLOW,
                    &[
                        ("page", page.to_string()),
                        ("num", "1000".to_string()),
                        ("sort", "netamount".to_string()),
                        ("asc", "0".to_string()),
                        ("bankuai", String::new()),
                        ("shichang", String::new()),
                    ],
                    true,
                    false,
                    140,
                    3,
                    cancel,
                )
                .await;
            let Some(t) = txt else { continue };
            let Ok(rows) = serde_json::from_str::<Vec<serde_json::Value>>(&t) else { continue };
            if rows.is_empty() {
                break;
            }
            for r in rows {
                let sym = r
                    .get("symbol")
                    .or_else(|| r.get("code"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let code = Self::sym_to_code(sym);
                if !is_a_share_hs(&code) {
                    continue;
                }
                let net_all = Self::parse_num(r.get("netamount")).unwrap_or(0.0);
                let r0 = Self::parse_num(r.get("r0_net")).unwrap_or(net_all);
                let ratio_raw = Self::parse_num(r.get("r0x_ratio"))
                    .or_else(|| Self::parse_num(r.get("ratioamount")).map(|x| x * 100.0));
                out.insert(
                    code,
                    FlowInfo {
                        main_net: r0,
                        main_ratio: ratio_raw,
                        net_all,
                        r0_net: r0,
                    },
                );
            }
        }

        if !out.is_empty() {
            self.save_cache("flow", &out);
        }
        out
    }

    pub async fn fetch_flow_history(
        &self,
        code: &str,
        days: usize,
        cancel: Option<&CancellationToken>,
    ) -> Vec<FlowHistoryBar> {
        let sym = Self::tx_symbol(code);
        let txt = self
            .get_text(
                SINA_FLOW_HIS,
                &[
                    ("page", "1".to_string()),
                    ("num", days.to_string()),
                    ("sort", "opendate".to_string()),
                    ("asc", "0".to_string()),
                    ("daima", sym),
                ],
                true,
                false,
                70,
                2,
                cancel,
            )
            .await;
        let Some(t) = txt else { return vec![] };
        let Ok(rows) = serde_json::from_str::<Vec<serde_json::Value>>(&t) else { return vec![] };
        rows.into_iter()
            .map(|r| {
                let net_all = Self::parse_num(r.get("netamount")).unwrap_or(0.0);
                let r0 = Self::parse_num(r.get("r0_net")).unwrap_or(net_all);
                FlowHistoryBar {
                    date: r
                        .get("opendate")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    main: r0,
                    net_all,
                }
            })
            .collect()
    }

    pub async fn fetch_board_list(
        &self,
        param: &str, // "class" | "hangye"
        cancel: Option<&CancellationToken>,
    ) -> Vec<OnlineBoard> {
        let txt = self
            .get_text(
                SINA_BOARD,
                &[("param", param.to_string())],
                true,
                true,
                80,
                3,
                cancel,
            )
            .await;
        let Some(t) = txt else { return vec![] };
        let Some(caps) = RE_BOARD_JSON.captures(&t) else { return vec![] };
        let Ok(map) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&caps[1]) else {
            return vec![];
        };
        let kind = if param == "class" { "concept" } else { "industry" };
        let mut out = Vec::new();
        for (_, val) in map {
            let s = match val.as_str() {
                Some(v) => v,
                None => continue,
            };
            let parts: Vec<&str> = s.split(',').collect();
            if parts.len() < 8 {
                continue;
            }
            out.push(OnlineBoard {
                node: parts[0].trim().to_string(),
                name: parts[1].trim().to_string(),
                count: parts[2].trim().parse::<usize>().unwrap_or(0),
                pct: parts[5].trim().parse::<f64>().unwrap_or(0.0),
                amount: parts[7].trim().parse::<f64>().unwrap_or(0.0),
                leader: parts.get(12).map(|x| x.trim().to_string()).unwrap_or_default(),
                kind: kind.to_string(),
            });
        }
        out
    }

    pub async fn fetch_board_members(
        &self,
        node: &str,
        max_pages: usize,
        cancel: Option<&CancellationToken>,
    ) -> Vec<String> {
        let mut members = Vec::new();
        for page in 1..=max_pages {
            if let Some(tok) = cancel {
                if tok.is_cancelled() {
                    break;
                }
            }
            let txt = self
                .get_text(
                    SINA_LIST,
                    &[
                        ("page", page.to_string()),
                        ("num", "100".to_string()),
                        ("sort", "symbol".to_string()),
                        ("asc", "1".to_string()),
                        ("node", node.to_string()),
                        ("_s_r_a", "page".to_string()),
                    ],
                    true,
                    false,
                    65,
                    2,
                    cancel,
                )
                .await;
            let Some(t) = txt else { break };
            let Ok(rows) = serde_json::from_str::<Vec<serde_json::Value>>(&t) else { break };
            if rows.is_empty() {
                break;
            }
            let row_len = rows.len();
            for r in rows {
                let raw = r
                    .get("code")
                    .and_then(|v| v.as_str())
                    .or_else(|| r.get("symbol").and_then(|v| v.as_str()).map(|s| if s.len() >= 8 { &s[2..] } else { s }))
                    .unwrap_or("");
                let c = format!("{:0>6}", raw.trim());
                if is_a_share_hs(&c) && !members.contains(&c) {
                    members.push(c);
                }
            }
            if row_len < 100 {
                break;
            }
        }
        members
    }

    async fn kline_tx(
        &self,
        url: &str,
        code: &str,
        days: usize,
        cancel: Option<&CancellationToken>,
    ) -> Option<Vec<KlineBar>> {
        let sym = Self::tx_symbol(code);
        let txt = self
            .get_text(
                url,
                &[("param", format!("{},day,,,{},qfq", sym, days))],
                false,
                false,
                60,
                2,
                cancel,
            )
            .await?;
        let val: serde_json::Value = serde_json::from_str(&txt).ok()?;
        let block = val.get("data")?.get(&sym)?;
        let bars = block
            .get("qfqday")
            .or_else(|| block.get("day"))?
            .as_array()?;
        let mut out = Vec::with_capacity(bars.len());
        for b in bars {
            let arr = match b.as_array() {
                Some(a) if a.len() >= 6 => a,
                _ => continue,
            };
            let date = arr[0].as_str().unwrap_or("").to_string();
            let o = Self::parse_num(Some(&arr[1]))?;
            let c = Self::parse_num(Some(&arr[2]))?;
            let h = Self::parse_num(Some(&arr[3]))?;
            let l = Self::parse_num(Some(&arr[4]))?;
            // 腾讯接口成交量单位是“手”，统一乘 100 转换为“股”，与通达信和新浪一致
            let v = Self::parse_num(Some(&arr[5])).unwrap_or(0.0) * 100.0;
            out.push(KlineBar {
                date,
                open: o,
                high: h,
                low: l,
                close: c,
                vol: v,
                amount: 0.0,
            });
        }
        if out.is_empty() {
            None
        } else {
            Some(out)
        }
    }

    async fn kline_sina(
        &self,
        code: &str,
        days: usize,
        cancel: Option<&CancellationToken>,
    ) -> Option<Vec<KlineBar>> {
        let sym = Self::tx_symbol(code);
        let txt = self
            .get_text(
                SINA_KLINE,
                &[
                    ("symbol", sym),
                    ("scale", "240".to_string()),
                    ("ma", "no".to_string()),
                    ("datalen", days.to_string()),
                ],
                true,
                false,
                60,
                2,
                cancel,
            )
            .await?;
        let rows: Vec<serde_json::Value> = serde_json::from_str(&txt).ok()?;
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            let o = Self::parse_num(r.get("open"))?;
            let c = Self::parse_num(r.get("close"))?;
            let h = Self::parse_num(r.get("high"))?;
            let l = Self::parse_num(r.get("low"))?;
            let v = Self::parse_num(r.get("volume")).unwrap_or(0.0);
            out.push(KlineBar {
                date: r.get("day").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                open: o,
                high: h,
                low: l,
                close: c,
                vol: v,
                amount: 0.0,
            });
        }
        if out.is_empty() {
            None
        } else {
            Some(out)
        }
    }

    pub async fn fetch_kline_net(
        &self,
        code: &str,
        days: usize,
        use_cache: bool,
        cancel: Option<&CancellationToken>,
    ) -> Vec<KlineBar> {
        let key = format!("k_{}", code);
        if use_cache {
            if let Some(cached) = self.load_cache::<Vec<KlineBar>>(&key, None) {
                if cached.len() >= 30 {
                    return if cached.len() > days {
                        cached[cached.len() - days..].to_vec()
                    } else {
                        cached
                    };
                }
            }
        }
        let res = if let Some(b) = self.kline_tx(TX_KLINE, code, days.max(120), cancel).await {
            Some(b)
        } else if let Some(b) = self.kline_tx(TX_KLINE_ALT, code, days.max(120), cancel).await {
            Some(b)
        } else {
            self.kline_sina(code, days.max(120), cancel).await
        };

        if let Some(bars) = res {
            self.save_cache(&key, &bars);
            return if bars.len() > days {
                bars[bars.len() - days..].to_vec()
            } else {
                bars
            };
        }
        vec![]
    }

    /// 优先用本地通达信日线，否则自动回退在线 K 线
    pub async fn fetch_kline_hybrid(
        &self,
        tdx: Option<&TdxLocal>,
        kline_source: &str, // "auto" | "tdx" | "net"
        code: &str,
        days: usize,
        name_hint: &str,
        cancel: Option<&CancellationToken>,
    ) -> (Vec<KlineBar>, bool) {
        if kline_source != "net" {
            if let Some(local) = tdx {
                let kl = local.kline(code, days, true, name_hint);
                if !kl.is_empty() && is_kline_fresh_enough(&kl) {
                    return (kl, true);
                }
            }
        }
        let kl = self.fetch_kline_net(code, days, true, cancel).await;
        (kl, false)
    }

    pub async fn probe_health(
        &self,
        tdx: Option<&TdxLocal>,
        client_config_dir: &str,
        db_size_bytes: u64,
        cache_size_bytes: u64,
        db_has_data: bool,
    ) -> DataSourceHealth {
        let t1 = Instant::now();
        let snap_ok = self
            .get_text(SINA_COUNT, &[("node", "hs_a".to_string())], true, false, 10, 1, None)
            .await
            .is_some();
        let sina_snapshot_ms = t1.elapsed().as_millis() as u64;

        let t2 = Instant::now();
        let flow_ok = self
            .get_text(
                SINA_FLOW,
                &[
                    ("page", "1".to_string()),
                    ("num", "3".to_string()),
                    ("sort", "netamount".to_string()),
                    ("asc", "0".to_string()),
                ],
                true,
                false,
                10,
                1,
                None,
            )
            .await
            .is_some();
        let sina_flow_ms = t2.elapsed().as_millis() as u64;

        let t3 = Instant::now();
        let board_ok = !self.fetch_board_list("class", None).await.is_empty();
        let sina_board_ms = t3.elapsed().as_millis() as u64;

        let t4 = Instant::now();
        let tx_ok = self.kline_tx(TX_KLINE, "600000", 30, None).await.is_some();
        let tx_kline_ms = t4.elapsed().as_millis() as u64;

        let client_blocks: Vec<String> = crate::tdx_local::load_client_blocks(client_config_dir, 800)
            .keys()
            .cloned()
            .collect();

        DataSourceHealth {
            tdx_ok: tdx.is_some(),
            tdx_root: tdx.map(|t| t.root.to_string_lossy().to_string()).unwrap_or_default(),
            tdx_stock_count: tdx.map(|t| t.count_local_stocks()).unwrap_or(0),
            tdx_board_count: tdx.map(|t| t.board_index_metas().len()).unwrap_or(0),
            tdx_latest_date: tdx.and_then(|t| t.latest_index_date()),
            client_blocks,
            sina_snapshot_ok: snap_ok,
            sina_snapshot_ms,
            sina_flow_ok: flow_ok,
            sina_flow_ms,
            sina_board_ok: board_ok,
            sina_board_ms,
            tx_kline_ok: tx_ok,
            tx_kline_ms,
            cache_size_bytes,
            db_size_bytes,
            db_has_data,
        }
    }
}

pub fn is_kline_fresh_enough(kl: &[KlineBar]) -> bool {
    let Some(last) = kl.last() else { return false };
    let Ok(d) = chrono::NaiveDate::parse_from_str(&last.date, "%Y-%m-%d") else {
        return false;
    };
    let today = Local::now().date_naive();
    (today - d).num_days() <= 6
}
