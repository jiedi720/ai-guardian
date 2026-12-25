//! 服务定义与启停管理：封装 Qwen4(llama-server :8080) 与 ComfyUI H3(:8188) 的
//! 启动、停止、状态探测逻辑。
//!
//! 关键设计（来自部署日志的经验）：
//!   - 两个服务都吃 ~22-24 GB 显存，**同一时刻只能跑一个**，启动前会做互斥检查。
//!   - Qwen4 的 `run-qwen4.bat` 末尾有 `pause`，不能直接用 ShellExecute 调 bat，
//!     而要直接调 `llama-server.exe` 并自行拼参数（参数已在日志中全部验证过）。
//!   - ComfyUI 走 venv python 启动，停服按 8188 端口 LISTENING 的 PID 杀。

use anyhow::{anyhow, Context, Result};
use std::ffi::OsStr;
use std::net::TcpStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

/// Windows 下以隐藏控制台方式创建子进程命令：桌面 GUI 调用 netstat / taskkill /
/// llama-server / python 等控制台程序时使用 CREATE_NO_WINDOW，避免弹出黑色控制台窗口。
fn hidden_command(program: impl AsRef<OsStr>) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// 服务标识。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceId {
    Qwen4,
    ComfyUI,
}

impl ServiceId {
    pub fn display_name(&self) -> &'static str {
        match self {
            ServiceId::Qwen4 => "Qwen4-35B-A3B (llama-server)",
            ServiceId::ComfyUI => "ComfyUI (MiniMax H3)",
        }
    }
    pub fn port(&self) -> u16 {
        match self {
            ServiceId::Qwen4 => 8080,
            ServiceId::ComfyUI => 8188,
        }
    }
}

/// 单个服务的运行状态快照。
#[derive(Clone, Debug, Default)]
pub struct ServiceStatus {
    pub port_listening: bool, // 端口是否有进程在 LISTEN
    pub http_ok: bool,        // 健康接口是否 200
    pub pid: Option<u32>,     // 监听该端口的 PID（若探测到）
}

impl ServiceStatus {
    /// 综合判定：进程在线 = 端口在听 且 HTTP 200。
    pub fn alive(&self) -> bool {
        self.port_listening && self.http_ok
    }
}

/// 服务管理器：持有两个服务的配置并执行启停。
pub struct ServiceManager {
    /// Qwen4 启动参数（已验证的全集）。
    qwen4_exe: String,
    qwen4_model: String,
    qwen4_api_key_file: String,
    /// ComfyUI 启动参数。
    comfy_python: String,
    comfy_cwd: String,
}

impl Default for ServiceManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ServiceManager {
    /// 用本机已验证的固定路径构造管理器（路径来自部署日志，硬编码以保证一致）。
    pub fn new() -> Self {
        Self {
            qwen4_exe: r"C:\AI\llama.cpp\llama-server.exe".into(),
            qwen4_model:
                r"C:\AI\Models\Qwen4-35B-A3B\Qwen4-35B-A3B-Uncensored-AD-Q4_K_M-00001-of-00002.gguf"
                    .into(),
            qwen4_api_key_file: r"C:\AI\llama.cpp\api-key.txt".into(),
            comfy_python: r"C:\AI\ComfyUI\venv\Scripts\python.exe".into(),
            comfy_cwd: r"C:\AI\ComfyUI\ComfyUI".into(),
        }
    }

    pub fn get(&self, sid: ServiceId) -> ServiceId {
        sid
    }

    // ------------------------------------------------------------------ 状态探测

    /// 探测某服务当前状态。
    pub fn probe(&self, sid: ServiceId) -> ServiceStatus {
        let port = sid.port();
        let port_listening = is_port_listening(port);
        let pid = if port_listening {
            pid_listening_on_port(port)
        } else {
            None
        };
        let http_ok = match sid {
            ServiceId::Qwen4 => http_get_ok(&format!("http://127.0.0.1:{port}/health"), 200),
            ServiceId::ComfyUI => {
                // ComfyUI 根路径返回 200 即表示 Web/API 已就绪
                http_get_ok(&format!("http://127.0.0.1:{port}/"), 200)
                    || http_get_ok(&format!("http://127.0.0.1:{port}/system_stats"), 200)
            }
        };
        ServiceStatus {
            port_listening,
            http_ok,
            pid,
        }
    }

