import React, { useEffect, useState } from 'react';
import {
  Button,
  Card,
  Col,
  Collapse,
  Descriptions,
  Input,
  Row,
  Space,
  Switch,
  Table,
  Tag,
  message,
} from 'antd';
import {
  CheckCircleOutlined,
  CloseCircleOutlined,
  CloudDownloadOutlined,
  DatabaseOutlined,
  FolderOpenOutlined,
  RadarChartOutlined,
  SaveOutlined,
  SyncOutlined,
} from '@ant-design/icons';
import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog';
import { openPath, openUrl } from '@tauri-apps/plugin-opener';
import { relaunch } from '@tauri-apps/plugin-process';
import { api } from '../services/api';
import { useAppStore } from '../stores/useAppStore';
import type { AppSettings, DataSourceHealth, JobLogEntry } from '../types';

export const SettingsPage: React.FC = () => {
  const { settings, updateSettings, loadOverview, updateInfo, setUpdateInfo } = useAppStore();
  const [draft, setDraft] = useState<AppSettings | null>(null);
  const [pathsMap, setPathsMap] = useState<Record<string, string>>({});
  const [health, setHealth] = useState<DataSourceHealth | null>(null);
  const [logs, setLogs] = useState<JobLogEntry[]>([]);
  const [checkingHealth, setCheckingHealth] = useState(false);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);

  useEffect(() => {
    if (settings) setDraft({ ...settings });
  }, [settings]);

  const loadAux = async () => {
    const [p, l] = await Promise.all([api.getAppPaths(), api.listJobLogs()]);
    setPathsMap(p);
    setLogs(l);
  };

  useEffect(() => {
    loadAux();
  }, []);

  const handleSave = async () => {
    if (!draft) return;
    await updateSettings(draft);
    message.success('设置已保存并生效');
  };

  const pickDirectory = async (field: 'tdx_root' | 'client_config_dir' | 'export_dir') => {
    const picked = await openDialog({ directory: true, multiple: false });
    if (picked && typeof picked === 'string' && draft) {
      setDraft({ ...draft, [field]: picked });
    }
  };

  const handleCheckHealth = async () => {
    setCheckingHealth(true);
    try {
      const h = await api.checkDataHealth();
      setHealth(h);
    } catch (e) {
      message.error(`诊断失败：${String(e)}`);
    } finally {
      setCheckingHealth(false);
    }
  };

  const handleCheckUpdate = async () => {
    if (!draft) return;
    await updateSettings(draft);
    setCheckingUpdate(true);
    try {
      const res = await api.checkUpdate();
      setUpdateInfo(res);
      if (res.status === 'UpdateAvailable') {
        message.info(res.message);
      } else if (res.status === 'UpToDate') {
        message.success(res.message);
      } else {
        message.warning(res.message);
      }
    } catch (e) {
      message.error(`检查更新失败：${String(e)}`);
    } finally {
      setCheckingUpdate(false);
    }
  };

  const handleInstallUpdate = async () => {
    setInstallingUpdate(true);
    try {
      const msg = await api.installUpdate();
      message.success(msg);
      await relaunch();
    } catch (e) {
      message.error(`安装更新失败：${String(e)}`);
    } finally {
      setInstallingUpdate(false);
    }
  };

  if (!draft) return null;

  return (
    <Row gutter={[12, 12]}>
      {/* 左列：目录、托盘定时、GitHub 更新 */}
      <Col xs={24} xl={13}>
        <Card
          size="small"
          className="terminal-card"
          title="数据目录与常规配置"
          extra={
            <Button type="primary" size="small" icon={<SaveOutlined />} onClick={handleSave}>
              保存全部设置
            </Button>
          }
        >
          <Space direction="vertical" style={{ width: '100%' }} size={12}>
            <div>
              <div style={{ fontSize: 12, marginBottom: 4, color: 'var(--text-secondary)' }}>
                通达信安装目录（留空则自动纯在线模式运行）
              </div>
              <Space.Compact style={{ width: '100%' }}>
                <Input
                  value={draft.tdx_root}
                  placeholder="例如 D:\股票软件"
                  onChange={(e) => setDraft({ ...draft, tdx_root: e.target.value })}
                />
                <Button
                  onClick={async () => {
                    const detected = await api.detectTdxDirectory();
                    if (detected) {
                      setDraft({ ...draft, tdx_root: detected });
                      message.success(`探测到通达信目录：${detected}`);
                    } else {
                      message.info('未探测到本地通达信，系统将自动使用纯在线行情');
                    }
                  }}
                >
                  自动探测
                </Button>
                <Button icon={<FolderOpenOutlined />} onClick={() => pickDirectory('tdx_root')}>
                  浏览
                </Button>
              </Space.Compact>
            </div>

            <div>
              <div style={{ fontSize: 12, marginBottom: 4, color: 'var(--text-secondary)' }}>
                外部客户端板块目录（可选，如 CONFIG\blockstocks.txt）
              </div>
              <Space.Compact style={{ width: '100%' }}>
                <Input
                  value={draft.client_config_dir}
                  placeholder="可选，不用可留空"
                  onChange={(e) => setDraft({ ...draft, client_config_dir: e.target.value })}
                />
                <Button
                  icon={<FolderOpenOutlined />}
                  onClick={() => pickDirectory('client_config_dir')}
                >
                  浏览
                </Button>
              </Space.Compact>
            </div>

            <div>
              <div style={{ fontSize: 12, marginBottom: 4, color: 'var(--text-secondary)' }}>
                Excel 与 .ebk 默认导出目录
              </div>
              <Space.Compact style={{ width: '100%' }}>
                <Input
                  value={draft.export_dir}
                  onChange={(e) => setDraft({ ...draft, export_dir: e.target.value })}
                />
                <Button icon={<FolderOpenOutlined />} onClick={() => pickDirectory('export_dir')}>
                  浏览
                </Button>
                <Button onClick={() => openPath(draft.export_dir)}>打开</Button>
              </Space.Compact>
            </div>

            <Row gutter={12} style={{ paddingTop: 6 }}>
              <Col span={8}>
                <Space>
                  <Switch
                    checked={draft.minimize_to_tray}
                    onChange={(v) => setDraft({ ...draft, minimize_to_tray: v })}
                  />
                  <span>关闭最小化到托盘</span>
                </Space>
              </Col>
              <Col span={8}>
                <Space>
                  <Switch
                    checked={draft.auto_start}
                    onChange={(v) => setDraft({ ...draft, auto_start: v })}
                  />
                  <span>开机静默自启</span>
                </Space>
              </Col>
              <Col span={8}>
                <Space>
                  <Switch
                    checked={draft.scheduler_enabled}
                    onChange={(v) => setDraft({ ...draft, scheduler_enabled: v })}
                  />
                  <span>盘后定时复盘</span>
                  <Input
                    type="time"
                    size="small"
                    style={{ width: 96 }}
                    value={draft.scheduler_time || '16:10'}
                    onChange={(e) =>
                      setDraft({ ...draft, scheduler_time: e.target.value || '16:10' })
                    }
                  />
                </Space>
              </Col>
            </Row>
          </Space>
        </Card>

        <Card
          size="small"
          className="terminal-card"
          title="版本更新"
          style={{ marginTop: 12 }}
          extra={
            <Space>
              <Button
                size="small"
                icon={<SyncOutlined spin={checkingUpdate} />}
                loading={checkingUpdate}
                onClick={handleCheckUpdate}
              >
                检查更新
              </Button>
              {updateInfo?.status === 'UpdateAvailable' &&
                (updateInfo.can_auto_install ? (
                  <Button
                    size="small"
                    type="primary"
                    icon={<CloudDownloadOutlined />}
                    loading={installingUpdate}
                    onClick={handleInstallUpdate}
                  >
                    一键升级重启
                  </Button>
                ) : (
                  updateInfo.download_url && (
                    <Button
                      size="small"
                      type="primary"
                      icon={<CloudDownloadOutlined />}
                      onClick={() => openUrl(updateInfo.download_url!)}
                    >
                      下载新版安装包
                    </Button>
                  )
                ))}
            </Space>
          }
        >
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              flexWrap: 'wrap',
              gap: 8,
              padding: '4px 0',
            }}
          >
            <Space size={8} wrap>
              <Tag color="blue" className="num">
                当前版本 v{updateInfo?.current_version || '2.0.0'}
              </Tag>
              {updateInfo?.latest_version && (
                <Tag
                  color={updateInfo.status === 'UpdateAvailable' ? 'gold' : 'green'}
                  className="num"
                >
                  最新 {updateInfo.latest_version}
                </Tag>
              )}
              <span style={{ fontSize: 13, color: 'var(--text-secondary)' }}>
                {updateInfo?.message || '已绑定官方发布源，点击右上角即可检查更新'}
              </span>
            </Space>
          </div>

          <Collapse
            ghost
            size="small"
            style={{ marginTop: 6 }}
            items={[
              {
                key: 'net',
                label: (
                  <span style={{ fontSize: 12, color: 'var(--text-muted)' }}>
                    高级网络设置（代理 / 自定义镜像加速）
                  </span>
                ),
                children: (
                  <Row gutter={10}>
                    <Col span={12}>
                      <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginBottom: 4 }}>
                        HTTP/SOCKS 代理（可选）
                      </div>
                      <Input
                        size="small"
                        value={draft.http_proxy}
                        placeholder="如 http://127.0.0.1:7890"
                        onChange={(e) => setDraft({ ...draft, http_proxy: e.target.value })}
                      />
                    </Col>
                    <Col span={12}>
                      <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginBottom: 4 }}>
                        自定义镜像前缀（留空自动加速）
                      </div>
                      <Input
                        size="small"
                        value={draft.github_mirror_prefix}
                        placeholder="如 https://gh-proxy.com/"
                        onChange={(e) =>
                          setDraft({ ...draft, github_mirror_prefix: e.target.value })
                        }
                      />
                    </Col>
                  </Row>
                ),
              },
            ]}
          />
        </Card>
      </Col>

      {/* 右列：数据迁移、备份、诊断与日志 */}
      <Col xs={24} xl={11}>
        <Card size="small" className="terminal-card" title="数据兼容迁移与 SQLite 备份">
          <Space wrap size={10}>
            <Button
              icon={<DatabaseOutlined />}
              onClick={async () => {
                const res = await api.importSampleData();
                message.success(res.message);
                await loadOverview();
              }}
            >
              载入内置样例数据
            </Button>
            <Button
              onClick={async () => {
                const f = await openDialog({
                  multiple: false,
                  filters: [{ name: 'Excel', extensions: ['xlsx', 'xls'] }],
                });
                if (f && typeof f === 'string') {
                  const res = await api.importLegacyExcel(f);
                  message.success(res.message);
                  await loadOverview();
                }
              }}
            >
              导入旧版 板块每日记录.xlsx
            </Button>
            <Button
              onClick={async () => {
                const f = await openDialog({
                  multiple: false,
                  filters: [{ name: 'CSV', extensions: ['csv'] }],
                });
                if (f && typeof f === 'string') {
                  const res = await api.importLegacyCsv(f);
                  message.success(res.message);
                }
              }}
            >
              导入旧版 形态库.csv
            </Button>
            <Button
              type="primary"
              ghost
              onClick={async () => {
                const saved = await api.exportLegacy8Sheet();
                message.success(`已生成兼容 8 页签工作簿：${saved}`);
              }}
            >
              导出 8 页签 板块每日记录.xlsx
            </Button>
            <Button
              onClick={async () => {
                const dest = await saveDialog({
                  defaultPath: `wuxing_backup_${new Date().toISOString().slice(0, 10)}.db`,
                });
                if (dest) {
                  const out = await api.backupDatabase(dest);
                  message.success(`数据库已备份到：${out}`);
                }
              }}
            >
              备份 SQLite 数据库
            </Button>
            <Button
              onClick={async () => {
                const n = await api.clearCache();
                message.success(`已清理 ${n} 个过期/临时缓存文件`);
              }}
            >
              清理行情缓存
            </Button>
            {pathsMap.data_dir && (
              <Button onClick={() => openPath(pathsMap.data_dir)}>打开 %APPDATA% 数据目录</Button>
            )}
          </Space>
        </Card>

        <Card
          size="small"
          className="terminal-card"
          title="多源行情与存储健康诊断"
          style={{ marginTop: 12 }}
          extra={
            <Button
              size="small"
              icon={<RadarChartOutlined />}
              loading={checkingHealth}
              onClick={handleCheckHealth}
            >
              一键检测
            </Button>
          }
        >
          {health ? (
            <Descriptions size="small" column={2} bordered>
              <Descriptions.Item label="通达信本地">
                {health.tdx_ok ? (
                  <Tag color="green" icon={<CheckCircleOutlined />}>
                    就绪 ({health.tdx_stock_count}股)
                  </Tag>
                ) : (
                  <Tag color="default">未配置（纯在线）</Tag>
                )}
              </Descriptions.Item>
              <Descriptions.Item label="本地最新日期">
                {health.tdx_latest_date || '--'}
              </Descriptions.Item>
              <Descriptions.Item label="新浪快照">
                <Tag color={health.sina_snapshot_ok ? 'green' : 'red'}>
                  {health.sina_snapshot_ok ? `正常 ${health.sina_snapshot_ms}ms` : '异常'}
                </Tag>
              </Descriptions.Item>
              <Descriptions.Item label="新浪资金流">
                <Tag color={health.sina_flow_ok ? 'green' : 'red'}>
                  {health.sina_flow_ok ? `正常 ${health.sina_flow_ms}ms` : '异常'}
                </Tag>
              </Descriptions.Item>
              <Descriptions.Item label="新浪板块">
                <Tag color={health.sina_board_ok ? 'green' : 'red'}>
                  {health.sina_board_ok ? `正常 ${health.sina_board_ms}ms` : '异常'}
                </Tag>
              </Descriptions.Item>
              <Descriptions.Item label="腾讯前复权K线">
                <Tag color={health.tx_kline_ok ? 'green' : 'red'}>
                  {health.tx_kline_ok ? `正常 ${health.tx_kline_ms}ms` : '异常'}
                </Tag>
              </Descriptions.Item>
              <Descriptions.Item label="SQLite 大小">
                {(health.db_size_bytes / 1024).toFixed(1)} KB
              </Descriptions.Item>
              <Descriptions.Item label="缓存占用">
                {(health.cache_size_bytes / 1024).toFixed(1)} KB
              </Descriptions.Item>
            </Descriptions>
          ) : (
            <div style={{ color: 'var(--text-secondary)', fontSize: 12 }}>
              点击右上角「一键检测」可实时验证新浪财经、腾讯前复权 K 线及通达信本地数据连通性与延迟。
            </div>
          )}
        </Card>

        <Card size="small" className="terminal-card" title="最近自动化与任务日志" style={{ marginTop: 12 }}>
          <Table
            rowKey="id"
            size="small"
            dataSource={logs}
            pagination={{ pageSize: 6 }}
            columns={[
              { title: '触发', dataIndex: 'trigger_type', width: 90 },
              {
                title: '状态',
                dataIndex: 'status',
                width: 75,
                render: (s: string) =>
                  s === 'success' ? (
                    <Tag color="green" icon={<CheckCircleOutlined />}>
                      成功
                    </Tag>
                  ) : (
                    <Tag color="red" icon={<CloseCircleOutlined />}>
                      失败
                    </Tag>
                  ),
              },
              { title: '完成时间', dataIndex: 'finished_at', width: 145 },
              { title: '摘要', dataIndex: 'summary', ellipsis: true },
            ]}
          />
        </Card>
      </Col>
    </Row>
  );
};
