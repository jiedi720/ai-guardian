//! 远程控制模式：通过 Tailscale 在浏览器中查看状态并控制本机 AI 服务。
//!
//! 设计要点：
//!   - 默认关闭，由设置项 `remote_enabled` 控制；开启后在本机 Tailscale IPv4 地址上
//!     启动极简 HTTP 服务（无 Tailscale 时回退监听 0.0.0.0），端口默认 18790
//!     （避开 Windows Hyper-V/WSL 动态保留端口段，例如 8771-8870 无法绑定）。
//!   - 仅使用标准库 `TcpListener` 实现 HTTP/1.1，不引入额外依赖；每个连接独立线程处理，
//!     慢请求（启动服务最长 90 秒）不会阻塞其他请求。
//!   - 所有 `/api/*` 接口都要求访问令牌（查询参数 `token` 或请求头 `X-Auth-Token`），
//!     令牌由设置页生成并展示；静态页面本身不含敏感数据，页面内再输入 / 读取令牌。
//!   - 启停动作复用 `state::execute_action`，与桌面端共享全局动作锁与真实状态机。
//!   - 远程控制台「打开 ComfyUI」按钮：ComfyUI 只监听本机回环地址 127.0.0.1:8188，
//!     远程设备无法直接访问；因此远程服务运行时会在同一绑定地址上额外监听
//!     `COMFY_PROXY_PORT`，把原始 TCP 连接转发到 127.0.0.1:8188（HTTP 与 WebSocket 均透明通过）。

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::models::{parse_service_key, ApiError, Settings};
use crate::services::hidden_command;
use crate::state::{execute_action, MonitorState};

/// 远程控制网页（单文件 HTML，编译时嵌入可执行文件）。
const REMOTE_UI_HTML: &str = include_str!("remote_ui.html");

/// ComfyUI 本机监听端口（ComfyUI 仅绑定 127.0.0.1，远程设备无法直连）。
const COMFY_LOCAL_PORT: u16 = 8188;

/// 远程访问 ComfyUI 的 TCP 转发端口：远程控制服务运行时在同一绑定地址（Tailscale IP，
/// 无 Tailscale 时回退 0.0.0.0）上监听，把原始 TCP 连接转发到 127.0.0.1:8188。
pub const COMFY_PROXY_PORT: u16 = 18188;

/// 远程控制服务状态（供设置页展示）。
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStatusDto {
    /// 设置中是否开启远程控制
    pub enabled: bool,
    /// 服务是否正在监听
    pub running: bool,
    /// 当前设置端口
    pub port: u16,
    /// 实际绑定的地址（Tailscale IP 或 0.0.0.0）
    pub bind_ip: Option<String>,
    /// 检测到的本机 Tailscale IPv4 地址
    pub tailscale_ip: Option<String>,
    /// 可直接在其他设备浏览器打开的访问地址（含令牌；未运行时为 None）
    pub url: Option<String>,
    /// 当前访问令牌
    pub token: String,
    /// 最近一次启动失败的原因
    pub error: Option<String>,
}

/// 运行中的远程控制服务句柄。
struct ServerHandle {
    stop: Arc<AtomicBool>,
    port: u16,
    bind_ip: String,
    host: String,
    tailscale_ip: Option<String>,
    token: String,
    join: Option<JoinHandle<()>>,
    /// ComfyUI TCP 转发线程（端口绑定失败时为 None，远程控制台不显示跳转按钮）
    comfy_tunnel: Option<JoinHandle<()>>,
}

/// 全局服务槽位（单实例应用，同一时刻只运行一个远程控制服务）。
struct ServerSlot {
    handle: Option<ServerHandle>,
    last_error: Option<String>,
}

static SERVER: Mutex<ServerSlot> = Mutex::new(ServerSlot {
    handle: None,
    last_error: None,
});

/// 拼接远程控制访问地址（含访问令牌）。
pub fn access_url(host: &str, port: u16, token: &str) -> String {
    format!("http://{host}:{port}/?token={token}")
}

