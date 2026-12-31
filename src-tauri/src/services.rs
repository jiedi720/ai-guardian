//! 服务定义与启停管理：封装 Qwen4(llama-server :8080) 与 ComfyUI H3(:8188) 的
//! 启动、停止、状态探测逻辑。
//!
//! 关键设计（来自部署日志的经验）：
//!   - 两个服务都吃 ~22-24 GB 显存，**同一时刻只能跑一个**，启动前会做互斥检查。
//!   - Qwen4 的 `run-qwen4.bat` 末尾有 `pause`，不能直接用 ShellExecute 调 bat，
//!     而要直接调 `llama-server.exe` 并自行拼参数（参数已在日志中全部验证过）。
//!   - ComfyUI 的启动流程与 `C:\AI\ComfyUI\launchers\启动 MiniMax H3 (Sage加速).bat`
//!     保持一致：关闭 Kryptex 挖矿进程 → 清理并拉起 h3_auto_free / h3_open_when_ready
//!     辅助脚本 → venv python 启动 main.py（开启 SageAttention）→ 输出写入日志文件；
//!     停服按 8188 端口 LISTENING 的 PID 杀。

use anyhow::{anyhow, Context, Result};
use std::ffi::OsStr;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use crate::models::{
    local_date_from_ms, now_ms, ApiError, ComfyCallLogsDto, ComfyCallRecord, QwenCallLogsDto,
    QwenCallRecord, QwenUsageBucket, QwenUsageTotals,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Windows 下以隐藏控制台方式创建子进程命令：桌面 GUI 调用 netstat / taskkill /
/// llama-server / python 等控制台程序时使用 CREATE_NO_WINDOW，避免弹出黑色控制台窗口。
pub(crate) fn hidden_command(program: impl AsRef<OsStr>) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// 将字符串转为以 0 结尾的 UTF-16 宽字符序列（Win32 API 需要）。
#[cfg(windows)]
fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 调用 Windows ShellExecuteW 以系统默认浏览器打开网址：
/// 等价于在「运行」中打开链接，不启动额外控制台进程，也不会弹出黑窗口。
#[cfg(windows)]
fn open_url_in_browser(url: &str) -> Result<()> {
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut std::ffi::c_void,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show_cmd: i32,
        ) -> *mut std::ffi::c_void;
    }
    const SW_SHOWNORMAL: i32 = 1;
    let op = wide_null("open");
    let file = wide_null(url);
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW 返回值大于 32 表示成功
    if (result as isize) <= 32 {
        anyhow::bail!(
            "打开默认浏览器失败（ShellExecuteW 返回 {}）",
            result as isize
        );
    }
    Ok(())
}

