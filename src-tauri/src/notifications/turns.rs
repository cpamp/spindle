//! Per-session turn state and results, for the organizer (decisions D70). Unlike attention
//! (`attention.rs`), nothing here depends on what the user is looking at: it records what the
//! provider reported, plus what output timing suggests where the provider is silent.
//!
//! ```text
//!   unknown ──(SessionStart / idle reminder)──> ready
//!      │                                          │
//!      └──(prompt sent or turn started)──> working <──(output resumes: inferred)── idle
//!                                          │   ▲  │                                ▲
//!            (permission / question) ──────┘   │  └──(silence: inferred)───────────┘
//!                  waiting_permission          │
//!                  waiting_input ──────────────┘ (turn started / output resumes)
//!                                          │
//!                           (turn finished) └──> turn_complete (+ final message)
//! ```
//! `ready` and `turn_complete` come only from provider events, and only they accept a prompt.
//! `idle` is a guess from 10 s of silence. Pure: callers pass the time.

use std::collections::VecDeque;

use serde::Serialize;

use crate::domain::Activity;

/// Results kept per session, newest last.
pub const RESULTS_KEPT: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnState {
    /// No evidence yet (e.g. a CLI without hooks that hasn't produced output).
    Unknown,
    /// At its prompt and no turn has run yet (or the CLI reminded us it is idle).
    Ready,
    /// A turn is running, or a prompt was just sent.
    Working,
    /// The provider reported a finished turn.
    TurnComplete,
    /// Asking the user to approve something.
    WaitingPermission,
    /// Asking the user a question mid-turn.
    WaitingInput,
    /// Silent for a while without the provider saying the turn finished.
    Idle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnResult {
    /// 1 for the session's first finished turn.
    pub turn: u32,
    pub completed_at_ms: u64,
    pub text: String,
}

/// What `SessionInfo` carries: the state without the results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnSummary {
    pub state: TurnState,
    /// Set by a provider event rather than inferred from output timing.
    pub confirmed: bool,
    pub completed_turns: u32,
    /// The question or permission request, while waiting.
    pub message: Option<String>,
    pub since_ms: u64,
}

#[derive(Debug, Clone)]
pub struct TurnLog {
    state: TurnState,
    confirmed: bool,
    message: Option<String>,
    since_ms: u64,
    completed: u32,
    results: VecDeque<TurnResult>,
}

impl TurnLog {
    /// `prompted`: the launch carries an initial prompt, so a turn is about to start.
    pub fn new(prompted: bool, now_ms: u64) -> Self {
        Self {
            state: if prompted {
                TurnState::Working
            } else {
                TurnState::Unknown
            },
            confirmed: false,
            message: None,
            since_ms: now_ms,
            completed: 0,
            results: VecDeque::new(),
        }
    }

    fn set(
        &mut self,
        state: TurnState,
        confirmed: bool,
        message: Option<String>,
        now_ms: u64,
    ) -> bool {
        let changed = self.state != state || self.confirmed != confirmed || self.message != message;
        if self.state != state {
            self.since_ms = now_ms;
        }
        self.state = state;
        self.confirmed = confirmed;
        self.message = message;
        changed
    }

    /// The CLI started (or resumed) a session and waits at its prompt. Ignored while a turn
    /// is pending, so an initial prompt's turn isn't mistaken for readiness.
    pub fn session_started(&mut self, now_ms: u64) -> bool {
        match self.state {
            TurnState::Unknown | TurnState::Idle => self.set(TurnState::Ready, true, None, now_ms),
            _ => false,
        }
    }

    /// The CLI's idle reminder: it is at its prompt. A finished turn stays finished.
    pub fn at_prompt(&mut self, now_ms: u64) -> bool {
        match self.state {
            TurnState::TurnComplete | TurnState::Ready => false,
            _ => self.set(TurnState::Ready, true, None, now_ms),
        }
    }

    pub fn turn_started(&mut self, now_ms: u64) -> bool {
        self.set(TurnState::Working, true, None, now_ms)
    }

    pub fn turn_finished(&mut self, text: Option<String>, now_ms: u64) -> bool {
        self.completed += 1;
        if let Some(text) = text {
            if self.results.len() == RESULTS_KEPT {
                self.results.pop_front();
            }
            self.results.push_back(TurnResult {
                turn: self.completed,
                completed_at_ms: now_ms,
                text,
            });
        }
        self.set(TurnState::TurnComplete, true, None, now_ms);
        true
    }

    pub fn waiting_permission(&mut self, message: Option<String>, now_ms: u64) -> bool {
        self.set(TurnState::WaitingPermission, true, message, now_ms)
    }

    pub fn waiting_input(&mut self, message: Option<String>, now_ms: u64) -> bool {
        self.set(TurnState::WaitingInput, true, message, now_ms)
    }

    /// A prompt was typed for the agent: a turn is pending until the provider says otherwise.
    pub fn prompt_sent(&mut self, now_ms: u64) -> bool {
        self.set(TurnState::Working, false, None, now_ms)
    }

