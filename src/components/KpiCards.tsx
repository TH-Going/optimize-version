import React from 'react';
import { Row, Col, Tag } from 'antd';
import { DailySentiment } from '../types';

interface Props {
  sentiment?: DailySentiment | null;
}

export const KpiCards: React.FC<Props> = ({ sentiment }) => {
  const score = sentiment?.sentiment_score ?? 0;
  const label = sentiment?.sentiment_label || '暂无';
  const diff = sentiment?.prev_score_diff;
  const scoreColor =
    score >= 65 ? '#f04438' : score >= 45 ? '#f59e0b' : score > 0 ? '#16a34a' : 'var(--text-muted)';

  const amountYi = sentiment ? (sentiment.total_amount / 1e8).toFixed(0) : '--';

  return (
    <Row gutter={[12, 12]}>
      <Col xs={24} sm={12} lg={5}>
        <div className="kpi-card">
          <div style={{ fontSize: 12, color: 'var(--text-secondary)', display: 'flex', justifyContent: 'space-between' }}>
            <span>市场情绪评分</span>
            {sentiment?.is_locked && <Tag color="purple" style={{ marginRight: 0 }}>已锁定</Tag>}
          </div>
          <div style={{ marginTop: 6, display: 'flex', alignItems: 'baseline', gap: 10 }}>
            <span className="num" style={{ fontSize: 28, fontWeight: 700, color: scoreColor }}>
              {sentiment ? Math.round(score) : '--'}
            </span>
            <span style={{ fontSize: 16, fontWeight: 600 }}>{label}</span>
          </div>
          <div style={{ marginTop: 4, fontSize: 12, color: 'var(--text-muted)' }}>
            {diff !== undefined && diff !== null
              ? `较上日 ${diff >= 0 ? `+${diff}` : diff} 分`
              : sentiment?.trade_date || '等待采集'}
          </div>
        </div>
      </Col>

      <Col xs={24} sm={12} lg={5}>
        <div className="kpi-card">
          <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>涨停 / 跌停 / 炸板</div>
          <div className="num" style={{ marginTop: 6, fontSize: 24, fontWeight: 700 }}>
            <span className="stock-up">{sentiment ? sentiment.limit_up : '--'}</span>
            <span style={{ color: 'var(--text-muted)', margin: '0 6px' }}>/</span>
            <span className="stock-down">{sentiment ? sentiment.limit_down : '--'}</span>
            <span style={{ color: 'var(--text-muted)', margin: '0 6px' }}>/</span>
            <span style={{ color: '#f59e0b' }}>{sentiment ? sentiment.broken_board : '--'}</span>
          </div>
          <div style={{ marginTop: 6, fontSize: 12, color: 'var(--text-muted)' }} className="num">
            炸板率 {sentiment ? `${sentiment.broken_rate.toFixed(1)}%` : '--'}
          </div>
        </div>
      </Col>

      <Col xs={24} sm={12} lg={4}>
        <div className="kpi-card">
          <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>最高连板</div>
          <div className="num" style={{ marginTop: 6, fontSize: 28, fontWeight: 700, color: '#a855f7' }}>
            {sentiment ? `${sentiment.max_board} 板` : '--'}
          </div>
          <div style={{ marginTop: 4, fontSize: 12, color: 'var(--text-muted)' }} className="num">
            {sentiment?.trade_date || '--'}
          </div>
        </div>
      </Col>

      <Col xs={24} sm={12} lg={5}>
        <div className="kpi-card">
          <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>市场广度（涨 / 跌）</div>
          <div className="num" style={{ marginTop: 6, fontSize: 24, fontWeight: 700 }}>
            <span className="stock-up">{sentiment ? sentiment.up_count : '--'}</span>
            <span style={{ color: 'var(--text-muted)', margin: '0 6px' }}>/</span>
            <span className="stock-down">{sentiment ? sentiment.down_count : '--'}</span>
          </div>
          <div style={{ marginTop: 6, fontSize: 12, color: 'var(--text-muted)' }} className="num">
            红盘占比 {sentiment ? `${sentiment.up_ratio.toFixed(1)}%` : '--'}（平 {sentiment?.flat_count ?? '--'}）
          </div>
        </div>
      </Col>

      <Col xs={24} sm={12} lg={5}>
        <div className="kpi-card">
          <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>两市成交额</div>
          <div className="num" style={{ marginTop: 6, fontSize: 26, fontWeight: 700 }}>
            {amountYi} <span style={{ fontSize: 14, fontWeight: 500 }}>亿</span>
          </div>
          <div style={{ marginTop: 4, fontSize: 12, color: 'var(--text-muted)' }}>
            数据源：{sentiment?.data_source || '--'}
          </div>
        </div>
      </Col>
    </Row>
  );
};
