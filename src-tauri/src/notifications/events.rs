//! Attention reasons and the provider hook payloads that produce them (decisions D35–D37).

use serde::{Deserialize, Serialize};

pub use crate::domain::{AttentionReason, Strength};
use crate::domain::{ProviderId, SessionId, Usage};

/// Longest provider message kept for display.
const MESSAGE_MAX_CHARS: usize = 200;

/// What the hook helper sends to the app: one JSON object per connection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HookMessage {
    pub session: SessionId,
    pub provider: ProviderId,
    #[serde(flatten)]
    pub event: HookEvent,
}

/// Provider lifecycle and attention data. Lifecycle events do not raise attention.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HookEvent {
    pub reason: Option<AttentionReason>,
    pub message: Option<String>,
    pub provider_session_id: Option<String>,
    pub session_start: bool,
    /// The user submitted a prompt: a turn begins (D66).
    #[serde(default)]
    pub turn_started: bool,
    /// Context and plan usage from Claude Code's status line.
    #[serde(default)]
    pub usage: Option<Usage>,
    /// The agent's final message of a finished turn (Claude `Stop`, Codex `notify`), capped at
    /// `LAST_MESSAGE_MAX` bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_message: Option<String>,
    /// The CLI says it is idle at its prompt (Claude `idle_prompt`), not asking a question.
    #[serde(default)]
    pub at_prompt: bool,
}

/// Longer final messages are cut (at a character boundary) and marked.
pub const LAST_MESSAGE_MAX: usize = 256 * 1024;
pub const TRUNCATED_MARK: &str = "\n[… truncated by Agent Organizer]";

fn last_message(value: Option<&str>) -> Option<String> {
    let text = value?;
    if text.trim().is_empty() {
        return None;
    }
    if text.len() <= LAST_MESSAGE_MAX {
        return Some(text.into());
    }
    let mut end = LAST_MESSAGE_MAX;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    Some(format!("{}{TRUNCATED_MARK}", &text[..end]))
}

fn conversation_id(value: Option<&str>) -> Option<String> {
    uuid::Uuid::parse_str(value?)
        .ok()
        .map(|id| id.hyphenated().to_string())
}

/// Lifecycle hooks use the same stdin schema for Claude and Codex.
pub fn parse_session_start(input: &[u8]) -> Option<HookEvent> {
    let value: serde_json::Value = serde_json::from_slice(input).ok()?;
    if value.get("hook_event_name")?.as_str()? != "SessionStart" {
        return None;
    }
    // Ephemeral/internal sessions have no transcript to resume. They may inherit the
    // main process's hooks and environment, so their IDs must never replace the main ID.
    value
        .get("transcript_path")?
        .as_str()
        .filter(|path| !path.trim().is_empty())?;
    Some(HookEvent {
        reason: None,
        message: None,
        provider_session_id: Some(conversation_id(value.get("session_id")?.as_str())?),
        session_start: true,
        turn_started: false,
        usage: None,
        last_message: None,
        at_prompt: false,
    })
}

/// Claude Code hook input (stdin JSON). `Notification`, `Stop`, `SessionStart` and
/// `UserPromptSubmit` are configured; other events
/// and notification types that don't need the user are ignored.
pub fn parse_claude(input: &[u8]) -> Option<HookEvent> {
    let value: serde_json::Value = serde_json::from_slice(input).ok()?;
    let field = |name: &str| value.get(name).and_then(serde_json::Value::as_str);
    match field("hook_event_name")? {
        "SessionStart" => return parse_session_start(input),
        "UserPromptSubmit" => {
            return Some(HookEvent {
                reason: None,
                message: None,
                provider_session_id: conversation_id(field("session_id")),
                session_start: false,
                turn_started: true,
                usage: None,
                last_message: None,
                at_prompt: false,
            });
        }
        _ => {}
    }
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
    Some(HookEvent {
        reason: Some(reason),
        message,
        provider_session_id: conversation_id(field("session_id")),
        session_start: false,
        turn_started: false,
        usage: None,
        last_message: (reason == AttentionReason::TurnComplete)
            .then(|| last_message(field("last_assistant_message")))
            .flatten(),
        at_prompt: field("notification_type") == Some("idle_prompt"),
    })
}

