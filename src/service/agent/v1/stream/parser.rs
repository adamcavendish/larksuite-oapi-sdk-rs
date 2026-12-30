use std::time::Duration;

use super::{AgentFailure, StreamEvent};

/// Retain the current line as bytes so a chunk boundary can split a UTF-8 character.
pub(super) struct Parser {
    pub(super) cursor: String,
    pub(super) retry: Option<Duration>,
    limit: usize,
    size: usize,
    first: bool,
    skip_lf: bool,
    line: Vec<u8>,
    data: String,
    event: String,
    id: Option<String>,
}

impl Parser {
    pub(super) fn new(limit: usize, cursor: String) -> Self {
        Self {
            cursor,
            retry: None,
            limit,
            size: 0,
            first: true,
            skip_lf: false,
            line: Vec::new(),
            data: String::new(),
            event: String::new(),
            id: None,
        }
    }

    pub(super) fn push(&mut self, byte: u8) -> Result<Option<StreamEvent>, AgentFailure> {
        if std::mem::take(&mut self.skip_lf) && byte == b'\n' {
            return Ok(None);
        }
        if self.size == self.limit {
            return Err(AgentFailure::EventTooLarge);
        }
        self.size += 1;
        if !matches!(byte, b'\r' | b'\n') {
            self.line.push(byte);
            return Ok(None);
        }
        self.skip_lf = byte == b'\r';
        let line = String::from_utf8_lossy(&self.line);
        let line = if std::mem::take(&mut self.first) {
            line.strip_prefix('\u{feff}').unwrap_or(&line)
        } else {
            &line
        };
        if line.is_empty() {
            self.line.clear();
            return Ok(self.finish());
        }
        let (key, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match key {
            "data" => {
                self.data.push_str(value);
                self.data.push('\n');
            }
            "event" => self.event = value.to_owned(),
            "id" if !value.contains('\0') => self.id = Some(value.to_owned()),
            "retry" if value.bytes().all(|b| b.is_ascii_digit()) => {
                if let Ok(ms) = value.parse::<u64>() {
                    self.retry = Some(Duration::from_millis(ms));
                }
            }
            _ => {}
        }
        self.line.clear();
        Ok(None)
    }

    fn finish(&mut self) -> Option<StreamEvent> {
        self.size = 0;
        let id = self.id.take();
        if let Some(value) = &id {
            self.cursor.clone_from(value);
        }
        let mut event = std::mem::take(&mut self.event);
        // Each data line appends one newline, including an empty "data:".
        self.data.pop()?;
        if event.is_empty() {
            event.push_str("message");
        }
        Some(StreamEvent {
            event,
            data: std::mem::take(&mut self.data),
            id,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_unicode_crlf_and_invalid_control_values() {
        let mut parser = Parser::new(1024, String::from("start"));
        let mut frames = Vec::new();
        for &byte in "\u{feff}id: good\r\nid: bad\0value\r\nretry: 10\nretry: +12\nretry: 999999999999999999999\nunknown: ignored\ndata: 🦀\r\ndata:  中\r\n\r\n".as_bytes() {
            if let Some(frame) = parser.push(byte).unwrap() {
                frames.push(frame);
            }
        }
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].data, "🦀\n 中");
        assert_eq!(parser.cursor, "good");
        assert_eq!(parser.retry, Some(Duration::from_millis(10)));
    }

    #[test]
    fn limit_includes_comments_and_resets_at_a_blank_line() {
        let mut parser = Parser::new(6, String::new());
        for &byte in b":abc\n\ndata\n\n:abc\n:" {
            parser.push(byte).unwrap();
        }
        let reason = parser.push(b'x').unwrap_err();
        assert_eq!(reason, AgentFailure::EventTooLarge);
        assert_ne!(reason, AgentFailure::Read);
        assert_eq!(Clone::clone(&reason), reason);
    }
}
