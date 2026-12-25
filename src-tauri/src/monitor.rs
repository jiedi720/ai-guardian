//! 监控采样：调用 nvidia-smi 读取 GPU 型号、显存、利用率和温度。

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

/// 一次 GPU 采样结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpuSnapshot {
    pub model: String,
    pub mem_used_mb: u64,
    pub mem_total_mb: u64,
    pub util_gpu_pct: u32,
    pub temp_c: u32,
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

/// 解析 nvidia-smi 的单行 CSV。缺字段、N/A 或显存总量为 0 时视为无效采样。
fn parse_gpu_line(line: &str) -> Option<GpuSnapshot> {
    let parts: Vec<&str> = line.split(',').map(str::trim).collect();
    if parts.len() != 5 || parts[0].is_empty() {
        return None;
    }
    let used = parts[1].parse::<f64>().ok()?;
    let total = parts[2].parse::<f64>().ok()?;
    let util = parts[3].parse::<f64>().ok()?;
    let temp = parts[4].parse::<f64>().ok()?;
    if !used.is_finite() || !total.is_finite() || !util.is_finite() || !temp.is_finite()
        || total <= 0.0 || used < 0.0 || util < 0.0 || temp < 0.0
    {
        return None;
    }
    Some(GpuSnapshot {
        model: parts[0].to_string(),
        mem_used_mb: used.round() as u64,
        mem_total_mb: total.round() as u64,
        util_gpu_pct: util.round() as u32,
        temp_c: temp.round() as u32,
    })
}

/// 采样一次 GPU 状态。命令失败或输出无效时返回默认快照，由状态机标记 ERROR / STALE。
pub fn sample_gpu() -> GpuSnapshot {
    let args = [
        "--query-gpu=name,memory.used,memory.total,utilization.gpu,temperature.gpu",
        "--format=csv,noheader,nounits",
    ];
    match hidden_command("nvidia-smi").args(args).output() {
        Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout)
            .lines()
            .next()
            .and_then(parse_gpu_line)
            .unwrap_or_default(),
        _ => GpuSnapshot::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 显存百分比与剩余显存计算正确。
    #[test]
    fn gpu_snapshot_math() {
        let s = GpuSnapshot {
            model: "NVIDIA GeForce RTX 4090".to_string(),
            mem_used_mb: 2400,
            mem_total_mb: 24000,
            util_gpu_pct: 12,
            temp_c: 33,
        };
        assert_eq!(s.mem_used_pct(), 10);
        assert_eq!(s.mem_free_mb(), 21600);
        assert_eq!(GpuSnapshot::default().mem_used_pct(), 0);
    }

    /// 解析 GPU 型号和五项真实指标。
    #[test]
    fn parses_gpu_name_and_metrics() {
        let parsed = parse_gpu_line("NVIDIA GeForce RTX 4090, 2048, 24564, 37, 42")
            .expect("valid nvidia-smi row");
        assert_eq!(parsed.model, "NVIDIA GeForce RTX 4090");
        assert_eq!(parsed.mem_used_mb, 2048);
        assert_eq!(parsed.mem_total_mb, 24564);
        assert_eq!(parsed.util_gpu_pct, 37);
        assert_eq!(parsed.temp_c, 42);
        assert!(parse_gpu_line("NVIDIA GPU, [N/A], 24564, 37, 42").is_none());
        assert!(parse_gpu_line("NVIDIA GPU, 10, 0, 37, 42").is_none());
    }

    /// 兼容 nvidia-smi 返回小数（如温度 32.22）与整数两种格式。
    #[test]
    fn parses_fractional_and_integer_metrics() {
        assert_eq!(parse_metric("32.22").round() as u32, 32);
        assert_eq!(parse_metric("31").round() as u32, 31);
        assert_eq!(parse_metric(" 540 ").round() as u64, 540);
        assert_eq!(parse_metric("[N/A]"), 0.0);
    }
}
