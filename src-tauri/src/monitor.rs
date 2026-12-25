//! 监控采样：调用 nvidia-smi 取显存 / 利用率 / 温度，产出 GPU 快照。
//! 采样实现沿用原 TUI 版本，未修改查询字段与解析逻辑。

use std::ffi::OsStr;
use std::process::Command;

/// Windows 下以隐藏控制台方式创建子进程命令：GUI 应用调用 nvidia-smi 等控制台程序时
/// 使用 CREATE_NO_WINDOW，避免每次采样闪现黑色控制台窗口。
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

/// GPU 上的一个进程（来自 nvidia-smi --query-compute-apps）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpuProcess {
    pub pid: u32,
    /// 可执行文件名（去掉目录，如 python.exe / llama-server.exe）
    pub name: String,
    /// 占用显存 MB（WDDM 驱动常返回 [N/A]，此时为 None）
    pub used_mb: Option<u64>,
}

/// 一次 GPU 采样结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpuSnapshot {
    pub mem_used_mb: u64,
    pub mem_total_mb: u64,
    pub util_gpu_pct: u32,
    pub temp_c: u32,
    /// 当前占用 GPU 的进程列表（用于判断哪个模型 / 服务在占用显存）
    pub processes: Vec<GpuProcess>,
}

impl GpuSnapshot {
    /// 显存占用百分比（总量为 0 时返回 0）。
    pub fn mem_used_pct(&self) -> u8 {
        if self.mem_total_mb == 0 {
            0
        } else {
            ((self.mem_used_mb as f64 / self.mem_total_mb as f64) * 100.0).round() as u8
        }
    }

    /// 剩余显存 MB。
    pub fn mem_free_mb(&self) -> u64 {
        self.mem_total_mb.saturating_sub(self.mem_used_mb)
    }
}

/// 解析 nvidia-smi 数值字段：部分驱动版本会返回小数（如温度 32.22），
/// 统一按浮点解析后再取整，避免整型解析失败被误置为 0。
fn parse_metric(text: &str) -> f64 {
    text.trim().parse::<f64>().unwrap_or(0.0)
}

/// 取可执行文件名（去掉路径，仅保留最后一段），并去除首尾空白与引号。
fn normalize_process_name(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(trimmed)
        .to_string()
}

/// 解析 `nvidia-smi --query-compute-apps=pid,process_name,used_memory` 的 CSV 输出。
/// 每行形如 `1234, C:\path\python.exe, [N/A]` 或 `1234, python.exe, 512`；
/// 进程名可能带路径与空格、显存可能为 [N/A]，无法解析的行直接跳过。
pub fn parse_compute_apps(text: &str) -> Vec<GpuProcess> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((pid_part, rest)) = line.split_once(',') else {
            continue;
        };
        let Some((name_part, mem_part)) = rest.rsplit_once(',') else {
            continue;
        };
        let Ok(pid) = pid_part.trim().parse::<u32>() else {
            continue;
        };
        let name = normalize_process_name(name_part);
        if name.is_empty() {
            continue;
        }
        let used_mb = mem_part
            .trim()
            .parse::<f64>()
            .ok()
            .map(|v| v.round() as u64);
        out.push(GpuProcess { pid, name, used_mb });
    }
    out
}

/// 查询当前占用 GPU 的进程列表；查询失败返回空列表，不影响主采样结果。
fn query_compute_apps() -> Vec<GpuProcess> {
    let args = [
        "--query-compute-apps=pid,process_name,used_memory",
        "--format=csv,noheader,nounits",
    ];
    match hidden_command("nvidia-smi").args(args).output() {
        Ok(o) => parse_compute_apps(&String::from_utf8_lossy(&o.stdout)),
        Err(_) => Vec::new(),
    }
}

/// 采样一次 GPU 状态（走 nvidia-smi，输出 CSV noheader）。
pub fn sample_gpu() -> GpuSnapshot {
    let args = [
        "--query-gpu=memory.used,memory.total,utilization.gpu,temperature.gpu",
        "--format=csv,noheader,nounits",
    ];
    let out = hidden_command("nvidia-smi").args(args).output();
    let mut snap = GpuSnapshot::default();
    if let Ok(o) = out {
        let text = String::from_utf8_lossy(&o.stdout);
        if let Some(line) = text.lines().next() {
            let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
            if parts.len() == 4 {
                snap.mem_used_mb = parse_metric(parts[0]).round() as u64;
                snap.mem_total_mb = parse_metric(parts[1]).round() as u64;
                snap.util_gpu_pct = parse_metric(parts[2]).round() as u32;
                snap.temp_c = parse_metric(parts[3]).round() as u32;
            }
        }
    }
    snap.processes = query_compute_apps();
    snap
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 显存百分比与剩余显存计算正确。
    #[test]
    fn gpu_snapshot_math() {
        let s = GpuSnapshot {
            mem_used_mb: 2400,
            mem_total_mb: 24000,
            util_gpu_pct: 12,
            temp_c: 33,
            processes: vec![],
        };
        assert_eq!(s.mem_used_pct(), 10);
        assert_eq!(s.mem_free_mb(), 21600);
        assert_eq!(GpuSnapshot::default().mem_used_pct(), 0);
    }

    /// 兼容 nvidia-smi 返回小数（如温度 32.22）与整数两种格式。
    #[test]
    fn parses_fractional_and_integer_metrics() {
        assert_eq!(parse_metric("32.22").round() as u32, 32);
        assert_eq!(parse_metric("31").round() as u32, 31);
        assert_eq!(parse_metric(" 540 ").round() as u64, 540);
        assert_eq!(parse_metric("[N/A]"), 0.0);
    }

    /// 解析 compute-apps 输出：带路径的进程名、N/A 显存、数值显存与非法行均正确处理。
    #[test]
    fn parses_compute_apps_csv() {
        let text = "21336, C:\\AI\\ComfyUI\\venv\\Scripts\\python.exe, [N/A]\n\
                    21468, llama-server.exe, 18240\n\
                    4242, \"C:\\Program Files\\Brave\\brave.exe\", 512.4\n\
                    999, \"C:\\Windows\\explorer.exe\"\n\
                    garbage line\n";
        let procs = parse_compute_apps(text);
        assert_eq!(procs.len(), 3);
        assert_eq!(procs[0].pid, 21336);
        assert_eq!(procs[0].name, "python.exe");
        assert_eq!(procs[0].used_mb, None);
        assert_eq!(procs[1].name, "llama-server.exe");
        assert_eq!(procs[1].used_mb, Some(18240));
        assert_eq!(procs[2].pid, 4242);
        assert_eq!(procs[2].name, "brave.exe");
        assert_eq!(procs[2].used_mb, Some(512));
        assert!(parse_compute_apps("").is_empty());
    }
}
