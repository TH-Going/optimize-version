import React, { useEffect, useState } from 'react';
import {
  Button,
  Card,
  Checkbox,
  Col,
  Collapse,
  Input,
  InputNumber,
  Modal,
  Progress,
  Row,
  Select,
  Slider,
  Space,
  Table,
  Tabs,
  Tag,
  message,
} from 'antd';
import type { ColumnsType } from 'antd/es/table';
import {
  PlayCircleOutlined,
  StopOutlined,
  SaveOutlined,
  ExportOutlined,
  StarOutlined,
  DeleteOutlined,
  SwapOutlined,
} from '@ant-design/icons';
import { api } from '../services/api';
import { useAppStore } from '../stores/useAppStore';
import type {
  FactorWeights,
  PatternConfig,
  ScreenerRequest,
  ScreenerRunResult,
  StockPickRow,
  StrategyProfile,
  WatchlistGroup,
} from '../types';

const DEFAULT_PATTERN_CFG: PatternConfig = {
  pattern_id: 'pullback_stop',
  window: 45,
  min_run_gain: 0.15,
  max_run_gain: 0.55,
  max_run_days: 20,
  min_pull_days: 2,
  max_pull_days: 10,
  max_retrace: 0.4,
  shrink_ratio: 0.78,
  big_body: 0.045,
  vol_mult: 1.9,
  min_signals: 4,
  min_amount: 5.0e7,
  require_hot: false,
  w_pattern: 0.4,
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
};

const PATTERN_TEMPLATES = [
  {
    id: 'pullback_stop',
    title: '放量回调止跌',
    desc: '大阳/倍量启动 → 上涨15%-55% → 缩量回撤≤40% → 多信号止跌转强',
  },
  {
    id: 'platform_breakout',
    title: '平台突破放量',
    desc: '20-45日窄幅箱体震荡蓄势 → 今日放量突破箱体上沿 → 均线支撑',
  },
  {
    id: 'ma_pullback',
    title: '均线多头回踩',
    desc: 'MA10>MA20>MA60 多头排列 → 缩量回踩均线支撑带 → 止跌收阳',
  },
  {
    id: 'limit_up_retrace',
    title: '涨停回马枪',
    desc: '近10日现精准涨停 → 2-8日缩量温和回踩不破板底 → 企稳再起',
  },
];

