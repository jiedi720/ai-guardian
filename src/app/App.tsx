import { HashRouter } from "react-router-dom";
import { MotionConfig } from "motion/react";

import { AppRouter } from "@/app/router";
import { Sidebar } from "@/components/layout/Sidebar";
import { DashboardProvider, useDashboard } from "@/hooks/useDashboard";

/** 应用外壳：Sidebar + 可滚动 Main Content，并按设置控制全局动效 */
function Shell() {
  const { settings } = useDashboard();
  return (
    <MotionConfig reducedMotion={settings.animations ? "user" : "always"}>
      <div className="flex h-screen w-screen overflow-hidden">
        <Sidebar />
        <main className="relative min-w-0 flex-1 overflow-y-auto overflow-x-hidden">
          <AppRouter />
        </main>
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
