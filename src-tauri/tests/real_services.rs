//! 真实服务启停集成测试（默认 `#[ignore]`，需手动运行）：
//! `cargo test --test real_services -- --ignored --nocapture --test-threads=1`
//! 会真实启动 / 停止本机 ComfyUI 与 Qwen4-35B-A3B 服务并占用 GPU，验证原有 ServiceManager 逻辑。

use ai_guardian_lib::services::{ServiceId, ServiceManager};

/// 真实启动 ComfyUI → 探测在线 → 验证与 Qwen4 互斥 → 停止 → 确认离线。
#[test]
#[ignore = "starts and stops the real ComfyUI service on the local GPU"]
fn real_comfyui_start_mutex_stop() {
    let mgr = ServiceManager::new();
    let before = mgr.probe(ServiceId::ComfyUI);
    println!("[comfy] before: {before:?}");
    if before.alive() {
        println!(
            "[comfy] already alive, stop first: {:?}",
            mgr.stop(ServiceId::ComfyUI)
        );
    }
    if mgr.probe(ServiceId::Qwen4).alive() {
        println!(
            "[comfy] Qwen4 alive, stop first: {:?}",
            mgr.stop(ServiceId::Qwen4)
        );
    }

    let started = mgr.start(ServiceId::ComfyUI);
    println!("[comfy] start: {started:?}");
    assert!(started.is_ok(), "ComfyUI start failed: {started:?}");

    let after = mgr.probe(ServiceId::ComfyUI);
    println!("[comfy] probe after start: {after:?}");
    assert!(
        after.alive(),
        "ComfyUI should be alive after start: {after:?}"
    );

    // 互斥：ComfyUI 在线时启动 Qwen4 必须被后端拒绝
    let qwen_start = mgr.start(ServiceId::Qwen4);
    println!("[qwen] start while ComfyUI online: {qwen_start:?}");
    let err = format!("{:#}", qwen_start.expect_err("Qwen4 start must be refused"));
    assert!(
        err.contains("ComfyUI"),
        "mutex error should mention ComfyUI, got: {err}"
    );

    let stopped = mgr.stop(ServiceId::ComfyUI);
    println!("[comfy] stop: {stopped:?}");
    assert!(stopped.is_ok(), "ComfyUI stop failed: {stopped:?}");
    let final_state = mgr.probe(ServiceId::ComfyUI);
    println!("[comfy] probe after stop: {final_state:?}");
    assert!(
        !final_state.alive(),
        "ComfyUI should be offline after stop: {final_state:?}"
    );
}

/// 真实启动 Qwen4-35B-A3B（llama-server）→ 探测在线 → 停止 → 确认离线。
#[test]
#[ignore = "starts and stops the real Qwen4-35B-A3B llama-server on the local GPU"]
fn real_qwen4_start_stop() {
    let mgr = ServiceManager::new();
    let before = mgr.probe(ServiceId::Qwen4);
    println!("[qwen] before: {before:?}");
    if before.alive() {
        println!(
            "[qwen] already alive, stop first: {:?}",
            mgr.stop(ServiceId::Qwen4)
        );
    }
    if mgr.probe(ServiceId::ComfyUI).alive() {
        println!(
            "[qwen] ComfyUI alive, stop first: {:?}",
            mgr.stop(ServiceId::ComfyUI)
        );
    }

    let started = mgr.start(ServiceId::Qwen4);
    println!("[qwen] start: {started:?}");
    assert!(started.is_ok(), "Qwen4 start failed: {started:?}");

    // start() 只等待端口监听；llama-server 懒加载，/health 变为 200 可能略有延迟，
    // 因此这里轮询最多 30s 直到 ONLINE（端口监听 + HTTP 健康）。
    let mut after = mgr.probe(ServiceId::Qwen4);
    for i in 0..15 {
        println!("[qwen] probe after start #{i}: {after:?}");
        if after.alive() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
        after = mgr.probe(ServiceId::Qwen4);
    }
    assert!(
        after.alive(),
        "Qwen4 should become alive after start: {after:?}"
    );

    // 互斥：Qwen4 在线时启动 ComfyUI 必须被后端拒绝
    let comfy_start = mgr.start(ServiceId::ComfyUI);
    println!("[comfy] start while Qwen4 online: {comfy_start:?}");
    let err = format!(
        "{:#}",
        comfy_start.expect_err("ComfyUI start must be refused")
    );
    assert!(
        err.contains("Qwen4"),
        "mutex error should mention Qwen4, got: {err}"
    );

    let stopped = mgr.stop(ServiceId::Qwen4);
    println!("[qwen] stop: {stopped:?}");
    assert!(stopped.is_ok(), "Qwen4 stop failed: {stopped:?}");
    let final_state = mgr.probe(ServiceId::Qwen4);
    println!("[qwen] probe after stop: {final_state:?}");
    assert!(
        !final_state.alive(),
        "Qwen4 should be offline after stop: {final_state:?}"
    );
}
