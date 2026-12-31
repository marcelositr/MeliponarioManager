export type ThemeMode = "light" | "dark" | "system";
export type ResolvedTheme = "light" | "dark";

export const UI_STORAGE = {
  theme: "meliponario.ui.theme",
  sidebarCollapsed: "meliponario.ui.sidebarCollapsed",
  activeMeliponary: "meliponario.ui.activeMeliponary",
} as const;

export function normalizeTheme(value: string | null): ThemeMode {
  return value === "light" || value === "dark" || value === "system" ? value : "system";
}

export function resolveTheme(mode: ThemeMode, systemPrefersDark: boolean): ResolvedTheme {
  if (mode === "system") return systemPrefersDark ? "dark" : "light";
  return mode;
}

export function normalizeActiveMeliponary(value: string | null, availableIds: readonly string[]): string {
  if (!value || value === "all") return "all";
  return availableIds.includes(value) ? value : "all";
}

export function readSidebarCollapsed(value: string | null): boolean {
  return value === "1";
}

type PreferenceStorage = Pick<Storage, "getItem" | "setItem">;

// Storage may be unavailable or throw (blocked webview storage, quota, private
// mode). Preferences are cosmetic, so failures fall back to defaults instead
// of breaking the first render.
export function readUiPreference(key: string, storage?: PreferenceStorage): string | null {
  try {
    return (storage ?? localStorage).getItem(key);
  } catch {
    return null;
  }
}

export function writeUiPreference(key: string, value: string, storage?: PreferenceStorage): void {
  try {
    (storage ?? localStorage).setItem(key, value);
  } catch {
    // Ignore: the preference simply will not persist.
  }
}
