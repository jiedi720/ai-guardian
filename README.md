# AI / GUARDIAN — Desktop

本地 AI 工作站运维控制台：监控 GPU（`nvidia-smi`），并一键启停 **Qwen4-35B-A3B (llama-server)** 与 **ComfyUI H3**。

由原 Rust + Ratatui TUI 项目全面迁移为 **Tauri 2 + Rust Backend + React 19 + TypeScript + Vite + Tailwind CSS + shadcn/ui 风格组件 + Lucide + Motion + Recharts**，视觉方向为 **Premium Dark Liquid Glass**。

## 核心原则

- **业务逻辑全部保留在 Rust 后端**：`ServiceManager`（固定路径 / 端口 / 启动参数 / 探测 / 启停）、`GpuSnapshot`、`sample_gpu()` 均沿用原有实现。
- **三个独立监控任务**：GPU、Qwen4、ComfyUI 各自运行独立的 tokio 循环，独立超时、独立状态与更新时间，任一任务失败或超时不影响其他任务。
- **真实数据，不伪造**：前端不维护假状态；所有指标、状态、启停结果均来自后端真实返回值与事件推送。采样接口不支持的字段（功耗 / 时钟 / 风扇 / 启动时间）一律显示 `N/A`。
- **最小权限**：capabilities 仅启用 `core:default`、`core:window:allow-set-theme` 与无边框窗口拖动/缩放/窗口控制权限；不暴露任意 Shell / 文件系统 / 进程接口，服务操作只能通过白名单 `service_id`（`qwen4` / `comfyui`）调用。

## 目录结构

```text
AI-Guardian/
├── src/                          # React 前端
│   ├── app/                      # App 外壳 + HashRouter 路由
│   ├── components/
│   │   ├── layout/               # Sidebar / PageHeader / StatusPill
│   │   ├── dashboard/            # GpuMetricCard / GpuPanel / RecentActivity
│   │   ├── gpu/                  # Recharts 历史曲线
│   │   ├── services/             # ServiceCard / ServiceDetail / 启停按钮组
│   │   └── ui/                   # shadcn 风格基础组件（button/card/badge/switch/input/dialog/skeleton/progress…）
│   ├── hooks/                    # useDashboard(事件订阅 Provider) / useGpu / useServices / useActivity
│   ├── lib/                      # tauri.ts（typed invoke + event 订阅）/ utils.ts
│   ├── pages/                    # Overview / GpuMonitor / AiServices / Activity / Settings
│   ├── styles/globals.css        # 设计 Token / Liquid Glass / 主题 / 动效约束
│   ├── types/index.ts            # 与 Rust DTO 一致的 TypeScript 类型
│   └── main.tsx
├── src-tauri/                    # Rust 后端
│   ├── src/
│   │   ├── main.rs               # 桌面入口
│   │   ├── lib.rs                # Builder / setup / 窗口关闭清理 / invoke_handler
│   │   ├── commands.rs           # Tauri Commands
│   │   ├── state.rs              # MonitorState + 三个独立采样循环 + 动作执行
│   │   ├── models.rs             # DTO / 状态枚举 / 设置校验 / 错误格式
│   │   ├── monitor.rs            # GpuSnapshot + sample_gpu() + GPU 进程列表（compute-apps）
│   │   ├── comfy_progress.rs     # ComfyUI 生成进度采集（/queue + 进度文件 + 事件推送）
│   │   ├── comfy_progress_node.py# 自动安装到 ComfyUI 的进度上报自定义节点（内嵌源码）
│   │   └── services.rs           # ServiceManager / ServiceId / ServiceStatus（原实现）
│   ├── capabilities/default.json # 最小权限
│   ├── icons/                    # 应用图标
│   ├── tests/backend_tests.rs    # 状态机 / 安全边界测试
│   ├── tauri.conf.json
│   └── Cargo.toml
├── package.json / vite.config.ts / tsconfig.json / tailwind.config.ts / postcss.config.js
└── index.html
```

## Tauri Commands

