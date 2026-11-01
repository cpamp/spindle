//! Per-OS defaults and examples shown in the UI, so the frontend never hard-codes one OS.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::domain::{NotificationSettings, TerminalSettings};

/// Terminal font stack: the OS's own monospace fonts first, then generic fallbacks.
pub const DEFAULT_TERMINAL_FONT: &str = if cfg!(windows) {
    r#""Cascadia Mono", "Cascadia Code", Consolas, "Courier New", monospace"#
} else if cfg!(target_os = "macos") {
    r#""SF Mono", Menlo, Monaco, "Courier New", monospace"#
} else {
    r#""DejaVu Sans Mono", "Ubuntu Mono", "Liberation Mono", "Noto Sans Mono", monospace"#
};

/// What a custom agent's executable field should look like on this OS.
const SHELL_EXAMPLE_WINDOWS: &str = "powershell.exe";
const SHELL_FALLBACK_UNIX: &str = "/bin/sh";

const EXECUTABLE_HINT: &str = if cfg!(windows) {
    "Full .exe or .cmd path without quotes."
} else {
    "Full path to the executable, without quotes."
};

/// Folder under the home directory used to build example paths ("~/src/my-project").
const EXAMPLE_PARENT: &str = "src";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsLimits {
    pub font_size_min: u16,
    pub font_size_max: u16,
    pub quiet_seconds_max: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfo {
    /// `std::env::consts::OS`: "windows", "macos", "linux", ...
    pub os: &'static str,
    pub path_separator: char,
    /// A folder to build example paths from, e.g. `C:\Users\me\src` or `/home/me/src`.
    pub example_folder: String,
    pub shell_example: String,
    pub executable_hint: &'static str,
    pub settings_limits: SettingsLimits,
}

pub fn platform_info() -> PlatformInfo {
    PlatformInfo {
        os: std::env::consts::OS,
        path_separator: std::path::MAIN_SEPARATOR,
        example_folder: example_folder(std::env::home_dir().as_deref()),
        shell_example: shell_example(std::env::var_os("SHELL").as_deref().map(Path::new)),
        executable_hint: EXECUTABLE_HINT,
        settings_limits: SettingsLimits {
            font_size_min: *TerminalSettings::FONT_SIZES.start(),
            font_size_max: *TerminalSettings::FONT_SIZES.end(),
            quiet_seconds_max: NotificationSettings::MAX_QUIET_SECONDS,
        },
    }
}

fn example_folder(home: Option<&Path>) -> String {
    let home = home.map(Path::to_path_buf).unwrap_or_else(|| {
        // No home directory: fall back to the filesystem root of this OS.
        PathBuf::from(if cfg!(windows) { r"C:\" } else { "/" })
    });
    home.join(EXAMPLE_PARENT).to_string_lossy().into_owned()
}

fn shell_example(shell: Option<&Path>) -> String {
    if cfg!(windows) {
        return SHELL_EXAMPLE_WINDOWS.into();
    }
    shell
        .filter(|s| !s.as_os_str().is_empty())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| SHELL_FALLBACK_UNIX.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_folder_is_under_home() {
        let home = Path::new(if cfg!(windows) {
            r"C:\Users\me"
        } else {
            "/home/me"
        });
        let folder = example_folder(Some(home));
        assert_eq!(Path::new(&folder), home.join("src"));
    }

    #[test]
    fn example_folder_without_home_uses_root() {
        let folder = example_folder(None);
        assert!(Path::new(&folder).is_absolute());
    }

    #[test]
    fn shell_example_matches_os() {
        if cfg!(windows) {
            assert_eq!(shell_example(None), "powershell.exe");
        } else {
            assert_eq!(shell_example(Some(Path::new("/bin/zsh"))), "/bin/zsh");
            assert_eq!(shell_example(Some(Path::new(""))), "/bin/sh");
            assert_eq!(shell_example(None), "/bin/sh");
        }
    }

    #[test]
    fn limits_mirror_validation() {
        let limits = platform_info().settings_limits;
        assert_eq!(
            limits.font_size_min..=limits.font_size_max,
            TerminalSettings::FONT_SIZES
        );
        assert_eq!(
            limits.quiet_seconds_max,
            NotificationSettings::MAX_QUIET_SECONDS
        );
    }
}