/// 非 Windows 平台的占位实现：本应用仅面向 Windows。
#[cfg(not(windows))]
fn open_url_in_browser(_url: &str) -> Result<()> {
    anyhow::bail!("仅支持在 Windows 上打开默认浏览器")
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
    /// Qwen4 运行日志（含每个 HTTP 请求的调用记录）。
    qwen4_log: String,
    /// Qwen4 提示词目录（llama-server `--log-prompts-dir` 输出，每次请求一个文件）。
    qwen4_prompts_dir: String,
    /// Qwen4 累计 token 统计文件（跨 Qwen4 重启累计，不随日志清空而重置）。
    qwen4_stats_file: String,
    /// 串行化累计统计的读-改-写，避免并发轮询导致重复计数。
    qwen_stats_lock: Mutex<()>,
    /// ComfyUI 启动参数。
    comfy_python: String,
    comfy_pythonw: String,
    comfy_base: String,
    comfy_cwd: String,
    comfy_autofree_script: String,
    comfy_open_script: String,
    comfy_log: String,
    /// ComfyUI 生成记录缓存文件（从 /history 同步，保留最近 200 条）。
    comfy_calls_file: String,
    /// ComfyUI 稳定模式开关：开启后启动参数追加 `--disable-dynamic-vram`。
    comfy_stable_mode: AtomicBool,
    /// ComfyUI 生成视频输出目录（空字符串表示使用默认 `<comfy_cwd>\output`）。
    comfy_output_dir: Mutex<String>,
    /// Qwen4 启动上下文档位（tokens，默认 750K = 768000，下次启动 Qwen4 时生效）。
    qwen_context: Mutex<u32>,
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
            qwen4_log: r"C:\AI\llama.cpp\logs\ai-guardian-qwen4.log".into(),
            qwen4_prompts_dir: r"C:\AI\llama.cpp\logs\ai-guardian-qwen4-prompts".into(),
            qwen4_stats_file: r"C:\AI\llama.cpp\logs\ai-guardian-qwen4-stats.json".into(),
            qwen_stats_lock: Mutex::new(()),
            comfy_python: r"C:\AI\ComfyUI\venv\Scripts\python.exe".into(),
            comfy_pythonw: r"C:\AI\ComfyUI\venv\Scripts\pythonw.exe".into(),
            comfy_base: r"C:\AI\ComfyUI".into(),
            comfy_cwd: r"C:\AI\ComfyUI\ComfyUI".into(),
            comfy_autofree_script: r"C:\AI\ComfyUI\scripts\h3_auto_free.py".into(),
            comfy_open_script: r"C:\AI\ComfyUI\scripts\h3_open_when_ready.py".into(),
            comfy_log: r"C:\AI\ComfyUI\logs\ai-guardian-comfyui.log".into(),
            comfy_calls_file: r"C:\AI\ComfyUI\logs\ai-guardian-comfyui-calls.json".into(),
            comfy_stable_mode: AtomicBool::new(false),
            comfy_output_dir: Mutex::new(String::new()),
            qwen_context: Mutex::new(crate::models::QWEN_CONTEXT_DEFAULT),
        }
    }

    pub fn get(&self, sid: ServiceId) -> ServiceId {
        sid
    }

    /// 设置 ComfyUI 稳定模式：开启后启动 ComfyUI 时追加 `--disable-dynamic-vram`，
    /// 走传统模型加载路径，避开 comfy-aimdo Dynamic VRAM 加载 H3 文本编码器时的偶发原生崩溃。
    pub fn set_comfy_stable_mode(&self, enabled: bool) {
        self.comfy_stable_mode.store(enabled, Ordering::SeqCst);
    }

    /// 当前是否开启 ComfyUI 稳定模式。
    pub fn comfy_stable_mode(&self) -> bool {
        self.comfy_stable_mode.load(Ordering::SeqCst)
    }

    /// 设置 ComfyUI 生成视频输出目录（空字符串表示使用 ComfyUI 默认目录）。
    pub fn set_comfy_output_dir(&self, dir: String) {
        *self.comfy_output_dir.lock().unwrap() = dir.trim().to_string();
    }

    /// 当前配置的 ComfyUI 输出目录（未配置时返回空字符串）。
    pub fn comfy_output_dir(&self) -> String {
        self.comfy_output_dir.lock().unwrap().clone()
    }

    /// 实际生效的 ComfyUI 输出目录：配置了自定义目录则用之，否则为 `<comfy_cwd>\output`。
    pub fn resolved_comfy_output_dir(&self) -> String {
        let configured = self.comfy_output_dir();
        if configured.is_empty() {
            Path::new(&self.comfy_cwd)
                .join("output")
                .to_string_lossy()
                .to_string()
        } else {
            configured
        }
    }

    /// 设置 Qwen4 启动上下文档位（tokens，下次启动 Qwen4 时生效）。
    pub fn set_qwen_context(&self, context: u32) {
        *self.qwen_context.lock().unwrap() = context;
    }

    /// 当前配置的 Qwen4 上下文档位（tokens）。
    pub fn qwen_context(&self) -> u32 {
        *self.qwen_context.lock().unwrap()
    }

    /// Qwen4 上下文启动参数（`-c <tokens>`），供启动 llama-server 与测试使用。
    pub fn qwen_context_args(&self) -> Vec<String> {
        vec!["-c".to_string(), self.qwen_context().to_string()]
    }

    /// Qwen4 视觉投影启动参数：模型目录存在 mmproj 文件时返回 `--mmproj <path>`，否则为空。
    pub fn qwen_mmproj_args(&self) -> Vec<String> {
        qwen_mmproj_args_for(&self.qwen4_model)
    }

    /// 生成 ComfyUI 启动参数（不含 `main.py`）：默认开启 SageAttention，
    /// 稳定模式开启时追加 `--disable-dynamic-vram`，配置了输出目录时追加 `--output-directory`。
    pub fn comfy_launch_args(&self) -> Vec<String> {
        let mut args = vec![
            "--listen".to_string(),
            "127.0.0.1".to_string(),
            "--port".to_string(),
            "8188".to_string(),
            "--use-sage-attention".to_string(),
        ];
        if self.comfy_stable_mode() {
            args.push("--disable-dynamic-vram".to_string());
        }
        let output_dir = self.comfy_output_dir();
        if !output_dir.is_empty() {
            args.push("--output-directory".to_string());
            args.push(output_dir);
        }
        args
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
        if other_st.alive() {
            anyhow::bail!(
                "{} 仍在运行（端口 {} 在线）。两服务共享 24GB 显存，需先停对方。\n可执行: ai-guardian stop {}",
                other.display_name(),
                other.port(),
                match other { ServiceId::Qwen4 => "qwen4", ServiceId::ComfyUI => "comfyui" }
            );
        }

        // 幂等：已在跑就直接返回
        let st = self.probe(sid);
        if st.alive() {
            return Ok(format!(
                "已在运行（PID {:?}, 端口 {} 在线）",
                st.pid,
                sid.port()
            ));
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
        // 准备日志文件（每次启动清空重写）：llama-server 的 stdout/stderr 会记录
        // 每个 HTTP 请求（/v1/chat/completions 等）的状态与耗时，便于排查调用记录。
        if let Some(dir) = Path::new(&self.qwen4_log).parent() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("创建 Qwen4 日志目录失败: {}", dir.display()))?;
        }
        let log = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&self.qwen4_log)
            .with_context(|| format!("打开 Qwen4 日志文件失败: {}", self.qwen4_log))?;
        let log_err = log.try_clone().context("复制 Qwen4 日志句柄失败")?;
        // 清空上一次运行的提示词目录，避免旧提示词与本次日志中的调用记录错配
        let _ = std::fs::remove_dir_all(&self.qwen4_prompts_dir);
        std::fs::create_dir_all(&self.qwen4_prompts_dir)
            .with_context(|| format!("创建 Qwen4 提示词目录失败: {}", self.qwen4_prompts_dir))?;
        let mut cmd = hidden_command(&self.qwen4_exe);
        cmd.current_dir(r"C:\AI\llama.cpp")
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
            // 上下文档位来自设置 qwenContext（默认 750K = 768000 tokens，最大 1M）：
            // 本机 24GB 显存 + 128GB 内存下由 --fit on / --lazy-mode on 自动回落超出显存的部分
            .arg("-c")
            .arg(self.qwen_context().to_string())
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
            // 将每次请求的完整提示词写入独立文件，供「调用记录」页面展示
            .arg("--log-prompts-dir")
            .arg(&self.qwen4_prompts_dir);
        // 模型目录存在视觉投影文件（mmproj*.gguf）时自动加载，使 llama-server 支持图片输入；
        // 不存在时保持纯文本模式（收到图片请求会返回 image input is not supported）
        for arg in self.qwen_mmproj_args() {
            cmd.arg(arg);
        }
        let child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(log_err))
            .spawn()
            .context("启动 llama-server.exe 失败")?;

        // 等待端口就绪（懒加载 + fit 较慢，最多等 60s）
        wait_port(8080, Duration::from_secs(60))?;
        Ok(format!("已启动，PID = {}", child.id()))
    }

    /// 拉起 ComfyUI（与 `launchers\启动 MiniMax H3 (Sage加速).bat` 流程一致）：
    /// 关闭 Kryptex 挖矿进程 → 清理并启动 h3_auto_free / h3_open_when_ready 辅助脚本 →
    /// venv python 运行 `main.py --listen 127.0.0.1 --port 8188 --use-sage-attention`
    /// （稳定模式下追加 `--disable-dynamic-vram`），
    /// 标准输出与错误输出写入 `C:\AI\ComfyUI\logs\ai-guardian-comfyui.log`。
    fn start_comfyui(&self) -> Result<String> {
        if !Path::new(&self.comfy_python).exists() {
            anyhow::bail!("找不到 venv python: {}", self.comfy_python);
        }

        // 1. 关闭可能抢占 GPU 的 Kryptex 挖矿进程（不存在时 taskkill 返回非 0，忽略即可）
        let _ = hidden_command("taskkill")
            .args(["/F", "/IM", "kryptex*.exe"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();

        // 2. 清理残留的辅助进程并重新拉起（显存自动释放 watcher + 就绪后打开浏览器）
        self.restart_comfy_helpers();

        // 3. 准备日志文件（每次启动清空重写，避免无限增长）
        if let Some(dir) = Path::new(&self.comfy_log).parent() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("创建 ComfyUI 日志目录失败: {}", dir.display()))?;
        }
        let log = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&self.comfy_log)
            .with_context(|| format!("打开 ComfyUI 日志文件失败: {}", self.comfy_log))?;
        let log_err = log.try_clone().context("复制 ComfyUI 日志句柄失败")?;
        // 清空上一次运行的生成记录缓存（ComfyUI 每次重启 /history 也会清空）
        let _ = std::fs::remove_file(&self.comfy_calls_file);
        // 清空上一次的生成进度文件，避免展示过期进度
        let _ = std::fs::remove_file(crate::comfy_progress::PROGRESS_FILE);

        // 配置了自定义输出目录时先确保目录存在（启动参数里会带上 --output-directory）
        let output_dir = self.comfy_output_dir();
        if !output_dir.is_empty() {
            std::fs::create_dir_all(&output_dir)
                .with_context(|| format!("创建 ComfyUI 输出目录失败: {output_dir}"))?;
        }

        // 4. 启动 ComfyUI 主进程（默认开启 SageAttention，参数与 Sage 加速启动器一致；
        //    稳定模式下额外追加 --disable-dynamic-vram）
        let stable = self.comfy_stable_mode();
        let child = hidden_command(&self.comfy_python)
            .current_dir(&self.comfy_cwd)
            .env("PYTHONUNBUFFERED", "1")
            .arg("main.py")
            .args(self.comfy_launch_args())
            .stdin(Stdio::null())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(log_err))
            .spawn()
            .context("启动 ComfyUI 失败")?;

        // ComfyUI 首次加载模型较慢，端口就绪给 90s
        wait_port(8188, Duration::from_secs(90))?;
        if stable {
            Ok(format!(
                "已启动（稳定模式：已禁用 Dynamic VRAM），PID = {}",
                child.id()
            ))
        } else {
            Ok(format!("已启动，PID = {}", child.id()))
        }
    }

    /// 重启 ComfyUI 辅助脚本（与 launchers 批处理一致）：
    /// 先结束残留的 h3_auto_free.py / h3_open_when_ready.py 进程，再以隐藏窗口方式拉起。
    fn restart_comfy_helpers(&self) {
        // 结束旧的 watcher / opener（python.exe 或 pythonw.exe）
        let ps = "Get-CimInstance Win32_Process | Where-Object { ($_.Name -eq 'python.exe' -or $_.Name -eq 'pythonw.exe') -and ($_.CommandLine -like '*h3_auto_free.py*' -or $_.CommandLine -like '*h3_open_when_ready.py*') } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }";
        let _ = hidden_command("powershell")
            .args(["-NoProfile", "-Command", ps])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();

        // h3_open_when_ready.py：等待端口就绪后打开默认浏览器访问 ComfyUI 页面
        if Path::new(&self.comfy_open_script).exists() {
            let _ = hidden_command(&self.comfy_python)
                .current_dir(&self.comfy_base)
                .arg(&self.comfy_open_script)
                .arg("120")
                .arg("8188")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }

        // h3_auto_free.py：每次任务完成后调用 /free 释放模型显存（防止二次文本编码卡死）
        let watcher = if Path::new(&self.comfy_pythonw).exists() {
            &self.comfy_pythonw
        } else {
            &self.comfy_python
        };
        if Path::new(&self.comfy_autofree_script).exists() {
            let _ = hidden_command(watcher)
                .current_dir(&self.comfy_base)
                .arg(&self.comfy_autofree_script)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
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

    // ------------------------------------------------------------------ 日志

    /// 指定服务的运行日志文件路径。
    pub fn log_path(&self, sid: ServiceId) -> &str {
        match sid {
            ServiceId::Qwen4 => &self.qwen4_log,
            ServiceId::ComfyUI => &self.comfy_log,
        }
    }

    /// 读取并解析 Qwen4 运行日志中的调用记录（最新在前，最多 200 条），
    /// 按时间窗口把提示词目录中的文件配对到每条记录，并增量累加跨重启的累计 token 统计。
    pub fn qwen_call_logs(&self) -> QwenCallLogsDto {
        let path = &self.qwen4_log;
        let mtime_ms = std::fs::metadata(path)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64);
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let calls = parse_calls(&text);
        // 按日志写入时间反推每条调用的发生时间（与 finalize_calls 的估算方式一致），用于按天/按月汇总
        let anchor_ms = mtime_ms.unwrap_or_else(now_ms);
        let last_elapsed = calls.last().map(|c| c.elapsed).unwrap_or(0.0);
        let call_times: Vec<u64> = calls
            .iter()
            .map(|c| {
                let back_ms = ((last_elapsed - c.elapsed).max(0.0) * 1000.0).round() as u64;
                anchor_ms.saturating_sub(back_ms)
            })
            .collect();
        // 累计统计：加锁后读取统计文件、累加本次日志中新增的调用并写盘，避免并发轮询重复计数
        let (totals, daily, monthly) = {
            let _guard = self.qwen_stats_lock.lock().unwrap();
            let mut store = load_qwen_usage_store(&self.qwen4_stats_file);
            if store.accumulate(&text, &calls, &call_times) {
                save_qwen_usage_store(&self.qwen4_stats_file, &store);
            }
            (
                store.totals(),
                store.daily_buckets(),
                store.monthly_buckets(),
            )
        };
        let records = match mtime_ms {
            Some(anchor) => {
                let prompts = read_prompt_files(&self.qwen4_prompts_dir);
                finalize_calls(calls, anchor, &prompts)
            }
            None => Vec::new(),
        };
        QwenCallLogsDto {
            log_path: path.clone(),
            updated_at_ms: mtime_ms,
            records,
            totals,
            daily,
            monthly,
        }
    }

    /// 读取 Qwen4 提示词目录中指定文件的完整提示词文本。
    /// 仅允许 12 位数字命名的 `.txt` 文件，避免路径穿越；文件不存在或读取失败返回对应错误码。
    pub fn read_qwen_prompt(&self, file: &str) -> Result<String, ApiError> {
        let valid = file.len() == 16
            && file.ends_with(".txt")
            && file[..12].chars().all(|c| c.is_ascii_digit());
        if !valid {
            return Err(ApiError::new(
                "INVALID_PROMPT_FILE",
                format!("非法的提示词文件名: {file}"),
            ));
        }
        let path = Path::new(&self.qwen4_prompts_dir).join(file);
        match std::fs::read(&path) {
            Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Err(ApiError::new(
                "PROMPT_NOT_FOUND",
                format!("提示词文件不存在: {file}"),
            )),
            Err(err) => Err(ApiError::new(
                "READ_FAILED",
                format!("读取提示词文件失败: {err}"),
            )),
        }
    }

    /// 读取 ComfyUI 生成记录：ComfyUI 在线时从 `/history` 拉取最新执行记录，
    /// 与本地缓存文件合并（按 prompt_id 去重、按时间倒序、最多 200 条）并写回缓存；
    /// ComfyUI 未运行时直接返回缓存中的记录。
    pub fn comfy_call_logs(&self) -> ComfyCallLogsDto {
        let cached = load_comfy_calls(&self.comfy_calls_file);
        let fetched = http_get_text("http://127.0.0.1:8188/history?max_items=200", 2500)
            .map(|body| parse_comfy_history(&body));
        let running = fetched.is_some();
        let records = match fetched {
            Some(fresh) => {
                // 新记录在前，追加缓存中未出现的旧记录，去重后截断到 200 条
                let fresh_ids: std::collections::HashSet<String> =
                    fresh.iter().map(|r| r.id.clone()).collect();
                let cached_ids: std::collections::HashSet<String> =
                    cached.iter().map(|r| r.id.clone()).collect();
                let has_new = fresh_ids.iter().any(|id| !cached_ids.contains(id));
                let cached_len = cached.len();
                let mut merged = fresh;
                merged.extend(cached.into_iter().filter(|r| !fresh_ids.contains(&r.id)));
                merged.sort_by(|a, b| b.at_ms.cmp(&a.at_ms));
                merged.truncate(200);
                // 仅在有变化时写盘（出现新记录或缓存条数变化）
                if has_new || cached_len != merged.len() {
                    save_comfy_calls(&self.comfy_calls_file, &merged);
                }
                merged
            }
            None => cached,
        };
        let updated_at_ms = std::fs::metadata(&self.comfy_calls_file)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64);
        ComfyCallLogsDto {
            log_path: self.comfy_calls_file.clone(),
            updated_at_ms,
            running,
            records,
        }
    }

    /// 在资源管理器中定位并选中指定服务的日志文件；文件尚未生成时打开其所在目录。
    pub fn open_log(&self, sid: ServiceId) -> Result<String> {
        let path = self.log_path(sid);
        if Path::new(path).exists() {
            hidden_command("explorer")
                .arg(format!("/select,{path}"))
                .spawn()
                .context("打开资源管理器失败")?;
        } else if let Some(dir) = Path::new(path).parent() {
            let _ = std::fs::create_dir_all(dir);
            hidden_command("explorer")
                .arg(dir)
                .spawn()
                .context("打开资源管理器失败")?;
        }
        Ok(path.to_string())
    }

    /// 在系统默认浏览器中打开 ComfyUI 网页（http://127.0.0.1:8188）。
    /// ComfyUI 未运行（8188 未监听）时返回错误，避免打开一个无法访问的页面。
    pub fn open_comfyui_page(&self) -> Result<String> {
        const URL: &str = "http://127.0.0.1:8188";
        if !is_port_listening(8188) {
            anyhow::bail!("ComfyUI 未运行，请先启动服务");
        }
        open_url_in_browser(URL)?;
        Ok(URL.to_string())
    }

    /// 在资源管理器中打开 ComfyUI 生成视频的输出目录（不存在时自动创建）。
    pub fn open_comfy_output(&self) -> Result<String> {
        let dir = self.resolved_comfy_output_dir();
        std::fs::create_dir_all(&dir).with_context(|| format!("创建输出目录失败: {dir}"))?;
        hidden_command("explorer")
            .arg(&dir)
            .spawn()
            .context("打开资源管理器失败")?;
        Ok(dir)
    }
}

