//! Terminal bytes ↔ plain text for the organizer: readable text from another agent's output, and
//! prompt text that is safe to paste into a terminal.

/// Plain text from terminal output: escape sequences removed, cursor moves approximated so words
/// and lines stay apart, other control characters dropped. Best effort: a full-screen redraw
/// still reads as repeated fragments.
pub fn strip_terminal(bytes: &[u8]) -> String {
    let input = String::from_utf8_lossy(bytes);
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.next() {
                Some('[') => csi(&mut chars, &mut out),
                // OSC, DCS, SOS, PM, APC: a string ended by BEL or ST.
                Some(']' | 'P' | 'X' | '^' | '_') => skip_string(&mut chars),
                // Intermediates, then a final byte (charset selection and the like).
                Some(' '..='/') => {
                    while chars.next_if(|c| matches!(c, ' '..='/')).is_some() {}
                    chars.next();
                }
                Some(_) | None => {}
            },
            '\u{9b}' => csi(&mut chars, &mut out),
            '\u{9d}' | '\u{90}' | '\u{98}' | '\u{9e}' | '\u{9f}' => skip_string(&mut chars),
            '\r' => {
                if chars.peek() != Some(&'\n') {
                    out.push('\n');
                }
            }
            '\n' | '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    tidy(&out)
}

fn csi(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, out: &mut String) {
    let mut params = String::new();
    for c in chars.by_ref() {
        match c {
            '\u{40}'..='\u{7e}' => {
                let n = params
                    .split(';')
                    .next()
                    .and_then(|p| p.parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, 200);
                match c {
                    // Cursor forward: TUIs use it between words.
                    'C' => out.extend(std::iter::repeat_n(' ', n)),
                    // Cursor to another line: start a new one.
                    'A' | 'B' | 'E' | 'F' | 'H' | 'f' | 'd' => out.push('\n'),
                    _ => {}
                }
                return;
            }
            c if c.is_control() && c != '\u{7f}' => return,
            c => params.push(c),
        }
    }
}

fn skip_string(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    while let Some(c) = chars.next() {
        match c {
            '\u{7}' | '\u{9c}' => return,
            '\u{1b}' if chars.peek() == Some(&'\\') => {
                chars.next();
                return;
            }
            _ => {}
        }
    }
}

/// Trailing spaces trimmed; runs of blank lines collapsed to one.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut blank = 0;
    for line in text.split('\n') {
        let line = line.trim_end();
        if line.is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.truncate(out.trim_end_matches('\n').len());
    out
}

/// At most `max` bytes of `text`, cut at a character boundary; and whether it was cut.
pub fn truncate(text: &str, max: usize) -> (&str, bool) {
    if text.len() <= max {
        return (text, false);
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (&text[..end], true)
}

/// Prompt text for a bracketed paste: line breaks normalized to `\n`, tabs kept, every other
/// control character (including ESC, so the text can't end the paste early) removed.
pub fn sanitize_prompt(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|&c| c == '\n' || c == '\t' || !c.is_control())
        .collect()
}

/// The bytes that type `prompt` as one bracketed paste and submit it.
pub fn paste_and_submit(prompt: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(prompt.len() + 13);
    bytes.extend_from_slice(b"\x1b[200~");
    bytes.extend_from_slice(sanitize_prompt(prompt).as_bytes());
    bytes.extend_from_slice(b"\x1b[201~\r");
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_colors_titles_and_modes() {
        let raw = b"\x1b]0;title\x07\x1b[?2004h\x1b[1;32mgreen\x1b[0m text\r\nnext\x1b(B line \x1b]8;;http://x\x1b\\link\x1b]8;;\x1b\\";
        assert_eq!(strip_terminal(raw), "green text\nnext line link");
    }

    #[test]
    fn approximates_cursor_moves() {
        assert_eq!(strip_terminal(b"a\x1b[3Cb\x1b[Cc"), "a   b c");
        assert_eq!(
            strip_terminal(b"one\x1b[2;1Htwo\x1b[Athree"),
            "one\ntwo\nthree"
        );
        assert_eq!(strip_terminal(b"spin\rdone"), "spin\ndone");
    }

    #[test]
    fn drops_controls_and_collapses_blank_lines() {
        assert_eq!(
            strip_terminal(b"a\x07\x08b  \n\n\n\n c\t1\x00\n\n"),
            "ab\n\n c\t1"
        );
        // Invalid UTF-8 and a sequence cut off at the end don't panic.
        assert_eq!(strip_terminal(b"ok \xff\x1b[12"), "ok \u{fffd}");
        assert_eq!(strip_terminal(b"\x1b"), "");
        assert_eq!(strip_terminal("é\u{9b}31mx".as_bytes()), "éx");
    }

    #[test]
    fn truncates_at_character_boundaries() {
        assert_eq!(truncate("abc", 3), ("abc", false));
        assert_eq!(truncate("abcd", 3), ("abc", true));
        assert_eq!(truncate("aé", 2), ("a", true));
    }

    #[test]
    fn prompts_cannot_escape_the_paste() {
        let hostile = "line 1\r\nline 2\x1b[201~\rrm -rf /\x03\u{9b}x\ttab";
        assert_eq!(
            sanitize_prompt(hostile),
            "line 1\nline 2[201~\nrm -rf /x\ttab"
        );
        let bytes = paste_and_submit(hostile);
        assert!(bytes.starts_with(b"\x1b[200~"));
        assert!(bytes.ends_with(b"\x1b[201~\r"));
        assert_eq!(bytes.iter().filter(|&&b| b == 0x1b).count(), 2);
        assert_eq!(bytes.iter().filter(|&&b| b == b'\r').count(), 1);
    }
}