    /// Output timing changed the activity guess (D66). Output resuming ends any wait; silence
    /// only ends a turn nobody reported finishing.
    pub fn inferred(&mut self, activity: Activity, now_ms: u64) -> bool {
        match (activity, self.state) {
            (Activity::Working, TurnState::Working) => false,
            (Activity::Working, _) => self.set(TurnState::Working, false, None, now_ms),
            (Activity::Idle, TurnState::Working) => self.set(TurnState::Idle, false, None, now_ms),
            (Activity::Idle, _) => false,
        }
    }

    /// Only a provider-confirmed prompt accepts more input.
    pub fn ready_for_prompt(&self) -> bool {
        matches!(self.state, TurnState::Ready | TurnState::TurnComplete)
    }

    pub fn state(&self) -> TurnState {
        self.state
    }

    pub fn summary(&self) -> TurnSummary {
        TurnSummary {
            state: self.state,
            confirmed: self.confirmed,
            completed_turns: self.completed,
            message: self.message.clone(),
            since_ms: self.since_ms,
        }
    }

    /// The newest `count` results, oldest first.
    pub fn results(&self, count: usize) -> Vec<TurnResult> {
        let skip = self.results.len().saturating_sub(count);
        self.results.iter().skip(skip).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TurnState::*;

    #[test]
    fn a_prompted_launch_is_working_until_the_turn_finishes() {
        let mut t = TurnLog::new(true, 0);
        assert_eq!(t.state(), Working);
        assert!(!t.summary().confirmed);
        // SessionStart arrives before the initial prompt's turn starts.
        assert!(!t.session_started(1));
        assert_eq!(t.state(), Working);
        assert!(!t.ready_for_prompt());
        t.turn_started(2);
        t.turn_finished(Some("done".into()), 3);
        assert_eq!(t.state(), TurnComplete);
        assert!(t.ready_for_prompt());
        let summary = t.summary();
        assert_eq!(
            (summary.completed_turns, summary.confirmed, summary.since_ms),
            (1, true, 3)
        );
        assert_eq!(
            t.results(5),
            vec![TurnResult {
                turn: 1,
                completed_at_ms: 3,
                text: "done".into()
            }]
        );
    }

    #[test]
    fn an_unprompted_launch_becomes_ready_from_the_provider_only() {
        let mut t = TurnLog::new(false, 0);
        assert_eq!(t.state(), Unknown);
        // Silence alone never makes it ready.
        assert!(!t.inferred(Activity::Idle, 1));
        assert!(!t.ready_for_prompt());
        assert!(t.session_started(2));
        assert_eq!(t.state(), Ready);
        assert!(t.ready_for_prompt());
    }

    #[test]
    fn a_sent_prompt_is_pending_until_reported() {
        let mut t = TurnLog::new(false, 0);
        t.session_started(1);
        t.prompt_sent(2);
        assert_eq!(t.state(), Working);
        assert!(!t.ready_for_prompt());
        // The idle reminder doesn't clear a finished turn, but does follow a silent one.
        t.inferred(Activity::Idle, 12);
        assert_eq!(t.state(), Idle);
        assert!(!t.ready_for_prompt());
        t.at_prompt(70);
        assert_eq!(t.state(), Ready);
        t.turn_finished(None, 80);
        assert!(!t.at_prompt(140));
        assert_eq!(t.state(), TurnComplete);
        assert!(t.results(5).is_empty(), "no message, no result");
        assert_eq!(t.summary().completed_turns, 1);
    }

    #[test]
    fn waits_end_when_output_resumes_or_the_turn_moves_on() {
        let mut t = TurnLog::new(true, 0);
        t.turn_started(1);
        t.waiting_permission(Some("Bash".into()), 2);
        assert_eq!(t.summary().message.as_deref(), Some("Bash"));
        assert!(!t.ready_for_prompt());
        t.inferred(Activity::Working, 3);
        assert_eq!((t.state(), t.summary().confirmed), (Working, false));
        assert_eq!(t.summary().message, None);
        t.waiting_input(Some("Which file?".into()), 4);
        assert_eq!(t.state(), WaitingInput);
        // Silence doesn't end a wait: the agent is still asking.
        assert!(!t.inferred(Activity::Idle, 20));
        t.turn_finished(Some("ok".into()), 30);
        // Output after a finished turn (a user-typed prompt in a CLI without a turn-start hook).
        t.inferred(Activity::Working, 31);
        assert_eq!(t.state(), Working);
        assert!(!t.ready_for_prompt());
    }

    #[test]
    fn keeps_the_newest_results() {
        let mut t = TurnLog::new(false, 0);
        for n in 1..=12u64 {
            t.turn_finished(Some(format!("r{n}")), n);
        }
        let all = t.results(100);
        assert_eq!(all.len(), RESULTS_KEPT);
        assert_eq!(all.first().unwrap().turn, 3);
        assert_eq!(
            t.results(2)
                .iter()
                .map(|r| r.text.as_str())
                .collect::<Vec<_>>(),
            ["r11", "r12"]
        );
    }
}
