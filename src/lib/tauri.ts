import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type {
  ActionResultDto,
  ActivityEntryDto,
  ApiError,
  DashboardSnapshot,
  GpuStatusDto,
  GpuUpdateEvent,
  MonitorStatusDto,
  RefreshResultDto,
  ServiceId,
  ServiceStatusDto,
  Settings,
} from "@/types";

/** 后端事件名常量 */
export const EVENTS = {
  gpuUpdated: "gpu://updated",
  serviceUpdated: "service://updated",
  activityNew: "activity://new",
  activityCleared: "activity://cleared",
  monitorStatus: "monitor://status",
} as const;

/** 是否运行在 Tauri WebView 中（普通浏览器预览时给出明确错误） */
export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** 统一调用入口：浏览器预览时抛出 NO_BACKEND，不伪造数据 */
async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) {
    const err: ApiError = {
      code: "NO_BACKEND",
      message: "Tauri backend is not available (open the app through the desktop shell)",
    };
    throw err;
  }
  return invoke<T>(cmd, args);
}

/** 获取仪表盘首屏快照 */
export function getDashboardSnapshot() {
  return call<DashboardSnapshot>("get_dashboard_snapshot");
}

/** 获取 GPU 状态与真实历史采样 */
export function getGpuStatus() {
  return call<GpuStatusDto>("get_gpu_status");
}

/** 查询单个服务状态 */
export function getServiceStatus(serviceId: ServiceId) {
  return call<ServiceStatusDto>("get_service_status", { serviceId });
}

/** 启动服务（返回后端真实执行结果） */
export function startService(serviceId: ServiceId) {
  return call<ActionResultDto>("start_service", { serviceId });
}

/** 停止服务（返回后端真实执行结果） */
export function stopService(serviceId: ServiceId) {
  return call<ActionResultDto>("stop_service", { serviceId });
}

/** 立即触发一轮全量刷新 */
export function refreshAll() {
  return call<RefreshResultDto>("refresh_all");
}

/** 读取全部活动日志 */
export function getActivityLogs() {
  return call<ActivityEntryDto[]>("get_activity_logs");
}

/** 清空活动日志 */
export function clearActivityLogs() {
  return call<ActivityEntryDto[]>("clear_activity_logs");
}

/** 读取应用版本 */
export function getAppVersion() {
  return call<string>("get_app_version");
}

/** 读取设置 */
export function getSettings() {
  return call<Settings>("get_settings");
}

/** 更新设置（后端校验、持久化并立即生效） */
export function updateSettings(settings: Settings) {
  return call<Settings>("update_settings", { settings });
}

/** 订阅后端事件；非 Tauri 环境返回空清理函数 */
export async function subscribe<T>(
  event: string,
  handler: (payload: T) => void,
): Promise<UnlistenFn> {
  if (!isTauri()) {
    return () => {};
  }
  return listen<T>(event, (e) => handler(e.payload));
}

/** 事件载荷类型导出（供 hooks 使用） */
export type {
  GpuUpdateEvent,
  MonitorStatusDto,
  ServiceStatusDto,
  ActivityEntryDto,
};
