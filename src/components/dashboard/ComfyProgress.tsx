import { useEffect, useState } from "react";
import { AlertCircle, Film, FolderOpen, Timer } from "lucide-react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Progress } from "@/components/ui/progress";
import { useDashboard } from "@/hooks/useDashboard";
import { openComfyOutput } from "@/lib/tauri";
import { normalizeError } from "@/lib/utils";
import type { ComfyProgressDto } from "@/types";

/**
 * 毫秒时长 → mm:ss（超过 1 小时显示 h:mm:ss），用于展示本次生成已用时。
 */
function formatElapsed(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const mm = String(m).padStart(2, "0");
  const ss = String(s).padStart(2, "0");
  return h > 0 ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

/**
 * 每秒刷新一次当前时间（仅在生成中启用），用于实时计算已用时。
 */
function useElapsedNow(active: boolean, startedAtMs: number | null): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [active, startedAtMs]);
  return now;
}

/**
 * 生成进度主体：状态徽标 + 当前节点 / 步数进度条 / 已用时 / 排队数量。
 * Overview 卡片与 AI 服务详情卡复用同一组件，数据均来自后端 comfy://progress 事件。
 */
export function ComfyProgressBody({ progress }: { progress: ComfyProgressDto }) {
  const { t } = useDashboard();
  const running = progress.state === "running";
  const now = useElapsedNow(running, progress.startedAtMs);
  const elapsedMs =
    running && progress.startedAtMs ? Math.max(0, now - progress.startedAtMs) : null;
  // 节点是否上报步数进度（max > 1）；未上报时只展示当前节点与耗时
  const hasSteps = progress.max > 1;
  const percent = hasSteps
    ? Math.max(
        0,
        Math.min(100, progress.percent ?? Math.round((progress.value / progress.max) * 100)),
      )
    : 0;
  const badgeTone = running ? "accent" : progress.state === "queued" ? "warning" : "muted";
  const hintKey =
    progress.state === "queued"
      ? progress.queuePending > 0
        ? "progress.hint.queued"
        : "progress.hint.queuedNone"
      : `progress.hint.${progress.state}`;

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Badge tone={badgeTone}>
            {running && <span className="status-dot" style={{ color: "currentColor" }} />}
            {t(`progress.state.${progress.state}`)}
          </Badge>
          {progress.queuePending > 0 && progress.state !== "queued" && (
            <span className="text-[11px] text-ink-3">
              {t("progress.pending", { n: progress.queuePending })}
            </span>
          )}
        </div>
        {elapsedMs != null && (
          <span className="inline-flex items-center gap-1 text-[11px] text-ink-2 tabular">
            <Timer className="size-3" />
            {t("progress.elapsed", { time: formatElapsed(elapsedMs) })}
          </span>
        )}
      </div>

      {running ? (
        <div>
          <div className="flex items-baseline justify-between gap-3">
            <span className="min-w-0 truncate text-[12.5px] font-medium text-ink">
              {progress.nodeName ?? t("progress.working")}
            </span>
            <span className="shrink-0 text-[12.5px] font-semibold text-ink tabular">
              {hasSteps ? `${percent}%` : "—"}
            </span>
          </div>
          <Progress
            className="mt-2 h-2"
            value={percent}
            tone={percent >= 100 ? "success" : "accent"}
          />
          <div className="mt-1.5 flex items-center justify-between gap-2 text-[11px] text-ink-3 tabular">
            <span>
              {hasSteps
                ? t("progress.steps", { value: progress.value, max: progress.max })
                : t("progress.noStepProgress")}
            </span>
            {progress.nodeId && <span>#{progress.nodeId}</span>}
          </div>
        </div>
      ) : (
        <p className="text-[12px] leading-relaxed text-ink-2">
          {t(hintKey, { n: progress.queuePending })}
        </p>
      )}
    </div>
  );
}

/**
 * Overview 生成进度卡片：展示 ComfyUI 当前任务的实时进度，并提供生成输出目录跳转按钮。
 */
export function ComfyProgressCard() {
  const { comfyProgress, t } = useDashboard();
  const [error, setError] = useState<string | null>(null);

  /** 在资源管理器中打开当前生效的输出目录（失败时展示后端真实错误） */
  const openOutput = async () => {
    setError(null);
    try {
      await openComfyOutput();
    } catch (err) {
      setError(t("progress.openOutputFailed", { error: normalizeError(err).message }));
    }
  };

  return (
    <Card>
      <CardHeader>
        <div>
          <CardTitle className="flex items-center gap-2">
            <Film className="size-4 text-[var(--accent)]" strokeWidth={1.9} />
            {t("progress.title")}
          </CardTitle>
          <CardDescription>{t("progress.desc")}</CardDescription>
        </div>
        <Button
          variant="secondary"
          size="sm"
          title={t("progress.openOutputTitle")}
          onClick={() => void openOutput()}
        >
          <FolderOpen className="size-3.5" strokeWidth={1.9} />
          {t("progress.openOutput")}
        </Button>
      </CardHeader>
      <CardContent className="pt-1.5">
        <ComfyProgressBody progress={comfyProgress} />
        {error && (
          <p className="mt-2 flex items-start gap-1.5 text-[11px] leading-relaxed text-[var(--danger)]">
            <AlertCircle className="mt-0.5 size-3.5 shrink-0" />
            <span className="break-words">{error}</span>
          </p>
        )}
      </CardContent>
    </Card>
  );
}
