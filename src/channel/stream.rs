use std::time::{Duration, Instant};

use crate::LarkError;
use crate::id::MessageId;

#[derive(Debug, Clone)]
pub struct StreamUpdate {
    pub message_id: MessageId,
    pub content: String,
    throttle: Duration,
    last_flush: Option<Instant>,
}

impl StreamUpdate {
    pub fn new(message_id: MessageId, throttle: Duration) -> Self {
        Self {
            message_id,
            content: String::new(),
            throttle,
            last_flush: None,
        }
    }

    pub fn push(&mut self, text: &str) {
        self.content.push_str(text);
    }

    pub fn force_due(&mut self) {
        self.last_flush = None;
    }

    pub(super) fn should_flush(&self) -> bool {
        !self.content.is_empty()
            && self
                .last_flush
                .is_none_or(|last| last.elapsed() >= self.throttle)
    }

    pub(super) fn pending_content(&self) -> String {
        self.content.clone()
    }

    pub(super) fn mark_flushed(&mut self) {
        self.last_flush = Some(Instant::now());
    }
}

/// Encodes text as the JSON content required by the Lark IM API.
pub fn text_content(text: &str) -> Result<String, LarkError> {
    serde_json::to_string(&serde_json::json!({ "text": text })).map_err(LarkError::json_encode)
}

pub fn split_text(text: &str, max_chars: usize) -> Vec<String> {
    let max_chars = max_chars.max(1);
    let mut chunks = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if current.chars().count() >= max_chars {
            chunks.push(std::mem::take(&mut current));
        }
        current.push(ch);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

pub fn split_markdown(markdown: &str, max_chars: usize) -> Vec<String> {
    let max_chars = max_chars.max(1);
    let mut chunks = Vec::new();
    let mut current = String::new();
    for line in markdown.split_inclusive('\n') {
        if !current.is_empty() && current.chars().count() + line.chars().count() > max_chars {
            chunks.push(std::mem::take(&mut current));
        }
        if line.chars().count() > max_chars {
            chunks.extend(split_text(line, max_chars));
        } else {
            current.push_str(line);
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}
