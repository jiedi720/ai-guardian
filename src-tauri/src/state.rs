//! 监控状态中心与独立后台采样任务。
//!
//! 设计要点：
//!   - GPU / Qwen4 / ComfyUI 三个任务各自独立的 tokio 循环 + 独立 spawn_blocking 工作线程，
//!     互不阻塞；任一任务卡住、超时或失败都不会影响其他任务的状态更新。
//!   - 每个任务独立维护状态机、更新时间、超时与世代号（seq）：过期结果直接丢弃，
//!     不会覆盖更新的数据；`busy` 标记保证同一任务不会并发启动多个阻塞线程。
//!   - 采样线程通过 oneshot 回传结果，循环用 `tokio::time::timeout` 等待；超时后不再重复
//!     启动同类任务直到上一次阻塞调用真正返回（spawn_blocking 无法被强制终止）。
//!   - 状态变更通过 `apply_*` 纯数据方法完成并返回待推送载荷，由循环 / 命令负责 emit 事件，
//!     便于单元测试在不依赖 Tauri 运行时的情况下验证状态机。

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;

use crate::models::*;
use crate::monitor::{sample_gpu, GpuSnapshot};
use crate::services::{ServiceId, ServiceManager, ServiceStatus};

/// GPU 采样超时。
pub const GPU_TIMEOUT: Duration = Duration::from_millis(3000);
/// 单个服务探测超时。
pub const PROBE_TIMEOUT: Duration = Duration::from_millis(5000);
/// 启停动作超时（启动 Qwen4 最多 60s、ComfyUI 最多 90s，留出余量）。
pub const ACTION_TIMEOUT: Duration = Duration::from_secs(150);
/// GPU 历史采样点上限（约 15 分钟 @ 500ms 的最坏情况）。
const HISTORY_CAP: usize = 2000;
/// 活动日志上限。
const ACTIVITY_CAP: usize = 500;

/// 服务探测失败原因。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProbeFailure {
    Timeout,
    Error(String),
}

/// GPU 采样应用后的结果（待推送载荷）。
pub struct GpuApplied {
    pub update: GpuUpdateEvent,
    pub activity: Option<(String, String)>,
}

/// 服务探测应用后的结果（待推送载荷）。
pub struct ServiceApplied {
    pub dto: ServiceStatusDto,
    pub activity: Option<(String, String)>,
}

/// GPU 任务槽位。
#[derive(Clone)]
struct GpuSlot {
    state: GpuState,
    snapshot: Option<GpuSnapshot>,
    updated_at: Option<String>,
    updated_at_ms: Option<u64>,
    last_attempt_at: Option<String>,
    last_error: Option<String>,
}

/// 服务任务槽位。
#[derive(Clone)]
struct ServiceSlot {
    state: ServiceState,
    status: Option<ServiceStatus>,
    probed_at: Option<String>,
    probed_at_ms: Option<u64>,
    last_error: Option<String>,
    busy_action: Option<String>,
}

/// 受锁保护的监控数据。
struct Inner {
    gpu: GpuSlot,
    qwen: ServiceSlot,
    comfy: ServiceSlot,
    history: VecDeque<GpuHistoryPoint>,
    activity: VecDeque<ActivityEntryDto>,
}

impl Inner {
    /// 新实例：GPU 为 INITIALIZING，服务为 PROBING。
    fn new() -> Self {
        let gpu = GpuSlot {
            state: GpuState::Initializing,
            snapshot: None,
            updated_at: None,
            updated_at_ms: None,
            last_attempt_at: None,
            last_error: None,
        };
        let service = ServiceSlot {
            state: ServiceState::Probing,
            status: None,
            probed_at: None,
            probed_at_ms: None,
            last_error: None,
            busy_action: None,
        };
        Self {
            gpu,
            qwen: service.clone(),
            comfy: service,
            history: VecDeque::new(),
            activity: VecDeque::new(),
        }
    }

    /// 取服务槽位（不可变）。
    fn slot(&self, sid: ServiceId) -> &ServiceSlot {
        match sid {
            ServiceId::Qwen4 => &self.qwen,
            ServiceId::ComfyUI => &self.comfy,
        }
    }

    /// 取服务槽位（可变）。
    fn slot_mut(&mut self, sid: ServiceId) -> &mut ServiceSlot {
        match sid {
            ServiceId::Qwen4 => &mut self.qwen,
            ServiceId::ComfyUI => &mut self.comfy,
        }
    }

