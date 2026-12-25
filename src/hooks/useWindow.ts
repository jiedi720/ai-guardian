import { useCallback, useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";

import { isTauri } from "@/lib/tauri";

/** 无边框窗口缩放方向（与 @tauri-apps/api/window 的 startResizeDragging 参数一致） */
export type ResizeDirection =
  | "East"
  | "North"
  | "NorthEast"
  | "NorthWest"
  | "South"
  | "SouthEast"
  | "SouthWest"
  | "West";

export interface WindowControls {
  /** 窗口当前是否处于最大化状态 */
  maximized: boolean;
  /** 最小化窗口 */
  minimize: () => void;
  /** 在最大化与还原之间切换 */
  toggleMaximize: () => void;
  /** 关闭窗口（触发后端清理） */
  close: () => void;
  /** 从指定边缘 / 角落开始原生缩放拖动 */
  startResize: (direction: ResizeDirection) => void;
}

/**
 * 无边框窗口控制 Hook：同步最大化状态并提供最小化 / 最大化还原 / 关闭 / 八方向缩放能力。
 * 非 Tauri 环境（浏览器预览）下所有操作安全空转。
 */
export function useWindowControls(): WindowControls {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!isTauri()) return;
    const win = getCurrentWindow();
    let disposed = false;
    let unlisten: (() => void) | undefined;

    /** 查询当前最大化状态并同步到本地状态 */
    const sync = async () => {
      try {
        const value = await win.isMaximized();
        if (!disposed) setMaximized(value);
      } catch {
        /* 窗口不可用时忽略 */
      }
    };

    void sync();
    void win
      .onResized(() => {
        void sync();
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  /** 最小化当前窗口 */
  const minimize = useCallback(() => {
    if (!isTauri()) return;
    void getCurrentWindow()
      .minimize()
      .catch(() => {});
  }, []);

  /** 切换最大化 / 还原 */
  const toggleMaximize = useCallback(() => {
    if (!isTauri()) return;
    void getCurrentWindow()
      .toggleMaximize()
      .catch(() => {});
  }, []);

  /** 关闭窗口 */
  const close = useCallback(() => {
    if (!isTauri()) return;
    void getCurrentWindow()
      .close()
      .catch(() => {});
  }, []);

  /** 调用 Tauri 官方无边框缩放能力（Windows 原生 WM_NCLBUTTONDOWN 命中测试） */
  const startResize = useCallback((direction: ResizeDirection) => {
    if (!isTauri()) return;
    void getCurrentWindow()
      .startResizeDragging(direction)
      .catch(() => {});
  }, []);

  return { maximized, minimize, toggleMaximize, close, startResize };
}
