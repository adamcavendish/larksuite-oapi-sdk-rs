use std::ops::Range;

use crate::LarkError;

use super::long_message::too_small;

mod markdown;

use markdown::{Boundaries, Fence, Span, Syntax};

/// Two independent budgets. The text goes through JSON once as a string
/// inside the content object, then again as part of the outer request.
#[derive(Clone, Copy, Default)]
struct Bytes {
    text: usize,
    wire: usize,
}

/// Encoded cost of a text fragment inside the message's JSON content string.
pub(super) fn wire_bytes(text: &str) -> usize {
    Bytes::of(text).wire
}

impl Bytes {
    fn of(text: &str) -> Self {
        let wire = text
            .as_bytes()
            .iter()
            .map(|byte| match byte {
                b'"' | b'\\' => 4,
                b'\n' | b'\r' | b'\t' | 8 | 12 => 3,
                0..=31 => 7,
                _ => 1,
            })
            .sum();
        Self {
            text: text.len(),
            wire,
        }
    }

    fn plus(self, other: Self) -> Self {
        Self {
            text: self.text + other.text,
            wire: self.wire + other.wire,
        }
    }

    fn fits(self, limit: Self) -> bool {
        self.text <= limit.text && self.wire <= limit.wire
    }
}

pub(super) struct Piece {
    pub(super) text: String,
    pub(super) range: Range<usize>,
    pub(super) prefix: usize,
    pub(super) suffix: usize,
}

pub(super) struct Splitter<'a> {
    source: &'a str,
    markdown: bool,
    spans: Vec<Span>,
    escape: bool,
    cursor: Cursor<'a>,
}

#[derive(Clone, Copy, Default)]
struct Cursor<'a> {
    position: usize,
    span: usize,
    fence: Option<Fence<'a>>,
    body_end: usize,
}

impl<'a> Cursor<'a> {
    fn prefix(self) -> &'a str {
        self.fence.map_or("", |fence| fence.opening)
    }

    fn suffix(self, source: &str) -> (&'a str, &'a str) {
        match self.fence {
            Some(fence) => {
                let eol = if source[..self.position].ends_with('\n') {
                    ""
                } else {
                    fence.eol
                };
                (eol, fence.marker)
            }
            None => ("", ""),
        }
    }
}

impl<'a> Splitter<'a> {
    pub(super) fn new(source: &'a str, markdown: bool, escape: bool) -> Self {
        Self {
            source,
            markdown,
            spans: if markdown {
                markdown::spans(source)
            } else {
                Vec::new()
            },
            escape,
            cursor: Cursor::default(),
        }
    }

    pub(super) fn finished(&self) -> bool {
        self.cursor.position == self.source.len()
    }

    fn next_span(&self, cursor: Cursor<'_>) -> Option<&Span> {
        self.spans
            .get(cursor.span)
            .filter(|span| span.range.start == cursor.position)
    }

    // A unit is a UTF-8 scalar, a CRLF, an escape or an indivisible piece of
    // Markdown syntax. No candidate can split the middle of a unit.
    fn advance(&self, cursor: &mut Cursor<'a>) -> Option<(&'a str, bool)> {
        if let Some(span) = self.next_span(*cursor) {
            let text = &self.source[span.range.clone()];
            cursor.position = span.range.end;
            cursor.span += 1;
            match span.kind {
                Syntax::Opening => {
                    cursor.fence = Fence::parse(text);
                    // Inside a fence the only possible next span is its closer.
                    let end = self
                        .spans
                        .get(cursor.span)
                        .map_or(self.source.len(), |s| s.range.start);
                    cursor.body_end = self.source[..end].trim_end().len();
                }
                Syntax::Closing => cursor.fence = None,
                Syntax::Inline => {}
            }
            return Some((text, matches!(span.kind, Syntax::Opening)));
        }
        let rest = &self.source[cursor.position..];
        let ch = rest.chars().next()?;
        // Splitting a pair of backslashes can escape an inline-code opener
        // at the beginning of the next fragment.
        let bytes = if rest.starts_with("\r\n")
            || (self.markdown && cursor.fence.is_none() && rest.starts_with("\\\\"))
        {
            2
        } else {
            ch.len_utf8()
        };
        cursor.position += bytes;
        let text = if self.escape && ch == '<' && cursor.fence.is_none() {
            "&lt;"
        } else {
            &rest[..bytes]
        };
        Some((text, false))
    }

