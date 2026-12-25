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
