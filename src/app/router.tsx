import { Route, Routes, useLocation } from "react-router-dom";
import { AnimatePresence, motion } from "motion/react";

import { AiServices } from "@/pages/AiServices";
import { ActivityPage } from "@/pages/Activity";
import { GpuMonitor } from "@/pages/GpuMonitor";
import { Overview } from "@/pages/Overview";
import { QwenCalls } from "@/pages/QwenCalls";
import { SettingsPage } from "@/pages/Settings";

/** 路由表：默认进入 Overview（HashRouter 位于 App 根部，适配 Tauri 的静态资源加载） */
export function AppRouter() {
  return <AnimatedRoutes />;
}

/** 带淡入过渡的路由容器 */
function AnimatedRoutes() {
  const location = useLocation();
  return (
    <AnimatePresence mode="wait" initial={false}>
      <motion.div
        key={location.pathname}
        initial={{ opacity: 0, y: 6 }}
        animate={{ opacity: 1, y: 0 }}
        exit={{ opacity: 0, y: -4 }}
        transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
        className="mx-auto w-full max-w-[1400px] px-5 py-4 lg:px-6 lg:py-5"
      >
        <Routes location={location}>
          <Route path="/" element={<Overview />} />
          <Route path="/gpu" element={<GpuMonitor />} />
          <Route path="/services" element={<AiServices />} />
          <Route path="/calls" element={<QwenCalls />} />
          <Route path="/activity" element={<ActivityPage />} />
          <Route path="/settings" element={<SettingsPage />} />
          <Route path="*" element={<Overview />} />
        </Routes>
      </motion.div>
    </AnimatePresence>
  );
}
