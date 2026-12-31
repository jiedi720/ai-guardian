//! 前后端共享的数据传输对象（DTO）、设置模型与时间工具。
//! 所有结构使用 camelCase JSON 字段，枚举使用 snake_case，与前端 TypeScript 类型一一对应。

use serde::{Deserialize, Serialize};

use crate::monitor::{GpuProcess, GpuSnapshot};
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

/// 显存占用方：把 GPU 进程映射到已知 AI 模型 / 其他应用。
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GpuConsumerDto {
    /// 类型：qwen4（Qwen4-35B-A3B）/ comfyui（ComfyUI H3）/ other（其他应用）
    pub id: String,
    /// 展示名称（模型名或聚合名）
    pub name: String,
    /// 进程名（可执行文件名；其他应用为去重后的前几个进程名）
    pub process: Option<String>,
    /// 进程 PID（其他应用为 None）
    pub pid: Option<u32>,
    /// 占用显存 MB（驱动不提供时为 None）
    pub used_mb: Option<u64>,
    /// 是否在 GPU 进程列表中实际检测到（服务在线但未占用显存时为 false）
    pub active: bool,
    /// 进程数量（模型服务为 1，其他应用为聚合数量）
    pub process_count: u32,
}

/// 把 GPU 进程列表与服务状态映射为显存占用方列表：
/// - Qwen4 / ComfyUI 在线时归到对应模型（按 PID 或进程名匹配，匹配不到说明模型尚未加载 / 已卸载）；
/// - 其余 GPU 进程聚合为「其他应用」，带上前几个进程名与数量。
pub fn build_gpu_consumers(
    processes: &[GpuProcess],
    qwen_pid: Option<u32>,
    qwen_online: bool,
    comfy_pid: Option<u32>,
    comfy_online: bool,
) -> Vec<GpuConsumerDto> {
    let mut claimed = vec![false; processes.len()];
    let mut out = Vec::new();

    // Qwen4：按 PID 匹配，或进程名包含 llama-server（外部启动时也能识别）
    let qwen_hit = processes.iter().position(|p| {
        qwen_pid == Some(p.pid) || p.name.to_ascii_lowercase().contains("llama-server")
    });
    if let Some(i) = qwen_hit {
        claimed[i] = true;
    }
    if qwen_online || qwen_hit.is_some() {
        let p = qwen_hit.map(|i| &processes[i]);
        out.push(GpuConsumerDto {
            id: "qwen4".to_string(),
            name: "Qwen4-35B-A3B".to_string(),
            process: p.map(|p| p.name.clone()),
            pid: p.map(|p| p.pid),
            used_mb: p.and_then(|p| p.used_mb),
            active: p.is_some(),
            process_count: 1,
        });
    }

    // ComfyUI：在线时按 PID 匹配，或进程名包含 python（ComfyUI 由 venv python 运行）
    if comfy_online {
        let comfy_hit = processes
            .iter()
            .enumerate()
            .find(|(i, p)| {
                !claimed[*i]
                    && (comfy_pid == Some(p.pid) || p.name.to_ascii_lowercase().contains("python"))
            })
            .map(|(i, _)| i);
        if let Some(idx) = comfy_hit {
            claimed[idx] = true;
            let p = &processes[idx];
            out.push(GpuConsumerDto {
                id: "comfyui".to_string(),
                name: "ComfyUI H3".to_string(),
                process: Some(p.name.clone()),
                pid: Some(p.pid),
                used_mb: p.used_mb,
                active: true,
                process_count: 1,
            });
        } else {
            out.push(GpuConsumerDto {
                id: "comfyui".to_string(),
                name: "ComfyUI H3".to_string(),
                process: None,
                pid: None,
                used_mb: None,
                active: false,
                process_count: 1,
            });
        }
    }

    // 其余 GPU 进程聚合为「其他应用」
    let others: Vec<&GpuProcess> = processes
        .iter()
        .enumerate()
        .filter(|(i, _)| !claimed[*i])
        .map(|(_, p)| p)
        .collect();
    if !others.is_empty() {
        let mut names: Vec<String> = Vec::new();
        for p in &others {
            if !names.iter().any(|n| n.eq_ignore_ascii_case(&p.name)) {
                names.push(p.name.clone());
            }
        }
        names.truncate(4);
        let all_have_mem = others.iter().all(|p| p.used_mb.is_some());
        out.push(GpuConsumerDto {
            id: "other".to_string(),
            name: "Other".to_string(),
            process: if names.is_empty() {
                None
            } else {
                Some(names.join(", "))
            },
            pid: None,
            used_mb: if all_have_mem {
                Some(others.iter().filter_map(|p| p.used_mb).sum())
            } else {
                None
            },
            active: true,
            process_count: others.len() as u32,
        });
    }
    out
}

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
    /// 显存占用方（哪个模型 / 应用在占用显存）
    pub consumers: Vec<GpuConsumerDto>,
}