/// 校验请求携带的访问令牌是否与期望令牌一致（逐字节比较，不提前返回）。
pub fn is_authorized(provided: Option<&str>, expected: &str) -> bool {
    let Some(provided) = provided else {
        return false;
    };
    if expected.is_empty() {
        return false;
    }
    let a = provided.as_bytes();
    let b = expected.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

/// 从查询字符串中提取指定参数的值（如 `a=1&token=abc` → `Some("abc")`）。
pub fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key && !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// 检测本机 Tailscale IPv4 地址（优先固定安装路径，其次 PATH 中的 tailscale）。
pub fn tailscale_ipv4() -> Option<String> {
    const CANDIDATES: [&str; 2] = [r"C:\Program Files\Tailscale\tailscale.exe", "tailscale"];
    for exe in CANDIDATES {
        let output = hidden_command(exe).args(["ip", "-4"]).output();
        if let Ok(out) = output {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                if let Some(ip) = text
                    .lines()
                    .map(|l| l.trim())
                    .find(|l| l.parse::<Ipv4Addr>().is_ok())
                {
                    return Some(ip.to_string());
                }
            }
        }
    }
    None
}

/// 获取本机默认出口网卡的 IPv4 地址（不实际发包，仅用于回退展示访问地址）。
fn local_ipv4() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    match sock.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(v4) if !v4.is_loopback() => Some(v4.to_string()),
        _ => None,
    }
}

/// 查询远程控制当前状态（设置页轮询展示）。
pub fn status(state: &MonitorState) -> RemoteStatusDto {
    let settings = state.settings();
    let slot = SERVER.lock().unwrap();
    match &slot.handle {
        Some(h) => RemoteStatusDto {
            enabled: settings.remote_enabled,
            running: true,
            port: h.port,
            bind_ip: Some(h.bind_ip.clone()),
            tailscale_ip: h.tailscale_ip.clone(),
            url: Some(access_url(&h.host, h.port, &h.token)),
            token: h.token.clone(),
            error: None,
        },
        None => RemoteStatusDto {
            enabled: settings.remote_enabled,
            running: false,
            port: settings.remote_port,
            bind_ip: None,
            tailscale_ip: None,
            url: None,
            token: settings.remote_token.clone(),
            error: slot.last_error.clone(),
        },
    }
}

/// 根据设置启动 / 停止 / 重启远程控制服务（应用启动与设置变更时调用）。
pub fn reconcile(app: AppHandle, state: Arc<MonitorState>, settings: &Settings) {
    let enabled = settings.remote_enabled;
    let desired_port = settings.remote_port;
    let desired_token = settings.remote_token.clone();

    let mut slot = SERVER.lock().unwrap();
    // 现有服务与目标配置不一致时先停止（关闭、端口变化、令牌变化）
    let need_stop = match &slot.handle {
        Some(h) => !enabled || h.port != desired_port || h.token != desired_token,
        None => false,
    };
    if need_stop {
        if let Some(mut h) = slot.handle.take() {
            stop_handle(&mut h);
        }
        slot.last_error = None;
    }
    if !enabled || slot.handle.is_some() {
        drop(slot);
        return;
    }
    match start_server(app.clone(), Arc::clone(&state), desired_port, desired_token) {
        Ok(handle) => {
            slot.last_error = None;
            slot.handle = Some(handle);
            drop(slot);
            let msg = state.pick(
                &format!("Remote control: listening on port {desired_port}"),
                &format!("远程控制：已启动，监听端口 {desired_port}"),
            );
            let entry = state.push_activity("info", msg);
            let _ = app.emit("activity://new", &entry);
        }
        Err(err) => {
            slot.last_error = Some(err.clone());
            drop(slot);
            let msg = state.pick(
                &format!("Remote control: failed to start: {err}"),
                &format!("远程控制：启动失败：{err}"),
            );
            let entry = state.push_activity("error", msg);
            let _ = app.emit("activity://new", &entry);
        }
    }
}

/// 应用退出时停止远程控制服务。
pub fn shutdown() {
    let mut slot = SERVER.lock().unwrap();
    if let Some(mut h) = slot.handle.take() {
        stop_handle(&mut h);
    }
    slot.last_error = None;
}

/// 通知服务线程退出并等待其结束（accept 循环每 50ms 检查一次停止标记）。
fn stop_handle(handle: &mut ServerHandle) {
    handle.stop.store(true, Ordering::SeqCst);
    if let Some(join) = handle.join.take() {
        let _ = join.join();
    }
    // ComfyUI 转发线程与 HTTP 服务共用同一个停止标记，一并等待退出
    if let Some(tunnel) = handle.comfy_tunnel.take() {
        let _ = tunnel.join();
    }
}

