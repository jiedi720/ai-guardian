//! 前后端共享的数据传输对象（DTO）、设置模型与时间工具。
//! 所有结构使用 camelCase JSON 字段，枚举使用 snake_case，与前端 TypeScript 类型一一对应。

use serde::{Deserialize, Serialize};

use crate::monitor::GpuSnapshot;
use crate::services::{ServiceId, ServiceStatus};

/// 已知工作站 GPU 型号标签（与原 TUI 保持一致；现有 nvidia-smi 查询只返回数值指标）。
pub const GPU_MODEL_LABEL: &str = "NVIDIA GeForce RTX 4090";

// ----------------------------------------------------------------- 统一错误

/// 统一错误返回格式：所有命令失败时返回 `{ code, message }`。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApiError {
    pub code: String,
    pub message: String,
}

impl ApiError {
    /// 构造错误。
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

// ----------------------------------------------------------------- 状态枚举

/// GPU 任务状态机。
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GpuState {
    Initializing,
    Online,
    Error,
    Stale,
}

/// 服务任务状态机。
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ServiceState {
    Probing,
    Online,
    Degraded,
    Offline,
    Error,
    Timeout,
}

// ----------------------------------------------------------------- GPU DTO

/// GPU 快照 DTO。功耗 / 时钟 / 风扇字段现有采样接口不支持，恒为 None（前端显示 N/A）。
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GpuSnapshotDto {
    pub model: String,
    pub mem_used_mb: u64,
    pub mem_total_mb: u64,
    pub mem_used_pct: u8,
    pub mem_free_mb: u64,
    pub util_gpu_pct: u32,
    pub temp_c: u32,
    pub power_w: Option<f64>,
    pub gpu_clock_mhz: Option<u32>,
    pub mem_clock_mhz: Option<u32>,
    pub fan_pct: Option<u32>,
}

impl GpuSnapshotDto {
    /// 由真实采样快照构造 DTO。
    pub fn from_snapshot(s: &GpuSnapshot) -> Self {
        Self {
            model: GPU_MODEL_LABEL.to_string(),
            mem_used_mb: s.mem_used_mb,
            mem_total_mb: s.mem_total_mb,
            mem_used_pct: s.mem_used_pct(),
            mem_free_mb: s.mem_free_mb(),
            util_gpu_pct: s.util_gpu_pct,
            temp_c: s.temp_c,
            power_w: None,
            gpu_clock_mhz: None,
            mem_clock_mhz: None,
            fan_pct: None,
        }
    }
}

/// 历史曲线采样点（只来自真实采样）。
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GpuHistoryPoint {
    pub ts: u64,
    pub time: String,
    pub util: u32,
    pub vram_pct: u8,
    pub vram_used_mb: u64,
    pub temp_c: u32,
}

/// `gpu://updated` 事件载荷。
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GpuUpdateEvent {
    pub state: GpuState,
    pub snapshot: Option<GpuSnapshotDto>,
    pub updated_at: Option<String>,
    pub updated_at_ms: Option<u64>,
    pub last_attempt_at: Option<String>,
    pub last_error: Option<String>,
    pub point: Option<GpuHistoryPoint>,
}

// ----------------------------------------------------------------- 服务 DTO

/// 单个服务状态 DTO。
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ServiceStatusDto {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub display_name: String,
    pub state: ServiceState,
    pub port: u16,
    pub pid: Option<u32>,
    pub port_listening: bool,
    pub http_ok: bool,
    pub probed_at: Option<String>,
    pub probed_at_ms: Option<u64>,
    /// 启动时间：现有后端未采集该字段，恒为 None（前端显示 N/A）。
    pub started_at: Option<String>,
    pub busy: bool,
    pub busy_action: Option<String>,
    pub last_error: Option<String>,
}

// ----------------------------------------------------------------- 活动日志 DTO

/// 活动日志条目。
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEntryDto {
    pub id: u64,
    pub ts: u64,
    pub time: String,
    pub kind: String,
    pub message: String,
}

// ----------------------------------------------------------------- 监控汇总 DTO

/// `monitor://status` 事件载荷。
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MonitorStatusDto {
    pub gpu_state: GpuState,
    pub services: std::collections::BTreeMap<String, ServiceState>,
    pub auto_refresh: bool,
    pub backend_time: String,
}

/// 设置模型（同时用于持久化到 app config 目录的 settings.json）。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub auto_refresh: bool,
    pub gpu_interval_ms: u64,
    pub probe_interval_ms: u64,
    pub theme: String,
    pub animations: bool,
    /// 界面语言：zh（简体中文，默认）/ en（English）。
    #[serde(default = "default_language")]
    pub language: String,
}

/// 旧版本 settings.json 缺少 language 字段时的默认值。
fn default_language() -> String {
    "zh".to_string()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_refresh: true,
            gpu_interval_ms: 2000,
            probe_interval_ms: 2000,
            theme: "dark".to_string(),
            animations: true,
            language: default_language(),
        }
    }
}