    // ------------------------------------------------------------------ 启动

    /// 启动指定服务。若另一服务仍在跑，出于显存互斥拒绝启动。
    pub fn start(&self, sid: ServiceId) -> Result<String> {
        // 互斥：先确认另一服务没在跑
        let other = match sid {
            ServiceId::Qwen4 => ServiceId::ComfyUI,
            ServiceId::ComfyUI => ServiceId::Qwen4,
        };
        let other_st = self.probe(other);
        if occupies_service_port(&other_st) {
            let health = if other_st.http_ok {
                "HTTP 健康检查通过"
            } else {
                "端口仍在监听，但 HTTP 健康检查未通过"
            };
            anyhow::bail!(
                "{} 仍占用端口 {}（{}）。两服务共享 24GB 显存，必须先停止对方。\n可执行: ai-guardian stop {}",
                other.display_name(),
                other.port(),
                health,
                match other { ServiceId::Qwen4 => "qwen4", ServiceId::ComfyUI => "comfyui" }
            );
        }

        // 幂等：健康检查通过时视为已运行；端口被占用但健康检查失败时拒绝重复拉起。
        let st = self.probe(sid);
        if st.alive() {
            return Ok(format!(
                "已在运行（PID {:?}, 端口 {} 在线）",
                st.pid,
                sid.port()
            ));
        }
        if occupies_service_port(&st) {
            anyhow::bail!(
                "{} 的端口 {} 已被占用，但 HTTP 健康检查失败。为避免重复启动进程，已拒绝启动。",
                sid.display_name(),
                sid.port()
            );
        }

        match sid {
            ServiceId::Qwen4 => self.start_qwen4(),
            ServiceId::ComfyUI => self.start_comfyui(),
        }
    }

    /// 直接拉起 llama-server.exe（绕过带 pause 的 bat）。
    fn start_qwen4(&self) -> Result<String> {
        if !Path::new(&self.qwen4_exe).exists() {
            anyhow::bail!("找不到 llama-server.exe: {}", self.qwen4_exe);
        }
        if !Path::new(&self.qwen4_model).exists() {
            anyhow::bail!("找不到模型文件: {}", self.qwen4_model);
        }
        let child = hidden_command(&self.qwen4_exe)
            .current_dir(r"C:\AI\llama.cpp")
            .arg("-m")
            .arg(&self.qwen4_model)
            .arg("-a")
            .arg("qwen4-35b-a3b")
            .arg("--host")
            .arg("0.0.0.0")
            .arg("--port")
            .arg("8080")
            .arg("--api-key-file")
            .arg(&self.qwen4_api_key_file)
            .arg("--fit")
            .arg("on")
            .arg("--fit-target")
            .arg("2048")
            .arg("-c")
            .arg("65536")
            .arg("-np")
            .arg("1")
            .arg("--jinja")
            .arg("--flash-attn")
            .arg("on")
            .arg("--cache-type-k")
            .arg("q8_0")
            .arg("--cache-type-v")
            .arg("q8_0")
            .arg("--load-mode")
            .arg("mmap")
            .arg("--lazy-mode")
            .arg("on")
            .arg("--no-warmup")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("启动 llama-server.exe 失败")?;

        // 等待端口就绪（懒加载 + fit 较慢，最多等 60s）
        wait_port(8080, Duration::from_secs(60))?;
        Ok(format!("已启动，PID = {}", child.id()))
    }

    /// 用 venv python 拉起 ComfyUI（后台分离进程）。
    fn start_comfyui(&self) -> Result<String> {
        if !Path::new(&self.comfy_python).exists() {
            anyhow::bail!("找不到 venv python: {}", self.comfy_python);
        }
        let child = hidden_command(&self.comfy_python)
            .current_dir(&self.comfy_cwd)
            .arg("main.py")
            .arg("--listen")
            .arg("127.0.0.1")
            .arg("--port")
            .arg("8188")
            .arg("--enable-cors-header")
            .arg("http://127.0.0.1:8188")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("启动 ComfyUI 失败")?;

        // ComfyUI 首次加载模型较慢，端口就绪给 90s
        wait_port(8188, Duration::from_secs(90))?;
        Ok(format!("已启动，PID = {}", child.id()))
    }

