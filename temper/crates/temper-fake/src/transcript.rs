//! The committed conversation prefix of a text script (temper/docs/design/protocol/setup/playground-laying.md, 2).
use alloc::boxed::Box;
use skein_fake_llm_domain::api::{Finish, Line, Script};
use skein_lib::List;
use smith_transcript::v8::{self as wire, Record};
use temper_engine_domain_forge_vocabulary::playground_story::Conversation;

/// The selected model's wire identity. The same identity is used by the scripted worker.
#[derive(Debug)]
pub struct Model {
    pub endpoint: Box<[u8]>,
    pub name: Box<[u8]>,
    pub dialect: u32,
    pub account: Option<u32>,
    pub affinity: [u8; 16],
}

/// Render a prefix of plain stopped text answers with the worker's transcript codec.
/// A scripted call would need its committed answer as well; do not invent one.
#[must_use]
pub fn text_prefix(script: &Script, count: u32, opening_words: &[u8], model: &Model) -> Option<Conversation> {
    let mut turns = List::with_capacity(count);
    for (at, answer) in script.turns.get(..skein_lib::usize_of(count))?.iter().enumerate() {
        if answer.finish != Finish::Stop {
            return None;
        }
        let mut blocks = List::with_capacity(u32::try_from(answer.lines.len()).ok()?);
        for line in &answer.lines {
            let text = match line {
                Line::Text { text } => text,
                Line::Served { .. } => continue,
                Line::Pieces { .. }
                | Line::Drawn { .. }
                | Line::Cut { .. }
                | Line::Take { .. }
                | Line::Fail { .. }
                | Line::Opaque { .. }
                | Line::Call { .. } => return None,
            };
            blocks.push(wire::Block::Text(wire::Text { text: text.clone(), replay: None })).ok()?;
        }
        let place = u32::try_from(at).ok()?.checked_add(1)?;
        let mut messages = List::with_capacity(2);
        let opening = if place == 1 {
            messages
                .push(wire::Message {
                    role: wire::Role::User,
                    blocks: List::from_boxed(Box::new([wire::Block::Text(wire::Text {
                        text: Box::from(opening_words),
                        replay: None,
                    })])),
                })
                .ok()?;
            Some(wire::Opening {
                affinity: wire::Affinity { key: model.affinity, thread: 0 },
                account: model.account,
                backend: wire::Backend::Direct,
            })
        } else {
            None
        };
        messages.push(wire::Message { role: wire::Role::Assistant, blocks }).ok()?;
        let turn = wire::Turn {
            system: None,
            kind: wire::TurnKind::Ordinary,
            opening,
            endpoint: model.endpoint.clone(),
            model: model.name.clone(),
            effort: None,
            dialect: model.dialect,
            place,
            usage: wire::Usage { input: None, output: None, cache_read: None, cache_write: None, reasoning: None },
            spent: 0,
            jobs: 0,
            messages,
        };
        let body = turn.encode(&wire::CEILINGS).ok()?;
        turns.push(body).ok()?;
    }
    Some(turns.into_boxed())
}
