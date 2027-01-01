import type { DiagramOrientation } from "./contracts.js";

export type Theme = "dark" | "light";

const THEME_KEY = "archkeel.studio.theme";
const ORIENTATION_KEY = "archkeel:explore-orientation";

export function safeStorage(kind: "session" | "local"): Storage | null {
  try {
    if (typeof window === "undefined") return null;
    return kind === "session" ? window.sessionStorage : window.localStorage;
  } catch {
    return null;
  }
}

export function loadTheme(): Theme {
  try {
    const saved = safeStorage("local")?.getItem(THEME_KEY);
    if (saved === "dark" || saved === "light") return saved;
  } catch {
    // Storage can be blocked even when the browser exposes it.
  }
  return matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

export function saveTheme(theme: Theme): void {
  try {
    safeStorage("local")?.setItem(THEME_KEY, theme);
  } catch {
    // The selection still applies to this page.
  }
}

export function loadSavedOrientation(scopeId: string): DiagramOrientation {
  try {
    const raw = safeStorage("session")?.getItem(`${ORIENTATION_KEY}:${scopeId}`);
    if (raw === "auto" || raw === "lr" || raw === "tb") return raw;
  } catch {
    // Ignore storage errors when sessionStorage is unavailable.
  }
  return "auto";
}

export function saveOrientation(scopeId: string, orientation: DiagramOrientation): void {
  try {
    safeStorage("session")?.setItem(`${ORIENTATION_KEY}:${scopeId}`, orientation);
  } catch {
    // Ignore storage errors when sessionStorage is unavailable.
  }
}
