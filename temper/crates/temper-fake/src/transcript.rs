//! Committed conversation prefixes (temper/docs/design/protocol/setup/playground-laying.md, 2).
use alloc::boxed::Box;
use skein_fake_llm_domain::{
    self as fake,
    api::{self, Finish, Line, Script},
};
use skein_lib::{Env, List, Queue, ReplyTo, Time, Token, Wall, bytes};
use smith_domain_tools::{self as tools, Outcome};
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
        if place == 1 {
            messages
                .push(wire::Message {
                    role: wire::Role::User,
                    blocks: List::from_boxed(Box::new([wire::Block::Text(wire::Text {
                        text: Box::from(opening_words),
                        replay: None,
                    })])),
                })
                .ok()?;
        }
        messages.push(wire::Message { role: wire::Role::Assistant, blocks }).ok()?;
        let body = model.turn(place, messages, api::Usage::NONE)?;
        turns.push(body).ok()?;
    }
    Some(turns.into_boxed())
}

impl Model {
    fn turn(&self, place: u32, messages: List<wire::Message>, usage: api::Usage) -> Option<Box<[u8]>> {
        let opening = if place == 1 {
            Some(wire::Opening {
                affinity: wire::Affinity { key: self.affinity, thread: 0 },
                account: self.account,
                backend: wire::Backend::Direct,
            })
        } else {
            None
        };
        let turn = wire::Turn {
            context_reference: None,
            system: None,
            kind: wire::TurnKind::Ordinary,
            opening,
            endpoint: self.endpoint.clone(),
            model: self.name.clone(),
            effort: None,
            dialect: self.dialect,
            place,
            usage: wire::Usage {
                input: usage.input,
                output: usage.output,
                cache_read: usage.cache_read,
                cache_write: usage.cache_write,
                reasoning: usage.reasoning,
            },
            spent: 0,
            jobs: 0,
            messages,
        };
        turn.encode(&wire::CEILINGS).ok()
    }
}

/// The same input in the worker's transcript and in the provider's prompt.
/// A workspace outcome remains typed in the transcript, not its prompt spelling.
pub(crate) struct Input {
    block: wire::Block,
    part: api::Part,
}

impl Input {
    pub(crate) fn text(text: Box<[u8]>) -> Self {
        let block = wire::Block::Text(wire::Text { text: text.clone(), replay: None });
        Self { block, part: api::Part::Text { text } }
    }

    pub(crate) fn said(id: &[u8], text: Box<[u8]>) -> Self {
        let written = wire::Returned::Said(wire::Said { text: text.clone(), error: false });
        Self::result(id, written, text, false)
    }

    pub(crate) fn read(id: &[u8], path: &[u8], content: Option<&[u8]>) -> Option<Self> {
        let (record, outcome) = match content {
            Some(content) => {
                let lines = lines(content, u32::MAX)?;
                (
                    wire::Outcome::Read(wire::Read {
                        content: bytes::copy_of(content),
                        first: 1,
                        lines,
                        total: lines,
                        next: wire::Next::End,
                        cut: wire::ReadCut::Whole,
                        window: wire::BytesClamp::Within,
                    }),
                    Outcome::Read {
                        content: bytes::copy_of(content),
                        first: 1,
                        lines,
                        total: lines,
                        next: tools::Next::End,
                        cut: tools::Cut::Whole,
                        window: tools::BytesClamp::Within,
                    },
                )
            }
            None => (
                wire::Outcome::NotFound(wire::ResolvedFailure {
                    path: wire::Resolved::Working(wire::WorkingPath { path: bytes::copy_of(path) }),
                }),
                Outcome::NotFound { path: tools::Resolved::Working { path: bytes::copy_of(path) } },
            ),
        };
        Self::workspace(id, record, &outcome)
    }

    pub(crate) fn written(id: &[u8], created: bool) -> Option<Self> {
        Self::workspace(id, wire::Outcome::Written(wire::Written { created }), &Outcome::Written { created })
    }

    fn workspace(id: &[u8], record: wire::Outcome, outcome: &Outcome) -> Option<Self> {
        let (text, error) = tools::render_outcome(outcome, &tools::Namespace::One, crate::ANSWER_BYTES).ok()?;
        Some(Self::result(id, wire::Returned::Outcome(wire::OwnedOutcome { value: record }), text, error))
    }