impl GpuSnapshotDto {
    /// 由真实采样快照与显存占用方列表构造 DTO。
    pub fn from_snapshot(s: &GpuSnapshot, consumers: Vec<GpuConsumerDto>) -> Self {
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
            consumers,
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
    /// 远程控制模式开关（通过 Tailscale 在浏览器中控制本机服务，默认关闭）。
    #[serde(default)]
    pub remote_enabled: bool,
    /// 远程控制网页监听端口（默认 18790，范围 1024-65535）。
    #[serde(default = "default_remote_port")]
    pub remote_port: u16,
    /// 远程控制访问令牌（开启远程控制时若为空 / 非法会自动生成 32 位十六进制令牌）。
    #[serde(default)]
    pub remote_token: String,
    /// ComfyUI 稳定模式：开启后启动 ComfyUI 时追加 `--disable-dynamic-vram`，
    /// 绕过 Dynamic VRAM 加载 H3 文本编码器时偶发的原生崩溃（默认关闭）。
    #[serde(default)]
    pub comfy_stable_mode: bool,
    /// ComfyUI 生成视频输出目录（绝对路径；空字符串表示使用 ComfyUI 默认的 `<ComfyUI>/output`）。
    #[serde(default)]
    pub comfy_output_dir: String,
    /// Qwen4 启动上下文档位（tokens）：只能取 `QWEN_CONTEXT_TIERS` 中的值，默认 750K（768000）。
    #[serde(default = "default_qwen_context")]
    pub qwen_context: u32,
}

/// Qwen4 可选上下文档位（tokens）：250K / 500K / 750K / 1M（每 250K 一档）。
/// 模型原生支持到 1M（1048576），本机 24GB 显存 + 128GB 内存下各档位配合 `--fit on` 均可加载运行。
pub const QWEN_CONTEXT_TIERS: &[u32] = &[256_000, 512_000, 768_000, 1_048_576];

/// 默认 Qwen4 上下文档位：750K（750 × 1024 = 768000 tokens）。
pub const QWEN_CONTEXT_DEFAULT: u32 = 768_000;

/// 旧版本 settings.json 缺少 language 字段时的默认值。
fn default_language() -> String {
    "zh".to_string()
}

/// 旧版本 settings.json 缺少 remote_port 字段时的默认值。
fn default_remote_port() -> u16 {
    18790
}

/// 旧版本 settings.json 缺少 qwen_context 字段时的默认值（750K）。
fn default_qwen_context() -> u32 {
    QWEN_CONTEXT_DEFAULT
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
            remote_enabled: false,
            remote_port: default_remote_port(),
            remote_token: String::new(),
            comfy_stable_mode: false,
            comfy_output_dir: String::new(),
            qwen_context: QWEN_CONTEXT_DEFAULT,
        }
    }
}

impl Settings {
    /// 校验并规范化设置：间隔夹取到 500..=60000ms，主题仅允许 dark / light / system，
    /// 语言仅允许 zh / en，远程控制端口仅允许 1024-65535，开启远程控制时确保令牌有效，
    /// Qwen4 上下文仅允许预设档位，ComfyUI 输出目录非空时必须为绝对路径。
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
        if !(1024..=65535).contains(&self.remote_port) {
            return Err(ApiError::new(
                "INVALID_SETTINGS",
                format!(
                    "Unsupported remote port: {} (expected 1024-65535)",
                    self.remote_port
                ),
            ));
        }
        self.remote_token = self.remote_token.trim().to_string();
        // 开启远程控制时必须拥有合法令牌，缺失或非法时自动生成新令牌
        if self.remote_enabled && !is_valid_remote_token(&self.remote_token) {
            self.remote_token = generate_remote_token();
        }
        // ComfyUI 输出目录：空字符串表示默认目录；非空必须是绝对路径
        self.comfy_output_dir = self.comfy_output_dir.trim().to_string();
        if !self.comfy_output_dir.is_empty()
            && !std::path::Path::new(&self.comfy_output_dir).is_absolute()
        {
            return Err(ApiError::new(
                "INVALID_SETTINGS",
                format!(
                    "Unsupported ComfyUI output directory: {} (expected an absolute path)",
                    self.comfy_output_dir
                ),
            ));
        }
        // Qwen4 上下文只允许预设档位，避免写入超出模型上限或不受支持的数值
        if !QWEN_CONTEXT_TIERS.contains(&self.qwen_context) {
            return Err(ApiError::new(
                "INVALID_SETTINGS",
                format!(
                    "Unsupported Qwen4 context size: {} (allowed: {:?})",
                    self.qwen_context, QWEN_CONTEXT_TIERS
                ),
            ));
        }
        Ok(self)
    }
}