impl Settings {
    /// 校验并规范化设置：间隔夹取到 500..=60000ms，主题仅允许 dark / light / system，
    /// 语言仅允许 zh / en。
    pub fn validate(mut self) -> Result<Self, ApiError> {
        self.gpu_interval_ms = self.gpu_interval_ms.clamp(500, 60_000);
        self.probe_interval_ms = self.probe_interval_ms.clamp(500, 60_000);
        match self.theme.as_str() {
            "dark" | "light" | "system" => {}
            other => {
                return Err(ApiError::new(
                    "INVALID_SETTINGS",
                    format!("Unsupported theme: {other} (expected dark | light | system)"),
                ))
            }
        }
        match self.language.as_str() {
            "zh" | "en" => {}
            other => {
                return Err(ApiError::new(
                    "INVALID_SETTINGS",
                    format!("Unsupported language: {other} (expected zh | en)"),
                ))
            }
        }
        Ok(self)
    }
}

/// 仪表盘首屏快照（前端加载 / 重新聚焦时同步状态用）。
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DashboardSnapshot {
    pub gpu: GpuUpdateEvent,
    pub services: Vec<ServiceStatusDto>,
    pub activity: Vec<ActivityEntryDto>,
    pub settings: Settings,
    pub monitor: MonitorStatusDto,
    pub version: String,
}

/// `get_gpu_status` 返回：当前 GPU 状态 + 真实历史采样。
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GpuStatusDto {
    pub update: GpuUpdateEvent,
    pub history: Vec<GpuHistoryPoint>,
}

/// `start_service` / `stop_service` 返回的真实执行结果。
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ActionResultDto {
    pub service_id: String,
    pub action: String,
    pub message: String,
    pub service: ServiceStatusDto,
}

/// `refresh_all` 返回。
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RefreshResultDto {
    pub triggered: bool,
}

// ----------------------------------------------------------------- 服务标识工具

/// 解析前端传入的 service_id（严格白名单校验）。
pub fn parse_service_key(key: &str) -> Result<ServiceId, ApiError> {
    match key {
        "qwen4" => Ok(ServiceId::Qwen4),
        "comfyui" => Ok(ServiceId::ComfyUI),
        other => Err(ApiError::new(
            "INVALID_SERVICE",
            format!("Unknown service id: {other} (allowed: qwen4 | comfyui)"),
        )),
    }
}

/// 服务 ID → 前端使用的字符串键。
pub fn service_key(id: ServiceId) -> &'static str {
    match id {
        ServiceId::Qwen4 => "qwen4",
        ServiceId::ComfyUI => "comfyui",
    }
}

/// 服务短名（卡片与日志展示）。
pub fn service_name(id: ServiceId) -> &'static str {
    match id {
        ServiceId::Qwen4 => "Qwen4-35B-A3B",
        ServiceId::ComfyUI => "ComfyUI H3",
    }
}

/// 服务类别副标题。
pub fn service_kind_label(id: ServiceId) -> &'static str {
    match id {
        ServiceId::Qwen4 => "LANGUAGE MODEL",
        ServiceId::ComfyUI => "GENERATIVE WORKSPACE",
    }
}

/// 服务状态 → 日志展示文案（英文）。
pub fn service_state_label(state: ServiceState) -> &'static str {
    match state {
        ServiceState::Probing => "PROBING",
        ServiceState::Online => "ONLINE",
        ServiceState::Degraded => "DEGRADED (port up, HTTP down)",
        ServiceState::Offline => "OFFLINE",
        ServiceState::Error => "ERROR",
        ServiceState::Timeout => "TIMEOUT",
    }
}

/// 服务状态 → 日志展示文案（中文）。
pub fn service_state_label_zh(state: ServiceState) -> &'static str {
    match state {
        ServiceState::Probing => "探测中",
        ServiceState::Online => "在线",
        ServiceState::Degraded => "降级（端口在线，HTTP 无响应）",
        ServiceState::Offline => "离线",
        ServiceState::Error => "错误",
        ServiceState::Timeout => "超时",
    }
}

/// 由服务状态快照构造 DTO（busy_action 由调用方另行传入）。
pub fn build_service_dto(
    id: ServiceId,
    state: ServiceState,
    status: Option<&ServiceStatus>,
    probed_at: Option<String>,
    probed_at_ms: Option<u64>,
    busy_action: Option<String>,
    last_error: Option<String>,
) -> ServiceStatusDto {
    ServiceStatusDto {
        id: service_key(id).to_string(),
        name: service_name(id).to_string(),
        kind: service_kind_label(id).to_string(),
        display_name: id.display_name().to_string(),
        state,
        port: id.port(),
        pid: status.and_then(|s| s.pid),
        port_listening: status.map_or(false, |s| s.port_listening),
        http_ok: status.map_or(false, |s| s.http_ok),
        probed_at,
        probed_at_ms,
        started_at: None,
        busy: busy_action.is_some(),
        busy_action,
        last_error,
    }
}

// ----------------------------------------------------------------- 时间工具

/// 当前 Unix 毫秒时间戳。
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Windows SYSTEMTIME 结构（零依赖读取本地时间）。
#[repr(C)]
struct SystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(lp_system_time: *mut SystemTime);
}

/// 当前本地时间，格式 HH:MM:SS。
pub fn now_hms() -> String {
    #[cfg(windows)]
    {
        let mut st = SystemTime {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        unsafe { GetLocalTime(&mut st) };
        format!("{:02}:{:02}:{:02}", st.hour, st.minute, st.second)
    }
    #[cfg(not(windows))]
    {
        "00:00:00".to_string()
    }
}
