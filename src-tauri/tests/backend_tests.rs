//! 后端状态机与安全边界测试（不依赖 Tauri 运行时，也不触碰真实网络 / 服务进程）。

use std::sync::Arc;

use ai_guardian_lib::models::*;
use ai_guardian_lib::monitor::{parse_compute_apps, GpuProcess, GpuSnapshot};
use ai_guardian_lib::qwen_proxy::{
    compress_chat_body, compress_chat_payload, estimate_message_tokens, estimate_request_tokens,
    estimate_text_tokens, CONTEXT_BUDGET_TOKENS, PROXY_PORT,
};
use ai_guardian_lib::services::{
    find_qwen_mmproj, qwen_mmproj_args_for, ServiceId, ServiceManager, ServiceStatus,
};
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
        mem_used_mb: used,
        mem_total_mb: total,
        util_gpu_pct: util,
        temp_c: temp,
        processes: Vec::new(),
    }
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
    assert_eq!(dto.model, GPU_MODEL_LABEL);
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

/// Qwen 调用记录解析：从 llama-server 日志的 slot print_timing 三行还原每次调用，
/// 最新在前，并按日志写入时间反推每条记录的墙上时间。
#[test]
fn qwen_call_log_parser() {
    use ai_guardian_lib::services::parse_qwen_call_records;
    let log = "\
0.16.278.408 I srv  server_on_li: listening on http://0.0.0.0:8080
0.31.843.409 I slot print_timing: id  0 | task 0 | prompt eval time =     530.12 ms /    27 tokens (   19.63 ms per token,    50.93 tokens per second)
0.31.843.417 I slot print_timing: id  0 | task 0 |        eval time =      24.67 ms /     2 tokens (   12.34 ms per token,    40.54 tokens per second)
0.31.843.418 I slot print_timing: id  0 | task 0 |       total time =     554.78 ms /    29 tokens
0.31.843.448 I slot      release: id  0 | task 0 | stop processing: n_tokens = 28, truncated = 0
0.51.000.100 I slot print_timing: id  0 | task 1 | prompt eval time =     100.00 ms /    10 tokens (   10.00 ms per token,   100.00 tokens per second)
0.51.000.120 I slot print_timing: id  0 | task 1 |        eval time =      50.00 ms /     5 tokens (   10.00 ms per token,   100.00 tokens per second)
0.51.000.130 I slot print_timing: id  0 | task 1 |       total time =     150.00 ms /    15 tokens
";
    let anchor = 1_700_000_000_000u64;
    let records = parse_qwen_call_records(log, anchor);
    assert_eq!(records.len(), 2);

    // 最新一条在前
    assert_eq!(records[0].prompt_tokens, 10);
    assert_eq!(records[0].eval_tokens, 5);
    assert_eq!(records[0].eval_tps, Some(100.0));
    assert_eq!(records[0].total_tokens, 15);
    assert_eq!(records[0].total_ms, 150.0);
    assert_eq!(records[0].at_ms, Some(anchor));

    // 较早一条：31.843s，与最后一条 51.000s 相差 19.157s
    let expected_older = anchor - ((51.0f64 - 31.843) * 1000.0).round() as u64;
    assert_eq!(records[1].prompt_tokens, 27);
    assert_eq!(records[1].prompt_ms, 530.12);
    assert_eq!(records[1].prompt_tps, Some(50.93));
    assert_eq!(records[1].eval_tokens, 2);
    assert_eq!(records[1].total_tokens, 29);
    assert_eq!(records[1].total_ms, 554.78);
    assert_eq!(records[1].at_ms, Some(expected_older));

    // 非调用日志（启动信息等）不产生记录
    assert!(
        parse_qwen_call_records("0.16.278.408 I srv server_on_li: listening", anchor).is_empty()
    );
}

/// Qwen 调用记录与提示词文件配对：按任务耗时窗口匹配，超长提示词截断。
#[test]
fn qwen_call_prompt_matching() {
    use ai_guardian_lib::services::build_qwen_call_records;
    let log = "\
0.31.843.409 I slot print_timing: id  0 | task 0 | prompt eval time =     530.12 ms /    27 tokens (   19.63 ms per token,    50.93 tokens per second)
0.31.843.417 I slot print_timing: id  0 | task 0 |        eval time =      24.67 ms /     2 tokens (   12.34 ms per token,    40.54 tokens per second)
0.31.843.418 I slot print_timing: id  0 | task 0 |       total time =     554.78 ms /    29 tokens
0.51.000.130 I slot print_timing: id  0 | task 1 | prompt eval time =     100.00 ms /    10 tokens (   10.00 ms per token,   100.00 tokens per second)
0.51.000.140 I slot print_timing: id  0 | task 1 |        eval time =      50.00 ms /     5 tokens (   10.00 ms per token,   100.00 tokens per second)
0.51.000.150 I slot print_timing: id  0 | task 1 |       total time =     150.00 ms /    15 tokens
";
    // 第 1 次任务在 31.289s 启动（31.843 - 0.555），第 2 次在 50.850s 启动（51.000 - 0.150）
    let long_prompt = "长".repeat(1500);
    let prompts = vec![
        (31_280u64, "PROMPT_ONE".to_string()),
        (50_850u64, long_prompt.clone()),
    ];
    let anchor = 1_700_000_000_000u64;
    let records = build_qwen_call_records(log, anchor, &prompts);
    assert_eq!(records.len(), 2);
    // 最新一条配对第二个提示词，并被截断到 1200 字符
    assert_eq!(
        records[0].prompt.as_deref().map(|s| s.chars().count()),
        Some(1200)
    );
    assert!(records[0].prompt_truncated);
    // 配对到的提示词文件名（12 位补零毫秒数）供前端按需读取完整提示词
    assert_eq!(records[0].prompt_file.as_deref(), Some("000000050850.txt"));
    // 较早一条配对第一个提示词，未截断
    assert_eq!(records[1].prompt.as_deref(), Some("PROMPT_ONE"));
    assert!(!records[1].prompt_truncated);
    assert_eq!(records[1].prompt_file.as_deref(), Some("000000031280.txt"));
    // 没有任何提示词文件时不配对
    let plain = build_qwen_call_records(log, anchor, &[]);
    assert!(plain
        .iter()
        .all(|r| r.prompt.is_none() && !r.prompt_truncated));
}