| Command | 说明 |
| --- | --- |
| `get_dashboard_snapshot()` | 首屏快照：GPU 状态、两个服务、最近活动、设置、监控状态、版本 |
| `get_gpu_status()` | GPU 更新状态 + 真实历史采样点 |
| `get_service_status(service_id)` | 查询单个服务（白名单校验） |
| `start_service(service_id)` | 调用 `ServiceManager::start`，返回真实执行结果 |
| `stop_service(service_id)` | 调用 `ServiceManager::stop`，返回真实执行结果 |
| `refresh_all()` | 立即触发一轮全量刷新（关闭自动刷新时也生效） |
| `get_activity_logs()` | 全部活动日志（新 → 旧，最多 500 条） |
| `get_qwen_call_logs()` | 解析 Qwen4 运行日志得到的调用记录（新 → 旧，最多 200 条）与跨重启累计的 token 统计（累计请求数 / 提示词 tokens / 生成 tokens） |
| `get_qwen_prompt(file)` | 读取 Qwen4 某条调用对应的完整提示词（按提示词文件名从日志旁的 prompts 目录读取，仅允许 12 位数字 `.txt`） |
| `get_comfy_call_logs()` | ComfyUI 工作流执行记录（在线拉取 `/history` 并与本地缓存合并，新 → 旧，最多 200 条） |
| `open_comfyui_page()` | 在系统默认浏览器中打开 ComfyUI 页面（`http://127.0.0.1:8188`）；ComfyUI 未运行时返回错误 |
| `open_comfy_output()` | 在资源管理器中打开 ComfyUI 生成视频输出目录（不存在时自动创建），返回实际路径 |
| `get_comfy_progress()` | 读取 ComfyUI 当前生成进度快照（`idle` / `queued` / `running` / `offline`） |
| `clear_activity_logs()` | 清空活动日志并广播事件 |
| `get_app_version()` | 应用版本 |
| `get_settings()` / `update_settings(settings)` | 读取 / 校验、持久化并即时生效（含远程控制服务的启停与重启） |
| `get_remote_status()` | 远程控制服务状态：是否运行、监听端口、Tailscale IP、访问地址（含令牌）与最近错误 |

统一错误格式：`{ "code": "...", "message": "..." }`（`INVALID_SERVICE`、`INVALID_SETTINGS`、`BUSY`、`ACTION_FAILED`、`TIMEOUT`）。

## Tauri Events

| Event | 载荷 |
| --- | --- |
| `gpu://updated` | `GpuUpdateEvent`（状态、快照、更新时间、错误、本次历史点） |
| `service://updated` | `ServiceStatusDto` |
| `activity://new` | `ActivityEntryDto` |
| `activity://cleared` | 空（清空日志后通知） |
| `monitor://status` | `MonitorStatusDto`（GPU 状态、各服务状态、自动刷新、后端时间） |
| `comfy://progress` | `ComfyProgressDto`（ComfyUI 当前生成状态、节点、步数、百分比、排队数与开始时间） |

前端只在 `DashboardProvider` 挂载时订阅一次；窗口重新聚焦 / 可见时调用 `get_dashboard_snapshot()` 重新同步；组件卸载时清理监听。

## 异步监控设计

- 每个任务一个 `tauri::async_runtime::spawn` 循环，通过 `tokio::select!` 等待间隔或唤醒通知（`Notify`）。
- 可能阻塞的 `sample_gpu()` / `ServiceManager::probe()` / `start()` / `stop()` 全部放入 `tokio::task::spawn_blocking`，结果通过 oneshot 回传，循环用 `tokio::time::timeout` 等待（GPU 3s、探测 5s、启停 150s）。
- `spawn_blocking` 无法被强制终止：使用 `BusyGuard(AtomicBool)` 保证同一任务不会并发启动多个阻塞线程；若上一轮仍在运行，本轮直接记录失败（`previous sample still running` / `previous probe still running`）而不重复启动。
- 每个任务有独立世代号 `seq`：只有最新世代的采样结果会被应用，迟到的旧结果被丢弃，不会覆盖更新的状态。
- 状态模型：GPU `INITIALIZING / ONLINE / ERROR / STALE`；服务 `PROBING / ONLINE / DEGRADED / OFFLINE / ERROR / TIMEOUT`。GPU 失败时保留最后一次有效数据并标记 `STALE`；服务超时保留最后一次已知探测信息并标记 `TIMEOUT`。
- 窗口关闭 / 销毁时调用 `state.shutdown()`，所有循环退出，不残留后台任务。
- 启停动作由全局 `action_lock` 串行保护，并发调用返回 `BUSY`。

