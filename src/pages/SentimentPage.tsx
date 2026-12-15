import React, { useEffect, useState } from 'react';
import {
  Button,
  Card,
  Form,
  InputNumber,
  Modal,
  Select,
  Space,
  Table,
  Tabs,
  Tag,
  Tooltip,
  message,
} from 'antd';
import type { ColumnsType } from 'antd/es/table';
import { EditOutlined, LockOutlined, UnlockOutlined } from '@ant-design/icons';
import { api } from '../services/api';
import { useAppStore } from '../stores/useAppStore';
import type { DailySentiment, ScreenerRunBrief, StockPickRow } from '../types';

export const SentimentPage: React.FC = () => {
  const { loadOverview, openStockDrawer } = useAppStore();
  const [sentiments, setSentiments] = useState<DailySentiment[]>([]);
  const [runs, setRuns] = useState<ScreenerRunBrief[]>([]);
  const [selectedRunId, setSelectedRunId] = useState<number | undefined>(undefined);
  const [runRows, setRunRows] = useState<StockPickRow[]>([]);
  const [editing, setEditing] = useState<DailySentiment | null>(null);
  const [form] = Form.useForm();

  const loadData = async () => {
    try {
      const [sList, rList] = await Promise.all([api.listSentiments(), api.listScreenRuns()]);
      setSentiments(sList);
      setRuns(rList);
      if (rList.length > 0 && !selectedRunId) {
        setSelectedRunId(rList[0].id);
        const rows = await api.getRunRows(rList[0].id);
        setRunRows(rows);
      }
    } catch (e) {
      message.error(`加载数据失败：${String(e)}`);
    }
  };

  useEffect(() => {
    loadData();
  }, []);

  const handleOpenEdit = (item: DailySentiment) => {
    setEditing(item);
    form.setFieldsValue({
      ...item,
      total_amount_yi: Number((item.total_amount / 1e8).toFixed(2)),
    });
  };

  const handleSaveManual = async () => {
    if (!editing) return;
    const vals = await form.validateFields();
    const next: DailySentiment = {
      ...editing,
      limit_up: vals.limit_up,
      limit_down: vals.limit_down,
      broken_board: vals.broken_board,
      max_board: vals.max_board,
      up_count: vals.up_count,
      down_count: vals.down_count,
      flat_count: vals.flat_count,
      total_amount: (vals.total_amount_yi ?? 0) * 1e8,
    };
    await api.saveManualSentiment(next);
    message.success(`${editing.trade_date} 情绪已精校并锁定`);
    setEditing(null);
    await loadData();
    await loadOverview();
  };

  const handleToggleLock = async (item: DailySentiment) => {
    await api.toggleSentimentLock(item.trade_date, !item.is_locked);
    message.success(!item.is_locked ? '已锁定（自动复盘不会覆盖该日）' : '已解锁');
    await loadData();
    await loadOverview();
  };

  const sentimentCols: ColumnsType<DailySentiment> = [
    { title: '数据日期', dataIndex: 'trade_date', width: 110, fixed: 'left' },
    {
      title: '情绪分',
      dataIndex: 'sentiment_score',
      align: 'right',
      width: 90,
      render: (v: number, r) => (
        <span>
          <b className="num">{Math.round(v)}</b> <Tag>{r.sentiment_label}</Tag>
        </span>
      ),
    },
    {
      title: '涨停',
      dataIndex: 'limit_up',
      align: 'right',
      width: 70,
      render: (v: number) => <span className="num stock-up">{v}</span>,
    },
    {
      title: '跌停',
      dataIndex: 'limit_down',
      align: 'right',
      width: 70,
      render: (v: number) => <span className="num stock-down">{v}</span>,
    },
    { title: '炸板', dataIndex: 'broken_board', align: 'right', width: 70 },
    {
      title: '炸板率',
      dataIndex: 'broken_rate',
      align: 'right',
      width: 85,
      render: (v: number) => <span className="num">{v.toFixed(1)}%</span>,
    },
    {
      title: '最高连板',
      dataIndex: 'max_board',
      align: 'right',
      width: 85,
      render: (v: number) => <Tag color="purple">{v}板</Tag>,
    },
    {
      title: '涨 / 跌 / 平',
      key: 'breadth',
      align: 'center',
      width: 150,
      render: (_, r) => (
        <span className="num">
          <span className="stock-up">{r.up_count}</span> /{' '}
          <span className="stock-down">{r.down_count}</span> / {r.flat_count}
        </span>
      ),
    },
    {
      title: '红盘占比',
      dataIndex: 'up_ratio',
      align: 'right',
      width: 85,
      render: (v: number) => <span className="num">{v.toFixed(1)}%</span>,
    },
    {
      title: '成交额(亿)',
      dataIndex: 'total_amount',
      align: 'right',
      width: 110,
      render: (v: number) => <span className="num">{(v / 1e8).toFixed(1)}</span>,
    },
    { title: '数据源', dataIndex: 'data_source', width: 140 },
    {
      title: '操作',
      key: 'ops',
      width: 130,
      fixed: 'right',
      render: (_, r) => (
        <Space size={4}>
          <Button size="small" icon={<EditOutlined />} onClick={() => handleOpenEdit(r)}>
            精校
          </Button>
          <Tooltip title={r.is_locked ? '已锁定，点击解锁' : '点击锁定防止自动任务覆盖'}>
            <Button
              size="small"
              icon={r.is_locked ? <LockOutlined /> : <UnlockOutlined />}
              type={r.is_locked ? 'primary' : 'default'}
              onClick={() => handleToggleLock(r)}
            />
          </Tooltip>
        </Space>
      ),
    },
  ];

  const archiveCols: ColumnsType<StockPickRow> = [
    { title: '#', dataIndex: 'rank', width: 50, align: 'center' },
    { title: '代码', dataIndex: 'code', width: 85 },
    { title: '名称', dataIndex: 'name', width: 100, render: (v) => <b>{v}</b> },
    {
      title: '现价',
      dataIndex: 'price',
      align: 'right',
      width: 80,
      render: (v: number) => <span className="num">{v.toFixed(2)}</span>,
    },
    {
      title: '涨幅%',
      dataIndex: 'pct',
      align: 'right',
      width: 85,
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
      width: 80,
      render: (v: number) => <Tag color="gold">{v.toFixed(1)}</Tag>,
    },
    { title: '所属题材/板块', dataIndex: 'best_board', width: 130 },
    { title: '入选理由', dataIndex: 'reason', ellipsis: true },
  ];

  return (
    <>
      <Card className="terminal-card" title="市场情绪逐日与历史选股档案">
        <Tabs
          items={[
            {
              key: 'sentiment',
              label: '情绪逐日（支持手动精校锁定）',
              children: (
                <Table
                  rowKey="trade_date"
                  size="small"
                  dataSource={sentiments}
                  columns={sentimentCols}
                  scroll={{ x: 'max-content', y: 540 }}
                  pagination={{ pageSize: 30, showSizeChanger: true }}
                />
              ),
            },
            {
              key: 'archives',
              label: '历史选股存档',
              children: (
                <div>
                  <Space style={{ marginBottom: 12 }}>
                    <span>选择历史选股批次：</span>
                    <Select
                      style={{ width: 380 }}
                      value={selectedRunId}
                      onChange={async (id) => {
                        setSelectedRunId(id);
                        setRunRows(await api.getRunRows(id));
                      }}
                      options={runs.map((r) => ({
                        label: `${r.trade_date} · ${r.mode === 'pattern' ? '形态' : '五因子'} · ${r.strategy_name} (${r.total_matched}只)`,
                        value: r.id,
                      }))}
                    />
                  </Space>
                  <Table
                    rowKey="code"
                    size="small"
                    dataSource={runRows}
                    columns={archiveCols}
                    scroll={{ y: 500 }}
                    pagination={{ pageSize: 30 }}
                    onRow={(rec) => ({
                      style: { cursor: 'pointer' },
                      onDoubleClick: () =>
                        openStockDrawer({ code: rec.code, name: rec.name, row: rec }),
                    })}
                  />
                </div>
              ),
            },
          ]}
        />
      </Card>

      <Modal
        open={Boolean(editing)}
        title={`手动精校市场情绪（${editing?.trade_date || ''}）`}
        onCancel={() => setEditing(null)}
        onOk={handleSaveManual}
        okText="保存并锁定"
      >
        <Form form={form} layout="vertical">
          <Space wrap size={12}>
            <Form.Item label="涨停家数" name="limit_up" rules={[{ required: true }]}>
              <InputNumber min={0} />
            </Form.Item>
            <Form.Item label="跌停家数" name="limit_down" rules={[{ required: true }]}>
              <InputNumber min={0} />
            </Form.Item>
            <Form.Item label="炸板家数" name="broken_board" rules={[{ required: true }]}>
              <InputNumber min={0} />
            </Form.Item>
            <Form.Item label="最高连板" name="max_board" rules={[{ required: true }]}>
              <InputNumber min={0} />
            </Form.Item>
            <Form.Item label="上涨家数" name="up_count" rules={[{ required: true }]}>
              <InputNumber min={0} />
            </Form.Item>
            <Form.Item label="下跌家数" name="down_count" rules={[{ required: true }]}>
              <InputNumber min={0} />
            </Form.Item>
            <Form.Item label="平盘家数" name="flat_count" rules={[{ required: true }]}>
              <InputNumber min={0} />
            </Form.Item>
            <Form.Item label="两市成交额(亿)" name="total_amount_yi" rules={[{ required: true }]}>
              <InputNumber min={0} step={100} />
            </Form.Item>
          </Space>
        </Form>
      </Modal>
    </>
  );
};
