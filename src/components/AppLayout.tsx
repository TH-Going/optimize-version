import React, { useState } from 'react';
import {
  Layout,
  Menu,
  Button,
  Tag,
  Space,
  Tooltip,
  Badge,
  Progress,
  message,
} from 'antd';
import {
  DashboardOutlined,
  RadarChartOutlined,
  FireOutlined,
  HeartOutlined,
  FundOutlined,
  StarOutlined,
  SettingOutlined,
  BulbOutlined,
  BulbFilled,
  SyncOutlined,
  CloudDownloadOutlined,
  MenuFoldOutlined,
  MenuUnfoldOutlined,
} from '@ant-design/icons';
import { useAppStore, NavKey } from '../stores/useAppStore';
import { api } from '../services/api';

const { Sider, Header, Content } = Layout;

interface Props {
  children: React.ReactNode;
}

export const AppLayout: React.FC<Props> = ({ children }) => {
  const [collapsed, setCollapsed] = useState(false);
  const {
    activeNav,
    setActiveNav,
    settings,
    toggleTheme,
    overview,
    loadOverview,
    dailyRunning,
    setDailyRunning,
    taskProgress,
    updateInfo,
  } = useAppStore();

  const isDark = settings?.theme !== 'light';
  const hasTdx = Boolean(settings?.tdx_root && settings.tdx_root.trim().length > 0);
  const hasUpdate = updateInfo?.status === 'UpdateAvailable';

  const handleRunDaily = async () => {
    if (dailyRunning) return;
    setDailyRunning(true);
    try {
      const msg = await api.runDailyPipeline('all', false);
      message.success(`今日复盘闭环完成：${msg}`);
      await loadOverview();
    } catch (err: unknown) {
      message.error(`执行失败：${String(err)}`);
    } finally {
      setDailyRunning(false);
    }
  };

  const navItems = [
    { key: 'dashboard', icon: <DashboardOutlined />, label: '复盘总览' },
    { key: 'screener', icon: <RadarChartOutlined />, label: '智能选股' },
    { key: 'boards', icon: <FireOutlined />, label: '板块与热点' },
    { key: 'sentiment', icon: <HeartOutlined />, label: '情绪与档案' },
    { key: 'performance', icon: <FundOutlined />, label: '胜率回溯' },
    { key: 'watchlist', icon: <StarOutlined />, label: '自选观察池' },
    {
      key: 'settings',
      icon: (
        <Badge dot={hasUpdate} offset={[4, 0]}>
          <SettingOutlined />
        </Badge>
      ),
      label: '系统与诊断',
    },
  ];

  return (
    <Layout style={{ minHeight: '100vh', background: 'var(--bg-app)' }}>
      <Sider
        width={196}
        collapsedWidth={64}
        collapsed={collapsed}
        style={{
          background: 'var(--bg-sidebar)',
          borderRight: '1px solid var(--border-subtle)',
          position: 'sticky',
          top: 0,
          height: '100vh',
          overflow: 'auto',
        }}
      >
        <div
          style={{
            height: 56,
            display: 'flex',
            alignItems: 'center',
            justifyContent: collapsed ? 'center' : 'space-between',
            padding: collapsed ? '0 8px' : '0 14px',
            borderBottom: '1px solid var(--border-subtle)',
          }}
        >
          {!collapsed && (
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <span
                style={{
                  width: 10,
                  height: 10,
                  borderRadius: '50%',
                  background: 'linear-gradient(135deg, #f04438, #f59e0b)',
                  display: 'inline-block',
                }}
              />
              <div>
                <div style={{ fontWeight: 700, fontSize: 15, lineHeight: 1.15 }}>五行智能选股</div>
                <div style={{ fontSize: 10, color: 'var(--text-muted)' }}>QUANT TERMINAL v2.0</div>
              </div>
            </div>
          )}
          <Button
            type="text"
            size="small"
            icon={collapsed ? <MenuUnfoldOutlined /> : <MenuFoldOutlined />}
            onClick={() => setCollapsed(!collapsed)}
          />
        </div>

        <Menu
          mode="inline"
          selectedKeys={[activeNav]}
          onClick={(e) => setActiveNav(e.key as NavKey)}
          items={navItems}
          style={{
            background: 'transparent',
            borderRight: 'none',
            marginTop: 8,
          }}
        />
      </Sider>

      <Layout style={{ background: 'var(--bg-app)' }}>
        <Header
          style={{
            height: 56,
            lineHeight: '56px',
            padding: '0 20px',
            background: 'var(--bg-sidebar)',
            borderBottom: '1px solid var(--border-subtle)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            position: 'sticky',
            top: 0,
            zIndex: 20,
          }}
        >
          <Space size={12}>
            <span style={{ fontSize: 13, color: 'var(--text-secondary)' }}>
              板块 · 情绪 · 形态 · 五因子一体化复盘终端
            </span>
            {overview?.latest_trade_date && (
              <Tag color="gold" className="num">
                数据日期 {overview.latest_trade_date}
              </Tag>
            )}
            <Tag color={hasTdx && settings?.kline_source !== 'net' ? 'cyan' : 'blue'}>
              {hasTdx && settings?.kline_source !== 'net'
                ? '通达信本地 + 在线混合'
                : '纯在线行情模式'}
            </Tag>
          </Space>

          <Space size={10}>
            {(dailyRunning || (taskProgress && taskProgress.pct > 0 && taskProgress.pct < 100)) && (
              <div style={{ width: 180, display: 'flex', alignItems: 'center', gap: 8 }}>
                <Progress
                  percent={Math.round(taskProgress?.pct ?? 10)}
                  size="small"
                  showInfo={false}
                  strokeColor="#f59e0b"
                />
                <span style={{ fontSize: 11, color: 'var(--text-secondary)', whiteSpace: 'nowrap' }}>
                  {taskProgress?.message?.slice(0, 12) || '运行中…'}
                </span>
              </div>
            )}

            <Button
              type="primary"
              icon={<SyncOutlined spin={dailyRunning} />}
              loading={dailyRunning}
              onClick={handleRunDaily}
            >
              一键今日复盘
            </Button>

            {hasUpdate && (
              <Tooltip title={`发现新版本 v${updateInfo?.latest_version}，前往系统设置升级`}>
                <Button
                  size="small"
                  color="gold"
                  variant="outlined"
                  icon={<CloudDownloadOutlined />}
                  onClick={() => setActiveNav('settings')}
                >
                  新版本
                </Button>
              </Tooltip>
            )}

            <Tooltip title={isDark ? '切换至浅色模式' : '切换至深色金融模式'}>
              <Button
                type="text"
                icon={isDark ? <BulbOutlined /> : <BulbFilled />}
                onClick={toggleTheme}
              />
            </Tooltip>
          </Space>
        </Header>

        <Content style={{ padding: 18, overflowX: 'hidden' }}>{children}</Content>
      </Layout>
    </Layout>
  );
};