// ---------------------------------------------------------------------- 底层工具

/// 判断某 TCP 端口是否有进程在 LISTEN。
/// 在模型文件所在目录中查找多模态视觉投影文件（文件名以 `mmproj` 开头、扩展名为 `.gguf`，忽略大小写）。
/// 找到时返回按文件名排序的第一个完整路径（如 `mmproj-Qwen4-35B-A3B-F16.gguf`），找不到返回 None。
pub fn find_qwen_mmproj(model_path: &str) -> Option<String> {
    let dir = Path::new(model_path).parent()?;
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            let name_ok = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.to_ascii_lowercase().starts_with("mmproj"))
                .unwrap_or(false);
            let ext_ok = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("gguf"))
                .unwrap_or(false);
            name_ok && ext_ok && path.is_file()
        })
        .collect();
    found.sort();
    found
        .into_iter()
        .next()
        .map(|p| p.to_string_lossy().to_string())
}

/// 构造指定模型路径对应的 Qwen4 视觉投影启动参数：存在 mmproj 时返回 `--mmproj <path>`，否则返回空。
pub fn qwen_mmproj_args_for(model_path: &str) -> Vec<String> {
    match find_qwen_mmproj(model_path) {
        Some(path) => vec!["--mmproj".to_string(), path],
        None => Vec::new(),
    }
}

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

