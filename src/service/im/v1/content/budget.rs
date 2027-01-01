use serde_json::Value;

use super::{ContentLimit, DecodeOptions, MessageContentError};
use crate::JsonError;

pub(super) struct Budget {
    input: usize,
    expanded: usize,
    nodes: usize,
    depth: usize,
    nested: usize,
}

fn spend(
    remaining: &mut usize,
    amount: usize,
    limit: ContentLimit,
) -> Result<(), MessageContentError> {
    *remaining = remaining
        .checked_sub(amount)
        .ok_or(MessageContentError::Limit(limit))?;
    Ok(())
}

impl Budget {
    pub(super) fn new(options: &DecodeOptions) -> Self {
        Self {
            input: options.input_bytes,
            expanded: options.expanded_bytes,
            nodes: options.nodes,
            depth: options.depth,
            nested: options.nested_json,
        }
    }

    pub(super) fn nested(&mut self) -> Result<(), MessageContentError> {
        spend(&mut self.nested, 1, ContentLimit::NestedJson)
    }

    pub(super) fn check_depth(&self, depth: usize) -> Result<(), MessageContentError> {
        if depth > self.depth {
            return Err(MessageContentError::Limit(ContentLimit::Depth));
        }
        Ok(())
    }

    pub(super) fn input(&mut self, bytes: usize) -> Result<(), MessageContentError> {
        spend(&mut self.input, bytes, ContentLimit::InputBytes)
    }

    pub(super) fn node(&mut self) -> Result<(), MessageContentError> {
        spend(&mut self.nodes, 1, ContentLimit::Nodes)
    }

    pub(super) fn expand(&mut self, bytes: usize) -> Result<(), MessageContentError> {
        spend(&mut self.expanded, bytes, ContentLimit::ExpandedBytes)
    }

    pub(super) fn parse(
        &mut self,
        raw: &str,
        field: &'static str,
    ) -> Result<Value, MessageContentError> {
        self.input(raw.len())?;
        self.check_shape(raw)?;
        serde_json::from_str(raw).map_err(|error| MessageContentError::Json {
            field,
            source: JsonError::decode(error).redacted(),
        })
    }

    /// Decode escaped JSON iteratively. Only protocol fields whose contents
    /// are expressly JSON may enter this function.
    pub(super) fn unpack(
        &mut self,
        mut value: Value,
        field: &'static str,
    ) -> Result<Value, MessageContentError> {
        while let Value::String(encoded) = value {
            self.nested()?;
            value = self.parse(&encoded, field)?;
        }
        Ok(value)
    }

    // Count containers, keys and scalars before building the tree, including
    // hidden/unknown fields. serde_json remains responsible for syntax.
    fn check_shape(&mut self, raw: &str) -> Result<(), MessageContentError> {
        let mut depth = 0usize;
        let mut bytes = raw.bytes().peekable();
        while let Some(byte) = bytes.next() {
            match byte {
                b'{' | b'[' => {
                    self.node()?;
                    depth += 1;
                    self.check_depth(depth)?;
                }
                b'}' | b']' => depth = depth.saturating_sub(1),
                b'"' => {
                    self.node()?;
                    while let Some(next) = bytes.next() {
                        match next {
                            b'"' => break,
                            b'\\' => {
                                bytes.next();
                            }
                            _ => {}
                        }
                    }
                }
                b':' | b',' | b' ' | b'\r' | b'\n' | b'\t' => {}
                _ => {
                    self.node()?;
                    while bytes.next_if(|byte| {
                        matches!(byte, b'0'..=b'9' | b'a'..=b'z' | b'E' | b'-' | b'+' | b'.')
                    }).is_some() {}
                }
            }
        }
        Ok(())
    }
}
