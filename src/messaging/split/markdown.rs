use std::collections::HashMap;
use std::ops::Range;

use super::Cursor;

#[derive(Clone, Copy)]
pub(super) struct Fence<'a> {
    pub(super) opening: &'a str,
    pub(super) marker: &'a str,
    pub(super) eol: &'a str,
}

impl<'a> Fence<'a> {
    pub(super) fn parse(line: &'a str) -> Option<Self> {
        let body = unindent(line)?;
        let marker = body.chars().next()?;
        if !matches!(marker, '`' | '~') {
            return None;
        }
        let rest = body.trim_start_matches(marker);
        let width = body.len() - rest.len();
        if width < 3 || (marker == '`' && rest.contains('`')) {
            return None;
        }
        Some(Self {
            opening: line,
            marker: &body[..width],
            eol: if line.ends_with("\r\n") { "\r\n" } else { "\n" },
        })
    }

    fn closes(self, line: &str) -> bool {
        let Some(body) = unindent(line) else {
            return false;
        };
        let Some(rest) = body.strip_prefix(self.marker) else {
            return false;
        };
        let marker = char::from(self.marker.as_bytes()[0]);
        rest.trim_start_matches(marker)
            .trim_matches([' ', '\t'])
            .is_empty()
    }
}

fn unindent(line: &str) -> Option<&str> {
    let line = line.trim_end_matches(['\n', '\r']);
    let body = line.trim_start_matches(' ');
    (line.len() - body.len() <= 3).then_some(body)
}

// Only the current fragment contributes to the start of a line or to
// the contents of a reopened code block.
#[derive(Default)]
pub(super) struct Boundaries {
    mid_line: bool,
    protected_until: usize,
    has_body: bool,
}

impl Boundaries {
    pub(super) fn can_split(
        &mut self,
        source: &str,
        start: usize,
        cursor: Cursor<'_>,
        unit: &str,
        opening: bool,
    ) -> bool {
        let ends_line = unit.ends_with('\n');
        if !self.mid_line && !opening && !ends_line {
            self.protected_until = start + protected_prefix(&source[start..], cursor.fence);
        }
        self.mid_line = !ends_line;
        if opening {
            self.has_body = false;
        } else if cursor.fence.is_some() && !unit.trim().is_empty() {
            self.has_body = true;
        }
        if cursor.fence.is_some() && (!self.has_body || cursor.position >= cursor.body_end) {
            return false;
        }
        cursor.position >= self.protected_until
            && (ends_line || !starts_marker(&source[cursor.position..]))
    }
}

// A mid-line cut can turn a run of literal markers into a new fence at
// the beginning of the next part. Look ahead by at most six bytes.
fn starts_marker(text: &str) -> bool {
    let bytes = text.as_bytes();
    let indent = bytes.iter().take(3).take_while(|&&b| b == b' ').count();
    let rest = &bytes[indent..];
    rest.starts_with(b"```") || rest.starts_with(b"~~~")
}

// Cutting *after* a run can also turn the last line into a delimiter.
// Keep the first character that disqualifies it on the same line.
fn protected_prefix(text: &str, fence: Option<Fence<'_>>) -> usize {
    if !starts_marker(text) {
        return 0;
    }
    let body = text.trim_start_matches(' ');
    let marker = char::from(body.as_bytes()[0]);
    let rest = body.trim_start_matches(marker);
    if let Some(fence) = fence {
        if !body.starts_with(fence.marker) {
            return 0;
        }
        let tail = rest.trim_start_matches([' ', '\t']);
        return text.len() - tail.len() + usize::from(!tail.is_empty());
    }
    // A backtick anywhere in the info string disqualifies an opener.
    // Actual openers and closers are already atomic spans.
    if marker == '`'
        && let Some(end) = rest.find(['`', '\n'])
    {
        return text.len() - rest.len() + end + 1;
    }
    0
}

#[derive(Clone, Copy)]
pub(super) enum Syntax {
    Opening,
    Closing,
    Inline,
}

pub(super) struct Span {
    pub(super) range: Range<usize>,
    pub(super) kind: Syntax,
}

// Store ranges only for delimiters and paired inline code. Ordinary text
// needs no table of character offsets or additional copies.
pub(super) fn spans(source: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut offset = 0;
    let mut active: Option<Fence<'_>> = None;
    for line in source.split_inclusive('\n') {
        let range = offset..offset + line.len();
        if let Some(fence) = active {
            if fence.closes(line) {
                spans.push(Span {
                    range,
                    kind: Syntax::Closing,
                });
                active = None;
            }
        } else if let Some(fence) = Fence::parse(line) {
            spans.push(Span {
                range,
                kind: Syntax::Opening,
            });
            active = Some(fence);
        } else if line.contains('`') {
            inline_spans(line, offset, &mut spans);
        }
        offset += line.len();
    }
    spans
}

// Matching requires a run of exactly the same length. Index the final run
// of each width once so unmatched delimiters never trigger a suffix search.
fn inline_spans(line: &str, offset: usize, spans: &mut Vec<Span>) {
    let last: HashMap<_, _> = ticks(line).map(|run| (run.len(), run.start)).collect();
    let mut active: Option<Range<usize>> = None;
    for run in ticks(line) {
        if let Some(open) = &active {
            if open.len() == run.len() {
                spans.push(Span {
                    range: offset + open.start..offset + run.end,
                    kind: Syntax::Inline,
                });
                active = None;
            }
        } else if last.get(&run.len()).is_some_and(|pos| *pos > run.start) {
            let prefix = &line[..run.start];
            let slashes = prefix.len() - prefix.trim_end_matches('\\').len();
            if slashes.is_multiple_of(2) {
                active = Some(run);
            }
        }
    }
}

fn ticks(line: &str) -> impl Iterator<Item = Range<usize>> {
    let mut cursor = 0;
    std::iter::from_fn(move || {
        let start = cursor + line[cursor..].find('`')?;
        cursor = line.len() - line[start..].trim_start_matches('`').len();
        Some(start..cursor)
    })
}
