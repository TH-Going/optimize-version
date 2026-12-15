import React, { useEffect, useRef, useState } from 'react';
import {
  createChart,
  ColorType,
  CrosshairMode,
  LineStyle,
  IChartApi,
  SeriesMarker,
  Time,
} from 'lightweight-charts';
import { Checkbox, Radio, Space, Tag } from 'antd';
import type { KlineBar, PatternAnnotation } from '../types';

interface Props {
  klines: KlineBar[];
  annotation?: PatternAnnotation | null;
  dark: boolean;
  height?: number;
}

function calcMA(bars: KlineBar[], n: number) {
  const out: { time: Time; value: number }[] = [];
  let sum = 0;
  for (let i = 0; i < bars.length; i++) {
    sum += bars[i].close;
    if (i >= n) sum -= bars[i - n].close;
    if (i >= n - 1) {
      out.push({ time: bars[i].date as Time, value: Number((sum / n).toFixed(2)) });
    }
  }
  return out;
}

function calcMACD(bars: KlineBar[]) {
  const k12 = 2 / 13;
  const k26 = 2 / 27;
  const k9 = 2 / 10;
  let e12 = bars[0]?.close ?? 0;
  let e26 = bars[0]?.close ?? 0;
  let dea = 0;
  const difData: { time: Time; value: number }[] = [];
  const deaData: { time: Time; value: number }[] = [];
  const histData: { time: Time; value: number; color: string }[] = [];
  for (let i = 0; i < bars.length; i++) {
    const c = bars[i].close;
    e12 = c * k12 + e12 * (1 - k12);
    e26 = c * k26 + e26 * (1 - k26);
    const dif = e12 - e26;
    dea = i === 0 ? dif : dif * k9 + dea * (1 - k9);
    const hist = (dif - dea) * 2;
    difData.push({ time: bars[i].date as Time, value: Number(dif.toFixed(3)) });
    deaData.push({ time: bars[i].date as Time, value: Number(dea.toFixed(3)) });
    histData.push({
      time: bars[i].date as Time,
      value: Number(hist.toFixed(3)),
      color: hist >= 0 ? 'rgba(240,68,56,0.75)' : 'rgba(22,163,74,0.75)',
    });
  }
  return { difData, deaData, histData };
}

