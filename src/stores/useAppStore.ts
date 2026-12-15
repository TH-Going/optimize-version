import { create } from 'zustand';
import { api } from '../services/api';
import type {
  AppSettings,
  DashboardOverview,
  StockPickRow,
  TaskProgressEvent,
  UpdateCheckResult,
} from '../types';

export type NavKey =
  | 'dashboard'
  | 'screener'
  | 'boards'
  | 'sentiment'
  | 'performance'
  | 'watchlist'
  | 'settings';

interface StockDrawerTarget {
  code: string;
  name: string;
  row?: StockPickRow;
}

interface BoardDrawerTarget {
  boardName: string;
  boardType: string;
}

interface AppStoreState {
  activeNav: NavKey;
  setActiveNav: (nav: NavKey) => void;

  settings: AppSettings | null;
  loadSettings: () => Promise<void>;
  updateSettings: (next: AppSettings) => Promise<void>;
  toggleTheme: () => Promise<void>;

  overview: DashboardOverview | null;
  overviewLoading: boolean;
  loadOverview: () => Promise<void>;

  stockDrawer: StockDrawerTarget | null;
  openStockDrawer: (target: StockDrawerTarget) => void;
  closeStockDrawer: () => void;

  boardDrawer: BoardDrawerTarget | null;
  openBoardDrawer: (boardName: string, boardType: string) => void;
  closeBoardDrawer: () => void;

  taskProgress: TaskProgressEvent | null;
  taskLogs: string[];
  setTaskProgress: (ev: TaskProgressEvent | null) => void;
  clearTaskLogs: () => void;

  updateInfo: UpdateCheckResult | null;
  setUpdateInfo: (info: UpdateCheckResult | null) => void;

  dailyRunning: boolean;
  setDailyRunning: (v: boolean) => void;
}

export const useAppStore = create<AppStoreState>((set, get) => ({
  activeNav: 'dashboard',
  setActiveNav: (nav) => set({ activeNav: nav }),

  settings: null,
  loadSettings: async () => {
    try {
      const s = await api.getSettings();
      document.documentElement.setAttribute('data-theme', s.theme === 'light' ? 'light' : 'dark');
      set({ settings: s });
    } catch {
      // ignore on web preview
    }
  },
  updateSettings: async (next) => {
    document.documentElement.setAttribute('data-theme', next.theme === 'light' ? 'light' : 'dark');
    set({ settings: next });
    await api.saveSettings(next);
  },
  toggleTheme: async () => {
    const cur = get().settings;
    if (!cur) return;
    const nextTheme = cur.theme === 'light' ? 'dark' : 'light';
    await get().updateSettings({ ...cur, theme: nextTheme });
  },

  overview: null,
  overviewLoading: false,
  loadOverview: async () => {
    set({ overviewLoading: true });
    try {
      const ov = await api.getDashboardOverview();
      set({ overview: ov, overviewLoading: false });
    } catch {
      set({ overviewLoading: false });
    }
  },

  stockDrawer: null,
  openStockDrawer: (target) => set({ stockDrawer: target }),
  closeStockDrawer: () => set({ stockDrawer: null }),

  boardDrawer: null,
  openBoardDrawer: (boardName, boardType) => set({ boardDrawer: { boardName, boardType } }),
  closeBoardDrawer: () => set({ boardDrawer: null }),

  taskProgress: null,
  taskLogs: [],
  setTaskProgress: (ev) =>
    set((state) => ({
      taskProgress: ev,
      taskLogs:
        ev?.log_line
          ? [...state.taskLogs.slice(-99), ev.log_line]
          : state.taskLogs,
    })),
  clearTaskLogs: () => set({ taskLogs: [], taskProgress: null }),

  updateInfo: null,
  setUpdateInfo: (info) => set({ updateInfo: info }),

  dailyRunning: false,
  setDailyRunning: (v) => set({ dailyRunning: v }),
}));
