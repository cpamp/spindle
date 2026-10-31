use std::sync::Arc;

use serde::Deserialize;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, State};

use super::user_error;
use crate::agents::providers::LaunchRequest;
use crate::agents::{CreateSession, SessionManager};
use crate::domain::{ProviderId, SessionId, SessionInfo};
use crate::terminal::{AttachInfo, OutputSink, TermSize};

type CommandResult<T> = Result<T, String>;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewSession {
    executable: String,
    args: Vec<String>,
    cwd: String,
    title: Option<String>,
    cols: u16,
    rows: u16,
}

struct ChannelSink(Channel<InvokeResponseBody>);

impl OutputSink for ChannelSink {
    fn send(&self, frame: Vec<u8>) -> bool {
        self.0.send(InvokeResponseBody::Raw(frame)).is_ok()
    }
}

#[tauri::command]
pub async fn create_session(
    manager: State<'_, SessionManager>,
    request: NewSession,
) -> CommandResult<SessionInfo> {
    manager
        .create(CreateSession {
            provider: ProviderId::Custom,
            title: request.title,
            launch: LaunchRequest {
                executable: Some(request.executable),
                args: request.args,
                cwd: request.cwd.trim().into(),
                env: Vec::new(),
            },
            size: TermSize {
                cols: request.cols,
                rows: request.rows,
            },
        })
        .map_err(user_error)
}

#[tauri::command]
pub async fn list_sessions(manager: State<'_, SessionManager>) -> CommandResult<Vec<SessionInfo>> {
    Ok(manager.list())
}

#[tauri::command]
pub async fn attach_session(
    manager: State<'_, SessionManager>,
    id: SessionId,
    on_output: Channel<InvokeResponseBody>,
) -> CommandResult<AttachInfo> {
    manager
        .attach(id, Arc::new(ChannelSink(on_output)))
        .map_err(user_error)
}

#[tauri::command]
pub async fn detach_session(
    manager: State<'_, SessionManager>,
    id: SessionId,
    subscriber: u64,
) -> CommandResult<()> {
    manager.detach(id, subscriber).map_err(user_error)
}

#[tauri::command]
pub async fn ack_output(
    manager: State<'_, SessionManager>,
    id: SessionId,
    subscriber: u64,
    offset: u64,
) -> CommandResult<()> {
    manager.ack(id, subscriber, offset).map_err(user_error)
}

#[tauri::command]
pub async fn write_input(
    manager: State<'_, SessionManager>,
    id: SessionId,
    data: String,
) -> CommandResult<()> {
    manager.write(id, data.into_bytes()).map_err(user_error)
}

/// For xterm.js `onBinary` input (non-UTF-8 mouse reports).
#[tauri::command]
pub async fn write_input_bytes(
    manager: State<'_, SessionManager>,
    id: SessionId,
    data: Vec<u8>,
) -> CommandResult<()> {
    manager.write(id, data).map_err(user_error)
}

#[tauri::command]
pub async fn resize_session(
    manager: State<'_, SessionManager>,
    id: SessionId,
    cols: u16,
    rows: u16,
) -> CommandResult<()> {
    manager
        .resize(id, TermSize { cols, rows })
        .map_err(user_error)
}

#[tauri::command]
pub async fn stop_session(manager: State<'_, SessionManager>, id: SessionId) -> CommandResult<()> {
    manager.stop(id).map_err(user_error)
}

#[tauri::command]
pub async fn close_session(manager: State<'_, SessionManager>, id: SessionId) -> CommandResult<()> {
    manager.close(id).map_err(user_error)
}

/// Stops every session, then exits. The frontend asks for confirmation first.
#[tauri::command]
pub async fn quit_app(app: AppHandle, manager: State<'_, SessionManager>) -> CommandResult<()> {
    let manager = manager.inner().clone();
    tauri::async_runtime::spawn_blocking(move || manager.shutdown())
        .await
        .map_err(user_error)?;
    app.exit(0);
    Ok(())
}
