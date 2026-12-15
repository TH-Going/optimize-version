import { invoke } from '@tauri-apps/api/core';
import type {
  AppSettings,
  BoardMemberRow,
  ConceptRankMatrix,
  DailyBoardRow,
  DailySentiment,
  DashboardOverview,
  DataSourceHealth,
  GainMatrix,
  HotspotTrackRow,
  ImportSummary,
  JobLogEntry,
  PerformanceSummary,
  ScreenerRequest,
  ScreenerRunBrief,
  ScreenerRunResult,
  StockDetailResponse,
  StockPickRow,
  StrategyProfile,
  UpdateCheckResult,
  WatchlistGroup,
  WatchlistItem,
} from '../types';

export const api = {
  getSettings: () => invoke<AppSettings>('get_app_settings'),
  saveSettings: (settings: AppSettings) => invoke<void>('save_app_settings', { settings }),
  detectTdxDirectory: () => invoke<string>('detect_tdx_directory'),
  listClientBlocks: (clientConfigDir: string) =>
    invoke<string[]>('list_client_blocks_cmd', { clientConfigDir }),

  listStrategyProfiles: (kind?: 'factor' | 'pattern') =>
    invoke<StrategyProfile[]>('list_strategy_profiles', { kind: kind ?? null }),
  saveStrategyProfile: (name: string, kind: 'factor' | 'pattern', description: string, configJson: string) =>
    invoke<void>('save_strategy_profile', { name, kind, description, configJson }),
  deleteStrategyProfile: (id: number) => invoke<void>('delete_strategy_profile', { id }),

  getDashboardOverview: () => invoke<DashboardOverview>('get_dashboard_overview'),
  cancelActiveTask: () => invoke<boolean>('cancel_active_task'),
  runScreener: (request: ScreenerRequest) => invoke<ScreenerRunResult>('run_screener_cmd', { request }),
  runDailyPipeline: (runMode: string, alsoExportExcel: boolean) =>
    invoke<string>('run_daily_pipeline_cmd', { runMode, alsoExportExcel }),

  getStockDetail: (code: string, nameHint?: string) =>
    invoke<StockDetailResponse>('get_stock_detail', { code, nameHint: nameHint ?? null }),

  listBoardDates: () => invoke<string[]>('list_board_dates'),
  listBoards: (tradeDate?: string, boardType?: string) =>
    invoke<DailyBoardRow[]>('list_boards_cmd', {
      tradeDate: tradeDate ?? null,
      boardType: boardType ?? null,
    }),
  getHotspots: () => invoke<HotspotTrackRow[]>('get_hotspots_cmd'),
  getConceptRankMatrix: () => invoke<ConceptRankMatrix>('get_concept_rank_matrix'),
  getGainMatrix: () => invoke<GainMatrix>('get_gain_matrix'),
  getBoardMembers: (boardName: string, boardType: string) =>
    invoke<BoardMemberRow[]>('get_board_members_cmd', { boardName, boardType }),

  listSentiments: () => invoke<DailySentiment[]>('list_sentiments_cmd'),
  saveManualSentiment: (item: DailySentiment) => invoke<void>('save_manual_sentiment', { item }),
  toggleSentimentLock: (tradeDate: string, locked: boolean) =>
    invoke<void>('toggle_sentiment_lock', { tradeDate, locked }),

  listScreenRuns: () => invoke<ScreenerRunBrief[]>('list_screen_runs_cmd'),
  getRunRows: (runId: number) => invoke<StockPickRow[]>('get_run_rows_cmd', { runId }),

  getPerformanceSummary: (modeFilter?: string, strategyFilter?: string) =>
    invoke<PerformanceSummary>('get_performance_summary_cmd', {
      modeFilter: modeFilter ?? null,
      strategyFilter: strategyFilter ?? null,
    }),
  backfillReturns: () => invoke<number>('backfill_returns_cmd'),

  listWatchlistGroups: () => invoke<WatchlistGroup[]>('list_watchlist_groups_cmd'),
  createWatchlistGroup: (name: string) => invoke<number>('create_watchlist_group_cmd', { name }),
  deleteWatchlistGroup: (groupId: number) => invoke<void>('delete_watchlist_group_cmd', { groupId }),
  listWatchlistItems: (groupId?: number) =>
    invoke<WatchlistItem[]>('list_watchlist_items_cmd', { groupId: groupId ?? null }),
  addWatchlistItem: (
    groupId: number,
    code: string,
    name: string,
    price: number,
    pct: number | null,
    note: string
  ) => invoke<void>('add_watchlist_item_cmd', { groupId, code, name, price, pct, note }),
  updateWatchlistNote: (id: number, note: string) =>
    invoke<void>('update_watchlist_note_cmd', { id, note }),
  removeWatchlistItem: (id: number) => invoke<void>('remove_watchlist_item_cmd', { id }),
  refreshWatchlistQuotes: () => invoke<number>('refresh_watchlist_quotes_cmd'),

  importSampleData: () => invoke<ImportSummary>('import_sample_data_cmd'),
  importLegacyExcel: (path: string) => invoke<ImportSummary>('import_legacy_excel_cmd', { path }),
  importLegacyCsv: (path: string) => invoke<ImportSummary>('import_legacy_csv_cmd', { path }),
  exportLegacy8Sheet: (targetPath?: string) =>
    invoke<string>('export_legacy_8sheet_cmd', { targetPath: targetPath ?? null }),
  exportScreenerExcel: (result: ScreenerRunResult, targetPath?: string) =>
    invoke<string>('export_screener_excel_cmd', { result, targetPath: targetPath ?? null }),
  exportTdxEbk: (codes: string[], fileName: string, targetPath?: string) =>
    invoke<string>('export_tdx_ebk_cmd', {
      codes,
      fileName,
      targetPath: targetPath ?? null,
    }),

  checkDataHealth: () => invoke<DataSourceHealth>('check_data_health_cmd'),
  clearCache: () => invoke<number>('clear_cache_cmd'),
  backupDatabase: (targetPath?: string) =>
    invoke<string>('backup_database_cmd', { targetPath: targetPath ?? null }),
  getAppPaths: () => invoke<Record<string, string>>('get_app_paths_cmd'),
  listJobLogs: () => invoke<JobLogEntry[]>('list_job_logs_cmd'),

  checkUpdate: () => invoke<UpdateCheckResult>('check_update_cmd'),
  installUpdate: () => invoke<string>('install_update_cmd'),
};