/// Claude Code status-line input (stdin JSON): context window and plan rate limits.
pub fn parse_claude_status(input: &[u8]) -> Option<HookEvent> {
    let value: serde_json::Value = serde_json::from_slice(input).ok()?;
    let context = value.get("context_window");
    let number = |v: Option<&serde_json::Value>, path: &[&str]| {
        path.iter()
            .try_fold(v?, |v, key| v.get(key))
            .and_then(serde_json::Value::as_f64)
    };
    // Same input-only formula as Claude Code's own `used_percentage`.
    let current = context
        .and_then(|c| c.get("current_usage"))
        .filter(|c| !c.is_null());
    let used = current
        .map(|c| {
            [
                "input_tokens",
                "cache_creation_input_tokens",
                "cache_read_input_tokens",
            ]
            .iter()
            .filter_map(|k| c.get(k).and_then(serde_json::Value::as_u64))
            .sum::<u64>()
        })
        .or_else(|| number(context, &["total_input_tokens"]).map(|n| n as u64));
    let size = number(context, &["context_window_size"]).map(|n| n as u64);
    let percent = number(context, &["used_percentage"]).or_else(|| match (used, size) {
        (Some(u), Some(s)) if s > 0 => Some(u as f64 * 100.0 / s as f64),
        _ => None,
    });
    let limits = value.get("rate_limits");
    Some(HookEvent {
        reason: None,
        message: None,
        provider_session_id: None,
        session_start: false,
        turn_started: false,
        usage: Some(Usage {
            context_used: used,
            context_size: size,
            context_percent: percent,
            five_hour_percent: number(limits, &["five_hour", "used_percentage"]),
            seven_day_percent: number(limits, &["seven_day", "used_percentage"]),
        }),
        last_message: None,
        at_prompt: false,
    })
}

