"""AI Guardian 进度上报扩展。

ComfyUI 的 WebSocket 进度事件只发给提交任务的浏览器客户端，AI Guardian 无法直接接收；
因此这里注册一个额外的进度处理器（ProgressHandler），把节点执行进度写入 JSON 文件，
由 AI Guardian 读取并在界面展示。

本文件由 AI Guardian 自动安装到 custom_nodes/ai_guardian_progress，
不修改 ComfyUI 自身代码；所有逻辑都在 try/except 中执行，任何异常都不会影响 ComfyUI 运行。
"""
import json
import os
import time

_PROGRESS_FILE = (
    os.environ.get("AI_GUARDIAN_PROGRESS_FILE")
    or r"C:\AI\ComfyUI\logs\ai-guardian-comfy-progress.json"
)


def _write_progress(node_id, state, prompt_id):
    """把单个节点的进度状态原子写入 JSON 文件（先写临时文件再替换，避免读到半截内容）。"""
    try:
        raw_state = state.get("state")
        state_text = getattr(raw_state, "value", raw_state)
        payload = {
            "prompt_id": "" if prompt_id is None else str(prompt_id),
            "node_id": "" if node_id is None else str(node_id),
            "value": float(state.get("value") or 0),
            "max": float(state.get("max") or 0),
            "state": str(state_text or ""),
            "updated_at_ms": int(time.time() * 1000),
        }
        tmp_path = _PROGRESS_FILE + ".tmp"
        with open(tmp_path, "w", encoding="utf-8") as handle:
            json.dump(payload, handle)
        os.replace(tmp_path, _PROGRESS_FILE)
    except Exception:
        pass


def _install():
    """向 ComfyUI 的执行模块注入进度处理器：每次重置进度状态时追加注册本处理器。"""
    import execution as execution_module
    import comfy_execution.progress as progress_module
    from comfy_execution.progress import ProgressHandler

    class GuardianProgressHandler(ProgressHandler):
        """把 ComfyUI 每个节点的进度写入 JSON 文件的处理器。"""

        def __init__(self):
            super().__init__("ai_guardian")

        def start_handler(self, node_id, state, prompt_id):
            _write_progress(node_id, state, prompt_id)

        def update_handler(self, node_id, value, max_value, state, prompt_id, image=None):
            _write_progress(node_id, state, prompt_id)

        def finish_handler(self, node_id, state, prompt_id):
            _write_progress(node_id, state, prompt_id)

        def pending_handler(self, node_id, state, prompt_id):
            _write_progress(node_id, state, prompt_id)

    if getattr(execution_module, "_ai_guardian_progress_patched", False):
        return

    original_reset = execution_module.reset_progress_state

    def reset_with_guardian(prompt_id, dynprompt):
        """重置进度注册表后，重新注册 AI Guardian 的进度处理器。"""
        original_reset(prompt_id, dynprompt)
        try:
            progress_module.add_progress_handler(GuardianProgressHandler())
        except Exception:
            pass

    execution_module.reset_progress_state = reset_with_guardian
    execution_module._ai_guardian_progress_patched = True


try:
    _install()
except Exception:
    pass

NODE_CLASS_MAPPINGS = {}
NODE_DISPLAY_NAME_MAPPINGS = {}