/// ComfyUI `/history` 解析：状态、耗时、输出数量、节点列表、文本提示词与错误信息。
#[test]
fn comfy_history_parser() {
    use ai_guardian_lib::services::parse_comfy_history;
    let json = r#"{
      "pid-1": {
        "prompt": [1, "pid-1", {
          "1": {"class_type": "CLIPTextEncode", "inputs": {"text": "一只猫在草地上奔跑", "clip": ["3", 0]}, "_meta": {"title": "正向提示词"}},
          "2": {"class_type": "CLIPTextEncode", "inputs": {"text": "模糊, 低质量"}, "_meta": {"title": "负向提示词"}},
          "3": {"class_type": "CheckpointLoaderSimple", "inputs": {"ckpt_name": "h3.safetensors"}},
          "4": {"class_type": "SaveImage", "inputs": {"filename_prefix": "h3"}}
        }, {"client_id": "web", "create_time": 1700000000000}, ["4"]],
        "outputs": {"4": {"images": [{"filename": "a.png"}, {"filename": "b.png"}], "animated": [true, false]}},
        "status": {"status_str": "success", "completed": true, "messages": [
          ["execution_start", {"prompt_id": "pid-1", "timestamp": 1700000001000}],
          ["execution_success", {"prompt_id": "pid-1", "timestamp": 1700000012500}]
        ]}
      },
      "pid-2": {
        "prompt": [2, "pid-2", {"1": {"class_type": "KSampler", "inputs": {"steps": 20}}}, {"create_time": 1700000100000}, []],
        "outputs": {},
        "status": {"status_str": "error", "completed": false, "messages": [
          ["execution_start", {"prompt_id": "pid-2", "timestamp": 1700000101000}],
          ["execution_error", {"prompt_id": "pid-2", "node_type": "KSampler", "exception_message": "CUDA out of memory", "timestamp": 1700000102500}]
        ]}
      }
    }"#;
    let records = parse_comfy_history(json);
    assert_eq!(records.len(), 2);
    // 最新在前：失败的 pid-2
    assert_eq!(records[0].id, "pid-2");
    assert_eq!(records[0].status, "error");
    assert_eq!(records[0].at_ms, Some(1_700_000_101_000));
    assert_eq!(records[0].duration_ms, Some(1500));
    assert_eq!(records[0].outputs_count, 0);
    assert!(records[0]
        .error
        .as_deref()
        .unwrap()
        .contains("CUDA out of memory"));
    assert!(records[0].error.as_deref().unwrap().contains("KSampler"));
    // 较早的成功记录 pid-1
    assert_eq!(records[1].id, "pid-1");
    assert_eq!(records[1].status, "success");
    assert_eq!(records[1].at_ms, Some(1_700_000_001_000));
    assert_eq!(records[1].duration_ms, Some(11_500));
    assert_eq!(records[1].outputs_count, 2);
    assert_eq!(records[1].node_count, 4);
    assert_eq!(records[1].nodes[0], "正向提示词 (CLIPTextEncode)");
    assert_eq!(records[1].nodes[2], "CheckpointLoaderSimple");
    let prompt = records[1].prompt.as_deref().unwrap();
    assert!(prompt.contains("[正向提示词 (CLIPTextEncode)]\n一只猫在草地上奔跑"));
    assert!(prompt.contains("[负向提示词 (CLIPTextEncode)]\n模糊, 低质量"));
    assert!(!records[1].prompt_truncated);
    // 空对象 / 非法 JSON 不产生记录
    assert!(parse_comfy_history("{}").is_empty());
    assert!(parse_comfy_history("not json").is_empty());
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
    assert_eq!(v["settings"]["remoteEnabled"], false);
    assert_eq!(v["settings"]["remotePort"], 18790);
    assert_eq!(v["settings"]["comfyStableMode"], false);
    assert_eq!(v["settings"]["comfyOutputDir"], "");
    assert_eq!(v["settings"]["qwenContext"], 768000);
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));

    // 错误格式契约
    let err = serde_json::to_value(parse_service_key("bad").unwrap_err()).unwrap();
    assert_eq!(err["code"], "INVALID_SERVICE");
    assert!(err["message"].as_str().unwrap().contains("bad"));
}

/// 远程控制设置：默认关闭、端口范围校验、开启时自动生成合法令牌、已有令牌保持不变，
/// 且旧版本 settings.json 缺少远程字段时能正常反序列化为默认值。
#[test]
fn remote_settings_validation() {
    let def = Settings::default();
    assert!(!def.remote_enabled);
    assert_eq!(def.remote_port, 18790);
    assert!(def.remote_token.is_empty());

    // 开启远程控制且令牌为空：自动生成 32 位十六进制令牌
    let enabled = Settings {
        remote_enabled: true,
        ..Settings::default()
    }
    .validate()
    .unwrap();
    assert_eq!(enabled.remote_token.len(), 32);
    assert!(enabled.remote_token.chars().all(|c| c.is_ascii_hexdigit()));
    // 再次校验时保留已有合法令牌（不会每次变化）
    let again = enabled.clone().validate().unwrap();
    assert_eq!(again.remote_token, enabled.remote_token);

    // 非法令牌在开启时被替换为新的合法令牌
    let bad_token = Settings {
        remote_enabled: true,
        remote_token: "short".into(),
        ..Settings::default()
    }
    .validate()
    .unwrap();
    assert_eq!(bad_token.remote_token.len(), 32);
    assert!(is_valid_remote_token(&bad_token.remote_token));

    // 端口越界被拒绝
    for bad_port in [0u16, 80, 1023, 65535] {
        let res = Settings {
            remote_port: bad_port,
            ..Settings::default()
        }
        .validate();
        if bad_port == 65535 {
            assert!(res.is_ok(), "65535 应为合法端口");
        } else {
            assert_eq!(res.unwrap_err().code, "INVALID_SETTINGS");
        }
    }

    // 旧版 settings.json（缺少远程字段）反序列化为默认值
    let old = r#"{"autoRefresh":true,"gpuIntervalMs":2000,"probeIntervalMs":2000,"theme":"dark","animations":true,"language":"zh"}"#;
    let parsed: Settings = serde_json::from_str(old).unwrap();
    assert!(!parsed.remote_enabled);
    assert_eq!(parsed.remote_port, 18790);
    assert!(parsed.remote_token.is_empty());

    // 序列化字段名与前端 TypeScript 类型一致（camelCase）
    let v = serde_json::to_value(&enabled).unwrap();
    assert_eq!(v["remoteEnabled"], true);
    assert_eq!(v["remotePort"], 18790);
    assert!(v["remoteToken"].as_str().unwrap().len() == 32);
}