## 设置

- `autoRefresh`、`gpuIntervalMs`（500–60000）、`probeIntervalMs`（500–60000）、`theme`（`dark` / `light` / `system`）、`animations`、`language`（`zh` 简体中文，默认 / `en` English）、`remoteEnabled`（默认 `false`）、`remotePort`（1024–65535，默认 `18790`）、`remoteToken`（开启远程控制时自动生成）、`comfyStableMode`（ComfyUI 稳定模式，默认 `false`）、`comfyOutputDir`（ComfyUI 生成输出目录，空字符串表示使用 ComfyUI 默认目录，非空必须是绝对路径，否则返回 `INVALID_SETTINGS`）、`qwenContext`（Qwen4 启动上下文档位，默认 `768000` 即 750K，仅允许预设档位 `256000 / 512000 / 768000 / 1048576` 即 250K / 500K / 750K / 1M，否则返回 `INVALID_SETTINGS`）。
- `theme: "system"` 时前端监听 `prefers-color-scheme` 跟随 Windows 深浅色实时切换，并同步 Tauri 原生标题栏主题；后端活动日志文案也随 `language` 切换。
- 持久化位置：`%APPDATA%\com.aiguardian.desktop\settings.json`（由后端写入，不创建 `.env`）。
- 窗口圆角：Windows 11 通过 `DwmSetWindowAttribute(DWMWA_WINDOW_CORNER_PREFERENCE)` 启用 DWM 原生圆角；Windows 10 自动回退为 `SetWindowRgn` 圆角区域（10 逻辑像素、按 DPI 缩放，最大化时取消裁剪，缩放时重建）。所有后台子进程（`nvidia-smi` / `netstat` / `taskkill` / `llama-server` / `python`）均以 `CREATE_NO_WINDOW` 启动，不弹出黑色控制台窗口。
- 窗口位置与关闭：每次启动先居中、设置圆角后再显示（`visible: false` + `show()`），不记忆上次位置，屏幕居中显示（1200×660）；关闭时拦截 `CloseRequested`，先隐藏窗口再延迟约 120ms 销毁，避免销毁 WebView2 瞬间重绘出系统经典样式（Win2000 风格）边框造成闪屏。
- ComfyUI 启动流程与 `C:\AI\ComfyUI\launchers\启动 MiniMax H3 (Sage加速).bat` 一致：关闭 Kryptex 挖矿进程 → 清理并拉起 `h3_auto_free.py`（任务后自动 `/free` 释放显存）与 `h3_open_when_ready.py`（就绪后打开浏览器）→ venv python 运行 `main.py --listen 127.0.0.1 --port 8188 --use-sage-attention`，输出写入 `C:\AI\ComfyUI\logs\ai-guardian-comfyui.log`。
- ComfyUI 稳定模式（设置 → ComfyUI 启动选项，默认关闭）：开启后启动参数追加 `--disable-dynamic-vram`，走传统模型加载路径，规避 ComfyUI 0.47 + comfy-aimdo 0.6.2 的 Dynamic VRAM 在加载 MiniMax H3 文本编码器（`MiniMaxH3TEModel_`）时偶发的原生 `access violation` 崩溃（`model_patcher.py` 的 `load(for_dynamic=True)` → `partially_load`）。代价是生成耗时增加约 1 分钟（2 步诊断工作流实测 54–61s → 116s），修改后需重启 ComfyUI 生效；稳定模式仅改变本次启动参数，不修改 ComfyUI 自身文件。
- Qwen4 运行日志：llama-server 的 stdout/stderr 写入 `C:\AI\llama.cpp\logs\ai-guardian-qwen4.log`（每次启动清空重写），其中包含每个 HTTP 请求（如 `POST /v1/chat/completions`）的调用记录与耗时；AI 服务页每张卡片提供「打开日志」按钮在资源管理器中定位日志文件。
- Qwen4 上下文长度：模型（`qwen4exp`）GGUF 元数据声明原生支持 1M（`context_length = 1048576`），启动参数 `-c` 由设置项 `qwenContext` 决定（默认 `768000` 即 750K，`-np 1` 单槽位）。设置页「Qwen4 启动选项 → 上下文窗口」与 AI 服务页 Qwen4 卡片「启动」按钮旁的下拉菜单均提供 4 个预设档位（每 250K 一档，下拉项附带实测参考速度），选择后写入 `settings.json`，下次启动 Qwen4 时以 `-c <档位>` 生效。本机 RTX 4090 24GB + 128GB 内存下配合 `--fit on --fit-target 2048`、`--load-mode mmap`、`--lazy-mode on`、`--flash-attn on`、q8_0 KV 缓存，实测各档位参考速度如下（20,034 token 英文提示词、生成 48 token、ComfyUI 未运行、显存占用约 23GB，实际约有 ±10% 波动；250K 档按 256K 上下文的实测结果给出）：