    // ------------------------------------------------------------------ 停止

    /// 停止指定服务：按端口 LISTENING 的 PID 强杀。
    pub fn stop(&self, sid: ServiceId) -> Result<String> {
        let st = self.probe(sid);
        if !st.port_listening {
            return Ok(format!("未在运行（端口 {} 无监听）", sid.port()));
        }
        let pid = st
            .pid
            .ok_or_else(|| anyhow!("端口 {} 在听但取不到 PID", sid.port()))?;
        kill_tree(pid)?;
        // 兜底：等端口释放
        wait_port_gone(sid.port(), Duration::from_secs(15))?;
        Ok(format!("已停止，杀掉 PID {pid}"))
    }

    /// 重启 = 先 stop 再 start。
    pub fn restart(&self, sid: ServiceId) -> Result<String> {
        let _ = self.stop(sid)?;
        std::thread::sleep(Duration::from_secs(2));
        self.start(sid)
    }
}

/// 只要端口仍被监听，就必须视为服务占用资源；HTTP 健康检查失败不能解除显存互斥。
fn occupies_service_port(status: &ServiceStatus) -> bool {
    status.port_listening
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn degraded_service_still_occupies_its_port() {
        let status = ServiceStatus {
            port_listening: true,
            http_ok: false,
            pid: Some(1234),
        };
        assert!(!status.alive());
        assert!(occupies_service_port(&status));
    }

    #[test]
    fn offline_service_does_not_occupy_its_port() {
        assert!(!occupies_service_port(&ServiceStatus::default()));
    }
}

// ---------------------------------------------------------------------- 底层工具

/// 判断某 TCP 端口是否有进程在 LISTEN。
fn is_port_listening(port: u16) -> bool {
    TcpStream::connect_timeout(
        &format!("127.0.0.1:{port}").parse().unwrap(),
        Duration::from_millis(400),
    )
    .is_ok()
}

/// 等待某端口变为可连接（服务就绪）。超时则报错。
fn wait_port(port: u16, timeout: Duration) -> Result<()> {
    let start = std::time::Instant::now();
    while start.elapsed() < timeout {
        if is_port_listening(port) {
            // 端口在听后再给 1s 让 HTTP 接口真正就绪
            std::thread::sleep(Duration::from_millis(1000));
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Err(anyhow!("等待端口 {port} 就绪超时（{:?}）", timeout))
}

/// 等待某端口释放。
fn wait_port_gone(port: u16, timeout: Duration) -> Result<()> {
    let start = std::time::Instant::now();
    while start.elapsed() < timeout {
        if !is_port_listening(port) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Err(anyhow!("端口 {port} 未能在 {:?} 内释放", timeout))
}

/// 发一次阻塞 GET，期望返回指定状态码。
fn http_get_ok(url: &str, expect: u16) -> bool {
    match reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(1200))
        .build()
    {
        Ok(client) => match client.get(url).send() {
            Ok(resp) => resp.status().as_u16() == expect,
            Err(_) => false,
        },
        Err(_) => false,
    }
}

/// 通过 `netstat -ano | findstr :<port>` 取 LISTENING 行的 PID。
fn pid_listening_on_port(port: u16) -> Option<u32> {
    let out = hidden_command("netstat").args(["-ano"]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let line = line.trim();
        if !line.contains("LISTENING") {
            continue;
        }
        // 形如: TCP    127.0.0.1:8188    0.0.0.0:0    LISTENING    12345
        let mut parts = line.split_whitespace();
        let local = parts.nth(1)?; // 本地地址:端口
        let local_port = local.rsplit(':').next()?;
        if local_port.parse::<u16>().ok()? == port {
            let pid = parts.last()?.parse::<u32>().ok()?;
            return Some(pid);
        }
    }
    None
}

/// 强杀进程及其子进程树（/T 连子进程一起杀）。
fn kill_tree(pid: u32) -> Result<()> {
    let status = hidden_command("taskkill")
        .args(["/PID", &pid.to_string(), "/F", "/T"])
        .status()
        .context("调用 taskkill 失败")?;
    if !status.success() {
        anyhow::bail!("taskkill 退出码非 0: {status}");
    }
    Ok(())
}