/// ComfyUI 稳定模式：默认关闭，启动参数与 Sage 启动器一致；开启后追加 --disable-dynamic-vram，
/// 且 MonitorState 创建时会把设置同步给服务管理器（下一次启动生效）。
#[test]
fn comfy_stable_mode_launch_args() {
    assert!(!Settings::default().comfy_stable_mode);

    let mgr = ServiceManager::new();
    assert!(!mgr.comfy_stable_mode());
    let base = mgr.comfy_launch_args();
    assert_eq!(
        base,
        vec![
            "--listen",
            "127.0.0.1",
            "--port",
            "8188",
            "--use-sage-attention"
        ]
    );

    mgr.set_comfy_stable_mode(true);
    assert!(mgr.comfy_stable_mode());
    let stable = mgr.comfy_launch_args();
    assert_eq!(
        stable.last().map(String::as_str),
        Some("--disable-dynamic-vram")
    );
    assert!(stable.contains(&"--use-sage-attention".to_string()));

    // 序列化字段名为 camelCase，旧版 settings.json 缺字段时默认关闭
    let v = serde_json::to_value(Settings {
        comfy_stable_mode: true,
        ..Settings::default()
    })
    .unwrap();
    assert_eq!(v["comfyStableMode"], true);
    let old = r#"{"autoRefresh":true,"gpuIntervalMs":2000,"probeIntervalMs":2000,"theme":"dark","animations":true,"language":"zh"}"#;
    let parsed: Settings = serde_json::from_str(old).unwrap();
    assert!(!parsed.comfy_stable_mode);

    // 状态中心创建时把稳定模式同步给服务管理器
    let shared = Arc::new(ServiceManager::new());
    let state = MonitorState::new(
        Arc::clone(&shared),
        Settings {
            comfy_stable_mode: true,
            ..Settings::default()
        },
    );
    assert!(shared.comfy_stable_mode());
    assert!(state.settings().comfy_stable_mode);
}

/// 远程控制辅助函数：访问令牌校验、访问地址拼接、查询参数解析。
#[test]
fn remote_auth_and_url_helpers() {
    use ai_guardian_lib::remote::{access_url, is_authorized, query_param};
    let token = "0123456789abcdef0123456789abcdef";
    assert!(is_authorized(Some(token), token));
    assert!(!is_authorized(
        Some("0123456789abcdef0123456789abcdee"),
        token
    ));
    assert!(!is_authorized(Some("wrong"), token));
    assert!(!is_authorized(None, token));
    // 期望令牌为空时一律拒绝，避免未生成令牌时被空令牌绕过
    assert!(!is_authorized(Some(""), ""));
    assert!(!is_authorized(None, ""));

    assert_eq!(
        access_url("100.99.61.111", 18790, token),
        format!("http://100.99.61.111:18790/?token={token}")
    );

    assert_eq!(
        query_param("foo=1&token=abc123&bar=2", "token").as_deref(),
        Some("abc123")
    );
    assert_eq!(query_param("foo=1&token=", "token"), None);
    assert_eq!(query_param("foo=1", "token"), None);
    assert_eq!(query_param("", "token"), None);
}

