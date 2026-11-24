// Typed wrappers over the settings commands in src-tauri/src/commands/agents.rs.
import { invoke } from "@tauri-apps/api/core";

export type Theme = "dark" | "light";

export interface AppSettings {
  worktreeLocation: string | null;
  /** Where new feature folders go; null is a `features` folder in the home directory. */
  featureLocation: string | null;
  providerPaths: { claudeCode: string | null; codex: string | null; cursor: string | null };
  terminal: { fontFamily: string; fontSize: number };
  /** `quietSeconds` 0 turns quiet detection off; badges show regardless of `enabled`. */
  notifications: { enabled: boolean; bell: boolean; quietSeconds: number };
  appearance: { theme: Theme };
}
/** Validation bounds; the backend owns them (src-tauri/src/domain/mod.rs). */
export interface SettingsLimits {
  fontSizeMin: number;
  fontSizeMax: number;
  quietSecondsMax: number;
}
/** OS-specific defaults and examples from src-tauri/src/platform/info.rs. */
export interface PlatformInfo {
  os: string;
  pathSeparator: string;
  /** Example parent folder, e.g. `C:\Users\me\src` or `/home/me/src`. */
  exampleFolder: string;
  shellExample: string;
  executableHint: string;
  settingsLimits: SettingsLimits;
}

export const getSettings = () => invoke<AppSettings>("get_settings");
/** Returns the settings as saved (trimmed and normalized). */
export const setSettings = (settings: AppSettings) => invoke<AppSettings>("set_settings", { settings });
export const getPlatformInfo = () => invoke<PlatformInfo>("get_platform_info");
