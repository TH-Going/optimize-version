import React, { useEffect, useRef, useState } from 'react';
import * as echarts from 'echarts';
import { Button, Card, Col, Empty, Row, Select, Space, Table, Tag, message } from 'antd';
import type { ColumnsType } from 'antd/es/table';
import { SyncOutlined } from '@ant-design/icons';
import { api } from '../services/api';
import { useAppStore } from '../stores/useAppStore';
import type { PerfItemRow, PerformanceSummary } from '../types';

export const PerformancePage: React.FC = () => {
  const { settings, openStockDrawer } = useAppStore();
  const dark = settings?.theme !== 'light';

  const [modeFilter, setModeFilter] = useState<string | undefined>(undefined);
  const [summary, setSummary] = useState<PerformanceSummary | null>(null);
  const [loading, setLoading] = useState(false);
  const [backfilling, setBackfilling] = useState(false);

  const stratChartRef = useRef<HTMLDivElement>(null);
  const distChartRef = useRef<HTMLDivElement>(null);

  const loadPerf = async (mf?: string) => {
    setLoading(true);
    try {
      const res = await api.getPerformanceSummary(mf);
      setSummary(res);
    } catch (e) {
      message.error(`加载回溯统计失败：${String(e)}`);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    loadPerf(modeFilter);
  }, [modeFilter]);

  const handleBackfill = async () => {
    setBackfilling(true);
    try {
      const n = await api.backfillReturns();
      message.success(`收益回填完成，共更新 ${n} 条记录的次日/5日/10日涨幅`);
      await loadPerf(modeFilter);
    } catch (e) {
      message.error(`回填失败：${String(e)}`);
    } finally {
      setBackfilling(false);
    }
  };

  useEffect(() => {
    if (!stratChartRef.current || !summary?.by_strategy?.length) return;
    const chart = echarts.init(stratChartRef.current);
    const textColor = dark ? '#8ea0b8' : '#475569';
    const splitLine = dark ? 'rgba(31,42,60,0.65)' : 'rgba(226,232,240,0.85)';

    chart.setOption({
      backgroundColor: 'transparent',
      tooltip: { trigger: 'axis' },
      legend: { data: ['次日胜率%', '5日胜率%', '10日胜率%'], textStyle: { color: textColor } },
      grid: { left: 45, right: 20, top: 34, bottom: 28 },
      xAxis: {
        type: 'category',
        data: summary.by_strategy.map((s) => s.strategy_name),
        axisLabel: { color: textColor },
      },
      yAxis: {
        type: 'value',
        max: 100,
        axisLabel: { color: textColor, formatter: '{value}%' },
        splitLine: { lineStyle: { color: splitLine } },
      },
      series: [
        {
          name: '次日胜率%',
          type: 'bar',
          data: summary.by_strategy.map((s) => Number(s.win_rate_1d.toFixed(1))),
          itemStyle: { color: '#38bdf8' },
          barMaxWidth: 22,
        },
        {
          name: '5日胜率%',
          type: 'bar',
          data: summary.by_strategy.map((s) => Number(s.win_rate_5d.toFixed(1))),
          itemStyle: { color: '#f04438' },
          barMaxWidth: 22,
        },
        {
          name: '10日胜率%',
          type: 'bar',
          data: summary.by_strategy.map((s) => Number(s.win_rate_10d.toFixed(1))),
          itemStyle: { color: '#f59e0b' },
          barMaxWidth: 22,
        },
      ],
    });
    const onResize = () => chart.resize();
    window.addEventListener('resize', onResize);
    return () => {
      window.removeEventListener('resize', onResize);
      chart.dispose();
    };
  }, [summary, dark]);

  useEffect(() => {
    if (!distChartRef.current || !summary?.distribution_5d?.length) return;
    const chart = echarts.init(distChartRef.current);
    const textColor = dark ? '#8ea0b8' : '#475569';
    const splitLine = dark ? 'rgba(31,42,60,0.65)' : 'rgba(226,232,240,0.85)';

    chart.setOption({
      backgroundColor: 'transparent',
      tooltip: { trigger: 'axis' },
      grid: { left: 40, right: 20, top: 20, bottom: 28 },
      xAxis: {
        type: 'category',
        data: summary.distribution_5d.map((b) => b.label),
        axisLabel: { color: textColor },
      },
      yAxis: {
        type: 'value',
        axisLabel: { color: textColor },
        splitLine: { lineStyle: { color: splitLine } },
      },
      series: [
        {
          type: 'bar',
          data: summary.distribution_5d.map((b) => ({
            value: b.count,
            itemStyle: {
              color: b.label.startsWith('-') || b.label.startsWith('<') ? '#16a34a' : '#f04438',
            },
          })),
          barMaxWidth: 28,
        },
      ],
    });
    const onResize = () => chart.resize();
    window.addEventListener('resize', onResize);
    return () => {
      window.removeEventListener('resize', onResize);
      chart.dispose();
    };
  }, [summary, dark]);

  const renderPct = (v?: number | null) => {
    if (v === null || v === undefined) return <span style={{ color: 'var(--text-muted)' }}>待回填</span>;
    return (
      <span className={`num ${v > 0 ? 'stock-up' : v < 0 ? 'stock-down' : ''}`}>
        {v >= 0 ? `+${v.toFixed(2)}%` : `${v.toFixed(2)}%`}
      </span>
    );
  };

  const cols: ColumnsType<PerfItemRow> = [
    { title: '记录日', dataIndex: 'trade_date', width: 105, fixed: 'left' },
    { title: '代码', dataIndex: 'code', width: 80, fixed: 'left' },
    { title: '名称', dataIndex: 'name', width: 95, fixed: 'left', render: (v) => <b>{v}</b> },
    {
      title: '策略/形态',
      dataIndex: 'strategy_name',
      width: 130,
      render: (v: string, r) => (
        <Tag color={r.mode === 'pattern' ? 'volcano' : 'cyan'}>{v}</Tag>
      ),
    },
    {
      title: '入选价',
      dataIndex: 'entry_price',
      align: 'right',
      width: 80,
      render: (v: number) => <span className="num">{v.toFixed(2)}</span>,
    },
    {
      title: '综合分',
      dataIndex: 'score',
      align: 'right',
      width: 75,
      render: (v: number) => <Tag color="gold">{v.toFixed(1)}</Tag>,
    },
    {
      title: '次日涨幅%',
      dataIndex: 'next_1d_pct',
      align: 'right',
      width: 95,
      sorter: (a, b) => (a.next_1d_pct ?? -999) - (b.next_1d_pct ?? -999),
      render: renderPct,
    },
    {
      title: '5日涨幅%',
      dataIndex: 'next_5d_pct',
      align: 'right',
      width: 95,
      sorter: (a, b) => (a.next_5d_pct ?? -999) - (b.next_5d_pct ?? -999),
      render: renderPct,
    },
    {
      title: '10日涨幅%',
      dataIndex: 'next_10d_pct',
      align: 'right',
      width: 95,
      sorter: (a, b) => (a.next_10d_pct ?? -999) - (b.next_10d_pct ?? -999),
      render: renderPct,
    },
    { title: '题材/板块', dataIndex: 'best_board', width: 120 },
    { title: '入选理由', dataIndex: 'reason', ellipsis: true },
  ];

  return (
    <div>
      <Row gutter={[12, 12]} style={{ marginBottom: 14 }}>
        <Col xs={12} md={6}>
          <div className="kpi-card">
            <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>历史选股样本总数</div>
            <div className="num" style={{ fontSize: 26, fontWeight: 700, marginTop: 6 }}>
              {summary?.total_picks ?? 0} <span style={{ fontSize: 13 }}>条</span>
            </div>
            <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>
              已回填 1日 {summary?.filled_1d ?? 0} / 5日 {summary?.filled_5d ?? 0}
            </div>
          </div>
        </Col>
        <Col xs={12} md={6}>
          <div className="kpi-card">
            <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>次日胜率 / 均益</div>
            <div className="num" style={{ fontSize: 24, fontWeight: 700, marginTop: 6 }}>
              <span className="stock-up">{summary ? `${summary.win_rate_1d.toFixed(1)}%` : '--'}</span>
              <span style={{ fontSize: 14, marginLeft: 8, color: 'var(--text-secondary)' }}>
                {summary ? `${summary.avg_1d >= 0 ? '+' : ''}${summary.avg_1d.toFixed(2)}%` : ''}
              </span>
            </div>
            <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>
              盈亏比 {summary ? summary.profit_factor_1d.toFixed(2) : '--'}
            </div>
          </div>
        </Col>
        <Col xs={12} md={6}>
          <div className="kpi-card">
            <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>5日胜率 / 均益</div>
            <div className="num" style={{ fontSize: 24, fontWeight: 700, marginTop: 6 }}>
              <span className="stock-up">{summary ? `${summary.win_rate_5d.toFixed(1)}%` : '--'}</span>
              <span style={{ fontSize: 14, marginLeft: 8, color: 'var(--text-secondary)' }}>
                {summary ? `${summary.avg_5d >= 0 ? '+' : ''}${summary.avg_5d.toFixed(2)}%` : ''}
              </span>
            </div>
            <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>
              盈亏比 {summary ? summary.profit_factor_5d.toFixed(2) : '--'}
            </div>
          </div>
        </Col>
        <Col xs={12} md={6}>
          <div className="kpi-card">
            <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>10日胜率 / 均益</div>
            <div className="num" style={{ fontSize: 24, fontWeight: 700, marginTop: 6 }}>
              <span className="stock-up">{summary ? `${summary.win_rate_10d.toFixed(1)}%` : '--'}</span>
              <span style={{ fontSize: 14, marginLeft: 8, color: 'var(--text-secondary)' }}>
                {summary ? `${summary.avg_10d >= 0 ? '+' : ''}${summary.avg_10d.toFixed(2)}%` : ''}
              </span>
            </div>
            <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>
              样本 {summary?.filled_10d ?? 0} 条
            </div>
          </div>
        </Col>
      </Row>

      <Row gutter={[12, 12]} style={{ marginBottom: 14 }}>
        <Col xs={24} lg={12}>
          <Card size="small" title="各策略/形态胜率对比" className="terminal-card">
            {summary?.by_strategy?.length ? (
              <div ref={stratChartRef} style={{ height: 240 }} />
            ) : (
              <Empty description="暂无胜率对比数据" style={{ padding: '40px 0' }} />
            )}
          </Card>
        </Col>
        <Col xs={24} lg={12}>
          <Card size="small" title="5 日收益分布直方图" className="terminal-card">
            {summary?.filled_5d ? (
              <div ref={distChartRef} style={{ height: 240 }} />
            ) : (
              <Empty description="回填 5 日涨幅后展示分布直方图" style={{ padding: '40px 0' }} />
            )}
          </Card>
        </Col>
      </Row>

      <Card
        size="small"
        className="terminal-card"
        title="历史选股命中库与收益明细（双击行查看 K 线）"
        extra={
          <Space>
            <Select
              allowClear
              placeholder="全部模式"
              style={{ width: 130 }}
              value={modeFilter}
              onChange={setModeFilter}
              options={[
                { label: '仅形态选股', value: 'pattern' },
                { label: '仅五因子', value: 'factor' },
              ]}
            />
            <Button
              type="primary"
              icon={<SyncOutlined spin={backfilling} />}
              loading={backfilling}
              onClick={handleBackfill}
            >
              自动回填次日/5日/10日涨幅
            </Button>
          </Space>
        }
      >
        <Table
          rowKey="id"
          size="small"
          loading={loading}
          dataSource={summary?.items ?? []}
          columns={cols}
          scroll={{ x: 'max-content', y: 420 }}
          pagination={{ pageSize: 30, showSizeChanger: true }}
          onRow={(rec) => ({
            style: { cursor: 'pointer' },
            onDoubleClick: () => openStockDrawer({ code: rec.code, name: rec.name }),
          })}
        />
      </Card>
    </div>
  );
};