| 档位 | tokens | 提示词处理 (tok/s) | 生成 (tok/s) |
| --- | --- | --- | --- |
| 250K | 256000 | 1126 | 50 |
| 500K | 512000 | 662 | 40 |
| 750K（默认） | 768000 | 552 | 33 |
| 1M | 1048576 | 463 | 26 |

  请求超过 `-c` 上限会被 llama-server 拒绝并返回 `request (N tokens) exceeds the available context size`，此类失败请求不会出现在调用记录中。
- Qwen4 图片识别（视觉）：启动 Qwen4 前会自动探测模型目录（`C:\AI\Models\Qwen4-35B-A3B`）下是否存在 `mmproj*.gguf` 多模态视觉投影文件（文件名以 `mmproj` 开头、扩展名 `.gguf`，忽略大小写，存在多个时按文件名排序取第一个），存在则自动追加 `--mmproj <路径>` 启动参数（`--mmproj-offload` 默认启用），使 llama-server 的 OpenAI 兼容接口可以接收 `image_url` 等图片内容；不存在则保持纯文本模式（收到图片请求会返回 `image input is not supported`）。当前使用的投影文件为 `mmproj-Qwen4-35B-A3B-F16.gguf`（来自 Hugging Face 仓库 `AtomicChat/Qwen4-35B-A3B-Uncensored-GGUF`，约 858 MB，SHA256 `2cbab983…f1855`，与仓库 `lfs_sha256` 一致）。相关函数：`find_qwen_mmproj` / `qwen_mmproj_args_for` / `ServiceManager::qwen_mmproj_args`。
- Qwen4 自动压缩上下文代理：[qwen_proxy.rs](src-tauri/src/qwen_proxy.rs) 在应用启动时监听 `0.0.0.0:8081`，把请求原样转发到 llama-server（`127.0.0.1:8080`）。调用方只需把自定义模型地址改为 `http://127.0.0.1:8081/v1`（远程调用可用 `http://<本机 IP 或 Tailscale IP>:8081/v1`），API Key 与模型名 `qwen4-35b-a3b` 不变。对 `POST /v1/chat/completions` 会估算上下文 token（按每条消息完整 JSON 文本计，覆盖 `content`、`tool_calls`、`reasoning_content` 等所有字段；ASCII 约 4 字符/token、非 ASCII 1 字符/token；图片 data URL 的 base64 不计入文本而按 1600 tokens/张计；`tools` 定义一并计入），超过 `CONTEXT_BUDGET_TOKENS = 128000` 预算时执行**滑动窗口压缩**：保留开头所有 system 提示与尽可能多的最近消息（从最后一条 user 消息起完整保留，不会截断最后一轮对话，也不会留下孤立的 tool 消息），并在系统提示后插入一条 `[AI Guardian 自动压缩上下文]` system 消息说明省略了多少条旧消息；未超预算的请求、其他接口（`/v1/models`、`/health` 等）以及流式/非流式响应全部原样透传（逐块转发，不缓冲整包）；llama-server 未启动时返回 502 JSON。代理线程随应用启动，应用关闭时停止。每次 chat 请求到达代理时会在 `C:\AI\llama.cpp\logs\ai-guardian-qwen-proxy.log` 追加一行记录（调用方 IP、原始/压缩后估算 token、省略消息数、体积变化；应用启动时重置该日志），可用于确认调用方是否真的走了 8081 代理。
- 跳转 ComfyUI 页面：AI 服务页 ComfyUI 卡片提供「打开 ComfyUI 页面」按钮，点击后由后端调用 Windows `ShellExecuteW` 以系统默认浏览器打开 `http://127.0.0.1:8188`（不启动额外控制台进程、无黑窗口）；ComfyUI 未运行（8188 未监听）或探测中时按钮禁用，若打开失败会在按钮下方显示后端返回的错误信息。
- 调用记录页（侧栏「调用记录」`/calls`）：后端解析上述日志中的 `slot print_timing`（prompt eval / eval / total）三行，聚合为每次请求的提示词 token、首 token 耗时、生成 token、生成耗时、生成速度与总耗时；每 3 秒自动刷新，最新在前（最多 200 条）。页面顶部以带图标的大数字卡片展示**跨 Qwen4 重启累计**的生成 tokens（同时附带累计提示词 tokens 与累计请求数），并提供「按天 / 按月」切换的柱状图：按天展示近 7 天、按月展示近 6 个月的每日 / 每月生成 token 用量（悬停柱体可查看该时段生成、提示词与请求数）；概览条展示最近生成速度、最近调用与日志更新时间。累计值与每日用量持久化在 `C:\AI\llama.cpp\logs\ai-guardian-qwen4-stats.json`（`daily` 按本地日期 `YYYY-MM-DD` 归桶，每月用量由每日桶聚合，接口返回 `daily` / `monthly` 列表）：每次轮询只累加日志中新增的调用，llama-server 重启后日志被清空重写（以日志首行作为批次指纹识别）时累计值保留并从 0 开始计入新日志；旧版统计文件缺少 `daily` 时首次读取会用当前批次已计数调用补齐每日桶且不重复计入总数；远程控制台的 Qwen4 调用记录页同样展示累计行。调用时间为根据日志文件最后写入时间反推的估算值（误差约 1~2 秒）。点击任意一行可展开查看调用方发给模型的消息：默认从完整 ChatML 文本解析出角色消息列表（`用户 / 助手 / 工具 / 系统` 徽标，最新在前；用户与较短的助手消息默认展开，系统提示与工具结果默认折叠可单条展开），可切换「原始模板文本」查看未经解析的模板原文；也可按需从 prompts 目录加载完整提示词：llama-server 以 `--log-prompts-dir C:\AI\llama.cpp\logs\ai-guardian-qwen4-prompts` 启动，每次请求写入一个以「启动以来毫秒数」命名的文件（每次启动 Qwen4 时清空），后端按任务耗时窗口将其配对到对应记录，并返回配对到的文件名 `promptFile`；列表接口中单条提示词超过 1200 字符时截断，展开该行时前端自动调用 `get_qwen_prompt(file)`（远程控制台为 `GET /api/qwen-prompt?file=`）从 prompts 目录读取并展示完整提示词（无需手动打开目录；文件名仅允许 12 位数字 + `.txt`，防止路径穿越）。
- ComfyUI 生成记录：调用记录页顶部可切换「Qwen4 大模型 / ComfyUI 工作流」两个标签。ComfyUI 标签的数据来自 ComfyUI 自带的 `GET http://127.0.0.1:8188/history?max_items=200`：记录每次工作流执行的时间、状态（成功 / 失败 / 已取消）、耗时、输出数量、节点数，点击行可展开工作流中的文本提示词（`text` / `prompt` / `positive` / `negative` / `caption` / `string` / `value` 等输入）、节点流程（`标题 (class_type) → …`）以及失败时的错误信息。后端会把拉取到的记录合并缓存到 `C:\AI\ComfyUI\logs\ai-guardian-comfyui-calls.json`，因此 ComfyUI 停止后仍可查看历史记录；每次通过本应用启动 ComfyUI 时清空该缓存。界面每 3 秒刷新，单条提示词超过 1200 字符时截断并提示。
- GPU 显存占用方：`sample_gpu()` 在原有显存 / 利用率 / 温度采样之后额外执行 `nvidia-smi --query-compute-apps=pid,process_name,used_memory --format=csv,noheader,nounits`，后端按服务 PID 与进程名（`llama-server` / `python`）把 GPU 进程映射为 **Qwen4-35B-A3B**、**ComfyUI H3** 与 **其他应用**（去重展示前 4 个进程名与进程总数），并随 `GpuSnapshotDto.consumers` 推送到总览「GPU 遥测 → 显存占用方」。服务在线但未出现在 GPU 进程列表中时仍列出并标注「服务在线 · 模型未加载」。本机 WDDM 驱动下 `used_memory` 常返回 `[N/A]`，此时占用方显示「占用中」/「—」，不伪造显存数值。
- ComfyUI 生成进度：ComfyUI 的 WebSocket 进度事件只发给提交任务的浏览器客户端，外部进程收不到；因此后端启动时会把内嵌的轻量自定义节点 `ai_guardian_progress`（`comfy_progress_node.py`）幂等写入 `C:\AI\ComfyUI\ComfyUI\custom_nodes\ai_guardian_progress\__init__.py`。该节点在 `reset_progress_state` 时注册额外的 `ProgressHandler`，把当前 `prompt_id` / 节点 / 步数进度原子写入 `C:\AI\ComfyUI\logs\ai-guardian-comfy-progress.json`。Rust 后端每 500ms 轮询 `GET http://127.0.0.1:8188/queue` 与进度文件，换算状态（`idle` / `queued` / `running` / `offline`）、节点展示名（优先 `_meta.title`，其次 `class_type`）、步数与百分比，变化时通过 `comfy://progress` 事件推送到前端；总览「ComfyUI 生成进度」卡片与 AI 服务页 ComfyUI 卡片展示实时进度条、当前节点、步数、已用时与排队数量。未重启加载该节点或当前节点不上报步数时，仍展示运行状态、当前节点与耗时（进度显示「—」并提示当前节点未上报步数）。每次通过本应用启动 ComfyUI 时会删除旧的进度文件；进度文件通过 `prompt_id` 与当前运行任务匹配，避免展示上一次任务的残留进度。
- ComfyUI 输出目录：设置 → ComfyUI 启动选项 →「生成输出目录」可填写 Windows 绝对路径（如 `D:\AI\ComfyUI-Output`，留空表示使用 ComfyUI 默认的 `output` 目录）。设置保存后由 `ServiceManager` 在下次启动 ComfyUI 时创建该目录并追加 `--output-directory <目录>`；修改后需重启 ComfyUI 生效。总览生成进度卡片、AI 服务页 ComfyUI 卡片与设置页均提供「打开输出目录 / 打开目录」按钮，由后端用资源管理器打开当前生效目录（`open_comfy_output`，目录不存在时自动创建）。