/// ComfyUI TCP 转发：客户端连接经 `pipe_comfy` 转发到上游回显服务后，数据能原样往返；
/// 且从非阻塞监听 socket 继承非阻塞模式的连接也必须被改回阻塞（Windows 特有行为）。
#[test]
fn comfy_tunnel_forwards_bytes() {
    use ai_guardian_lib::remote::pipe_comfy;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;

    // 上游回显服务（模拟 ComfyUI 的 127.0.0.1:8188）：收到请求后延迟 100ms 再回写，
    // 模拟静态文件响应较慢的场景，验证上行不会因 WouldBlock 提前半关闭
    let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
    let upstream_port = upstream.local_addr().unwrap().port();
    std::thread::spawn(move || {
        if let Ok((mut s, _)) = upstream.accept() {
            let mut buf = [0u8; 64];
            if let Ok(n) = s.read(&mut buf) {
                std::thread::sleep(Duration::from_millis(100));
                let _ = s.write_all(&buf[..n]);
            }
        }
    });

    // 模拟「浏览器 ↔ 转发端口」这一侧的连接对；监听 socket 设为非阻塞（与生产代码一致）
    let front = TcpListener::bind("127.0.0.1:0").unwrap();
    front.set_nonblocking(true).unwrap();
    let front_port = front.local_addr().unwrap().port();
    let mut browser = TcpStream::connect(("127.0.0.1", front_port)).unwrap();
    let tunnel_side = loop {
        match front.accept() {
            Ok((s, _)) => break s,
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    std::thread::spawn(move || pipe_comfy(tunnel_side, upstream_port));

    browser
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    browser
        .write_all(b"GET /system_stats HTTP/1.1\r\n\r\n")
        .unwrap();
    let mut buf = [0u8; 64];
    let n = browser.read(&mut buf).unwrap();
    assert_eq!(&buf[..n], b"GET /system_stats HTTP/1.1\r\n\r\n");

    // 关闭浏览器侧连接，转发线程随之上行结束
    drop(browser);
}

/// 显存占用方映射：GPU 进程按 PID / 进程名归到 Qwen4 / ComfyUI，其余聚合为其他应用；
/// 服务在线但未占用显存时仍列出但标记 active=false；JSON 字段为 camelCase。
#[test]
fn gpu_consumers_mapping() {
    let processes = vec![
        GpuProcess {
            pid: 100,
            name: "llama-server.exe".into(),
            used_mb: Some(18240),
        },
        GpuProcess {
            pid: 200,
            name: "python.exe".into(),
            used_mb: None,
        },
        GpuProcess {
            pid: 300,
            name: "brave.exe".into(),
            used_mb: Some(512),
        },
        GpuProcess {
            pid: 301,
            name: "Brave.exe".into(),
            used_mb: Some(128),
        },
    ];
    let list = build_gpu_consumers(&processes, Some(100), true, Some(200), true);
    assert_eq!(list.len(), 3);
    assert_eq!(list[0].id, "qwen4");
    assert_eq!(list[0].name, "Qwen4-35B-A3B");
    assert!(list[0].active);
    assert_eq!(list[0].pid, Some(100));
    assert_eq!(list[0].used_mb, Some(18240));
    assert_eq!(list[1].id, "comfyui");
    assert_eq!(list[1].name, "ComfyUI H3");
    assert!(list[1].active);
    assert_eq!(list[1].used_mb, None);
    assert_eq!(list[2].id, "other");
    assert_eq!(list[2].process.as_deref(), Some("brave.exe"));
    assert_eq!(list[2].process_count, 2);
    assert_eq!(list[2].used_mb, Some(640));

    // 其他应用中有进程显存未知时不伪造合计值
    let mixed = build_gpu_consumers(&processes[1..], None, false, None, false);
    assert_eq!(mixed.len(), 1);
    assert_eq!(mixed[0].id, "other");
    assert_eq!(mixed[0].used_mb, None);
    assert_eq!(mixed[0].process_count, 3);

    // ComfyUI 在线但未出现在 GPU 进程中：列出但 active=false
    let idle_comfy = build_gpu_consumers(&[], None, false, Some(200), true);
    assert_eq!(idle_comfy.len(), 1);
    assert_eq!(idle_comfy[0].id, "comfyui");
    assert!(!idle_comfy[0].active);
    assert_eq!(idle_comfy[0].pid, None);

    // 外部启动的 llama-server（PID 不匹配）也能按进程名识别
    let external = build_gpu_consumers(&processes[..1], None, false, None, false);
    assert_eq!(external.len(), 1);
    assert_eq!(external[0].id, "qwen4");
    assert!(external[0].active);

    // 解析 nvidia-smi compute-apps 输出后可直接用于映射
    let parsed = parse_compute_apps("200, C:\\AI\\ComfyUI\\venv\\Scripts\\python.exe, [N/A]\n");
    assert_eq!(parsed.len(), 1);
    let mapped = build_gpu_consumers(&parsed, None, false, Some(200), true);
    assert_eq!(mapped[0].id, "comfyui");
    assert!(mapped[0].active);

    // JSON 契约：camelCase 字段
    let v = serde_json::to_value(&list[0]).unwrap();
    assert_eq!(v["id"], "qwen4");
    assert_eq!(v["usedMb"], 18240);
    assert_eq!(v["processCount"], 1);
}

/// ComfyUI 输出目录：默认空（使用 <comfy_cwd>\output），设置后启动参数追加 --output-directory，
/// 相对路径被拒绝，旧版 settings.json 缺字段时默认为空。
#[test]
fn comfy_output_dir_settings_and_launch_args() {
    let mgr = ServiceManager::new();
    assert_eq!(mgr.comfy_output_dir(), "");
    let default_dir = mgr.resolved_comfy_output_dir();
    assert!(
        default_dir.ends_with("output"),
        "default dir: {default_dir}"
    );
    assert!(!mgr
        .comfy_launch_args()
        .contains(&"--output-directory".to_string()));

    mgr.set_comfy_output_dir(r"D:\AI\Videos".into());
    assert_eq!(mgr.comfy_output_dir(), r"D:\AI\Videos");
    assert_eq!(mgr.resolved_comfy_output_dir(), r"D:\AI\Videos");
    let args = mgr.comfy_launch_args();
    let idx = args
        .iter()
        .position(|a| a == "--output-directory")
        .expect("应包含 --output-directory");
    assert_eq!(args[idx + 1], r"D:\AI\Videos");

    // 校验：绝对路径通过（首尾空白被裁剪），相对路径被拒绝，空字符串表示默认
    let ok = Settings {
        comfy_output_dir: r"  D:\AI\Videos  ".into(),
        ..Settings::default()
    }
    .validate()
    .unwrap();
    assert_eq!(ok.comfy_output_dir, r"D:\AI\Videos");

    let bad = Settings {
        comfy_output_dir: "relative/videos".into(),
        ..Settings::default()
    }
    .validate();
    assert_eq!(bad.unwrap_err().code, "INVALID_SETTINGS");

    let empty = Settings {
        comfy_output_dir: "   ".into(),
        ..Settings::default()
    }
    .validate()
    .unwrap();
    assert_eq!(empty.comfy_output_dir, "");

    // 序列化 camelCase 与旧配置兼容
    let v = serde_json::to_value(Settings {
        comfy_output_dir: r"D:\AI\Videos".into(),
        ..Settings::default()
    })
    .unwrap();
    assert_eq!(v["comfyOutputDir"], r"D:\AI\Videos");
    let old = r#"{"autoRefresh":true,"gpuIntervalMs":2000,"probeIntervalMs":2000,"theme":"dark","animations":true,"language":"zh"}"#;
    let parsed: Settings = serde_json::from_str(old).unwrap();
    assert_eq!(parsed.comfy_output_dir, "");

    // 状态中心创建时把输出目录同步给服务管理器
    let shared = Arc::new(ServiceManager::new());
    let state = MonitorState::new(
        Arc::clone(&shared),
        Settings {
            comfy_output_dir: r"E:\Out".into(),
            ..Settings::default()
        },
    );
    assert_eq!(shared.comfy_output_dir(), r"E:\Out");
    assert_eq!(state.settings().comfy_output_dir, r"E:\Out");
}

/// ComfyUI 进度：/queue 解析出运行中的 prompt、节点展示名与排队数量；DTO 序列化为 camelCase。
#[test]
fn comfy_progress_queue_parser_and_dto() {
    use ai_guardian_lib::comfy_progress::{parse_queue_json, ComfyProgressDto};

    let body = r#"{
      "queue_running": [[7, "pid-abc", {
        "7": {"class_type": "MiniMaxH3ImageToVideo", "inputs": {}, "_meta": {"title": "MiniMax H3 图生视频"}},
        "12": {"class_type": "SamplerCustomAdvanced", "inputs": {}, "_meta": {"title": "SamplerCustomAdvanced"}},
        "16": {"class_type": "SaveVideo", "inputs": {}}
      }, {}, ["16"]]],
      "queue_pending": [[8, "pid-def", {}, {}, ["16"]], [9, "pid-ghi", {}, {}, ["16"]]]
    }"#;
    let (running, nodes, pending) = parse_queue_json(body);
    assert_eq!(running.as_deref(), Some("pid-abc"));
    assert_eq!(pending, 2);
    assert_eq!(
        nodes.get("7").map(String::as_str),
        Some("MiniMax H3 图生视频（MiniMaxH3ImageToVideo）")
    );
    assert_eq!(
        nodes.get("12").map(String::as_str),
        Some("SamplerCustomAdvanced")
    );
    assert_eq!(nodes.get("16").map(String::as_str), Some("SaveVideo"));

    // 仅排队、无运行任务
    let idle = r#"{"queue_running": [], "queue_pending": [[8, "pid-def", {}, {}, []]]}"#;
    let (running, nodes, pending) = parse_queue_json(idle);
    assert_eq!(running, None);
    assert!(nodes.is_empty());
    assert_eq!(pending, 1);

    // 非法 JSON 不会 panic
    let (running, nodes, pending) = parse_queue_json("oops");
    assert_eq!(running, None);
    assert!(nodes.is_empty());
    assert_eq!(pending, 0);

    // DTO 字段 camelCase，状态枚举为小写字符串
    let v = serde_json::to_value(ComfyProgressDto::idle()).unwrap();
    assert_eq!(v["state"], "idle");
    assert_eq!(v["percent"], serde_json::Value::Null);
    assert_eq!(v["queuePending"], 0);
    assert!(v.get("startedAtMs").is_some());
    assert!(v.get("updatedAtMs").is_some());
}

/// Qwen4 上下文档位设置：默认 750K（768000），启动参数 `-c <档位>` 跟随设置变化，
/// 仅允许预设档位，旧版 settings.json 缺字段时回退默认档位，状态中心创建时同步给服务管理器。
#[test]
fn qwen_context_settings_and_launch_args() {
    // 默认值：Settings 与 ServiceManager 均为 750K
    assert_eq!(Settings::default().qwen_context, QWEN_CONTEXT_DEFAULT);
    assert_eq!(QWEN_CONTEXT_DEFAULT, 768_000);
    let mgr = ServiceManager::new();
    assert_eq!(mgr.qwen_context(), 768_000);
    assert_eq!(mgr.qwen_context_args(), vec!["-c", "768000"]);

    // 切换档位后启动参数同步变化
    mgr.set_qwen_context(512_000);
    assert_eq!(mgr.qwen_context(), 512_000);
    assert_eq!(mgr.qwen_context_args(), vec!["-c", "512000"]);
    mgr.set_qwen_context(1_048_576);
    assert_eq!(mgr.qwen_context_args(), vec!["-c", "1048576"]);

    // 校验：预设档位（每 250K 一档）均通过，非档位值被拒绝
    for &tier in QWEN_CONTEXT_TIERS {
        let ok = Settings {
            qwen_context: tier,
            ..Settings::default()
        }
        .validate();
        assert!(ok.is_ok(), "档位 {tier} 应合法");
    }
    for bad in [0u32, 393_216, 500_000, 1_000_000, 2_000_000] {
        let res = Settings {
            qwen_context: bad,
            ..Settings::default()
        }
        .validate();
        assert_eq!(
            res.unwrap_err().code,
            "INVALID_SETTINGS",
            "非法上下文档位 {bad} 应被拒绝"
        );
    }

    // 序列化为 camelCase，旧版 settings.json 缺字段时默认 750K
    let v = serde_json::to_value(Settings {
        qwen_context: 256_000,
        ..Settings::default()
    })
    .unwrap();
    assert_eq!(v["qwenContext"], 256_000);
    let old = r#"{"autoRefresh":true,"gpuIntervalMs":2000,"probeIntervalMs":2000,"theme":"dark","animations":true,"language":"zh"}"#;
    let parsed: Settings = serde_json::from_str(old).unwrap();
    assert_eq!(parsed.qwen_context, 768_000);

    // 状态中心创建时把档位同步给服务管理器
    let shared = Arc::new(ServiceManager::new());
    let state = MonitorState::new(
        Arc::clone(&shared),
        Settings {
            qwen_context: 256_000,
            ..Settings::default()
        },
    );
    assert_eq!(shared.qwen_context(), 256_000);
    assert_eq!(shared.qwen_context_args(), vec!["-c", "256000"]);
    assert_eq!(state.settings().qwen_context, 256_000);
}

/// Qwen4 视觉投影自动检测：模型目录存在 mmproj*.gguf 时返回 `--mmproj <path>`，
/// 不存在时返回空参数（纯文本模式）；非 mmproj 文件与其他扩展名被忽略。
#[test]
fn qwen_mmproj_auto_detection() {
    let dir = std::env::temp_dir().join(format!("ai-guardian-mmproj-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let model = dir.join("model-00001-of-00002.gguf");
    std::fs::write(&model, b"x").unwrap();
    let model_path = model.to_string_lossy().to_string();

    // 只有模型文件时：不加载视觉投影
    assert_eq!(find_qwen_mmproj(&model_path), None);
    assert!(qwen_mmproj_args_for(&model_path).is_empty());

    // 同目录存在非 mmproj 的 gguf 与 mmproj 的其他扩展名文件：仍视为无视觉投影
    std::fs::write(dir.join("other.gguf"), b"x").unwrap();
    std::fs::write(dir.join("mmproj-notes.txt"), b"x").unwrap();
    assert_eq!(find_qwen_mmproj(&model_path), None);

    // 放入大写扩展名的 mmproj 文件后自动识别并返回 --mmproj 参数
    let proj = dir.join("mmproj-Qwen4-35B-A3B-F16.GGUF");
    std::fs::write(&proj, b"x").unwrap();
    let args = qwen_mmproj_args_for(&model_path);
    assert_eq!(args.len(), 2);
    assert_eq!(args[0], "--mmproj");
    assert_eq!(args[1], proj.to_string_lossy());
    assert_eq!(
        find_qwen_mmproj(&model_path),
        Some(proj.to_string_lossy().to_string())
    );

    // 多个 mmproj 时按文件名排序取第一个
    let proj2 = dir.join("mmproj-Qwen4-35B-A3B-BF16.gguf");
    std::fs::write(&proj2, b"x").unwrap();
    let args = qwen_mmproj_args_for(&model_path);
    assert_eq!(args.len(), 2);
    assert_eq!(args[1], proj2.to_string_lossy());

    let _ = std::fs::remove_dir_all(&dir);
}

/// Qwen4 代理 token 估算：ASCII 按约 4 字符 1 token，中文按 1 字符 1 token；
/// 图片 data URL 按固定值估算，不把 base64 字节计入。
#[test]
fn qwen_proxy_token_estimation() {
    assert_eq!(PROXY_PORT, 8081);
    assert_eq!(CONTEXT_BUDGET_TOKENS, 128_000);
    assert_eq!(estimate_text_tokens(""), 0);
    assert_eq!(estimate_text_tokens("abcd"), 1);
    assert_eq!(estimate_text_tokens("abcde"), 2);
    assert_eq!(estimate_text_tokens("你好"), 2);

    // 纯文本消息：按整条 JSON 文本（含键名）估算，数量级合理
    let plain = serde_json::json!({ "role": "user", "content": "hello world" });
    let plain_tokens = estimate_message_tokens(&plain);
    assert!(
        plain_tokens >= 8 && plain_tokens <= 16,
        "纯文本消息估算异常: {plain_tokens}"
    );

    // 任意字段（如 reasoning_content）的长文本都要计入估算，避免漏算导致压缩不触发
    let reasoning = serde_json::json!({
        "role": "assistant",
        "content": "ok",
        "reasoning_content": "x".repeat(40_000)
    });
    assert!(estimate_message_tokens(&reasoning) > 9_000);

    // 图片消息：巨大的 base64 不应被当作文本 token 计算
    let big_b64 = "A".repeat(200_000);
    let image = serde_json::json!({
        "role": "user",
        "content": [
            { "type": "text", "text": "看图" },
            { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{big_b64}") } }
        ]
    });
    let tokens = estimate_message_tokens(&image);
    assert!(
        tokens >= 1600 && tokens < 5000,
        "图片消息估算异常: {tokens}"
    );

    // request 总估算包含 tools 定义
    let request = serde_json::json!({
        "messages": [plain],
        "tools": [{ "type": "function", "function": { "name": "demo", "description": "x".repeat(400) } }]
    });
    let total = estimate_request_tokens(&request);
    assert!(total > estimate_message_tokens(&request["messages"][0]) + 100);
}

/// Qwen4 代理滑动窗口压缩：未超预算不改动；超预算时保留系统提示与最近的用户轮次，
/// 插入压缩提示，且丢弃的是最早的对话。
#[test]
fn qwen_proxy_sliding_window_compression() {
    // 未超预算：原样转发（返回 None）
    let small = serde_json::json!({
        "model": "qwen4-35b-a3b",
        "messages": [
            { "role": "system", "content": "你是助手" },
            { "role": "user", "content": "你好" }
        ]
    });
    let bytes = serde_json::to_vec(&small).unwrap();
    assert!(compress_chat_body(&bytes, 10_000).is_none());
    assert!(compress_chat_payload(small.clone(), 10_000).is_none());

    // 构造 30 轮对话（每条约 200 字符 ≈ 50 tokens），总估算远超预算
    let mut messages =
        vec![serde_json::json!({ "role": "system", "content": "系统提示：你是编程助手。" })];
    for i in 0..30 {
        messages.push(serde_json::json!({ "role": "user", "content": format!("第 {i} 轮问题 {}", "x".repeat(180)) }));
        messages.push(serde_json::json!({ "role": "assistant", "content": format!("第 {i} 轮回答 {}", "y".repeat(180)) }));
    }
    let last_content = messages.last().unwrap()["content"].clone();
    let payload = serde_json::json!({ "model": "qwen4-35b-a3b", "messages": messages });
    let before = estimate_request_tokens(&payload);
    assert!(before > 2_000);

    let (compressed, report) =
        compress_chat_payload(payload.clone(), 600).expect("超预算应触发压缩");
    assert!(report.before_tokens > 600);
    assert!(report.after_tokens < report.before_tokens);
    assert!(report.dropped_messages > 0);
    let out_messages = compressed["messages"].as_array().unwrap();
    // 结构：原始 system + 压缩提示 + 保留的最近消息
    assert_eq!(out_messages[0], messages[0]);
    assert_eq!(out_messages[1]["role"], "system");
    assert!(out_messages[1]["content"]
        .as_str()
        .unwrap()
        .contains("自动压缩上下文"));
    assert_eq!(out_messages.len(), 2 + report.kept_messages);
    // 保留区从 user 消息开始，且最后一条保持原样
    assert_eq!(out_messages[2]["role"], "user");
    assert_eq!(out_messages.last().unwrap()["content"], last_content);
    // 保留的应是最新的对话（第 29 轮），最早的轮次已丢弃
    let kept_text = serde_json::to_string(&compressed).unwrap();
    assert!(kept_text.contains("第 29 轮"));
    assert!(!kept_text.contains("第 0 轮"));

    // 通过字节入口做同样压缩：输出可解析且消息数减少
    let out_bytes =
        compress_chat_body(&serde_json::to_vec(&payload).unwrap(), 600).expect("应压缩");
    let reparsed: serde_json::Value = serde_json::from_slice(&out_bytes).unwrap();
    assert!(reparsed["messages"].as_array().unwrap().len() < messages.len());

    // 非法 JSON 不压缩
    assert!(compress_chat_body(b"not json", 600).is_none());
}

/// Qwen4 代理压缩边界：最后一轮用户对话（含工具调用/工具结果）必须完整保留，
/// 不会留下没有对应 assistant tool_calls 的孤立 tool 消息。
#[test]
fn qwen_proxy_keeps_last_user_turn_and_tool_pairs() {
    let payload = serde_json::json!({
        "messages": [
            { "role": "system", "content": "sys" },
            { "role": "user", "content": "旧问题 ".repeat(200) },
            { "role": "assistant", "content": "旧回答 ".repeat(200) },
            { "role": "user", "content": "新问题：查一下天气" },
            { "role": "assistant", "content": null, "tool_calls": [
                { "id": "call_1", "type": "function", "function": { "name": "weather", "arguments": "{\"city\":\"上海\"}" } }
            ]},
            { "role": "tool", "tool_call_id": "call_1", "content": "晴 25℃ ".repeat(120) }
        ]
    });
    let (compressed, report) = compress_chat_payload(payload, 200).expect("应触发压缩");
    let msgs = compressed["messages"].as_array().unwrap();
    assert_eq!(report.dropped_messages, 2, "只丢弃最早的旧问题与旧回答");
    assert_eq!(msgs[0]["content"], "sys");
    assert_eq!(msgs[1]["role"], "system");
    // 保留区从最后一条 user 消息开始完整保留其后的 assistant 工具调用与工具结果
    assert_eq!(msgs[2]["role"], "user");
    assert_eq!(msgs[2]["content"], "新问题：查一下天气");
    assert_eq!(msgs[3]["role"], "assistant");
    assert!(msgs[3]["tool_calls"].is_array());
    assert_eq!(msgs[4]["role"], "tool");
    assert_eq!(msgs.len(), 5);
}

/// Qwen4 完整提示词读取：仅允许 12 位数字命名的 .txt 文件，路径穿越与非法文件名被拒绝。
#[test]
fn qwen_prompt_file_name_validation() {
    let mgr = ServiceManager::new();
    for bad in [
        "",
        "../secret.txt",
        r"..\secret.txt",
        "000000000001.txt.bak",
        "abcdefghijkl.txt",
        "00000000000.txt",
        r"C:\AI\llama.cpp\logs\ai-guardian-qwen4-prompts\000000000001.txt",
    ] {
        let err = mgr.read_qwen_prompt(bad).unwrap_err();
        assert_eq!(err.code, "INVALID_PROMPT_FILE", "应拒绝文件名: {bad}");
    }
}

/// Qwen4 累计 token 统计：同一日志重复轮询不重复计数，日志追加只累加新增调用；
/// llama-server 重启后日志首行变化（新批次），累计值保留并从 0 开始计入新日志。
#[test]
fn qwen_usage_stats_accumulate_across_restarts() {
    use ai_guardian_lib::services::update_qwen_usage_stats;

    let stats_path = std::env::temp_dir().join(format!(
        "ag_qwen_stats_test_{}_{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let stats_path = stats_path.to_string_lossy().to_string();
    let _ = std::fs::remove_file(&stats_path);

    // 第一次运行日志：1 条调用（prompt 27 / eval 2 / total 29）
    let log_one = "\
0.16.278.408 I srv  server_on_li: listening on http://0.0.0.0:8080
0.31.843.409 I slot print_timing: id  0 | task 0 | prompt eval time =     530.12 ms /    27 tokens (   19.63 ms per token,    50.93 tokens per second)
0.31.843.417 I slot print_timing: id  0 | task 0 |        eval time =      24.67 ms /     2 tokens (   12.34 ms per token,    40.54 tokens per second)
0.31.843.418 I slot print_timing: id  0 | task 0 |       total time =     554.78 ms /    29 tokens
";
    let t = update_qwen_usage_stats(&stats_path, log_one);
    assert_eq!(t.requests, 1);
    assert_eq!(t.prompt_tokens, 27);
    assert_eq!(t.generated_tokens, 2);
    assert_eq!(t.total_tokens, 29);

    // 同一份日志重复读取（前端每 3 秒轮询）不得重复累加
    let again = update_qwen_usage_stats(&stats_path, log_one);
    assert_eq!(again, t);

    // 日志追加第 2 条调用（prompt 10 / eval 5 / total 15）：只累加新增的 1 条
    let log_two = format!(
        "{log_one}\
0.51.000.100 I slot print_timing: id  0 | task 1 | prompt eval time =     100.00 ms /    10 tokens (   10.00 ms per token,   100.00 tokens per second)
0.51.000.120 I slot print_timing: id  0 | task 1 |        eval time =      50.00 ms /     5 tokens (   10.00 ms per token,   100.00 tokens per second)
0.51.000.130 I slot print_timing: id  0 | task 1 |       total time =     150.00 ms /    15 tokens
"
    );
    let t = update_qwen_usage_stats(&stats_path, &log_two);
    assert_eq!(t.requests, 2);
    assert_eq!(t.prompt_tokens, 37);
    assert_eq!(t.generated_tokens, 7);
    assert_eq!(t.total_tokens, 44);

    // Qwen4 重启：日志被清空重写，首行变化且条数少于上次已计数（1 < 2），
    // 累计值保留，新日志的调用正常计入（prompt 100 / eval 20 / total 120）
    let log_new_run = "\
0.02.999.000 I srv  server_on_li: listening on http://0.0.0.0:8080 (restart)
0.20.000.000 I slot print_timing: id  0 | task 0 | prompt eval time =     500.00 ms /   100 tokens (    5.00 ms per token,   200.00 tokens per second)
0.20.000.100 I slot print_timing: id  0 | task 0 |        eval time =     200.00 ms /    20 tokens (   10.00 ms per token,   100.00 tokens per second)
0.20.000.200 I slot print_timing: id  0 | task 0 |       total time =     700.00 ms /   120 tokens
";
    let t = update_qwen_usage_stats(&stats_path, log_new_run);
    assert_eq!(t.requests, 3);
    assert_eq!(t.prompt_tokens, 137);
    assert_eq!(t.generated_tokens, 27);
    assert_eq!(t.total_tokens, 164);

    // 新日志重复读取同样不重复计数；空日志不影响已有累计值
    assert_eq!(update_qwen_usage_stats(&stats_path, log_new_run), t);
    assert_eq!(update_qwen_usage_stats(&stats_path, ""), t);

    // 统计文件持久化为 camelCase 字段
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&stats_path).unwrap()).unwrap();
    assert_eq!(raw["requests"], 3);
    assert_eq!(raw["promptTokens"], 137);
    assert_eq!(raw["generatedTokens"], 27);
    assert_eq!(raw["totalTokens"], 164);
    let _ = std::fs::remove_file(&stats_path);
}

/// Qwen4 每日 / 每月用量桶：按本地日期归桶、跨重启累加，每月用量由每日桶聚合；
/// 旧版统计文件（缺少 daily 字段）首次读取时用当前批次已计数调用补齐每日桶且不重复计入总数。
#[test]
fn qwen_usage_daily_and_monthly_buckets() {
    use ai_guardian_lib::models::local_date_from_ms;
    use ai_guardian_lib::services::{load_qwen_usage_buckets, update_qwen_usage_stats_at};

    let stats_path = std::env::temp_dir().join(format!(
        "ag_qwen_bucket_test_{}_{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let stats_path = stats_path.to_string_lossy().to_string();
    let _ = std::fs::remove_file(&stats_path);

    let log_a = "\
0.16.278.408 I srv  server_on_li: listening on http://0.0.0.0:8080
0.31.843.409 I slot print_timing: id  0 | task 0 | prompt eval time =     530.12 ms /    27 tokens (   19.63 ms per token,    50.93 tokens per second)
0.31.843.417 I slot print_timing: id  0 | task 0 |        eval time =      24.67 ms /     2 tokens (   12.34 ms per token,    40.54 tokens per second)
0.31.843.418 I slot print_timing: id  0 | task 0 |       total time =     554.78 ms /    29 tokens
";
    let log_b = "\
0.02.999.000 I srv  server_on_li: listening on http://0.0.0.0:8080 (restart)
0.20.000.000 I slot print_timing: id  0 | task 0 | prompt eval time =     500.00 ms /   100 tokens (    5.00 ms per token,   200.00 tokens per second)
0.20.000.100 I slot print_timing: id  0 | task 0 |        eval time =     200.00 ms /    20 tokens (   10.00 ms per token,   100.00 tokens per second)
0.20.000.200 I slot print_timing: id  0 | task 0 |       total time =     700.00 ms /   120 tokens
";

    // 第一次运行：锚点时间之后的调用归入当天
    let anchor_a = 1_700_000_000_000u64;
    let ta = update_qwen_usage_stats_at(&stats_path, log_a, anchor_a);
    assert_eq!(ta.requests, 1);
    assert_eq!(ta.generated_tokens, 2);

    // 第二次运行（约 40 天后，跨月）：日志首行不同，累计值保留并计入新的一天
    let anchor_b = anchor_a + 40 * 24 * 3600 * 1000;
    let tb = update_qwen_usage_stats_at(&stats_path, log_b, anchor_b);
    assert_eq!(tb.requests, 2);
    assert_eq!(tb.prompt_tokens, 127);
    assert_eq!(tb.generated_tokens, 22);
    assert_eq!(tb.total_tokens, 149);

    let (daily, monthly) = load_qwen_usage_buckets(&stats_path);
    assert_eq!(daily.len(), 2);
    let date_a = local_date_from_ms(anchor_a);
    let date_b = local_date_from_ms(anchor_b);
    assert_eq!(daily[0].period, date_a);
    assert_eq!(daily[0].requests, 1);
    assert_eq!(daily[0].generated_tokens, 2);
    assert_eq!(daily[0].total_tokens, 29);
    assert_eq!(daily[1].period, date_b);
    assert_eq!(daily[1].requests, 1);
    assert_eq!(daily[1].generated_tokens, 20);
    assert_eq!(daily[1].total_tokens, 120);

    // 每月桶由每日桶聚合，两个日期跨月时为 2 个月份（极端情况下同月则合并为 1 个）
    let month_a = &date_a[..7];
    let month_b = &date_b[..7];
    if month_a == month_b {
        assert_eq!(monthly.len(), 1);
        assert_eq!(monthly[0].generated_tokens, 22);
    } else {
        assert_eq!(monthly.len(), 2);
        assert_eq!(monthly[0].period, month_a);
        assert_eq!(monthly[0].generated_tokens, 2);
        assert_eq!(monthly[1].period, month_b);
        assert_eq!(monthly[1].generated_tokens, 20);
    }

    // 旧版统计文件（缺少 daily 字段）：补齐每日桶但不改动累计总数
    let legacy_path = format!("{stats_path}.legacy");
    let legacy = serde_json::json!({
        "requests": 1,
        "promptTokens": 27,
        "generatedTokens": 2,
        "totalTokens": 29,
        "runMarker": "0.16.278.408 I srv  server_on_li: listening on http://0.0.0.0:8080",
        "runCounted": 1,
    });
    std::fs::write(&legacy_path, legacy.to_string()).unwrap();
    let migrated = update_qwen_usage_stats_at(&legacy_path, log_a, anchor_a);
    assert_eq!(migrated.requests, 1);
    assert_eq!(migrated.generated_tokens, 2);
    let (legacy_daily, _) = load_qwen_usage_buckets(&legacy_path);
    assert_eq!(legacy_daily.len(), 1);
    assert_eq!(legacy_daily[0].period, date_a);
    assert_eq!(legacy_daily[0].generated_tokens, 2);

    let _ = std::fs::remove_file(&stats_path);
    let _ = std::fs::remove_file(&legacy_path);
}
