//! The envelope and one immediate entry of a GitHub tree (skein/docs/design/forge/github-operations.md, 1.5).
use super::{Malformed, Token};
use crate::{
    api,
    github::{document, id},
};
use alloc::boxed::Box;

#[derive(Debug)]
pub(super) struct State {
    entry: api::TreeEntry,
    truncated: bool,
}
fn entry() -> api::TreeEntry {
    api::TreeEntry { name: Box::new([]), mode: 0, kind: api::TreeEntryKind::Blob, object: [0; 32] }
}
impl State {
    pub(super) fn new() -> Self {
        Self { entry: entry(), truncated: false }
    }
    pub(super) fn row(&mut self) -> document::Row {
        document::Row::TreeEntry(core::mem::replace(&mut self.entry, entry()))
    }
    pub(super) const fn document(&self) -> document::Document {
        document::Document::Tree { truncated: self.truncated }
    }
    pub(super) fn scalar(&mut self, field: &'static [u8], token: Token) -> Result<(), Malformed> {
        if field == b"truncated" {
            self.truncated = token == Token::True;
            return Ok(());
        }
        let Token::String(text) = token else { return Err(Malformed::Shape { field }) };
        match field {
            b"path" => {
                if text.is_empty() || text.contains(&b'/') || text.contains(&0) {
                    return Err(Malformed::Value { field });
                }
                self.entry.name = text;
            }
            b"mode" => self.entry.mode = octal(&text).ok_or(Malformed::Value { field })?,
            b"type" => {
                self.entry.kind = match text.as_ref() {
                    b"blob" => api::TreeEntryKind::Blob,
                    b"tree" => api::TreeEntryKind::Tree,
                    b"commit" => api::TreeEntryKind::Commit,
                    _ => return Err(Malformed::Value { field }),
                };
            }
            b"sha" => self.entry.object = id::commit(&text).ok_or(Malformed::Id { field })?,
            _ => unreachable!("tree field table"),
        }
        Ok(())
    }
}
fn octal(text: &[u8]) -> Option<u32> {
    if text.is_empty() {
        return None;
    }
    let mut value = 0u32;
    for &byte in text {
        let digit = byte.checked_sub(b'0')?;
        if digit > 7 {
            return None;
        }
        value = value.checked_mul(8)?.checked_add(u32::from(digit))?;
    }
    Some(value)
}
