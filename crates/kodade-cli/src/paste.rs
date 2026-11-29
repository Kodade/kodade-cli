use std::{iter::Peekable, str::Chars};

pub const CHUNK_SIZE: usize = 64 * 1024;

pub fn sanitize(text: &str) -> String {
    let normalized = text.replace("\r\n", "\n");
    let mut out = String::with_capacity(normalized.len());
    let mut chars = normalized.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => strip_escape(&mut chars),
            '\n' | '\t' => out.push(c),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

fn strip_escape(chars: &mut Peekable<Chars>) {
    match chars.peek() {
        Some('[') => {
            chars.next();
            for c in chars.by_ref() {
                if ('\x40'..='\x7e').contains(&c) {
                    break;
                }
            }
        }
        Some(']') => {
            chars.next();
            while let Some(c) = chars.next() {
                if c == '\x07' {
                    break;
                }
                if c == '\x1b' {
                    if chars.peek() == Some(&'\\') {
                        chars.next();
                    }
                    break;
                }
            }
        }
        Some(_) => {
            chars.next();
        }
        None => {}
    }
}

pub fn wrap(text: &str, bracketed: bool) -> Vec<u8> {
    if bracketed {
        let mut out = Vec::with_capacity(text.len() + 12);
        out.extend_from_slice(b"\x1b[200~");
        out.extend_from_slice(text.as_bytes());
        out.extend_from_slice(b"\x1b[201~");
        out
    } else {
        text.replace('\n', "\r").into_bytes()
    }
}

pub fn chunks(bytes: &[u8], size: usize) -> Vec<Vec<u8>> {
    if bytes.is_empty() {
        return Vec::new();
    }
    bytes.chunks(size.max(1)).map(<[u8]>::to_vec).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_osc52_attack_and_controls() {
        let attack = "safe\x1b]52;c;ZXZpbA==\x07 text\x00\x07 end";
        assert_eq!(sanitize(attack), "safe text end");
    }

    #[test]
    fn sanitize_strips_csi_and_keeps_tabs_newlines() {
        let input = "a\x1b[2J\tb\r\nc\rd";
        assert_eq!(sanitize(input), "a\tb\ncd");
    }

    #[test]
    fn sanitize_normalizes_crlf() {
        assert_eq!(sanitize("one\r\ntwo\r\n"), "one\ntwo\n");
    }

    #[test]
    fn wrap_brackets_or_translates_newlines() {
        assert_eq!(wrap("hi\nthere", true), b"\x1b[200~hi\nthere\x1b[201~");
        assert_eq!(wrap("hi\nthere", false), b"hi\rthere".to_vec());
    }

    #[test]
    fn chunks_split_a_large_paste() {
        let bytes = vec![b'x'; 200 * 1024];
        let parts = chunks(&bytes, CHUNK_SIZE);
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[0].len(), CHUNK_SIZE);
        assert_eq!(parts[3].len(), 200 * 1024 - 3 * CHUNK_SIZE);
        assert_eq!(parts.iter().map(Vec::len).sum::<usize>(), bytes.len());
        assert!(chunks(&[], CHUNK_SIZE).is_empty());
    }

    #[test]
    fn large_paste_round_trips_through_sanitize() {
        let text = "a".repeat(200 * 1024);
        let clean = sanitize(&text);
        assert_eq!(clean.len(), text.len());
        let wrapped = wrap(&clean, true);
        assert_eq!(chunks(&wrapped, CHUNK_SIZE).len(), 4);
    }
}