/// Codex `notify` payload (the program's last argument).
pub fn parse_codex(arg: &str) -> Option<HookEvent> {
    let value: serde_json::Value = serde_json::from_str(arg).ok()?;
    match value.get("type")?.as_str()? {
        "agent-turn-complete" => Some(HookEvent {
            reason: Some(AttentionReason::TurnComplete),
            message: None,
            provider_session_id: conversation_id(
                value.get("thread-id").and_then(serde_json::Value::as_str),
            ),
            session_start: false,
            turn_started: false,
            usage: None,
            last_message: last_message(
                value
                    .get("last-assistant-message")
                    .and_then(serde_json::Value::as_str),
            ),
            at_prompt: false,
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
    fn claude_stop_is_turn_completion_with_the_final_message() {
        // The final message is the organizer's turn result (D70); it is never a notification.
        assert_eq!(
            parse_claude(CLAUDE_STOP.as_bytes()),
            Some(HookEvent {
                reason: Some(AttentionReason::TurnComplete),
                message: None,
                provider_session_id: Some("740c6599-dbd4-49c1-8237-dded5151da9e".into()),
                session_start: false,
                turn_started: false,
                usage: None,
                last_message: Some("ok".into()),
                at_prompt: false,
            })
        );
    }

    #[test]
    fn claude_permission_prompt_keeps_its_message() {
        assert_eq!(
            parse_claude(CLAUDE_PERMISSION.as_bytes()),
            Some(HookEvent {
                reason: Some(AttentionReason::Permission),
                message: Some("Claude needs your permission to use Bash".into()),
                provider_session_id: None,
                session_start: false,
                turn_started: false,
                usage: None,
                last_message: None,
                at_prompt: false,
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
            assert_eq!(event.reason, Some(AttentionReason::Input), "{kind}");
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
    fn claude_prompt_submit_starts_a_turn_without_attention() {
        let input = br#"{"session_id":"740c6599-dbd4-49c1-8237-dded5151da9e","transcript_path":"/x.jsonl","hook_event_name":"UserPromptSubmit","prompt":"secret text"}"#;
        assert_eq!(
            parse_claude(input),
            Some(HookEvent {
                reason: None,
                message: None,
                provider_session_id: Some("740c6599-dbd4-49c1-8237-dded5151da9e".into()),
                session_start: false,
                turn_started: true,
                usage: None,
                last_message: None,
                at_prompt: false,
            })
        );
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
                reason: Some(AttentionReason::TurnComplete),
                message: None,
                provider_session_id: Some("01a192b3-7771-79a2-9c00-a853b37b7a96".into()),
                session_start: false,
                turn_started: false,
                usage: None,
                last_message: Some("ok".into()),
                at_prompt: false,
            })
        );
        assert_eq!(parse_codex(r#"{"type":"approval-requested"}"#), None);
        assert_eq!(parse_codex(r#"{"thread-id":"x"}"#), None);
        assert_eq!(parse_codex("garbage"), None);
    }

    #[test]
    fn session_start_reports_valid_ids_without_attention() {
        let id = "740c6599-dbd4-49c1-8237-dded5151da9e";
        for source in ["startup", "clear", "resume", "fork", "compact"] {
            let input = serde_json::json!({"hook_event_name":"SessionStart", "source":source, "session_id":id, "transcript_path":"/saved/conversation.jsonl"}).to_string();
            let event = parse_session_start(input.as_bytes()).unwrap();
            assert_eq!(event.provider_session_id.as_deref(), Some(id));
            assert!(event.session_start);
            assert_eq!(event.reason, None);
            assert_eq!(parse_claude(input.as_bytes()), Some(event));
        }
        assert_eq!(
            parse_session_start(br#"{"hook_event_name":"SessionStart","session_id":"not-a-uuid"}"#),
            None
        );
        assert_eq!(
            parse_session_start(br#"{"hook_event_name":"SessionStart"}"#),
            None
        );
    }

    #[test]
    fn ephemeral_session_start_cannot_supply_a_resume_id() {
        for path in [
            serde_json::Value::Null,
            serde_json::json!(""),
            serde_json::json!("   "),
        ] {
            let input = serde_json::json!({
                "hook_event_name":"SessionStart", "source":"startup",
                "session_id":"01a1ae20-204a-75b1-b982-8f51268529d9", "transcript_path":path,
            })
            .to_string();
            assert_eq!(parse_session_start(input.as_bytes()), None);
            assert_eq!(parse_claude(input.as_bytes()), None);
        }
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
            provider: ProviderId::ClaudeCode,
            event: HookEvent {
                reason: Some(AttentionReason::Permission),
                message: Some("m".into()),
                provider_session_id: None,
                session_start: false,
                turn_started: false,
                usage: None,
                last_message: None,
                at_prompt: false,
            },
        };
        let json = serde_json::to_string(&message).unwrap();
        assert_eq!(
            json,
            r#"{"session":42,"provider":"claude_code","reason":"permission","message":"m","provider_session_id":null,"session_start":false,"turn_started":false,"usage":null,"at_prompt":false}"#
        );
        assert_eq!(serde_json::from_str::<HookMessage>(&json).unwrap(), message);
    }

    #[test]
    fn status_line_reports_context_and_limits() {
        let input = serde_json::json!({
            "context_window": {
                "total_input_tokens": 1,
                "context_window_size": 200000,
                "used_percentage": 8,
                "current_usage": {
                    "input_tokens": 8500,
                    "output_tokens": 1200,
                    "cache_creation_input_tokens": 5000,
                    "cache_read_input_tokens": 2000
                }
            },
            "rate_limits": {
                "five_hour": { "used_percentage": 23.5, "resets_at": 1 },
                "seven_day": { "used_percentage": 41.2, "resets_at": 2 }
            }
        })
        .to_string();
        let usage = parse_claude_status(input.as_bytes())
            .unwrap()
            .usage
            .unwrap();
        assert_eq!(
            usage,
            Usage {
                context_used: Some(15500),
                context_size: Some(200000),
                context_percent: Some(8.0),
                five_hour_percent: Some(23.5),
                seven_day_percent: Some(41.2),
            }
        );
    }

    #[test]
    fn status_line_fields_may_be_absent() {
        // Before the first API response, and for API-key accounts without plan limits.
        let input = r#"{"context_window":{"context_window_size":1000000,"current_usage":null,"used_percentage":null}}"#;
        let usage = parse_claude_status(input.as_bytes())
            .unwrap()
            .usage
            .unwrap();
        assert_eq!(
            usage,
            Usage {
                context_size: Some(1000000),
                ..Usage::default()
            }
        );
    }

    #[test]
    fn finished_turns_carry_the_final_message() {
        let stop = parse_claude(CLAUDE_STOP.as_bytes()).unwrap();
        assert_eq!(stop.last_message.as_deref(), Some("ok"));
        let codex = parse_codex(CODEX_TURN).unwrap();
        assert_eq!(codex.last_message.as_deref(), Some("ok"));
        let long = "é".repeat(LAST_MESSAGE_MAX);
        let input = serde_json::json!({"type":"agent-turn-complete","last-assistant-message":long})
            .to_string();
        let cut = parse_codex(&input).unwrap().last_message.unwrap();
        assert!(cut.ends_with(TRUNCATED_MARK));
        assert!(cut.len() <= LAST_MESSAGE_MAX + TRUNCATED_MARK.len());
        let blank = serde_json::json!({"type":"agent-turn-complete","last-assistant-message":"  "})
            .to_string();
        assert_eq!(parse_codex(&blank).unwrap().last_message, None);
        // Only the idle reminder means "at the prompt"; questions don't.
        assert!(
            parse_claude(&claude_notification("idle_prompt", "Claude is waiting"))
                .unwrap()
                .at_prompt
        );
        assert!(
            !parse_claude(&claude_notification("elicitation_dialog", "Pick one"))
                .unwrap()
                .at_prompt
        );
        assert_eq!(
            parse_claude(&claude_notification("permission_prompt", "Bash"))
                .unwrap()
                .last_message,
            None
        );
    }
}