    fn result(id: &[u8], returned: wire::Returned, output: Box<[u8]>, is_error: bool) -> Self {
        let block = wire::Block::Result(wire::ToolResult { id: bytes::copy_of(id), returned });
        let part = api::Part::ToolOutput { id: bytes::copy_of(id), output, is_error };
        Self { block, part }
    }
}

pub(crate) fn lines(text: &[u8], cap: u32) -> Option<u32> {
    let trailing = u32::from(!text.is_empty() && !text.ends_with(b"\n"));
    bytes::count(text, b"\n", cap).checked_add(trailing)
}

/// One committed user/assistant pair per completion. The previous pairs go
/// back to the fake's chooser, with no synthetic assistant message or cursor.
pub(crate) struct Player {
    history: List<api::Message>,
    turns: List<Box<[u8]>>,
}

impl Player {
    pub(crate) fn new(turns: u32) -> Self {
        Self { history: List::with_capacity(turns.saturating_mul(2)), turns: List::with_capacity(turns) }
    }

    pub(crate) fn advance(
        &mut self,
        picker: &mut Picker,
        model: &Model,
        system: &[u8],
        inputs: List<Input>,
    ) -> Option<api::Answer> {
        let mut blocks = List::with_capacity(inputs.len());
        let mut parts = List::with_capacity(inputs.len());
        for input in inputs.into_boxed() {
            blocks.push(input.block).ok()?;
            parts.push(input.part).ok()?;
        }
        let user = api::Message { role: api::Role::User, parts: parts.into_boxed() };
        self.history.push(user).ok()?;
        let answer = picker.choose(model, system, self.history.as_slice())?;
        let mut messages = List::with_capacity(2);
        messages.push(wire::Message { role: wire::Role::User, blocks }).ok()?;
        messages.push(assistant(&answer.parts)?).ok()?;
        let place = self.turns.len().checked_add(1)?;
        let body = model.turn(place, messages, answer.usage)?;
        self.turns.push(body).ok()?;
        self.history.push(api::Message { role: api::Role::Assistant, parts: answer.parts.clone() }).ok()?;
        Some(answer)
    }

    pub(crate) fn finish(self) -> Conversation {
        self.turns.into_boxed()
    }
}

fn assistant(parts: &[api::Part]) -> Option<wire::Message> {
    let mut blocks = List::with_capacity(u32::try_from(parts.len()).ok()?);
    for part in parts {
        let block = match part {
            api::Part::Text { text } => wire::Block::Text(wire::Text { text: text.clone(), replay: None }),
            api::Part::ToolCall { id, name, arguments } => wire::Block::Call(wire::Call {
                id: id.clone(),
                name: name.clone(),
                input: arguments.clone(),
                replay: None,
            }),
            api::Part::Opaque { .. } | api::Part::ToolOutput { .. } => return None,
        };
        blocks.push(block).ok()?;
    }
    Some(wire::Message { role: wire::Role::Assistant, blocks })
}

pub(crate) struct Picker {
    domain: fake::Domain,
    env: Env<fake::Config>,
}

impl Picker {
    pub(crate) fn new(scripts: crate::llm::EmbeddedScripts) -> Self {
        let (domain, limits) = scripts.for_transcript();
        Self { domain, env: Env { limits, now: Time::ZERO, wall: Wall::EPOCH } }
    }

    pub(crate) fn choose(&mut self, model: &Model, system: &[u8], messages: &[api::Message]) -> Option<api::Answer> {
        let mut out = Queue::uncapped();
        let query = api::Query {
            credential: model.account,
            model: model.name.clone(),
            system: bytes::copy_of(system),
            messages: Box::from(messages),
            tools: Box::new([]),
            choice: api::ToolChoice::None,
            max_tokens: self.env.limits.answer_tokens,
            caching: api::Caching::Unscoped,
        };
        let event = fake::Event::Call { call: Token::new(1), reply_to: ReplyTo::new(Token::new(2)), query };
        fake::step(&mut self.domain, &self.env, event, &mut out);
        if let Some(deadline) = self.domain.next_deadline() {
            self.env.now = deadline;
            fake::fire(&mut self.domain, &self.env, &mut out);
        }
        let reply = out.pop();
        self.domain.reclaim();
        match reply? {
            fake::Request::Reply { result, .. } => result.ok(),
            fake::Request::Piece { .. } | fake::Request::Hold { .. } => None,
        }
    }
}
