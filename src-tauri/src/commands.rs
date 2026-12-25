//! Tauri Commands：前端唯一可调用的后端接口（全部白名单化，统一 ApiError 返回格式）。

use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};

use crate::models::*;
use crate::state::{execute_action, MonitorState};

/// 全局状态别名。
type AppState<'a> = State<'a, Arc<MonitorState>>;

/// 仪表盘首屏快照（窗口加载 / 重新聚焦 / 前端重载时同步状态）。
#[tauri::command]
pub fn get_dashboard_snapshot(state: AppState) -> Result<DashboardSnapshot, ApiError> {
    Ok(state.dashboard())
}

/// 当前 GPU 状态 + 真实历史采样（用于 GPU Monitor 页面图表）。
#[tauri::command]
pub fn get_gpu_status(state: AppState) -> Result<GpuStatusDto, ApiError> {
    Ok(state.gpu_status())
}

/// 查询单个服务状态（service_id 白名单校验）。
#[tauri::command]
pub fn get_service_status(
    service_id: String,
    state: AppState,
) -> Result<ServiceStatusDto, ApiError> {
    let sid = parse_service_key(&service_id)?;
    Ok(state.service_dto(sid))
}

/// 启动服务：调用现有 ServiceManager::start，返回真实执行结果。
#[tauri::command]
pub async fn start_service(
    service_id: String,
    app: AppHandle,
    state: AppState<'_>,
) -> Result<ActionResultDto, ApiError> {
    let sid = parse_service_key(&service_id)?;
    let st: Arc<MonitorState> = Arc::clone(&state);
    execute_action(app, st, sid, true).await
}

/// 停止服务：调用现有 ServiceManager::stop，返回真实执行结果。
#[tauri::command]
pub async fn stop_service(
    service_id: String,
    app: AppHandle,
    state: AppState<'_>,
) -> Result<ActionResultDto, ApiError> {
    let sid = parse_service_key(&service_id)?;
    let st: Arc<MonitorState> = Arc::clone(&state);
    execute_action(app, st, sid, false).await
}

/// 立即触发一轮 GPU / Qwen4 / ComfyUI 刷新（即使关闭了自动刷新也生效）。
#[tauri::command]
pub fn refresh_all(state: AppState) -> Result<RefreshResultDto, ApiError> {
    state.request_force_all();
    state.wake();
    Ok(RefreshResultDto { triggered: true })
}

/// 获取全部活动日志（新→旧）。
#[tauri::command]
pub fn get_activity_logs(state: AppState) -> Result<Vec<ActivityEntryDto>, ApiError> {
    Ok(state.activity_logs())
}

/// 清空活动日志并通知前端。
#[tauri::command]
pub fn clear_activity_logs(
    app: AppHandle,
    state: AppState,
) -> Result<Vec<ActivityEntryDto>, ApiError> {
    state.clear_activity();
    let _ = app.emit("activity://cleared", ());
    Ok(state.activity_logs())
}

/// 应用版本号。
#[tauri::command]
pub fn get_app_version() -> Result<String, ApiError> {
    Ok(env!("CARGO_PKG_VERSION").to_string())
}

/// 读取当前设置。
#[tauri::command]
pub fn get_settings(state: AppState) -> Result<Settings, ApiError> {
    Ok(state.settings())
}

/// 更新设置：校验 → 持久化到 app config 目录 → 立即生效（刷新间隔 / 自动刷新开关）。
#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: AppState,
    settings: Settings,
) -> Result<Settings, ApiError> {
    let saved = state.update_settings(&app, settings)?;
    let _ = app.emit("monitor://status", &state.monitor_status());
    Ok(saved)
}
