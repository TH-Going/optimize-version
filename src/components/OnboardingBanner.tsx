import React, { useState } from 'react';
import { Alert, Button, Space, message } from 'antd';
import { ExperimentOutlined, FolderOpenOutlined, ThunderboltOutlined } from '@ant-design/icons';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { api } from '../services/api';
import { useAppStore } from '../stores/useAppStore';

export const OnboardingBanner: React.FC = () => {
  const [busy, setBusy] = useState(false);
  const { loadOverview, setDailyRunning } = useAppStore();

  const handleLoadSample = async () => {
    setBusy(true);
    try {
      const res = await api.importSampleData();
      message.success(res.message);
      await loadOverview();
    } catch (e) {
      message.error(`载入样例失败：${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleImportOldExcel = async () => {
    try {
      const selected = await openDialog({
        multiple: false,
        filters: [{ name: 'Excel 工作簿', extensions: ['xlsx', 'xls'] }],
      });
      if (!selected || typeof selected !== 'string') return;
      setBusy(true);
      const res = await api.importLegacyExcel(selected);
      message.success(res.message);
      await loadOverview();
    } catch (e) {
      message.error(`导入失败：${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleFetchLive = async () => {
    setBusy(true);
    setDailyRunning(true);
    try {
      const msg = await api.runDailyPipeline('all', false);
      message.success(`采集完成：${msg}`);
      await loadOverview();
    } catch (e) {
      message.error(`在线采集失败：${String(e)}`);
    } finally {
      setBusy(false);
      setDailyRunning(false);
    }
  };

  return (
    <Alert
      type="info"
      showIcon
      style={{
        marginBottom: 16,
        borderRadius: 10,
        border: '1px solid rgba(56, 189, 248, 0.35)',
      }}
      message="欢迎使用「五行智能选股 2.0」—— 当前本地数据库尚未导入历史复盘记录"
      description={
        <div style={{ marginTop: 6 }}>
          <div style={{ marginBottom: 10, color: 'var(--text-secondary)' }}>
            您可以立即载入随包内置的样例工作簿预览全部复盘图表，或导入您原有的「板块每日记录.xlsx」，也可直接拉取今日最新实时行情。
          </div>
          <Space wrap>
            <Button
              type="primary"
              icon={<ExperimentOutlined />}
              loading={busy}
              onClick={handleLoadSample}
            >
              一键载入内置样例数据体验
            </Button>
            <Button
              icon={<FolderOpenOutlined />}
              loading={busy}
              onClick={handleImportOldExcel}
            >
              导入旧版 板块每日记录.xlsx
            </Button>
            <Button
              icon={<ThunderboltOutlined />}
              loading={busy}
              onClick={handleFetchLive}
            >
              立即拉取今日在线行情闭环
            </Button>
          </Space>
        </div>
      }
    />
  );
};
