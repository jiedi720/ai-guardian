import type { MouseEvent } from "react";

import { useWindowControls, type ResizeDirection } from "@/hooks/useWindow";
import { cn } from "@/lib/utils";

interface Handle {
  direction: ResizeDirection;
  className: string;
}

/** 八方向缩放热区：四条边 + 四个角，全部走 Tauri 原生 startResizeDragging */
const HANDLES: Handle[] = [
  { direction: "North", className: "left-2 right-2 top-0 h-[4px] cursor-ns-resize" },
  { direction: "South", className: "bottom-0 left-2 right-2 h-[4px] cursor-ns-resize" },
  { direction: "West", className: "bottom-2 left-0 top-2 w-[4px] cursor-ew-resize" },
  { direction: "East", className: "bottom-2 right-0 top-2 w-[4px] cursor-ew-resize" },
  { direction: "NorthWest", className: "left-0 top-0 size-[8px] cursor-nwse-resize" },
  { direction: "NorthEast", className: "right-0 top-0 size-[8px] cursor-nesw-resize" },
  { direction: "SouthWest", className: "bottom-0 left-0 size-[8px] cursor-nesw-resize" },
  { direction: "SouthEast", className: "bottom-0 right-0 size-[8px] cursor-nwse-resize" },
];

/**
 * 无边框窗口缩放层：贴合窗口四周的透明热区，按下后调用 Tauri 官方原生缩放 API。
 * 窗口最大化时自动隐藏（最大化窗口不可缩放）。
 */
export function ResizeHandles() {
  const { maximized, startResize } = useWindowControls();

  if (maximized) return null;

  /** 阻止事件冒泡到标题栏拖动区域并启动对应方向的原生缩放 */
  const onMouseDown = (direction: ResizeDirection) => (e: MouseEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    startResize(direction);
  };

  return (
    <div aria-hidden className="pointer-events-none fixed inset-0 z-[60]">
      {HANDLES.map((h) => (
        <div
          key={h.direction}
          onMouseDown={onMouseDown(h.direction)}
          className={cn("pointer-events-auto absolute", h.className)}
        />
      ))}
    </div>
  );
}