/// 当前可用的 ComfyUI 远程访问地址（转发端口已成功监听时返回，如 `http://100.99.61.111:18188`）。
pub fn comfy_proxy_url() -> Option<String> {
    let slot = SERVER.lock().unwrap();
    let handle = slot.handle.as_ref()?;
    handle
        .comfy_tunnel
        .as_ref()
        .map(|_| format!("http://{}:{COMFY_PROXY_PORT}", handle.host))
}

/// 启动 ComfyUI 的原始 TCP 转发：监听 `bind_ip:COMFY_PROXY_PORT`，每条连接转发到
/// `127.0.0.1:8188`。纯字节转发不做任何改写，ComfyUI 页面、API 与 WebSocket 均可直接使用。
fn start_comfy_tunnel(bind_ip: &str, stop: Arc<AtomicBool>) -> std::io::Result<JoinHandle<()>> {
    let listener = TcpListener::bind((bind_ip, COMFY_PROXY_PORT))?;
    listener.set_nonblocking(true)?;
    std::thread::Builder::new()
        .name("comfy-tunnel".into())
        .spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((client, _peer)) => {
                        // 监听 socket 为非阻塞模式；Windows 下 accept 出的连接会继承该模式，
                        // 必须显式改回阻塞，否则转发线程读写会立刻返回 WouldBlock 并提前半关闭上游
                        let _ = client.set_nonblocking(false);
                        let _ = std::thread::Builder::new()
                            .name("comfy-tunnel-conn".into())
                            .spawn(move || pipe_comfy(client, COMFY_LOCAL_PORT));
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(50)),
                }
            }
        })
}

/// 单条连接的双向字节转发：客户端 → 上游（ComfyUI）与上游 → 客户端各用一个线程，
/// 任一方关闭时对另一方向做半关闭（shutdown Write），避免连接悬挂。
/// `upstream_port` 为上游在本机回环地址上的端口（生产环境为 ComfyUI 的 8188）。
pub fn pipe_comfy(client: TcpStream, upstream_port: u16) {
    let Ok(upstream) = TcpStream::connect(("127.0.0.1", upstream_port)) else {
        // 上游（ComfyUI）未运行：直接关闭客户端连接
        return;
    };
    let _ = client.set_nonblocking(false);
    let _ = client.set_nodelay(true);
    let _ = upstream.set_nodelay(true);
    let (Ok(client_r), Ok(upstream_w), Ok(client_w), Ok(upstream_r)) = (
        client.try_clone(),
        upstream.try_clone(),
        client.try_clone(),
        upstream.try_clone(),
    ) else {
        return;
    };
    // 方向一：客户端 → ComfyUI（上行请求）
    let _ = std::thread::Builder::new()
        .name("comfy-up".into())
        .spawn(move || {
            let mut r = client_r;
            let mut w = upstream_w;
            let _ = std::io::copy(&mut r, &mut w);
            let _ = w.shutdown(Shutdown::Write);
        });
    // 方向二：ComfyUI → 客户端（下行响应 / WebSocket 推送）
    let mut r = upstream_r;
    let mut w = client_w;
    let _ = std::io::copy(&mut r, &mut w);
    let _ = w.shutdown(Shutdown::Write);
}

