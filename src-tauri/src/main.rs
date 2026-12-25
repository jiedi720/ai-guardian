//! AI-Guardian 桌面应用入口（Windows 下不弹出控制台窗口）。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    ai_guardian_lib::run();
}
