//! ComfyUI 生成进度采集：读取 ComfyUI 队列与进度文件，通过 `comfy://progress` 事件推送前端，
//! 并供 `get_comfy_progress` 命令与远程控制接口查询。
//!
//! 进度来源说明：
//!   - ComfyUI 的 WebSocket 进度事件只发给提交任务的浏览器客户端（`client_id`），外部进程无法直接接收；
//!   - 因此由内嵌的轻量自定义节点 `ai_guardian_progress`（启动时自动安装到 ComfyUI 的
//!     `custom_nodes` 目录）把节点执行进度写入 JSON 文件，这里轮询该文件与 `/queue` 得到实时进度；
//!   - 未安装该扩展或当前节点不上报步数时，仍可展示运行状态、当前节点与耗时。

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

/// ComfyUI 进度文件路径（自定义节点写入，AI Guardian 读取）。
pub const PROGRESS_FILE: &str = r"C:\AI\ComfyUI\logs\ai-guardian-comfy-progress.json";
/// ComfyUI 自定义节点目录（进度上报扩展安装位置）。
const CUSTOM_NODE_DIR: &str = r"C:\AI\ComfyUI\ComfyUI\custom_nodes\ai_guardian_progress";
/// 进度上报扩展源码（编译时内嵌，启动时写入 ComfyUI 的 custom_nodes）。
const PROGRESS_NODE_SOURCE: &str = include_str!("comfy_progress_node.py");
/// 进度轮询间隔。
const POLL_INTERVAL: Duration = Duration::from_millis(500);
/// ComfyUI 队列接口地址。
const QUEUE_URL: &str = "http://127.0.0.1:8188/queue";

/// 进度采集线程停止标记（应用关闭时置位）。
static STOP: AtomicBool = AtomicBool::new(false);

/// 最新一次采集到的进度（`get_comfy_progress` 与远程接口读取）。
static CURRENT: OnceLock<Mutex<ComfyProgressDto>> = OnceLock::new();

/// ComfyUI 生成进度 DTO（`comfy://progress` 事件载荷 / `get_comfy_progress` 返回值）。
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ComfyProgressDto {
    /// 状态：idle（空闲）/ queued（排队中）/ running（执行中）/ offline（ComfyUI 未运行）
    pub state: String,
    /// 当前执行的 prompt_id
    pub prompt_id: Option<String>,
    /// 当前执行节点 id
    pub node_id: Option<String>,
    /// 当前执行节点名称（优先取工作流中的节点标题，其次 class_type）
    pub node_name: Option<String>,
    /// 当前节点已完成步数 / 已处理数量
    pub value: u64,
    /// 当前节点总步数 / 总数量（0 表示该节点未上报步数进度）
    pub max: u64,
    /// 当前节点百分比（0-100；未上报步数进度时为 None）
    pub percent: Option<u8>,
    /// 队列中等待的任务数量
    pub queue_pending: u32,
    /// 本次生成开始时间（毫秒时间戳）
    pub started_at_ms: Option<u64>,
    /// 最近一次采集时间（毫秒时间戳）
    pub updated_at_ms: u64,
}

impl ComfyProgressDto {
    /// 空闲状态（默认值）。
    pub fn idle() -> Self {
        Self {
            state: "idle".to_string(),
            prompt_id: None,
            node_id: None,
            node_name: None,
            value: 0,
            max: 0,
            percent: None,
            queue_pending: 0,
            started_at_ms: None,
            updated_at_ms: 0,
        }
    }

    /// 离线状态（ComfyUI 未运行 / 队列接口不可达）。
    fn offline() -> Self {
        Self {
            state: "offline".to_string(),
            ..Self::idle()
        }
    }
}

/// 自定义节点写入的进度文件内容（`updated_at_ms` 仅用于人工排查，不参与判定）。
#[derive(Deserialize, Debug, Default)]
struct ProgressFile {
    #[serde(default)]
    prompt_id: String,
    #[serde(default)]
    node_id: String,
    #[serde(default)]
    value: f64,
    #[serde(default)]
    max: f64,
    #[serde(default)]
    state: String,
}

/// 解析 ComfyUI `/queue` 响应：返回（运行中的 prompt_id、节点展示名映射、排队数量）。
/// 节点展示名优先取 `_meta.title`，其次 `class_type`；无运行任务时 prompt_id 为 None。
pub fn parse_queue_json(body: &str) -> (Option<String>, BTreeMap<String, String>, u32) {
    let mut nodes = BTreeMap::new();
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else {
        return (None, nodes, 0);
    };
    let pending = value
        .get("queue_pending")
        .and_then(|v| v.as_array())
        .map(|a| a.len() as u32)
        .unwrap_or(0);
    let Some(run) = value
        .get("queue_running")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_array())
    else {
        return (None, nodes, pending);
    };
    let prompt_id = run.get(1).and_then(|v| v.as_str()).map(|s| s.to_string());
    if let Some(graph) = run.get(2).and_then(|v| v.as_object()) {
        for (id, node) in graph {
            let title = node
                .get("_meta")
                .and_then(|m| m.get("title"))
                .and_then(|t| t.as_str())
                .unwrap_or("");
            let class_type = node
                .get("class_type")
                .and_then(|c| c.as_str())
                .unwrap_or("");
            let label = if !title.is_empty() && title != class_type {
                if class_type.is_empty() {
                    title.to_string()
                } else {
                    format!("{title}（{class_type}）")
                }
            } else if !class_type.is_empty() {
                class_type.to_string()
            } else {
                title.to_string()
            };
            if !label.is_empty() {
                nodes.insert(id.clone(), label);
            }
        }
    }
    (prompt_id, nodes, pending)
}

