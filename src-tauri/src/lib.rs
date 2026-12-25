//! AI-Guardian Tauri 2 后端库：保留原有 ServiceManager / sample_gpu 业务逻辑，
//! 通过独立异步任务采集状态，并以 Commands + Events 暴露给 React 前端。

pub mod commands;
pub mod models;
pub mod monitor;
pub mod services;
pub mod state;

use std::sync::Arc;

use tauri::{Emitter, Manager};

use state::MonitorState;

/// 窗口圆角半径（逻辑像素，按窗口 DPI 缩放）。
#[cfg(windows)]
const CORNER_RADIUS_LOGICAL: i32 = 10;

/// 标记是否已启用 Windows 11 DWM 原生圆角（为 true 时缩放无需重建圆角区域）。
#[cfg(windows)]
static NATIVE_ROUNDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 为窗口四个角添加圆角：Windows 11 优先使用 DWM 原生圆角（抗锯齿），
/// 失败时（如 Windows 10）回退为 SetWindowRgn 圆角裁剪；窗口最大化时取消裁剪。
#[cfg(windows)]
fn apply_window_corners(hwnd: *mut std::ffi::c_void) {
    use std::sync::atomic::Ordering;

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut std::ffi::c_void,
            attribute: u32,
            value: *const std::ffi::c_void,
            size: u32,
        ) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateRoundRectRgn(
            x1: i32,
            y1: i32,
            x2: i32,
            y2: i32,
            ellipse_w: i32,
            ellipse_h: i32,
        ) -> *mut std::ffi::c_void;
        fn DeleteObject(ho: *mut std::ffi::c_void) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowRgn(
            hwnd: *mut std::ffi::c_void,
            hrgn: *mut std::ffi::c_void,
            redraw: i32,
        ) -> i32;
        fn GetWindowRect(hwnd: *mut std::ffi::c_void, rect: *mut Rect) -> i32;
        fn IsZoomed(hwnd: *mut std::ffi::c_void) -> i32;
        fn GetDpiForWindow(hwnd: *mut std::ffi::c_void) -> u32;
    }

    // 已确认系统支持 DWM 原生圆角：无需重复处理
    if NATIVE_ROUNDED.load(Ordering::SeqCst) {
        return;
    }

    // 路径一：Windows 11 DWM 原生圆角（DWMWA_WINDOW_CORNER_PREFERENCE = 33, DWMWCP_ROUND = 2）
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    let preference: u32 = 2;
    let hr = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &preference as *const u32 as *const std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        )
    };
    if hr == 0 {
        NATIVE_ROUNDED.store(true, Ordering::SeqCst);
        return;
    }

    // 路径二：Windows 10 回退，使用圆角窗口区域裁剪
    unsafe {
        if IsZoomed(hwnd) != 0 {
            // 最大化时铺满屏幕，取消圆角裁剪
            SetWindowRgn(hwnd, std::ptr::null_mut(), 1);
            return;
        }
        let mut rect = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return;
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width <= 0 || height <= 0 {
            return;
        }
        let dpi = GetDpiForWindow(hwnd);
        let scale = if dpi == 0 { 1.0 } else { dpi as f64 / 96.0 };
        let radius = (CORNER_RADIUS_LOGICAL as f64 * scale).round() as i32;
        let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, radius * 2, radius * 2);
        if region.is_null() {
            return;
        }
        // SetWindowRgn 成功后区域归系统所有；失败时需要自行释放
        if SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
        }
    }
}

/// 启动 Tauri 应用。
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .setup(|app| {
            let handle = app.handle().clone();
            let settings = MonitorState::load_settings(&handle);
            let state = Arc::new(MonitorState::new(
                Arc::new(services::ServiceManager::new()),
                settings,
            ));
            app.manage(state.clone());
            // 窗口四角圆角（Win11 DWM 原生 / Win10 区域裁剪回退）
            #[cfg(windows)]
            if let Some(window) = app.get_webview_window("main") {
                if let Ok(hwnd) = window.hwnd() {
                    apply_window_corners(hwnd.0 as *mut std::ffi::c_void);
                }
            }
            state::spawn_monitor_tasks(handle.clone(), state.clone());
            let init_msg = state.pick("Monitor initialized", "监控已初始化");
            let entry = state.push_activity("info", init_msg);
            let _ = handle.emit("activity://new", &entry);
            Ok(())
        })
        .on_window_event(|window, event| {
            // 窗口缩放时按新尺寸重建圆角区域（仅 Windows 10 回退路径需要）
            #[cfg(windows)]
            if matches!(event, tauri::WindowEvent::Resized(_)) {
                if let Ok(hwnd) = window.hwnd() {
                    apply_window_corners(hwnd.0 as *mut std::ffi::c_void);
                }
            }
            // 窗口关闭时通知后台任务循环退出，避免遗留无用的采样任务
            if matches!(
                event,
                tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed
            ) {
                if let Some(state) = window.try_state::<Arc<MonitorState>>() {
                    state.shutdown();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_dashboard_snapshot,
            commands::get_gpu_status,
            commands::get_service_status,
            commands::start_service,
            commands::stop_service,
            commands::refresh_all,
            commands::get_activity_logs,
            commands::clear_activity_logs,
            commands::get_app_version,
            commands::get_settings,
            commands::update_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running AI Guardian");
}
