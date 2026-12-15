import React, { useEffect } from 'react';
import { ConfigProvider, theme as antdTheme } from 'antd';
import zhCN from 'antd/locale/zh_CN';
import { listen } from '@tauri-apps/api/event';
import { useAppStore } from './stores/useAppStore';
import { api } from './services/api';
import { AppLayout } from './components/AppLayout';
import { StockDetailDrawer } from './components/StockDetailDrawer';
import { BoardMembersDrawer } from './components/BoardMembersDrawer';
import { DashboardPage } from './pages/DashboardPage';
import { ScreenerPage } from './pages/ScreenerPage';
import { BoardsPage } from './pages/BoardsPage';
import { SentimentPage } from './pages/SentimentPage';
import { PerformancePage } from './pages/PerformancePage';
import { WatchlistPage } from './pages/WatchlistPage';
import { SettingsPage } from './pages/SettingsPage';
import type { TaskProgressEvent } from './types';

export const App: React.FC = () => {
  const {
    activeNav,
    settings,
    loadSettings,
    loadOverview,
    setTaskProgress,
    setUpdateInfo,
  } = useAppStore();

  useEffect(() => {
    loadSettings();
    loadOverview();

    // 静默检查更新（不弹窗打扰，仅在发现更新时点亮徽章）
    api
      .checkUpdate()
      .then((res) => {
        if (res.status === 'UpdateAvailable') {
          setUpdateInfo(res);
        }
      })
      .catch(() => {});

    let unlistenProgress: (() => void) | undefined;
    let unlistenDaily: (() => void) | undefined;

    listen<TaskProgressEvent>('task:progress', (ev) => {
      setTaskProgress(ev.payload);
    }).then((fn) => {
      unlistenProgress = fn;
    });

    listen<string>('daily:completed', () => {
      loadOverview();
    }).then((fn) => {
      unlistenDaily = fn;
    });

    return () => {
      unlistenProgress?.();
      unlistenDaily?.();
    };
  }, [loadSettings, loadOverview, setTaskProgress, setUpdateInfo]);

  const isDark = settings?.theme !== 'light';

  const renderPage = () => {
    switch (activeNav) {
      case 'dashboard':
        return <DashboardPage />;
      case 'screener':
        return <ScreenerPage />;
      case 'boards':
        return <BoardsPage />;
      case 'sentiment':
        return <SentimentPage />;
      case 'performance':
        return <PerformancePage />;
      case 'watchlist':
        return <WatchlistPage />;
      case 'settings':
        return <SettingsPage />;
    }
  };

  return (
    <ConfigProvider
      locale={zhCN}
      theme={{
        algorithm: isDark ? antdTheme.darkAlgorithm : antdTheme.defaultAlgorithm,
        token: {
          colorPrimary: '#e23b3b',
          colorBgBase: isDark ? '#0b1018' : '#f4f6f9',
          colorBgContainer: isDark ? '#121926' : '#ffffff',
          colorBorder: isDark ? '#1f2a3c' : '#e2e8f0',
          borderRadius: 8,
          fontFamily:
            "'Inter', 'Microsoft YaHei UI', 'PingFang SC', -apple-system, sans-serif",
        },
      }}
    >
      <AppLayout>
        {renderPage()}
        <StockDetailDrawer />
        <BoardMembersDrawer />
      </AppLayout>
    </ConfigProvider>
  );
};

export default App;
