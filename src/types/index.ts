// 与 Rust 后端 DTO 一一对应的类型定义（camelCase 字段 / snake_case 枚举）

export type GpuState = "initializing" | "online" | "error" | "stale";

export type ServiceState =
  | "probing"
  | "online"
  | "degraded"
  | "offline"
  | "error"
  | "timeout";

export type ServiceId = "qwen4" | "comfyui";

export type ActivityKind = "info" | "action" | "ok" | "warn" | "error";

export type SystemStatus = "operational" | "attention" | "syncing" | "busy";

/** 后端统一错误格式 */
export interface ApiError {
  code: string;
  message: string;
}

export interface GpuSnapshotDto {
  model: string;
  memUsedMb: number;
  memTotalMb: number;
  memUsedPct: number;
  memFreeMb: number;
  utilGpuPct: number;
  tempC: number;
  /** 现有采样接口不支持，恒为 null（前端显示 N/A） */
  powerW: number | null;
  gpuClockMhz: number | null;
  memClockMhz: number | null;
  fanPct: number | null;
  /** 显存占用方（哪个模型 / 应用在占用显存） */
  consumers: GpuConsumerDto[];
}

/** 显存占用方：GPU 进程映射到已知模型 / 服务或其他应用 */
export interface GpuConsumerDto {
  /** 类型：qwen4（Qwen4-35B-A3B）/ comfyui（ComfyUI H3）/ other（其他应用） */
  id: string;
  /** 展示名称 */
  name: string;
  /** 进程名（其他应用为去重后的前几个进程名） */
  process: string | null;
  /** 进程 PID（其他应用为 null） */
  pid: number | null;
  /** 占用显存 MB（驱动不提供时为 null） */
  usedMb: number | null;
  /** 是否在 GPU 进程列表中实际检测到 */
  active: boolean;
  /** 进程数量 */
  processCount: number;
}

export interface GpuHistoryPoint {
  ts: number;
  time: string;
  util: number;
  vramPct: number;
  vramUsedMb: number;
  tempC: number;
}

export interface GpuUpdateEvent {
  state: GpuState;
  snapshot: GpuSnapshotDto | null;
  updatedAt: string | null;
  updatedAtMs: number | null;
  lastAttemptAt: string | null;
  lastError: string | null;
  point: GpuHistoryPoint | null;
}

export interface GpuStatusDto {
  update: GpuUpdateEvent;
  history: GpuHistoryPoint[];
}

export interface ServiceStatusDto {
  id: ServiceId;
  name: string;
  kind: string;
  displayName: string;
  state: ServiceState;
  port: number;
  pid: number | null;
  portListening: boolean;
  httpOk: boolean;
  probedAt: string | null;
  probedAtMs: number | null;
  startedAt: string | null;
  busy: boolean;
  busyAction: string | null;
  lastError: string | null;
}

export interface ActivityEntryDto {
  id: number;
  ts: number;
  time: string;
  kind: ActivityKind;
  message: string;
}

export interface MonitorStatusDto {
  gpuState: GpuState;
  services: Record<ServiceId, ServiceState>;
  autoRefresh: boolean;
  backendTime: string;
}

/** 主题模式：dark 深色 / light 浅色 / system 跟随 Windows 深浅色 */
export type ThemeMode = "dark" | "light" | "system";

/** 界面语言：zh 简体中文 / en English */
export type Language = "zh" | "en";

export interface Settings {
  autoRefresh: boolean;
  gpuIntervalMs: number;
  probeIntervalMs: number;
  theme: ThemeMode;
  animations: boolean;
  language: Language;
  /** 远程控制模式开关（Tailscale 内浏览器控制，默认关闭） */
  remoteEnabled: boolean;
  /** 远程控制网页监听端口（1024-65535，默认 18790） */
  remotePort: number;
  /** 远程控制访问令牌（开启时由后端自动生成） */
  remoteToken: string;
  /** ComfyUI 稳定模式：启动时追加 --disable-dynamic-vram（默认关闭） */
  comfyStableMode: boolean;
  /** ComfyUI 生成视频输出目录（空字符串表示 ComfyUI 默认目录） */
  comfyOutputDir: string;
  /** Qwen4 启动上下文档位（tokens）：仅允许后端预设档位，默认 750K（768000） */
  qwenContext: number;
}

/** `get_remote_status` 返回：远程控制服务运行状态与访问地址 */
export interface RemoteStatusDto {
  enabled: boolean;
  running: boolean;
  port: number;
  bindIp: string | null;
  tailscaleIp: string | null;
  url: string | null;
  token: string;
  error: string | null;
}

export interface DashboardSnapshot {
  gpu: GpuUpdateEvent;
  services: ServiceStatusDto[];
  activity: ActivityEntryDto[];
  settings: Settings;
  monitor: MonitorStatusDto;
  version: string;
}

export interface ActionResultDto {
  serviceId: ServiceId;
  action: string;
  message: string;
  service: ServiceStatusDto;
}

export interface RefreshResultDto {
  triggered: boolean;
}

