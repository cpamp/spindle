//! Per-session working/idle state (decision D66). Pure: callers pass the time, so every
//! transition is unit-testable.
//!
//! Provider hooks give exact edges where they exist (Claude Code `UserPromptSubmit` and `Stop`,
//! Codex `notify`). Output timing fills the gaps: both CLIs animate a spinner or timer while a
//! turn runs and are silent at their prompt. Bytes are timed, never inspected for text.

use std::time::{Duration, Instant};

pub use crate::domain::Activity;

/// Output this soon after input (typing, paste, resize) is taken as the echo of that input.
pub const ECHO_WINDOW: Duration = Duration::from_millis(500);
/// Output in this many of the last `BUSY_WINDOW` ticks means a turn is running.
pub const BUSY_TICKS: u32 = 3;
pub const BUSY_WINDOW: u32 = 4;
/// Silence this long means the agent is back at its prompt (or stopped by an interrupt, which
/// the Claude `Stop` hook doesn't report).
pub const IDLE_AFTER: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub struct ActivityTracker {
    state: Option<Activity>,
    last_input: Option<Instant>,
    last_output: Instant,
    /// Output not explained by input since the last tick.
    unsolicited: bool,
    /// One bit per recent tick, newest lowest: did it see unsolicited output?
    history: u32,
    /// A provider event put it at its prompt (session start or finished turn) and nothing has
    /// started a turn or been sent since. Organizer prompts require it; timing alone never sets it.
    ready: bool,
}

impl ActivityTracker {
    pub fn new(now: Instant) -> Self {
        Self {
            state: None,
            last_input: None,
            last_output: now,
            unsolicited: false,
            history: 0,
            ready: false,
        }
    }

    pub fn current(&self) -> Option<Activity> {
        self.state
    }

    /// Anything the app sends to the terminal, including resizes.
    pub fn input(&mut self, now: Instant) {
        self.last_input = Some(now);
    }

    pub fn output(&mut self, now: Instant) {
        self.last_output = now;
        if self
            .last_input
            .is_none_or(|t| now.saturating_duration_since(t) >= ECHO_WINDOW)
        {
            self.unsolicited = true;
        }
    }

    /// The provider reported a submitted prompt. Returns whether the state changed.
    pub fn turn_started(&mut self, now: Instant) -> bool {
        // The silence timer starts now, so a slow first token doesn't read as idle.
        self.last_output = now;
        self.ready = false;
        self.set(Activity::Working)
    }

    /// The provider reported a finished turn. Returns whether the state changed.
    pub fn turn_finished(&mut self) -> bool {
        // The final redraw shouldn't count toward a new turn.
        self.history = 0;
        self.unsolicited = false;
        self.ready = true;
        self.set(Activity::Idle)
    }

    /// The provider reported a new or resumed session, which waits at its prompt.
    pub fn at_prompt(&mut self) {
        if self.state != Some(Activity::Working) {
            self.ready = true;
        }
    }

    /// A prompt was typed for the agent; it isn't ready for another until a provider event says so.
    pub fn prompt_sent(&mut self) {
        self.ready = false;
    }

    /// Whether a provider event confirmed it is at its prompt, with no turn begun since.
    pub fn ready_for_prompt(&self) -> bool {
        self.ready && self.state != Some(Activity::Working)
    }

    /// Called about once a second. Returns whether the state changed.
    pub fn tick(&mut self, now: Instant) -> bool {
        let mask = (1 << BUSY_WINDOW) - 1;
        self.history = ((self.history << 1) | u32::from(self.unsolicited)) & mask;
        self.unsolicited = false;
        if now.saturating_duration_since(self.last_output) >= IDLE_AFTER {
            return self.set(Activity::Idle);
        }
        if self.history.count_ones() >= BUSY_TICKS {
            return self.set(Activity::Working);
        }
        false
    }

