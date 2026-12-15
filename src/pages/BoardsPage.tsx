import React, { useEffect, useState } from 'react';
import { Card, Input, Select, Space, Table, Tabs, Tag, message } from 'antd';
import type { ColumnsType } from 'antd/es/table';
import { api } from '../services/api';
import { useAppStore } from '../stores/useAppStore';
import type {
  ConceptRankMatrix,
  ConceptRankMatrixRow,
  DailyBoardRow,
  GainMatrix,
  GainMatrixRow,
  HotspotTrackRow,
} from '../types';

export const BoardsPage: React.FC = () => {
  const { openBoardDrawer } = useAppStore();
  const [dates, setDates] = useState<string[]>([]);
  const [selectedDate, setSelectedDate] = useState<string | undefined>(undefined);
  const [boards, setBoards] = useState<DailyBoardRow[]>([]);
  const [hotspots, setHotspots] = useState<HotspotTrackRow[]>([]);
  const [rankMatrix, setRankMatrix] = useState<ConceptRankMatrix>({ dates: [], rows: [] });
  const [gainMatrix, setGainMatrix] = useState<GainMatrix>({ dates: [], rows: [] });
  const [keyword, setKeyword] = useState('');
  const [loading, setLoading] = useState(false);

  const loadAll = async (dt?: string) => {
    setLoading(true);
    try {
      const [dList, bRows, hRows, rm, gm] = await Promise.all([
        api.listBoardDates(),
        api.listBoards(dt),
        api.getHotspots(),
        api.getConceptRankMatrix(),
        api.getGainMatrix(),
      ]);
      setDates(dList);
      setBoards(bRows);
      setHotspots(hRows);
      setRankMatrix(rm);
      setGainMatrix(gm);
    } catch (e) {
      message.error(`加载板块数据失败：${String(e)}`);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    loadAll();
  }, []);

  const kw = keyword.trim().toLowerCase();

  const rankCols: ColumnsType<ConceptRankMatrixRow> = [
    {
      title: '板块名称',
      dataIndex: 'board_name',
      fixed: 'left',
      width: 140,
      render: (v: string) => <span style={{ fontWeight: 600 }}>{v}</span>,
    },
    {
      title: '上榜次数',
      dataIndex: 'hit_count',
      align: 'right',
      width: 90,
      sorter: (a, b) => a.hit_count - b.hit_count,
    },
    {
      title: '最好排名',
      dataIndex: 'best_rank',
      align: 'right',
      width: 90,
      render: (v: number) => <Tag color={v <= 3 ? 'red' : 'default'}>#{v}</Tag>,
    },
    {
      title: '平均排名',
      dataIndex: 'avg_rank',
      align: 'right',
      width: 90,
      render: (v: number) => <span className="num">{v.toFixed(1)}</span>,
    },
    {
      title: '较上日',
      dataIndex: 'prev_diff_text',
      align: 'center',
      width: 95,
      render: (t: string) => (
        <span
          style={{ fontWeight: 600 }}
          className={
            t.startsWith('▲') ? 'stock-up' : t.startsWith('▼') ? 'stock-down' : ''
          }
        >
          {t}
        </span>
      ),
    },
    ...rankMatrix.dates.map((d, idx) => ({
      title: d.slice(5),
      key: `d_${d}`,
      align: 'center' as const,
      width: 78,
      render: (_: unknown, r: ConceptRankMatrixRow) => {
        const rk = r.ranks_by_date[idx];
        if (!rk) return <span style={{ color: 'var(--text-muted)' }}>—</span>;
        return (
          <Tag color={rk <= 3 ? 'volcano' : 'default'} className="num">
            {rk}
          </Tag>
        );
      },
    })),
  ];

  const hotspotCols: ColumnsType<HotspotTrackRow> = [
    { title: '板块名称', dataIndex: 'board_name', width: 140, render: (v) => <b>{v}</b> },
    {
      title: '类型',
      dataIndex: 'board_type',
      width: 80,
      render: (t: string) => <Tag color={t === '概念' ? 'gold' : 'cyan'}>{t}</Tag>,
    },
    {
      title: '主线阶段',
      dataIndex: 'stage',
      width: 110,
      render: (s: string) => (
        <Tag
          color={
            s === '加速/主升'
              ? 'red'
              : s === '发酵'
                ? 'cyan'
                : s === '异动/启动'
                  ? 'blue'
                  : s === '分歧'
                    ? 'orange'
                    : 'default'
          }
        >
          {s}
        </Tag>
      ),
    },
    {
      title: '连续上榜',
      dataIndex: 'consecutive_days',
      align: 'right',
      width: 90,
      sorter: (a, b) => a.consecutive_days - b.consecutive_days,
      render: (v: number) => <span className="num">{v} 天</span>,
    },
    {
      title: '累计次数',
      dataIndex: 'total_hits',
      align: 'right',
      width: 90,
      sorter: (a, b) => a.total_hits - b.total_hits,
    },
    {
      title: '最佳排名',
      dataIndex: 'best_rank',
      align: 'right',
      width: 90,
      render: (v: number) => <span className="num">#{v}</span>,
    },
    { title: '首次上榜日', dataIndex: 'first_date', width: 110 },
    { title: '最近上榜日', dataIndex: 'last_date', width: 110 },
    {
      title: '较上日变化',
      dataIndex: 'rank_change_text',
      width: 100,
      render: (t: string) => (
        <span className={t.startsWith('▲') ? 'stock-up' : t.startsWith('▼') ? 'stock-down' : ''}>
          {t}
        </span>
      ),
    },
  ];

  const detailCols: ColumnsType<DailyBoardRow> = [
    { title: '数据日期', dataIndex: 'trade_date', width: 110 },
    {
      title: '类型',
      dataIndex: 'board_type',
      width: 80,
      render: (t: string) => <Tag color={t === '概念' ? 'gold' : 'cyan'}>{t}</Tag>,
    },
    {
      title: '排名',
      dataIndex: 'rank',
      align: 'center',
      width: 75,
      render: (v: number) => <Tag color={v <= 3 ? 'red' : 'default'}>{v}</Tag>,
    },
    { title: '板块名称', dataIndex: 'board_name', width: 150, render: (v) => <b>{v}</b> },
    {
      title: '涨跌幅%',
      dataIndex: 'pct',
      align: 'right',
      width: 100,
      sorter: (a, b) => a.pct - b.pct,
      render: (v: number) => (
        <span className={`num ${v > 0 ? 'stock-up' : v < 0 ? 'stock-down' : ''}`}>
          {v >= 0 ? `+${v.toFixed(2)}%` : `${v.toFixed(2)}%`}
        </span>
      ),
    },
    {
      title: '成交额(亿)',
      dataIndex: 'amount',
      align: 'right',
      width: 110,
      render: (v: number) => <span className="num">{(v / 1e8).toFixed(2)}</span>,
    },
    { title: '数据源', dataIndex: 'data_source', width: 140 },
  ];

  const gainCols: ColumnsType<GainMatrixRow> = [
    {
      title: '类型',
      dataIndex: 'board_type',
      fixed: 'left',
      width: 80,
      render: (t: string) => <Tag color={t === '概念' ? 'gold' : 'cyan'}>{t}</Tag>,
    },
    { title: '板块名称', dataIndex: 'board_name', fixed: 'left', width: 140 },
    ...gainMatrix.dates.map((d, idx) => ({
      title: d.slice(5),
      key: `g_${d}`,
      align: 'right' as const,
      width: 88,
      render: (_: unknown, r: GainMatrixRow) => {
        const g = r.gains_by_date[idx];
        if (g === null || g === undefined) return <span style={{ color: 'var(--text-muted)' }}>—</span>;
        return (
          <span className={`num ${g > 0 ? 'stock-up' : g < 0 ? 'stock-down' : ''}`}>
            {g >= 0 ? `+${g.toFixed(2)}%` : `${g.toFixed(2)}%`}
          </span>
        );
      },
    })),
  ];

  return (
    <Card
      className="terminal-card"
      title="板块与热点追踪（双击任意板块行下钻查看实时成分股）"
      extra={
        <Space>
          <Input.Search
            allowClear
            placeholder="过滤板块名称…"
            style={{ width: 200 }}
            value={keyword}
            onChange={(e) => setKeyword(e.target.value)}
          />
          <Select
            allowClear
            placeholder="全部日期"
            style={{ width: 140 }}
            value={selectedDate}
            onChange={(v) => {
              setSelectedDate(v);
              api.listBoards(v).then(setBoards);
            }}
            options={dates.map((d) => ({ label: d, value: d }))}
          />
        </Space>
      }
    >
      <Tabs
        items={[
          {
            key: 'rank_matrix',
            label: '概念排名对比',
            children: (
              <Table
                rowKey="board_name"
                size="small"
                loading={loading}
                dataSource={rankMatrix.rows.filter((r) =>
                  kw ? r.board_name.toLowerCase().includes(kw) : true
                )}
                columns={rankCols}
                scroll={{ x: 'max-content', y: 540 }}
                pagination={{ pageSize: 30, showSizeChanger: true }}
                onRow={(rec) => ({
                  style: { cursor: 'pointer' },
                  onDoubleClick: () => openBoardDrawer(rec.board_name, '概念'),
                })}
              />
            ),
          },
          {
            key: 'hotspots',
            label: '热点主线生命周期',
            children: (
              <Table
                rowKey={(r) => `${r.board_type}-${r.board_name}`}
                size="small"
                loading={loading}
                dataSource={hotspots.filter((r) =>
                  kw ? r.board_name.toLowerCase().includes(kw) : true
                )}
                columns={hotspotCols}
                scroll={{ y: 540 }}
                pagination={{ pageSize: 30, showSizeChanger: true }}
                onRow={(rec) => ({
                  style: { cursor: 'pointer' },
                  onDoubleClick: () => openBoardDrawer(rec.board_name, rec.board_type),
                })}
              />
            ),
          },
          {
            key: 'board_details',
            label: '板块明细榜',
            children: (
              <Table
                rowKey={(r) => `${r.trade_date}-${r.board_type}-${r.board_name}`}
                size="small"
                loading={loading}
                dataSource={boards.filter((r) =>
                  kw ? r.board_name.toLowerCase().includes(kw) : true
                )}
                columns={detailCols}
                scroll={{ y: 540 }}
                pagination={{ pageSize: 30, showSizeChanger: true }}
                onRow={(rec) => ({
                  style: { cursor: 'pointer' },
                  onDoubleClick: () => openBoardDrawer(rec.board_name, rec.board_type),
                })}
              />
            ),
          },
          {
            key: 'gain_matrix',
            label: '涨幅横向对比',
            children: (
              <Table
                rowKey={(r) => `${r.board_type}-${r.board_name}`}
                size="small"
                loading={loading}
                dataSource={gainMatrix.rows.filter((r) =>
                  kw ? r.board_name.toLowerCase().includes(kw) : true
                )}
                columns={gainCols}
                scroll={{ x: 'max-content', y: 540 }}
                pagination={{ pageSize: 30, showSizeChanger: true }}
                onRow={(rec) => ({
                  style: { cursor: 'pointer' },
                  onDoubleClick: () => openBoardDrawer(rec.board_name, rec.board_type),
                })}
              />
            ),
          },
        ]}
      />
    </Card>
  );
};