export const ScreenerPage: React.FC = () => {
  const { settings, openStockDrawer, taskProgress, taskLogs, clearTaskLogs, loadOverview } =
    useAppStore();

  const [tabMode, setTabMode] = useState<'factor' | 'pattern' | 'compare'>('factor');
  const [factorProfiles, setFactorProfiles] = useState<StrategyProfile[]>([]);
  const [patternProfiles, setPatternProfiles] = useState<StrategyProfile[]>([]);
  const [selectedFactorName, setSelectedFactorName] = useState('均衡');
  const [weights, setWeights] = useState<FactorWeights>({
    theme: 0.25,
    flow: 0.28,
    trend: 0.27,
    quality: 0.1,
    risk: 0.1,
  });

  const [selectedPatternName, setSelectedPatternName] = useState('放量回调止跌');
  const [patternCfg, setPatternCfg] = useState<PatternConfig>(DEFAULT_PATTERN_CFG);

  // 公共筛选参数
  const [topN, setTopN] = useState(30);
  const [candidatePool, setCandidatePool] = useState(140);
  const [minFloatCap, setMinFloatCap] = useState(20);
  const [maxFloatCap, setMaxFloatCap] = useState(800);
  const [minAmountWan, setMinAmountWan] = useState(3000);
  const [excludeSt, setExcludeSt] = useState(true);
  const [excludeLimitUp, setExcludeLimitUp] = useState(true);
  const [allowLoss, setAllowLoss] = useState(false);
  const [maxGain5d, setMaxGain5d] = useState(35);
  const [requireHot, setRequireHot] = useState(false);
  const [klineSource, setKlineSource] = useState('auto');
  const [clientBlock, setClientBlock] = useState('');
  const [clientBlocks, setClientBlocks] = useState<string[]>([]);
  const [forceRefresh, setForceRefresh] = useState(false);

  const [running, setRunning] = useState(false);
  const [factorRes, setFactorRes] = useState<ScreenerRunResult | null>(null);
  const [patternRes, setPatternRes] = useState<ScreenerRunResult | null>(null);
  const [searchText, setSearchText] = useState('');
  const [selectedCodes, setSelectedCodes] = useState<string[]>([]);

  const [saveModalOpen, setSaveModalOpen] = useState(false);
  const [newProfileName, setNewProfileName] = useState('');
  const [groups, setGroups] = useState<WatchlistGroup[]>([]);

  const loadProfilesAndBlocks = async () => {
    try {
      const [fp, pp, grps] = await Promise.all([
        api.listStrategyProfiles('factor'),
        api.listStrategyProfiles('pattern'),
        api.listWatchlistGroups(),
      ]);
      setFactorProfiles(fp);
      setPatternProfiles(pp);
      setGroups(grps);
      if (settings?.client_config_dir) {
        setClientBlocks(await api.listClientBlocks(settings.client_config_dir));
      }
    } catch {
      // ignore
    }
  };

  useEffect(() => {
    if (settings) {
      setTopN(settings.top_n);
      setCandidatePool(settings.candidate_pool);
      setMinFloatCap(settings.min_float_cap_yi);
      setMaxFloatCap(settings.max_float_cap_yi);
      setMinAmountWan(settings.min_amount_wan);
      setExcludeSt(settings.exclude_st);
      setExcludeLimitUp(settings.exclude_limit_up);
      setAllowLoss(settings.allow_loss);
      setMaxGain5d(settings.max_gain_5d);
      setRequireHot(settings.require_hot);
      setKlineSource(settings.kline_source);
    }
    loadProfilesAndBlocks();
  }, [settings]);

  const handleSelectFactorProfile = (name: string) => {
    setSelectedFactorName(name);
    const found = factorProfiles.find((p) => p.name === name);
    if (found) {
      try {
        setWeights(JSON.parse(found.config_json));
      } catch {
        // ignore
      }
    }
  };

  const handleSelectPatternTemplate = (pid: string, title?: string) => {
    const prof = patternProfiles.find((p) => {
      try {
        return JSON.parse(p.config_json).pattern_id === pid;
      } catch {
        return false;
      }
    });
    if (prof) {
      setSelectedPatternName(prof.name);
      try {
        setPatternCfg({ ...DEFAULT_PATTERN_CFG, ...JSON.parse(prof.config_json), pattern_id: pid });
        return;
      } catch {
        // ignore
      }
    }
    setSelectedPatternName(title || pid);
    setPatternCfg((prev) => ({ ...prev, pattern_id: pid }));
  };

  const buildRequest = (mode: 'factor' | 'pattern'): ScreenerRequest => ({
    mode,
    strategy_name: mode === 'factor' ? selectedFactorName : selectedPatternName,
    weights,
    pattern_cfg: patternCfg,
    top_n: topN,
    candidate_pool: candidatePool,
    min_float_cap_yi: minFloatCap,
    max_float_cap_yi: maxFloatCap,
    min_amount_wan: minAmountWan,
    exclude_st: excludeSt,
    exclude_limit_up: excludeLimitUp,
    allow_loss: allowLoss,
    max_gain_5d: maxGain5d,
    require_hot: requireHot,
    kline_source: klineSource,
    client_block: clientBlock,
    concept_boards: settings?.concept_boards ?? 40,
    industry_boards: mode === 'pattern' ? 130 : (settings?.industry_boards ?? 84),
    force_refresh: forceRefresh,
    save_run: true,
  });

  const handleRun = async (overrideMode?: 'factor' | 'pattern' | 'both') => {
    if (running) return;
    clearTaskLogs();
    setRunning(true);
    try {
      const m = overrideMode || (tabMode === 'compare' ? 'both' : tabMode);
      if (m === 'factor' || m === 'both') {
        const res = await api.runScreener(buildRequest('factor'));
        setFactorRes(res);
        message.success(`五因子选股完成：输出 ${res.rows.length} 只（候选 ${res.total_matched} 只）`);
      }
      if (m === 'pattern' || m === 'both') {
        const res = await api.runScreener(buildRequest('pattern'));
        setPatternRes(res);
        message.success(`形态选股完成：输出 ${res.rows.length} 只（全市场命中 ${res.total_matched} 只）`);
      }
      await loadOverview();
    } catch (e) {
      message.error(`选股运行中断或失败：${String(e)}`);
    } finally {
      setRunning(false);
    }
  };

  const handleCancel = async () => {
    await api.cancelActiveTask();
    message.info('已发送中止指令，正在停止当前任务…');
  };

  const handleSaveProfile = async () => {
    const name = newProfileName.trim();
    if (!name) {
      message.warning('请输入方案名称');
      return;
    }
    const kind = tabMode === 'pattern' ? 'pattern' : 'factor';
    const json = JSON.stringify(kind === 'factor' ? weights : patternCfg);
    await api.saveStrategyProfile(name, kind, `自定义${kind === 'factor' ? '五因子' : '形态'}方案`, json);
    message.success(`已保存方案「${name}」`);
    setSaveModalOpen(false);
    setNewProfileName('');
    await loadProfilesAndBlocks();
  };

  const activeResult = tabMode === 'pattern' ? patternRes : factorRes;

  const handleExportExcel = async () => {
    if (!activeResult) {
      message.warning('请先执行一次选股');
      return;
    }
    try {
      const path = await api.exportScreenerExcel(activeResult);
      message.success(`已导出 Excel：${path}`);
    } catch (e) {
      message.error(`导出失败：${String(e)}`);
    }
  };

  const handleExportEbk = async () => {
    const codes =
      selectedCodes.length > 0
        ? selectedCodes
        : (activeResult?.rows ?? []).map((r) => r.code);
    if (codes.length === 0) {
      message.warning('没有可导出的股票代码');
      return;
    }
    try {
      const path = await api.exportTdxEbk(
        codes,
        `${activeResult?.strategy_name || 'wuxing'}_${new Date().toISOString().slice(0, 10)}`
      );
      message.success(`已导出通达信板块 (${codes.length} 只)：${path}`);
    } catch (e) {
      message.error(`导出 .ebk 失败：${String(e)}`);
    }
  };

  const handleBatchWatchlist = async () => {
    const rows = activeResult?.rows ?? [];
    const targets =
      selectedCodes.length > 0
        ? rows.filter((r) => selectedCodes.includes(r.code))
        : rows.slice(0, 10);
    if (!targets.length || !groups.length) return;
    const gid = groups[0].id;
    for (const r of targets) {
      await api.addWatchlistItem(gid, r.code, r.name, r.price, r.pct, `${r.best_board} ${r.score}分`);
    }
    message.success(`已批量将 ${targets.length} 只标的加入「${groups[0].name}」`);
  };

  const filteredRows = (activeResult?.rows ?? []).filter((r) => {
    if (!searchText.trim()) return true;
    const kw = searchText.trim().toLowerCase();
    return (
      r.code.includes(kw) ||
      r.name.toLowerCase().includes(kw) ||
      r.best_board.toLowerCase().includes(kw)
    );
  });

  const columns: ColumnsType<StockPickRow> = [
    { title: '#', dataIndex: 'rank', width: 48, align: 'center', fixed: 'left' },
    { title: '代码', dataIndex: 'code', width: 78, fixed: 'left' },
    {
      title: '名称',
      dataIndex: 'name',
      width: 92,
      fixed: 'left',
      render: (v: string) => <b>{v}</b>,
    },
    {
      title: '现价',
      dataIndex: 'price',
      align: 'right',
      width: 76,
      sorter: (a, b) => a.price - b.price,
      render: (v: number) => <span className="num">{v.toFixed(2)}</span>,
    },
    {
      title: '涨幅%',
      dataIndex: 'pct',
      align: 'right',
      width: 82,
      sorter: (a, b) => a.pct - b.pct,
      render: (v: number) => (
        <span className={`num ${v > 0 ? 'stock-up' : v < 0 ? 'stock-down' : ''}`}>
          {v >= 0 ? `+${v.toFixed(2)}%` : `${v.toFixed(2)}%`}
        </span>
      ),
    },
    {
      title: '综合分',
      dataIndex: 'score',
      align: 'right',
      width: 78,
      sorter: (a, b) => a.score - b.score,
      render: (v: number) => (
        <Tag color="gold" className="num" style={{ marginRight: 0 }}>
          {v.toFixed(1)}
        </Tag>
      ),
    },
    {
      title: '题材',
      dataIndex: 'f_theme',
      align: 'right',
      width: 62,
      sorter: (a, b) => a.f_theme - b.f_theme,
    },
    {
      title: '资金',
      dataIndex: 'f_flow',
      align: 'right',
      width: 62,
      sorter: (a, b) => a.f_flow - b.f_flow,
    },
    {
      title: tabMode === 'pattern' ? '形态分' : '趋势',
      dataIndex: 'f_trend',
      align: 'right',
      width: 68,
      sorter: (a, b) => a.f_trend - b.f_trend,
    },
    {
      title: '主力净额(亿)',
      dataIndex: 'main_net',
      align: 'right',
      width: 105,
      sorter: (a, b) => a.main_net - b.main_net,
      render: (v: number) => (
        <span className={`num ${v > 0 ? 'stock-up' : v < 0 ? 'stock-down' : ''}`}>
          {(v / 1e8).toFixed(2)}
        </span>
      ),
    },
    {
      title: '5日净流(亿)',
      dataIndex: 'flow_5d',
      align: 'right',
      width: 100,
      sorter: (a, b) => a.flow_5d - b.flow_5d,
      render: (v: number) => (
        <span className={`num ${v > 0 ? 'stock-up' : v < 0 ? 'stock-down' : ''}`}>
          {(v / 1e8).toFixed(2)}
        </span>
      ),
    },
    {
      title: '流通市值(亿)',
      dataIndex: 'float_cap',
      align: 'right',
      width: 102,
      sorter: (a, b) => a.float_cap - b.float_cap,
      render: (v: number) => <span className="num">{(v / 1e8).toFixed(1)}</span>,
    },
    {
      title: '换手%',
      dataIndex: 'turnover',
      align: 'right',
      width: 72,
      render: (v: number) => <span className="num">{v.toFixed(2)}</span>,
    },
    ...(tabMode === 'pattern'
      ? [
          {
            title: '启动 / 信号',
            key: 'sig',
            width: 220,
            render: (_: unknown, r: StockPickRow) => (
              <Space size={4} wrap>
                {r.start_type && <Tag color="red">{r.start_type}</Tag>}
                {r.retrace !== null && r.retrace !== undefined && (
                  <Tag>回撤 {r.retrace.toFixed(0)}%</Tag>
                )}
              </Space>
            ),
          },
        ]
      : []),
    { title: '所属热点板块', dataIndex: 'best_board', width: 130, ellipsis: true },
  ];

  // 多方案对比交集计算
  const fMap = new Map((factorRes?.rows ?? []).map((r) => [r.code, r]));
  const pMap = new Map((patternRes?.rows ?? []).map((r) => [r.code, r]));
  const overlapCodes = [...fMap.keys()].filter((c) => pMap.has(c));

  const wSum = weights.theme + weights.flow + weights.trend + weights.quality + weights.risk;

  return (
    <div>
      <Card className="terminal-card" size="small" style={{ marginBottom: 12 }}>
        <Tabs
          activeKey={tabMode}
          onChange={(k) => setTabMode(k as 'factor' | 'pattern' | 'compare')}
          tabBarExtraContent={
            <Space>
              <Button icon={<SaveOutlined />} size="small" onClick={() => setSaveModalOpen(true)}>
                另存方案
              </Button>
              {running ? (
                <Button danger type="primary" icon={<StopOutlined />} onClick={handleCancel}>
                  停止任务
                </Button>
              ) : (
                <Button
                  type="primary"
                  icon={<PlayCircleOutlined />}
                  onClick={() => handleRun()}
                >
                  {tabMode === 'compare' ? '双方案并行选股' : '开始选股'}
                </Button>
              )}
            </Space>
          }
          items={[
            {
              key: 'factor',
              label: '五因子综合引擎',
              children: (
                <div>
                  <Space wrap size={12} style={{ marginBottom: 12 }}>
                    <span>策略方案：</span>
                    <Select
                      style={{ width: 160 }}
                      value={selectedFactorName}
                      onChange={handleSelectFactorProfile}
                      options={factorProfiles.map((p) => ({ label: p.name, value: p.name }))}
                    />
                    {factorProfiles
                      .filter((p) => !p.is_builtin && p.name === selectedFactorName)
                      .map((p) => (
                        <Button
                          key={p.id}
                          size="small"
                          danger
                          icon={<DeleteOutlined />}
                          onClick={async () => {
                            await api.deleteStrategyProfile(p.id);
                            setSelectedFactorName('均衡');
                            await loadProfilesAndBlocks();
                          }}
                        >
                          删除自定义方案
                        </Button>
                      ))}
                    <Tag color="gold">
                      权重总和 {(wSum * 100).toFixed(0)}%（引擎自动归一化）
                    </Tag>
                  </Space>

                  <Row gutter={[16, 4]}>
                    {(
                      [
                        ['theme', '题材热度'],
                        ['flow', '主力资金'],
                        ['trend', '趋势强度'],
                        ['quality', '估值质量'],
                        ['risk', '风险安全'],
                      ] as [keyof FactorWeights, string][]
                    ).map(([key, label]) => (
                      <Col xs={24} sm={12} md={8} lg={4} key={key}>
                        <div style={{ fontSize: 12, display: 'flex', justifyContent: 'space-between' }}>
                          <span>{label}</span>
                          <b className="num">{Math.round(weights[key] * 100)}%</b>
                        </div>
                        <Slider
                          min={0}
                          max={0.6}
                          step={0.01}
                          value={weights[key]}
                          onChange={(v) => setWeights((prev) => ({ ...prev, [key]: v }))}
                        />
                      </Col>
                    ))}
                  </Row>
                </div>
              ),
            },
            {
              key: 'pattern',
              label: '经典形态引擎（4套）',
              children: (
                <div>
                  <Row gutter={[10, 10]} style={{ marginBottom: 12 }}>
                    {PATTERN_TEMPLATES.map((tpl) => {
                      const active = patternCfg.pattern_id === tpl.id;
                      return (
                        <Col xs={24} sm={12} xl={6} key={tpl.id}>
                          <div
                            onClick={() => handleSelectPatternTemplate(tpl.id, tpl.title)}
                            style={{
                              padding: '10px 12px',
                              borderRadius: 8,
                              cursor: 'pointer',
                              background: active ? 'rgba(245, 158, 11, 0.12)' : 'var(--bg-elevated)',
                              border: active
                                ? '1px solid #f59e0b'
                                : '1px solid var(--border-subtle)',
                            }}
                          >
                            <div style={{ fontWeight: 700, marginBottom: 4 }}>
                              {tpl.title} {active && <Tag color="gold">当前</Tag>}
                            </div>
                            <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
                              {tpl.desc}
                            </div>
                          </div>
                        </Col>
                      );
                    })}
                  </Row>

                  <Space wrap size={14}>
                    {patternCfg.pattern_id === 'pullback_stop' && (
                      <>
                        <span>
                          回撤上限%：
                          <InputNumber
                            size="small"
                            min={10}
                            max={65}
                            value={Math.round(patternCfg.max_retrace * 100)}
                            onChange={(v) =>
                              setPatternCfg((p) => ({ ...p, max_retrace: (v ?? 40) / 100 }))
                            }
                          />
                        </span>
                        <span>
                          缩量比上限%：
                          <InputNumber
                            size="small"
                            min={30}
                            max={100}
                            value={Math.round(patternCfg.shrink_ratio * 100)}
                            onChange={(v) =>
                              setPatternCfg((p) => ({ ...p, shrink_ratio: (v ?? 78) / 100 }))
                            }
                          />
                        </span>
                        <span>
                          最小信号数：
                          <InputNumber
                            size="small"
                            min={2}
                            max={5}
                            value={patternCfg.min_signals}
                            onChange={(v) => setPatternCfg((p) => ({ ...p, min_signals: v ?? 4 }))}
                          />
                        </span>
                      </>
                    )}
                    {patternCfg.pattern_id === 'platform_breakout' && (
                      <>
                        <span>
                          箱体天数：
                          <InputNumber
                            size="small"
                            min={15}
                            max={60}
                            value={patternCfg.box_days}
                            onChange={(v) => setPatternCfg((p) => ({ ...p, box_days: v ?? 25 }))}
                          />
                        </span>
                        <span>
                          箱体振幅上限%：
                          <InputNumber
                            size="small"
                            min={8}
                            max={35}
                            value={Math.round(patternCfg.box_max_amp * 100)}
                            onChange={(v) =>
                              setPatternCfg((p) => ({ ...p, box_max_amp: (v ?? 18) / 100 }))
                            }
                          />
                        </span>
                        <span>
                          突破量比≥：
                          <InputNumber
                            size="small"
                            min={1.2}
                            max={4.0}
                            step={0.1}
                            value={patternCfg.breakout_vol_mult}
                            onChange={(v) =>
                              setPatternCfg((p) => ({ ...p, breakout_vol_mult: v ?? 1.6 }))
                            }
                          />
                        </span>
                      </>
                    )}
                    {patternCfg.pattern_id === 'ma_pullback' && (
                      <>
                        <span>
                          快/中/长均线：
                          <InputNumber
                            size="small"
                            style={{ width: 60 }}
                            value={patternCfg.ma_fast}
                            onChange={(v) => setPatternCfg((p) => ({ ...p, ma_fast: v ?? 10 }))}
                          />{' '}
                          /{' '}
                          <InputNumber
                            size="small"
                            style={{ width: 60 }}
                            value={patternCfg.ma_slow}
                            onChange={(v) => setPatternCfg((p) => ({ ...p, ma_slow: v ?? 20 }))}
                          />{' '}
                          /{' '}
                          <InputNumber
                            size="small"
                            style={{ width: 60 }}
                            value={patternCfg.ma_trend}
                            onChange={(v) => setPatternCfg((p) => ({ ...p, ma_trend: v ?? 60 }))}
                          />
                        </span>
                        <span>
                          贴近容差%：
                          <InputNumber
                            size="small"
                            step={0.5}
                            min={0.5}
                            max={6}
                            value={Number((patternCfg.ma_tol_pct * 100).toFixed(1))}
                            onChange={(v) =>
                              setPatternCfg((p) => ({ ...p, ma_tol_pct: (v ?? 2.5) / 100 }))
                            }
                          />
                        </span>
                      </>
                    )}
                    {patternCfg.pattern_id === 'limit_up_retrace' && (
                      <>
                        <span>
                          涨停回望天数：
                          <InputNumber
                            size="small"
                            min={4}
                            max={20}
                            value={patternCfg.limit_lookback}
                            onChange={(v) =>
                              setPatternCfg((p) => ({ ...p, limit_lookback: v ?? 10 }))
                            }
                          />
                        </span>
                        <span>
                          回踩天数：
                          <InputNumber
                            size="small"
                            style={{ width: 60 }}
                            min={2}
                            max={6}
                            value={patternCfg.min_pull_days}
                            onChange={(v) =>
                              setPatternCfg((p) => ({ ...p, min_pull_days: v ?? 2 }))
                            }
                          />{' '}
                          ~{' '}
                          <InputNumber
                            size="small"
                            style={{ width: 60 }}
                            min={3}
                            max={12}
                            value={patternCfg.max_pull_days}
                            onChange={(v) =>
                              setPatternCfg((p) => ({ ...p, max_pull_days: v ?? 8 }))
                            }
                          />
                        </span>
                      </>
                    )}
                  </Space>
                </div>
              ),
            },
            {
              key: 'compare',
              label: (
                <span>
                  <SwapOutlined /> 多方案共振对比
                </span>
              ),
              children: (
                <div style={{ color: 'var(--text-secondary)', fontSize: 13 }}>
                  点击右上角「双方案并行选股」或分别运行五因子与形态选股后，将在此自动提取两套体系的<b>共振交集标的</b>与排名差异。
                  当前共振交集：<Tag color="red">{overlapCodes.length} 只</Tag>
                </div>
              ),
            },
          ]}
        />

        {/* 公共筛选条件 */}
        <div
          style={{
            marginTop: 12,
            paddingTop: 12,
            borderTop: '1px solid var(--border-subtle)',
            display: 'flex',
            flexWrap: 'wrap',
            gap: 12,
            alignItems: 'center',
            fontSize: 12,
          }}
        >
          <span>
            榜单数：
            <Select
              size="small"
              style={{ width: 70 }}
              value={topN}
              onChange={setTopN}
              options={[20, 30, 50, 80, 100].map((v) => ({ label: v, value: v }))}
            />
          </span>
          <span>
            流通市值(亿)：
            <InputNumber
              size="small"
              style={{ width: 70 }}
              value={minFloatCap}
              onChange={(v) => setMinFloatCap(v ?? 20)}
            />{' '}
            ~{' '}
            <InputNumber
              size="small"
              style={{ width: 75 }}
              value={maxFloatCap}
              onChange={(v) => setMaxFloatCap(v ?? 800)}
            />
          </span>
          <span>
            日K源：
            <Select
              size="small"
              style={{ width: 115 }}
              value={klineSource}
              onChange={setKlineSource}
              options={[
                { label: '自动混合', value: 'auto' },
                { label: '通达信优先', value: 'tdx' },
                { label: '纯在线K线', value: 'net' },
              ]}
            />
          </span>
          {clientBlocks.length > 0 && (
            <span>
              股票池：
              <Select
                size="small"
                allowClear
                placeholder="全部A股"
                style={{ width: 130 }}
                value={clientBlock || undefined}
                onChange={(v) => setClientBlock(v || '')}
                options={clientBlocks.map((b) => ({ label: b, value: b }))}
              />
            </span>
          )}
          <Checkbox checked={excludeSt} onChange={(e) => setExcludeSt(e.target.checked)}>
            剔除ST
          </Checkbox>
          <Checkbox checked={excludeLimitUp} onChange={(e) => setExcludeLimitUp(e.target.checked)}>
            排除已涨停
          </Checkbox>
          <Checkbox checked={allowLoss} onChange={(e) => setAllowLoss(e.target.checked)}>
            允许亏损股
          </Checkbox>
          <Checkbox checked={requireHot} onChange={(e) => setRequireHot(e.target.checked)}>
            只看热点标的
          </Checkbox>
          <Checkbox checked={forceRefresh} onChange={(e) => setForceRefresh(e.target.checked)}>
            强刷行情缓存
          </Checkbox>
        </div>

        {(running || taskLogs.length > 0) && (
          <div style={{ marginTop: 10 }}>
            {taskProgress && (
              <Progress
                percent={Math.round(taskProgress.pct)}
                status={running ? 'active' : 'normal'}
                strokeColor={{ from: '#f59e0b', to: '#f04438' }}
              />
            )}
            <Collapse
              size="small"
              ghost
              items={[
                {
                  key: 'logs',
                  label: `运行日志 (${taskLogs.length} 条) · ${taskProgress?.message || ''}`,
                  children: (
                    <div
                      style={{
                        maxHeight: 140,
                        overflow: 'auto',
                        fontFamily: 'monospace',
                        fontSize: 12,
                        color: 'var(--text-secondary)',
                      }}
                    >
                      {taskLogs.map((l, idx) => (
                        <div key={idx}>{l}</div>
                      ))}
                    </div>
                  ),
                },
              ]}
            />
          </div>
        )}
      </Card>

      {tabMode === 'compare' ? (
        <Card className="terminal-card" size="small" title="五因子 × 形态共振交集榜单">
          <Table
            rowKey="code"
            size="small"
            dataSource={overlapCodes.map((c) => {
              const f = fMap.get(c)!;
              const p = pMap.get(c)!;
              return {
                code: c,
                name: f.name,
                price: f.price,
                pct: f.pct,
                f_score: f.score,
                f_rank: f.rank,
                p_score: p.score,
                p_rank: p.rank,
                best_board: f.best_board || p.best_board,
                raw_row: p,
              };
            })}
            columns={[
              { title: '代码', dataIndex: 'code', width: 85 },
              { title: '名称', dataIndex: 'name', width: 100, render: (v) => <b>{v}</b> },
              {
                title: '涨幅%',
                dataIndex: 'pct',
                align: 'right',
                render: (v: number) => (
                  <span className={`num ${v > 0 ? 'stock-up' : 'stock-down'}`}>
                    {v >= 0 ? `+${v.toFixed(2)}%` : `${v.toFixed(2)}%`}
                  </span>
                ),
              },
              {
                title: '五因子分 / 名次',
                key: 'f',
                render: (_, r) => (
                  <Tag color="cyan" className="num">
                    {r.f_score.toFixed(1)} (#{r.f_rank})
                  </Tag>
                ),
              },
              {
                title: '形态分 / 名次',
                key: 'p',
                render: (_, r) => (
                  <Tag color="volcano" className="num">
                    {r.p_score.toFixed(1)} (#{r.p_rank})
                  </Tag>
                ),
              },
              { title: '热点题材', dataIndex: 'best_board' },
            ]}
            onRow={(rec) => ({
              style: { cursor: 'pointer' },
              onDoubleClick: () =>
                openStockDrawer({ code: rec.code, name: rec.name, row: rec.raw_row }),
            })}
          />
        </Card>
      ) : (
        <Card
          className="terminal-card"
          size="small"
          title={
            activeResult ? (
              <Space wrap>
                <span>
                  选股结果（{activeResult.strategy_name} · {activeResult.rows.length} 只）
                </span>
                <Tag color="blue">{activeResult.kline_mode_used}</Tag>
                <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
                  全市场 {activeResult.snap_count} 只 · 涨 {activeResult.up_count} / 跌{' '}
                  {activeResult.down_count} · 成交 {activeResult.market_amount_yi.toFixed(0)} 亿
                </span>
              </Space>
            ) : (
              '选股结果列表（双击任意行查看 K 线与形态标注）'
            )
          }
          extra={
            <Space wrap>
              <Input.Search
                allowClear
                size="small"
                placeholder="搜代码/名称/板块…"
                style={{ width: 170 }}
                value={searchText}
                onChange={(e) => setSearchText(e.target.value)}
              />
              <Button size="small" icon={<StarOutlined />} onClick={handleBatchWatchlist}>
                加入自选
              </Button>
              <Button size="small" icon={<ExportOutlined />} onClick={handleExportEbk}>
                导出通达信 .ebk
              </Button>
              <Button size="small" type="primary" ghost icon={<ExportOutlined />} onClick={handleExportExcel}>
                导出 Excel
              </Button>
            </Space>
          }
        >
          <Table
            rowKey="code"
            size="small"
            dataSource={filteredRows}
            columns={columns}
            rowSelection={{
              selectedRowKeys: selectedCodes,
              onChange: (keys) => setSelectedCodes(keys.map(String)),
            }}
            rowClassName={(r) => (r.rank <= 3 ? 'top3-row' : '')}
            scroll={{ x: 'max-content', y: 500 }}
            pagination={{ pageSize: 50, showSizeChanger: true }}
            onRow={(rec) => ({
              style: { cursor: 'pointer' },
              onDoubleClick: () =>
                openStockDrawer({ code: rec.code, name: rec.name, row: rec }),
            })}
          />
        </Card>
      )}

      <Modal
        open={saveModalOpen}
        title="保存当前参数为自定义方案"
        onCancel={() => setSaveModalOpen(false)}
        onOk={handleSaveProfile}
      >
        <Input
          placeholder="请输入方案名称，如：强题材激进版"
          value={newProfileName}
          onChange={(e) => setNewProfileName(e.target.value)}
        />
      </Modal>
    </div>
  );
};
