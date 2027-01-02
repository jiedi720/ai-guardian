//! Qwen4 本地 OpenAI 兼容代理（默认监听 `0.0.0.0:8081` → 转发到 `127.0.0.1:8080`）：
//! 对 `/v1/chat/completions` 的消息列表做滑动窗口压缩——估算 token 超过预算时丢弃较早的
//! 对话轮次、保留系统提示与最近上下文，避免超长历史导致预填充/生成过慢而触发调用方超时。
//! 其余请求与响应（包括流式 SSE）全部原样透传。

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{json, Value};

/// 代理监听地址（0.0.0.0 使本机、局域网与 Tailscale 调用方都可访问）
pub const PROXY_HOST: &str = "0.0.0.0";
/// 代理监听端口（llama-server 占用 8080，代理使用 8081）
pub const PROXY_PORT: u16 = 8081;
/// 上游 llama-server 地址
pub const UPSTREAM_ADDR: &str = "127.0.0.1:8080";
/// 代理日志文件路径（记录每次 chat 请求是否到达、是否压缩及压缩前后 token 估算）
const PROXY_LOG_FILE: &str = r"C:\AI\llama.cpp\logs\ai-guardian-qwen-proxy.log";
/// 上下文预算（估算 token 数）：请求超过该值时触发滑动窗口压缩。
/// 模型上下文上限为 1M（当前启动档位 750K），但上下文越长生成越慢
/// （约 290K 时仅 7~11 tok/s），因此默认压缩到 128K 以内以兼顾上下文容量与响应速度
pub const CONTEXT_BUDGET_TOKENS: usize = 128_000;

/// 代理停止标记与启动标记（保证只启动一个监听线程）
static STOP: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);

/// 启动代理监听线程（重复调用无效果）；端口被占用等绑定失败时静默跳过。
pub fn spawn() {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    STOP.store(false, Ordering::SeqCst);
    // 启动时重置代理日志（过大或上次运行残留），写入本次启动标记
    let _ = std::fs::write(
        PROXY_LOG_FILE,
        format!(
            "{} 代理启动：监听 {}:{} → {}（预算 {} tokens）\n",
            crate::models::now_hms(),
            PROXY_HOST,
            PROXY_PORT,
            UPSTREAM_ADDR,
            CONTEXT_BUDGET_TOKENS
        ),
    );
    let _ = std::thread::Builder::new()
        .name("qwen-proxy".into())
        .spawn(server_loop);
}

/// 追加一行代理日志（失败时静默忽略，不影响请求转发）。
fn log_proxy(line: &str) {
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(PROXY_LOG_FILE)
    {
        let _ = writeln!(file, "{} {}", crate::models::now_hms(), line);
    }
}

/// 通知代理监听线程退出（应用关闭时调用）。
pub fn shutdown() {
    STOP.store(true, Ordering::SeqCst);
}

/// 代理监听循环：非阻塞 accept，每个连接交给独立线程处理（保证长响应不阻塞其他调用）。
fn server_loop() {
    let listener = match TcpListener::bind((PROXY_HOST, PROXY_PORT)) {
        Ok(l) => l,
        Err(_) => return,
    };
    let _ = listener.set_nonblocking(true);
    while !STOP.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _peer)) => {
                let _ = std::thread::Builder::new()
                    .name("qwen-proxy-conn".into())
                    .spawn(move || {
                        let _ = handle_client(stream);
                    });
            }
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(30));
            }
            Err(_) => {
                std::thread::sleep(Duration::from_millis(30));
            }
        }
    }
}

/// 已解析的 HTTP 请求（仅保留代理转发所需字段）。
struct HttpRequest {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

/// 解析一条 HTTP 请求：请求行、请求头与请求体（支持 Content-Length 与 chunked）。
fn read_request(stream: &TcpStream) -> io::Result<Option<HttpRequest>> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(None);
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("/").to_string();

