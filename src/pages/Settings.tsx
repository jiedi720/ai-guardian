import type { ReactNode } from "react";
import {
  AlertCircle,
  Clock3,
  Database,
  Gauge,
  Info,
  Languages,
  Monitor,
  Moon,
  Palette,
  RefreshCw,
  Server,
  Sparkles,
  Sun,
} from "lucide-react";

import { PageHeader } from "@/components/layout/PageHeader";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Switch } from "@/components/ui/switch";
import { useDashboard } from "@/hooks/useDashboard";
import {
  cn,
  formatClock,
  gpuStateLabel,
  serviceStateLabel,
} from "@/lib/utils";
import type { Language, Settings, ThemeMode } from "@/types";

const GPU_INTERVALS = [500, 1000, 2000, 3000, 5000, 10000];
const PROBE_INTERVALS = [1000, 2000, 5000, 10000, 30000];

/** 间隔毫秒 → 展示文本 */
function intervalLabel(ms: number): string {
  return ms < 1000 ? `${ms} ms` : `${ms / 1000}s`;
}

/** 设置项行布局 */
function Row({
  icon,
  title,
  description,
  children,
  stacked = false,
}: {
  icon: ReactNode;
  title: string;
  description: string;
  children: ReactNode;
  stacked?: boolean;
}) {
  return (
    <div
      className={cn(
        "border-b border-[var(--border)] py-4 first:pt-1 last:border-0 last:pb-1",
        stacked ? "space-y-3" : "flex flex-wrap items-center justify-between gap-4",
      )}
    >
      <div className="flex items-start gap-3">
        <span className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--surface-secondary)] text-[var(--accent)]">
          {icon}
        </span>
        <div>
          <div className="text-sm font-medium text-ink">{title}</div>
          <div className="mt-0.5 max-w-md text-xs leading-relaxed text-ink-2">{description}</div>
        </div>
      </div>
      <div className={cn(stacked && "pl-11")}>{children}</div>
    </div>
  );
}

/** 分段选择器（间隔 / 主题 / 语言） */
function PillGroup<T extends string | number>({
  options,
  value,
  onChange,
  disabled = false,
}: {
  options: Array<{ value: T; label: string; icon?: ReactNode }>;
  value: T;
  onChange: (v: T) => void;
  disabled?: boolean;
}) {
  return (
    <div
      className={cn(
        "inline-flex flex-wrap items-center gap-1 rounded-xl border border-[var(--border)] bg-[var(--surface-secondary)] p-1",
        disabled && "opacity-50",
      )}
    >
      {options.map((opt) => (
        <button
          key={String(opt.value)}
          type="button"
          disabled={disabled || opt.value === value}
          onClick={() => onChange(opt.value)}
          className={cn(
            "inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition-colors",
            opt.value === value
              ? "bg-[var(--accent)] text-[#0b1020] font-semibold shadow-[0_8px_20px_-12px_var(--accent)]"
              : "text-ink-2 hover:bg-[var(--surface-hover)] hover:text-ink",
          )}
        >
          {opt.icon}
          {opt.label}
        </button>
      ))}
    </div>
  );
}

