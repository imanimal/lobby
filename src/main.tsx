import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles/fonts.css";
import "./styles/base.css";
import "./styles/kit.css";
import "./styles/shell.css";
import "./styles/themes/default.css";
import "./styles/lobby.css";
import "./styles/themes/lobby.css";
import "./styles/themes/zzz.css";
import "./styles/themes/zzz-shell.css";
import "./styles/themes/zzz-screens.css";
import "./styles/themes/dot.css";
import "./styles/themes/pocket.css";
import { App } from "./App";
import { BrowserBar } from "./shell/BrowserBar";
import { api } from "./lib/api";
import { start } from "./lib/store";
import { applyTheme } from "./lib/theme";

// the companion browser's bar is this same page in a web view of its own
const meta = (window as unknown as { __TAURI_INTERNALS__?: { metadata?: { currentWebview?: { label?: string } } } }).__TAURI_INTERNALS__?.metadata;
const bar = meta?.currentWebview?.label === "browser-bar";
document.documentElement.toggleAttribute("data-bar", bar);
if (!bar) start();
else {
  void api.settings().then(applyTheme).catch(() => {});
}

// right-clicks without a menu of their own show nothing (not the web view's Back and Reload)
window.addEventListener("contextmenu", (e) => {
  const t = e.target as HTMLElement;
  if (!(t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement)) e.preventDefault();
});

createRoot(document.getElementById("root")!).render(<StrictMode>{bar ? <BrowserBar /> : <App />}</StrictMode>);
