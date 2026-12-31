import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";

import * as api from "@/lib/tauri";
import { translate, type Language } from "@/lib/i18n";
import { computeSystemStatus, normalizeError } from "@/lib/utils";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type {
  ActivityEntryDto,
  ComfyProgressDto,
  GpuHistoryPoint,
  GpuUpdateEvent,
  MonitorStatusDto,
  ServiceActionState,
  ServiceId,
  ServiceStatusDto,
  Settings,
  SystemStatus,
} from "@/types";

const DEFAULT_SETTINGS: Settings = {
  autoRefresh: true,
  gpuIntervalMs: 2000,
  probeIntervalMs: 2000,
  theme: "dark",
  animations: true,
  language: "zh",
  remoteEnabled: false,
  remotePort: 18790,
  remoteToken: "",
  comfyStableMode: false,
  comfyOutputDir: "",
  qwenContext: 768000,
};

/** ComfyUI 生成进度初始值（等待首屏同步或事件推送） */
const INITIAL_COMFY_PROGRESS: ComfyProgressDto = {
  state: "idle",
  promptId: null,
  nodeId: null,
  nodeName: null,
  value: 0,
  max: 0,
  percent: null,
  queuePending: 0,
  startedAtMs: null,
  updatedAtMs: 0,
};

const INITIAL_GPU: GpuUpdateEvent = {
  state: "initializing",
  snapshot: null,
  updatedAt: null,
  updatedAtMs: null,
  lastAttemptAt: null,
  lastError: null,
  point: null,
};

const EMPTY_ACTION: ServiceActionState = { pending: null, message: null, error: null };

/** 服务占位数据（仅表示 PROBING，不伪造任何指标） */
function placeholderService(id: ServiceId): ServiceStatusDto {
  const qwen = id === "qwen4";
  return {
    id,
    name: qwen ? "Qwen4-35B-A3B" : "ComfyUI H3",
    kind: qwen ? "LANGUAGE MODEL" : "GENERATIVE WORKSPACE",
    displayName: qwen ? "Qwen4-35B-A3B (llama-server)" : "ComfyUI (MiniMax H3)",
    state: "probing",
    port: qwen ? 8080 : 8188,
    pid: null,
    portListening: false,
    httpOk: false,
    probedAt: null,
    probedAtMs: null,
    startedAt: null,
    busy: false,
    busyAction: null,
    lastError: null,
  };
}

export interface DashboardContextValue {
  gpu: GpuUpdateEvent;
  services: Record<ServiceId, ServiceStatusDto>;
  serviceList: ServiceStatusDto[];
  history: GpuHistoryPoint[];
  /** ComfyUI 当前生成进度（由 comfy://progress 事件实时推送） */
  comfyProgress: ComfyProgressDto;
  recentActivity: ActivityEntryDto[];
  settings: Settings;
  settingsError: string | null;
  monitor: MonitorStatusDto | null;
  version: string;
  connection: "connecting" | "live" | "offline";
  lastSyncedAt: number | null;
  actions: Record<ServiceId, ServiceActionState>;
  refreshing: boolean;
  system: { status: SystemStatus; label: string; description: string };
  /** 当前界面语言 */
  lang: Language;
  /** 按当前界面语言翻译文案（支持 {name} 占位符） */
  t: (key: string, vars?: Record<string, string | number>) => string;
  sync: () => Promise<void>;
  refresh: () => Promise<void>;
  startService: (id: ServiceId) => Promise<void>;
  stopService: (id: ServiceId) => Promise<void>;
  saveSettings: (patch: Partial<Settings>) => Promise<void>;
}

const DashboardContext = createContext<DashboardContextValue | null>(null);

