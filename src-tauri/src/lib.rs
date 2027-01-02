//! AI-Guardian Tauri 2 后端库：保留原有 ServiceManager / sample_gpu 业务逻辑，
//! 通过独立异步任务采集状态，并以 Commands + Events 暴露给 React 前端。

pub mod comfy_progress;
pub mod commands;
pub mod models;
pub mod monitor;
pub mod qwen_proxy;
pub mod remote;
pub mod services;
pub mod state;

use std::sync::Arc;

use tauri::{Emitter, Manager};

use state::MonitorState;

/// 窗口圆角半径（逻辑像素，按窗口 DPI 缩放）。
#[cfg(windows)]
const CORNER_RADIUS_LOGICAL: i32 = 12;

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
    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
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
        fn GetClientRect(hwnd: *mut std::ffi::c_void, rect: *mut Rect) -> i32;
        fn ClientToScreen(hwnd: *mut std::ffi::c_void, point: *mut Point) -> i32;
        fn IsZoomed(hwnd: *mut std::ffi::c_void) -> i32;
        fn GetDpiForWindow(hwnd: *mut std::ffi::c_void) -> u32;
    }

    // 已确认系统支持 DWM 原生圆角：无需重复处理
    if NATIVE_ROUNDED.load(Ordering::SeqCst) {
        return;
    }

    // 路径一：Windows 11 DWM 原生圆角（DWMWA_WINDOW_CORNER_PREFERENCE = 33, DWMWCP_ROUND = 2）
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    // Windows 11 的窗口边框颜色属性（DWMWA_BORDER_COLOR = 34），DWMWA_COLOR_NONE 表示不绘制边框
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;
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
        // 无边框窗口在 Win11 上仍可能绘制 1px 外框线，显式关闭以避免黑边/白边（旧版本不支持时忽略错误）
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                &DWMWA_COLOR_NONE as *const u32 as *const std::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }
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
        // 无边框窗口仍保留约 8px 的不可见缩放边距（WS_THICKFRAME 阴影区），
        // 圆角区域必须对齐到可见客户区，否则圆角会落在不可见边距上导致可见四角仍是直角。
        let mut client = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetClientRect(hwnd, &mut client) == 0 {
            return;
        }
        let mut origin = Point { x: 0, y: 0 };
        if ClientToScreen(hwnd, &mut origin) == 0 {
            return;
        }
        let offset_x = origin.x - rect.left;
        let offset_y = origin.y - rect.top;
        let width = client.right - client.left;
        let height = client.bottom - client.top;
        if width <= 0 || height <= 0 {
            return;
        }
        let dpi = GetDpiForWindow(hwnd);
        let scale = if dpi == 0 { 1.0 } else { dpi as f64 / 96.0 };
        let radius = (CORNER_RADIUS_LOGICAL as f64 * scale).round() as i32;
        let region = CreateRoundRectRgn(
            offset_x,
            offset_y,
            offset_x + width + 1,
            offset_y + height + 1,
            radius * 2,
            radius * 2,
        );
        if region.is_null() {
            return;
        }
        // SetWindowRgn 成功后区域归系统所有；失败时需要自行释放
        if SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
        }
    }
}

/// 将窗口在所在显示器居中（按窗口外框尺寸与显示器物理尺寸计算，支持高 DPI 与多显示器）。
fn center_window(window: &tauri::WebviewWindow) {
    let Ok(Some(monitor)) = window.current_monitor() else {
        return;
    };
    let Ok(outer) = window.outer_size() else {
        return;
    };
    let mpos = monitor.position();
    let msize = monitor.size();
    let x = mpos.x + (msize.width as i32 - outer.width as i32).max(0) / 2;
    let y = mpos.y + (msize.height as i32 - outer.height as i32).max(0) / 2;
    let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
}

/// 启动 Tauri 应用。
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();
            let settings = MonitorState::load_settings(&handle);
            let state = Arc::new(MonitorState::new(
                Arc::new(services::ServiceManager::new()),
                settings,
            ));
            app.manage(state.clone());
            if let Some(window) = app.get_webview_window("main") {
                // 窗口创建时为隐藏状态（visible: false），先居中并设置圆角，再显示，
                // 避免窗口先在默认位置出现、随后移动到居中位置造成闪烁跳动。
                center_window(&window);
                // 窗口四角圆角（Win11 DWM 原生 / Win10 区域裁剪回退）
                #[cfg(windows)]
                if let Ok(hwnd) = window.hwnd() {
                    apply_window_corners(hwnd.0 as *mut std::ffi::c_void);
                }
                let _ = window.show();
            }
            state::spawn_monitor_tasks(handle.clone(), state.clone());
            // 安装 ComfyUI 进度上报扩展（缺失/变化时写入 custom_nodes，下次启动 ComfyUI 生效）
            let _ = comfy_progress::ensure_progress_node();
            // 启动 ComfyUI 生成进度采集线程（comfy://progress 事件）
            comfy_progress::spawn(handle.clone());
            // 若设置中已开启远程控制模式，应用启动时自动恢复监听
            remote::reconcile(handle.clone(), state.clone(), &state.settings());
            // 启动 Qwen4 本地 OpenAI 兼容代理（8081 → 8080，自动滑动窗口压缩超长上下文）
            qwen_proxy::spawn();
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
            // 窗口关闭：先隐藏窗口，稍后再销毁。
            // 销毁 WebView2 子窗口与顶层窗口的过程中，系统会短暂用默认画刷重绘，
            // 在边框隐藏的瞬间露出经典（Win2000 风格）边框/背景造成闪屏；
            // 先隐藏窗口再销毁可确保这一过程完全不可见，用户只看到窗口干净消失。
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if let Some(state) = window.try_state::<Arc<MonitorState>>() {
                    state.shutdown();
                }
                // 停止远程控制 HTTP 服务、Qwen 代理与进度采集线程，避免残留后台线程
                remote::shutdown();
                qwen_proxy::shutdown();
                comfy_progress::shutdown();
                let _ = window.hide();
                let app = window.app_handle().clone();
                std::thread::spawn(move || {
                    // 留出时间让隐藏完成重绘，再销毁窗口并退出应用
                    std::thread::sleep(std::time::Duration::from_millis(120));
                    match app.get_webview_window("main") {
                        Some(win) => {
                            let _ = win.destroy();
                        }
                        None => app.exit(0),
                    }
                });
                return;
            }
            // 窗口销毁时通知后台任务循环退出，避免遗留无用的采样任务
            if matches!(event, tauri::WindowEvent::Destroyed) {
                if let Some(state) = window.try_state::<Arc<MonitorState>>() {
                    state.shutdown();
                }
                remote::shutdown();
                qwen_proxy::shutdown();
                comfy_progress::shutdown();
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
            commands::open_service_log,
            commands::open_comfyui_page,
            commands::open_comfy_output,
            commands::get_comfy_progress,
            commands::get_qwen_call_logs,
            commands::get_qwen_prompt,
            commands::get_comfy_call_logs,
            commands::get_settings,
            commands::update_settings,
            commands::get_remote_status
        ])
        .run(tauri::generate_context!())
        .expect("error while running AI Guardian");
}
