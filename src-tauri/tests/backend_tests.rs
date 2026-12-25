//! 后端状态机与安全边界测试（不依赖 Tauri 运行时，也不触碰真实网络 / 服务进程）。

use std::sync::Arc;

use ai_guardian_lib::models::*;
use ai_guardian_lib::monitor::GpuSnapshot;
use ai_guardian_lib::services::{ServiceId, ServiceManager, ServiceStatus};
use ai_guardian_lib::state::{classify_service, MonitorState, ProbeFailure};

/// 构造测试用状态中心（英文界面，便于断言后台活动日志文案）。
fn make_state() -> MonitorState {
    let settings = Settings {
        language: "en".into(),
        ..Settings::default()
    };
    MonitorState::new(Arc::new(ServiceManager::new()), settings)
}

/// 构造 GPU 快照。
fn snap(used: u64, total: u64, util: u32, temp: u32) -> GpuSnapshot {
    GpuSnapshot {
        model: "NVIDIA GeForce RTX 4090".to_string(),
        mem_used_mb: used,
        mem_total_mb: total,
        util_gpu_pct: util,
        temp_c: temp,
    }
}

#[test]
fn wake_generation_tracks_notifications() {
    let state = make_state();
    let before = state.wake_generation();
    state.wake();
    assert_eq!(state.wake_generation(), before + 1);
}

/// 构造在线服务状态。
fn alive(pid: u32) -> ServiceStatus {
    ServiceStatus {
        port_listening: true,
        http_ok: true,
        pid: Some(pid),
    }
}

/// 构造“端口在听但 HTTP 未通过”的服务状态。
fn degraded(pid: u32) -> ServiceStatus {
    ServiceStatus {
        port_listening: true,
        http_ok: false,
        pid: Some(pid),
    }
}

/// GPU：成功 → 失败保留旧数据并标记 STALE → 恢复 ONLINE；历史与日志真实记录。
#[test]
fn gpu_success_failure_stale_and_recovery() {
    let state = make_state();
    let s1 = state.begin_gpu_seq();
    let applied = state
        .apply_gpu_sample(s1, snap(2400, 24000, 12, 33))
        .expect("首次采样应被接受");
    assert_eq!(applied.update.state, GpuState::Online);
    let dto = applied.update.snapshot.as_ref().unwrap();
    assert_eq!(dto.mem_used_pct, 10);
    assert_eq!(dto.mem_free_mb, 21600);
    assert_eq!(dto.model, "NVIDIA GeForce RTX 4090");
    assert!(dto.power_w.is_none());
    assert_eq!(applied.activity.as_ref().unwrap().0, "ok");
    assert_eq!(state.gpu_status().history.len(), 1);

    // 失败：保留最后一次有效数据并标记 STALE
    let s2 = state.begin_gpu_seq();
    let failed = state
        .apply_gpu_failure(s2, "sample timed out")
        .expect("当前世代失败应被接受");
    assert_eq!(failed.update.state, GpuState::Stale);
    let kept = failed.update.snapshot.as_ref().unwrap();
    assert_eq!(kept.mem_used_mb, 2400);
    assert_eq!(
        failed.update.last_error.as_deref(),
        Some("sample timed out")
    );
    let (kind, msg) = failed.activity.unwrap();
    assert_eq!(kind, "error");
    assert!(msg.contains("showing last known data"));

    // 恢复：下一轮成功回到 ONLINE 并追加历史点
    let s3 = state.begin_gpu_seq();
    let ok = state
        .apply_gpu_sample(s3, snap(3000, 24000, 20, 40))
        .expect("恢复采样应被接受");
    assert_eq!(ok.update.state, GpuState::Online);
    assert_eq!(ok.update.snapshot.as_ref().unwrap().mem_used_mb, 3000);
    assert!(ok.activity.is_some());
    assert_eq!(state.gpu_status().history.len(), 2);
}

/// GPU：从未成功过时失败标记 ERROR；nvidia-smi 返回全 0 也视为失败（不伪造数据）。
#[test]
fn gpu_failure_without_data_is_error() {
    let state = make_state();
    let s1 = state.begin_gpu_seq();
    let failed = state
        .apply_gpu_failure(s1, "nvidia-smi returned no data")
        .unwrap();
    assert_eq!(failed.update.state, GpuState::Error);
    assert!(failed.update.snapshot.is_none());
    let (kind, msg) = failed.activity.unwrap();
    assert_eq!(kind, "error");
    assert!(!msg.contains("last known"));

    // 总量为 0 的采样不进入 ONLINE
    let state2 = make_state();
    let s = state2.begin_gpu_seq();
    let applied = state2.apply_gpu_sample(s, GpuSnapshot::default()).unwrap();
    assert_eq!(applied.update.state, GpuState::Error);
    assert!(applied.update.snapshot.is_none());
    assert!(state2.gpu_status().history.is_empty());
}