## 远程控制模式（Tailscale）

- 默认关闭。在「设置 → 远程控制模式」打开开关后，后端（[remote.rs](src-tauri/src/remote.rs)）会通过 `tailscale ip -4` 获取本机 Tailscale IPv4 地址并绑定该地址的监听端口（默认 `18790`，避开 Windows Hyper-V/WSL 动态保留端口段；无 Tailscale 或绑定失败时回退 `0.0.0.0`，仍受令牌保护）。设置页显示运行状态、Tailscale IP 与完整访问地址（`http://<Tailscale IP>:<端口>/?token=<令牌>`），可一键复制。
- 访问令牌：首次开启时后端用 Windows `BCryptGenRandom` 自动生成 32 位十六进制令牌并保存到 `settings.json`（`remoteToken`）；所有 `/api/*` 接口都要求 `?token=` 或请求头 `X-Auth-Token`，缺失或错误返回 `401`，令牌为空时一律拒绝。静态页面本身不含敏感数据，打开后也会从地址栏读取并保存令牌、再从地址栏移除。
- 远程网页控制台（单文件 `src-tauri/src/remote_ui.html`，编译时嵌入 exe，无外部资源）：GPU 遥测（显存 / 利用率 / 温度）、Qwen4 与 ComfyUI 服务状态及 START / STOP（与桌面端共用同一 `execute_action`、全局动作锁与真实状态机）、活动日志、Qwen4 / ComfyUI 调用记录（可展开提示词与节点流程）；每 2 秒轮询刷新，支持中英文（跟随桌面端语言设置），窄屏自适应。
- 远程接口：`GET /api/health`、`GET /api/snapshot`、`GET /api/activity`、`GET /api/qwen-calls`、`GET /api/qwen-prompt?file=`、`GET /api/comfy-calls`、`GET /api/comfy-progress`、`GET /api/comfy-url`、`POST /api/refresh`、`POST /api/activity/clear`、`POST /api/service/{qwen4|comfyui}/{start|stop}`。
- 跳转 ComfyUI：ComfyUI 只监听 `127.0.0.1:8188`，远程设备无法直连。远程控制服务运行时会在同一绑定地址（Tailscale IP，回退 `0.0.0.0`）上额外监听 TCP 转发端口 `18188`，把原始 TCP 连接转发到 `127.0.0.1:8188`（纯字节转发，HTTP 与 WebSocket 均透明通过，不做任何改写）；`GET /api/comfy-url` 返回该地址。远程控制台的 ComfyUI 卡片在服务在线时显示「打开 ComfyUI 页面」按钮，点击即在新标签页打开 `http://<Tailscale IP>:18188`。转发端口与远程控制台处于同一信任边界（仅 Tailscale 网络内可达，ComfyUI 自身无鉴权）；若 18188 被占用，仅记录一条活动日志警告，不影响远程控制台其他功能，按钮不显示。
- 生命周期：应用启动时若已开启则自动恢复监听；关闭窗口 / 应用退出时停止监听线程；修改端口或令牌会自动重启服务。开启 / 启动失败会写入活动日志并在设置页显示错误。
- 注意：其他设备需要安装并登录同一 Tailscale 网络；若无法访问，请在 Windows 防火墙中允许 `ai-guardian` 或放行该端口（远程控制台端口与 ComfyUI 转发端口 18188 均需放行）。