    /// 构造 GPU 更新事件（含由当前服务状态映射出的显存占用方）。
    fn gpu_update(&self) -> GpuUpdateEvent {
        GpuUpdateEvent {
            state: self.gpu.state,
            snapshot: self.gpu.snapshot.as_ref().map(|s| {
                let consumers = self.gpu_consumers(s);
                GpuSnapshotDto::from_snapshot(s, consumers)
            }),
            updated_at: self.gpu.updated_at.clone(),
            updated_at_ms: self.gpu.updated_at_ms,
            last_attempt_at: self.gpu.last_attempt_at.clone(),
            last_error: self.gpu.last_error.clone(),
            point: None,
        }
    }

    /// 根据 GPU 进程列表与两个服务的在线状态 / PID 映射显存占用方。
    fn gpu_consumers(&self, snap: &GpuSnapshot) -> Vec<GpuConsumerDto> {
        build_gpu_consumers(
            &snap.processes,
            self.qwen.status.as_ref().and_then(|s| s.pid),
            self.qwen.state == ServiceState::Online,
            self.comfy.status.as_ref().and_then(|s| s.pid),
            self.comfy.state == ServiceState::Online,
        )
    }

    /// 构造服务 DTO。
    fn service_dto(&self, sid: ServiceId) -> ServiceStatusDto {
        let slot = self.slot(sid);
        build_service_dto(
            sid,
            slot.state,
            slot.status.as_ref(),
            slot.probed_at.clone(),
            slot.probed_at_ms,
            slot.busy_action.clone(),
            slot.last_error.clone(),
        )
    }
}

/// 监控状态中心（通过 `app.manage` 注入 Tauri 全局状态）。
pub struct MonitorState {
    manager: Arc<ServiceManager>,
    settings: RwLock<Settings>,
    inner: Mutex<Inner>,
    wake: Notify,
    shutdown: AtomicBool,
    gpu_busy: Arc<AtomicBool>,
    qwen_busy: Arc<AtomicBool>,
    comfy_busy: Arc<AtomicBool>,
    action_lock: Arc<AtomicBool>,
    gpu_seq: AtomicU64,
    qwen_seq: AtomicU64,
    comfy_seq: AtomicU64,
    next_activity_id: AtomicU64,
    force_gpu: AtomicBool,
    force_qwen: AtomicBool,
    force_comfy: AtomicBool,
}

impl MonitorState {
    /// 创建状态中心，并把初始设置中的 ComfyUI 稳定模式 / 输出目录与 Qwen4 上下文档位同步给服务管理器。
    pub fn new(manager: Arc<ServiceManager>, settings: Settings) -> Self {
        manager.set_comfy_stable_mode(settings.comfy_stable_mode);
        manager.set_comfy_output_dir(settings.comfy_output_dir.clone());
        manager.set_qwen_context(settings.qwen_context);
        Self {
            manager,
            settings: RwLock::new(settings),
            inner: Mutex::new(Inner::new()),
            wake: Notify::new(),
            shutdown: AtomicBool::new(false),
            gpu_busy: Arc::new(AtomicBool::new(false)),
            qwen_busy: Arc::new(AtomicBool::new(false)),
            comfy_busy: Arc::new(AtomicBool::new(false)),
            action_lock: Arc::new(AtomicBool::new(false)),
            gpu_seq: AtomicU64::new(0),
            qwen_seq: AtomicU64::new(0),
            comfy_seq: AtomicU64::new(0),
            next_activity_id: AtomicU64::new(0),
            force_gpu: AtomicBool::new(false),
            force_qwen: AtomicBool::new(false),
            force_comfy: AtomicBool::new(false),
        }
    }

    // ------------------------------------------------------------ 基础访问

    /// 服务管理器引用。
    pub fn manager(&self) -> Arc<ServiceManager> {
        Arc::clone(&self.manager)
    }

