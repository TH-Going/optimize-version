import React, { useEffect, useState } from 'react';
import {
  Button,
  Card,
  Input,
  Modal,
  Popconfirm,
  Select,
  Space,
  Table,
  Tag,
  message,
} from 'antd';
import type { ColumnsType } from 'antd/es/table';
import {
  DeleteOutlined,
  ExportOutlined,
  PlusOutlined,
  SyncOutlined,
} from '@ant-design/icons';
import { api } from '../services/api';
import { useAppStore } from '../stores/useAppStore';
import type { WatchlistGroup, WatchlistItem } from '../types';

export const WatchlistPage: React.FC = () => {
  const { openStockDrawer } = useAppStore();
  const [groups, setGroups] = useState<WatchlistGroup[]>([]);
  const [selectedGroup, setSelectedGroup] = useState<number | undefined>(undefined);
  const [items, setItems] = useState<WatchlistItem[]>([]);
  const [loading, setLoading] = useState(false);
  const [refreshing, setRefreshing] = useState(false);

  const [addModalOpen, setAddModalOpen] = useState(false);
  const [newCode, setNewCode] = useState('');
  const [newNote, setNewNote] = useState('');
  const [newGroupName, setNewGroupName] = useState('');
  const [groupModalOpen, setGroupModalOpen] = useState(false);

  const loadAll = async (gid?: number) => {
    setLoading(true);
    try {
      const [gList, iList] = await Promise.all([
        api.listWatchlistGroups(),
        api.listWatchlistItems(gid),
      ]);
      setGroups(gList);
      setItems(iList);
    } catch (e) {
      message.error(`加载自选观察池失败：${String(e)}`);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    loadAll(selectedGroup);
  }, [selectedGroup]);

  const handleRefreshQuotes = async () => {
    setRefreshing(true);
    try {
      const cnt = await api.refreshWatchlistQuotes();
      message.success(`已刷新行情（全市场 ${cnt} 只），自选盈亏已更新`);
      await loadAll(selectedGroup);
    } catch (e) {
      message.error(`刷新行情失败：${String(e)}`);
    } finally {
      setRefreshing(false);
    }
  };

  const handleExportEbk = async () => {
    if (!items.length) {
      message.warning('当前分组暂无自选标的');
      return;
    }
    const gname =
      groups.find((g) => g.id === selectedGroup)?.name || '自选观察池';
    const path = await api.exportTdxEbk(
      items.map((i) => i.code),
      `自选_${gname}_${new Date().toISOString().slice(0, 10)}`
    );
    message.success(`已导出通达信板块文件：${path}`);
  };

  const handleAddManual = async () => {
    const code = newCode.trim().padStart(6, '0');
    if (!/^\d{6}$/.test(code)) {
      message.warning('请输入 6 位数字股票代码');
      return;
    }
    const gid = selectedGroup ?? groups[0]?.id;
    if (!gid) return;
    await api.addWatchlistItem(gid, code, code, 0, null, newNote.trim());
    setAddModalOpen(false);
    setNewCode('');
    setNewNote('');
    await loadAll(selectedGroup);
    message.success('已添加到观察池，可点击“刷新最新行情”同步名称与现价');
  };

  const cols: ColumnsType<WatchlistItem> = [
    {
      title: '分组',
      dataIndex: 'group_name',
      width: 100,
      render: (v: string) => <Tag color="blue">{v}</Tag>,
    },
    { title: '代码', dataIndex: 'code', width: 85 },
    { title: '名称', dataIndex: 'name', width: 100, render: (v) => <b>{v}</b> },
    {
      title: '加入价',
      dataIndex: 'added_price',
      align: 'right',
      width: 85,
      render: (v: number) => <span className="num">{v > 0 ? v.toFixed(2) : '--'}</span>,
    },
    {
      title: '最新价',
      dataIndex: 'current_price',
      align: 'right',
      width: 85,
      render: (v?: number | null) => <span className="num">{v ? v.toFixed(2) : '--'}</span>,
    },
    {
      title: '当日涨跌%',
      dataIndex: 'current_pct',
      align: 'right',
      width: 95,
      render: (v?: number | null) =>
        v !== null && v !== undefined ? (
          <span className={`num ${v > 0 ? 'stock-up' : v < 0 ? 'stock-down' : ''}`}>
            {v >= 0 ? `+${v.toFixed(2)}%` : `${v.toFixed(2)}%`}
          </span>
        ) : (
          '--'
        ),
    },
    {
      title: '跟踪收益%',
      dataIndex: 'since_add_pct',
      align: 'right',
      width: 95,
      sorter: (a, b) => (a.since_add_pct ?? -999) - (b.since_add_pct ?? -999),
      render: (v?: number | null) =>
        v !== null && v !== undefined ? (
          <span className={`num ${v > 0 ? 'stock-up' : v < 0 ? 'stock-down' : ''}`}>
            {v >= 0 ? `+${v.toFixed(2)}%` : `${v.toFixed(2)}%`}
          </span>
        ) : (
          '--'
        ),
    },
    { title: '加入日期', dataIndex: 'added_date', width: 105 },
    {
      title: '跟踪备注（失焦保存）',
      dataIndex: 'note',
      render: (v: string, r) => (
        <Input
          size="small"
          defaultValue={v}
          onBlur={async (e) => {
            if (e.target.value !== v) {
              await api.updateWatchlistNote(r.id, e.target.value);
              message.success('备注已更新');
            }
          }}
        />
      ),
    },
    {
      title: '操作',
      key: 'ops',
      width: 80,
      render: (_, r) => (
        <Popconfirm
          title="移出观察池？"
          onConfirm={async () => {
            await api.removeWatchlistItem(r.id);
            await loadAll(selectedGroup);
          }}
        >
          <Button size="small" danger type="text" icon={<DeleteOutlined />} />
        </Popconfirm>
      ),
    },
  ];

  return (
    <>
      <Card
        className="terminal-card"
        title="自选观察池与跟踪管理（双击查看K线）"
        extra={
          <Space wrap>
            <Select
              allowClear
              placeholder="全部分组"
              style={{ width: 150 }}
              value={selectedGroup}
              onChange={setSelectedGroup}
              options={groups.map((g) => ({
                label: `${g.name} (${g.item_count})`,
                value: g.id,
              }))}
            />
            <Button size="small" icon={<PlusOutlined />} onClick={() => setGroupModalOpen(true)}>
              新建分组
            </Button>
            <Button size="small" icon={<PlusOutlined />} onClick={() => setAddModalOpen(true)}>
              手工加股
            </Button>
            <Button
              size="small"
              icon={<SyncOutlined spin={refreshing} />}
              loading={refreshing}
              onClick={handleRefreshQuotes}
            >
              刷新最新行情
            </Button>
            <Button size="small" type="primary" icon={<ExportOutlined />} onClick={handleExportEbk}>
              导出通达信 .ebk
            </Button>
          </Space>
        }
      >
        <Table
          rowKey="id"
          size="small"
          loading={loading}
          dataSource={items}
          columns={cols}
          pagination={{ pageSize: 30 }}
          onRow={(rec) => ({
            style: { cursor: 'pointer' },
            onDoubleClick: () => openStockDrawer({ code: rec.code, name: rec.name }),
          })}
        />
      </Card>

      <Modal
        open={addModalOpen}
        title="手工添加观察标的"
        onCancel={() => setAddModalOpen(false)}
        onOk={handleAddManual}
      >
        <Space direction="vertical" style={{ width: '100%' }}>
          <Input
            placeholder="6位股票代码（如 600519）"
            value={newCode}
            onChange={(e) => setNewCode(e.target.value)}
          />
          <Input
            placeholder="观察备注（可选）"
            value={newNote}
            onChange={(e) => setNewNote(e.target.value)}
          />
        </Space>
      </Modal>

      <Modal
        open={groupModalOpen}
        title="新建自选分组"
        onCancel={() => setGroupModalOpen(false)}
        onOk={async () => {
          if (!newGroupName.trim()) return;
          await api.createWatchlistGroup(newGroupName.trim());
          setNewGroupName('');
          setGroupModalOpen(false);
          await loadAll(selectedGroup);
        }}
      >
        <Input
          placeholder="分组名称"
          value={newGroupName}
          onChange={(e) => setNewGroupName(e.target.value)}
        />
      </Modal>
    </>
  );
};