    pub(super) fn take(&mut self, max_bytes: usize, available: usize) -> Result<Piece, LarkError> {
        let limit = Bytes {
            text: max_bytes,
            wire: available,
        };
        let mut cursor = self.cursor;
        let mut size = Bytes::of(cursor.prefix());
        let mut breaks = Breaks::default();
        let mut too_much_text = false;
        let mut boundaries = Boundaries::default();
        loop {
            let start = cursor.position;
            let Some((unit, opening)) = self.advance(&mut cursor) else {
                break;
            };
            size = size.plus(Bytes::of(unit));
            if !size.fits(limit) {
                too_much_text = size.text > limit.text;
                break;
            }
            let end = cursor.position == self.source.len();
            if self.markdown
                && !end
                && !boundaries.can_split(self.source, start, cursor, unit, opening)
            {
                continue;
            }
            let (eol, marker) = cursor.suffix(self.source);
            let full = size.plus(Bytes::of(eol)).plus(Bytes {
                text: marker.len(),
                wire: marker.len(),
            });
            if !full.fits(limit) {
                too_much_text = full.text > limit.text;
                continue;
            }
            if end {
                return Ok(self.render(cursor));
            }
            breaks.record(cursor, self.source, unit);
        }
        let Some(cut) = breaks.choose(self.cursor.position) else {
            return Err(if too_much_text {
                LarkError::out_of_range("max_bytes", "the fragment cannot fit the next unit")
            } else {
                too_small()
            });
        };
        Ok(self.render(cut))
    }

    fn render(&mut self, end: Cursor<'a>) -> Piece {
        let range = self.cursor.position..end.position;
        let mut text = String::with_capacity(range.len() + self.cursor.prefix().len());
        text.push_str(self.cursor.prefix());
        let prefix = text.len();
        let mut cursor = self.cursor;
        while cursor.position < end.position {
            let Some((unit, _)) = self.advance(&mut cursor) else {
                break;
            };
            text.push_str(unit);
        }
        let (eol, marker) = end.suffix(self.source);
        text.push_str(eol);
        text.push_str(marker);
        self.cursor = end;
        Piece {
            text,
            range,
            prefix,
            suffix: eol.len() + marker.len(),
        }
    }
}

#[derive(Default)]
struct Breaks<'a> {
    paragraph: Option<Cursor<'a>>,
    line: Option<Cursor<'a>>,
    space: Option<Cursor<'a>>,
    last: Option<Cursor<'a>>,
}

impl<'a> Breaks<'a> {
    fn record(&mut self, cursor: Cursor<'a>, source: &str, unit: &str) {
        self.last = Some(cursor);
        if unit.ends_with('\n') {
            self.line = Some(cursor);
            let consumed = &source[..cursor.position];
            if consumed.ends_with("\n\n") || consumed.ends_with("\n\r\n") {
                self.paragraph = Some(cursor);
            }
        } else if unit.ends_with(char::is_whitespace) {
            self.space = Some(cursor);
        }
    }

    fn choose(self, start: usize) -> Option<Cursor<'a>> {
        let last = self.last?;
        // Prefer paragraph and word boundaries without repeatedly scanning
        // a long suffix after tiny early breaks.
        let halfway = start + (last.position - start) / 2;
        [self.paragraph, self.line, self.space]
            .into_iter()
            .flatten()
            .find(|cut| cut.position >= halfway)
            .or(Some(last))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_cost_matches_serde_at_both_layers() {
        let input: String = (0..=127).map(char::from).chain("中文🙂ß".chars()).collect();
        for text in [input.as_str(), "\"\\\0\n\r\t", "🦀"] {
            let inner = serde_json::to_string(text).unwrap();
            let encoded = serde_json::to_string(&inner).unwrap();
            let empty = serde_json::to_string(&"\"\"").unwrap();
            let cost = Bytes::of(text);
            assert_eq!(cost.text, text.len());
            assert_eq!(cost.wire, encoded.len() - empty.len());
        }
    }

    fn split(input: &str, limit: usize, markdown: bool, escape: bool) -> Vec<String> {
        let mut splitter = Splitter::new(input, markdown, escape);
        let mut pieces = Vec::new();
        let mut consumed = 0;
        while !splitter.finished() {
            let piece = splitter.take(limit, usize::MAX).unwrap();
            assert!(piece.text.len() <= limit);
            assert_eq!(piece.range.start, consumed);
            assert!(!piece.range.is_empty());
            if !escape {
                let original = &piece.text[piece.prefix..piece.text.len() - piece.suffix];
                assert_eq!(original, &input[piece.range.clone()]);
            }
            consumed = piece.range.end;
            pieces.push(piece.text);
        }
        assert_eq!(consumed, input.len());
        pieces
    }

    #[test]
    fn utf8_whitespace_and_paragraphs_are_preserved() {
        assert_eq!(split("一二三四五", 6, true, false), ["一二", "三四", "五"]);
        assert_eq!(split("🦀abc", 4, false, false), ["🦀", "abc"]);
        assert_eq!(split("a\r\nb", 2, false, false), ["a", "\r\n", "b"]);
        assert_eq!(
            split("one two\n\nthree\nfour", 16, true, false),
            ["one two\n\n", "three\nfour"]
        );
        assert_eq!(split("ab cdef", 5, false, false), ["ab ", "cdef"]);
        let source = " \n\n\n\n 🐢 \t\r\n end ";
        for limit in 4..=source.len() {
            assert_eq!(split(source, limit, true, false).concat(), source);
        }
    }