    /// 当前设置副本。
    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap().clone()
    }

    /// 当前界面语言是否为简体中文（决定后台活动日志文案）。
    pub fn is_zh(&self) -> bool {
        self.settings.read().unwrap().language == "zh"
    }

    /// 按当前语言选择文案：en 为英文，zh 为中文。
    pub fn pick(&self, en: &str, zh: &str) -> String {
        if self.is_zh() {
            zh.to_string()
        } else {
            en.to_string()
        }
    }

    /// 从 app config 目录加载设置（不存在或损坏时回退默认值）。
    pub fn load_settings(app: &AppHandle) -> Settings {
        use tauri::Manager;
        let Ok(dir) = app.path().app_config_dir() else {
            return Settings::default();
        };
        let path = dir.join("settings.json");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Settings::default();
        };
        match serde_json::from_str::<Settings>(&text) {
            Ok(s) => s.validate().unwrap_or_default(),
            Err(_) => Settings::default(),
        }
    }

    /// 更新设置：校验 → 写入内存 → 持久化 JSON → 唤醒后台任务。
    pub fn update_settings(
        &self,
        app: &AppHandle,
        settings: Settings,
    ) -> Result<Settings, ApiError> {
        use tauri::Manager;
        let validated = settings.validate()?;
        // ComfyUI 稳定模式 / 输出目录立即同步给服务管理器（下次启动 ComfyUI 时生效）
        self.manager
            .set_comfy_stable_mode(validated.comfy_stable_mode);
        self.manager
            .set_comfy_output_dir(validated.comfy_output_dir.clone());
        // Qwen4 上下文档位立即同步给服务管理器（下次启动 Qwen4 时生效）
        self.manager.set_qwen_context(validated.qwen_context);
        *self.settings.write().unwrap() = validated.clone();
        let dir = app
            .path()
            .app_config_dir()
            .map_err(|e| ApiError::new("IO_ERROR", format!("resolve config dir failed: {e}")))?;
        std::fs::create_dir_all(&dir)
            .map_err(|e| ApiError::new("IO_ERROR", format!("create config dir failed: {e}")))?;
        let text = serde_json::to_string_pretty(&validated)
            .map_err(|e| ApiError::new("IO_ERROR", format!("serialize settings failed: {e}")))?;
        std::fs::write(dir.join("settings.json"), text)
            .map_err(|e| ApiError::new("IO_ERROR", format!("write settings failed: {e}")))?;
        // 打开自动刷新时立即触发一轮全量刷新
        if validated.auto_refresh {
            self.request_force_all();
        }
        self.wake();
        Ok(validated)
    }

    /// 请求应用退出：后台循环检测到后自行结束。
    pub fn shutdown(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.wake.notify_waiters();
    }

    /// 是否已请求退出。
    pub fn is_shutdown(&self) -> bool {
        self.shutdown.load(Ordering::SeqCst)
    }

    /// 唤醒所有等待中的任务循环（设置变更 / 手动刷新 / 退出）。
    pub fn wake(&self) {
        self.wake.notify_waiters();
    }

    // ------------------------------------------------------------ 强制刷新标记

    /// 请求下一轮立即刷新全部任务。
    pub fn request_force_all(&self) {
        self.force_gpu.store(true, Ordering::SeqCst);
        self.force_qwen.store(true, Ordering::SeqCst);
        self.force_comfy.store(true, Ordering::SeqCst);
    }

    /// 请求下一轮立即刷新某个服务。
    pub fn request_force_service(&self, sid: ServiceId) {
        match sid {
            ServiceId::Qwen4 => self.force_qwen.store(true, Ordering::SeqCst),
            ServiceId::ComfyUI => self.force_comfy.store(true, Ordering::SeqCst),
        }
    }

    /// 取走并清除 GPU 强制刷新标记。
    pub fn take_force_gpu(&self) -> bool {
        self.force_gpu.swap(false, Ordering::SeqCst)
    }

    /// 取走并清除服务强制刷新标记。
    pub fn take_force_service(&self, sid: ServiceId) -> bool {
        match sid {
            ServiceId::Qwen4 => self.force_qwen.swap(false, Ordering::SeqCst),
            ServiceId::ComfyUI => self.force_comfy.swap(false, Ordering::SeqCst),
        }
    }

    // ------------------------------------------------------------ 任务生命周期标记

    /// GPU 阻塞采样是否仍在进行。
    pub fn gpu_busy(&self) -> bool {
        self.gpu_busy.load(Ordering::SeqCst)
    }

    /// 服务阻塞探测是否仍在进行。
    pub fn probe_busy(&self, sid: ServiceId) -> bool {
        match sid {
            ServiceId::Qwen4 => self.qwen_busy.load(Ordering::SeqCst),
            ServiceId::ComfyUI => self.comfy_busy.load(Ordering::SeqCst),
        }
    }

    /// GPU busy 标记句柄（交给阻塞线程守卫）。
    pub fn gpu_busy_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.gpu_busy)
    }

    /// 服务 busy 标记句柄。
    pub fn probe_busy_flag(&self, sid: ServiceId) -> Arc<AtomicBool> {
        match sid {
            ServiceId::Qwen4 => Arc::clone(&self.qwen_busy),
            ServiceId::ComfyUI => Arc::clone(&self.comfy_busy),
        }
    }

    /// 动作锁标记句柄（交给阻塞线程守卫，线程真正结束时释放）。
    pub fn action_lock_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.action_lock)
    }

    /// 尝试获取全局动作锁（防止并发启停 / 重复启动）。
    pub fn try_lock_action(&self) -> bool {
        self.action_lock
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }

    /// 释放全局动作锁（仅测试 / 异常路径使用；正常由阻塞线程守卫释放）。
    pub fn release_action_lock(&self) {
        self.action_lock.store(false, Ordering::SeqCst);
    }

    /// 递增并返回 GPU 采样世代号。
    pub fn begin_gpu_seq(&self) -> u64 {
        self.gpu_seq.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// 递增并返回服务探测世代号。
    pub fn begin_seq(&self, sid: ServiceId) -> u64 {
        let counter = match sid {
            ServiceId::Qwen4 => &self.qwen_seq,
            ServiceId::ComfyUI => &self.comfy_seq,
        };
        counter.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// 当前 GPU 世代号。
    pub fn current_gpu_seq(&self) -> u64 {
        self.gpu_seq.load(Ordering::SeqCst)
    }

    /// 当前服务世代号。
    pub fn current_seq(&self, sid: ServiceId) -> u64 {
        match sid {
            ServiceId::Qwen4 => self.qwen_seq.load(Ordering::SeqCst),
            ServiceId::ComfyUI => self.comfy_seq.load(Ordering::SeqCst),
        }
    }

    // ------------------------------------------------------------ 状态迁移（纯数据）

    /// 应用一次 GPU 成功采样。世代号过期时返回 None（丢弃，不覆盖更新的数据）。
    pub fn apply_gpu_sample(&self, seq: u64, snap: GpuSnapshot) -> Option<GpuApplied> {
        if seq != self.gpu_seq.load(Ordering::SeqCst) {
            return None;
        }
        // nvidia-smi 未返回显存总量视为采样失败，不伪造数据
        if snap.mem_total_mb == 0 {
            return self.apply_gpu_failure(seq, "nvidia-smi returned no data");
        }
        let now = now_ms();
        let time = now_hms();
        let point = GpuHistoryPoint {
            ts: now,
            time: time.clone(),
            util: snap.util_gpu_pct,
            vram_pct: snap.mem_used_pct(),
            vram_used_mb: snap.mem_used_mb,
            temp_c: snap.temp_c,
        };
        let mut inner = self.inner.lock().unwrap();
        let prev = inner.gpu.state;
        inner.gpu = GpuSlot {
            state: GpuState::Online,
            snapshot: Some(snap),
            updated_at: Some(time.clone()),
            updated_at_ms: Some(now),
            last_attempt_at: Some(time),
            last_error: None,
        };
        inner.history.push_back(point.clone());
        while inner.history.len() > HISTORY_CAP {
            inner.history.pop_front();
        }
        let mut update = inner.gpu_update();
        update.point = Some(point);
        let activity = if prev != GpuState::Online {
            Some(("ok".to_string(), self.pick("GPU: ONLINE", "GPU：在线")))
        } else {
            None
        };
        Some(GpuApplied { update, activity })
    }

    /// 应用一次 GPU 采样失败 / 超时：有旧数据 → STALE（保留旧数据），无数据 → ERROR。
    pub fn apply_gpu_failure(&self, seq: u64, reason: &str) -> Option<GpuApplied> {
        if seq != self.gpu_seq.load(Ordering::SeqCst) {
            return None;
        }
        let time = now_hms();
        let mut inner = self.inner.lock().unwrap();
        let prev = inner.gpu.state;
        let has_data = inner.gpu.snapshot.is_some();
        let state = if has_data {
            GpuState::Stale
        } else {
            GpuState::Error
        };
        inner.gpu.state = state;
        inner.gpu.last_attempt_at = Some(time);
        inner.gpu.last_error = Some(reason.to_string());
        let update = inner.gpu_update();
        let activity = if prev != state {
            let msg = if self.is_zh() {
                // 中文模式下把已知失败原因翻译为中文，未知原因保留原文
                let reason_zh = match reason {
                    "nvidia-smi returned no data" => "nvidia-smi 未返回数据",
                    "previous sample still running" => "上一次采样仍在运行",
                    "sample timed out" => "采样超时",
                    "sampler channel closed" => "采样通道已关闭",
                    other => other,
                };
                if has_data {
                    format!("GPU：{reason_zh}，显示最后一次有效数据")
                } else {
                    format!("GPU：{reason_zh}")
                }
            } else if has_data {
                format!("GPU: {reason}, showing last known data")
            } else {
                format!("GPU: {reason}")
            };
            Some(("error".to_string(), msg))
        } else {
            None
        };
        Some(GpuApplied { update, activity })
    }

    /// 应用一次服务探测结果。世代号过期时返回 None（丢弃）。
    pub fn apply_service_result(
        &self,
        sid: ServiceId,
        seq: u64,
        outcome: Result<ServiceStatus, ProbeFailure>,
    ) -> Option<ServiceApplied> {
        if seq != self.current_seq(sid) {
            return None;
        }
        let time = now_hms();
        let now = now_ms();
        let name = service_name(sid);
        let mut inner = self.inner.lock().unwrap();
        let prev = inner.slot(sid).state;
        let mut activity: Option<(String, String)> = None;
        match outcome {
            Ok(st) => {
                let new_state = classify_service(&st);
                let slot = inner.slot_mut(sid);
                slot.status = Some(st);
                slot.state = new_state;
                slot.probed_at = Some(time);
                slot.probed_at_ms = Some(now);
                slot.last_error = None;
                if prev != new_state {
                    let msg = if self.is_zh() {
                        format!("{name}：{}", service_state_label_zh(new_state))
                    } else {
                        format!("{name}: {}", service_state_label(new_state))
                    };
                    activity = Some((service_activity_kind(new_state).to_string(), msg));
                }
            }
            Err(failure) => {
                let (new_state, reason) = match failure {
                    ProbeFailure::Timeout => (ServiceState::Timeout, "probe timed out".to_string()),
                    ProbeFailure::Error(msg) => (ServiceState::Error, msg),
                };
                let slot = inner.slot_mut(sid);
                // 失败时保留最后一次有效探测数据（PID / 端口），仅状态与错误更新
                slot.state = new_state;
                slot.last_error = Some(reason.clone());
                if prev != new_state {
                    let msg = if self.is_zh() {
                        let reason_zh = match reason.as_str() {
                            "probe timed out" => "探测超时",
                            "probe channel closed" => "探测通道已关闭",
                            other => other,
                        };
                        format!("{name}：{reason_zh}")
                    } else {
                        format!("{name}: {reason}")
                    };
                    activity = Some(("error".to_string(), msg));
                }
            }
        }
        let dto = inner.service_dto(sid);
        Some(ServiceApplied { dto, activity })
    }

    /// 更新服务的操作中标记（BUSY），返回最新 DTO。
    pub fn set_busy_action(&self, sid: ServiceId, action: Option<&str>) -> ServiceStatusDto {
        let mut inner = self.inner.lock().unwrap();
        let slot = inner.slot_mut(sid);
        slot.busy_action = action.map(|s| s.to_string());
        inner.service_dto(sid)
    }

    // ------------------------------------------------------------ 查询

    /// 当前 GPU 更新事件。
    pub fn gpu_update(&self) -> GpuUpdateEvent {
        self.inner.lock().unwrap().gpu_update()
    }

    /// 当前 GPU 状态 + 真实历史采样。
    pub fn gpu_status(&self) -> GpuStatusDto {
        let inner = self.inner.lock().unwrap();
        GpuStatusDto {
            update: inner.gpu_update(),
            history: inner.history.iter().cloned().collect(),
        }
    }

    /// 单个服务 DTO。
    pub fn service_dto(&self, sid: ServiceId) -> ServiceStatusDto {
        self.inner.lock().unwrap().service_dto(sid)
    }

    /// 两个服务的 DTO 列表（固定顺序：Qwen4、ComfyUI）。
    pub fn services(&self) -> Vec<ServiceStatusDto> {
        let inner = self.inner.lock().unwrap();
        vec![
            inner.service_dto(ServiceId::Qwen4),
            inner.service_dto(ServiceId::ComfyUI),
        ]
    }

    /// 监控汇总状态。
    pub fn monitor_status(&self) -> MonitorStatusDto {
        let inner = self.inner.lock().unwrap();
        let mut services = BTreeMap::new();
        services.insert("qwen4".to_string(), inner.qwen.state);
        services.insert("comfyui".to_string(), inner.comfy.state);
        MonitorStatusDto {
            gpu_state: inner.gpu.state,
            services,
            auto_refresh: self.settings().auto_refresh,
            backend_time: now_hms(),
        }
    }

    /// 仪表盘快照（最近 8 条活动，新→旧）。
    pub fn dashboard(&self) -> DashboardSnapshot {
        let inner = self.inner.lock().unwrap();
        let gpu = inner.gpu_update();
        let services = vec![
            inner.service_dto(ServiceId::Qwen4),
            inner.service_dto(ServiceId::ComfyUI),
        ];
        let activity: Vec<ActivityEntryDto> =
            inner.activity.iter().rev().take(8).cloned().collect();
        drop(inner);
        DashboardSnapshot {
            gpu,
            services,
            activity,
            settings: self.settings(),
            monitor: self.monitor_status(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    // ------------------------------------------------------------ 活动日志

    /// 追加一条活动日志并返回该条目（由调用方 emit `activity://new`）。
    pub fn push_activity(&self, kind: &str, message: impl Into<String>) -> ActivityEntryDto {
        let id = self.next_activity_id.fetch_add(1, Ordering::SeqCst) + 1;
        let entry = ActivityEntryDto {
            id,
            ts: now_ms(),
            time: now_hms(),
            kind: kind.to_string(),
            message: message.into(),
        };
        let mut inner = self.inner.lock().unwrap();
        inner.activity.push_back(entry.clone());
        while inner.activity.len() > ACTIVITY_CAP {
            inner.activity.pop_front();
        }
        entry
    }

    /// 全部活动日志（新→旧）。
    pub fn activity_logs(&self) -> Vec<ActivityEntryDto> {
        self.inner
            .lock()
            .unwrap()
            .activity
            .iter()
            .rev()
            .cloned()
            .collect()
    }

    /// 清空活动日志。
    pub fn clear_activity(&self) {
        self.inner.lock().unwrap().activity.clear();
    }
}

/// 服务状态变化对应的活动日志级别。
pub fn service_activity_kind(state: ServiceState) -> &'static str {
    match state {
        ServiceState::Online => "ok",
        ServiceState::Degraded => "warn",
        ServiceState::Offline => "info",
        ServiceState::Error | ServiceState::Timeout => "error",
        ServiceState::Probing => "info",
    }
}

/// 服务状态分类：HTTP 通过 → ONLINE；端口在听但 HTTP 未通过 → DEGRADED；端口未监听 → OFFLINE。
pub fn classify_service(st: &ServiceStatus) -> ServiceState {
    if st.alive() {
        ServiceState::Online
    } else if st.port_listening {
        ServiceState::Degraded
    } else {
        ServiceState::Offline
    }
}

// ----------------------------------------------------------------- 阻塞线程守卫

/// 阻塞任务守卫：构造时置 busy=true，线程真正结束时 Drop 置回 false。
struct BusyGuard(Arc<AtomicBool>);

impl BusyGuard {
    /// 置位 busy 标记。
    fn new(flag: Arc<AtomicBool>) -> Self {
        flag.store(true, Ordering::SeqCst);
        Self(flag)
    }
}

impl Drop for BusyGuard {
    /// 线程结束（正常返回 / panic）时释放 busy 标记。
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

// ----------------------------------------------------------------- 后台任务循环

/// 启动 GPU / Qwen4 / ComfyUI 三个独立后台任务。
pub fn spawn_monitor_tasks(app: AppHandle, state: Arc<MonitorState>) {
    tauri::async_runtime::spawn(gpu_loop(app.clone(), state.clone()));
    tauri::async_runtime::spawn(service_loop(app.clone(), state.clone(), ServiceId::Qwen4));
    tauri::async_runtime::spawn(service_loop(app.clone(), state.clone(), ServiceId::ComfyUI));
}

/// 等待下一轮采样：间隔到达 / 被唤醒（设置变更、手动刷新、退出）。
async fn wait_next(state: &MonitorState, interval_ms: u64) {
    tokio::select! {
        _ = tokio::time::sleep(Duration::from_millis(interval_ms)) => {}
        _ = state.wake.notified() => {}
    }
}

/// GPU 独立采样循环。
async fn gpu_loop(app: AppHandle, state: Arc<MonitorState>) {
    loop {
        if state.is_shutdown() {
            break;
        }
        let force = state.take_force_gpu();
        let settings = state.settings();
        if settings.auto_refresh || force {
            gpu_once(&app, &state).await;
        }
        if state.is_shutdown() {
            break;
        }
        wait_next(&state, state.settings().gpu_interval_ms).await;
    }
}

/// 执行一次 GPU 采样（独立线程 + 超时 + 世代号防过期）。
async fn gpu_once(app: &AppHandle, state: &Arc<MonitorState>) {
    if state.gpu_busy() {
        // 上一次阻塞采样仍未返回：不重复启动同类线程，按失败处理（有旧数据则 STALE）
        let seq = state.current_gpu_seq();
        if let Some(applied) = state.apply_gpu_failure(seq, "previous sample still running") {
            emit_gpu(app, state, applied);
        }
        return;
    }
    let seq = state.begin_gpu_seq();
    let busy = state.gpu_busy_flag();
    let (tx, rx) = tokio::sync::oneshot::channel();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = BusyGuard::new(busy);
        let snap = sample_gpu();
        let _ = tx.send(snap);
    });
    match tokio::time::timeout(GPU_TIMEOUT, rx).await {
        Ok(Ok(snap)) => {
            if let Some(applied) = state.apply_gpu_sample(seq, snap) {
                emit_gpu(app, state, applied);
            }
        }
        Ok(Err(_)) => {
            if let Some(applied) = state.apply_gpu_failure(seq, "sampler channel closed") {
                emit_gpu(app, state, applied);
            }
        }
        Err(_) => {
            if let Some(applied) = state.apply_gpu_failure(seq, "sample timed out") {
                emit_gpu(app, state, applied);
            }
        }
    }
}

/// 服务独立探测循环。
async fn service_loop(app: AppHandle, state: Arc<MonitorState>, sid: ServiceId) {
    loop {
        if state.is_shutdown() {
            break;
        }
        let force = state.take_force_service(sid);
        let settings = state.settings();
        if settings.auto_refresh || force {
            service_once(&app, &state, sid).await;
        }
        if state.is_shutdown() {
            break;
        }
        wait_next(&state, state.settings().probe_interval_ms).await;
    }
}

/// 执行一次服务探测（独立线程 + 超时 + 世代号防过期）。
async fn service_once(app: &AppHandle, state: &Arc<MonitorState>, sid: ServiceId) {
    if state.probe_busy(sid) {
        // 上一次阻塞探测仍未返回：不重复启动同类线程，标记 TIMEOUT（保留最后已知数据）
        let seq = state.current_seq(sid);
        if let Some(applied) = state.apply_service_result(sid, seq, Err(ProbeFailure::Timeout)) {
            emit_service(app, state, applied);
        }
        return;
    }
    let seq = state.begin_seq(sid);
    let busy = state.probe_busy_flag(sid);
    let mgr = state.manager();
    let (tx, rx) = tokio::sync::oneshot::channel();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = BusyGuard::new(busy);
        let st = mgr.probe(sid);
        let _ = tx.send(st);
    });
    match tokio::time::timeout(PROBE_TIMEOUT, rx).await {
        Ok(Ok(st)) => {
            if let Some(applied) = state.apply_service_result(sid, seq, Ok(st)) {
                emit_service(app, state, applied);
            }
        }
        Ok(Err(_)) => {
            let fail = ProbeFailure::Error("probe channel closed".to_string());
            if let Some(applied) = state.apply_service_result(sid, seq, Err(fail)) {
                emit_service(app, state, applied);
            }
        }
        Err(_) => {
            if let Some(applied) = state.apply_service_result(sid, seq, Err(ProbeFailure::Timeout))
            {
                emit_service(app, state, applied);
            }
        }
    }
}