/// 判断远程控制令牌是否合法：长度 16~128，仅允许 ASCII 字母、数字、'-'、'_'。
pub fn is_valid_remote_token(token: &str) -> bool {
    (16..=128).contains(&token.len())
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// 生成 32 位十六进制远程控制访问令牌（优先使用 Windows 系统安全随机源）。
pub fn generate_remote_token() -> String {
    #[cfg(windows)]
    {
        #[link(name = "bcrypt")]
        extern "system" {
            fn BCryptGenRandom(
                algorithm: *mut std::ffi::c_void,
                buffer: *mut u8,
                len: u32,
                flags: u32,
            ) -> i32;
        }
        const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 2;
        let mut buf = [0u8; 16];
        let ok = unsafe {
            BCryptGenRandom(
                std::ptr::null_mut(),
                buf.as_mut_ptr(),
                buf.len() as u32,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        } == 0;
        if ok {
            return buf.iter().map(|b| format!("{b:02x}")).collect();
        }
    }
    // 兜底：时间戳 + 进程号混合（系统随机源不可用时才会走到这里）
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut x = nanos ^ ((std::process::id() as u64) << 32) ^ 0x9E37_79B9_7F4A_7C15;
    let mut out = String::new();
    for _ in 0..4 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.push_str(&format!("{x:016x}"));
    }
    out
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

// ----------------------------------------------------------------- Qwen 调用记录 DTO

/// 单次 Qwen4（llama-server）请求的调用记录（解析自运行日志的 slot print_timing 行）。
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QwenCallRecord {
    /// 估算的调用发生时间（毫秒时间戳，由日志写入时间反推，误差约 1~2 秒）
    pub at_ms: Option<u64>,
    /// 提示词（prefill）token 数
    pub prompt_tokens: u64,
    /// 提示词处理耗时（毫秒，约等于首 token 延迟）
    pub prompt_ms: f64,
    /// 提示词处理速度（token/s）
    pub prompt_tps: Option<f64>,
    /// 生成 token 数
    pub eval_tokens: u64,
    /// 生成耗时（毫秒）
    pub eval_ms: f64,
    /// 生成速度（token/s）
    pub eval_tps: Option<f64>,
    /// 总 token 数
    pub total_tokens: u64,
    /// 总耗时（毫秒）
    pub total_ms: f64,
    /// 本次请求发送给模型的完整提示词（已应用聊天模板；None 表示未记录到）
    pub prompt: Option<String>,
    /// 提示词是否因过长被截断（完整内容见日志旁的 prompts 目录）
    pub prompt_truncated: bool,
    /// 配对到的提示词文件名（位于日志旁的 prompts 目录；None 表示未配对到）
    pub prompt_file: Option<String>,
}

/// Qwen4 累计 token 统计（持久化在日志目录旁的 JSON 文件中，跨 Qwen4 重启累计）。
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QwenUsageTotals {
    /// 累计完成的请求数
    pub requests: u64,
    /// 累计提示词（prefill）token 数
    pub prompt_tokens: u64,
    /// 累计生成 token 数
    pub generated_tokens: u64,
    /// 累计总 token 数（提示词 + 生成）
    pub total_tokens: u64,
}

/// Qwen4 单个时间桶（按天或按月）的 token 用量统计。
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QwenUsageBucket {
    /// 时间键：按天为 YYYY-MM-DD，按月为 YYYY-MM
    pub period: String,
    /// 该时段完成的请求数
    pub requests: u64,
    /// 提示词（prefill）token 数
    pub prompt_tokens: u64,
    /// 生成 token 数
    pub generated_tokens: u64,
    /// 总 token 数（提示词 + 生成）
    pub total_tokens: u64,
}

/// `get_qwen_call_logs` 返回：日志文件路径、最后写入时间、调用记录（最新在前，最多 200 条）
/// 与跨重启累计的 token 统计（累计值、每日用量、每月用量）。
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct QwenCallLogsDto {
    pub log_path: String,
    pub updated_at_ms: Option<u64>,
    pub records: Vec<QwenCallRecord>,
    pub totals: QwenUsageTotals,
    /// 按本地日期（YYYY-MM-DD）汇总的每日用量（按日期升序）
    pub daily: Vec<QwenUsageBucket>,
    /// 按本地月份（YYYY-MM）汇总的每月用量（按月升序）
    pub monthly: Vec<QwenUsageBucket>,
}

// ----------------------------------------------------------------- ComfyUI 生成记录 DTO

/// 单次 ComfyUI 工作流执行记录（来自 ComfyUI `/history` 接口，并缓存到本地 JSON）。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ComfyCallRecord {
    /// ComfyUI 的 prompt_id
    pub id: String,
    /// 执行开始时间（毫秒时间戳；取 execution_start，缺失时取提交时间）
    pub at_ms: Option<u64>,
    /// 执行结果：success / error / interrupted / unknown
    pub status: String,
    /// 执行耗时（毫秒）
    pub duration_ms: Option<u64>,
    /// 输出条目数量（图像 / 视频 / 文本等）
    pub outputs_count: u64,
    /// 工作流节点数量
    pub node_count: u64,
    /// 工作流节点显示名（节点标题，缺失时为 class_type），按节点顺序排列
    pub nodes: Vec<String>,
    /// 从工作流节点中提取的文本提示词（None 表示工作流中没有文本输入）
    pub prompt: Option<String>,
    /// 提示词是否因过长被截断
    pub prompt_truncated: bool,
    /// 失败原因（节点类型 + 异常信息）
    pub error: Option<String>,
}

/// `get_comfy_call_logs` 返回：缓存文件路径、ComfyUI 是否在线与生成记录（最新在前，最多 200 条）。
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ComfyCallLogsDto {
    pub log_path: String,
    pub updated_at_ms: Option<u64>,
    /// ComfyUI 当前是否可访问（未运行时返回上次缓存的记录）
    pub running: bool,
    pub records: Vec<ComfyCallRecord>,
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

/// 构造全零的 Windows SYSTEMTIME（供 GetLocalTime 填充）。
fn zero_system_time() -> SystemTime {
    SystemTime {
        year: 0,
        month: 0,
        day_of_week: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        milliseconds: 0,
    }
}

/// 当前本地时间，格式 HH:MM:SS。
pub fn now_hms() -> String {
    #[cfg(windows)]
    {
        let mut st = zero_system_time();
        unsafe { GetLocalTime(&mut st) };
        format!("{:02}:{:02}:{:02}", st.hour, st.minute, st.second)
    }
    #[cfg(not(windows))]
    {
        "00:00:00".to_string()
    }
}

/// 当前本地时区相对 UTC 的偏移毫秒数（Windows 下用本地时间与 UTC 时间差计算，取整到分钟；非 Windows 返回 0）。
fn local_utc_offset_ms() -> i64 {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct FileTime {
            low: u32,
            high: u32,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn SystemTimeToFileTime(
                lp_system_time: *const SystemTime,
                lp_file_time: *mut FileTime,
            ) -> i32;
        }
        let mut st = zero_system_time();
        unsafe { GetLocalTime(&mut st) };
        let mut ft = FileTime { low: 0, high: 0 };
        if unsafe { SystemTimeToFileTime(&st, &mut ft) } != 0 {
            let ticks = ((ft.high as i64) << 32) | ft.low as i64;
            // FILETIME（1601-01-01 起的 100ns）→ Unix 毫秒
            let local_as_utc_ms = ticks / 10_000 - 11_644_473_600_000;
            let diff = local_as_utc_ms - now_ms() as i64;
            return (diff / 60_000) * 60_000;
        }
        0
    }
    #[cfg(not(windows))]
    {
        0
    }
}

/// 公历日期换算：自 1970-01-01 起的天数 → (年, 月, 日)。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 把 Unix 毫秒时间戳转为本地日期字符串（YYYY-MM-DD），用于按天汇总 token 用量。
pub fn local_date_from_ms(ms: u64) -> String {
    let offset = local_utc_offset_ms();
    let local_ms = ms as i64 + offset;
    let days = local_ms.div_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// 当前本地日期字符串（YYYY-MM-DD），直接取自系统本地时间。
pub fn today_local_date() -> String {
    #[cfg(windows)]
    {
        let mut st = zero_system_time();
        unsafe { GetLocalTime(&mut st) };
        format!("{:04}-{:02}-{:02}", st.year, st.month, st.day)
    }
    #[cfg(not(windows))]
    {
        local_date_from_ms(now_ms())
    }
}
