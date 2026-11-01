import { getSettings, setSettings, type AppSettings } from "../services/settings";

const DEFAULTS: AppSettings = {
  worktreeLocation: null,
  providerPaths: { claudeCode: null, codex: null },
  terminal: {
    fontFamily: '"Cascadia Mono", "Cascadia Code", Consolas, "Courier New", monospace',
    fontSize: 13,
  },
  notifications: { enabled: true, bell: true, quietSeconds: 20 },
};

class SettingsStore {
  settings = $state<AppSettings>(DEFAULTS);

  async load(): Promise<void> {
    this.settings = await getSettings();
  }

  async save(settings: AppSettings): Promise<void> {
    this.settings = await setSettings(settings);
  }
}

export const settingsStore = new SettingsStore();
