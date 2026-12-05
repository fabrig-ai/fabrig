//! Translates granted Bash inputs and task notices (smith/docs/design/protocol/programs-claude-code.md, 1.12).
//! The call ledger keeps metadata only until its result crosses the seam.

use alloc::boxed::Box;
use skein_json::{Document, Kind};
use skein_lib::{Duration, Queue, Time, bytes};
use smith_domain::ProgramBackground;
use smith_protocol_llm::ToDomain;

use super::Backend;
use crate::mcp::json;

const WORDS: usize = 256;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30 * 60);

pub(super) struct Input {
    description: Option<Box<[u8]>>,
    fallback: Box<[u8]>,
    timeout: Duration,
}

impl Input {
    pub(super) fn started(self, now: Time, task_id: Option<Box<[u8]>>) -> ProgramBackground {
        ProgramBackground {
            task_id,
            description: self.description,
            fallback: self.fallback,
            until: now.saturating_add(self.timeout),
            ended: false,
        }
    }
}

pub(super) fn input(raw: &[u8]) -> Option<Input> {
    let document = json::collect(raw)?;
    if document.token(json::field(&document, 0, b"run_in_background")?)?.kind != Kind::True {
        return None;
    }
    let description = match json::text_in(&document, json::field(&document, 0, b"description")) {
        Some(description) => Some(background_words(description, false)),
        None => None,
    };
    let fallback = if description.is_some() {
        Box::default()
    } else {
        match json::text_in(&document, json::field(&document, 0, b"command")) {
            Some(command) => background_words(command, true),
            None => Box::default(),
        }
    };
    let timeout = match timeout(&document) {
        Some(millis) => Duration::from_millis(millis),
        None => DEFAULT_TIMEOUT,
    };
    Some(Input { description, fallback, timeout })
}

/// Keep description text or a command's first line, cut at a UTF-8 character to 256 bytes.
#[must_use]
#[expect(clippy::disallowed_methods, reason = "background words are channel text; validate the clipped UTF-8 prefix")]
fn background_words(words: &[u8], first_line: bool) -> Box<[u8]> {
    let prefix = words.get(..words.len().min(WORDS)).expect("bounded prefix");
    let mut end = prefix.len();
    if first_line {
        for (index, byte) in prefix.iter().enumerate() {
            if *byte == b'\n' || *byte == b'\r' {
                end = index;
                break;
            }
        }
    }
    let line = prefix.get(..end).expect("first line within prefix");
    match core::str::from_utf8(line) {
        Ok(_) => line.into(),
        Err(error) => line.get(..error.valid_up_to()).expect("valid UTF-8 prefix").into(),
    }
}

fn timeout(document: &Document) -> Option<u64> {
    let value = document.token(json::field(document, 0, b"timeout")?)?;
    if value.kind != Kind::Number {
        return None;
    }
    bytes::decimal(document.text(value)?)
}

pub(super) fn result_id(document: &Document) -> Option<Box<[u8]>> {
    let result = json::field(document, 0, b"tool_use_result")?;
    let id = json::text_in(document, json::field(document, result, b"backgroundTaskId"))?;
    if id.is_empty() { None } else { Some(id.into()) }
}

impl Backend {
    pub(super) fn background_ended(&mut self, document: &Document, up: &mut Queue<ToDomain>) {
        let Some(id) = json::text_in(document, json::field(document, 0, b"task_id")) else { return };
        if id.is_empty() {
            return;
        }
        for slot in 0..self.ledger.len() {
            let call = self.ledger.get_mut(slot).expect("ledger slot");
            if let Some(background) = &mut call.background
                && background.task_id.as_deref() == Some(id)
            {
                background.ended = true;
                return;
            }
        }
        if let Some(owner) = self.background_owner {
            up.push(ToDomain::ProgramBackgroundEnded { owner, task_id: id.into() });
        }
    }
}
