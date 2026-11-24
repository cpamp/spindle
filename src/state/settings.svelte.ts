import { getPlatformInfo, getSettings, setSettings, type AppSettings, type PlatformInfo } from "../services/settings";

/** Shown until the backend's settings (and its per-OS defaults) load. */
const PLACEHOLDER: AppSettings = {
  worktreeLocation: null,
  featureLocation: null,
  providerPaths: { claudeCode: null, codex: null, cursor: null },
  terminal: { fontFamily: "monospace", fontSize: 13 },
  notifications: { enabled: true, bell: true, quietSeconds: 20 },
  appearance: { theme: "dark" },
};

const PLATFORM_PLACEHOLDER: PlatformInfo = {
  os: "",
  pathSeparator: "/",
  exampleFolder: "",
  shellExample: "",
  executableHint: "Full path to the executable, without quotes.",
  settingsLimits: { fontSizeMin: 6, fontSizeMax: 40, quietSecondsMax: 3600 },
};

class SettingsStore {
  settings = $state<AppSettings>(PLACEHOLDER);
  platform = $state<PlatformInfo>(PLATFORM_PLACEHOLDER);

  async load(): Promise<void> {
    [this.settings, this.platform] = await Promise.all([getSettings(), getPlatformInfo()]);
  }

  async save(settings: AppSettings): Promise<void> {
    this.settings = await setSettings(settings);
  }

  /** An example path for a placeholder, e.g. `~/src/<name>` with this OS's separators. */
  examplePath(name: string): string {
    const { exampleFolder, pathSeparator } = this.platform;
    return exampleFolder ? `${exampleFolder}${pathSeparator}${name}` : "";
  }
}

export const settingsStore = new SettingsStore();
