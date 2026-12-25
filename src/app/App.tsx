import { HashRouter } from "react-router-dom";
import { MotionConfig } from "motion/react";

import { AppRouter } from "@/app/router";
import { ResizeHandles } from "@/components/layout/ResizeHandles";
import { Sidebar } from "@/components/layout/Sidebar";
import { TitleBar } from "@/components/layout/TitleBar";
import { DashboardProvider, useDashboard } from "@/hooks/useDashboard";

/** 应用外壳：自定义标题栏 + Sidebar + 可滚动 Main Content + 无边框缩放热区 */
function Shell() {
  const { settings } = useDashboard();
  return (
    <MotionConfig reducedMotion={settings.animations ? "user" : "always"}>
      <div className="app-shell flex h-screen w-screen flex-col overflow-hidden">
        <TitleBar />
        <div className="flex min-h-0 flex-1 overflow-hidden">
          <Sidebar />
          <main className="relative min-w-0 flex-1 overflow-y-auto overflow-x-hidden">
            <AppRouter />
          </main>
        </div>
        <ResizeHandles />
      </div>
    </MotionConfig>
  );
}

/** 应用根组件：HashRouter 包裹整个外壳，保证 Sidebar 与页面共享同一路由上下文 */
export function App() {
  return (
    <DashboardProvider>
      <HashRouter>
        <Shell />
      </HashRouter>
    </DashboardProvider>
  );
}
