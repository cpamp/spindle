//! Binary frames sent to the frontend over a Tauri channel.
//!
//! Layout: `[kind: u8][offset: u64 little-endian][payload]`. Offsets are absolute byte positions
//! in the session's output stream.

pub const HEADER_LEN: usize = 9;

/// Output bytes starting at `offset`.
pub const KIND_DATA: u8 = 0;
/// The view fell behind the scrollback: clear the terminal. `offset` is the replay end, i.e.
/// output below it is history being replayed.
pub const KIND_RESET: u8 = 1;

pub fn data(offset: u64, payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(HEADER_LEN + payload.len());
    frame.push(KIND_DATA);
    frame.extend_from_slice(&offset.to_le_bytes());
    frame.extend_from_slice(payload);
    frame
}

pub fn reset(replay_end: u64) -> Vec<u8> {
    let mut frame = Vec::with_capacity(HEADER_LEN);
    frame.push(KIND_RESET);
    frame.extend_from_slice(&replay_end.to_le_bytes());
    frame
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_frame_layout() {
        let frame = data(0x0102, b"hi");
        assert_eq!(frame, [0, 2, 1, 0, 0, 0, 0, 0, 0, b'h', b'i']);
    }

    #[test]
    fn reset_frame_layout() {
        assert_eq!(reset(7), [1, 7, 0, 0, 0, 0, 0, 0, 0]);
    }
}