    fn set(&mut self, state: Activity) -> bool {
        let changed = self.state != Some(state);
        self.state = Some(state);
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Activity::*;

    fn ms(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    /// Ticks once a second from `from` to `to` seconds, with spinner output just before each tick.
    fn spin(t: &mut ActivityTracker, start: Instant, from: u64, to: u64) {
        for s in from..=to {
            t.output(ms(start, s * 1000 - 100));
            t.tick(ms(start, s * 1000));
        }
    }

    fn silent(t: &mut ActivityTracker, start: Instant, from: u64, to: u64) {
        for s in from..=to {
            t.tick(ms(start, s * 1000));
        }
    }

    #[test]
    fn unknown_until_there_is_evidence() {
        let start = Instant::now();
        let mut t = ActivityTracker::new(start);
        silent(&mut t, start, 1, 9);
        assert_eq!(t.current(), None);
        silent(&mut t, start, 10, 10);
        assert_eq!(t.current(), Some(Idle));
    }

    #[test]
    fn hooks_set_the_edges() {
        let start = Instant::now();
        let mut t = ActivityTracker::new(start);
        assert!(t.turn_started(start));
        assert!(!t.turn_started(start));
        assert_eq!(t.current(), Some(Working));
        assert!(t.turn_finished());
        assert_eq!(t.current(), Some(Idle));
    }

    #[test]
    fn sustained_unsolicited_output_is_working() {
        let start = Instant::now();
        let mut t = ActivityTracker::new(start);
        spin(&mut t, start, 1, 2);
        assert_eq!(t.current(), None);
        spin(&mut t, start, 3, 3);
        assert_eq!(t.current(), Some(Working));
        // A missed tick in the window doesn't drop it.
        silent(&mut t, start, 4, 4);
        spin(&mut t, start, 5, 6);
        assert_eq!(t.current(), Some(Working));
    }

    #[test]
    fn silence_ends_a_turn_even_without_a_hook() {
        let start = Instant::now();
        let mut t = ActivityTracker::new(start);
        t.turn_started(start);
        spin(&mut t, start, 1, 5);
        silent(&mut t, start, 6, 14);
        assert_eq!(t.current(), Some(Working));
        silent(&mut t, start, 15, 15);
        assert_eq!(t.current(), Some(Idle));
    }

    #[test]
    fn a_slow_first_token_is_not_idle() {
        let start = Instant::now();
        let mut t = ActivityTracker::new(start);
        // Long-silent session, then a prompt is submitted.
        silent(&mut t, start, 1, 60);
        t.turn_started(ms(start, 60_500));
        silent(&mut t, start, 61, 69);
        assert_eq!(t.current(), Some(Working));
    }

    #[test]
    fn typing_echo_is_not_working() {
        let start = Instant::now();
        let mut t = ActivityTracker::new(start);
        t.turn_finished();
        for s in 1..=10 {
            for k in 0..5 {
                let at = s * 1000 + k * 150;
                t.input(ms(start, at));
                t.output(ms(start, at + 5));
            }
            t.tick(ms(start, s * 1000 + 999));
        }
        assert_eq!(t.current(), Some(Idle));
    }

    #[test]
    fn a_final_redraw_after_the_stop_hook_stays_idle() {
        let start = Instant::now();
        let mut t = ActivityTracker::new(start);
        t.turn_started(start);
        spin(&mut t, start, 1, 3);
        t.output(ms(start, 3500));
        t.turn_finished();
        spin(&mut t, start, 4, 5);
        assert_eq!(t.current(), Some(Idle));
    }

    #[test]
    fn only_provider_events_make_it_ready_for_a_prompt() {
        let start = Instant::now();
        let mut t = ActivityTracker::new(start);
        assert!(!t.ready_for_prompt());
        // Silence alone reads as idle but isn't confirmation.
        silent(&mut t, start, 1, 11);
        assert_eq!(t.current(), Some(Idle));
        assert!(!t.ready_for_prompt());
        t.at_prompt();
        assert!(t.ready_for_prompt());
        t.prompt_sent();
        assert!(!t.ready_for_prompt());
        t.turn_started(ms(start, 12_000));
        t.at_prompt();
        assert!(
            !t.ready_for_prompt(),
            "a session start mid-turn doesn't count"
        );
        t.turn_finished();
        assert!(t.ready_for_prompt());
        // Output timing can flip it to working; then it isn't ready, and back at idle it is again.
        spin(&mut t, start, 13, 16);
        assert_eq!(t.current(), Some(Working));
        assert!(!t.ready_for_prompt());
        silent(&mut t, start, 17, 27);
        assert_eq!(t.current(), Some(Idle));
        assert!(t.ready_for_prompt());
        t.turn_started(ms(start, 28_000));
        assert!(!t.ready_for_prompt());
    }
}