    #[test]
    fn variable_length_indented_fences_are_repaired_without_losing_source() {
        let input =
            "prose\r\n  ~~~~rust\r\nlet x = \"🦀\";\r\n~~~\r\nabcdef1234567890\r\n~~~~~~  \r\nend";
        let parts = split(input, 32, true, false);
        assert!(parts.len() > 3);
        assert!(parts.iter().any(|part| part.starts_with("  ~~~~rust\r\n")));
        assert!(parts.iter().any(|part| part.ends_with("\r\n~~~~")));
        assert!(parts.iter().any(|part| part.contains("~~~~~~  \r\n")));
        let long = format!("````rs\n{}\n````", "🦀".repeat(100));
        for limit in 18..=54 {
            let parts = split(&long, limit, true, false);
            for part in parts {
                assert!(part.starts_with("````rs\n"));
                assert!(part.ends_with("\n````"));
                assert!(part.contains('🦀'));
            }
        }
        assert_eq!(split("```txt\nabc", 15, true, false), ["```txt\nabc\n```"]);
        assert_eq!(
            split("    ~~~abc\ntext", 15, true, false),
            ["    ~~~abc\ntext"]
        );
    }

    #[test]
    fn a_split_never_promotes_code_to_a_delimiter_or_adds_an_empty_block() {
        for marker in ["```", "~~~"] {
            let opening = format!("{marker}rs\n");
            for line in [
                format!("1234567890{marker}"),
                format!("1234567   {marker} \t"),
                format!("{marker}    xyz"),
                format!("  {marker}{marker}abc"),
            ] {
                let input = format!("{opening}{line}\n<at>\n{marker}");
                for part in split(&input, 20, true, true) {
                    let body = part
                        .strip_prefix(&opening)
                        .unwrap()
                        .strip_suffix(marker)
                        .unwrap();
                    assert!(!body.trim().is_empty(), "{part:?}");
                    assert!(
                        !body.lines().any(|s| {
                            let trimmed = s.trim();
                            trimmed.starts_with(marker)
                                && trimmed
                                    .trim_start_matches(marker.chars().next().unwrap())
                                    .is_empty()
                        }),
                        "{part:?}"
                    );
                }
            }
            let input = format!("{opening}abcdefg\n{marker}\n");
            for part in split(&input, 17, true, false) {
                assert!(
                    part.contains(['a', 'b', 'c', 'd', 'e', 'f', 'g']),
                    "{part:?}"
                );
            }
        }
    }

    #[test]
    fn escaping_retains_code_and_never_treats_a_lone_backtick_as_protection() {
        let input = "<at> ``x`<tag>``\n```rs\nlet a = a < b;\n```\n`unpaired <at>";
        assert_eq!(
            split(input, 128, true, true),
            ["&lt;at> ``x`<tag>``\n```rs\nlet a = a < b;\n```\n`unpaired &lt;at>"]
        );
        assert_eq!(split("aa`x<y`bb", 6, true, true), ["aa", "`x<y`b", "b"]);
        assert_eq!(split("<x>`<y>`", 32, false, true), ["&lt;x>`&lt;y>`"]);
        assert_eq!(split("\\`<x>`", 32, true, true), ["\\`&lt;x>`"]);
        let escaped = r"xxxxxx\\`<at>`post";
        for limit in 6..=escaped.len() {
            let parts = split(escaped, limit, true, true);
            assert_eq!(parts.concat(), escaped);
            let code = parts.iter().find(|s| s.contains("<at>")).unwrap();
            let prefix = code.split_once('`').unwrap().0;
            assert!((prefix.len() - prefix.trim_end_matches('\\').len()).is_multiple_of(2));
        }
        assert_eq!(split(input, 128, true, false), [input]);
    }

    #[test]
    fn impossibly_small_budgets_are_errors_without_progress_or_truncation() {
        for (input, fragment, wire) in [
            ("x", 0, 1),
            ("x", 1, 0),
            ("🦀", 3, 20),
            ("\r\n", 1, 6),
            ("<at>", 3, 30),
            ("```rust\nx\n```", 12, 100),
            ("`123`", 4, 100),
            ("\\", 1, 3),
            ("\"a", 1, 3),
            ("\n", 1, 2),
        ] {
            let mut splitter = Splitter::new(input, true, true);
            assert!(splitter.take(fragment, wire).is_err(), "{input:?}");
            assert_eq!(splitter.cursor.position, 0);
        }
    }
}