/// GPU：过期世代的结果（成功或失败）都不能覆盖更新的状态。
#[test]
fn stale_gpu_generation_is_dropped() {
    let state = make_state();
    let old = state.begin_gpu_seq();
    let new = state.begin_gpu_seq();
    assert!(state.apply_gpu_sample(old, snap(1, 100, 1, 30)).is_none());
    assert_eq!(state.gpu_update().state, GpuState::Initializing);
    assert!(state.apply_gpu_sample(new, snap(2, 100, 2, 30)).is_some());
    // 旧世代迟到的失败也不能把 ONLINE 改成 STALE
    assert!(state.apply_gpu_failure(old, "late failure").is_none());
    assert_eq!(state.gpu_update().state, GpuState::Online);
    assert_eq!(state.gpu_status().history.len(), 1);
}

/// 服务：状态分类（ONLINE / DEGRADED / OFFLINE）、超时保留最后已知数据、恢复。
#[test]
fn service_state_machine_timeout_keeps_last_status() {
    let state = make_state();
    assert_eq!(
        state.service_dto(ServiceId::Qwen4).state,
        ServiceState::Probing
    );

    let s1 = state.begin_seq(ServiceId::Qwen4);
    let a1 = state
        .apply_service_result(ServiceId::Qwen4, s1, Ok(alive(1234)))
        .unwrap();
    assert_eq!(a1.dto.state, ServiceState::Online);
    assert_eq!(a1.dto.pid, Some(1234));
    assert!(a1.dto.http_ok);
    assert!(a1.dto.probed_at.is_some());
    assert_eq!(a1.activity.as_ref().unwrap().0, "ok");

    // 超时：状态 TIMEOUT，但保留最后一次有效探测数据（PID / 端口）
    let s2 = state.begin_seq(ServiceId::Qwen4);
    let a2 = state
        .apply_service_result(ServiceId::Qwen4, s2, Err(ProbeFailure::Timeout))
        .unwrap();
    assert_eq!(a2.dto.state, ServiceState::Timeout);
    assert_eq!(a2.dto.pid, Some(1234));
    assert!(a2.dto.port_listening);
    assert_eq!(a2.dto.last_error.as_deref(), Some("probe timed out"));
    assert_eq!(a2.activity.as_ref().unwrap().0, "error");

    // 端口在听但 HTTP 未通过 → DEGRADED（不能误判为离线）
    let s3 = state.begin_seq(ServiceId::Qwen4);
    let a3 = state
        .apply_service_result(ServiceId::Qwen4, s3, Ok(degraded(1234)))
        .unwrap();
    assert_eq!(a3.dto.state, ServiceState::Degraded);
    assert_eq!(a3.activity.as_ref().unwrap().0, "warn");

    // 确认未运行 → OFFLINE
    let s4 = state.begin_seq(ServiceId::Qwen4);
    let a4 = state
        .apply_service_result(ServiceId::Qwen4, s4, Ok(ServiceStatus::default()))
        .unwrap();
    assert_eq!(a4.dto.state, ServiceState::Offline);
    assert_eq!(a4.activity.as_ref().unwrap().0, "info");
    assert_eq!(a4.dto.pid, None);

    // 探测异常 → ERROR
    let s5 = state.begin_seq(ServiceId::Qwen4);
    let a5 = state
        .apply_service_result(
            ServiceId::Qwen4,
            s5,
            Err(ProbeFailure::Error("probe channel closed".into())),
        )
        .unwrap();
    assert_eq!(a5.dto.state, ServiceState::Error);
    assert_eq!(a5.dto.last_error.as_deref(), Some("probe channel closed"));
}