/// 解析 llama-server 日志行首的时间前缀（格式 `分.秒.毫秒.微秒`，如 `0.31.843.409`），
/// 返回自进程启动以来的秒数。
fn parse_log_elapsed(line: &str) -> Option<f64> {
    let token = line.split_whitespace().next()?;
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() < 3 {
        return None;
    }
    let minutes: f64 = parts[0].parse().ok()?;
    let seconds: f64 = parts[1].parse().ok()?;
    let millis: f64 = parts[2].parse().ok()?;
    Some(minutes * 60.0 + seconds + millis / 1000.0)
}

/// 解析 `... = 530.12 ms / 27 tokens (19.63 ms per token, 50.93 tokens per second)` 这类指标段，
/// 返回 (毫秒, token 数, 每秒 token 数)。无速度信息时第三项为 None。
fn parse_timing_segment(seg: &str) -> Option<(f64, u64, Option<f64>)> {
    let after_eq = seg.split('=').nth(1)?.trim();
    let ms_idx = after_eq.find(" ms")?;
    let ms: f64 = after_eq[..ms_idx].trim().parse().ok()?;
    // token 数位于 " ms /" 与 " tokens" 之间
    let rest = after_eq[ms_idx..].trim_start_matches(" ms").trim_start();
    let rest = rest.strip_prefix('/')?.trim_start();
    let tok_idx = rest.find(" tokens")?;
    let tokens: u64 = rest[..tok_idx].trim().parse().ok()?;
    // 速度位于 "tokens per second" 之前最近的数字
    let tps = rest.find("tokens per second").and_then(|i| {
        rest[..i]
            .split_whitespace()
            .last()
            .and_then(|n| n.parse::<f64>().ok())
    });
    Some((ms, tokens, tps))
}

