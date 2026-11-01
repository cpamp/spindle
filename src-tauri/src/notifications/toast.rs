//! OS notifications with click activation (decisions D40). Windows only for now; other
//! platforms rely on the sidebar badges (Spec §12).

/// Shows a notification; `on_click` runs (on a system thread) when the user clicks it.
#[cfg(windows)]
pub fn show(
    identifier: &str,
    title: &str,
    body: &str,
    on_click: impl Fn() + Send + 'static,
) -> Result<(), String> {
    use tauri_winrt_notification::Toast;

    Toast::new(&app_user_model_id(identifier))
        .title(title)
        .text1(body)
        .on_activated(move |_action| {
            on_click();
            Ok(())
        })
        .show()
        .map_err(|e| e.to_string())
}

#[cfg(not(windows))]
pub fn show(
    _identifier: &str,
    _title: &str,
    _body: &str,
    _on_click: impl Fn() + Send + 'static,
) -> Result<(), String> {
    Err("OS notifications are only implemented on Windows".into())
}

/// An unpackaged development build has no registered AppUserModelID; like
/// `tauri-plugin-notification`, borrow PowerShell's there and use the bundle identifier otherwise.
#[cfg(windows)]
fn app_user_model_id(identifier: &str) -> String {
    let dev = std::env::current_exe().ok().is_some_and(|exe| {
        exe.parent()
            .is_some_and(|dir| dir.ends_with(r"target\debug") || dir.ends_with(r"target\release"))
    });
    if dev {
        tauri_winrt_notification::Toast::POWERSHELL_APP_ID.into()
    } else {
        identifier.into()
    }
}
