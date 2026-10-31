//! Bounded per-session output history with absolute byte offsets.

use std::collections::VecDeque;

/// When trimming, look this far for a line boundary to start the history at.
const LINE_SEARCH_LIMIT: usize = 4096;

pub struct Scrollback {
    buf: VecDeque<u8>,
    /// Absolute offset of `buf[0]` in the session's output stream.
    start: u64,
    capacity: usize,
}

impl Scrollback {
    pub fn new(capacity: usize) -> Self {
        Self {
            buf: VecDeque::new(),
            start: 0,
            capacity,
        }
    }

    pub fn start(&self) -> u64 {
        self.start
    }

    pub fn end(&self) -> u64 {
        self.start + self.buf.len() as u64
    }

    pub fn push(&mut self, data: &[u8]) {
        self.buf.extend(data);
        let excess = self.buf.len().saturating_sub(self.capacity);
        if excess == 0 {
            return;
        }
        let cut_at_line_start = self.buf[excess - 1] == b'\n';
        self.drop_front(excess);
        if !cut_at_line_start {
            self.align_to_line_start();
        }
    }

    /// Copies up to `max` bytes starting at absolute offset `from`, clamped to what is held.
    pub fn read(&self, from: u64, max: usize) -> Vec<u8> {
        let from = from.clamp(self.start, self.end());
        let begin = (from - self.start) as usize;
        let len = max.min(self.buf.len() - begin);
        let (a, b) = self.buf.as_slices();
        let mut out = Vec::with_capacity(len);
        if begin < a.len() {
            let take = len.min(a.len() - begin);
            out.extend_from_slice(&a[begin..begin + take]);
            out.extend_from_slice(&b[..len - take]);
        } else {
            let b_begin = begin - a.len();
            out.extend_from_slice(&b[b_begin..b_begin + len]);
        }
        out
    }

    fn drop_front(&mut self, n: usize) {
        self.buf.drain(..n);
        self.start += n as u64;
    }

    /// After a mid-line cut, start history at the next line so replay doesn't begin mid escape sequence
    /// or mid character. Falls back to skipping UTF-8 continuation bytes.
    fn align_to_line_start(&mut self) {
        let window = self.buf.len().min(LINE_SEARCH_LIMIT);
        if let Some(newline) = self.buf.range(..window).position(|&b| b == b'\n') {
            self.drop_front(newline + 1);
            return;
        }
        let continuation = self
            .buf
            .iter()
            .take_while(|&&b| (0x80..0xC0).contains(&b))
            .count();
        self.drop_front(continuation);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_everything_under_capacity() {
        let mut sb = Scrollback::new(100);
        sb.push(b"hello ");
        sb.push(b"world");
        assert_eq!((sb.start(), sb.end()), (0, 11));
        assert_eq!(sb.read(0, 100), b"hello world");
        assert_eq!(sb.read(6, 3), b"wor");
    }

    #[test]
    fn trims_to_line_boundary_and_tracks_offsets() {
        let mut sb = Scrollback::new(10);
        sb.push(b"aaaa\nbbbb\n");
        sb.push(b"cc\ndd");
        // 15 bytes > 10: cut 5 ("aaaa\n"), already on a line start.
        assert_eq!(sb.start(), 5);
        assert_eq!(sb.read(sb.start(), 100), b"bbbb\ncc\ndd");
        sb.push(b"e");
        // Cut 1 byte lands mid-line, so skip to after "bbbb\n".
        assert_eq!(sb.start(), 10);
        assert_eq!(sb.read(0, 100), b"cc\ndde");
        assert_eq!(sb.end(), 16);
    }

    #[test]
    fn oversized_push_keeps_tail() {
        let mut sb = Scrollback::new(4);
        sb.push(b"xy");
        sb.push(b"0123456789");
        assert_eq!(sb.end(), 12);
        assert_eq!(sb.read(0, 100), b"6789");
    }

    #[test]
    fn skips_utf8_continuation_bytes_without_newline() {
        let mut sb = Scrollback::new(4);
        sb.push("é".as_bytes()); // 2 bytes
        sb.push("ab".as_bytes());
        sb.push("é".as_bytes());
        // 6 bytes > 4: cut 2 -> "abé" (4 bytes), starts on a char boundary.
        assert_eq!(String::from_utf8(sb.read(0, 10)).unwrap(), "abé");
        sb.push(b"z");
        assert_eq!(String::from_utf8(sb.read(0, 10)).unwrap(), "béz");
        sb.push(b"q");
        assert_eq!(String::from_utf8(sb.read(0, 10)).unwrap(), "ézq");
        sb.push(b"r");
        // The cut lands inside "é": its continuation byte is skipped too.
        assert_eq!(String::from_utf8(sb.read(0, 10)).unwrap(), "zqr");
    }

    #[test]
    fn read_across_ring_wraparound() {
        let mut sb = Scrollback::new(8);
        for chunk in [b"abc\n", b"def\n", b"ghi\n"] {
            sb.push(chunk);
        }
        assert_eq!(sb.read(sb.start(), 100), b"def\nghi\n");
        assert_eq!(sb.read(sb.start() + 2, 3), b"f\ng");
    }
}
