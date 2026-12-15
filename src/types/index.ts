export interface FactorWeights {
  theme: number;
  flow: number;
  trend: number;
  quality: number;
  risk: number;
}

export interface PatternConfig {
  pattern_id: string;
  window: number;
  min_run_gain: number;
  max_run_gain: number;
  max_run_days: number;
  min_pull_days: number;
  max_pull_days: number;
  max_retrace: number;
  shrink_ratio: number;
  big_body: number;
  vol_mult: number;
  min_signals: number;
  min_amount: number;
  require_hot: boolean;
  w_pattern: number;
  w_theme: number;
  w_flow: number;
  box_days: number;
  box_max_amp: number;
  breakout_vol_mult: number;
  ma_fast: number;
  ma_slow: number;
  ma_trend: number;
  ma_tol_pct: number;
  limit_lookback: number;
}

export interface AppSettings {
  theme: 'dark' | 'light' | string;
  tdx_root: string;
  client_config_dir: string;
  export_dir: string;
  minimize_to_tray: boolean;
  auto_start: boolean;
  scheduler_enabled: boolean;
  scheduler_time: string;
  github_repo: string;
  github_mirror_prefix: string;
  http_proxy: string;
  default_preset: string;
  default_scheme: 'factor' | 'pattern' | string;
  kline_source: 'auto' | 'tdx' | 'net' | string;
  top_n: number;
  candidate_pool: number;
  min_float_cap_yi: number;
  max_float_cap_yi: number;
  min_amount_wan: number;
  exclude_st: boolean;
  exclude_limit_up: boolean;
  allow_loss: boolean;
  max_gain_5d: number;
  require_hot: boolean;
  concept_boards: number;
  industry_boards: number;
}

export interface StrategyProfile {
  id: number;
  name: string;
  kind: 'factor' | 'pattern';
  is_builtin: boolean;
  description: string;
  config_json: string;
  updated_at: string;
}

export interface ScreenerRequest {
  mode: 'factor' | 'pattern';
  strategy_name: string;
  weights: FactorWeights;
  pattern_cfg: PatternConfig;
  top_n: number;
  candidate_pool: number;
  min_float_cap_yi: number;
  max_float_cap_yi: number;
  min_amount_wan: number;
  exclude_st: boolean;
  exclude_limit_up: boolean;
  allow_loss: boolean;
  max_gain_5d: number;
  require_hot: boolean;
  kline_source: string;
  client_block: string;
  concept_boards: number;
  industry_boards: number;
  force_refresh: boolean;
  save_run: boolean;
}

export interface KlineBar {
  date: string;
  open: number;
  high: number;
  low: number;
  close: number;
  vol: number;
  amount: number;
}

export interface ChartMarker {
  date: string;
  position: 'aboveBar' | 'belowBar';
  color: string;
  shape: 'arrowUp' | 'arrowDown' | 'circle';
  text: string;
}

export interface PatternAnnotation {
  kind: string;
  start_date?: string | null;
  end_date?: string | null;
  pull_low_date?: string | null;
  base_price?: number | null;
  peak_price?: number | null;
  pull_low_price?: number | null;
  box_high?: number | null;
  box_low?: number | null;
  markers: ChartMarker[];
}

export interface BoardTag {
  name: string;
  heat: number;
  pct: number;
}

export interface StockPickRow {
  rank: number;
  code: string;
  name: string;
  price: number;
  pct: number;
  score: number;
  f_theme: number;
  f_flow: number;
  f_trend: number;
  f_quality: number;
  f_risk: number;
  main_net: number;
  main_ratio: number;
  flow_5d: number;
  flow_days_up: number;
  float_cap: number;
  mcap: number;
  turnover: number;
  amount: number;
  pe?: number | null;
  pb?: number | null;
  gain_5d: number;
  gain_60d: number;
  dist_high_60d: number;
  rsi14?: number | null;
  best_board: string;
  concepts: BoardTag[];
  industries: BoardTag[];
  reason: string;
  pattern_id?: string | null;
  pattern_name?: string | null;
  pattern_score?: number | null;
  run_start?: string | null;
  run_end?: string | null;
  run_gain?: number | null;
  run_days?: number | null;
  pull_days?: number | null;
  retrace?: number | null;
  shrink?: number | null;
  start_type?: string | null;
  signals: string[];
  annotation?: PatternAnnotation | null;
}

export interface HotBoardSummary {
  name: string;
  kind: 'concept' | 'industry';
  pct: number;
  main_net: number;
  amount: number;
  heat_score: number;
  member_count: number;
}

export interface ScreenerRunResult {
  run_id?: number | null;
  trade_date: string;
  created_at: string;
  mode: string;
  strategy_name: string;
  snap_count: number;
  pool_count: number;
  total_matched: number;
  up_count: number;
  down_count: number;
  limit_up_count: number;
  limit_down_count: number;
  market_amount_yi: number;
  kline_mode_used: string;
  hot_concepts: HotBoardSummary[];
  hot_industries: HotBoardSummary[];
  rows: StockPickRow[];
}

export interface ScreenerRunBrief {
  id: number;
  trade_date: string;
  mode: string;
  strategy_name: string;
  total_matched: number;
  kline_mode_used: string;
  created_at: string;
}

