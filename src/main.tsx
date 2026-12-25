import { createRoot } from "react-dom/client";

import { App } from "@/app/App";
import "@/styles/globals.css";

/** 前端入口 */
createRoot(document.getElementById("root") as HTMLElement).render(<App />);