/// 解析出的单次调用（`elapsed` 为日志时间前缀换算出的自进程启动秒数，用于与提示词文件配对）。
struct ParsedCall {
    elapsed: f64,
    record: QwenCallRecord,
}

/// 提示词在调用记录中保留的最大字符数（超出截断；完整内容仍在提示词目录中）。
const PROMPT_MAX_CHARS: usize = 1200;

/// 读取 llama-server 提示词目录：文件名为 12 位补零的「启动以来毫秒数」，内容为完整提示词文本。
/// 返回按毫秒升序排列的 (毫秒, 文本) 列表；目录不存在或文件读取失败时跳过。
fn read_prompt_files(dir: &str) -> Vec<(u64, String)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("txt") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(ms) = stem.parse::<u64>() else {
            continue;
        };
        if let Ok(bytes) = std::fs::read(&path) {
            out.push((ms, String::from_utf8_lossy(&bytes).into_owned()));
        }
    }
    out.sort_by_key(|(ms, _)| *ms);
    out
}

/// 解析日志中的 `slot print_timing` 三行，聚合为按时间升序的调用列表。
fn parse_calls(text: &str) -> Vec<ParsedCall> {
    struct Pending {
        elapsed: f64,
        prompt_tokens: u64,
        prompt_ms: f64,
        prompt_tps: Option<f64>,
        eval_tokens: u64,
        eval_ms: f64,
        eval_tps: Option<f64>,
    }
    let mut pending: Option<Pending> = None;
    let mut items: Vec<ParsedCall> = Vec::new();

    for line in text.lines() {
        let Some(pos) = line.find("slot print_timing:") else {
            continue;
        };
        let Some(elapsed) = parse_log_elapsed(line) else {
            continue;
        };
        let tail = &line[pos + "slot print_timing:".len()..];
        let seg = tail.rsplit('|').next().unwrap_or("").trim();
        if seg.starts_with("prompt eval time") {
            if let Some((ms, tokens, tps)) = parse_timing_segment(seg) {
                pending = Some(Pending {
                    elapsed,
                    prompt_tokens: tokens,
                    prompt_ms: ms,
                    prompt_tps: tps,
                    eval_tokens: 0,
                    eval_ms: 0.0,
                    eval_tps: None,
                });
            }
        } else if seg.starts_with("eval time") {
            if let (Some(p), Some((ms, tokens, tps))) =
                (pending.as_mut(), parse_timing_segment(seg))
            {
                p.eval_tokens = tokens;
                p.eval_ms = ms;
                p.eval_tps = tps;
            }
        } else if seg.starts_with("total time") {
            if let (Some(p), Some((ms, tokens, _))) = (pending.take(), parse_timing_segment(seg)) {
                items.push(ParsedCall {
                    elapsed: p.elapsed,
                    record: QwenCallRecord {
                        at_ms: None,
                        prompt_tokens: p.prompt_tokens,
                        prompt_ms: p.prompt_ms,
                        prompt_tps: p.prompt_tps,
                        eval_tokens: p.eval_tokens,
                        eval_ms: p.eval_ms,
                        eval_tps: p.eval_tps,
                        total_tokens: tokens,
                        total_ms: ms,
                        prompt: None,
                        prompt_truncated: false,
                        prompt_file: None,
                    },
                });
            }
        }
    }
    items
}

