use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactorWeights {
    pub theme: f64,
    pub flow: f64,
    pub trend: f64,
    pub quality: f64,
    pub risk: f64,
}

impl Default for FactorWeights {
    fn default() -> Self {
        Self {
            theme: 0.25,
            flow: 0.28,
            trend: 0.27,
            quality: 0.10,
            risk: 0.10,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatternConfig {
    pub pattern_id: String,
    pub window: usize,
    pub min_run_gain: f64,
    pub max_run_gain: f64,
    pub max_run_days: usize,
    pub min_pull_days: usize,
    pub max_pull_days: usize,
    pub max_retrace: f64,
    pub shrink_ratio: f64,
    pub big_body: f64,
    pub vol_mult: f64,
    pub min_signals: usize,
    pub min_amount: f64,
    pub require_hot: bool,
    pub w_pattern: f64,
    pub w_theme: f64,
    pub w_flow: f64,
    // 平台突破参数
    pub box_days: usize,
    pub box_max_amp: f64,
    pub breakout_vol_mult: f64,
    // 均线回踩参数
    pub ma_fast: usize,
    pub ma_slow: usize,
    pub ma_trend: usize,
    pub ma_tol_pct: f64,
    // 涨停回马枪参数
    pub limit_lookback: usize,
}

impl Default for PatternConfig {
    fn default() -> Self {
        Self {
            pattern_id: "pullback_stop".to_string(),
            window: 45,
            min_run_gain: 0.15,
            max_run_gain: 0.55,
            max_run_days: 20,
            min_pull_days: 2,
            max_pull_days: 10,
            max_retrace: 0.40,
            shrink_ratio: 0.78,
            big_body: 0.045,
            vol_mult: 1.9,
            min_signals: 4,
            min_amount: 5.0e7,
            require_hot: false,
            w_pattern: 0.40,
            w_theme: 0.35,
            w_flow: 0.25,
            box_days: 25,
            box_max_amp: 0.18,
            breakout_vol_mult: 1.6,
            ma_fast: 10,
            ma_slow: 20,
            ma_trend: 60,
            ma_tol_pct: 0.025,
            limit_lookback: 10,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub theme: String, // "dark" | "light"
    pub tdx_root: String,
    pub client_config_dir: String,
    pub export_dir: String,
    pub minimize_to_tray: bool,
    pub auto_start: bool,
    pub scheduler_enabled: bool,
    pub scheduler_time: String, // HH:MM
    pub github_repo: String,
    pub github_mirror_prefix: String,
    pub http_proxy: String,
    pub default_preset: String,
    pub default_scheme: String, // "factor" | "pattern"
    pub kline_source: String,   // "auto" | "tdx" | "net"
    pub top_n: usize,
    pub candidate_pool: usize,
    pub min_float_cap_yi: f64,
    pub max_float_cap_yi: f64,
    pub min_amount_wan: f64,
    pub exclude_st: bool,
    pub exclude_limit_up: bool,
    pub allow_loss: bool,
    pub max_gain_5d: f64,
    pub require_hot: bool,
    pub concept_boards: usize,
    pub industry_boards: usize,
}

impl AppSettings {
    pub fn default_with_export(export_dir: String, tdx_root: String) -> Self {
        Self {
            theme: "dark".to_string(),
            tdx_root,
            client_config_dir: String::new(),
            export_dir,
            minimize_to_tray: true,
            auto_start: false,
            scheduler_enabled: false,
            scheduler_time: "16:10".to_string(),
            github_repo: "TH-Going/optimize-version".to_string(),
            github_mirror_prefix: String::new(),
            http_proxy: String::new(),
            default_preset: "均衡".to_string(),
            default_scheme: "factor".to_string(),
            kline_source: "auto".to_string(),
            top_n: 30,
            candidate_pool: 140,
            min_float_cap_yi: 20.0,
            max_float_cap_yi: 800.0,
            min_amount_wan: 3000.0,
            exclude_st: true,
            exclude_limit_up: true,
            allow_loss: false,
            max_gain_5d: 35.0,
            require_hot: false,
            concept_boards: 40,
            industry_boards: 84,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrategyProfile {
    pub id: i64,
    pub name: String,
    pub kind: String, // "factor" | "pattern"
    pub is_builtin: bool,
    pub description: String,
    pub config_json: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenerRequest {
    pub mode: String, // "factor" | "pattern"
    pub strategy_name: String,
    pub weights: FactorWeights,
    pub pattern_cfg: PatternConfig,
    pub top_n: usize,
    pub candidate_pool: usize,
    pub min_float_cap_yi: f64,
    pub max_float_cap_yi: f64,
    pub min_amount_wan: f64,
    pub exclude_st: bool,
    pub exclude_limit_up: bool,
    pub allow_loss: bool,
    pub max_gain_5d: f64,
    pub require_hot: bool,
    pub kline_source: String, // "auto" | "tdx" | "net"
    pub client_block: String,
    pub concept_boards: usize,
    pub industry_boards: usize,
    pub force_refresh: bool,
    pub save_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KlineBar {
    pub date: String,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub vol: f64,
    pub amount: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartMarker {
    pub date: String,
    pub position: String, // "aboveBar" | "belowBar"
    pub color: String,
    pub shape: String, // "arrowUp" | "arrowDown" | "circle"
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatternAnnotation {
    pub kind: String,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub pull_low_date: Option<String>,
    pub base_price: Option<f64>,
    pub peak_price: Option<f64>,
    pub pull_low_price: Option<f64>,
    pub box_high: Option<f64>,
    pub box_low: Option<f64>,
    pub markers: Vec<ChartMarker>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoardTag {
    pub name: String,
    pub heat: f64,
    pub pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockPickRow {
    pub rank: usize,
    pub code: String,
    pub name: String,
    pub price: f64,
    pub pct: f64,
    pub score: f64,
    pub f_theme: f64,
    pub f_flow: f64,
    pub f_trend: f64,
    pub f_quality: f64,
    pub f_risk: f64,
    pub main_net: f64,      // 元
    pub main_ratio: f64,    // %
    pub flow_5d: f64,       // 元
    pub flow_days_up: usize,
    pub float_cap: f64,     // 元
    pub mcap: f64,          // 元
    pub turnover: f64,      // %
    pub amount: f64,        // 元
    pub pe: Option<f64>,
    pub pb: Option<f64>,
    pub gain_5d: f64,
    pub gain_60d: f64,
    pub dist_high_60d: f64,
    pub rsi14: Option<f64>,
    pub best_board: String,
    pub concepts: Vec<BoardTag>,
    pub industries: Vec<BoardTag>,
    pub reason: String,
    // 形态扩展字段
    pub pattern_id: Option<String>,
    pub pattern_name: Option<String>,
    pub pattern_score: Option<f64>,
    pub run_start: Option<String>,
    pub run_end: Option<String>,
    pub run_gain: Option<f64>,
    pub run_days: Option<usize>,
    pub pull_days: Option<usize>,
    pub retrace: Option<f64>,
    pub shrink: Option<f64>,
    pub start_type: Option<String>,
    pub signals: Vec<String>,
    pub annotation: Option<PatternAnnotation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotBoardSummary {
    pub name: String,
    pub kind: String, // "concept" | "industry"
    pub pct: f64,
    pub main_net: f64,
    pub amount: f64,
    pub heat_score: f64,
    pub member_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenerRunResult {
    pub run_id: Option<i64>,
    pub trade_date: String,
    pub created_at: String,
    pub mode: String,
    pub strategy_name: String,
    pub snap_count: usize,
    pub pool_count: usize,
    pub total_matched: usize,
    pub up_count: usize,
    pub down_count: usize,
    pub limit_up_count: usize,
    pub limit_down_count: usize,
    pub market_amount_yi: f64,
    pub kline_mode_used: String,
    pub hot_concepts: Vec<HotBoardSummary>,
    pub hot_industries: Vec<HotBoardSummary>,
    pub rows: Vec<StockPickRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenerRunBrief {
    pub id: i64,
    pub trade_date: String,
    pub mode: String,
    pub strategy_name: String,
    pub total_matched: usize,
    pub kline_mode_used: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailySentiment {
    pub trade_date: String,
    pub limit_up: i64,
    pub limit_down: i64,
    pub broken_board: i64,
    pub broken_rate: f64,
    pub max_board: i64,
    pub up_count: i64,
    pub down_count: i64,
    pub flat_count: i64,
    pub total_amount: f64, // 元
    pub sentiment_score: f64,
    pub sentiment_label: String,
    pub up_ratio: f64,
    pub data_source: String,
    pub fetched_at: String,
    pub is_locked: bool,
    pub prev_score_diff: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyBoardRow {
    pub trade_date: String,
    pub board_type: String, // "行业" | "概念"
    pub rank: i64,
    pub board_name: String,
    pub pct: f64,
    pub amount: f64,
    pub main_net: Option<f64>,
    pub leader_stock: String,
    pub data_source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotspotTrackRow {
    pub board_name: String,
    pub board_type: String,
    pub first_date: String,
    pub last_date: String,
    pub consecutive_days: i64,
    pub total_hits: i64,
    pub best_rank: i64,
    pub latest_rank: Option<i64>,
    pub latest_pct: Option<f64>,
    pub stage: String,
    pub rank_change_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConceptRankMatrixRow {
    pub board_name: String,
    pub hit_count: i64,
    pub best_rank: i64,
    pub avg_rank: f64,
    pub prev_diff_text: String,
    pub ranks_by_date: Vec<Option<i64>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConceptRankMatrix {
    pub dates: Vec<String>,
    pub rows: Vec<ConceptRankMatrixRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GainMatrixRow {
    pub board_type: String,
    pub board_name: String,
    pub gains_by_date: Vec<Option<f64>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GainMatrix {
    pub dates: Vec<String>,
    pub rows: Vec<GainMatrixRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoardMemberRow {
    pub code: String,
    pub name: String,
    pub price: f64,
    pub pct: f64,
    pub amount: f64,
    pub turnover: Option<f64>,
    pub main_net: Option<f64>,
    pub float_cap: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockDetailResponse {
    pub code: String,
    pub name: String,
    pub klines: Vec<KlineBar>,
    pub kline_source: String,
    pub row: Option<StockPickRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrategyPerfStat {
    pub strategy_name: String,
    pub count: usize,
    pub win_rate_1d: f64,
    pub avg_1d: f64,
    pub win_rate_5d: f64,
    pub avg_5d: f64,
    pub win_rate_10d: f64,
    pub avg_10d: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReturnDistBin {
    pub label: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerfItemRow {
    pub id: i64,
    pub trade_date: String,
    pub code: String,
    pub name: String,
    pub mode: String,
    pub strategy_name: String,
    pub entry_price: f64,
    pub entry_pct: f64,
    pub score: f64,
    pub best_board: String,
    pub start_type: Option<String>,
    pub signals: Vec<String>,
    pub next_1d_pct: Option<f64>,
    pub next_5d_pct: Option<f64>,
    pub next_10d_pct: Option<f64>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerformanceSummary {
    pub total_picks: usize,
    pub filled_1d: usize,
    pub win_rate_1d: f64,
    pub avg_1d: f64,
    pub profit_factor_1d: f64,
    pub filled_5d: usize,
    pub win_rate_5d: f64,
    pub avg_5d: f64,
    pub profit_factor_5d: f64,
    pub filled_10d: usize,
    pub win_rate_10d: f64,
    pub avg_10d: f64,
    pub by_strategy: Vec<StrategyPerfStat>,
    pub distribution_5d: Vec<ReturnDistBin>,
    pub items: Vec<PerfItemRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchlistGroup {
    pub id: i64,
    pub name: String,
    pub sort_order: i64,
    pub item_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchlistItem {
    pub id: i64,
    pub group_id: i64,
    pub group_name: String,
    pub code: String,
    pub name: String,
    pub added_price: f64,
    pub current_price: Option<f64>,
    pub current_pct: Option<f64>,
    pub since_add_pct: Option<f64>,
    pub note: String,
    pub added_date: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataSourceHealth {
    pub tdx_ok: bool,
    pub tdx_root: String,
    pub tdx_stock_count: usize,
    pub tdx_board_count: usize,
    pub tdx_latest_date: Option<String>,
    pub client_blocks: Vec<String>,
    pub sina_snapshot_ok: bool,
    pub sina_snapshot_ms: u64,
    pub sina_flow_ok: bool,
    pub sina_flow_ms: u64,
    pub sina_board_ok: bool,
    pub sina_board_ms: u64,
    pub tx_kline_ok: bool,
    pub tx_kline_ms: u64,
    pub cache_size_bytes: u64,
    pub db_size_bytes: u64,
    pub db_has_data: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobLogEntry {
    pub id: i64,
    pub trigger_type: String,
    pub status: String,
    pub summary: String,
    pub started_at: String,
    pub finished_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportSummary {
    pub sentiment_days: usize,
    pub board_rows: usize,
    pub screen_runs: usize,
    pub screen_items: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub status: String, // "UpToDate" | "UpdateAvailable" | "Unconfigured" | "Error"
    pub current_version: String,
    pub latest_version: Option<String>,
    pub notes: Option<String>,
    pub pub_date: Option<String>,
    pub endpoint_used: Option<String>,
    pub download_url: Option<String>,
    pub can_auto_install: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskProgressEvent {
    pub task_id: String,
    pub pct: f64,
    pub message: String,
    pub log_line: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardOverview {
    pub latest_sentiment: Option<DailySentiment>,
    pub sentiment_history: Vec<DailySentiment>,
    pub latest_boards_concept: Vec<DailyBoardRow>,
    pub latest_boards_industry: Vec<DailyBoardRow>,
    pub hotspots: Vec<HotspotTrackRow>,
    pub has_data: bool,
    pub latest_trade_date: Option<String>,
}
