import { useEffect, useRef, useState } from "react";
import { Check, ChevronDown } from "lucide-react";

import { useDashboard } from "@/hooks/useDashboard";
import { QWEN_CONTEXT_TIERS, findQwenContextTier } from "@/lib/qwenContext";
import { cn } from "@/lib/utils";

/** Qwen4 上下文档位下拉菜单：按钮显示当前档位与参考速度，展开后按列对齐展示全部档位 */
export function QwenContextSelect() {
  const { t, settings, saveSettings } = useDashboard();
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const current = findQwenContextTier(settings.qwenContext) ?? QWEN_CONTEXT_TIERS[0];

  // 点击菜单外部或按 Esc 时收起下拉菜单
  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) setOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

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
        type="button"
        aria-haspopup="listbox"
        aria-expanded={open}
        title={t("svc.qwenContextTitle")}
        onClick={() => setOpen((v) => !v)}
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

      {open && (
        <div
          role="listbox"
          aria-label={t("settings.qwenContextAria")}
          className="absolute right-0 top-full z-50 mt-1.5 w-[380px] max-w-[calc(100vw-32px)] overflow-hidden rounded-[10px] border border-[var(--border-subtle)] bg-[var(--surface-secondary)] p-1 shadow-xl"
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
        </div>
      )}
    </div>
  );
}
