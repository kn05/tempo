import type { AppTheme } from "../types";

export const THEME_STORAGE_KEY = "tempo_theme";

export function normalizeTheme(value: unknown): AppTheme {
  return value === "light" ? "light" : "dark";
}

export function getStoredTheme(): AppTheme {
  if (typeof window === "undefined") return "dark";
  try {
    return normalizeTheme(window.localStorage.getItem(THEME_STORAGE_KEY));
  } catch {
    return "dark";
  }
}

export function applyThemeToDocument(theme: AppTheme): void {
  if (typeof document !== "undefined") {
    document.documentElement.dataset.theme = theme;
  }
  if (typeof window !== "undefined") {
    try {
      window.localStorage.setItem(THEME_STORAGE_KEY, theme);
    } catch {
      // Ignore storage quota errors in restricted contexts.
    }
  }
}
