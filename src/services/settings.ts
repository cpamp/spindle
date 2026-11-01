// Typed wrappers over the settings commands in src-tauri/src/commands/agents.rs.
import { invoke } from "@tauri-apps/api/core";

export interface AppSettings {
  worktreeLocation: string | null;
  providerPaths: { claudeCode: string | null; codex: string | null };
  terminal: { fontFamily: string; fontSize: number };
  /** `quietSeconds` 0 turns quiet detection off; badges show regardless of `enabled`. */
  notifications: { enabled: boolean; bell: boolean; quietSeconds: number };
}
export const FONT_SIZE_MIN = 6;
export const FONT_SIZE_MAX = 40;
export const QUIET_SECONDS_MAX = 3600;

export const getSettings = () => invoke<AppSettings>("get_settings");
/** Returns the settings as saved (trimmed and normalized). */
export const setSettings = (settings: AppSettings) => invoke<AppSettings>("set_settings", { settings });
