// Typed wrappers over the settings commands in src-tauri/src/commands/agents.rs.
import { invoke } from "@tauri-apps/api/core";

export interface AppSettings {
  providerPaths: { claudeCode: string | null; codex: string | null };
  terminal: { fontFamily: string; fontSize: number };
}
export const FONT_SIZE_MIN = 6;
export const FONT_SIZE_MAX = 40;

export const getSettings = () => invoke<AppSettings>("get_settings");
/** Returns the settings as saved (trimmed and normalized). */
export const setSettings = (settings: AppSettings) => invoke<AppSettings>("set_settings", { settings });