export const KlineChart: React.FC<Props> = ({ klines, annotation, dark, height = 380 }) => {
  const containerRef = useRef<HTMLDivElement>(null);
  const subRef = useRef<HTMLDivElement>(null);
  const [showMA5, setShowMA5] = useState(true);
  const [showMA10, setShowMA10] = useState(true);
  const [showMA20, setShowMA20] = useState(true);
  const [showMA60, setShowMA60] = useState(false);
  const [subMode, setSubMode] = useState<'vol' | 'macd'>('vol');
  const [hoverBar, setHoverBar] = useState<KlineBar | null>(null);

  useEffect(() => {
    if (!containerRef.current || !subRef.current || klines.length === 0) return;

    const bg = dark ? '#121926' : '#ffffff';
    const text = dark ? '#8ea0b8' : '#475569';
    const grid = dark ? 'rgba(31,42,60,0.6)' : 'rgba(226,232,240,0.8)';

    const mainChart: IChartApi = createChart(containerRef.current, {
      width: containerRef.current.clientWidth,
      height: height - 110,
      layout: {
        background: { type: ColorType.Solid, color: bg },
        textColor: text,
      },
      grid: {
        vertLines: { color: grid },
        horzLines: { color: grid },
      },
      crosshair: { mode: CrosshairMode.Normal },
      rightPriceScale: { borderColor: grid },
      timeScale: { borderColor: grid, rightOffset: 4 },
    });

    const subChart: IChartApi = createChart(subRef.current, {
      width: subRef.current.clientWidth,
      height: 110,
      layout: {
        background: { type: ColorType.Solid, color: bg },
        textColor: text,
      },
      grid: {
        vertLines: { color: grid },
        horzLines: { color: grid },
      },
      crosshair: { mode: CrosshairMode.Normal },
      rightPriceScale: { borderColor: grid },
      timeScale: { borderColor: grid, visible: true, rightOffset: 4 },
    });

    const candleSeries = mainChart.addCandlestickSeries({
      upColor: '#f04438',
      downColor: '#16a34a',
      borderUpColor: '#f04438',
      borderDownColor: '#16a34a',
      wickUpColor: '#f04438',
      wickDownColor: '#16a34a',
    });

    candleSeries.setData(
      klines.map((b) => ({
        time: b.date as Time,
        open: b.open,
        high: b.high,
        low: b.low,
        close: b.close,
      }))
    );

    // 均线
    const maDefs: [boolean, number, string][] = [
      [showMA5, 5, '#f59e0b'],
      [showMA10, 10, '#38bdf8'],
      [showMA20, 20, '#a855f7'],
      [showMA60, 60, '#ec4899'],
    ];
    for (const [enabled, period, color] of maDefs) {
      if (!enabled) continue;
      const s = mainChart.addLineSeries({
        color,
        lineWidth: 1,
        priceLineVisible: false,
        lastValueVisible: false,
      });
      s.setData(calcMA(klines, period));
    }

    // 形态标注（标记点 + 支撑/压力价格线）
    if (annotation) {
      if (annotation.markers?.length) {
        const sortedMarkers: SeriesMarker<Time>[] = [...annotation.markers]
          .sort((a, b) => a.date.localeCompare(b.date))
          .map((m) => ({
            time: m.date as Time,
            position: m.position,
            color: m.color,
            shape: m.shape,
            text: m.text,
          }));
        candleSeries.setMarkers(sortedMarkers);
      }
      if (annotation.base_price) {
        candleSeries.createPriceLine({
          price: annotation.base_price,
          color: '#38bdf8',
          lineWidth: 1,
          lineStyle: LineStyle.Dashed,
          axisLabelVisible: true,
          title: '基准/支撑',
        });
      }
      if (annotation.peak_price) {
        candleSeries.createPriceLine({
          price: annotation.peak_price,
          color: '#f59e0b',
          lineWidth: 1,
          lineStyle: LineStyle.Dashed,
          axisLabelVisible: true,
          title: '高点/箱顶',
        });
      }
    }

    // 副图：成交量或 MACD
    if (subMode === 'vol') {
      const volSeries = subChart.addHistogramSeries({
        priceFormat: { type: 'volume' },
      });
      volSeries.setData(
        klines.map((b) => ({
          time: b.date as Time,
          value: b.vol,
          color: b.close >= b.open ? 'rgba(240,68,56,0.65)' : 'rgba(22,163,74,0.65)',
        }))
      );
    } else {
      const { difData, deaData, histData } = calcMACD(klines);
      const histS = subChart.addHistogramSeries({});
      histS.setData(histData);
      const difS = subChart.addLineSeries({ color: '#f59e0b', lineWidth: 1, priceLineVisible: false });
      difS.setData(difData);
      const deaS = subChart.addLineSeries({ color: '#38bdf8', lineWidth: 1, priceLineVisible: false });
      deaS.setData(deaData);
    }

    // 同步时间轴缩放滚动
    mainChart.timeScale().subscribeVisibleLogicalRangeChange((range) => {
      if (range) subChart.timeScale().setVisibleLogicalRange(range);
    });
    subChart.timeScale().subscribeVisibleLogicalRangeChange((range) => {
      if (range) mainChart.timeScale().setVisibleLogicalRange(range);
    });

    const barMap = new Map(klines.map((b) => [b.date, b]));
    mainChart.subscribeCrosshairMove((param) => {
      if (param.time) {
        const b = barMap.get(String(param.time));
        if (b) setHoverBar(b);
      }
    });

    // 默认展示最近 90 根 K 线
    const total = klines.length;
    if (total > 90) {
      mainChart.timeScale().setVisibleLogicalRange({ from: total - 90, to: total + 2 });
    } else {
      mainChart.timeScale().fitContent();
    }

    const handleResize = () => {
      if (containerRef.current && subRef.current) {
        mainChart.applyOptions({ width: containerRef.current.clientWidth });
        subChart.applyOptions({ width: subRef.current.clientWidth });
      }
    };
    window.addEventListener('resize', handleResize);

    return () => {
      window.removeEventListener('resize', handleResize);
      mainChart.remove();
      subChart.remove();
    };
  }, [klines, annotation, dark, height, showMA5, showMA10, showMA20, showMA60, subMode]);

  const activeBar = hoverBar ?? klines[klines.length - 1];

  return (
    <div>
      <div
        style={{
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          flexWrap: 'wrap',
          gap: 8,
          marginBottom: 8,
          fontSize: 12,
        }}
      >
        <Space size={8} wrap>
          <Checkbox checked={showMA5} onChange={(e) => setShowMA5(e.target.checked)}>
            <span style={{ color: '#f59e0b' }}>MA5</span>
          </Checkbox>
          <Checkbox checked={showMA10} onChange={(e) => setShowMA10(e.target.checked)}>
            <span style={{ color: '#38bdf8' }}>MA10</span>
          </Checkbox>
          <Checkbox checked={showMA20} onChange={(e) => setShowMA20(e.target.checked)}>
            <span style={{ color: '#a855f7' }}>MA20</span>
          </Checkbox>
          <Checkbox checked={showMA60} onChange={(e) => setShowMA60(e.target.checked)}>
            <span style={{ color: '#ec4899' }}>MA60</span>
          </Checkbox>
        </Space>

        <Space size={10}>
          {activeBar && (
            <span className="num" style={{ color: 'var(--text-secondary)' }}>
              {activeBar.date} · 开 {activeBar.open.toFixed(2)} 高 {activeBar.high.toFixed(2)} 低{' '}
              {activeBar.low.toFixed(2)} 收{' '}
              <b className={activeBar.close >= activeBar.open ? 'stock-up' : 'stock-down'}>
                {activeBar.close.toFixed(2)}
              </b>
            </span>
          )}
          <Radio.Group
            size="small"
            value={subMode}
            onChange={(e) => setSubMode(e.target.value)}
            optionType="button"
            options={[
              { label: '成交量', value: 'vol' },
              { label: 'MACD', value: 'macd' },
            ]}
          />
        </Space>
      </div>

      {annotation && (
        <div style={{ marginBottom: 6 }}>
          <Space size={6} wrap>
            <Tag color="gold">形态标注已叠加</Tag>
            {annotation.start_date && <Tag>起点 {annotation.start_date}</Tag>}
            {annotation.end_date && <Tag>高点/终点 {annotation.end_date}</Tag>}
            {annotation.base_price && <Tag color="cyan">支撑 {annotation.base_price.toFixed(2)}</Tag>}
            {annotation.peak_price && <Tag color="orange">压力 {annotation.peak_price.toFixed(2)}</Tag>}
          </Space>
        </div>
      )}

      <div ref={containerRef} style={{ width: '100%', borderRadius: 6, overflow: 'hidden' }} />
      <div ref={subRef} style={{ width: '100%', marginTop: 4, borderRadius: 6, overflow: 'hidden' }} />
    </div>
  );
};