    let mut headers: Vec<(String, String)> = Vec::new();
    let mut content_length: usize = 0;
    let mut chunked = false;
    for _ in 0..200 {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            let name = name.trim().to_string();
            let value = value.trim().to_string();
            if name.eq_ignore_ascii_case("content-length") {
                content_length = value.parse().unwrap_or(0);
            } else if name.eq_ignore_ascii_case("transfer-encoding")
                && value.to_ascii_lowercase().contains("chunked")
            {
                chunked = true;
            }
            headers.push((name, value));
        }
    }

    let body = if chunked {
        read_chunked_body(&mut reader)?
    } else if content_length > 0 {
        let mut buf = vec![0u8; content_length];
        reader.read_exact(&mut buf)?;
        buf
    } else {
        Vec::new()
    };

    Ok(Some(HttpRequest {
        method,
        target,
        headers,
        body,
    }))
}

/// 读取 chunked 编码的请求体并解码为完整字节。
fn read_chunked_body(reader: &mut impl BufRead) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let mut size_line = String::new();
        if reader.read_line(&mut size_line)? == 0 {
            break;
        }
        let hex = size_line.trim().split(';').next().unwrap_or("");
        let size = usize::from_str_radix(hex, 16).unwrap_or(0);
        if size == 0 {
            // 读取尾部 trailer 直到空行
            loop {
                let mut trailer = String::new();
                let n = reader.read_line(&mut trailer)?;
                if n == 0 || trailer == "\r\n" || trailer == "\n" {
                    break;
                }
            }
            break;
        }
        let mut chunk = vec![0u8; size];
        reader.read_exact(&mut chunk)?;
        out.extend_from_slice(&chunk);
        let mut crlf = String::new();
        reader.read_line(&mut crlf)?;
    }
    Ok(out)
}

