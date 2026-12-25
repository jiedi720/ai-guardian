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

/// 一次 GPU 采样结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpuSnapshot {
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
}
