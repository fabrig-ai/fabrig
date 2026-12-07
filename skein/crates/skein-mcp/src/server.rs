//! The stream, its negotiated legacy revision, and calls in flight (skein/docs/design/net/mcp.md, 3, 9 and 10).

use alloc::boxed::Box;

use skein_json::{Document, Kind};
use skein_lib::{List, Map, Queue, Set, bytes, usize_of};

use crate::{
    About, Answer, Bounds, CallId, Out, Refused, Revision, Tool,
    batch::{Batches, Member},
    json,
    reply::{self, Builtins, Fixed, ListedTool},
};

/// One MCP server on one stream. All I/O and tool execution are the host's.
#[derive(Debug)]
pub struct Server {
    pub(super) bounds: Bounds,
    pub(super) legacy: Option<Revision>,
    pub(super) ended: bool,
    pub(super) builtins: Builtins,
    pub(super) names: Set<Box<[u8]>>,
    about: About,
    calls: Map<CallId, Flight>,
    pub(super) batches: Batches,
    next_call: u64,
}

#[derive(Debug)]
enum Flight {
    Active { id: Box<[u8]>, revision: Revision, member: Option<Member> },
    Cancelled,
}

impl Server {
    pub fn new(about: About, tools: Box<[Tool]>, bounds: Bounds) -> Result<Self, Refused> {
        assert!(
            bounds.line_bytes > 0
                && bounds.answer_bytes > 0
                && bounds.depth > 0
                && bounds.name_bytes > 0
                && bounds.id_bytes > 0
                && bounds.calls > 0
                && bounds.batch > 0,
            "the host gives positive MCP bounds"
        );
        utf8(&about.name);
        utf8(&about.version);
        if let Some(instructions) = &about.instructions {
            utf8(instructions);
        }
        let count = u32::try_from(tools.len()).ok().ok_or(Refused::TooLarge)?;
        let mut names = Set::with_capacity(count);
        let mut listed = List::with_capacity(count);
        for tool in tools {
            utf8(&tool.name);
            utf8(&tool.description);
            if tool.name.is_empty() || tool.name.len() > usize_of(bounds.name_bytes) {
                return Err(Refused::Name { tool: tool.name });
            }
            let new = names.insert(tool.name.clone()).expect("room for every tool name");
            if !new {
                return Err(Refused::Name { tool: tool.name });
            }
            let schema = match json::host_value(&tool.input_schema, bounds.answer_bytes) {
                Ok(schema) if json::kind(&schema, 0) == Kind::ObjectStart => schema,
                Ok(_) | Err(_) => return Err(Refused::Schema { tool: tool.name }),
            };
            listed.push(ListedTool { tool, schema }).expect("room for every tool");
        }
        let builtins = Builtins::new(&about, listed.as_slice(), bounds)?;
        Ok(Self {
            bounds,
            legacy: None,
            ended: false,
            builtins,
            names,
            about,
            calls: Map::with_capacity(bounds.calls),
            batches: Batches::new(bounds.calls),
            next_call: 0,
        })
    }

    pub(super) fn call_in_flight(&self, id: &[u8]) -> Option<CallId> {
        for (call, flight) in &self.calls {
            match flight {
                Flight::Active { id: active, .. } if json::same_id(active, id) => return Some(*call),
                Flight::Active { .. } | Flight::Cancelled => {}
            }
        }
        None
    }

    pub(super) fn start_call(
        &mut self,
        id: &[u8],
        revision: Revision,
        tool: &[u8],
        arguments: Box<[u8]>,
        out: &mut Queue<Out>,
    ) {
        if self.calls.len() == self.bounds.calls {
            let write = self.builtins.line(id, Fixed::Busy(revision));
            self.batches.reply(write, out);
            return;
        }
        let call = CallId(self.next_call);
        self.next_call = self.next_call.checked_add(1).expect("the stream did not exhaust its call handles");
        let member = self.batches.call(call);
        let active = Flight::Active { id: bytes::copy_of(id), revision, member };
        let replaced = self.calls.insert(call, active).expect("admitted a call with a slot free");
        assert!(replaced.is_none(), "a call handle is never reused");
        out.push(Out::Call { call, tool: bytes::copy_of(tool), arguments });
    }

    pub(super) fn cancel(&mut self, id: &[u8], out: &mut Queue<Out>) {
        if let Some(call) = self.call_in_flight(id) {
            let flight = self.calls.get_mut(&call).expect("the matched call is still in flight");
            let cancelled = core::mem::replace(flight, Flight::Cancelled);
            let member = match cancelled {
                Flight::Active { member, .. } => member,
                Flight::Cancelled => unreachable!("call_in_flight matches only active calls"),
            };
            out.push(Out::Cancel { call });
            if let Some(member) = member {
                self.batches.complete(member, None, out);
            }
        }
    }

    /// Answers a call once, or silently drops a late or duplicate answer.
    pub fn answer(&mut self, call: CallId, answer: Answer, out: &mut Queue<Out>) {
        let (id, revision, member) = match self.calls.remove(&call) {
            Some(Flight::Active { id, revision, member }) => (id, revision, member),
            Some(Flight::Cancelled) | None => return,
        };
        let structured = self.structured(revision, &answer);
        let whole = reply::tool_measured(&self.about, revision, &answer, structured.as_ref(), &id);
        let write = if whole > u64::from(self.bounds.answer_bytes) {
            self.builtins.line(&id, Fixed::TooLarge(revision))
        } else {
            reply::tool_line(&self.about, revision, &answer, structured.as_ref(), &id, whole)
        };
        if let Some(member) = member {
            self.batches.complete(member, Some(write), out);
        } else {
            out.push(Out::Write(write));
        }
    }

    /// Measures the tool's prospective line (its LF included), without answering the call.
    #[must_use]
    pub fn measure(&self, call: CallId, answer: &Answer) -> Option<u32> {
        let (id, revision) = match self.calls.get(&call) {
            Some(Flight::Active { id, revision, .. }) => (id, *revision),
            Some(Flight::Cancelled) | None => return None,
        };
        let structured = self.structured(revision, answer);
        let whole = reply::tool_measured(&self.about, revision, answer, structured.as_ref(), id);
        // If a server supplies more bytes than the public count can express,
        // saturate the count. `answer` uses the full measurement to refuse it.
        Some(u32::try_from(whole).unwrap_or(u32::MAX))
    }

    fn structured(&self, revision: Revision, answer: &Answer) -> Option<Document> {
        utf8(&answer.text);
        let structured = answer.structured.as_ref()?;
        let document =
            json::host_value(structured, self.bounds.answer_bytes).expect("tool structured content is one JSON value");
        match revision {
            Revision::Modern => Some(document),
            Revision::Jun2025 | Revision::Nov2025 if json::kind(&document, 0) == Kind::ObjectStart => Some(document),
            Revision::Nov2024 | Revision::Mar2025 | Revision::Jun2025 | Revision::Nov2025 => None,
        }
    }

    /// Cancels the active calls, drops all state for them, and stops writing.
    pub fn end(&mut self, out: &mut Queue<Out>) {
        self.ended = true;
        for (call, flight) in &self.calls {
            match flight {
                Flight::Active { .. } => out.push(Out::Cancel { call: *call }),
                Flight::Cancelled => {}
            }
        }
        self.calls = Map::with_capacity(self.bounds.calls);
        self.batches = Batches::new(self.bounds.calls);
    }
}

fn utf8(text: &[u8]) {
    assert!(bytes::is_utf8(text), "the server supplies UTF-8 for its own text");
}
