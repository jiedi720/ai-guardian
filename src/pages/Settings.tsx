import { useEffect, useState, type ReactNode } from "react";
import {
  AlertCircle,
  Check,
  Clock3,
  Copy,
  Cpu,
  Database,
  FolderOpen,
  Gauge,
  Info,
  Languages,
  Monitor,
  Moon,
  Palette,
  RefreshCw,
  Server,
  ShieldCheck,
  Sparkles,
  Sun,
  Wifi,
} from "lucide-react";

import { PageHeader } from "@/components/layout/PageHeader";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Switch } from "@/components/ui/switch";
import { useDashboard } from "@/hooks/useDashboard";
import { getRemoteStatus, openComfyOutput } from "@/lib/tauri";
import {
  cn,
  formatClock,
  gpuStateLabel,
  normalizeError,
  serviceStateLabel,
} from "@/lib/utils";
import type { Language, RemoteStatusDto, Settings, ThemeMode } from "@/types";

const GPU_INTERVALS = [500, 1000, 2000, 3000, 5000, 10000];
const PROBE_INTERVALS = [1000, 2000, 5000, 10000, 30000];

/** Qwen4 可选的上下文档位与实测参考速度（本机 RTX 4090 24GB、20K token 提示词、q8_0 KV 缓存） */
const QWEN_CONTEXT_TIERS = [
  { tokens: 196608, label: "192K", promptTps: 1377, genTps: 55 },
  { tokens: 262144, label: "256K", promptTps: 1126, genTps: 50 },
  { tokens: 393216, label: "384K", promptTps: 818, genTps: 45 },
  { tokens: 512000, label: "500K", promptTps: 662, genTps: 40 },
  { tokens: 614400, label: "600K", promptTps: 599, genTps: 37 },
  { tokens: 716800, label: "700K", promptTps: 546, genTps: 33 },
  { tokens: 768000, label: "750K", promptTps: 552, genTps: 33 },
  { tokens: 819200, label: "800K", promptTps: 520, genTps: 31 },
  { tokens: 921600, label: "900K", promptTps: 492, genTps: 27 },
  { tokens: 1024000, label: "1000K", promptTps: 475, genTps: 26 },
  { tokens: 1048576, label: "1M", promptTps: 463, genTps: 26 },
];

/** Qwen4 默认上下文档位（750K），与后端 QWEN_CONTEXT_DEFAULT 保持一致 */
const QWEN_CONTEXT_DEFAULT = 768000;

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
        "border-b border-[var(--divider)] py-3.5 first:pt-1 last:border-0 last:pb-1",
        stacked ? "space-y-2.5" : "flex flex-wrap items-center justify-between gap-4",
      )}
    >
      <div className="flex items-start gap-3">
        <span className="flex size-7 shrink-0 items-center justify-center rounded-[8px] bg-[var(--surface-tertiary)] text-[var(--accent)]">
          {icon}
        </span>
        <div>
          <div className="text-[13.5px] font-medium text-ink">{title}</div>
          <div className="mt-0.5 max-w-md text-[12px] leading-relaxed text-ink-2">{description}</div>
        </div>
      </div>
      <div className={cn(stacked && "pl-10")}>{children}</div>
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
        "inline-flex flex-wrap items-center gap-0.5 rounded-[9px] bg-[var(--surface-tertiary)] p-0.5",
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
            "inline-flex items-center gap-1.5 rounded-[7px] px-2.5 py-1.5 text-[12px] font-medium transition-colors",
            opt.value === value
              ? "bg-[var(--accent)] text-[#0b1020] font-semibold"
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