/// 启动 HTTP 服务：优先绑定 Tailscale IP，失败或无 Tailscale 时回退 0.0.0.0。
fn start_server(
    app: AppHandle,
    state: Arc<MonitorState>,
    port: u16,
    token: String,
) -> Result<ServerHandle, String> {
    let tailscale_ip = tailscale_ipv4();
    let (listener, bind_ip) = match &tailscale_ip {
        Some(ip) => match TcpListener::bind((ip.as_str(), port)) {
            Ok(l) => (l, ip.clone()),
            Err(err) => {
                // Tailscale IP 绑定失败（网卡状态异常等）时回退监听全部网卡，仍受令牌保护
                let l = TcpListener::bind(("0.0.0.0", port)).map_err(|e2| {
                    format!("绑定端口 {port} 失败：{e2}（Tailscale IP {ip} 绑定失败：{err}）")
                })?;
                (l, "0.0.0.0".to_string())
            }
        },
        None => {
            let l = TcpListener::bind(("0.0.0.0", port))
                .map_err(|e| format!("绑定端口 {port} 失败：{e}"))?;
            (l, "0.0.0.0".to_string())
        }
    };
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("设置监听非阻塞失败：{e}"))?;

    // 访问地址中使用的主机名：Tailscale IP 优先，其次本机局域网 IP，最后回环地址
    let host = if bind_ip != "0.0.0.0" {
        bind_ip.clone()
    } else {
        tailscale_ip
            .clone()
            .or_else(local_ipv4)
            .unwrap_or_else(|| "127.0.0.1".to_string())
    };

    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let token_thread = token.clone();

    // 同一绑定地址上开启 ComfyUI 的 TCP 转发端口（远程控制台「打开 ComfyUI」按钮使用）；
    // 端口被占用等失败场景只记录活动日志，不影响远程控制服务本身
    let comfy_tunnel = match start_comfy_tunnel(&bind_ip, Arc::clone(&stop)) {
        Ok(tunnel) => Some(tunnel),
        Err(err) => {
            let msg = state.pick(
                &format!("Remote control: ComfyUI tunnel port {COMFY_PROXY_PORT} unavailable: {err}"),
                &format!(
                    "远程控制：ComfyUI 转发端口 {COMFY_PROXY_PORT} 不可用（{err}），远程控制台无法跳转 ComfyUI"
                ),
            );
            let entry = state.push_activity("warn", msg);
            let _ = app.emit("activity://new", &entry);
            None
        }
    };

    let join = std::thread::Builder::new()
        .name("remote-control".into())
        .spawn(move || server_loop(listener, stop_thread, token_thread, app, state))
        .map_err(|e| format!("启动远程控制线程失败：{e}"))?;

    Ok(ServerHandle {
        stop,
        port,
        bind_ip,
        host,
        tailscale_ip,
        token,
        join: Some(join),
        comfy_tunnel,
    })
}

