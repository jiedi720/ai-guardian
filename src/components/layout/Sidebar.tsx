import { useEffect, useState } from "react";
import { NavLink } from "react-router-dom";
import { motion } from "motion/react";
import {
  Activity,
  Cpu,
  LayoutDashboard,
  PanelLeftClose,
  PanelLeftOpen,
  Server,
  Settings as SettingsIcon,
  ShieldCheck,
  type LucideIcon,
} from "lucide-react";

import { StatusPill } from "@/components/layout/StatusPill";
import { useDashboard } from "@/hooks/useDashboard";
import { cn } from "@/lib/utils";

interface NavItem {
  to: string;
  labelKey: string;
  icon: LucideIcon;
  end?: boolean;
}

const NAV_ITEMS: NavItem[] = [
  { to: "/", labelKey: "nav.overview", icon: LayoutDashboard, end: true },
  { to: "/gpu", labelKey: "nav.gpu", icon: Cpu },
  { to: "/services", labelKey: "nav.services", icon: Server },
  { to: "/activity", labelKey: "nav.activity", icon: Activity },
  { to: "/settings", labelKey: "nav.settings", icon: SettingsIcon },
];

const STORAGE_KEY = "am-guardian.sidebar-collapsed";

/** 左侧导航栏：品牌标识 / 页面导航 / 折叠 / 底部版本与系统状态 */
export function Sidebar() {
  const { system, version, connection, t } = useDashboard();
  const [collapsed, setCollapsed] = useState<boolean>(() => {
    try {
      return localStorage.getItem(STORAGE_KEY) === "1";
    } catch {
      return false;
    }
  });

  // 窄窗口自动折叠，保证内容区域可用
  useEffect(() => {
    const onResize = () => {
      if (window.innerWidth < 1024) setCollapsed(true);
    };
    onResize();
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  /** 切换折叠状态并持久化 */
  const toggle = () => {
    setCollapsed((prev) => {
      const next = !prev;
      try {
        localStorage.setItem(STORAGE_KEY, next ? "1" : "0");
      } catch {
        /* 忽略存储不可用 */
      }
      return next;
    });
  };

  const connDot =
    connection === "live"
      ? "bg-[var(--success)]"
      : connection === "connecting"
        ? "bg-[var(--warning)]"
        : "bg-[var(--danger)]";
  const connLabel =
    connection === "live"
      ? t("conn.live")
      : connection === "connecting"
        ? t("conn.connecting")
        : t("conn.offline");

  return (
    <aside
      className={cn(
        "relative z-20 flex h-full shrink-0 flex-col border-r border-[var(--border)] bg-[var(--sidebar-bg)] backdrop-blur-2xl transition-[width] duration-300 ease-out",
        collapsed ? "w-[72px]" : "w-[240px]",
      )}
    >
      {/* 品牌区 */}
      <div className={cn("flex items-center gap-3 px-4 pt-5 pb-4", collapsed && "justify-center px-0")}>
        <div className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-gradient-to-br from-[var(--accent)] to-[#5f6fe0] text-[13px] font-bold tracking-tight text-[#0b1020] shadow-[0_10px_24px_-10px_var(--accent)]">
          AM
        </div>
        {!collapsed && (
          <div className="min-w-0 leading-tight">
            <div className="text-[13px] font-bold tracking-[0.22em] text-ink">AM / GUARDIAN</div>
            <div className="mt-0.5 truncate text-[10px] font-medium tracking-[0.18em] text-ink-3">
              {t("app.tagline")}
            </div>
          </div>
        )}
      </div>

      {/* 导航 */}
      <nav className="mt-2 flex flex-1 flex-col gap-1 px-3">
        {NAV_ITEMS.map((item) => {
          const Icon = item.icon;
          const label = t(item.labelKey);
          return (
            <NavLink
              key={item.to}
              to={item.to}
              end={item.end}
              title={collapsed ? label : undefined}
              className={({ isActive }) =>
                cn(
                  "group relative flex h-10 items-center gap-3 rounded-xl px-3 text-sm font-medium transition-colors duration-200",
                  collapsed && "justify-center px-0",
                  isActive
                    ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                    : "text-ink-2 hover:bg-[var(--surface-hover)] hover:text-ink",
                )
              }
            >
              {({ isActive }) => (
                <>
                  {isActive && (
                    <motion.span
                      layoutId="sidebar-active-bar"
                      className="absolute left-0 top-1/2 h-5 w-[3px] -translate-y-1/2 rounded-r-full bg-[var(--accent)]"
                      transition={{ type: "spring", stiffness: 420, damping: 32 }}
                    />
                  )}
                  <Icon className="size-[18px] shrink-0" strokeWidth={1.9} />
                  {!collapsed && <span className="truncate">{label}</span>}
                </>
              )}
            </NavLink>
          );
        })}
      </nav>

      {/* 底部：系统状态 + 版本 + 折叠按钮 */}
      <div className={cn("space-y-3 px-3 pb-4 pt-2", collapsed && "px-2")}>
        <div
          className={cn(
            "glass-subtle rounded-xl px-3 py-2.5",
            collapsed && "flex justify-center px-0 py-2.5",
          )}
          title={`${system.label} — ${system.description}`}
        >
          {collapsed ? (
            <StatusPill status={system.status} label={system.label} compact />
          ) : (
            <>
              <StatusPill status={system.status} label={system.label} />
              <p className="mt-2 text-[11px] leading-snug text-ink-3">{system.description}</p>
            </>
          )}
        </div>

        <div className={cn("flex items-center gap-2 px-1 text-[11px] text-ink-3", collapsed && "flex-col gap-1.5 px-0")}>
          <span className={cn("size-1.5 shrink-0 rounded-full", connDot)} />
          {!collapsed && (
            <>
              <span className="truncate">{connLabel}</span>
              <span className="ml-auto inline-flex items-center gap-1 font-mono tabular">
                <ShieldCheck className="size-3" /> v{version || "0.1.0"}
              </span>
            </>
          )}
        </div>

        <button
          type="button"
          onClick={toggle}
          title={collapsed ? t("sidebar.expandTitle") : t("sidebar.collapseTitle")}
          className={cn(
            "flex h-9 w-full items-center justify-center gap-2 rounded-xl border border-[var(--border)] text-xs font-medium text-ink-2 transition-colors hover:bg-[var(--surface-hover)] hover:text-ink active:scale-[0.98]",
          )}
        >
          {collapsed ? <PanelLeftOpen className="size-4" /> : <PanelLeftClose className="size-4" />}
          {!collapsed && <span>{t("sidebar.collapse")}</span>}
        </button>
      </div>
    </aside>
  );
}