/** 上下文档位选择网格：每个档位展示标签、token 数与实测参考速度，点击即切换 */
function ContextTierGrid({
  value,
  onChange,
  t,
}: {
  value: number;
  onChange: (tokens: number) => void;
  t: (key: string, vars?: Record<string, string | number>) => string;
}) {
  return (
    <div
      className="grid grid-cols-1 gap-2 sm:grid-cols-2 2xl:grid-cols-3"
      role="group"
      aria-label={t("settings.qwenContextAria")}
    >
      {QWEN_CONTEXT_TIERS.map((tier) => {
        const active = value === tier.tokens;
        return (
          <button
            key={tier.tokens}
            type="button"
            aria-pressed={active}
            onClick={() => onChange(tier.tokens)}
            className={cn(
              "rounded-[10px] border px-3 py-2 text-left transition-colors",
              active
                ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                : "border-[var(--border-subtle)] bg-[var(--surface-tertiary)] hover:border-[var(--accent)] hover:bg-[var(--surface-hover)]",
            )}
          >
            <div className="flex items-center justify-between gap-2">
              <span
                className={cn(
                  "text-[13px] font-semibold tabular",
                  active ? "text-[var(--accent)]" : "text-ink",
                )}
              >
                {tier.label}
              </span>
              {tier.tokens === QWEN_CONTEXT_DEFAULT && (
                <span className="rounded-full bg-[var(--surface-secondary)] px-1.5 py-0.5 text-[10px] text-ink-3">
                  {t("settings.qwenContextDefault")}
                </span>
              )}
            </div>
            <div className="mt-0.5 text-[10.5px] text-ink-3 tabular">
              {t("settings.qwenContextTokens", { tokens: tier.tokens })}
            </div>
            <div className="mt-1 text-[11px] leading-snug text-ink-2 tabular">
              {t("settings.qwenContextSpeed", { prompt: tier.promptTps, gen: tier.genTps })}
            </div>
          </button>
        );
      })}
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
    lang,
    t,
  } = useDashboard();

  // 远程控制服务状态（轮询展示是否运行、访问地址与错误）
  const [remoteStatus, setRemoteStatus] = useState<RemoteStatusDto | null>(null);
  const [portDraft, setPortDraft] = useState<string>(String(settings.remotePort));
  const [portError, setPortError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  // ComfyUI 输出目录输入草稿与校验 / 打开失败提示
  const [outputDraft, setOutputDraft] = useState<string>(settings.comfyOutputDir);
  const [outputError, setOutputError] = useState<string | null>(null);
  const [outputOpenedPath, setOutputOpenedPath] = useState<string | null>(null);

  /** 读取远程控制服务当前状态（失败时保留上一次结果，不打断设置页操作） */
  const loadRemoteStatus = async () => {
    try {
      setRemoteStatus(await getRemoteStatus());
    } catch {
      /* 瞬时错误忽略，下一轮轮询重试 */
    }
  };

  useEffect(() => {
    void loadRemoteStatus();
    const timer = window.setInterval(() => void loadRemoteStatus(), 2500);
    return () => window.clearInterval(timer);
  }, []);

  // 后端设置变化时同步端口输入框
  useEffect(() => {
    setPortDraft(String(settings.remotePort));
  }, [settings.remotePort]);

  // 后端设置变化时同步 ComfyUI 输出目录输入框
  useEffect(() => {
    setOutputDraft(settings.comfyOutputDir);
  }, [settings.comfyOutputDir]);

  // 提交设置补丁到后端（失败信息由 Provider 记录），保存后立即刷新远程控制状态
  const apply = async (patch: Partial<Settings>) => {
    try {
      await saveSettings(patch);
      await loadRemoteStatus();
    } catch {
      /* settingsError 已记录 */
    }
  };

  /** 校验并应用远程控制端口（1024-65535 整数） */
  const applyPort = async () => {
    const n = Number(portDraft);
    if (!Number.isInteger(n) || n < 1024 || n > 65535) {
      setPortError(t("settings.remotePortInvalid"));
      return;
    }
    setPortError(null);
    await apply({ remotePort: n });
  };

  /** 校验并应用 ComfyUI 输出目录：留空表示使用默认目录，否则必须是 Windows 绝对路径 */
  const applyOutputDir = async () => {
    const value = outputDraft.trim();
    const isAbsolute = /^[A-Za-z]:[\\/]/.test(value) || value.startsWith("\\\\");
    if (value !== "" && !isAbsolute) {
      setOutputError(t("settings.comfyOutputInvalid"));
      return;
    }
    setOutputError(null);
    setOutputOpenedPath(null);
    await apply({ comfyOutputDir: value });
  };

  /** 在资源管理器中打开当前生效的 ComfyUI 输出目录（失败时展示后端真实错误） */
  const openOutputFolder = async () => {
    setOutputError(null);
    try {
      setOutputOpenedPath(await openComfyOutput());
    } catch (err) {
      setOutputError(t("settings.comfyOpenFailed", { error: normalizeError(err).message }));
    }
  };

  /** 复制远程控制访问地址（剪贴板 API 不可用时回退到 execCommand） */
  const copyRemoteUrl = async () => {
    const url = remoteStatus?.url;
    if (!url) return;
    try {
      await navigator.clipboard.writeText(url);
    } catch {
      const ta = document.createElement("textarea");
      ta.value = url;
      ta.style.position = "fixed";
      ta.style.opacity = "0";
      document.body.appendChild(ta);
      ta.select();
      try {
        document.execCommand("copy");
      } catch {
        /* 复制失败时仍可选择输入框手动复制 */
      }
      document.body.removeChild(ta);
    }
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1600);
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
        <div className="mb-3 flex items-start gap-2 rounded-xl bg-[var(--danger-soft)] px-4 py-2.5 text-xs text-[var(--danger)]">
          <AlertCircle className="mt-0.5 size-3.5 shrink-0" />
          <span>{settingsError}</span>
        </div>
      )}

      <div className="grid gap-4 xl:grid-cols-[minmax(0,1fr)_320px]">
        <div className="space-y-4">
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

          {/* Qwen4 启动选项：上下文档位决定启动参数 -c，附本机实测参考速度 */}
          <Card>
            <CardHeader>
              <div>
                <CardTitle className="flex items-center gap-2">
                  <Cpu className="size-4 text-[var(--accent)]" strokeWidth={1.9} />
                  {t("settings.qwen")}
                </CardTitle>
                <CardDescription>{t("settings.qwenDesc")}</CardDescription>
              </div>
            </CardHeader>
            <CardContent className="pt-1">
              <Row
                icon={<Cpu className="size-4" />}
                title={t("settings.qwenContext")}
                description={t("settings.qwenContextDesc")}
                stacked
              >
                <div className="space-y-2.5">
                  <ContextTierGrid
                    value={settings.qwenContext}
                    onChange={(tokens) => void apply({ qwenContext: tokens })}
                    t={t}
                  />
                  <p className="text-[11px] leading-relaxed text-ink-3">
                    {t("settings.qwenContextCurrent", {
                      label:
                        QWEN_CONTEXT_TIERS.find((tier) => tier.tokens === settings.qwenContext)
                          ?.label ?? String(settings.qwenContext),
                      tokens: settings.qwenContext,
                    })}
                  </p>
                  <p className="flex items-start gap-1.5 text-[11px] leading-relaxed text-ink-3">
                    <Info className="mt-0.5 size-3 shrink-0" />
                    {t("settings.qwenContextHint")}
                  </p>
                </div>
              </Row>
            </CardContent>
          </Card>

          {/* ComfyUI 启动选项（稳定模式：规避 Dynamic VRAM 加载 H3 文本编码器时的偶发崩溃） */}
          <Card>
            <CardHeader>
              <div>
                <CardTitle className="flex items-center gap-2">
                  <ShieldCheck className="size-4 text-[var(--accent)]" strokeWidth={1.9} />
                  {t("settings.comfy")}
                </CardTitle>
                <CardDescription>{t("settings.comfyDesc")}</CardDescription>
              </div>
            </CardHeader>
            <CardContent className="pt-1">
              <Row
                icon={<ShieldCheck className="size-4" />}
                title={t("settings.comfyStable")}
                description={t("settings.comfyStableDesc")}
              >
                <Switch
                  checked={settings.comfyStableMode}
                  onCheckedChange={(v) => void apply({ comfyStableMode: v })}
                  aria-label={t("settings.comfyStableAria")}
                />
              </Row>
              <Row
                icon={<FolderOpen className="size-4" />}
                title={t("settings.comfyOutputDir")}
                description={t("settings.comfyOutputDirDesc")}
                stacked
              >
                <div className="space-y-2">
                  <div className="flex flex-wrap items-center gap-2">
                    <input
                      type="text"
                      value={outputDraft}
                      onChange={(e) => setOutputDraft(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") void applyOutputDir();
                      }}
                      placeholder={t("settings.comfyOutputPlaceholder")}
                      aria-label={t("settings.comfyOutputDir")}
                      spellCheck={false}
                      className="h-8 w-[320px] max-w-full rounded-[8px] border border-[var(--border-subtle)] bg-[var(--surface-tertiary)] px-2.5 font-mono text-[12px] text-ink outline-none focus:border-[var(--accent)]"
                    />
                    <Button
                      variant="secondary"
                      size="sm"
                      disabled={outputDraft.trim() === settings.comfyOutputDir}
                      onClick={() => void applyOutputDir()}
                    >
                      {t("settings.remoteApply")}
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      title={t("settings.comfyOpenOutputTitle")}
                      onClick={() => void openOutputFolder()}
                    >
                      <FolderOpen className="size-3.5" strokeWidth={1.9} />
                      {t("settings.comfyOpenOutput")}
                    </Button>
                  </div>
                  <p className="text-[11px] leading-relaxed text-ink-3">
                    {outputOpenedPath
                      ? t("settings.comfyOpened", { path: outputOpenedPath })
                      : t("settings.comfyOutputCurrent", {
                          path:
                            settings.comfyOutputDir || t("settings.comfyOutputDefault"),
                        })}
                  </p>
                  {outputError && (
                    <p className="text-[11.5px] text-[var(--danger)]">{outputError}</p>
                  )}
                </div>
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
                <span className="inline-flex items-center gap-1.5 rounded-full bg-[var(--surface-tertiary)] px-2.5 py-1 text-[11px] text-ink-2">
                  <Info className="size-3" /> settings.json
                </span>
              </Row>
            </CardContent>
          </Card>

          {/* 远程控制模式（Tailscale 网页控制台） */}
          <Card>
            <CardHeader>
              <div>
                <CardTitle className="flex items-center gap-2">
                  <Wifi className="size-4 text-[var(--accent)]" strokeWidth={1.9} />
                  {t("settings.remote")}
                </CardTitle>
                <CardDescription>{t("settings.remoteDesc")}</CardDescription>
              </div>
            </CardHeader>
            <CardContent className="pt-1">
              <Row
                icon={<Wifi className="size-4" />}
                title={t("settings.remoteEnable")}
                description={t("settings.remoteEnableDesc")}
              >
                <Switch
                  checked={settings.remoteEnabled}
                  onCheckedChange={(v) => void apply({ remoteEnabled: v })}
                  aria-label={t("settings.remoteEnableAria")}
                />
              </Row>
              <Row
                icon={<Server className="size-4" />}
                title={t("settings.remotePort")}
                description={t("settings.remotePortDesc")}
              >
                <div className="flex items-center gap-2">
                  <input
                    type="number"
                    min={1024}
                    max={65535}
                    value={portDraft}
                    onChange={(e) => setPortDraft(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") void applyPort();
                    }}
                    aria-label={t("settings.remotePort")}
                    className="h-8 w-[92px] rounded-[8px] border border-[var(--border-subtle)] bg-[var(--surface-tertiary)] px-2.5 text-[12.5px] text-ink outline-none tabular focus:border-[var(--accent)]"
                  />
                  <Button
                    variant="secondary"
                    size="sm"
                    disabled={Number(portDraft) === settings.remotePort}
                    onClick={() => void applyPort()}
                  >
                    {t("settings.remoteApply")}
                  </Button>
                </div>
              </Row>
              {portError && (
                <p className="pb-2 pl-10 text-[11.5px] text-[var(--danger)]">{portError}</p>
              )}

              {settings.remoteEnabled ? (
                <div className="mt-3 rounded-xl bg-[var(--surface-tertiary)] p-3.5">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <span className="text-[11px] font-semibold uppercase tracking-[0.1em] text-ink-3">
                      {t("settings.remoteStatus")}
                    </span>
                    {remoteStatus?.running ? (
                      <Badge tone="success">
                        <span className="status-dot" style={{ color: "currentColor" }} />
                        {t("settings.remoteRunning")} · :{remoteStatus.port}
                      </Badge>
                    ) : remoteStatus?.error ? (
                      <Badge tone="danger">{t("settings.remoteFailed")}</Badge>
                    ) : (
                      <Badge tone="muted">{t("settings.remoteStopped")}</Badge>
                    )}
                  </div>
                  <div className="mt-3 space-y-2.5 text-[12px]">
                    <div className="flex items-center justify-between gap-3">
                      <span className="text-ink-3">{t("settings.remoteTailscaleIp")}</span>
                      <span className="font-mono text-ink tabular">
                        {remoteStatus?.tailscaleIp ?? t("settings.remoteNotDetected")}
                      </span>
                    </div>
                    {remoteStatus?.url && (
                      <div>
                        <div className="mb-1 text-ink-3">{t("settings.remoteUrl")}</div>
                        <div className="flex items-center gap-2">
                          <input
                            readOnly
                            value={remoteStatus.url}
                            onFocus={(e) => e.currentTarget.select()}
                            className="h-8 min-w-0 flex-1 rounded-[8px] border border-[var(--border-subtle)] bg-[var(--surface-secondary)] px-2.5 font-mono text-[11.5px] text-ink outline-none"
                          />
                          <Button variant="secondary" size="sm" onClick={() => void copyRemoteUrl()}>
                            {copied ? (
                              <Check className="size-3.5 text-[var(--success)]" />
                            ) : (
                              <Copy className="size-3.5" />
                            )}
                            {copied ? t("settings.remoteCopied") : t("settings.remoteCopy")}
                          </Button>
                        </div>
                      </div>
                    )}
                    {remoteStatus?.error && (
                      <p className="break-words text-[var(--danger)]">
                        {t("settings.remoteError", { error: remoteStatus.error })}
                      </p>
                    )}
                    <p className="flex items-start gap-1.5 text-[11px] leading-relaxed text-ink-3">
                      <Info className="mt-0.5 size-3 shrink-0" />
                      {t("settings.remoteHint")}
                    </p>
                  </div>
                </div>
              ) : (
                <p className="mt-2 flex items-start gap-1.5 pl-10 text-[11.5px] leading-relaxed text-ink-3">
                  <Info className="mt-0.5 size-3 shrink-0" />
                  {t("settings.remoteDisabledHint")}
                </p>
              )}
            </CardContent>
          </Card>
        </div>

        {/* 关于与后端状态 */}
        <div className="space-y-4">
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
              <div className="my-2.5 h-px bg-[var(--divider)]" />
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
