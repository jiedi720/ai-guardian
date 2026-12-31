import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type {
  ActionResultDto,
  ActivityEntryDto,
  ApiError,
  ComfyCallLogsDto,
  ComfyProgressDto,
  DashboardSnapshot,
  GpuStatusDto,
  GpuUpdateEvent,
  MonitorStatusDto,
  QwenCallLogsDto,
  RefreshResultDto,
  RemoteStatusDto,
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
  comfyProgress: "comfy://progress",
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

/** 在资源管理器中定位并选中指定服务的运行日志文件 */
export function openServiceLog(serviceId: ServiceId) {
  return call<string>("open_service_log", { serviceId });
}

/** 在系统默认浏览器中打开 ComfyUI 页面（服务未运行时后端返回错误） */
export function openComfyuiPage() {
  return call<string>("open_comfyui_page");
}

/** 在资源管理器中打开 ComfyUI 生成视频输出目录（不存在时后端自动创建），返回实际路径 */
export function openComfyOutput() {
  return call<string>("open_comfy_output");
}

/** 读取 ComfyUI 当前生成进度快照 */
export function getComfyProgress() {
  return call<ComfyProgressDto>("get_comfy_progress");
}

/** 读取 Qwen4（llama-server）运行日志中解析出的调用记录（最新在前，最多 200 条） */
export function getQwenCallLogs() {
  return call<QwenCallLogsDto>("get_qwen_call_logs");
}

/** 读取 Qwen4 某条调用对应的完整提示词（按提示词文件名从日志旁的 prompts 目录读取） */
export function getQwenPrompt(file: string) {
  return call<string>("get_qwen_prompt", { file });
}

/** 读取 ComfyUI 工作流执行记录（来自 /history 与本地缓存，最新在前，最多 200 条） */
export function getComfyCallLogs() {
  return call<ComfyCallLogsDto>("get_comfy_call_logs");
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

/** 读取远程控制服务状态（是否运行、访问地址、Tailscale IP、最近错误） */
export function getRemoteStatus() {
  return call<RemoteStatusDto>("get_remote_status");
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