/** 全局监控数据 Provider：一次性订阅后端事件，页面切换不会重启后台任务 */
export function DashboardProvider({ children }: { children: ReactNode }) {
  const [gpu, setGpu] = useState<GpuUpdateEvent>(INITIAL_GPU);
  const [services, setServices] = useState<Record<ServiceId, ServiceStatusDto>>({
    qwen4: placeholderService("qwen4"),
    comfyui: placeholderService("comfyui"),
  });
  const [history, setHistory] = useState<GpuHistoryPoint[]>([]);
  const [comfyProgress, setComfyProgress] =
    useState<ComfyProgressDto>(INITIAL_COMFY_PROGRESS);
  const [recentActivity, setRecentActivity] = useState<ActivityEntryDto[]>([]);
  const [settings, setSettings] = useState<Settings>(DEFAULT_SETTINGS);
  const [settingsError, setSettingsError] = useState<string | null>(null);
  const [monitor, setMonitor] = useState<MonitorStatusDto | null>(null);
  const [version, setVersion] = useState<string>("");
  const [connection, setConnection] = useState<"connecting" | "live" | "offline">("connecting");
  const [lastSyncedAt, setLastSyncedAt] = useState<number | null>(null);
  const [actions, setActions] = useState<Record<ServiceId, ServiceActionState>>({
    qwen4: EMPTY_ACTION,
    comfyui: EMPTY_ACTION,
  });
  const [refreshing, setRefreshing] = useState(false);
  const mountedRef = useRef(true);

  /** 从后端拉取完整快照（首屏 / 窗口重新聚焦 / 前端重载时同步） */
  const sync = useCallback(async () => {
    try {
      const [snap, gpuStatus, progress] = await Promise.all([
        api.getDashboardSnapshot(),
        api.getGpuStatus(),
        api.getComfyProgress(),
      ]);
      if (!mountedRef.current) return;
      setGpu(snap.gpu);
      setComfyProgress(progress);
      const map: Record<ServiceId, ServiceStatusDto> = {
        qwen4: placeholderService("qwen4"),
        comfyui: placeholderService("comfyui"),
      };
      for (const s of snap.services) map[s.id] = s;
      setServices(map);
      setRecentActivity(snap.activity);
      setSettings(snap.settings);
      setMonitor(snap.monitor);
      setVersion(snap.version);
      setHistory(gpuStatus.history);
      setConnection("live");
      setLastSyncedAt(Date.now());
    } catch {
      if (mountedRef.current) setConnection("offline");
    }
  }, []);

  // 事件订阅：只在 Provider 挂载时建立一次，卸载时全部清理
  useEffect(() => {
    mountedRef.current = true;
    let disposed = false;
    let unlisteners: Array<() => void> = [];

    void (async () => {
      await sync();
      const subs = await Promise.all([
        api.subscribe<GpuUpdateEvent>(api.EVENTS.gpuUpdated, (payload) => {
          setConnection("live");
          setLastSyncedAt(Date.now());
          setGpu({ ...payload, point: null });
          if (payload.point) {
            const point = payload.point;
            setHistory((prev) => {
              // 防重复 / 乱序：只追加时间戳更新的真实采样点
              if (prev.length > 0 && prev[prev.length - 1].ts >= point.ts) return prev;
              const next = [...prev, point];
              return next.length > 2000 ? next.slice(next.length - 2000) : next;
            });
          }
        }),
        api.subscribe<ServiceStatusDto>(api.EVENTS.serviceUpdated, (payload) => {
          setConnection("live");
          setLastSyncedAt(Date.now());
          setServices((prev) => ({ ...prev, [payload.id]: payload }));
        }),
        api.subscribe<ActivityEntryDto>(api.EVENTS.activityNew, (entry) => {
          setRecentActivity((prev) =>
            [entry, ...prev.filter((e) => e.id !== entry.id)].slice(0, 12),
          );
        }),
        api.subscribe<unknown>(api.EVENTS.activityCleared, () => {
          setRecentActivity([]);
        }),
        api.subscribe<MonitorStatusDto>(api.EVENTS.monitorStatus, (payload) => {
          setMonitor(payload);
          setSettings((prev) => ({ ...prev, autoRefresh: payload.autoRefresh }));
        }),
        api.subscribe<ComfyProgressDto>(api.EVENTS.comfyProgress, (payload) => {
          setComfyProgress(payload);
        }),
      ]);
      if (disposed) {
        subs.forEach((u) => u());
        return;
      }
      unlisteners = subs;
    })();

    // 窗口重新进入前台时重新同步状态
    const onFocus = () => {
      void sync();
    };
    const onVisible = () => {
      if (document.visibilityState === "visible") void sync();
    };
    window.addEventListener("focus", onFocus);
    document.addEventListener("visibilitychange", onVisible);

    return () => {
      disposed = true;
      mountedRef.current = false;
      unlisteners.forEach((u) => u());
      window.removeEventListener("focus", onFocus);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [sync]);

  // 跟随系统主题：监听 Windows 深浅色（prefers-color-scheme）实时变化
  const [systemDark, setSystemDark] = useState<boolean>(() =>
    typeof window !== "undefined" && window.matchMedia
      ? window.matchMedia("(prefers-color-scheme: dark)").matches
      : true,
  );
  useEffect(() => {
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = (e: MediaQueryListEvent) => setSystemDark(e.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  // 主题解析：system → 跟随系统；dark / light → 固定
  const resolvedTheme: "dark" | "light" =
    settings.theme === "system" ? (systemDark ? "dark" : "light") : settings.theme;

  // 主题、动效立即作用到 DOM；Tauri 原生标题栏主题同步（跟随系统时传 null）
  useEffect(() => {
    document.documentElement.dataset.theme = resolvedTheme;
    document.documentElement.style.colorScheme = resolvedTheme;
    document.documentElement.dataset.motion = settings.animations ? "on" : "off";
    if (api.isTauri()) {
      const target = settings.theme === "system" ? null : resolvedTheme;
      void getCurrentWindow()
        .setTheme(target)
        .catch(() => {});
    }
  }, [resolvedTheme, settings.theme, settings.animations]);

  // 当前语言与翻译函数（语言切换时立即重渲染全部文案）
  const lang: Language = settings.language;
  const t = useCallback(
    (key: string, vars?: Record<string, string | number>) => translate(lang, key, vars),
    [lang],
  );

  /** 手动触发一轮刷新（后端立即执行，事件回推结果） */
  const refresh = useCallback(async () => {
    setRefreshing(true);
    try {
      await api.refreshAll();
      await sync();
    } catch {
      if (mountedRef.current) setConnection("offline");
    } finally {
      if (mountedRef.current) setRefreshing(false);
    }
  }, [sync]);

  /** 执行服务启停：等待后端真实结果，失败时展示真实错误 */
  const runAction = useCallback(async (id: ServiceId, action: "start" | "stop") => {
    setActions((prev) => ({
      ...prev,
      [id]: { pending: action, message: null, error: null },
    }));
    try {
      const res =
        action === "start" ? await api.startService(id) : await api.stopService(id);
      if (!mountedRef.current) return;
      setActions((prev) => ({
        ...prev,
        [id]: { pending: null, message: res.message, error: null },
      }));
      setServices((prev) => ({ ...prev, [res.serviceId]: res.service }));
    } catch (err) {
      if (!mountedRef.current) return;
      const e = normalizeError(err);
      setActions((prev) => ({
        ...prev,
        [id]: { pending: null, message: null, error: `${e.code}: ${e.message}` },
      }));
    }
  }, []);

  const startService = useCallback((id: ServiceId) => runAction(id, "start"), [runAction]);
  const stopService = useCallback((id: ServiceId) => runAction(id, "stop"), [runAction]);

  /** 保存设置（后端校验并持久化） */
  const saveSettings = useCallback(
    async (patch: Partial<Settings>) => {
      setSettingsError(null);
      try {
        const next = await api.updateSettings({ ...settings, ...patch });
        if (mountedRef.current) setSettings(next);
      } catch (err) {
        const e = normalizeError(err);
        if (mountedRef.current) setSettingsError(`${e.code}: ${e.message}`);
        throw err;
      }
    },
    [settings],
  );

  const serviceList = useMemo(
    () => [services.qwen4, services.comfyui],
    [services],
  );

  const anyBusy = useMemo(
    () =>
      serviceList.some((s) => s.busy) ||
      actions.qwen4.pending !== null ||
      actions.comfyui.pending !== null,
    [serviceList, actions],
  );

  const system = useMemo(
    () =>
      computeSystemStatus(
        {
          gpuState: gpu.state,
          serviceStates: serviceList.map((s) => s.state),
          anyBusy,
        },
        settings.language,
      ),
    [gpu.state, serviceList, anyBusy, settings.language],
  );

  const value = useMemo<DashboardContextValue>(
    () => ({
      gpu,
      services,
      serviceList,
      history,
      comfyProgress,
      recentActivity,
      settings,
      settingsError,
      monitor,
      version,
      connection,
      lastSyncedAt,
      actions,
      refreshing,
      system,
      lang,
      t,
      sync,
      refresh,
      startService,
      stopService,
      saveSettings,
    }),
    [
      gpu,
      services,
      serviceList,
      history,
      comfyProgress,
      recentActivity,
      settings,
      settingsError,
      monitor,
      version,
      connection,
      lastSyncedAt,
      actions,
      refreshing,
      system,
      lang,
      t,
      sync,
      refresh,
      startService,
      stopService,
      saveSettings,
    ],
  );

  return (
    <DashboardContext.Provider value={value}>{children}</DashboardContext.Provider>
  );
}

/** 读取全局监控上下文（必须在 DashboardProvider 内使用） */
export function useDashboard(): DashboardContextValue {
  const ctx = useContext(DashboardContext);
  if (!ctx) throw new Error("useDashboard must be used within DashboardProvider");
  return ctx;
}