// ----------------------------------------------------------------- 事件推送

/// 推送 GPU 更新：活动日志（如有）→ `gpu://updated` → `monitor://status`。
fn emit_gpu(app: &AppHandle, state: &MonitorState, applied: GpuApplied) {
    if let Some((kind, msg)) = applied.activity {
        let entry = state.push_activity(&kind, msg);
        let _ = app.emit("activity://new", &entry);
    }
    let _ = app.emit("gpu://updated", &applied.update);
    let _ = app.emit("monitor://status", &state.monitor_status());
}

/// 推送服务更新：活动日志（如有）→ `service://updated` → `monitor://status`。
fn emit_service(app: &AppHandle, state: &MonitorState, applied: ServiceApplied) {
    if let Some((kind, msg)) = applied.activity {
        let entry = state.push_activity(&kind, msg);
        let _ = app.emit("activity://new", &entry);
    }
    let _ = app.emit("service://updated", &applied.dto);
    let _ = app.emit("monitor://status", &state.monitor_status());
}

// ----------------------------------------------------------------- 启停动作

/// 执行真实的启停动作：并发保护 → 标记 BUSY → spawn_blocking 调用 ServiceManager →
/// 超时控制 → 按真实结果写日志 / 推事件 / 立即刷新状态。
pub async fn execute_action(
    app: AppHandle,
    state: Arc<MonitorState>,
    sid: ServiceId,
    start: bool,
) -> Result<ActionResultDto, ApiError> {
    let action = if start { "start" } else { "stop" };
    let zh = state.is_zh();
    if !state.try_lock_action() {
        return Err(ApiError::new(
            "BUSY",
            if zh {
                "另一个服务操作正在进行中，请稍候"
            } else {
                "Another service operation is already in progress"
            },
        ));
    }
    // 标记 BUSY 并推送
    let dto = state.set_busy_action(sid, Some(action));
    let _ = app.emit("service://updated", &dto);
    let _ = app.emit("monitor://status", &state.monitor_status());
    let name = service_name(sid);
    let action_log = if zh {
        format!("{name} {} ...", if start { "启动中" } else { "停止中" })
    } else {
        format!("{name} {} ...", action.to_uppercase())
    };
    let entry = state.push_activity("action", action_log);
    let _ = app.emit("activity://new", &entry);

    let mgr = state.manager();
    let lock = state.action_lock_flag();
    let (tx, rx) = tokio::sync::oneshot::channel();
    tauri::async_runtime::spawn_blocking(move || {
        // 动作锁已由 try_lock_action 置位；BusyGuard 在阻塞调用真正结束时释放
        let _guard = BusyGuard::new(lock);
        let res = if start { mgr.start(sid) } else { mgr.stop(sid) };
        let _ = tx.send(res.map_err(|e| format!("{e:#}")));
    });

    let outcome = match tokio::time::timeout(ACTION_TIMEOUT, rx).await {
        Ok(Ok(Ok(msg))) => Ok(msg),
        Ok(Ok(Err(err))) => Err(ApiError::new("ACTION_FAILED", err)),
        Ok(Err(_)) => Err(ApiError::new(
            "ACTION_FAILED",
            if zh {
                "动作通道意外关闭"
            } else {
                "action channel closed unexpectedly"
            },
        )),
        Err(_) => Err(ApiError::new(
            "TIMEOUT",
            if zh {
                format!("{name} {} 超时", if start { "启动" } else { "停止" })
            } else {
                format!("{name} {action} timed out")
            },
        )),
    };

    // 清除 UI 的 BUSY 标记（超时场景下动作锁仍由后台线程持有，下一次操作会收到 BUSY）
    let dto = state.set_busy_action(sid, None);
    let _ = app.emit("service://updated", &dto);

    match outcome {
        Ok(msg) => {
            let sep = if zh { "：" } else { ": " };
            let entry = state.push_activity("ok", format!("{name}{sep}{msg}"));
            let _ = app.emit("activity://new", &entry);
            // 启停会改变端口状态与显存占用：立即刷新三个任务
            state.request_force_all();
            state.wake();
            Ok(ActionResultDto {
                service_id: service_key(sid).to_string(),
                action: action.to_string(),
                message: msg,
                service: state.service_dto(sid),
            })
        }
        Err(err) => {
            let sep = if zh { "：" } else { ": " };
            let entry = state.push_activity("error", format!("{name}{sep}{}", err.message));
            let _ = app.emit("activity://new", &entry);
            state.request_force_service(sid);
            state.wake();
            Err(err)
        }
    }
}