/// 服务：过期世代结果被丢弃；服务分类函数正确。
#[test]
fn stale_service_generation_is_dropped() {
    let state = make_state();
    let old = state.begin_seq(ServiceId::ComfyUI);
    let new = state.begin_seq(ServiceId::ComfyUI);
    assert!(state
        .apply_service_result(ServiceId::ComfyUI, old, Ok(alive(1)))
        .is_none());
    assert_eq!(
        state.service_dto(ServiceId::ComfyUI).state,
        ServiceState::Probing
    );
    assert!(state
        .apply_service_result(ServiceId::ComfyUI, new, Ok(alive(2)))
        .is_some());
    assert_eq!(
        state.service_dto(ServiceId::ComfyUI).state,
        ServiceState::Online
    );

    assert_eq!(classify_service(&alive(1)), ServiceState::Online);
    assert_eq!(classify_service(&degraded(1)), ServiceState::Degraded);
    assert_eq!(
        classify_service(&ServiceStatus::default()),
        ServiceState::Offline
    );
}

/// 三个任务状态彼此独立：GPU 失败不影响服务更新，服务失败也不影响 GPU。
#[test]
fn tasks_are_independent() {
    let state = make_state();
    let g = state.begin_gpu_seq();
    state.apply_gpu_failure(g, "sample failed");
    let q = state.begin_seq(ServiceId::Qwen4);
    state.apply_service_result(ServiceId::Qwen4, q, Ok(alive(8080)));
    assert_eq!(state.gpu_update().state, GpuState::Error);
    assert_eq!(
        state.service_dto(ServiceId::Qwen4).state,
        ServiceState::Online
    );
    assert_eq!(
        state.service_dto(ServiceId::ComfyUI).state,
        ServiceState::Probing
    );

    let c = state.begin_seq(ServiceId::ComfyUI);
    state.apply_service_result(ServiceId::ComfyUI, c, Err(ProbeFailure::Timeout));
    let g2 = state.begin_gpu_seq();
    state.apply_gpu_sample(g2, snap(100, 1000, 5, 30));
    assert_eq!(state.gpu_update().state, GpuState::Online);
    assert_eq!(
        state.service_dto(ServiceId::ComfyUI).state,
        ServiceState::Timeout
    );
    assert_eq!(
        state.service_dto(ServiceId::Qwen4).state,
        ServiceState::Online
    );
}

/// 设置校验：间隔夹取、主题白名单。
#[test]
fn settings_validation() {
    let ok = Settings::default().validate().unwrap();
    assert_eq!(ok.gpu_interval_ms, 2000);
    assert!(ok.auto_refresh);

    let clamped = Settings {
        gpu_interval_ms: 10,
        probe_interval_ms: 999_999,
        theme: "light".into(),
        ..Settings::default()
    }
    .validate()
    .unwrap();
    assert_eq!(clamped.gpu_interval_ms, 500);
    assert_eq!(clamped.probe_interval_ms, 60_000);
    assert_eq!(clamped.theme, "light");

    let bad = Settings {
        theme: "neon".into(),
        ..Settings::default()
    }
    .validate();
    assert_eq!(bad.unwrap_err().code, "INVALID_SETTINGS");

    // 跟随系统主题 system 合法；默认语言为中文
    assert_eq!(Settings::default().language, "zh");
    let sys = Settings {
        theme: "system".into(),
        ..Settings::default()
    }
    .validate()
    .unwrap();
    assert_eq!(sys.theme, "system");

    // 非法语言被拒绝
    let bad_lang = Settings {
        language: "fr".into(),
        ..Settings::default()
    }
    .validate();
    assert_eq!(bad_lang.unwrap_err().code, "INVALID_SETTINGS");
}

/// 中文模式：后台活动日志文案为中文；切换英文后恢复英文。
#[test]
fn localized_activity_messages() {
    let state = MonitorState::new(Arc::new(ServiceManager::new()), Settings::default());
    assert!(state.is_zh());

    let s1 = state.begin_gpu_seq();
    let applied = state
        .apply_gpu_sample(s1, snap(2400, 24000, 12, 33))
        .unwrap();
    assert_eq!(applied.activity.unwrap().1, "GPU：在线");

    let s2 = state.begin_gpu_seq();
    let failed = state.apply_gpu_failure(s2, "sample timed out").unwrap();
    let (kind, msg) = failed.activity.unwrap();
    assert_eq!(kind, "error");
    assert_eq!(msg, "GPU：采样超时，显示最后一次有效数据");

    let s3 = state.begin_seq(ServiceId::Qwen4);
    let applied = state
        .apply_service_result(ServiceId::Qwen4, s3, Ok(alive(1)))
        .unwrap();
    assert_eq!(applied.activity.unwrap().1, "Qwen4-35B-A3B：在线");

    // 英文模式
    let en_state = MonitorState::new(
        Arc::new(ServiceManager::new()),
        Settings {
            language: "en".into(),
            ..Settings::default()
        },
    );
    let e1 = en_state.begin_gpu_seq();
    let applied = en_state
        .apply_gpu_sample(e1, snap(2400, 24000, 12, 33))
        .unwrap();
    assert_eq!(applied.activity.unwrap().1, "GPU: ONLINE");
}