## 开发与构建（Windows 10 / 11）

```powershell
# 前端依赖
npm install
npm run build          # tsc --noEmit && vite build

# Rust 后端
cd src-tauri
cargo fmt --check
cargo check
cargo test

# 桌面构建（NSIS / MSI 安装包 + exe）
cd ..
npm run tauri build
# 仅构建可执行文件（不打包安装器）
npm run tauri build -- --no-bundle
```

开发模式：`npm run tauri dev`。

## 数据来源说明

- GPU 采样固定执行：`nvidia-smi --query-gpu=memory.used,memory.total,utilization.gpu,temperature.gpu --format=csv,noheader,nounits`，因此仅显存 / 利用率 / 温度是真实采集值；型号标签沿用原 TUI 的 `NVIDIA GeForce RTX 4090`；功耗、时钟、风扇转速显示 `N/A`。
- 显存占用进程列表来自 `nvidia-smi --query-compute-apps=pid,process_name,used_memory --format=csv,noheader,nounits`；Windows WDDM 驱动通常对 `used_memory` 返回 `[N/A]`，后端解析为 `None`，界面不显示猜测值。
- 服务路径、端口、启动参数完全沿用 `src-tauri/src/services.rs` 中的原有实现，未做任何猜测或替换。
- `started_at`（启动时间）当前采样未采集，前端显示 `N/A`。
