//! Finds terminal bells (BEL, 0x07) in PTY output (decisions D38).
//!
//! BEL also terminates OSC strings (`ESC ] … BEL`, e.g. window titles), which are not bells.
//! Tracks just enough escape-sequence state, across chunk boundaries, to tell them apart.

const BEL: u8 = 0x07;
const ESC: u8 = 0x1b;
const CAN: u8 = 0x18;
const SUB: u8 = 0x1a;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum State {
    #[default]
    Ground,
    Escape,
    /// OSC: ends with BEL or ST (`ESC \`).
    Osc,
    OscEscape,
    /// DCS, SOS, PM, APC: end with ST only.
    Text,
    TextEscape,
}

#[derive(Debug, Default)]
pub struct BellDetector {
    state: State,
}

impl BellDetector {
    /// Returns how many bells `data` contains.
    pub fn feed(&mut self, data: &[u8]) -> usize {
        let mut bells = 0;
        for &byte in data {
            self.state = match (self.state, byte) {
                (_, CAN | SUB) => State::Ground,
                (State::Ground, BEL) => {
                    bells += 1;
                    State::Ground
                }
                (State::Ground, ESC) => State::Escape,
                (State::Ground, _) => State::Ground,
                (State::Escape, b']') => State::Osc,
                (State::Escape, b'P' | b'X' | b'^' | b'_') => State::Text,
                (State::Escape, ESC) => State::Escape,
                (State::Escape, _) => State::Ground,
                (State::Osc, BEL) => State::Ground,
                (State::Osc, ESC) => State::OscEscape,
                (State::Osc, _) => State::Osc,
                (State::OscEscape, b'\\') => State::Ground,
                (State::OscEscape, ESC) => State::OscEscape,
                (State::OscEscape, _) => State::Osc,
                (State::Text, ESC) => State::TextEscape,
                (State::Text, _) => State::Text,
                (State::TextEscape, b'\\') => State::Ground,
                (State::TextEscape, ESC) => State::TextEscape,
                (State::TextEscape, _) => State::Text,
            };
        }
        bells
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bells(chunks: &[&[u8]]) -> usize {
        let mut detector = BellDetector::default();
        chunks.iter().map(|c| detector.feed(c)).sum()
    }

    #[test]
    fn plain_bells_count() {
        assert_eq!(bells(&[b"done\x07"]), 1);
        assert_eq!(bells(&[b"\x07a\x07\x07"]), 3);
        assert_eq!(bells(&[b"no bell \x1b[31mred\x1b[0m"]), 0);
    }

    #[test]
    fn osc_terminators_are_not_bells() {
        assert_eq!(bells(&[b"\x1b]0;window title\x07prompt"]), 0);
        assert_eq!(bells(&[b"\x1b]0;title\x1b\\\x07"]), 1);
        assert_eq!(bells(&[b"\x1b]9;notify\x07\x07"]), 1);
        assert_eq!(bells(&[b"\x1b]8;;https://x\x07link\x1b]8;;\x07"]), 0);
    }

    #[test]
    fn state_survives_chunk_boundaries() {
        assert_eq!(bells(&[b"\x1b", b"]0;ti", b"tle", b"\x07", b"\x07"]), 1);
        assert_eq!(bells(&[b"\x1b]0;t\x1b", b"\\", b"\x07"]), 1);
    }

    #[test]
    fn string_sequences_end_only_with_st() {
        assert_eq!(bells(&[b"\x1bPq\x07data\x1b\\\x07"]), 1);
        assert_eq!(bells(&[b"\x1b_apc\x07\x1b\\"]), 0);
    }

    #[test]
    fn cancel_returns_to_ground() {
        assert_eq!(bells(&[b"\x1b]0;abandoned\x18\x07"]), 1);
    }
}