/// 监听循环：非阻塞 accept，每个连接交给独立线程处理。
fn server_loop(
    listener: TcpListener,
    stop: Arc<AtomicBool>,
    token: String,
    app: AppHandle,
    state: Arc<MonitorState>,
) {
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _peer)) => {
                let token = token.clone();
                let app = app.clone();
                let state = Arc::clone(&state);
                let _ = std::thread::Builder::new()
                    .name("remote-conn".into())
                    .spawn(move || {
                        // 连接线程内没有 tokio 上下文：用 Tauri 运行时 block_on 执行异步动作
                        let _ = tauri::async_runtime::block_on(handle_connection(
                            stream, &token, &app, &state,
                        ));
                    });
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(_) => {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

/// 处理单个 HTTP 请求：解析请求行与请求头 → 静态页面 / 令牌校验 → 路由分发。
async fn handle_connection(
    mut stream: TcpStream,
    token: &str,
    app: &AppHandle,
    state: &Arc<MonitorState>,
) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let mut reader = BufReader::new(stream.try_clone()?);

    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }
    // 读取并丢弃请求头（限制行数，避免异常请求占用资源），同时提取 X-Auth-Token
    let mut header_token: Option<String> = None;
    for _ in 0..100 {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("x-auth-token") {
                header_token = Some(value.trim().to_string());
            }
        }
    }

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("/").to_string();
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (target.clone(), String::new()),
    };

    // 静态页面无需令牌（页面内再输入 / 读取令牌），其余接口全部需要鉴权
    if method == "GET" && (path == "/" || path == "/index.html") {
        return write_response(
            &mut stream,
            200,
            "text/html; charset=utf-8",
            REMOTE_UI_HTML.as_bytes(),
        );
    }

    let provided = query_param(&query, "token").or(header_token);
    if !is_authorized(provided.as_deref(), token) {
        let err = ApiError::new("UNAUTHORIZED", "访问令牌无效或缺失");
        return write_json(&mut stream, 401, &err);
    }

    match (method.as_str(), path.as_str()) {
        ("GET", "/api/health") => {
            let body = serde_json::json!({ "ok": true, "version": env!("CARGO_PKG_VERSION") });
            write_json(&mut stream, 200, &body)
        }
        ("GET", "/api/snapshot") => write_json(&mut stream, 200, &state.dashboard()),
        ("GET", "/api/activity") => write_json(&mut stream, 200, &state.activity_logs()),
        ("GET", "/api/qwen-calls") => {
            write_json(&mut stream, 200, &state.manager().qwen_call_logs())
        }
        // 读取某条 Qwen4 调用的完整提示词（?file=<12 位数字>.txt）
        ("GET", "/api/qwen-prompt") => {
            let Some(file) = query_param(&query, "file") else {
                let err = ApiError::new("INVALID_PROMPT_FILE", "缺少 file 参数");
                return write_json(&mut stream, 400, &err);
            };
            match state.manager().read_qwen_prompt(&file) {
                Ok(content) => {
                    let body = serde_json::json!({ "content": content });
                    write_json(&mut stream, 200, &body)
                }
                Err(err) => {
                    let status = match err.code.as_str() {
                        "INVALID_PROMPT_FILE" => 400,
                        "PROMPT_NOT_FOUND" => 404,
                        _ => 500,
                    };
                    write_json(&mut stream, status, &err)
                }
            }
        }
        ("GET", "/api/comfy-calls") => {
            write_json(&mut stream, 200, &state.manager().comfy_call_logs())
        }
        // ComfyUI 当前生成进度（与桌面端 comfy://progress 事件同一份快照）
        ("GET", "/api/comfy-progress") => {
            write_json(&mut stream, 200, &crate::comfy_progress::current())
        }
        // ComfyUI 远程访问地址（TCP 转发端口已监听时返回 url，否则为 null）
        ("GET", "/api/comfy-url") => {
            let body = serde_json::json!({ "url": comfy_proxy_url() });
            write_json(&mut stream, 200, &body)
        }
        ("POST", "/api/refresh") => {
            state.request_force_all();
            state.wake();
            let body = serde_json::json!({ "triggered": true });
            write_json(&mut stream, 200, &body)
        }
        ("POST", "/api/activity/clear") => {
            state.clear_activity();
            let _ = app.emit("activity://cleared", ());
            write_json(&mut stream, 200, &state.activity_logs())
        }
        ("POST", p) if p.starts_with("/api/service/") => {
            // 路径形如 /api/service/{qwen4|comfyui}/{start|stop}
            let rest = &p["/api/service/".len()..];
            let mut segs = rest.split('/');
            let sid_key = segs.next().unwrap_or("");
            let action = segs.next().unwrap_or("");
            let sid = match parse_service_key(sid_key) {
                Ok(sid) => sid,
                Err(err) => return write_json(&mut stream, 400, &err),
            };
            let start = match action {
                "start" => true,
                "stop" => false,
                _ => {
                    let err = ApiError::new("NOT_FOUND", "未知操作（仅支持 start | stop）");
                    return write_json(&mut stream, 404, &err);
                }
            };
            match execute_action(app.clone(), Arc::clone(state), sid, start).await {
                Ok(result) => write_json(&mut stream, 200, &result),
                Err(err) => {
                    let status = match err.code.as_str() {
                        "INVALID_SERVICE" => 400,
                        "BUSY" => 409,
                        "TIMEOUT" => 504,
                        _ => 500,
                    };
                    write_json(&mut stream, status, &err)
                }
            }
        }
        _ => {
            let err = ApiError::new("NOT_FOUND", "接口不存在");
            write_json(&mut stream, 404, &err)
        }
    }
}

/// 写出完整 HTTP 响应（Connection: close，禁用缓存与内容类型嗅探）。
fn write_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        409 => "Conflict",
        500 => "Internal Server Error",
        504 => "Gateway Timeout",
        _ => "OK",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

/// 写出 JSON 响应。
fn write_json<T: Serialize>(stream: &mut TcpStream, status: u16, value: &T) -> std::io::Result<()> {
    match serde_json::to_vec(value) {
        Ok(body) => write_response(stream, status, "application/json; charset=utf-8", &body),
        Err(_) => write_response(
            stream,
            500,
            "application/json; charset=utf-8",
            br#"{"code":"INTERNAL","message":"serialize failed"}"#,
        ),
    }
}