/** 前端服务操作状态（仅反映后端返回的真实结果） */
export interface ServiceActionState {
  pending: "start" | "stop" | null;
  message: string | null;
  error: string | null;
}

/** 单次 Qwen4（llama-server）请求的调用记录（解析自运行日志的 slot print_timing 行） */
export interface QwenCallRecord {
  /** 估算的调用时间（毫秒时间戳，由日志写入时间反推） */
  atMs: number | null;
  /** 提示词（prefill）token 数 */
  promptTokens: number;
  /** 提示词处理耗时（毫秒，约等于首 token 延迟） */
  promptMs: number;
  /** 提示词处理速度（token/s） */
  promptTps: number | null;
  /** 生成 token 数 */
  evalTokens: number;
  /** 生成耗时（毫秒） */
  evalMs: number;
  /** 生成速度（token/s） */
  evalTps: number | null;
  /** 总 token 数 */
  totalTokens: number;
  /** 总耗时（毫秒） */
  totalMs: number;
  /** 本次请求发送给模型的完整提示词（已应用聊天模板；null 表示未记录到） */
  prompt: string | null;
  /** 提示词是否因过长被截断（完整内容见日志旁的 prompts 目录） */
  promptTruncated: boolean;
  /** 配对到的提示词文件名（位于日志旁的 prompts 目录；null 表示未配对到） */
  promptFile: string | null;
}

/** Qwen4 累计 token 统计（跨 Qwen4 重启累计，持久化在日志目录旁的 JSON 文件中） */
export interface QwenUsageTotals {
  /** 累计完成的请求数 */
  requests: number;
  /** 累计提示词（prefill）token 数 */
  promptTokens: number;
  /** 累计生成 token 数 */
  generatedTokens: number;
  /** 累计总 token 数（提示词 + 生成） */
  totalTokens: number;
}

/** Qwen4 单个时间桶（按天 YYYY-MM-DD / 按月 YYYY-MM）的 token 用量 */
export interface QwenUsageBucket {
  period: string;
  requests: number;
  promptTokens: number;
  generatedTokens: number;
  totalTokens: number;
}

/** `get_qwen_call_logs` 返回：日志路径、最后写入时间、调用记录、累计 token 统计与每日 / 每月用量 */
export interface QwenCallLogsDto {
  logPath: string;
  updatedAtMs: number | null;
  records: QwenCallRecord[];
  totals: QwenUsageTotals;
  /** 按本地日期（YYYY-MM-DD）汇总的每日用量（升序） */
  daily: QwenUsageBucket[];
  /** 按本地月份（YYYY-MM）汇总的每月用量（升序） */
  monthly: QwenUsageBucket[];
}

/** 单次 ComfyUI 工作流执行记录（来自 ComfyUI /history 并缓存到本地） */
export interface ComfyCallRecord {
  /** ComfyUI 的 prompt_id */
  id: string;
  /** 执行开始时间（毫秒时间戳） */
  atMs: number | null;
  /** 执行结果：success / error / interrupted / unknown */
  status: string;
  /** 执行耗时（毫秒） */
  durationMs: number | null;
  /** 输出条目数量 */
  outputsCount: number;
  /** 工作流节点数量 */
  nodeCount: number;
  /** 工作流节点显示名（按节点顺序） */
  nodes: string[];
  /** 从工作流节点中提取的文本提示词（null 表示没有文本输入） */
  prompt: string | null;
  /** 提示词是否因过长被截断 */
  promptTruncated: boolean;
  /** 失败原因（节点类型 + 异常信息） */
  error: string | null;
}

/** `get_comfy_call_logs` 返回：缓存路径、ComfyUI 是否在线与生成记录（最新在前，最多 200 条） */
export interface ComfyCallLogsDto {
  logPath: string;
  updatedAtMs: number | null;
  running: boolean;
  records: ComfyCallRecord[];
}

/** ComfyUI 生成进度状态：idle 空闲 / queued 排队中 / running 执行中 / offline 未运行 */
export type ComfyProgressState = "idle" | "queued" | "running" | "offline";

/** ComfyUI 当前生成进度（`comfy://progress` 事件载荷 / `get_comfy_progress` 返回值） */
export interface ComfyProgressDto {
  state: ComfyProgressState;
  /** 当前执行的 prompt_id */
  promptId: string | null;
  /** 当前执行节点 id */
  nodeId: string | null;
  /** 当前执行节点名称（节点标题或 class_type） */
  nodeName: string | null;
  /** 当前节点已完成步数 / 已处理数量 */
  value: number;
  /** 当前节点总步数 / 总数量（0 表示该节点未上报步数） */
  max: number;
  /** 当前节点百分比（0-100；未上报步数时为 null） */
  percent: number | null;
  /** 队列中等待的任务数量 */
  queuePending: number;
  /** 本次生成开始时间（毫秒时间戳） */
  startedAtMs: number | null;
  /** 最近一次采集时间（毫秒时间戳） */
  updatedAtMs: number;
}
