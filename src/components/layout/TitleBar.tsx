import type { ReactNode } from "react";
import { Copy, Minus, Square, X } from "lucide-react";

import { StatusPill } from "@/components/layout/StatusPill";
import { useDashboard } from "@/hooks/useDashboard";
import { useWindowControls } from "@/hooks/useWindow";
import { cn } from "@/lib/utils";

/** 单个窗口控制按钮（最小化 / 最大化还原 / 关闭），按钮本身不触发标题栏拖动 */
function WindowButton({
  label,
  onClick,
  danger = false,
  children,
}: {
  label: string;
  onClick: () => void;
  danger?: boolean;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      onClick={onClick}
      className={cn("window-btn", danger && "window-btn-danger")}
    >
      {children}
    </button>
  );
}

/**
 * 自定义标题栏（40px）：替代 Windows 原生标题栏，消除经典灰白 3D 边框。
 * 左侧为品牌标识与副标题，右侧为系统运行状态与窗口控制按钮。
 * 使用 Tauri 官方 data-tauri-drag-region="deep" 实现整栏拖动与双击最大化，
 * 可点击元素（button 等）会自动阻断拖动。
 */
export function TitleBar() {
  const { system, t } = useDashboard();
  const { maximized, minimize, toggleMaximize, close } = useWindowControls();

  return (
    <header
      data-tauri-drag-region="deep"
      className="relative z-40 flex h-10 shrink-0 select-none items-center justify-between border-b border-[var(--border-subtle)] bg-[var(--titlebar-bg)] backdrop-blur-2xl"
    >
      {/* 左侧品牌区：纯展示，不拦截拖动 */}
      <div className="pointer-events-none flex min-w-0 items-center gap-2.5 pl-3.5">
        <span className="flex size-[22px] shrink-0 items-center justify-center rounded-[7px] bg-gradient-to-br from-[var(--accent)] to-[#5f6fe0] text-[10px] font-bold tracking-tight text-[#0b1020]">
          AI
        </span>
        <span className="shrink-0 text-[12px] font-bold tracking-[0.18em] text-ink">
          AI / GUARDIAN
        </span>
        <span className="h-3.5 w-px shrink-0 bg-[var(--divider)]" />
        <span className="truncate text-[11px] font-medium tracking-[0.03em] text-ink-3">
          Local AI Operations
        </span>
      </div>

      {/* 右侧：运行状态 + 窗口控制按钮 */}
      <div className="flex h-full shrink-0 items-center">
        <div className="pointer-events-none mr-1.5 hidden items-center sm:flex">
          <StatusPill
            status={system.status}
            label={system.label}
            className="h-6 bg-transparent px-2 py-0 text-[10.5px] tracking-[0.04em]"
          />
        </div>
        <WindowButton label={t("titlebar.minimize")} onClick={minimize}>
          <Minus className="size-3.5" strokeWidth={2} />
        </WindowButton>
        <WindowButton
          label={maximized ? t("titlebar.restore") : t("titlebar.maximize")}
          onClick={toggleMaximize}
        >
          {maximized ? (
            <Copy className="size-3.5" strokeWidth={1.9} />
          ) : (
            <Square className="size-3" strokeWidth={1.9} />
          )}
        </WindowButton>
        <WindowButton label={t("titlebar.close")} onClick={close} danger>
          <X className="size-4" strokeWidth={2} />
        </WindowButton>
      </div>
    </header>
  );
}
