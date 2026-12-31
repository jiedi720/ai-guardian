import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Check, ChevronDown } from "lucide-react";

import { useDashboard } from "@/hooks/useDashboard";
import { QWEN_CONTEXT_TIERS, findQwenContextTier } from "@/lib/qwenContext";
import { cn } from "@/lib/utils";

/** 下拉菜单宽度（px），窄窗口时按视口宽度收缩 */
const MENU_WIDTH = 380;
/** 菜单展开后的估算高度（表头 + 4 个档位行 + 内边距），用于判断向上还是向下展开 */
const MENU_ESTIMATED_HEIGHT = 172;

/** 菜单固定定位坐标：优先向下展开，下方空间不足时向上展开，并横向限制在视口内 */
interface MenuPosition {
  left: number;
  top?: number;
  bottom?: number;
}

/**
 * 计算下拉菜单在视口中的固定定位坐标。
 * @param rect 触发按钮的视口矩形
 * @returns 固定定位坐标（向上展开时给出 bottom，向下展开时给出 top）
 */
function computeMenuPosition(rect: DOMRect): MenuPosition {
  const width = Math.min(MENU_WIDTH, window.innerWidth - 16);
  const left = Math.min(
    Math.max(8, rect.right - width),
    Math.max(8, window.innerWidth - width - 8),
  );
  const spaceBelow = window.innerHeight - rect.bottom - 8;
  const spaceAbove = rect.top - 8;
  if (spaceBelow < MENU_ESTIMATED_HEIGHT && spaceAbove > spaceBelow) {
    return { left, bottom: window.innerHeight - rect.top + 6 };
  }
  return { left, top: rect.bottom + 6 };
}

/** Qwen4 上下文档位下拉菜单：按钮显示当前档位与参考速度，展开后按列对齐展示全部档位 */
export function QwenContextSelect() {
  const { t, settings, saveSettings } = useDashboard();
  const [open, setOpen] = useState(false);
  const [pos, setPos] = useState<MenuPosition | null>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const current = findQwenContextTier(settings.qwenContext) ?? QWEN_CONTEXT_TIERS[0];

  // 打开期间：点击菜单外部或按 Esc 收起，窗口滚动/缩放时重新计算菜单位置（避免被裁切或超出视口）
  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (rootRef.current?.contains(target) || menuRef.current?.contains(target)) return;
      setOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    const updatePosition = () => {
      const rect = buttonRef.current?.getBoundingClientRect();
      if (rect) setPos(computeMenuPosition(rect));
    };
    document.addEventListener("mousedown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    window.addEventListener("resize", updatePosition);
    window.addEventListener("scroll", updatePosition, true);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("resize", updatePosition);
      window.removeEventListener("scroll", updatePosition, true);
    };
  }, [open]);

  /** 切换菜单展开/收起，展开时按按钮当前位置计算向上或向下的固定坐标 */
  const toggle = () => {
    if (open) {
      setOpen(false);
      return;
    }
    const rect = buttonRef.current?.getBoundingClientRect();
    if (!rect) return;
    setPos(computeMenuPosition(rect));
    setOpen(true);
  };

  /** 选择档位：保存设置到后端并收起菜单（下次启动 Qwen4 时生效） */
  const choose = (tokens: number) => {
    setOpen(false);
    if (tokens === settings.qwenContext) return;
    void saveSettings({ qwenContext: tokens }).catch(() => {});
  };

  return (
    <div ref={rootRef} className="relative flex items-center gap-2">
      <span className="text-[11px] text-ink-3">{t("svc.qwenContextLabel")}</span>
      <button
        ref={buttonRef}
        type="button"
        aria-haspopup="listbox"
        aria-expanded={open}
        title={t("svc.qwenContextTitle")}
        onClick={toggle}
        className={cn(
          "inline-flex h-8 w-[330px] max-w-full items-center justify-between gap-2 rounded-[8px] border bg-[var(--surface-tertiary)] pl-2.5 pr-2 text-left text-[12px] text-ink outline-none tabular transition-colors",
          open
            ? "border-[var(--accent)]"
            : "border-[var(--border-subtle)] hover:border-[var(--accent)]",
        )}
      >
        <span className="truncate">
          {t("svc.qwenContextOption", {
            label: current.label,
            tokens: current.tokens,
            prompt: current.promptTps,
            gen: current.genTps,
          })}
        </span>
        <ChevronDown
          className={cn(
            "size-3.5 shrink-0 text-ink-3 transition-transform",
            open && "rotate-180",
          )}
        />
      </button>

      {open &&
        pos &&
        createPortal(
          <div
            ref={menuRef}
            role="listbox"
            aria-label={t("settings.qwenContextAria")}
            style={{
              position: "fixed",
              left: pos.left,
              top: pos.top,
              bottom: pos.bottom,
              width: `min(${MENU_WIDTH}px, calc(100vw - 16px))`,
              maxHeight: "calc(100vh - 16px)",
              overflowY: "auto",
              zIndex: 9999,
            }}
            className="rounded-[10px] border border-[var(--border-subtle)] bg-[var(--surface-solid)] p-1 shadow-2xl"
          >
            {/* 表头：档位 / tokens / 提示词速度 / 生成速度，与下方每一行使用同一列宽 */}
            <div className="grid grid-cols-[58px_62px_1fr_1fr] gap-2 px-2.5 py-1.5 text-[10px] font-semibold uppercase tracking-[0.06em] text-ink-3">
              <span>{t("svc.qwenContextColTier")}</span>
              <span className="text-right">{t("svc.qwenContextColTokens")}</span>
              <span className="text-right">{t("svc.qwenContextColPrompt")}</span>
              <span className="text-right">{t("svc.qwenContextColGen")}</span>
            </div>
            {QWEN_CONTEXT_TIERS.map((tier) => {
              const active = tier.tokens === settings.qwenContext;
              return (
                <button
                  key={tier.tokens}
                  type="button"
                  role="option"
                  aria-selected={active}
                  onClick={() => choose(tier.tokens)}
                  className={cn(
                    "grid w-full grid-cols-[58px_62px_1fr_1fr] items-center gap-2 rounded-[7px] px-2.5 py-1.5 text-left text-[12px] tabular transition-colors",
                    active
                      ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                      : "text-ink-2 hover:bg-[var(--surface-hover)] hover:text-ink",
                  )}
                >
                  <span className="flex items-center gap-1 font-semibold">
                    {active && <Check className="size-3 shrink-0" />}
                    {tier.label}
                  </span>
                  <span className="text-right">{tier.tokens}</span>
                  <span className="text-right">{tier.promptTps} tok/s</span>
                  <span className="text-right">{tier.genTps} tok/s</span>
                </button>
              );
            })}
          </div>,
          document.body,
        )}
    </div>
  );
}
