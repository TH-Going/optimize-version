# 五行智能选股 2.0（Rust + React + Ant Design 重构优化版）

基于 **Tauri v2 + Rust + React 19 + TypeScript + Ant Design v5 + ECharts + Lightweight Charts** 构建的新一代 A 股复盘与智能选股桌面终端。

## 核心架构升级与扩展特性

1. **零 Python 运行时依赖**：全量采用 Rust 重写通达信 `.day`/`.cfg` 解析、强制 IPv4 弹性行情引擎、五因子综合选股、4 套经典形态扫描、全市场情绪闭环与 Excel 读写，并行扫描性能提升数倍。
2. **统一 SQLite 本地数据库（消除文件锁与覆写冲突）**：
   - 彻底融合原有「选股工具」与「每日板块记录」，内置 SQLite WAL 数据库存放于 `%APPDATA%\wuxing-stock-picker\wuxing.db`（安装版覆盖升级不丢数据）。
   - 保留 **一键导入旧版 `板块每日记录.xlsx` / `形态库.csv`** 与 **一键导出 100% 兼容原版 8 页签 `板块每日记录.xlsx`**。
3. **金融终端级 UI 与全套图表**：
   - 深浅双主题（默认深邃金融黑 `#0B1018` + A 股红涨绿跌），等宽数字对齐。
   - 复盘总览补齐：情绪与涨跌停炸板双轴图、板块涨幅 vs 成交额四象限图、概念 Top10 横向条形图、真正跨日计算的主线热点生命周期表（支持双击下钻成分股）。
   - 个股详情抽屉集成 `Lightweight Charts` 交互式 K 线，支持 MA5/10/20/60、成交量/MACD 副图，以及形态起涨点/高点/回撤支撑线/买点标注。
4. **策略引擎深化与胜率回溯**：
   - 五因子支持 5 维权重滑杆动态调节、另存自定义方案、双方案共振交集对比。
   - 形态选股内置 4 套模板：**放量回调止跌**、**平台突破放量**、**均线多头回踩**、**涨停回马枪**。
   - 胜率回溯面板支持一键自动回填历史命中标的的次日 / 5 日 / 10 日涨幅，统计胜率、盈亏比与收益分布直方图。
5. **实战工作流、托盘定时与 GitHub 自动更新**：
   - 支持自选观察池分组跟踪与一键导出通达信 `.ebk` 板块文件。
   - 支持系统托盘常驻、交易日盘后定时调度与桌面通知、开机自启，并保留无界面 CLI 命令（`--daily-run`）。
   - 集成 GitHub Releases 自动更新与代理/镜像加速前缀配置。

---

## 本地开发与打包命令

```powershell
# 1. 安装前端依赖
pnpm install

# 2. 开发模式运行（前端热更新 + Rust 后端）
pnpm tauri dev

# 3. 运行 Rust 后端全部单元测试与集成测试
cd src-tauri
cargo test

# 4. 前端类型检查与构建
pnpm tsc --noEmit
pnpm build

# 5. 构建 Windows 中文 NSIS 安装包（产物在 src-tauri/target/release/bundle/nsis/）
pnpm tauri build
```

## 无界面 CLI 模式（可用于 Windows 计划任务）

```powershell
wuxing-stock-picker.exe --daily-run --only all --export-excel
```

---

## GitHub 云端打包与自动更新说明

仓库已默认绑定至 `TH-Going/optimize-version`：

- **云端自动打包安装包**：推送 `v*` 标签（如 `git tag v2.0.0 && git push origin v2.0.0`）或在 GitHub Actions 手动触发 `Release Windows Installer`，会自动在云端构建 Windows 中文 NSIS 安装包并发布到 Releases。
- **可选开启应用内一键热更新签名**：
  1. 本地生成一次签名密钥对：`pnpm tauri signer generate -w tauri-signing.key`（私钥勿提交仓库）；
  2. 将公钥字符串替换进 [src-tauri/tauri.conf.json](src-tauri/tauri.conf.json) 的 `plugins.updater.pubkey`；
  3. 在 GitHub 仓库 Settings → Secrets 中配置 `TAURI_SIGNING_PRIVATE_KEY`（及可选密码 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`），之后每次发版会自动生成签名及 `latest.json` 清单。