/// 把解析出的调用整理为对外记录：反推墙上时间、按耗时窗口配对提示词文件、
/// 截断超长提示词，并返回最新在前的最多 200 条。
fn finalize_calls(
    mut calls: Vec<ParsedCall>,
    anchor_ms: u64,
    prompts: &[(u64, String)],
) -> Vec<QwenCallRecord> {
    // 用最后一条记录相对锚点（日志文件写入时间）反推每条记录的墙上时间
    let last_elapsed = calls.last().map(|c| c.elapsed).unwrap_or(0.0);
    for c in calls.iter_mut() {
        let back_ms = ((last_elapsed - c.elapsed).max(0.0) * 1000.0).round() as u64;
        c.record.at_ms = Some(anchor_ms.saturating_sub(back_ms));
    }

    // 提示词文件在任务启动时写入，其文件名毫秒数落在
    // [任务结束 - 总耗时 - 容差, 任务结束 + 容差] 窗口内，取窗口中最晚的未使用文件
    let mut sorted: Vec<&(u64, String)> = prompts.iter().collect();
    sorted.sort_by_key(|(ms, _)| *ms);
    let mut used = vec![false; sorted.len()];
    for c in calls.iter_mut() {
        let end_ms = (c.elapsed * 1000.0).round() as u64;
        let total_ms = c.record.total_ms.max(0.0).round() as u64;
        let start_ms = end_ms.saturating_sub(total_ms + 300);
        let mut best: Option<usize> = None;
        for (i, (ms, _)) in sorted.iter().enumerate() {
            if used[i] {
                continue;
            }
            if *ms + 100 < start_ms {
                continue;
            }
            if *ms > end_ms + 100 {
                break;
            }
            best = Some(i);
        }
        if let Some(i) = best {
            used[i] = true;
            let text = &sorted[i].1;
            let truncated = text.chars().count() > PROMPT_MAX_CHARS;
            let kept: String = if truncated {
                text.chars().take(PROMPT_MAX_CHARS).collect()
            } else {
                text.clone()
            };
            c.record.prompt = Some(kept);
            c.record.prompt_truncated = truncated;
            // 记录对应的提示词文件名（llama-server 以 12 位补零的毫秒数命名），供按需读取完整内容
            c.record.prompt_file = Some(format!("{:012}.txt", sorted[i].0));
        }
    }

    calls
        .into_iter()
        .rev()
        .take(200)
        .map(|c| c.record)
        .collect()
}

/// 解析 Qwen4 运行日志中的调用记录：每个请求对应 `slot print_timing` 的
/// prompt eval / eval / total 三行，聚合为一条记录（不含提示词内容）。
/// `anchor_ms` 为日志文件最后写入时间，用于反推每条记录的大致发生时间；返回最新在前。
pub fn parse_qwen_call_records(text: &str, anchor_ms: u64) -> Vec<QwenCallRecord> {
    finalize_calls(parse_calls(text), anchor_ms, &[])
}

/// 解析调用记录并按耗时窗口配对提示词文件，返回最新在前（最多 200 条）的完整记录。
pub fn build_qwen_call_records(
    text: &str,
    anchor_ms: u64,
    prompts: &[(u64, String)],
) -> Vec<QwenCallRecord> {
    finalize_calls(parse_calls(text), anchor_ms, prompts)
}

// ---------------------------------------------------------------------- Qwen4 累计 token 统计

/// Qwen4 累计 token 统计的持久化内容（保存在日志目录旁的 JSON 文件中）。
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
struct QwenUsageStore {
    /// 累计完成的请求数
    requests: u64,
    /// 累计提示词（prefill）token 数
    prompt_tokens: u64,
    /// 累计生成 token 数
    generated_tokens: u64,
    /// 累计总 token 数（提示词 + 生成）
    total_tokens: u64,
    /// 按本地日期（YYYY-MM-DD）汇总的每日用量
    #[serde(default)]
    daily: BTreeMap<String, QwenUsageTotals>,
    /// 当前日志批次的指纹（日志首行），用于识别 llama-server 重启后重写的新日志
    #[serde(default)]
    run_marker: String,
    /// 当前日志中已计入累计统计的调用条数
    #[serde(default)]
    run_counted: usize,
}

impl QwenUsageStore {
    /// 把当前日志中的调用增量累加到累计统计与每日用量：同一批次只累加新增条数；
    /// 日志首行变化或条数回退（llama-server 重启后日志被清空重写）时从头开始计。
    /// `times` 为与 `calls` 一一对应的调用发生时间（Unix 毫秒），用于归入本地日期桶。
    /// 返回统计是否发生变化（用于决定是否写盘）。
    fn accumulate(&mut self, text: &str, calls: &[ParsedCall], times: &[u64]) -> bool {
        let marker = qwen_log_run_marker(text);
        if marker.is_empty() {
            return false;
        }
        let total = calls.len();
        if self.run_marker != marker || total < self.run_counted {
            self.run_marker = marker;
            self.run_counted = 0;
        }
        let mut changed = false;
        // 旧版统计文件没有每日数据：用当前批次已计数的调用补齐每日桶（不改动累计总数）
        if self.daily.is_empty() && self.run_counted > 0 && total >= self.run_counted {
            for (i, call) in calls[..self.run_counted].iter().enumerate() {
                let at = times.get(i).copied().unwrap_or_else(now_ms);
                self.add_daily_bucket(at, &call.record);
            }
            changed = true;
        }
        if total > self.run_counted {
            for (i, call) in calls[self.run_counted..].iter().enumerate() {
                let idx = self.run_counted + i;
                let at = times.get(idx).copied().unwrap_or_else(now_ms);
                self.requests += 1;
                self.prompt_tokens += call.record.prompt_tokens;
                self.generated_tokens += call.record.eval_tokens;
                self.total_tokens += call.record.total_tokens;
                self.add_daily_bucket(at, &call.record);
            }
            self.run_counted = total;
            changed = true;
        }
        changed
    }

