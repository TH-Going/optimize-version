import React, { useEffect, useRef } from 'react';
import * as echarts from 'echarts';
import { Card, Col, Empty, Row, Table, Tag } from 'antd';
import type { ColumnsType } from 'antd/es/table';
import { useAppStore } from '../stores/useAppStore';
import { KpiCards } from '../components/KpiCards';
import { OnboardingBanner } from '../components/OnboardingBanner';
import type { HotspotTrackRow } from '../types';

const STAGE_COLOR: Record<string, string> = {
  '异动/启动': 'blue',
  发酵: 'cyan',
  '加速/主升': 'red',
  分歧: 'orange',
  '退潮/掉榜': 'default',
  休整: 'default',
};

export const DashboardPage: React.FC = () => {
  const { overview, loadOverview, settings, openBoardDrawer } = useAppStore();
  const dark = settings?.theme !== 'light';

  const sentimentChartRef = useRef<HTMLDivElement>(null);
  const quadChartRef = useRef<HTMLDivElement>(null);
  const top10ChartRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    loadOverview();
  }, [loadOverview]);

  // ECharts 1: 情绪分 + 涨停/跌停/炸板双轴图
  useEffect(() => {
    if (!sentimentChartRef.current || !overview?.sentiment_history?.length) return;
    const chart = echarts.init(sentimentChartRef.current);
    const hist = overview.sentiment_history;
    const textColor = dark ? '#8ea0b8' : '#475569';
    const splitLine = dark ? 'rgba(31,42,60,0.65)' : 'rgba(226,232,240,0.85)';

    chart.setOption({
      backgroundColor: 'transparent',
      tooltip: { trigger: 'axis' },
      legend: {
        data: ['情绪分', '涨停', '跌停', '炸板'],
        textStyle: { color: textColor },
        top: 0,
      },
      grid: { left: 42, right: 42, top: 34, bottom: 28 },
      xAxis: {
        type: 'category',
        data: hist.map((h) => h.trade_date.slice(5)),
        axisLabel: { color: textColor },
      },
      yAxis: [
        {
          type: 'value',
          name: '家数',
          nameTextStyle: { color: textColor },
          axisLabel: { color: textColor },
          splitLine: { lineStyle: { color: splitLine } },
        },
        {
          type: 'value',
          name: '情绪分',
          min: 0,
          max: 100,
          nameTextStyle: { color: textColor },
          axisLabel: { color: textColor },
          splitLine: { show: false },
        },
      ],
      series: [
        {
          name: '涨停',
          type: 'bar',
          data: hist.map((h) => h.limit_up),
          itemStyle: { color: '#f04438' },
          barMaxWidth: 16,
        },
        {
          name: '跌停',
          type: 'bar',
          data: hist.map((h) => h.limit_down),
          itemStyle: { color: '#16a34a' },
          barMaxWidth: 16,
        },
        {
          name: '炸板',
          type: 'bar',
          data: hist.map((h) => h.broken_board),
          itemStyle: { color: '#f59e0b' },
          barMaxWidth: 16,
        },
        {
          name: '情绪分',
          type: 'line',
          yAxisIndex: 1,
          smooth: true,
          data: hist.map((h) => h.sentiment_score),
          lineStyle: { width: 2.5, color: '#38bdf8' },
          itemStyle: { color: '#38bdf8' },
        },
      ],
    });

    const onResize = () => chart.resize();
    window.addEventListener('resize', onResize);
    return () => {
      window.removeEventListener('resize', onResize);
      chart.dispose();
    };
  }, [overview, dark]);

  // ECharts 2: 板块涨幅 vs 成交额四象限散点图
  useEffect(() => {
    if (!quadChartRef.current) return;
    const allBoards = [
      ...(overview?.latest_boards_concept ?? []),
      ...(overview?.latest_boards_industry ?? []),
    ];
    if (allBoards.length === 0) return;

    const chart = echarts.init(quadChartRef.current);
    const textColor = dark ? '#8ea0b8' : '#475569';
    const splitLine = dark ? 'rgba(31,42,60,0.65)' : 'rgba(226,232,240,0.85)';

    const ptsConcept = (overview?.latest_boards_concept ?? []).map((b) => [
      Number((b.amount / 1e8).toFixed(1)),
      b.pct,
      b.board_name,
      b.rank,
    ]);
    const ptsIndustry = (overview?.latest_boards_industry ?? []).map((b) => [
      Number((b.amount / 1e8).toFixed(1)),
      b.pct,
      b.board_name,
      b.rank,
    ]);

    chart.setOption({
      backgroundColor: 'transparent',
      tooltip: {
        formatter: (p: { data: [number, number, string, number]; seriesName: string }) =>
          `${p.seriesName} · <b>${p.data[2]}</b><br/>涨跌幅: ${p.data[1]}%<br/>成交额: ${p.data[0]} 亿<br/>排名: #${p.data[3]}`,
      },
      legend: { data: ['概念板块', '行业板块'], textStyle: { color: textColor }, top: 0 },
      grid: { left: 48, right: 24, top: 34, bottom: 36 },
      xAxis: {
        name: '成交额(亿)',
        nameLocation: 'middle',
        nameGap: 22,
        nameTextStyle: { color: textColor },
        axisLabel: { color: textColor },
        splitLine: { lineStyle: { color: splitLine } },
      },
      yAxis: {
        name: '涨跌幅%',
        nameTextStyle: { color: textColor },
        axisLabel: { color: textColor },
        splitLine: { lineStyle: { color: splitLine } },
      },
      series: [
        {
          name: '概念板块',
          type: 'scatter',
          symbolSize: 13,
          itemStyle: { color: '#f04438' },
          label: { show: true, position: 'top', formatter: '{@[2]}', color: textColor, fontSize: 11 },
          data: ptsConcept,
        },
        {
          name: '行业板块',
          type: 'scatter',
          symbolSize: 13,
          itemStyle: { color: '#38bdf8' },
          label: { show: true, position: 'bottom', formatter: '{@[2]}', color: textColor, fontSize: 11 },
          data: ptsIndustry,
        },
      ],
    });

    const onResize = () => chart.resize();
    window.addEventListener('resize', onResize);
    return () => {
      window.removeEventListener('resize', onResize);
      chart.dispose();
    };
  }, [overview, dark]);

  // ECharts 3: 概念 Top10 横向条形图
  useEffect(() => {
    const concepts = overview?.latest_boards_concept ?? [];
    if (!top10ChartRef.current || concepts.length === 0) return;
    const chart = echarts.init(top10ChartRef.current);
    const textColor = dark ? '#8ea0b8' : '#475569';
    const splitLine = dark ? 'rgba(31,42,60,0.65)' : 'rgba(226,232,240,0.85)';
    const sorted = [...concepts].slice(0, 10).reverse();

    chart.setOption({
      backgroundColor: 'transparent',
      tooltip: { trigger: 'axis', axisPointer: { type: 'shadow' } },
      grid: { left: 96, right: 32, top: 14, bottom: 24 },
      xAxis: {
        type: 'value',
        axisLabel: { color: textColor, formatter: '{value}%' },
        splitLine: { lineStyle: { color: splitLine } },
      },
      yAxis: {
        type: 'category',
        data: sorted.map((b) => b.board_name),
        axisLabel: { color: textColor },
      },
      series: [
        {
          type: 'bar',
          data: sorted.map((b) => ({
            value: b.pct,
            itemStyle: { color: b.pct >= 0 ? '#f04438' : '#16a34a', borderRadius: [0, 4, 4, 0] },
          })),
          label: { show: true, position: 'right', formatter: '{c}%', color: textColor },
          barMaxWidth: 16,
        },
      ],
    });

    const onResize = () => chart.resize();
    window.addEventListener('resize', onResize);
    return () => {
      window.removeEventListener('resize', onResize);
      chart.dispose();
    };
  }, [overview, dark]);

  const hotspotCols: ColumnsType<HotspotTrackRow> = [
    {
      title: '板块名称',
      dataIndex: 'board_name',
      render: (v: string, r) => (
        <span style={{ fontWeight: 600 }}>
          {v} <Tag color={r.board_type === '概念' ? 'gold' : 'cyan'}>{r.board_type}</Tag>
        </span>
      ),
    },
    {
      title: '阶段',
      dataIndex: 'stage',
      width: 96,
      render: (s: string) => <Tag color={STAGE_COLOR[s] || 'default'}>{s}</Tag>,
    },
    {
      title: '连榜',
      dataIndex: 'consecutive_days',
      align: 'right',
      width: 65,
      render: (v: number) => <span className="num">{v}天</span>,
    },
    {
      title: '累计',
      dataIndex: 'total_hits',
      align: 'right',
      width: 60,
      render: (v: number) => <span className="num">{v}次</span>,
    },
    {
      title: '最新排名',
      dataIndex: 'latest_rank',
      align: 'right',
      width: 80,
      render: (v?: number | null) => (v ? <Tag color={v <= 3 ? 'red' : 'default'}>#{v}</Tag> : '--'),
    },
    {
      title: '变化',
      dataIndex: 'rank_change_text',
      align: 'center',
      width: 75,
      render: (t: string) => (
        <span className={t.startsWith('▲') ? 'stock-up' : t.startsWith('▼') ? 'stock-down' : ''}>
          {t}
        </span>
      ),
    },
  ];

  return (
    <div>
      {overview && !overview.has_data && <OnboardingBanner />}
      <KpiCards sentiment={overview?.latest_sentiment} />

      <Row gutter={[12, 12]} style={{ marginTop: 14 }}>
        <Col xs={24} xl={12}>
          <Card size="small" title="情绪评分与涨跌停 / 炸板趋势" className="terminal-card">
            {overview?.sentiment_history?.length ? (
              <div ref={sentimentChartRef} style={{ height: 290 }} />
            ) : (
              <Empty description="暂无情绪历史数据" style={{ padding: '60px 0' }} />
            )}
          </Card>
        </Col>
        <Col xs={24} xl={12}>
          <Card size="small" title="板块涨幅 vs 成交额四象限分布" className="terminal-card">
            {(overview?.latest_boards_concept?.length || overview?.latest_boards_industry?.length) ? (
              <div ref={quadChartRef} style={{ height: 290 }} />
            ) : (
              <Empty description="暂无板块排行数据" style={{ padding: '60px 0' }} />
            )}
          </Card>
        </Col>
      </Row>

      <Row gutter={[12, 12]} style={{ marginTop: 12 }}>
        <Col xs={24} xl={10}>
          <Card size="small" title="概念板块涨幅 Top 10" className="terminal-card">
            {overview?.latest_boards_concept?.length ? (
              <div ref={top10ChartRef} style={{ height: 310 }} />
            ) : (
              <Empty description="暂无概念榜数据" style={{ padding: '70px 0' }} />
            )}
          </Card>
        </Col>
        <Col xs={24} xl={14}>
          <Card
            size="small"
            title="主线热点生命周期追踪（跨日计算 · 双击板块下钻成分股）"
            className="terminal-card"
          >
            <Table
              rowKey={(r) => `${r.board_type}-${r.board_name}`}
              size="small"
              dataSource={(overview?.hotspots ?? []).slice(0, 15)}
              columns={hotspotCols}
              pagination={false}
              scroll={{ y: 270 }}
              onRow={(rec) => ({
                style: { cursor: 'pointer' },
                onDoubleClick: () => openBoardDrawer(rec.board_name, rec.board_type),
              })}
            />
          </Card>
        </Col>
      </Row>
    </div>
  );
};
