# AI / GUARDIAN — Desktop

本地 AI 工作站运维控制台：监控 GPU（`nvidia-smi`），并一键启停 **Qwen4-35B-A3B (llama-server)** 与 **ComfyUI H3**。

由原 Rust + Ratatui TUI 项目全面迁移为 **Tauri 2 + Rust Backend + React 19 + TypeScript + Vite + Tailwind CSS + shadcn/ui 风格组件 + Lucide + Motion + Recharts**，视觉方向为 **Premium Dark Liquid Glass**。

## 核心原则

- **业务逻辑全部保留在 Rust 后端**：`ServiceManager`（固定路径 / 端口 / 启动参数 / 探测 / 启停）、`GpuSnapshot`、`sample_gpu()` 均沿用原有实现。
- **三个独立监控任务**：GPU、Qwen4、ComfyUI 各自运行独立的 tokio 循环，独立超时、独立状态与更新时间，任一任务失败或超时不影响其他任务。
- **真实数据，不伪造**：前端不维护假状态；所有指标、状态、启停结果均来自后端真实返回值与事件推送。采样接口不支持的字段（功耗 / 时钟 / 风扇 / 启动时间）一律显示 `N/A`。
- **最小权限**：capabilities 仅启用 `core:default`、`core:window:allow-set-theme` 与 `window-state:default`；不暴露任意 Shell / 文件系统 / 进程接口，服务操作只能通过白名单 `service_id`（`qwen4` / `comfyui`）调用。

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
│   │   ├── monitor.rs            # GpuSnapshot + sample_gpu()（原实现）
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
| `clear_activity_logs()` | 清空活动日志并广播事件 |
| `get_app_version()` | 应用版本 |
| `get_settings()` / `update_settings(settings)` | 读取 / 校验、持久化并即时生效 |

统一错误格式：`{ "code": "...", "message": "..." }`（`INVALID_SERVICE`、`INVALID_SETTINGS`、`BUSY`、`ACTION_FAILED`、`TIMEOUT`）。

## Tauri Events

| Event | 载荷 |
| --- | --- |
| `gpu://updated` | `GpuUpdateEvent`（状态、快照、更新时间、错误、本次历史点） |
| `service://updated` | `ServiceStatusDto` |
| `activity://new` | `ActivityEntryDto` |
| `activity://cleared` | 空（清空日志后通知） |
| `monitor://status` | `MonitorStatusDto`（GPU 状态、各服务状态、自动刷新、后端时间） |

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

- `autoRefresh`、`gpuIntervalMs`（500–60000）、`probeIntervalMs`（500–60000）、`theme`（`dark` / `light` / `system`）、`animations`、`language`（`zh` 简体中文，默认 / `en` English）。
- `theme: "system"` 时前端监听 `prefers-color-scheme` 跟随 Windows 深浅色实时切换，并同步 Tauri 原生标题栏主题；后端活动日志文案也随 `language` 切换。
- 持久化位置：`%APPDATA%\com.aiguardian.desktop\settings.json`（由后端写入，不创建 `.env`）。
- 窗口圆角：Windows 11 通过 `DwmSetWindowAttribute(DWMWA_WINDOW_CORNER_PREFERENCE)` 启用 DWM 原生圆角；Windows 10 自动回退为 `SetWindowRgn` 圆角区域（10 逻辑像素、按 DPI 缩放，最大化时取消裁剪，缩放时重建）。所有后台子进程（`nvidia-smi` / `netstat` / `taskkill` / `llama-server` / `python`）均以 `CREATE_NO_WINDOW` 启动，不弹出黑色控制台窗口。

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
- 服务路径、端口、启动参数完全沿用 `src-tauri/src/services.rs` 中的原有实现，未做任何猜测或替换。
- `started_at`（启动时间）当前采样未采集，前端显示 `N/A`。