    /// 把单次调用按其发生时间（本地日期）累加到每日用量桶。
    fn add_daily_bucket(&mut self, at_ms: u64, record: &QwenCallRecord) {
        let date = local_date_from_ms(at_ms);
        let bucket = self.daily.entry(date).or_default();
        bucket.requests += 1;
        bucket.prompt_tokens += record.prompt_tokens;
        bucket.generated_tokens += record.eval_tokens;
        bucket.total_tokens += record.total_tokens;
    }

    /// 转换为对外返回的累计统计 DTO。
    fn totals(&self) -> QwenUsageTotals {
        QwenUsageTotals {
            requests: self.requests,
            prompt_tokens: self.prompt_tokens,
            generated_tokens: self.generated_tokens,
            total_tokens: self.total_tokens,
        }
    }

    /// 每日用量列表（按日期升序）。
    fn daily_buckets(&self) -> Vec<QwenUsageBucket> {
        self.daily
            .iter()
            .map(|(period, t)| QwenUsageBucket {
                period: period.clone(),
                requests: t.requests,
                prompt_tokens: t.prompt_tokens,
                generated_tokens: t.generated_tokens,
                total_tokens: t.total_tokens,
            })
            .collect()
    }

    /// 由每日用量聚合出的每月用量列表（按月份升序）。
    fn monthly_buckets(&self) -> Vec<QwenUsageBucket> {
        let mut months: BTreeMap<String, QwenUsageTotals> = BTreeMap::new();
        for (date, t) in &self.daily {
            let month: String = date.chars().take(7).collect();
            let bucket = months.entry(month).or_default();
            bucket.requests += t.requests;
            bucket.prompt_tokens += t.prompt_tokens;
            bucket.generated_tokens += t.generated_tokens;
            bucket.total_tokens += t.total_tokens;
        }
        months
            .into_iter()
            .map(|(period, t)| QwenUsageBucket {
                period,
                requests: t.requests,
                prompt_tokens: t.prompt_tokens,
                generated_tokens: t.generated_tokens,
                total_tokens: t.total_tokens,
            })
            .collect()
    }
}

/// 读取 Qwen4 累计统计文件（不存在或格式非法时返回空统计）。
fn load_qwen_usage_store(path: &str) -> QwenUsageStore {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<QwenUsageStore>(&text).ok())
        .unwrap_or_default()
}

/// 保存 Qwen4 累计统计文件（自动创建目录；失败时忽略，不影响调用记录展示）。
fn save_qwen_usage_store(path: &str, store: &QwenUsageStore) {
    if let Some(dir) = Path::new(path).parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(store) {
        let _ = std::fs::write(path, text);
    }
}

/// 取日志首行作为“运行批次指纹”：llama-server 每次启动都会清空重写日志，
/// 首行内容（含启动时间戳）变化即判定为新一次运行；日志为空时返回空字符串。
fn qwen_log_run_marker(text: &str) -> String {
    text.lines()
        .find(|line| !line.trim().is_empty())
        .map(|line| line.chars().take(120).collect())
        .unwrap_or_default()
}

/// 根据 Qwen4 运行日志增量更新持久化累计 token 统计并返回最新累计值（按当前时间估算调用发生时间）。
/// 与 `qwen_call_logs` 内部使用同一套累加规则；供独立调用与测试使用。
pub fn update_qwen_usage_stats(stats_path: &str, text: &str) -> QwenUsageTotals {
    update_qwen_usage_stats_at(stats_path, text, now_ms())
}

/// 按指定锚点时间（Unix 毫秒，通常取日志文件最后写入时间）增量更新累计 token 统计。
pub fn update_qwen_usage_stats_at(stats_path: &str, text: &str, anchor_ms: u64) -> QwenUsageTotals {
    let mut store = load_qwen_usage_store(stats_path);
    let calls = parse_calls(text);
    let last_elapsed = calls.last().map(|c| c.elapsed).unwrap_or(0.0);
    let times: Vec<u64> = calls
        .iter()
        .map(|c| {
            let back_ms = ((last_elapsed - c.elapsed).max(0.0) * 1000.0).round() as u64;
            anchor_ms.saturating_sub(back_ms)
        })
        .collect();
    if store.accumulate(text, &calls, &times) {
        save_qwen_usage_store(stats_path, &store);
    }
    store.totals()
}

/// 读取统计文件并返回 (每日用量, 每月用量)，均按时间升序；文件不存在时返回空列表。
pub fn load_qwen_usage_buckets(stats_path: &str) -> (Vec<QwenUsageBucket>, Vec<QwenUsageBucket>) {
    let store = load_qwen_usage_store(stats_path);
    (store.daily_buckets(), store.monthly_buckets())
}

// ---------------------------------------------------------------------- ComfyUI 生成记录

/// 发送一次阻塞 GET 请求，2xx 时返回响应文本，否则返回 None（连接失败 / 超时 / 非 2xx）。
fn http_get_text(url: &str, timeout_ms: u64) -> Option<String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(timeout_ms))
        .build()
        .ok()?;
    let resp = client.get(url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.text().ok()
}

/// 读取本地缓存的 ComfyUI 生成记录（文件不存在或格式非法时返回空列表）。
fn load_comfy_calls(path: &str) -> Vec<ComfyCallRecord> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<ComfyCallRecord>>(&text).unwrap_or_default()
}

/// 把 ComfyUI 生成记录写入本地缓存文件（自动创建目录；失败时忽略）。
fn save_comfy_calls(path: &str, records: &[ComfyCallRecord]) {
    if let Some(dir) = Path::new(path).parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(records) {
        let _ = std::fs::write(path, text);
    }
}

/// 按字符数截断文本，超出部分以省略号结尾。
fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max).collect();
        out.push('…');
        out
    }
}

