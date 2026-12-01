# EchoTrans 2.0

极速、克制、本地优先的桌面 AI 翻译与语言工作台。

在任意应用中选中文本 **连按三次 Ctrl+C**、按下 **Alt+W** 冻结屏幕框选图文、或按 **Alt+E** 呼出独立翻译工作台：微软快速机翻百毫秒先出对照，AI 流式译文与安全 Markdown 释义紧随其后。

基于 **Tauri 2.13 + Rust 2024 + React 19 + TypeScript 7 + Vite 8** 构建，数据本地直连，无任何中间服务器。

## 核心能力

- **三端一体桌面体验**：
  - **悬浮译窗（Popup）**：可调尺寸、图钉置顶 / 失焦自动收起、点击顶栏即时修改原文、语种与 5 大场景瞬切、双通道对照、安全 Markdown 渲染与推理过程折叠、朗读与收藏。
  - **独立主工作台（Studio）**：自由输入/粘贴/拖图翻译、SQLite FTS5 + 中英文短词本地历史与生词本、多服务商与模型角色路由、自定义翻译场景、可视化快捷键录制、脱敏系统诊断与在线签名更新。
  - **冻结帧截屏覆层（Snip）**：热键按下瞬间冻结当前屏幕静帧，悬停菜单与视频帧保持静止；支持四角拖拽微调与底部快捷动作条（`视觉翻译` / `仅提文字 OCR` / `复制原图`），亦支持松手直译模式。
- **多协议与模型角色分工**：
  - 原生支持 5 种接口协议：**OpenAI Chat Completions**、**OpenAI Responses API**、**Anthropic Messages**、**Google Gemini**、**Ollama Native**，内置 10 家主流服务商一键预设。
  - 文本翻译与截屏视觉独立分配模型角色，兼顾日常查词的极速低价与图文识别的高准确度。
  - 支持对未保存草稿直接拉取模型列表与分阶段连通延迟探测。
- **隐私、安全与可靠性**：
  - **Windows DPAPI 凭据加密**：API Key 加密存于独立凭据文件，永不明文写入 `config.json` 或下发给悬浮窗；导出配置自动脱敏。
  - **严格窗口最小权限与生产 CSP**：按 `popup` / `settings` / `snip` 拆分 Tauri Capabilities 并在 Rust 命令层强制校验调用窗口身份。
  - **事务级配置与恢复状态机**：写入校验与原子替换，主配置损坏或缺失时自动尝试备份恢复；配置异常时自动暂停云端外发。
  - **真正可取消的流式调度**：任务入口分配 `request_id` 与 `CancellationToken`，换请求、点击停止或收起弹窗立即中止上游 HTTP/SSE 流，杜绝后台空耗与错译覆盖。
  - **本地无痕模式**：一键切换零历史、零索引、零缓存留痕；清空历史同步作废在途写回资格。

## 快捷键与触发

| 操作 | 默认触发 | 说明 |
| --- | --- | --- |
| 划词翻译 | 连按三次 `Ctrl+C` | 被动监听不拦截常规复制，独立追踪左右修饰键防粘连；可选开启 Steam 等受限窗口的剪贴板兜底 |
| 冻结帧截屏翻译 | `Alt+W` | 可在「快捷键与行为」中可视化录制自定义 |
| 唤起主工作台 | `Alt+E` | 自由输入文本、粘贴/拖入截图或检索历史生词本 |
| 翻译当前剪贴板 | 可自定义 | 留空禁用，需要时可绑定如 `Alt+Q` |

## 开发环境要求

- 本机与 Windows CI 共用 Node.js `26.5.1`、pnpm `11.18.0` 和 Rust `1.98.1`，版本分别由 `.node-version`、`package.json` 和 `rust-toolchain.toml` 固定。

```bash
pnpm install
pnpm typecheck     # TypeScript 7 类型检查
pnpm test          # 前端 Vitest 单元测试
pnpm build         # 前端 Vite 8 生产构建
cargo test --manifest-path src-tauri/Cargo.toml   # Rust 后端单元测试与模拟 HTTP 集成测试
pnpm tauri dev     # 桌面开发运行
pnpm tauri build   # 桌面生产打包
```

## 发版流程

1. 将 `package.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml` 和 `src-tauri/Cargo.lock` 的 `echotrans` 根包同步为待发布版本。
2. 发布提交推送到 `main` 后，按提交 SHA 监控 **Windows CI**，确认 RustSec 审计、前端检查与构建、Rust 测试、格式及 Clippy 全部通过。
3. 在同一提交的干净 Windows x64 工作副本中，用 PowerShell 7.4+ 执行 `.\scripts\release.ps1`。脚本先运行无密钥门禁，再为 NSIS 和 MSI 生成更新签名及 `latest.json`。维护者也可在 `main` 手动运行 **Windows Release Build**，从该运行下载 `EchoTrans-windows-x64-release`。
4. 核对 SHA-256 并完成上一版覆盖升级。在 `v<版本号>` 的 GitHub Release 草稿中先上传两个安装包，再上传 `latest.json`。核验后设为 Latest，用上一版客户端在「外观与诊断 → 检查更新」完成下载、验签和重启。

## 技术架构

```text
src-tauri/src/
├── domain.rs        # 强类型 DTO、枚举、默认场景与服务商预设
├── config.rs        # v2 配置模型、旧版 v0.4.x 平滑迁移、恢复状态机与原子提交
├── secrets.rs       # Windows DPAPI 凭据加密与内存清零
├── atomic_file.rs   # Windows ReplaceFileW 原子文件写入
├── language.rs      # 统一 BCP-47 语言检测（含中日韩区分）与路由决策
├── transport.rs     # 代理感知连接池、超时预算与错误分类
├── engines/         # 5 协议流式/非流式解析器、SSE 分帧与 <think>/reasoning 分离
├── mt.rs            # 微软 Edge 快速机翻（并发 singleflight 刷新 JWT）
├── storage.rs       # SQLite (WAL + secure_delete + FTS5 + 短词索引) 历史/收藏/缓存
├── orchestrator.rs  # 会话状态机、单调 seq 通道与 CancellationToken 生命周期
├── service.rs       # 翻译任务编排、自动复制防循环与缓存治理
├── platform/        # 左右修饰键状态机、冻结帧截屏引擎、托盘与脱敏诊断
└── ipc/             # 26 个 Tauri 命令与窗口身份最小权限校验

src/
├── shared/          # TS 强类型契约、IPC 通道桥接、安全 Markdown、TTS、浏览器预览 Mock
├── styles/          # Echo Studio 双主题令牌（Daylight Folio & Obsidian Ink）
├── components/      # 矢量品牌标志、安全 Markdown 视图、快捷键录制器、双通道译文面板
├── popup/           # 悬浮译窗应用
├── studio/          # 6 视图主工作台（翻译台/历史/服务商路由/场景/快捷键行为/外观诊断）
└── snip/            # 冻结帧交互式截屏选区器
```

## 配置文件位置

`%APPDATA%\com.echotrans.app\`（包含 `config.json`、`secrets.dpapi.json`、`history.sqlite3`）。