/// 当前毫秒时间戳。
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 读取并解析进度文件；文件缺失或损坏时返回 None。
fn read_progress_file() -> Option<ProgressFile> {
    let text = std::fs::read_to_string(PROGRESS_FILE).ok()?;
    serde_json::from_str::<ProgressFile>(&text).ok()
}

/// 比较两个进度 DTO 的业务字段是否一致（忽略 updated_at_ms，避免每次采集都触发事件）。
fn same_progress(a: &ComfyProgressDto, b: &ComfyProgressDto) -> bool {
    a.state == b.state
        && a.prompt_id == b.prompt_id
        && a.node_id == b.node_id
        && a.node_name == b.node_name
        && a.value == b.value
        && a.max == b.max
        && a.percent == b.percent
        && a.queue_pending == b.queue_pending
        && a.started_at_ms == b.started_at_ms
}

/// 写入最新进度到全局缓存。
fn store_current(dto: ComfyProgressDto) {
    let slot = CURRENT.get_or_init(|| Mutex::new(ComfyProgressDto::idle()));
    *slot.lock().unwrap() = dto;
}

/// 读取最新一次采集到的 ComfyUI 生成进度（未启动采集时返回空闲状态）。
pub fn current() -> ComfyProgressDto {
    CURRENT
        .get_or_init(|| Mutex::new(ComfyProgressDto::idle()))
        .lock()
        .unwrap()
        .clone()
}

/// 确保 ComfyUI 自定义进度上报节点已安装（缺失或内容变化时写入，幂等）。
pub fn ensure_progress_node() -> std::io::Result<()> {
    std::fs::create_dir_all(CUSTOM_NODE_DIR)?;
    let path = Path::new(CUSTOM_NODE_DIR).join("__init__.py");
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    if existing != PROGRESS_NODE_SOURCE {
        std::fs::write(&path, PROGRESS_NODE_SOURCE)?;
    }
    Ok(())
}

/// 采集一次进度：轮询 `/queue` 并结合进度文件计算当前节点与步数进度。
/// `prev_prompt` / `started_at_ms` 为跨轮询保留的状态（用于计算本次生成开始时间）。
fn poll_once(
    client: &reqwest::blocking::Client,
    prev_prompt: &mut Option<String>,
    started_at_ms: &mut Option<u64>,
) -> ComfyProgressDto {
    let now = now_ms();
    let body = match client.get(QUEUE_URL).send().and_then(|r| r.text()) {
        Ok(text) => text,
        Err(_) => {
            *prev_prompt = None;
            *started_at_ms = None;
            return ComfyProgressDto::offline();
        }
    };
    let (running_prompt, nodes, pending) = parse_queue_json(&body);

    let Some(prompt_id) = running_prompt else {
        *prev_prompt = None;
        *started_at_ms = None;
        if pending > 0 {
            return ComfyProgressDto {
                state: "queued".to_string(),
                queue_pending: pending,
                updated_at_ms: now,
                ..ComfyProgressDto::idle()
            };
        }
        return ComfyProgressDto {
            state: "idle".to_string(),
            updated_at_ms: now,
            ..ComfyProgressDto::idle()
        };
    };

    // 运行中的 prompt 发生变化时重新记录开始时间
    if *prev_prompt != Some(prompt_id.clone()) {
        *prev_prompt = Some(prompt_id.clone());
        *started_at_ms = Some(now);
    }

    // 进度文件必须属于当前运行中的 prompt（prompt_id 唯一，可排除上一次任务的残留进度）；
    // 节点执行时间较长时进度文件可能长时间未更新，因此不按时间判定过期
    let progress = read_progress_file()
        .filter(|pf| pf.prompt_id == prompt_id && !pf.node_id.is_empty() && pf.state != "error");

    let (node_id, node_name, value, max, percent) = match progress {
        Some(pf) => {
            let value = pf.value.max(0.0).round() as u64;
            let max = pf.max.max(0.0).round() as u64;
            let percent = if max > 1 {
                Some(((value.min(max) as f64 / max as f64) * 100.0).round() as u8)
            } else {
                None
            };
            let name = nodes.get(&pf.node_id).cloned();
            (Some(pf.node_id), name, value, max, percent)
        }
        None => (None, None, 0, 0, None),
    };

    ComfyProgressDto {
        state: "running".to_string(),
        prompt_id: Some(prompt_id),
        node_id,
        node_name,
        value,
        max,
        percent,
        queue_pending: pending,
        started_at_ms: *started_at_ms,
        updated_at_ms: now,
    }
}

/// 启动进度采集后台线程：每 500ms 采集一次，变化时 emit `comfy://progress`。
pub fn spawn(app: AppHandle) {
    STOP.store(false, Ordering::SeqCst);
    std::thread::Builder::new()
        .name("comfy-progress".to_string())
        .spawn(move || {
            let client = reqwest::blocking::Client::builder()
                .timeout(Duration::from_millis(800))
                .build()
                .unwrap_or_else(|_| reqwest::blocking::Client::new());
            let mut prev_prompt: Option<String> = None;
            let mut started_at_ms: Option<u64> = None;
            let mut last: Option<ComfyProgressDto> = None;
            while !STOP.load(Ordering::SeqCst) {
                let dto = poll_once(&client, &mut prev_prompt, &mut started_at_ms);
                let changed = match &last {
                    Some(prev) => !same_progress(prev, &dto),
                    None => true,
                };
                store_current(dto.clone());
                if changed {
                    let _ = app.emit("comfy://progress", &dto);
                    last = Some(dto);
                }
                std::thread::sleep(POLL_INTERVAL);
            }
        })
        .ok();
}

/// 通知进度采集线程退出（应用关闭时调用）。
pub fn shutdown() {
    STOP.store(true, Ordering::SeqCst);
}