/// 解析 ComfyUI `/history` 返回的 JSON：每个 prompt 对应一次工作流执行，
/// 提取状态、开始时间、耗时、输出数量、节点列表、文本提示词与错误信息；返回最新在前。
pub fn parse_comfy_history(json: &str) -> Vec<ComfyCallRecord> {
    let Ok(root) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let Some(map) = root.as_object() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (prompt_id, item) in map {
        let mut at_ms: Option<u64> = None;
        let mut end_ms: Option<u64> = None;
        let mut status = "unknown".to_string();
        let mut error: Option<String> = None;

        // 状态消息：execution_start / execution_success / execution_error / execution_interrupted
        if let Some(messages) = item
            .get("status")
            .and_then(|s| s.get("messages"))
            .and_then(|m| m.as_array())
        {
            for msg in messages {
                let Some(pair) = msg.as_array() else { continue };
                let Some(event) = pair.first().and_then(|e| e.as_str()) else {
                    continue;
                };
                let Some(data) = pair.get(1) else { continue };
                let ts = data.get("timestamp").and_then(|t| t.as_u64());
                match event {
                    "execution_start" => at_ms = ts.or(at_ms),
                    "execution_success" => {
                        end_ms = ts.or(end_ms);
                        status = "success".into();
                    }
                    "execution_interrupted" => {
                        end_ms = ts.or(end_ms);
                        status = "interrupted".into();
                    }
                    "execution_error" => {
                        end_ms = ts.or(end_ms);
                        status = "error".into();
                        let node_type = data
                            .get("node_type")
                            .and_then(|v| v.as_str())
                            .unwrap_or("unknown");
                        let msg = data
                            .get("exception_message")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .trim();
                        let text = if msg.is_empty() {
                            node_type.to_string()
                        } else {
                            format!("{node_type}: {msg}")
                        };
                        error = Some(truncate_chars(&text, 300));
                    }
                    _ => {}
                }
            }
        }
        // 消息里没有终态时回退到 status_str
        if status == "unknown" {
            if let Some(s) = item
                .get("status")
                .and_then(|s| s.get("status_str"))
                .and_then(|s| s.as_str())
            {
                status = match s {
                    "success" => "success",
                    "error" => "error",
                    _ => "unknown",
                }
                .to_string();
            }
        }

        // prompt 元组：[number, prompt_id, graph, extra_data, outputs_to_execute]
        let tuple = item.get("prompt").and_then(|p| p.as_array());
        let create_time = tuple
            .and_then(|t| t.get(3))
            .and_then(|extra| extra.get("create_time"))
            .and_then(|c| c.as_u64());
        let graph = tuple.and_then(|t| t.get(2)).and_then(|g| g.as_object());

        // 节点列表与文本提示词：按节点编号排序（数字优先）
        let mut nodes: Vec<String> = Vec::new();
        let mut segments: Vec<String> = Vec::new();
        let mut node_count: u64 = 0;
        if let Some(graph) = graph {
            let mut entries: Vec<(&String, &serde_json::Value)> = graph.iter().collect();
            entries.sort_by(
                |a, b| match (a.0.parse::<u64>().ok(), b.0.parse::<u64>().ok()) {
                    (Some(x), Some(y)) => x.cmp(&y),
                    _ => a.0.cmp(b.0),
                },
            );
            node_count = entries.len() as u64;
            for (_id, node) in entries {
                let class_type = node
                    .get("class_type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Unknown");
                let title = node
                    .get("_meta")
                    .and_then(|m| m.get("title"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty());
                let display = match title {
                    Some(t) if t != class_type => format!("{t} ({class_type})"),
                    _ => class_type.to_string(),
                };
                if nodes.len() < 60 {
                    nodes.push(display.clone());
                }
                // 提取常见文本输入（text / prompt / positive / negative / caption / string / value）
                if let Some(inputs) = node.get("inputs").and_then(|i| i.as_object()) {
                    for (key, value) in inputs {
                        let is_text_key = matches!(
                            key.as_str(),
                            "text"
                                | "prompt"
                                | "positive"
                                | "negative"
                                | "caption"
                                | "string"
                                | "value"
                        );
                        if !is_text_key {
                            continue;
                        }
                        let Some(s) = value.as_str() else { continue };
                        let s = s.trim();
                        if s.is_empty() {
                            continue;
                        }
                        segments.push(format!("[{display}]\n{s}"));
                    }
                }
            }
        }
        // 提示词过长时截断（与 Qwen 调用记录一致的上限）
        let (prompt, prompt_truncated) = if segments.is_empty() {
            (None, false)
        } else {
            let full = segments.join("\n\n");
            let truncated = full.chars().count() > PROMPT_MAX_CHARS;
            let kept: String = if truncated {
                full.chars().take(PROMPT_MAX_CHARS).collect()
            } else {
                full
            };
            (Some(kept), truncated)
        };

        // 输出条目数量：统计 outputs 各节点下数组字段的元素个数（忽略 animated 标记）
        let mut outputs_count: u64 = 0;
        if let Some(outputs) = item.get("outputs").and_then(|o| o.as_object()) {
            for (_node_id, node_out) in outputs {
                let Some(obj) = node_out.as_object() else {
                    continue;
                };
                for (k, v) in obj {
                    if k == "animated" {
                        continue;
                    }
                    if let Some(arr) = v.as_array() {
                        outputs_count += arr.len() as u64;
                    }
                }
            }
        }

        out.push(ComfyCallRecord {
            id: prompt_id.clone(),
            at_ms: at_ms.or(create_time),
            duration_ms: match (at_ms, end_ms) {
                (Some(s), Some(e)) if e >= s => Some(e - s),
                _ => None,
            },
            status,
            outputs_count,
            node_count,
            nodes,
            prompt,
            prompt_truncated,
            error,
        });
    }
    out.sort_by(|a, b| b.at_ms.cmp(&a.at_ms));
    out
}