/// 处理单个客户端连接：读取请求 → 必要时压缩消息 → 转发到 llama-server → 原样透传响应。
fn handle_client(mut client: TcpStream) -> io::Result<()> {
    let peer = client
        .peer_addr()
        .map(|a| a.to_string())
        .unwrap_or_else(|_| "unknown".to_string());
    let Some(req) = read_request(&client)? else {
        return Ok(());
    };
    let mut body = req.body;
    // 仅对 /chat/completions 的 JSON 请求做上下文压缩，其余请求体原样转发
    let path = req.target.split('?').next().unwrap_or("");
    if req.method.eq_ignore_ascii_case("POST") && path.ends_with("/chat/completions") {
        let original_len = body.len();
        match serde_json::from_slice::<Value>(&body) {
            Ok(payload) => {
                let before = estimate_request_tokens(&payload);
                if let Some((compressed, report)) =
                    compress_chat_payload(payload, CONTEXT_BUDGET_TOKENS)
                {
                    if let Ok(bytes) = serde_json::to_vec(&compressed) {
                        log_proxy(&format!(
                            "{peer} POST {path} 压缩：约 {} tokens → 约 {} tokens（省略 {} 条消息，保留 {} 条，体积 {} → {} 字节）",
                            report.before_tokens,
                            report.after_tokens,
                            report.dropped_messages,
                            report.kept_messages,
                            original_len,
                            bytes.len()
                        ));
                        body = bytes;
                    }
                } else {
                    log_proxy(&format!(
                        "{peer} POST {path} 透传：约 {before} tokens（预算 {} tokens 内，{} 字节）",
                        CONTEXT_BUDGET_TOKENS, original_len
                    ));
                }
            }
            Err(_) => {
                log_proxy(&format!(
                    "{peer} POST {path} 透传：JSON 解析失败（{original_len} 字节）"
                ));
            }
        }
    }

    let mut upstream = match TcpStream::connect(UPSTREAM_ADDR) {
        Ok(s) => s,
        Err(_) => {
            log_proxy(&format!(
                "{peer} POST {path} 失败：无法连接 {UPSTREAM_ADDR}"
            ));
            let err = br#"{"error":{"message":"Qwen4 llama-server (127.0.0.1:8080) is not reachable","type":"proxy_error"}}"#;
            return write_http_response(
                &mut client,
                502,
                "Bad Gateway",
                "application/json; charset=utf-8",
                err,
            );
        }
    };

    // 重新组装请求头：跳过与连接/长度相关的头，由代理重新填写
    let mut head = format!("{} {} HTTP/1.1\r\n", req.method, req.target);
    for (name, value) in &req.headers {
        let skip = [
            "host",
            "content-length",
            "connection",
            "transfer-encoding",
            "accept-encoding",
            "expect",
        ];
        if skip.iter().any(|s| name.eq_ignore_ascii_case(s)) {
            continue;
        }
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str(&format!(
        "Host: {UPSTREAM_ADDR}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    ));
    upstream.write_all(head.as_bytes())?;
    if !body.is_empty() {
        upstream.write_all(&body)?;
    }
    upstream.flush()?;

    // 逐块透传上游响应（同时适用于流式 SSE 与普通 JSON），不解析、不缓冲整包
    let mut buf = [0u8; 16 * 1024];
    loop {
        let n = upstream.read(&mut buf)?;
        if n == 0 {
            break;
        }
        client.write_all(&buf[..n])?;
        client.flush()?;
    }
    Ok(())
}

/// 写出一个简短的 HTTP 响应（用于代理自身的错误响应）。
fn write_http_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: &str,
    body: &[u8],
) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

/// 估算一段文本的 token 数：ASCII 约 4 字符 1 token，非 ASCII（中文等）按 1 字符 1 token 保守估算。
pub fn estimate_text_tokens(text: &str) -> usize {
    let mut ascii = 0usize;
    let mut other = 0usize;
    for ch in text.chars() {
        if ch.is_ascii() {
            ascii += 1;
        } else {
            other += 1;
        }
    }
    (ascii + 3) / 4 + other
}

/// 把字符串中所有 `data:...;base64,<数据>` 的图片 base64 内容替换为占位符，
/// 返回（替换后的文本, 图片数量），避免把图片二进制编码误当作提示词文本 token 计算。
fn replace_data_urls(text: &str) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let mut images = 0usize;
    let mut rest = text;
    while let Some(start) = rest.find("data:") {
        let after = &rest[start..];
        if let Some(b64_rel) = after.find(";base64,") {
            let data_start = start + b64_rel + ";base64,".len();
            if let Some(end_rel) = rest[data_start..].find('"') {
                out.push_str(&rest[..start]);
                out.push_str("data:image;base64,(omitted)");
                images += 1;
                rest = &rest[data_start + end_rel..];
                continue;
            }
        }
        // 非法或不完整的 data URL：保留前 5 个字符继续向后扫描
        out.push_str(&rest[..start + 5]);
        rest = &rest[start + 5..];
    }
    out.push_str(rest);
    (out, images)
}

/// 估算单条消息的 token 数：按整条消息的 JSON 文本估算（覆盖 content、tool_calls、
/// reasoning_content 等所有字段），图片 data URL 中的 base64 不按文本计算而是每张按 1600 tokens 计。
pub fn estimate_message_tokens(msg: &Value) -> usize {
    let json_text = msg.to_string();
    let (clean, images) = replace_data_urls(&json_text);
    estimate_text_tokens(&clean) + images * 1600
}

/// 估算一次 chat/completions 请求的总 token 数（消息列表 + tools 定义）。
pub fn estimate_request_tokens(payload: &Value) -> usize {
    let mut total = 0usize;
    if let Some(tools) = payload.get("tools") {
        total += estimate_text_tokens(&tools.to_string());
    }
    if let Some(messages) = payload.get("messages").and_then(|m| m.as_array()) {
        total += messages.iter().map(estimate_message_tokens).sum::<usize>();
    }
    total
}

/// 请求压缩的结果信息（供测试与调试使用）。
#[derive(Debug, Clone)]
pub struct CompressionReport {
    /// 压缩前估算 token 总数
    pub before_tokens: usize,
    /// 压缩后估算 token 总数
    pub after_tokens: usize,
    /// 被省略的消息条数
    pub dropped_messages: usize,
    /// 保留的消息条数（不含插入的提示消息）
    pub kept_messages: usize,
}

/// 在已解析的请求对象上执行滑动窗口压缩：
/// - 保留开头所有连续的 system 消息（系统提示必须保留）；
/// - 从末尾向前累加最近消息直到预算用尽，并保证至少保留最后一条；
/// - 保留区从第一个 user 消息开始截齐（避免半截工具调用），不会留下孤立的 tool 消息；
/// - 在系统提示后插入一条 system 提示，说明省略了多少条旧消息。
/// 未超预算或结构不符合预期时返回 `None`。
pub fn compress_chat_payload(
    mut payload: Value,
    budget: usize,
) -> Option<(Value, CompressionReport)> {
    let messages = payload.get("messages")?.as_array()?.clone();
    if messages.is_empty() {
        return None;
    }
    let before_tokens = estimate_request_tokens(&payload);
    if before_tokens <= budget {
        return None;
    }

    // 不可压缩的固定开销：tools 定义等
    let mut fixed = 0usize;
    if let Some(tools) = payload.get("tools") {
        fixed += estimate_text_tokens(&tools.to_string());
    }
    // 开头的连续 system 消息必须保留
    let mut sys_count = 0usize;
    while sys_count < messages.len()
        && messages[sys_count].get("role").and_then(|r| r.as_str()) == Some("system")
    {
        sys_count += 1;
    }
    let system_tokens: usize = messages[..sys_count]
        .iter()
        .map(estimate_message_tokens)
        .sum();
    let available = budget.saturating_sub(fixed + system_tokens);

    // 从末尾向前累积最近消息，预算用尽即止（至少保留最后一条）
    let mut kept_rev: Vec<Value> = Vec::new();
    let mut used = 0usize;
    for msg in messages[sys_count..].iter().rev() {
        let t = estimate_message_tokens(msg);
        if !kept_rev.is_empty() && used + t > available {
            break;
        }
        used += t;
        kept_rev.push(msg.clone());
        if used >= available {
            break;
        }
    }
    kept_rev.reverse();
    let mut kept = kept_rev;

    // 保证保留区完整包含最后一轮用户消息（从最后一条 user 消息到末尾），
    // 不会把最后一轮对话截断，也不会留下孤立的 tool 消息
    if let Some(rel) = messages[sys_count..]
        .iter()
        .rposition(|m| m.get("role").and_then(|r| r.as_str()) == Some("user"))
    {
        let abs = sys_count + rel;
        if messages.len() - kept.len() > abs {
            kept = messages[abs..].to_vec();
        }
    } else {
        // 没有 user 消息的非典型请求：去掉开头孤立的工具结果
        while kept.len() > 1 && kept[0].get("role").and_then(|r| r.as_str()) == Some("tool") {
            kept.remove(0);
        }
        if kept.is_empty() {
            kept = messages[messages.len() - 1..].to_vec();
        }
    }
    // 保留区从一条 user 消息开始，丢掉开头半截的 assistant / tool 片段
    while kept.len() > 1 && kept[0].get("role").and_then(|r| r.as_str()) != Some("user") {
        kept.remove(0);
    }
    if kept.is_empty() {
        return None;
    }
    let start_idx = messages.len() - kept.len();
    if start_idx <= sys_count {
        return None;
    }
    let dropped = start_idx - sys_count;
    let kept_tokens: usize = kept.iter().map(estimate_message_tokens).sum();
    let notice = json!({
        "role": "system",
        "content": format!(
            "[AI Guardian 自动压缩上下文] 已省略较早的 {dropped} 条消息，仅保留最近 {kept_count} 条对话（压缩后约 {kept_tokens} tokens）。",
            kept_count = kept.len()
        )
    });
    let mut new_messages: Vec<Value> = messages[..sys_count].to_vec();
    new_messages.push(notice);
    new_messages.extend(kept);
    payload["messages"] = Value::Array(new_messages);

    let after_tokens = estimate_request_tokens(&payload);
    let report = CompressionReport {
        before_tokens,
        after_tokens,
        dropped_messages: dropped,
        kept_messages: messages.len() - sys_count - dropped,
    };
    Some((payload, report))
}

/// 对 chat/completions 请求体字节执行滑动窗口压缩：需要压缩时返回新请求体字节，否则返回 `None`。
pub fn compress_chat_body(body: &[u8], budget: usize) -> Option<Vec<u8>> {
    let payload: Value = serde_json::from_slice(body).ok()?;
    let (compressed, _report) = compress_chat_payload(payload, budget)?;
    serde_json::to_vec(&compressed).ok()
}
