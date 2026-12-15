import React, { useEffect, useState } from 'react';
import { Drawer, Table, Tag, message } from 'antd';
import type { ColumnsType } from 'antd/es/table';
import { useAppStore } from '../stores/useAppStore';
import { api } from '../services/api';
import type { BoardMemberRow } from '../types';

export const BoardMembersDrawer: React.FC = () => {
  const { boardDrawer, closeBoardDrawer, openStockDrawer } = useAppStore();
  const [loading, setLoading] = useState(false);
  const [rows, setRows] = useState<BoardMemberRow[]>([]);

  useEffect(() => {
    if (!boardDrawer) return;
    setLoading(true);
    setRows([]);
    api
      .getBoardMembers(boardDrawer.boardName, boardDrawer.boardType)
      .then(setRows)
      .catch((e) => message.error(`加载板块成分股失败：${String(e)}`))
      .finally(() => setLoading(false));
  }, [boardDrawer]);

  const columns: ColumnsType<BoardMemberRow> = [
    { title: '代码', dataIndex: 'code', width: 90 },
    { title: '名称', dataIndex: 'name', width: 110 },
    {
      title: '现价',
      dataIndex: 'price',
      align: 'right',
      width: 90,
      render: (v: number) => <span className="num">{v.toFixed(2)}</span>,
    },
    {
      title: '涨跌幅%',
      dataIndex: 'pct',
      align: 'right',
      width: 100,
      sorter: (a, b) => a.pct - b.pct,
      defaultSortOrder: 'descend',
      render: (v: number) => (
        <span className={`num ${v > 0 ? 'stock-up' : v < 0 ? 'stock-down' : ''}`}>
          {v >= 0 ? `+${v.toFixed(2)}%` : `${v.toFixed(2)}%`}
        </span>
      ),
    },
    {
      title: '主力净额(亿)',
      dataIndex: 'main_net',
      align: 'right',
      width: 120,
      sorter: (a, b) => (a.main_net ?? 0) - (b.main_net ?? 0),
      render: (v?: number | null) =>
        v !== undefined && v !== null ? (
          <span className={`num ${v > 0 ? 'stock-up' : v < 0 ? 'stock-down' : ''}`}>
            {(v / 1e8).toFixed(2)}
          </span>
        ) : (
          '--'
        ),
    },
    {
      title: '成交额(亿)',
      dataIndex: 'amount',
      align: 'right',
      width: 110,
      sorter: (a, b) => a.amount - b.amount,
      render: (v: number) => <span className="num">{(v / 1e8).toFixed(2)}</span>,
    },
    {
      title: '换手%',
      dataIndex: 'turnover',
      align: 'right',
      width: 90,
      render: (v?: number | null) => <span className="num">{v ? v.toFixed(2) : '--'}</span>,
    },
  ];

  return (
    <Drawer
      open={Boolean(boardDrawer)}
      onClose={closeBoardDrawer}
      width={780}
      title={
        boardDrawer && (
          <span>
            板块成分下钻 · {boardDrawer.boardName}{' '}
            <Tag color={boardDrawer.boardType === '概念' ? 'gold' : 'cyan'}>
              {boardDrawer.boardType}
            </Tag>
            <span style={{ fontSize: 12, color: 'var(--text-muted)', marginLeft: 8 }}>
              点击个股行可查看K线
            </span>
          </span>
        )
      }
    >
      <Table
        rowKey="code"
        size="small"
        loading={loading}
        dataSource={rows}
        columns={columns}
        pagination={{ pageSize: 20, showSizeChanger: true }}
        onRow={(record) => ({
          style: { cursor: 'pointer' },
          onClick: () => openStockDrawer({ code: record.code, name: record.name }),
        })}
      />
    </Drawer>
  );
};