/** Settings 页面：所有设置都会立即提交到后端并持久化生效 */
export function SettingsPage() {
  const {
    settings,
    settingsError,
    saveSettings,
    version,
    connection,
    monitor,
    gpu,
    services,
    lastSyncedAt,
    sync,
    lang,
    t,
  } = useDashboard();

  // 提交设置补丁到后端（失败信息由 Provider 记录）
  const apply = async (patch: Partial<Settings>) => {
    try {
      await saveSettings(patch);
    } catch {
      /* settingsError 已记录 */
    }
  };

  const themeIcon =
    settings.theme === "dark" ? (
      <Moon className="size-4" />
    ) : settings.theme === "light" ? (
      <Sun className="size-4" />
    ) : (
      <Monitor className="size-4" />
    );

  return (
    <>
      <PageHeader title={t("settings.title")} description={t("settings.desc")} />

      {settingsError && (
        <div className="mb-4 flex items-start gap-2 rounded-xl border border-[rgba(240,120,120,0.3)] bg-[var(--danger-soft)] px-4 py-3 text-xs text-[var(--danger)]">
          <AlertCircle className="mt-0.5 size-3.5 shrink-0" />
          <span>{settingsError}</span>
        </div>
      )}

      <div className="grid gap-5 xl:grid-cols-[minmax(0,1fr)_320px]">
        <div className="space-y-5">
          {/* 监控设置 */}
          <Card>
            <CardHeader>
              <div>
                <CardTitle className="flex items-center gap-2">
                  <Gauge className="size-4 text-[var(--accent)]" strokeWidth={1.9} />
                  {t("settings.monitoring")}
                </CardTitle>
                <CardDescription>{t("settings.monitoringDesc")}</CardDescription>
              </div>
            </CardHeader>
            <CardContent className="pt-1">
              <Row
                icon={<RefreshCw className="size-4" />}
                title={t("settings.autoRefresh")}
                description={t("settings.autoRefreshDesc")}
              >
                <Switch
                  checked={settings.autoRefresh}
                  onCheckedChange={(v) => void apply({ autoRefresh: v })}
                  aria-label={t("settings.autoRefreshAria")}
                />
              </Row>
              <Row
                icon={<Clock3 className="size-4" />}
                title={t("settings.gpuInterval")}
                description={t("settings.gpuIntervalDesc")}
                stacked
              >
                <PillGroup
                  options={GPU_INTERVALS.map((ms) => ({ value: ms, label: intervalLabel(ms) }))}
                  value={settings.gpuIntervalMs}
                  onChange={(ms) => void apply({ gpuIntervalMs: ms })}
                />
              </Row>
              <Row
                icon={<Server className="size-4" />}
                title={t("settings.probeInterval")}
                description={t("settings.probeIntervalDesc")}
                stacked
              >
                <PillGroup
                  options={PROBE_INTERVALS.map((ms) => ({ value: ms, label: intervalLabel(ms) }))}
                  value={settings.probeIntervalMs}
                  onChange={(ms) => void apply({ probeIntervalMs: ms })}
                />
              </Row>
            </CardContent>
          </Card>

          {/* 外观设置 */}
          <Card>
            <CardHeader>
              <div>
                <CardTitle className="flex items-center gap-2">
                  <Palette className="size-4 text-[var(--accent)]" strokeWidth={1.9} />
                  {t("settings.appearance")}
                </CardTitle>
                <CardDescription>{t("settings.appearanceDesc")}</CardDescription>
              </div>
            </CardHeader>
            <CardContent className="pt-1">
              <Row
                icon={themeIcon}
                title={t("settings.theme")}
                description={t("settings.themeDesc")}
              >
                <PillGroup<ThemeMode>
                  options={[
                    { value: "dark", label: t("theme.dark"), icon: <Moon className="size-3.5" /> },
                    { value: "light", label: t("theme.light"), icon: <Sun className="size-3.5" /> },
                    { value: "system", label: t("theme.system"), icon: <Monitor className="size-3.5" /> },
                  ]}
                  value={settings.theme}
                  onChange={(theme) => void apply({ theme })}
                />
              </Row>
              <Row
                icon={<Languages className="size-4" />}
                title={t("settings.language")}
                description={t("settings.languageDesc")}
              >
                <PillGroup<Language>
                  options={[
                    { value: "zh", label: "简体中文" },
                    { value: "en", label: "English" },
                  ]}
                  value={settings.language}
                  onChange={(language) => void apply({ language })}
                />
              </Row>
              <Row
                icon={<Sparkles className="size-4" />}
                title={t("settings.animations")}
                description={t("settings.animationsDesc")}
              >
                <Switch
                  checked={settings.animations}
                  onCheckedChange={(v) => void apply({ animations: v })}
                  aria-label={t("settings.animationsAria")}
                />
              </Row>
              <Row
                icon={<Database className="size-4" />}
                title={t("settings.storage")}
                description={t("settings.storageDesc")}
              >
                <span className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface-secondary)] px-2.5 py-1 text-[11px] text-ink-2">
                  <Info className="size-3" /> settings.json
                </span>
              </Row>
            </CardContent>
          </Card>
        </div>

        {/* 关于与后端状态 */}
        <div className="space-y-5">
          <Card>
            <CardHeader>
              <div>
                <CardTitle className="flex items-center gap-2">
                  <Monitor className="size-4 text-[var(--accent)]" strokeWidth={1.9} />
                  {t("settings.about")}
                </CardTitle>
                <CardDescription>{t("settings.aboutDesc")}</CardDescription>
              </div>
            </CardHeader>
            <CardContent className="space-y-2.5 pt-1 text-xs">
              <InfoRow label={t("about.version")} value={`v${version || "0.1.0"}`} />
              <InfoRow
                label={t("about.backend")}
                value={
                  connection === "live"
                    ? t("about.connected")
                    : connection === "connecting"
                      ? t("about.connecting")
                      : t("about.offline")
                }
                tone={connection === "live" ? "success" : connection === "connecting" ? "warning" : "danger"}
              />
              <InfoRow label={t("about.backendTime")} value={monitor?.backendTime ?? "—"} />
              <InfoRow label={t("about.lastSync")} value={lastSyncedAt ? formatClock(lastSyncedAt) : "—"} />
              <div className="my-3 h-px bg-[var(--border)]" />
              <InfoRow
                label={t("about.gpuTask")}
                value={gpuStateLabel(gpu.state, lang)}
                tone={gpu.state === "online" ? "success" : gpu.state === "error" ? "danger" : gpu.state === "stale" ? "warning" : "muted"}
              />
              <InfoRow
                label={t("about.qwenTask")}
                value={serviceStateLabel(services.qwen4.state, lang)}
                tone={services.qwen4.state === "online" ? "success" : ["error", "timeout"].includes(services.qwen4.state) ? "danger" : services.qwen4.state === "offline" ? "muted" : "warning"}
              />
              <InfoRow
                label={t("about.comfyTask")}
                value={serviceStateLabel(services.comfyui.state, lang)}
                tone={services.comfyui.state === "online" ? "success" : ["error", "timeout"].includes(services.comfyui.state) ? "danger" : services.comfyui.state === "offline" ? "muted" : "warning"}
              />
              <InfoRow
                label={t("about.autoRefresh")}
                value={settings.autoRefresh ? t("about.enabled") : t("about.disabled")}
                tone={settings.autoRefresh ? "success" : "muted"}
              />
              <div className="pt-3">
                <Button variant="secondary" size="sm" className="w-full" onClick={() => void sync()}>
                  <RefreshCw className="size-3.5" />
                  {t("about.syncNow")}
                </Button>
              </div>
            </CardContent>
          </Card>
        </div>
      </div>
    </>
  );
}

/** 关于面板键值行 */
function InfoRow({
  label,
  value,
  tone,
}: {
  label: string;
  value: string;
  tone?: "success" | "warning" | "danger" | "muted";
}) {
  return (
    <div className="flex items-center justify-between gap-3">
      <span className="text-ink-3">{label}</span>
      <span
        className={cn(
          "font-medium text-ink tabular",
          tone === "success" && "text-[var(--success)]",
          tone === "warning" && "text-[var(--warning)]",
          tone === "danger" && "text-[var(--danger)]",
          tone === "muted" && "text-ink-2",
        )}
      >
        {value}
      </span>
    </div>
  );
}