export interface DailySentiment {
  trade_date: string;
  limit_up: number;
  limit_down: number;
  broken_board: number;
  broken_rate: number;
  max_board: number;
  up_count: number;
  down_count: number;
  flat_count: number;
  total_amount: number;
  sentiment_score: number;
  sentiment_label: string;
  up_ratio: number;
  data_source: string;
  fetched_at: string;
  is_locked: boolean;
  prev_score_diff?: number | null;
}

export interface DailyBoardRow {
  trade_date: string;
  board_type: string;
  rank: number;
  board_name: string;
  pct: number;
  amount: number;
  main_net?: number | null;
  leader_stock: string;
  data_source: string;
}

export interface HotspotTrackRow {
  board_name: string;
  board_type: string;
  first_date: string;
  last_date: string;
  consecutive_days: number;
  total_hits: number;
  best_rank: number;
  latest_rank?: number | null;
  latest_pct?: number | null;
  stage: string;
  rank_change_text: string;
}

export interface ConceptRankMatrixRow {
  board_name: string;
  hit_count: number;
  best_rank: number;
  avg_rank: number;
  prev_diff_text: string;
  ranks_by_date: (number | null)[];
}

export interface ConceptRankMatrix {
  dates: string[];
  rows: ConceptRankMatrixRow[];
}

export interface GainMatrixRow {
  board_type: string;
  board_name: string;
  gains_by_date: (number | null)[];
}

export interface GainMatrix {
  dates: string[];
  rows: GainMatrixRow[];
}

export interface BoardMemberRow {
  code: string;
  name: string;
  price: number;
  pct: number;
  amount: number;
  turnover?: number | null;
  main_net?: number | null;
  float_cap: number;
}

export interface StockDetailResponse {
  code: string;
  name: string;
  klines: KlineBar[];
  kline_source: string;
  row?: StockPickRow | null;
}

export interface StrategyPerfStat {
  strategy_name: string;
  count: number;
  win_rate_1d: number;
  avg_1d: number;
  win_rate_5d: number;
  avg_5d: number;
  win_rate_10d: number;
  avg_10d: number;
}

export interface ReturnDistBin {
  label: string;
  count: number;
}

export interface PerfItemRow {
  id: number;
  trade_date: string;
  code: string;
  name: string;
  mode: string;
  strategy_name: string;
  entry_price: number;
  entry_pct: number;
  score: number;
  best_board: string;
  start_type?: string | null;
  signals: string[];
  next_1d_pct?: number | null;
  next_5d_pct?: number | null;
  next_10d_pct?: number | null;
  reason: string;
}

export interface PerformanceSummary {
  total_picks: number;
  filled_1d: number;
  win_rate_1d: number;
  avg_1d: number;
  profit_factor_1d: number;
  filled_5d: number;
  win_rate_5d: number;
  avg_5d: number;
  profit_factor_5d: number;
  filled_10d: number;
  win_rate_10d: number;
  avg_10d: number;
  by_strategy: StrategyPerfStat[];
  distribution_5d: ReturnDistBin[];
  items: PerfItemRow[];
}

export interface WatchlistGroup {
  id: number;
  name: string;
  sort_order: number;
  item_count: number;
}

export interface WatchlistItem {
  id: number;
  group_id: number;
  group_name: string;
  code: string;
  name: string;
  added_price: number;
  current_price?: number | null;
  current_pct?: number | null;
  since_add_pct?: number | null;
  note: string;
  added_date: string;
}

export interface DataSourceHealth {
  tdx_ok: boolean;
  tdx_root: string;
  tdx_stock_count: number;
  tdx_board_count: number;
  tdx_latest_date?: string | null;
  client_blocks: string[];
  sina_snapshot_ok: boolean;
  sina_snapshot_ms: number;
  sina_flow_ok: boolean;
  sina_flow_ms: number;
  sina_board_ok: boolean;
  sina_board_ms: number;
  tx_kline_ok: boolean;
  tx_kline_ms: number;
  cache_size_bytes: number;
  db_size_bytes: number;
  db_has_data: boolean;
}

export interface JobLogEntry {
  id: number;
  trigger_type: string;
  status: string;
  summary: string;
  started_at: string;
  finished_at: string;
}

export interface ImportSummary {
  sentiment_days: number;
  board_rows: number;
  screen_runs: number;
  screen_items: number;
  message: string;
}

export interface UpdateCheckResult {
  status: 'UpToDate' | 'UpdateAvailable' | 'Unconfigured' | 'Error';
  current_version: string;
  latest_version?: string | null;
  notes?: string | null;
  pub_date?: string | null;
  endpoint_used?: string | null;
  download_url?: string | null;
  can_auto_install: boolean;
  message: string;
}

export interface TaskProgressEvent {
  task_id: string;
  pct: number;
  message: string;
  log_line?: string | null;
}

export interface DashboardOverview {
  latest_sentiment?: DailySentiment | null;
  sentiment_history: DailySentiment[];
  latest_boards_concept: DailyBoardRow[];
  latest_boards_industry: DailyBoardRow[];
  hotspots: HotspotTrackRow[];
  has_data: boolean;
  latest_trade_date?: string | null;
}
