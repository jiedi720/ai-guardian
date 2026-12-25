import { useEffect, useState } from "react";
import { NavLink } from "react-router-dom";
import { motion } from "motion/react";
import {
  Activity,
  Cpu,
  LayoutDashboard,
  PanelLeftClose,
  PanelLeftOpen,
  ScrollText,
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
  { to: "/calls", labelKey: "nav.calls", icon: ScrollText },
  { to: "/activity", labelKey: "nav.activity", icon: Activity },
  { to: "/settings", labelKey: "nav.settings", icon: SettingsIcon },
];

const STORAGE_KEY = "ai-guardian.sidebar-collapsed";

/** 折叠模式下悬浮显示的导航 Tooltip */
function CollapsedTip({ label }: { label: string }) {
  return (
    <span className="pointer-events-none invisible absolute left-[calc(100%+10px)] top-1/2 z-50 -translate-y-1/2 whitespace-nowrap rounded-lg bg-[var(--surface-solid)] px-2.5 py-1.5 text-[11px] font-medium text-ink opacity-0 shadow-lift transition-opacity duration-150 group-hover:visible group-hover:opacity-100">
      {label}
    </span>
  );
}

/**
 * 左侧导航栏：可折叠导航（展开 216px / 折叠 68px）。
 * 顶部品牌区已迁移至自定义标题栏；底部固定连接状态、版本、设置入口与折叠开关。
 */
export function Sidebar() {
  const { system, version, connection, t } = useDashboard();
  // 用户手动折叠偏好（持久化）
  const [manualCollapsed, setManualCollapsed] = useState<boolean>(() => {
    try {
      return localStorage.getItem(STORAGE_KEY) === "1";
    } catch {
      return false;
    }
  });
  // 窄窗口临时折叠（不写入偏好，窗口变宽后自动恢复展开）
  const [narrow, setNarrow] = useState<boolean>(() => window.innerWidth < 1024);

  // 监听窗口宽度变化，仅在跨过 1024px 阈值时更新临时折叠状态
  useEffect(() => {
    const onResize = () => setNarrow(window.innerWidth < 1024);
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  const collapsed = manualCollapsed || narrow;

  /** 切换折叠状态并持久化用户偏好 */
  const toggle = () => {
    setManualCollapsed((prev) => {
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
        "relative z-30 flex h-full shrink-0 flex-col border-r border-[var(--border-subtle)] bg-[var(--sidebar-bg)] backdrop-blur-2xl transition-[width] duration-200 ease-out",
        collapsed ? "w-[68px]" : "w-[216px]",
      )}
    >
      {/* 导航菜单 */}
      {/* 不使用 overflow 裁剪，保证折叠模式的悬浮 Tooltip 可以溢出侧栏显示 */}
      <nav className={cn("flex flex-1 flex-col gap-0.5 px-2.5 pt-3", collapsed && "px-2.5")}>
        {NAV_ITEMS.map((item) => {
          const Icon = item.icon;
          const label = t(item.labelKey);
          return (
            <NavLink
              key={item.to}
              to={item.to}
              end={item.end}
              aria-label={label}
              className={({ isActive }) =>
                cn(
                  "group relative flex h-9 items-center gap-2.5 rounded-[9px] px-2.5 text-[13px] font-medium transition-colors duration-150",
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
                      className="absolute bottom-1 left-[3px] top-1 w-[3px] rounded-full bg-[var(--accent)]"
                      transition={{ type: "spring", stiffness: 420, damping: 32 }}
                    />
                  )}
                  <Icon className="size-[17px] shrink-0" strokeWidth={1.9} />
                  {!collapsed && <span className="truncate">{label}</span>}
                  {collapsed && <CollapsedTip label={label} />}
                </>
              )}
            </NavLink>
          );
        })}
      </nav>

      {/* 底部：系统状态 / 连接与版本 / 设置入口与折叠 */}
      <div className={cn("space-y-2 px-2.5 pb-3 pt-2", collapsed && "px-2")}>
        <div
          className={cn(
            "surface-2 rounded-xl px-2.5 py-2",
            collapsed && "flex justify-center px-0 py-2",
          )}
          title={`${system.label} — ${system.description}`}
        >
          {collapsed ? (
            <StatusPill status={system.status} label={system.label} compact />
          ) : (
            <>
              <StatusPill status={system.status} label={system.label} className="px-2 py-0.5 text-[10.5px]" />
              <p className="mt-1.5 text-[10.5px] leading-snug text-ink-3">{system.description}</p>
            </>
          )}
        </div>

        <div
          className={cn(
            "flex items-center gap-1.5 px-1 text-[11px] text-ink-3",
            collapsed && "flex-col gap-1 px-0",
          )}
        >
          <span className={cn("size-1.5 shrink-0 rounded-full", connDot)} />
          {!collapsed ? (
            <>
              <span className="truncate">{connLabel}</span>
              <span className="ml-auto inline-flex items-center gap-1 font-mono tabular">
                <ShieldCheck className="size-3" /> v{version || "0.1.1"}
              </span>
            </>
          ) : (
            <span className="font-mono text-[9.5px] tabular">v{version || "0.1.1"}</span>
          )}
        </div>

        <div className={cn("flex items-center gap-1", collapsed && "flex-col")}>
          <NavLink
            to="/settings"
            title={t("nav.settings")}
            className={({ isActive }) =>
              cn(
                "flex h-8 min-w-0 flex-1 items-center justify-center gap-1.5 rounded-[9px] text-[11.5px] font-medium transition-colors",
                collapsed && "w-8 flex-none",
                isActive
                  ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                  : "text-ink-2 hover:bg-[var(--surface-hover)] hover:text-ink",
              )
            }
          >
            <SettingsIcon className="size-3.5" strokeWidth={1.9} />
            {!collapsed && <span className="truncate">{t("nav.settings")}</span>}
          </NavLink>
          <button
            type="button"
            onClick={toggle}
            title={collapsed ? t("sidebar.expandTitle") : t("sidebar.collapseTitle")}
            aria-label={collapsed ? t("sidebar.expandTitle") : t("sidebar.collapseTitle")}
            className={cn(
              "flex size-8 shrink-0 items-center justify-center rounded-[9px] text-ink-2 transition-colors hover:bg-[var(--surface-hover)] hover:text-ink active:scale-[0.96]",
            )}
          >
            {collapsed ? (
              <PanelLeftOpen className="size-4" strokeWidth={1.9} />
            ) : (
              <PanelLeftClose className="size-4" strokeWidth={1.9} />
            )}
          </button>
        </div>
      </div>
    </aside>
  );
}
