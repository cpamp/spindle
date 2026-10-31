//! Answers ConPTY's startup cursor-position query.
//!
//! portable-pty creates the pseudoconsole with `PSEUDOCONSOLE_INHERIT_CURSOR`, so ConPTY first
//! writes `ESC[6n` and holds back output until the terminal replies. Sessions must start with no
//! view attached, so the backend answers that first query itself and removes it from the
//! stream (otherwise a later view would answer it a second time). See decisions D6.

const QUERY: &[u8] = b"\x1b[6n";
pub const REPLY: &[u8] = b"\x1b[1;1R";
/// The query comes first; stop looking after this much output.
const SCAN_LIMIT: usize = 4096;

pub struct StartupQueryFilter {
    active: bool,
    scanned: usize,
    /// A possible partial query at the end of the previous chunk.
    held: Vec<u8>,
}

pub struct Filtered {
    pub output: Vec<u8>,
    pub reply: bool,
}

impl StartupQueryFilter {
    pub fn new(active: bool) -> Self {
        Self {
            active,
            scanned: 0,
            held: Vec::new(),
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn filter(&mut self, input: &[u8]) -> Filtered {
        if !self.active {
            return Filtered {
                output: input.to_vec(),
                reply: false,
            };
        }
        let mut data = std::mem::take(&mut self.held);
        data.extend_from_slice(input);
        self.scanned += input.len();

        if let Some(pos) = data.windows(QUERY.len()).position(|w| w == QUERY) {
            self.active = false;
            data.drain(pos..pos + QUERY.len());
            return Filtered {
                output: data,
                reply: true,
            };
        }
        if self.scanned >= SCAN_LIMIT {
            self.active = false;
            return Filtered {
                output: data,
                reply: false,
            };
        }
        let keep = (1..QUERY.len())
            .rev()
            .find(|&n| data.ends_with(&QUERY[..n]))
            .unwrap_or(0);
        self.held = data.split_off(data.len() - keep);
        Filtered {
            output: data,
            reply: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_and_strips_first_query_only() {
        let mut f = StartupQueryFilter::new(true);
        let r = f.filter(b"\x1b[?25l\x1b[6nhello");
        assert!(r.reply);
        assert_eq!(r.output, b"\x1b[?25lhello");
        let r = f.filter(b"\x1b[6n");
        assert!(!r.reply);
        assert_eq!(r.output, b"\x1b[6n");
    }

    #[test]
    fn handles_query_split_across_reads() {
        let mut f = StartupQueryFilter::new(true);
        let r = f.filter(b"ab\x1b[");
        assert!(!r.reply);
        assert_eq!(r.output, b"ab");
        let r = f.filter(b"6ncd");
        assert!(r.reply);
        assert_eq!(r.output, b"cd");
    }

    #[test]
    fn releases_held_bytes_that_were_not_a_query() {
        let mut f = StartupQueryFilter::new(true);
        assert_eq!(f.filter(b"x\x1b").output, b"x");
        let r = f.filter(b"[0m");
        assert!(!r.reply);
        assert_eq!(r.output, b"\x1b[0m");
    }

    #[test]
    fn gives_up_after_scan_limit() {
        let mut f = StartupQueryFilter::new(true);
        f.filter(&vec![b'a'; SCAN_LIMIT]);
        assert!(!f.is_active());
        assert_eq!(f.filter(b"\x1b[6n").output, b"\x1b[6n");
    }

    #[test]
    fn inactive_filter_passes_through() {
        let mut f = StartupQueryFilter::new(false);
        let r = f.filter(b"\x1b[6n");
        assert!(!r.reply);
        assert_eq!(r.output, b"\x1b[6n");
    }
}
