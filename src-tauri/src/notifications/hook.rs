//! `agent-organizer attention-hook <claude|codex> [payload]`: run by a provider hook inside a
//! session, forwards the event to the app over local IPC (decisions D35). It never fails the
//! provider: it always exits 0 and prints nothing.

use std::ffi::OsString;
use std::io::Read;

use super::events::{self, HookEvent, HookMessage};
use crate::domain::ProviderId;
use crate::platform::ipc;

pub const SUBCOMMAND: &str = "attention-hook";
/// Set on every session: where the app listens, and which session this is.
pub const ENDPOINT_VAR: &str = "AGENT_ORGANIZER_ENDPOINT";
pub const SESSION_VAR: &str = "AGENT_ORGANIZER_SESSION";
/// Claude Code's stdin payload includes the last assistant message; cap what we read.
const STDIN_MAX: u64 = 16 * 1024 * 1024;

/// Runs the helper when the command line asks for it; returns the exit code.
pub fn run_if_requested() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    let subcommand = args.next()?;
    if subcommand == super::status_line::SUBCOMMAND {
        super::status_line::run();
        return Some(0);
    }
    if subcommand != SUBCOMMAND {
        return None;
    }
    let rest: Vec<OsString> = args.collect();
    // Errors are dropped on purpose: a hook failure must not disturb the provider CLI.
    let _ = forward(&rest);
    Some(0)
}

fn forward(args: &[OsString]) -> Option<()> {
    let provider_name = args.first()?.to_str()?;
    let provider = if provider_name == "claude" {
        ProviderId::ClaudeCode
    } else {
        ProviderId::Codex
    };
    let event = match provider_name {
        "claude" | "codex-session" => {
            let mut input = Vec::new();
            std::io::stdin()
                .take(STDIN_MAX)
                .read_to_end(&mut input)
                .ok()?;
            if provider_name == "claude" {
                events::parse_claude(&input)
            } else {
                events::parse_session_start(&input)
            }
        }
        // Codex appends the JSON payload as the last argument.
        "codex" => events::parse_codex(args.last()?.to_str()?),
        _ => None,
    }?;
    let endpoint = std::env::var(ENDPOINT_VAR).ok()?;
    let session = std::env::var(SESSION_VAR).ok()?.parse().ok()?;
    ipc::send(&endpoint, &message(session, provider, event)).ok()
}

pub fn message(session: u64, provider: ProviderId, event: HookEvent) -> Vec<u8> {
    serde_json::to_vec(&HookMessage {
        session,
        provider,
        event,
    })
    .expect("hook messages serialize")
}