/// service_id 白名单校验：只接受 qwen4 / comfyui。
#[test]
fn service_id_whitelist() {
    assert_eq!(parse_service_key("qwen4").unwrap(), ServiceId::Qwen4);
    assert_eq!(parse_service_key("comfyui").unwrap(), ServiceId::ComfyUI);
    for bad in [
        "Qwen4",
        "COMfyui",
        "powershell",
        "cmd",
        "../qwen4",
        "",
        "qwen4 ",
    ] {
        let err = parse_service_key(bad).unwrap_err();
        assert_eq!(err.code, "INVALID_SERVICE", "input {bad:?}");
    }
}

/// 活动日志：上限 500 条、新→旧排序、可清空。
#[test]
fn activity_log_cap_order_and_clear() {
    let state = make_state();
    for i in 0..520 {
        state.push_activity("info", format!("event-{i}"));
    }
    let logs = state.activity_logs();
    assert_eq!(logs.len(), 500);
    assert_eq!(logs.first().unwrap().id, 520);
    assert_eq!(logs.first().unwrap().message, "event-519");
    assert_eq!(logs.last().unwrap().id, 21);
    assert_eq!(logs.last().unwrap().message, "event-20");
    state.clear_activity();
    assert!(state.activity_logs().is_empty());
}

/// GPU 历史采样：只来自真实采样并受上限约束。
#[test]
fn gpu_history_is_capped() {
    let state = make_state();
    for i in 0..2010u64 {
        let seq = state.begin_gpu_seq();
        state.apply_gpu_sample(seq, snap(i, 100_000, 1, 30));
    }
    let status = state.gpu_status();
    assert_eq!(status.history.len(), 2000);
    assert_eq!(status.history.last().unwrap().vram_used_mb, 2009);
    assert_eq!(status.history.first().unwrap().vram_used_mb, 10);
}

/// 启停动作锁：并发保护，重复加锁失败，释放后可再次获取。
#[test]
fn action_lock_prevents_concurrency() {
    let state = make_state();
    assert!(state.try_lock_action());
    assert!(!state.try_lock_action(), "动作进行中不应再次加锁成功");
    state.release_action_lock();
    assert!(state.try_lock_action());
}

/// BUSY 标记与 JSON 契约（camelCase 字段 / snake_case 枚举）与前端 TypeScript 类型一致。
#[test]
fn busy_flag_and_json_contract() {
    let state = make_state();
    let dto = state.set_busy_action(ServiceId::ComfyUI, Some("start"));
    assert!(dto.busy);
    assert_eq!(dto.busy_action.as_deref(), Some("start"));
    let dto = state.set_busy_action(ServiceId::ComfyUI, None);
    assert!(!dto.busy);
    assert!(dto.busy_action.is_none());

    let dash = state.dashboard();
    let v = serde_json::to_value(&dash).unwrap();
    assert_eq!(v["gpu"]["state"], "initializing");
    assert!(v["gpu"]["snapshot"].is_null());
    assert_eq!(v["monitor"]["gpuState"], "initializing");
    assert_eq!(v["monitor"]["autoRefresh"], true);
    assert_eq!(v["monitor"]["services"]["qwen4"], "probing");
    assert_eq!(v["monitor"]["services"]["comfyui"], "probing");
    assert_eq!(v["services"][0]["id"], "qwen4");
    assert_eq!(v["services"][0]["state"], "probing");
    assert_eq!(v["services"][1]["id"], "comfyui");
    assert_eq!(v["services"][1]["startedAt"], serde_json::Value::Null);
    assert_eq!(v["settings"]["gpuIntervalMs"], 2000);
    assert_eq!(v["settings"]["probeIntervalMs"], 2000);
    assert_eq!(v["settings"]["theme"], "dark");
    assert_eq!(v["settings"]["animations"], true);
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));

    // 错误格式契约
    let err = serde_json::to_value(parse_service_key("bad").unwrap_err()).unwrap();
    assert_eq!(err["code"], "INVALID_SERVICE");
    assert!(err["message"].as_str().unwrap().contains("bad"));
}
