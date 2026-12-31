// 轻量内置国际化：英文 / 简体中文词典与翻译函数，不引入额外依赖。
// 词典值为 [英文, 简体中文] 二元组；占位符使用 {name} 形式。

export type Language = "zh" | "en";

const DICT: Record<string, [string, string]> = {
  // 侧栏与通用
  "app.tagline": ["AI WORKSTATION OPS", "AI 工作站运维"],
  "nav.overview": ["Overview", "总览"],
  "nav.gpu": ["GPU Monitor", "GPU 监控"],
  "nav.services": ["AI Services", "AI 服务"],
  "nav.calls": ["Call Records", "调用记录"],
  "nav.activity": ["Activity", "活动日志"],
  "nav.settings": ["Settings", "设置"],
  "sidebar.collapse": ["Collapse", "收起"],
  "sidebar.expandTitle": ["Expand sidebar", "展开侧栏"],
  "sidebar.collapseTitle": ["Collapse sidebar", "收起侧栏"],
  // 自定义标题栏窗口控制
  "titlebar.minimize": ["Minimize", "最小化"],
  "titlebar.maximize": ["Maximize", "最大化"],
  "titlebar.restore": ["Restore", "还原"],
  "titlebar.close": ["Close", "关闭"],
  "conn.live": ["Backend live", "后端在线"],
  "conn.connecting": ["Connecting", "连接中"],
  "conn.offline": ["Backend offline", "后端离线"],
  "header.refresh": ["Refresh", "刷新"],
  "header.synced": ["Synced {time}", "已同步 {time}"],
  "header.noSync": ["No sync", "未同步"],

  // 系统状态
  "sys.operational": ["OPERATIONAL", "运行正常"],
  "sys.attention": ["ATTENTION", "需关注"],
  "sys.syncing": ["SYNCING", "同步中"],
  "sys.busy": ["BUSY", "操作中"],
  "sys.desc.operational": ["All monitors operational", "所有监控运行正常"],
  "sys.desc.attention": ["One or more tasks need attention", "有一个或多个任务需要关注"],
  "sys.desc.syncing": ["Waiting for monitor tasks", "正在等待监控任务"],
  "sys.desc.busy": ["Service operation in progress", "服务操作进行中"],

  // GPU 状态
  "gpu.state.initializing": ["Initializing", "初始化中"],
  "gpu.state.online": ["Online", "在线"],
  "gpu.state.stale": ["Stale", "数据过期"],
  "gpu.state.error": ["Error", "错误"],

  // 服务状态
  "svc.state.probing": ["PROBING", "探测中"],
  "svc.state.online": ["ONLINE", "在线"],
  "svc.state.degraded": ["DEGRADED", "降级"],
  "svc.state.offline": ["OFFLINE", "离线"],
  "svc.state.error": ["ERROR", "错误"],
  "svc.state.timeout": ["TIMEOUT", "超时"],

  // 活动日志级别
  "act.kind.ok": ["OK", "成功"],
  "act.kind.warn": ["WARN", "警告"],
  "act.kind.error": ["ERROR", "错误"],
  "act.kind.action": ["ACTION", "操作"],
  "act.kind.info": ["INFO", "信息"],
  "act.filter.all": ["All", "全部"],
  "act.filter.action": ["Action", "操作"],
  "act.filter.ok": ["OK", "成功"],
  "act.filter.info": ["Info", "信息"],
  "act.filter.warn": ["Warn", "警告"],
  "act.filter.error": ["Error", "错误"],

  // Overview
  "overview.title": ["Overview", "总览"],
  "overview.desc": [
    "Real-time health of your local AI workstation — GPU telemetry, Qwen4 and ComfyUI, all sampled independently by the Rust backend.",
    "本地 AI 工作站的实时健康状况 —— GPU 遥测、Qwen4 与 ComfyUI，全部由 Rust 后端独立采样。",
  ],
  "overview.gpuMetrics": ["GPU Core Metrics", "GPU 核心指标"],
  "overview.lastSample": ["Last sample {time}", "最近采样 {time}"],
  "metric.model": ["GPU Model", "GPU 型号"],
  "metric.util": ["Utilization", "利用率"],
  "metric.vram": ["VRAM Usage", "显存占用"],
  "metric.temp": ["Temperature", "温度"],
  "metric.power": ["Power Usage", "功耗"],
  "metric.sub.samplerError": ["Sampler error", "采样错误"],
  "metric.sub.detecting": ["Detecting…", "检测中…"],
  "metric.sub.util": ["GPU compute load", "GPU 计算负载"],
  "metric.sub.noSample": ["No sample", "暂无采样"],
  "metric.sub.tempHigh": ["High — check cooling", "偏高 — 请检查散热"],
  "metric.sub.tempNormal": ["Within normal range", "处于正常范围"],
  "metric.sub.boardPower": ["Board power draw", "板卡功耗"],
  "overview.aiServices": ["AI Services", "AI 服务"],
  "overview.aiHint": ["Mutually exclusive · shared 24 GB VRAM", "互斥运行 · 共享 24 GB 显存"],

  // GPU 主面板
  "panel.title": ["GPU Telemetry", "GPU 遥测"],
  "panel.desc": [
    "Live memory & compute telemetry sampled from nvidia-smi",
    "由 nvidia-smi 实时采集的显存与计算遥测",
  ],
  "panel.updated": ["Updated {time}", "更新于 {time}"],
  "panel.noSampleYet": ["No sample yet", "暂无采样"],
  "panel.samplerError": ["GPU sampler error", "GPU 采样错误"],
  "panel.samplerErrorDefault": ["nvidia-smi did not return data", "nvidia-smi 未返回数据"],
  "panel.lastAttempt": [
    "Last attempt: {time} · Waiting for the next independent sample cycle.",
    "最近尝试：{time} · 等待下一轮独立采样。",
  ],
  "panel.vramUsage": ["VRAM Usage", "显存占用"],
  "panel.ofTotal": ["of {total}", "共 {total}"],
  "panel.used": ["Used {value}", "已用 {value}"],
  "panel.free": ["Free {value}", "可用 {value}"],
  "panel.gpuUtil": ["GPU Utilization", "GPU 利用率"],
  "panel.temp": ["Temperature", "温度"],
  "panel.power": ["Power", "功耗"],
  "panel.stale": [
    "Latest sample failed ({error}) — showing last known data.",
    "最近一次采样失败（{error}）— 正在显示最后一次有效数据。",
  ],
  "panel.utilRecent": ["Utilization — recent samples", "利用率 — 最近采样"],
  "panel.pts": ["{n} pts · {model}", "{n} 个采样点 · {model}"],
  "panel.vramOwners": ["VRAM Owners", "显存占用方"],
  "panel.vramOwnersNone": ["No GPU processes detected", "未检测到占用显存的进程"],
  "panel.vramOwnerOther": ["Other apps", "其他应用"],
  "panel.vramOwnerCount": ["{n} procs", "{n} 个进程"],
  "panel.vramOwnerInactive": ["Online · model not loaded", "服务在线 · 模型未加载"],
  "panel.vramOwnerActive": ["In use", "占用中"],

  // ComfyUI 生成进度
  "progress.title": ["ComfyUI Generation Progress", "ComfyUI 生成进度"],
  "progress.desc": [
    "Live execution progress of the workflow running in ComfyUI",
    "ComfyUI 当前工作流的实时执行进度",
  ],
  "progress.state.idle": ["IDLE", "空闲"],
  "progress.state.queued": ["QUEUED", "排队中"],
  "progress.state.running": ["RUNNING", "生成中"],
  "progress.state.offline": ["OFFLINE", "未运行"],
  "progress.hint.idle": [
    "ComfyUI is idle. Submit a workflow and its progress will appear here.",
    "ComfyUI 当前空闲，提交工作流后这里会实时显示生成进度。",
  ],
  "progress.hint.queued": [
    "{n} task(s) waiting in the queue.",
    "队列中有 {n} 个任务等待执行。",
  ],
  "progress.hint.queuedNone": [
    "A task is queued and waiting to start.",
    "有任务正在排队，等待开始执行。",
  ],
  "progress.hint.offline": ["ComfyUI is not running.", "ComfyUI 未运行。"],
  "progress.working": ["Executing workflow…", "正在执行工作流…"],
  "progress.steps": ["Step {value} / {max}", "第 {value} / {max} 步"],
  "progress.noStepProgress": [
    "This node does not report step progress",
    "当前节点未上报步数进度",
  ],
  "progress.elapsed": ["Elapsed {time}", "已用时 {time}"],
  "progress.pending": ["{n} queued", "排队 {n} 个"],
  "progress.openOutput": ["Open output folder", "打开输出目录"],
  "progress.openOutputTitle": [
    "Open the ComfyUI output folder in Explorer",
    "在资源管理器中打开 ComfyUI 生成视频输出目录",
  ],
  "progress.openOutputFailed": [
    "Failed to open output folder: {error}",
    "打开输出目录失败：{error}",
  ],

  // 图表
  "chart.waiting": ["Waiting for real samples…", "等待真实采样…"],
  "chart.time": ["Time {label}", "时间 {label}"],
  "chart.gpuUtil": ["GPU Util", "GPU 利用率"],
  "chart.empty": ["No samples in this window yet", "当前时间窗口暂无采样"],
  "chart.title.util": ["GPU Utilization", "GPU 利用率"],
  "chart.title.vram": ["VRAM Usage", "显存占用"],
  "chart.title.temp": ["Temperature", "温度"],
  "chart.title.power": ["Power Consumption", "功耗"],
  "chart.powerNA": [
    "Power draw is not exposed by the current sampler (nvidia-smi query: memory, utilization, temperature). No estimated data is shown.",
    "当前采样器未提供功耗数据（nvidia-smi 查询项：显存、利用率、温度），不显示任何估算值。",
  ],

  // GPU Monitor 页面
  "gpu.title": ["GPU Monitor", "GPU 监控"],
  "gpu.desc": [
    "Detailed GPU telemetry and real sample history. Unsupported sensors are reported as N/A rather than estimated.",
    "完整的 GPU 遥测与真实采样历史。采样接口不支持的传感器显示为 N/A，不做估算。",
  ],
  "gpu.lastOk": ["Last successful sample at {time}", "最近一次成功采样于 {time}"],
  "gpu.waitFirst": ["Waiting for first sample", "等待首次采样"],
  "gpu.lastAttemptShort": ["· Last attempt {time}", "· 最近尝试 {time}"],
  "gpu.staleMsg": [
    "Latest sample failed ({error}). Showing last known values.",
    "最近一次采样失败（{error}）。正在显示最后一次有效数据。",
  ],
  "gpu.errorMsg": ["Sampler error: {error}", "采样错误：{error}"],
  "gpu.errNoData": ["nvidia-smi returned no data", "nvidia-smi 未返回数据"],
  "gpu.unknownError": ["unknown error", "未知错误"],
  "stat.vramTotal": ["VRAM Total", "显存总量"],
  "stat.vramUsed": ["VRAM Used", "已用显存"],
  "stat.vramUsage": ["VRAM Usage", "显存占用"],
  "stat.free": ["Free {value}", "可用 {value}"],
  "stat.gpuUtil": ["GPU Utilization", "GPU 利用率"],
  "stat.temp": ["Temperature", "温度"],
  "stat.tempHint": ["Core temperature", "核心温度"],
  "stat.power": ["Power Draw", "功耗"],
  "stat.powerHint": ["Board power", "板卡功耗"],
  "stat.gpuClock": ["GPU Clock", "GPU 核心频率"],
  "stat.gpuClockHint": ["Graphics clock", "图形核心频率"],
  "stat.memClock": ["Memory Clock", "显存频率"],
  "stat.memClockHint": ["VRAM clock", "显存频率"],
  "stat.fan": ["Fan Speed", "风扇转速"],
  "stat.fanHint": ["Fan duty", "风扇占空比"],
  "stat.notExposed": ["Not exposed by sampler", "采样器未提供"],
  "range.1m": ["1 MIN", "1 分钟"],
  "range.5m": ["5 MIN", "5 分钟"],
  "range.15m": ["15 MIN", "15 分钟"],
  "hist.title": ["Telemetry History", "遥测历史"],
  "hist.desc": [
    "Real samples recorded by the backend · {all} in memory (max 2000) · {shown} in selected window",
    "后端记录的真实采样 · 内存中共 {all} 个（上限 2000）· 当前窗口 {shown} 个",
  ],

  // AI Services 页面
  "services.title": ["AI Services", "AI 服务"],
  "services.desc": [
    "Inspect and control Qwen4-35B-A3B (llama-server) and ComfyUI H3. Every action is executed by the Rust backend and reflected only from its real result.",
    "查看并控制 Qwen4-35B-A3B（llama-server）与 ComfyUI H3。所有操作均由 Rust 后端真实执行，界面只反映真实结果。",
  ],
  "services.info": [
    "Both services share a single 24 GB GPU and are mutually exclusive: the backend refuses to start one while the other is alive. START waits for the port to come up (Qwen4 up to 60s, ComfyUI up to 90s); STOP terminates the process tree and waits for the port to close.",
    "两个服务共享同一块 24 GB GPU，互斥运行：后端会在另一个服务仍在运行时拒绝启动。启动会等待端口就绪（Qwen4 最长 60 秒，ComfyUI 最长 90 秒）；停止会结束进程树并等待端口关闭。",
  ],

  // 服务卡片与详情
  "svc.port": ["Port", "端口"],
  "svc.pid": ["PID", "PID"],
  "svc.httpHealth": ["HTTP Health", "HTTP 健康"],
  "svc.lastProbe": ["Last Probe", "最后探测"],
  "svc.healthy": ["Healthy", "正常"],
  "svc.unreachable": ["Unreachable", "无响应"],
  "svc.portListening": ["Port Listening", "端口监听"],
  "svc.listening": ["LISTENING", "监听中"],
  "svc.closed": ["CLOSED", "未监听"],
  "svc.httpOk": ["HTTP OK", "HTTP 正常"],
  "svc.noResponse": ["NO RESPONSE", "无响应"],
  "svc.startedAt": ["Started At", "启动时间"],
  "svc.lastError": ["Last error: {error}", "最近错误：{error}"],
  "svc.expand": ["Show details", "展开详情"],
  "svc.collapse": ["Collapse", "收起"],
  "svc.openLog": ["Open log", "打开日志"],
  "svc.openLogTitle": [
    "Reveal runtime log in Explorer (Qwen4: llama-server call log; ComfyUI: main.py output)",
    "在资源管理器中定位运行日志（Qwen4：llama-server 调用记录；ComfyUI：main.py 输出）",
  ],
  "svc.openComfyui": ["Open ComfyUI", "打开 ComfyUI 页面"],
  "svc.openComfyuiTitle": [
    "Open the ComfyUI web page in the default browser (http://127.0.0.1:8188)",
    "在默认浏览器中打开 ComfyUI 页面（http://127.0.0.1:8188）",
  ],
  "svc.openComfyuiOffline": [
    "Start ComfyUI first to open its web page",
    "请先启动 ComfyUI 再打开页面",
  ],
  "svc.openComfyuiFailed": ["Failed to open ComfyUI: {error}", "打开 ComfyUI 页面失败：{error}"],
  "svc.openOutput": ["Open output folder", "打开输出目录"],
  "svc.openOutputTitle": [
    "Open the ComfyUI output folder in Explorer",
    "在资源管理器中打开 ComfyUI 生成视频输出目录",
  ],
  "svc.openOutputFailed": [
    "Failed to open output folder: {error}",
    "打开输出目录失败：{error}",
  ],
  "svc.starting": ["Starting service, waiting for backend result…", "正在启动服务，等待后端真实结果…"],
  "svc.stopping": ["Stopping service, waiting for backend result…", "正在停止服务，等待后端真实结果…"],
  "svc.btn.start": ["START", "启动"],
  "svc.btn.starting": ["STARTING", "启动中"],
  "svc.btn.stop": ["STOP", "停止"],
  "svc.btn.stopping": ["STOPPING", "停止中"],
  "svc.startTitle.ok": [
    "Start service (mutually exclusive with the other service)",
    "启动服务（与另一服务互斥）",
  ],
  "svc.startTitle.disabled": [
    "Start is unavailable for the current confirmed state",
    "当前已确认状态下不可启动",
  ],
  "svc.stopTitle.ok": ["Stop service process tree", "停止服务进程树"],
  "svc.stopTitle.disabled": ["Stop is unavailable: port is not listening", "当前端口未监听，无法停止"],
  "svc.qwenHint": [
    "llama-server on 127.0.0.1:8080 · start waits up to 60s for the port · shares 24 GB VRAM with ComfyUI (mutually exclusive).",
    "llama-server 监听 127.0.0.1:8080 · 启动最长等待端口 60 秒 · 与 ComfyUI 共享 24 GB 显存（互斥运行）。",
  ],
  "svc.qwenContextLabel": ["Context", "上下文窗口"],
  "svc.qwenContextTitle": [
    "Qwen4 context window (-c). Applied on the next Qwen4 start. Reference speed measured on RTX 4090 24GB with a 20K-token prompt and q8_0 KV cache.",
    "Qwen4 上下文窗口（-c），下次启动 Qwen4 时生效。参考速度为本机 RTX 4090 24GB、20K token 提示词、q8_0 KV 缓存实测。",
  ],
  "svc.qwenContextOption": [
    "{label} · {tokens} tokens · Prompt {prompt} tok/s · Gen {gen} tok/s",
    "{label} · {tokens} tokens · 提示词 {prompt} tok/s · 生成 {gen} tok/s",
  ],
  "svc.qwenContextColTier": ["Tier", "档位"],
  "svc.qwenContextColTokens": ["Tokens", "tokens"],
  "svc.qwenContextColPrompt": ["Prompt tok/s", "提示词 tok/s"],
  "svc.qwenContextColGen": ["Gen tok/s", "生成 tok/s"],
  "svc.comfyHint": [
    "ComfyUI on 127.0.0.1:8188 · start waits up to 90s for the port · shares 24 GB VRAM with Qwen4 (mutually exclusive).",
    "ComfyUI 监听 127.0.0.1:8188 · 启动最长等待端口 90 秒 · 与 Qwen4 共享 24 GB 显存（互斥运行）。",
  ],
  "svc.kind.qwen4": ["LANGUAGE MODEL", "语言模型"],
  "svc.kind.comfyui": ["GENERATIVE WORKSPACE", "生成式工作流"],

  // Qwen4 调用记录页面
  "calls.title": ["Call Records", "调用记录"],
  "calls.desc": [
    "Requests handled by Qwen4 (llama-server) and workflow runs executed by ComfyUI — newest first, up to 200 entries per service.",
    "Qwen4（llama-server）处理过的每一次请求，以及 ComfyUI 执行的每一次工作流 —— 各自最新在前，最多 200 条。",
  ],
  "calls.tab.qwen": ["Qwen4 LLM", "Qwen4 大模型"],
  "calls.tab.comfy": ["ComfyUI Workflows", "ComfyUI 工作流"],
  "calls.openLog": ["Open log file", "打开日志文件"],
  "calls.openLogTitle": [
    "Reveal the Qwen4 runtime log in Explorer",
    "在资源管理器中定位 Qwen4 运行日志",
  ],
  "calls.usage.title": ["Total generated tokens", "累计生成 tokens"],
  "calls.usage.sub": [
    "Prompt tokens {prompt} · {requests} requests in total",
    "累计提示词 {prompt} tokens · 累计请求 {requests} 次",
  ],
  "calls.usage.day": ["Daily", "按天"],
  "calls.usage.month": ["Monthly", "按月"],
  "calls.usage.dayRange": ["Last 7 days", "近 7 天"],
  "calls.usage.monthRange": ["Last 6 months", "近 6 个月"],
  "calls.usage.rangeTotal": ["{n} tokens in this range", "区间合计 {n} tokens"],
  "calls.usage.barTitle": [
    "{period}: {gen} generated · {prompt} prompt · {requests} requests",
    "{period}：生成 {gen} tokens · 提示词 {prompt} tokens · {requests} 次请求",
  ],
  "calls.usage.empty": [
    "No token usage recorded in this range yet",
    "该时间范围内暂无 token 用量记录",
  ],
  "calls.usage.since": [
    "Accumulated since {date} (the Qwen log is cleared on each start, so earlier usage cannot be recovered)",
    "统计自 {date} 起累计（Qwen 日志每次启动会清空，此前用量无法回溯）",
  ],
  "calls.stat.total": ["Total requests", "累计请求"],
  "calls.stat.totalHint": ["Across Qwen4 restarts", "跨 Qwen4 重启累计"],
  "calls.stat.generated": ["Generated tokens", "累计生成 tokens"],
  "calls.stat.generatedHint": ["Completion tokens, all runs", "累计生成 token（跨重启）"],
  "calls.stat.prompt": ["Prompt tokens", "累计提示词 tokens"],
  "calls.stat.promptHint": ["Prefill tokens, all runs", "累计输入 token（跨重启）"],
  "calls.stat.speed": ["Last gen speed", "最近生成速度"],
  "calls.stat.speedHint": ["Completion tokens per second", "每秒生成的 token 数"],
  "calls.stat.speedHintTime": ["At {time}", "最近调用 {time}"],
  "calls.stat.updated": ["Log updated", "日志更新"],
  "calls.stat.updatedHint": ["Last write to the log file", "日志文件最后写入时间"],
  "calls.col.time": ["Time", "时间"],
  "calls.col.prompt": ["Prompt tok", "输入 tokens"],
  "calls.col.prefill": ["Prefill", "首 token 耗时"],
  "calls.col.gen": ["Generated", "生成"],
  "calls.col.genTime": ["Gen time", "生成耗时"],
  "calls.col.speed": ["Speed", "生成速度"],
  "calls.col.total": ["Total", "总耗时"],
  "calls.tok": ["{n} tok", "{n} tok"],
  "calls.promptLabel": [
    "Prompt actually received by the model (chat template applied)",
    "模型实际收到的提示词（已套用聊天模板）",
  ],
  "calls.promptViewMessages": ["Caller messages", "调用方消息"],
  "calls.promptViewRaw": ["Raw template text", "原始模板文本"],
  "calls.promptMessagesCount": ["{n} messages · newest first", "共 {n} 条消息 · 最新在前"],
  "calls.promptParseHint": [
    "Parsed from the ChatML text actually sent to the model (template markers removed)",
    "由调用方发给模型的 ChatML 文本解析（已去除模板标记）",
  ],
  "calls.role.system": ["System", "系统"],
  "calls.role.user": ["User", "用户"],
  "calls.role.assistant": ["Assistant", "助手"],
  "calls.role.tool": ["Tool", "工具"],
  "calls.role.other": ["Other", "其他"],
  "calls.msgExpand": ["Expand", "展开"],
  "calls.msgCollapse": ["Collapse", "收起"],
  "calls.promptTruncated": [
    "Truncated — loading the full prompt from the prompts folder…",
    "内容过长已截断 —— 正在从 prompts 目录加载完整提示词…",
  ],
  "calls.promptTruncatedNoFile": [
    "Truncated — no matching prompt file was found",
    "内容过长已截断 —— 未匹配到对应的提示词文件",
  ],
  "calls.loadFullPrompt": ["Load full prompt", "加载完整提示词"],
  "calls.fullPromptLabel": [
    "Full prompt actually received by the model (chat template applied, not truncated)",
    "模型实际收到的完整提示词（已套用聊天模板，未截断）",
  ],
  "calls.promptLoading": ["Loading full prompt…", "正在加载完整提示词…"],
  "calls.promptLoadFailed": [
    "Failed to load full prompt: {error}",
    "加载完整提示词失败：{error}",
  ],
  "calls.promptRetry": ["Retry", "重试"],
  "calls.promptChars": ["{n} characters", "共 {n} 字符"],
  "calls.showPrompt": ["Show prompt", "查看提示词"],
  "calls.hidePrompt": ["Hide prompt", "收起提示词"],
  "calls.empty": ["No calls recorded yet", "暂无调用记录"],
  "calls.emptyHint": [
    "Start Qwen4 and send a request — every call will appear here automatically.",
    "启动 Qwen4 并发送请求后，每次调用都会自动显示在这里。",
  ],
  "calls.loadError": ["Failed to load call records: {error}", "读取调用记录失败：{error}"],
  "calls.foot": [
    "Source: {path} · auto-refreshes every 3 s",
    "数据来源：{path} · 每 3 秒自动刷新",
  ],

  // ComfyUI 生成记录
  "comfy.stat.total": ["Recorded runs", "已记录生成"],
  "comfy.stat.totalHint": ["Executions in the current run", "当前运行中的执行次数"],
  "comfy.stat.last": ["Last run", "最近生成"],
  "comfy.stat.lastHint": ["Start time of the latest execution", "最近一次执行的开始时间"],
  "comfy.stat.duration": ["Last duration", "最近耗时"],
  "comfy.stat.durationHint": ["Execution time of the latest run", "最近一次执行的耗时"],
  "comfy.stat.server": ["ComfyUI status", "ComfyUI 状态"],
  "comfy.stat.serverHint": ["Live probe of 127.0.0.1:8188", "实时探测 127.0.0.1:8188"],
  "comfy.state.running": ["Running", "运行中"],
  "comfy.state.stopped": ["Not running", "未运行"],
  "comfy.col.time": ["Time", "时间"],
  "comfy.col.status": ["Status", "状态"],
  "comfy.col.duration": ["Duration", "耗时"],
  "comfy.col.outputs": ["Outputs", "输出"],
  "comfy.col.nodes": ["Nodes", "节点数"],
  "comfy.status.success": ["SUCCESS", "成功"],
  "comfy.status.error": ["FAILED", "失败"],
  "comfy.status.interrupted": ["CANCELLED", "已取消"],
  "comfy.status.unknown": ["UNKNOWN", "未知"],
  "comfy.detailLabel": ["Workflow details", "工作流详情"],
  "comfy.promptLabel": ["Prompt in workflow", "工作流中的提示词"],
  "comfy.noPrompt": [
    "No text prompt found in this workflow graph",
    "该工作流中没有找到文本提示词",
  ],
  "comfy.promptTruncated": [
    "Truncated — the full workflow stays in ComfyUI history",
    "内容过长已截断 —— 完整工作流保留在 ComfyUI 的 /history 中",
  ],
  "comfy.nodesLabel": ["Nodes", "节点流程"],
  "comfy.errorLabel": ["Error", "错误信息"],
  "comfy.showDetail": ["Show workflow details", "查看工作流详情"],
  "comfy.hideDetail": ["Hide workflow details", "收起工作流详情"],
  "comfy.empty": ["No ComfyUI runs recorded yet", "暂无 ComfyUI 生成记录"],
  "comfy.emptyHint": [
    "Submit a workflow in ComfyUI — each execution will appear here automatically.",
    "在 ComfyUI 中提交工作流后，每次执行都会自动显示在这里。",
  ],
  "comfy.notRunningHint": [
    "ComfyUI is not running — start it and submit a workflow to see records here.",
    "ComfyUI 当前未运行 —— 启动并提交工作流后即可在这里看到记录。",
  ],
  "comfy.loadError": [
    "Failed to load ComfyUI records: {error}",
    "读取 ComfyUI 生成记录失败：{error}",
  ],
  "comfy.foot": [
    "Source: ComfyUI /history (127.0.0.1:8188) · cached at {path} · auto-refreshes every 3 s",
    "数据来源：ComfyUI /history（127.0.0.1:8188）· 缓存于 {path} · 每 3 秒自动刷新",
  ],

  // 最近活动
  "recent.title": ["Recent Activity", "最近活动"],
  "recent.desc": ["Latest monitor and operator events", "最新的监控与操作事件"],
  "recent.viewAll": ["View all", "查看全部"],
  "recent.empty": ["No events recorded yet", "暂无事件记录"],

  // 活动日志页面
  "activity.title": ["Activity", "活动日志"],
  "activity.desc": [
    "Every monitor transition and operator action recorded by the backend (newest first, capped at 500 entries).",
    "后端记录的所有监控状态变化与操作事件（最新在前，最多保留 500 条）。",
  ],
  "activity.clear": ["Clear logs", "清空日志"],
  "activity.searchPlaceholder": [
    "Search events or time (e.g. GPU, OFFLINE, 14:02)",
    "搜索事件或时间（例如 GPU、离线、14:02）",
  ],
  "activity.clearSearch": ["Clear search", "清除搜索"],
  "activity.count": ["{shown} of {total} events", "共 {total} 条，显示 {shown} 条"],
  "activity.emptyLog": ["Activity log is empty", "活动日志为空"],
  "activity.emptyFilter": ["No events match the current filters", "没有符合当前筛选条件的事件"],
  "activity.showing": ["Showing {start}–{end} of {total}", "显示第 {start}–{end} 条，共 {total} 条"],
  "activity.prev": ["Prev", "上一页"],
  "activity.next": ["Next", "下一页"],
  "activity.page": ["Page {page} / {count}", "第 {page} / {count} 页"],
  "activity.dialogTitle": ["Clear activity logs?", "清空活动日志？"],
  "activity.dialogDesc": [
    "This removes all {count} recorded events from backend memory. The action cannot be undone — new events will still be recorded afterwards.",
    "将删除后端内存中已记录的全部 {count} 条事件，操作不可撤销 —— 之后新产生的事件仍会继续记录。",
  ],
  "activity.cancel": ["Cancel", "取消"],
  "activity.clearing": ["Clearing…", "清空中…"],

  // 设置页面
  "settings.title": ["Settings", "设置"],
  "settings.desc": [
    "Tune monitor intervals, appearance and motion. Changes are validated and persisted by the Rust backend and take effect immediately.",
    "调整监控间隔、外观与动效。所有更改均由 Rust 后端校验并持久化，立即生效。",
  ],
  "settings.monitoring": ["Monitoring", "监控"],
  "settings.monitoringDesc": [
    "Each monitor (GPU / Qwen4 / ComfyUI) runs in its own async task with its own interval and timeout.",
    "GPU / Qwen4 / ComfyUI 各自运行在独立的异步任务中，拥有独立的采样间隔与超时。",
  ],
  "settings.autoRefresh": ["Auto refresh", "自动刷新"],
  "settings.autoRefreshDesc": [
    "Backend samples GPU telemetry and probes both services automatically. When off, use Refresh for a one-shot update.",
    "后端自动采集 GPU 遥测并探测两个服务。关闭后可使用「刷新」手动触发一次更新。",
  ],
  "settings.autoRefreshAria": ["Toggle auto refresh", "切换自动刷新"],
  "settings.gpuInterval": ["GPU refresh interval", "GPU 刷新间隔"],
  "settings.gpuIntervalDesc": [
    "How often the independent GPU sampler runs nvidia-smi (range 500 ms – 60 s).",
    "独立 GPU 采样任务调用 nvidia-smi 的频率（范围 500 毫秒 – 60 秒）。",
  ],
  "settings.probeInterval": ["Service probe interval", "服务探测间隔"],
  "settings.probeIntervalDesc": [
    "How often each service task checks its TCP port, resolves the PID and performs the HTTP health check.",
    "每个服务任务检查 TCP 端口、解析 PID 并执行 HTTP 健康检查的频率。",
  ],
  "settings.appearance": ["Appearance & Motion", "外观与动效"],
  "settings.appearanceDesc": [
    "Premium Dark Liquid Glass is the default look; light theme and follow-system mode are available.",
    "默认采用 Premium Dark Liquid Glass 视觉；支持浅色主题与跟随系统。",
  ],
  "settings.theme": ["Theme", "主题"],
  "settings.themeDesc": [
    "Switches design tokens instantly across every panel and chart. System mode follows the Windows light/dark setting in real time.",
    "立即切换所有面板与图表的设计 Token；跟随系统时会随 Windows 深浅色设置实时变化。",
  ],
  "theme.dark": ["Dark", "深色"],
  "theme.light": ["Light", "浅色"],
  "theme.system": ["System", "跟随系统"],
  "settings.animations": ["Interface animations", "界面动效"],
  "settings.animationsDesc": [
    "Fade-in page transitions, subtle hover lift, numeric transitions and progress smoothing. The system prefers-reduced-motion setting is always respected.",
    "页面淡入、悬停轻抬、数字过渡与进度条平滑。始终遵循系统的“减少动态效果”设置。",
  ],
  "settings.animationsAria": ["Toggle interface animations", "切换界面动效"],
  "settings.language": ["Language", "界面语言"],
  "settings.languageDesc": [
    "Switches the interface and backend activity messages between English and Simplified Chinese.",
    "在 English 与简体中文之间切换界面与后端活动日志语言。",
  ],
  "settings.storage": ["Configuration storage", "配置存储"],
  "settings.storageDesc": [
    "Settings are stored by the backend as settings.json in the app config directory (com.aiguardian.desktop). No .env files are created.",
    "设置由后端保存为应用配置目录（com.aiguardian.desktop）下的 settings.json，不创建 .env 文件。",
  ],

  // 远程控制模式（Tailscale 网页控制台）
  "settings.remote": ["Remote control mode", "远程控制模式"],
  "settings.remoteDesc": [
    "Starts a token-protected web console on this machine's Tailscale address. Other devices in the same tailnet can open it in a browser to view GPU / service status, start or stop services, and read call records.",
    "在本机 Tailscale 地址上启动受令牌保护的网页控制台。同一 Tailscale 网络内的其他设备可用浏览器打开，查看 GPU 与服务状态、启停服务以及查看调用记录。",
  ],
  "settings.remoteEnable": ["Enable remote control", "启用远程控制"],
  "settings.remoteEnableDesc": [
    "Only reachable inside your Tailscale network; every API request requires the access token shown below.",
    "仅在 Tailscale 网络内可访问；所有接口请求都需要下方显示的访问令牌。",
  ],
  "settings.remoteEnableAria": ["Toggle remote control mode", "切换远程控制模式"],
  "settings.remotePort": ["Listening port", "监听端口"],
  "settings.remotePortDesc": [
    "TCP port of the remote web console (1024-65535). Changing it restarts the listener.",
    "远程控制网页监听的 TCP 端口（1024-65535）。修改后会自动重启监听。",
  ],
  "settings.remoteApply": ["Apply", "应用"],
  "settings.remotePortInvalid": ["Port must be an integer between 1024 and 65535", "端口必须是 1024-65535 之间的整数"],
  "settings.remoteStatus": ["Service status", "服务状态"],
  "settings.remoteRunning": ["Listening", "运行中"],
  "settings.remoteStopped": ["Stopped", "未运行"],
  "settings.remoteFailed": ["Failed to start", "启动失败"],
  "settings.remoteTailscaleIp": ["Tailscale IP", "Tailscale IP"],
  "settings.remoteNotDetected": ["Not detected", "未检测到"],
  "settings.remoteUrl": ["Access URL", "访问地址"],
  "settings.remoteCopy": ["Copy", "复制"],
  "settings.remoteCopied": ["Copied", "已复制"],
  "settings.remoteHint": [
    "Open this URL on another device in the same tailnet (it contains the access token — keep it private). If the device cannot connect, allow ai-guardian (or this port) in Windows Firewall.",
    "在同一 Tailscale 网络的其他设备浏览器中打开该地址即可（地址包含访问令牌，请勿泄露）。若其他设备无法访问，请在 Windows 防火墙中允许 ai-guardian 或放行该端口。",
  ],
  "settings.remoteDisabledHint": [
    "Turn on the switch to start the web console. The access token is generated automatically on first enable.",
    "打开开关即可启动网页控制台；首次开启时会自动生成访问令牌。",
  ],
  "settings.remoteError": ["Last error: {error}", "最近错误：{error}"],

  // ComfyUI 启动选项
  "settings.comfy": ["ComfyUI startup", "ComfyUI 启动选项"],
  "settings.comfyDesc": [
    "Options applied the next time ComfyUI is started from AI Guardian.",
    "下次在 AI Guardian 中启动 ComfyUI 时生效的选项。",
  ],
  "settings.comfyStable": ["Stable mode (disable Dynamic VRAM)", "稳定模式（禁用 Dynamic VRAM）"],
  "settings.comfyStableDesc": [
    "Adds --disable-dynamic-vram to the launch arguments. Works around an intermittent native crash when ComfyUI 0.47 loads the H3 text encoder through Dynamic VRAM; generation takes about a minute longer. Restart ComfyUI after changing this.",
    "启动时追加 --disable-dynamic-vram，规避 ComfyUI 0.47 通过 Dynamic VRAM 加载 H3 文本编码器时的偶发原生崩溃；生成耗时会增加约 1 分钟。修改后需重启 ComfyUI 生效。",
  ],
  "settings.comfyStableAria": ["Toggle ComfyUI stable mode", "切换 ComfyUI 稳定模式"],
  "settings.comfyOutputDir": ["Output folder", "生成输出目录"],
  "settings.comfyOutputDirDesc": [
    "Folder where ComfyUI saves generated videos and images (passed as --output-directory). Leave empty to use ComfyUI's default output folder. Restart ComfyUI after changing this.",
    "ComfyUI 生成视频与图片的保存目录（启动时作为 --output-directory 传入）。留空则使用 ComfyUI 默认输出目录。修改后需重启 ComfyUI 生效。",
  ],
  "settings.comfyOutputPlaceholder": [
    "e.g. D:\\AI\\ComfyUI-Output (empty = default)",
    "例如 D:\\AI\\ComfyUI-Output（留空 = 默认目录）",
  ],
  "settings.comfyOutputInvalid": [
    "Please enter an absolute path such as D:\\AI\\ComfyUI-Output (or leave empty for the default folder)",
    "请输入绝对路径，例如 D:\\AI\\ComfyUI-Output（留空表示使用默认目录）",
  ],
  "settings.comfyOpenOutput": ["Open folder", "打开目录"],
  "settings.comfyOpenOutputTitle": [
    "Open the effective output folder in Explorer",
    "在资源管理器中打开当前生效的输出目录",
  ],
  "settings.comfyOutputCurrent": ["Effective folder: {path}", "当前生效目录：{path}"],
  "settings.comfyOutputDefault": ["ComfyUI default output folder", "ComfyUI 默认输出目录"],
  "settings.comfyOpened": ["Opened: {path}", "已打开：{path}"],
  "settings.comfyOpenFailed": [
    "Failed to open output folder: {error}",
    "打开输出目录失败：{error}",
  ],

  // Qwen4 启动选项（上下文档位）
  "settings.qwen": ["Qwen4 startup", "Qwen4 启动选项"],
  "settings.qwenDesc": [
    "Options applied the next time Qwen4 (llama-server) is started from AI Guardian.",
    "下次在 AI Guardian 中启动 Qwen4（llama-server）时生效的选项。",
  ],
  "settings.qwenContext": ["Context window", "上下文窗口"],
  "settings.qwenContextDesc": [
    "How many tokens of context Qwen4 allocates at startup (passed as -c). Higher tiers hold longer conversations but are slower. Restart Qwen4 after changing.",
    "Qwen4 启动时分配的上下文长度（作为 -c 参数传入）。档位越高可容纳的对话越长，但速度越慢。修改后需重启 Qwen4 生效。",
  ],
  "settings.qwenContextAria": ["Select Qwen4 context size", "选择 Qwen4 上下文档位"],
  "settings.qwenContextTokens": ["{tokens} tokens", "{tokens} tokens"],
  "settings.qwenContextSpeed": [
    "Prompt {prompt} tok/s · Gen {gen} tok/s",
    "提示词 {prompt} tok/s · 生成 {gen} tok/s",
  ],
  "settings.qwenContextDefault": ["Default", "默认"],
  "settings.qwenContextCurrent": [
    "Current tier: {label} ({tokens} tokens) · takes effect on next Qwen4 start",
    "当前档位：{label}（{tokens} tokens）· 下次启动 Qwen4 时生效",
  ],
  "settings.qwenContextHint": [
    "Reference speed measured on this machine (RTX 4090 24GB, 20K-token prompt, q8_0 KV cache, mmap + flash attention). Every tier uses about 23GB of VRAM; actual speed varies by roughly ±10%.",
    "参考速度为本机实测（RTX 4090 24GB、20K token 提示词、q8_0 KV 缓存、mmap + flash attention）。各档位显存占用约 23GB，实际速度约有 ±10% 波动。",
  ],
  "settings.about": ["About", "关于"],
  "settings.aboutDesc": ["AI-Guardian Desktop · Tauri 2 + React", "AI-Guardian 桌面版 · Tauri 2 + React"],
  "about.version": ["Version", "版本"],
  "about.backend": ["Backend", "后端"],
  "about.connected": ["Connected", "已连接"],
  "about.connecting": ["Connecting…", "连接中…"],
  "about.offline": ["Offline", "离线"],
  "about.backendTime": ["Backend time", "后端时间"],
  "about.lastSync": ["Last sync", "最后同步"],
  "about.gpuTask": ["GPU task", "GPU 任务"],
  "about.qwenTask": ["Qwen4 task", "Qwen4 任务"],
  "about.comfyTask": ["ComfyUI task", "ComfyUI 任务"],
  "about.autoRefresh": ["Auto refresh", "自动刷新"],
  "about.enabled": ["Enabled", "已开启"],
  "about.disabled": ["Disabled", "已关闭"],
};

/**
 * 翻译函数：按语言与键取文案，并替换 {name} 占位符；缺失键时回退为键名本身。
 */
export function translate(
  lang: Language,
  key: string,
  vars?: Record<string, string | number>,
): string {
  const entry = DICT[key];
  let text = entry ? (lang === "zh" ? entry[1] : entry[0]) : key;
  if (vars) {
    for (const [k, v] of Object.entries(vars)) {
      text = text.replaceAll(`{${k}}`, String(v));
    }
  }
  return text;
}
