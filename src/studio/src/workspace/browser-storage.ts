export type Theme = "dark" | "light";

const THEME_KEY = "archkeel.studio.theme";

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
