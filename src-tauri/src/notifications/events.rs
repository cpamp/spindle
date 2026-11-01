//! Attention reasons and the provider hook payloads that produce them (decisions D35–D37).

use serde::{Deserialize, Serialize};

use crate::domain::SessionId;
pub use crate::domain::{AttentionReason, Strength};

/// Longest provider message kept for display.
const MESSAGE_MAX_CHARS: usize = 200;

/// What the hook helper sends to the app: one JSON object per connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookMessage {
    pub session: SessionId,
    pub reason: AttentionReason,
    pub message: Option<String>,
}

/// A provider event, normalized.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookEvent {
    pub reason: AttentionReason,
    pub message: Option<String>,
}

/// Claude Code hook input (stdin JSON). `Notification` and `Stop` are configured; other events
/// and notification types that don't need the user are ignored.
pub fn parse_claude(input: &[u8]) -> Option<HookEvent> {
    let value: serde_json::Value = serde_json::from_slice(input).ok()?;
    let field = |name: &str| value.get(name).and_then(serde_json::Value::as_str);
    let reason = match field("hook_event_name")? {
        "Stop" => AttentionReason::TurnComplete,
        "Notification" => match field("notification_type")? {
            "permission_prompt" => AttentionReason::Permission,
            "idle_prompt"
            | "elicitation_dialog"
            | "elicitation_url_dialog"
            | "agent_needs_input" => AttentionReason::Input,
            _ => return None,
        },
        _ => return None,
    };
    let message = match reason {
        AttentionReason::TurnComplete => None,
        _ => field("message").and_then(clean),
    };
    Some(HookEvent { reason, message })
}

/// Codex `notify` payload (the program's last argument).
pub fn parse_codex(arg: &str) -> Option<HookEvent> {
    let value: serde_json::Value = serde_json::from_str(arg).ok()?;
    match value.get("type")?.as_str()? {
        "agent-turn-complete" => Some(HookEvent {
            reason: AttentionReason::TurnComplete,
            message: None,
        }),
        _ => None,
    }
}

/// One line, trimmed and shortened; control characters removed.
fn clean(message: &str) -> Option<String> {
    let line: String = message
        .lines()
        .next()?
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let mut short: String = line.chars().take(MESSAGE_MAX_CHARS).collect();
    if line.chars().count() > MESSAGE_MAX_CHARS {
        short.push('…');
    }
    Some(short)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Captured from Claude Code 2.1.316 (`Stop`) and the documented `Notification` example.
    const CLAUDE_STOP: &str = r#"{"session_id":"740c6599-dbd4-49c1-8237-dded5151da9e","transcript_path":"C:\\Users\\u\\.claude\\projects\\p\\740c6599.jsonl","cwd":"C:\\Users\\u\\AppData\\Local\\Temp\\ao-phase5\\claude probe","prompt_id":"f6b863c1-c583-4524-8015-16d8933c7034","permission_mode":"default","effort":{"level":"medium"},"hook_event_name":"Stop","stop_hook_active":false,"last_assistant_message":"ok","background_tasks":[],"session_crons":[]}"#;
    const CLAUDE_PERMISSION: &str = r#"{"session_id":"abc123","transcript_path":"/x.jsonl","cwd":"/w","hook_event_name":"Notification","message":"Claude needs your permission to use Bash","title":"Permission needed","notification_type":"permission_prompt"}"#;
    /// Captured from codex-cli 0.159.2 (`notify` argument).
    const CODEX_TURN: &str = r#"{"type":"agent-turn-complete","thread-id":"01a192b3-7771-79a2-9c00-a853b37b7a96","turn-id":"01a192b3-7e57-7ae1-a0bb-cdf17e5cd6b7","cwd":"C:\\Users\\u\\codex probe","client":"codex_exec","input-messages":["Reply with just the word ok."],"last-assistant-message":"ok"}"#;

    fn claude_notification(kind: &str, message: &str) -> Vec<u8> {
        serde_json::json!({
            "session_id": "s", "hook_event_name": "Notification",
            "notification_type": kind, "message": message,
        })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn claude_stop_is_turn_completion_without_the_assistant_text() {
        assert_eq!(
            parse_claude(CLAUDE_STOP.as_bytes()),
            Some(HookEvent {
                reason: AttentionReason::TurnComplete,
                message: None
            })
        );
    }

    #[test]
    fn claude_permission_prompt_keeps_its_message() {
        assert_eq!(
            parse_claude(CLAUDE_PERMISSION.as_bytes()),
            Some(HookEvent {
                reason: AttentionReason::Permission,
                message: Some("Claude needs your permission to use Bash".into()),
            })
        );
    }

    #[test]
    fn claude_notification_types() {
        for kind in [
            "idle_prompt",
            "elicitation_dialog",
            "elicitation_url_dialog",
            "agent_needs_input",
        ] {
            let event = parse_claude(&claude_notification(kind, "Waiting")).unwrap();
            assert_eq!(event.reason, AttentionReason::Input, "{kind}");
        }
        for kind in [
            "auth_success",
            "elicitation_complete",
            "plugin_notification",
            "new_kind",
        ] {
            assert_eq!(
                parse_claude(&claude_notification(kind, "x")),
                None,
                "{kind}"
            );
        }
    }

    #[test]
    fn claude_ignores_other_events_and_bad_input() {
        let other = br#"{"hook_event_name":"PreToolUse","tool_name":"Bash"}"#;
        assert_eq!(parse_claude(other), None);
        assert_eq!(parse_claude(b"not json"), None);
        assert_eq!(parse_claude(b""), None);
        assert_eq!(parse_claude(br#"{"hook_event_name":"Notification"}"#), None);
        assert_eq!(parse_claude(br#"{"hook_event_name":7}"#), None);
    }

    #[test]
    fn messages_are_one_short_clean_line() {
        let long = "x".repeat(500);
        let event = parse_claude(&claude_notification("permission_prompt", &long)).unwrap();
        let message = event.message.unwrap();
        assert_eq!(message.chars().count(), MESSAGE_MAX_CHARS + 1);
        assert!(message.ends_with('…'));
        let event = parse_claude(&claude_notification(
            "idle_prompt",
            "  first\u{1b}[31m\nsecond",
        ))
        .unwrap();
        assert_eq!(event.message.as_deref(), Some("first[31m"));
        let event = parse_claude(&claude_notification("idle_prompt", "   ")).unwrap();
        assert_eq!(event.message, None);
    }

    #[test]
    fn codex_turn_completion() {
        assert_eq!(
            parse_codex(CODEX_TURN),
            Some(HookEvent {
                reason: AttentionReason::TurnComplete,
                message: None
            })
        );
        assert_eq!(parse_codex(r#"{"type":"approval-requested"}"#), None);
        assert_eq!(parse_codex(r#"{"thread-id":"x"}"#), None);
        assert_eq!(parse_codex("garbage"), None);
    }

    #[test]
    fn hook_events_outrank_fallbacks() {
        assert!(AttentionReason::TurnComplete.strength() > AttentionReason::Bell.strength());
        assert_eq!(AttentionReason::Quiet.strength(), Strength::Fallback);
        assert_eq!(AttentionReason::Permission.strength(), Strength::Hook);
    }

    #[test]
    fn hook_message_round_trips() {
        let message = HookMessage {
            session: 42,
            reason: AttentionReason::Permission,
            message: Some("m".into()),
        };
        let json = serde_json::to_string(&message).unwrap();
        assert_eq!(
            json,
            r#"{"session":42,"reason":"permission","message":"m"}"#
        );
        assert_eq!(serde_json::from_str::<HookMessage>(&json).unwrap(), message);
    }
}
