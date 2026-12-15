import React, { useEffect, useState } from 'react';
import {
  Drawer,
  Row,
  Col,
  Progress,
  Descriptions,
  Tag,
  Button,
  Space,
  Select,
  Spin,
  Alert,
  message,
} from 'antd';
import { StarOutlined } from '@ant-design/icons';
import { useAppStore } from '../stores/useAppStore';
import { api } from '../services/api';
import type { KlineBar, WatchlistGroup } from '../types';
import { KlineChart } from './KlineChart';

export const StockDetailDrawer: React.FC = () => {
  const { stockDrawer, closeStockDrawer, settings } = useAppStore();
  const [klines, setKlines] = useState<KlineBar[]>([]);
  const [klineSource, setKlineSource] = useState('');
  const [loading, setLoading] = useState(false);
  const [groups, setGroups] = useState<WatchlistGroup[]>([]);
  const [targetGroupId, setTargetGroupId] = useState<number | undefined>(undefined);

  useEffect(() => {
    if (!stockDrawer) return;
    setLoading(true);
    setKlines([]);
    Promise.all([
      api.getStockDetail(stockDrawer.code, stockDrawer.name),
      api.listWatchlistGroups(),
    ])
      .then(([detail, grps]) => {
        setKlines(detail.klines);
        setKlineSource(detail.kline_source);
        setGroups(grps);
        if (grps.length > 0) setTargetGroupId(grps[0].id);
      })
      .catch((e) => message.error(`加载行情详情失败：${String(e)}`))
      .finally(() => setLoading(false));
  }, [stockDrawer]);

  const handleAddWatchlist = async () => {
    if (!stockDrawer || !targetGroupId) return;
    const price = stockDrawer.row?.price ?? klines[klines.length - 1]?.close ?? 0;
    const pct = stockDrawer.row?.pct ?? null;
    try {
      await api.addWatchlistItem(
        targetGroupId,
        stockDrawer.code,
        stockDrawer.name,
        price,
        pct,
        stockDrawer.row?.best_board ? `题材:${stockDrawer.row.best_board}` : ''
      );
      message.success(`已将 ${stockDrawer.name}(${stockDrawer.code}) 加入自选观察池`);
    } catch (e) {
      message.error(`加入自选失败：${String(e)}`);
    }
  };

  const r = stockDrawer?.row;
  const dark = settings?.theme !== 'light';

  const factorBars = r
    ? [
        { label: '题材热度', val: r.f_theme, color: '#f59e0b' },
        { label: '主力资金', val: r.f_flow, color: '#f04438' },
        { label: r.pattern_id ? '形态评分' : '趋势强度', val: r.f_trend, color: '#38bdf8' },
        { label: '估值质量', val: r.f_quality, color: '#16a34a' },
        { label: '风险安全', val: r.f_risk, color: '#a855f7' },
      ]
    : [];

  return (
    <Drawer
      open={Boolean(stockDrawer)}
      onClose={closeStockDrawer}
      width={1060}
      destroyOnClose
      title={
        stockDrawer && (
          <Space size={12} wrap>
            <span style={{ fontSize: 18, fontWeight: 700 }}>
              {stockDrawer.name} <span className="num">({stockDrawer.code})</span>
            </span>
            {r && (
              <>
                <span className={`num ${r.pct > 0 ? 'stock-up' : r.pct < 0 ? 'stock-down' : ''}`}>
                  ¥{r.price.toFixed(2)} ({r.pct >= 0 ? `+${r.pct.toFixed(2)}%` : `${r.pct.toFixed(2)}%`})
                </span>
                <Tag color="gold" className="num">
                  综合分 {r.score.toFixed(1)}
                </Tag>
                {r.pattern_name && <Tag color="volcano">{r.pattern_name}</Tag>}
              </>
            )}
            {klineSource && <Tag color="blue">{klineSource}</Tag>}
          </Space>
        )
      }
      extra={
        <Space>
          <Select
            size="small"
            style={{ width: 120 }}
            value={targetGroupId}
            onChange={setTargetGroupId}
            options={groups.map((g) => ({ label: g.name, value: g.id }))}
          />
          <Button type="primary" size="small" icon={<StarOutlined />} onClick={handleAddWatchlist}>
            加入自选池
          </Button>
        </Space>
      }
    >
      <Row gutter={16}>
        {r && (
          <Col xs={24} lg={8}>
            <div className="terminal-card" style={{ padding: 14, marginBottom: 12 }}>
              <div style={{ fontWeight: 600, marginBottom: 10 }}>五维量化评分</div>
              {factorBars.map((fb) => (
                <div key={fb.label} style={{ marginBottom: 8 }}>
                  <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 12 }}>
                    <span>{fb.label}</span>
                    <span className="num" style={{ fontWeight: 600 }}>
                      {Math.round(fb.val)}
                    </span>
                  </div>
                  <Progress
                    percent={Math.min(100, Math.round(fb.val))}
                    showInfo={false}
                    strokeColor={fb.color}
                    size="small"
                  />
                </div>
              ))}
            </div>

            <Descriptions
              bordered
              size="small"
              column={1}
              labelStyle={{ width: 110 }}
              contentStyle={{ textAlign: 'right' }}
            >
              <Descriptions.Item label="主力净额">
                <span className={`num ${r.main_net > 0 ? 'stock-up' : 'stock-down'}`}>
                  {(r.main_net / 1e8).toFixed(2)} 亿
                </span>
              </Descriptions.Item>
              <Descriptions.Item label="主力净占比">
                <span className="num">{r.main_ratio.toFixed(2)}%</span>
              </Descriptions.Item>
              <Descriptions.Item label="5日主力累计">
                <span className={`num ${r.flow_5d > 0 ? 'stock-up' : 'stock-down'}`}>
                  {(r.flow_5d / 1e8).toFixed(2)} 亿（{r.flow_days_up}/5红）
                </span>
              </Descriptions.Item>
              <Descriptions.Item label="流通市值">
                <span className="num">{(r.float_cap / 1e8).toFixed(1)} 亿</span>
              </Descriptions.Item>
              <Descriptions.Item label="换手 / 成交额">
                <span className="num">
                  {r.turnover.toFixed(2)}% / {(r.amount / 1e8).toFixed(2)} 亿
                </span>
              </Descriptions.Item>
              <Descriptions.Item label="PE / PB">
                <span className="num">
                  {r.pe ? r.pe.toFixed(1) : '-'} / {r.pb ? r.pb.toFixed(2) : '-'}
                </span>
              </Descriptions.Item>
              <Descriptions.Item label="5日 / 60日涨幅">
                <span className="num">
                  {r.gain_5d.toFixed(1)}% / {r.gain_60d.toFixed(1)}%
                </span>
              </Descriptions.Item>
              <Descriptions.Item label="距60日高点 / RSI">
                <span className="num">
                  {r.dist_high_60d.toFixed(1)}% / {r.rsi14 ? r.rsi14.toFixed(0) : '-'}
                </span>
              </Descriptions.Item>
            </Descriptions>
          </Col>
        )}

        <Col xs={24} lg={r ? 16 : 24}>
          <div className="terminal-card" style={{ padding: 14 }}>
            {loading ? (
              <div style={{ height: 380, display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
                <Spin tip="加载前复权日K线…" />
              </div>
            ) : klines.length > 0 ? (
              <KlineChart klines={klines} annotation={r?.annotation} dark={dark} height={410} />
            ) : (
              <Alert type="warning" message="暂无该标的历史日 K 数据" />
            )}
          </div>

          {r?.reason && (
            <div className="terminal-card" style={{ padding: 14, marginTop: 12 }}>
              <div style={{ fontWeight: 600, marginBottom: 6 }}>入选逻辑与量化归因</div>
              <div style={{ color: 'var(--text-secondary)', lineHeight: 1.7 }}>{r.reason}</div>
              {r.signals?.length > 0 && (
                <div style={{ marginTop: 8 }}>
                  {r.signals.map((s) => (
                    <Tag key={s} color="red">
                      {s}
                    </Tag>
                  ))}
                </div>
              )}
            </div>
          )}
        </Col>
      </Row>
    </Drawer>
  );
};
