//! Supplemental inbox reads (client/ctl/tools-reads.md, section 1).
use super::{
    Out, Printed, Runner,
    reads::{self, Reading},
};
use crate::jig::{
    call::{InboxKind, Value, number, value},
    render::Text,
};
use jig_client::{Client, Event, Family, Handle, Latest, Readable, Readout, State, contract as c};
use skein_json::writer::{Encoder, Limits};
use skein_lib::{Queue, Set};

// Supplemental reads are serial, each with its own handle so a closing
// watch cannot end the next one.
pub(super) const FIRST: u32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Read {
    Offers,
    Chat(u64),
}

#[derive(Debug)]
pub struct Inbox {
    ready: bool,
    first_offers: bool,
    offers_only: bool,
    project: Option<u32>,
    root: Option<u64>,
    chats: Set<u64>,
    included: Set<u64>,
    offers: Option<Family>,
    next: u32,
    pending: Option<(u32, Read)>,
    failed: Set<Read>,
}

impl Inbox {
    pub(super) fn new() -> Self {
        Self {
            ready: false,
            first_offers: false,
            offers_only: false,
            project: None,
            root: None,
            chats: Set::with_capacity(0),
            included: Set::with_capacity(0),
            offers: None,
            next: FIRST,
            pending: None,
            failed: Set::with_capacity(0),
        }
    }

    pub(super) fn select(&mut self, call: &crate::jig::call::Call, project: Option<u32>) {
        self.offers_only = value(call, 1) == Some(&Value::Group(InboxKind::Offers));
        self.first_offers = value(call, 3).is_none() && (self.offers_only || value(call, 1).is_none());
        self.project = project;
        self.root = number(call, 2);
    }

    #[must_use]
    pub fn offers_only(&self) -> bool {
        self.offers_only
    }

    #[must_use]
    pub fn offers(&self) -> Option<&Family> {
        self.offers.as_ref()
    }

    pub fn record_offers(&mut self, record: &Family, rows: u32) {
        self.chats.raise(rows);
        self.included.raise(rows);
        self.failed.raise(self.failed.capacity().checked_add(rows).expect("bounded offer checks"));
        self.offers = Some(record.clone());
    }

    pub fn offer_chat(&mut self, chat: u64) {
        if let Some(root) = self.root
            && root != chat
        {
            return;
        }
        if self.project.is_some() {
            self.chats.insert(chat).expect("one candidate per offer at most");
        } else {
            self.included.insert(chat).expect("one chat per offer at most");
        }
    }

    #[must_use]
    pub fn includes(&self, chat: u64) -> bool {
        self.included.contains(&chat)
    }

    fn handle(&mut self, runner: &Runner, prefix: u32, request: Read) -> Handle {
        let local = self.next;
        self.next = local.checked_add(1).expect("bounded inbox joins");
        self.pending = Some((local, request));
        reads::handle(runner, prefix, local)
    }
}

pub(super) fn advance(runner: &Runner, reading: &mut Reading, out: &mut Queue<Out>) -> bool {
    let inbox = &mut reading.inbox;
    if inbox.pending.is_some() {
        return true;
    }
    if !inbox.ready {
        inbox.ready = true;
        inbox.failed.raise(1);
        // A failed base read answers by itself. Supplements never replace it.
        for page in reading.pages.values() {
            let Readout::Jig(c::ReadResult::Value(c::ReadValue::Inbox(_))) = page else { return false };
        }
    }
    if inbox.first_offers {
        inbox.first_offers = false;
        if open(reading, runner, out) {
            return true;
        }
    }
    if let Some(task) = reading.inbox.chats.pop_first() {
        let handle = reading.inbox.handle(runner, reading.called.call_number, Read::Chat(task));
        out.push(Out::Client { event: Event::Read { handle, read: Readable::Jig(c::Read::Task { task }) } });
        return true;
    }
    false
}

fn open(reading: &mut Reading, runner: &Runner, out: &mut Queue<Out>) -> bool {
    let Some(watch) = reading.parts.inbox_watch() else { return false };
    let handle = reading.inbox.handle(runner, reading.called.call_number, Read::Offers);
    out.push(Out::Client { event: Event::Watch { handle, subject: watch } });
    true
}

pub(super) fn page(inbox: &mut Inbox, local: u32, page: &Readout) {
    let Some((at, request)) = inbox.pending else { return };
    if at != local {
        return;
    }
    let chat = match request {
        Read::Chat(chat) => chat,
        Read::Offers => return,
    };
    inbox.pending = None;
    match chat_project(page, chat) {
        ChatProject::Known(project) if Some(project) == inbox.project => {
            inbox.included.insert(chat).expect("one chat per offer at most");
        }
        ChatProject::Known(_) => {}
        ChatProject::Gone | ChatProject::Failed => {
            inbox.failed.insert(request).expect("one failure per read at most");
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatProject {
    Known(u32),
    Gone,
    Failed,
}

/// All consumers of the party's offers verify a chat's project the same way.
#[must_use]
pub fn chat_project(page: &Readout, chat: u64) -> ChatProject {
    match page {
        Readout::Jig(c::ReadResult::Value(value)) => match crate::jig::render::read_task(value) {
            Some((task, _)) if task.chip.task == chat => ChatProject::Known(task.project),
            Some(_) | None => ChatProject::Failed,
        },
        Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown | c::ReadNone::Gone)) => ChatProject::Gone,
        Readout::Jig(_) | Readout::Family { .. } | Readout::Limit | Readout::NotServed { .. } => ChatProject::Failed,
    }
}

pub(super) fn changed(reading: &mut Reading, client: &Client, local: u32, handle: Handle, out: &mut Queue<Out>) {
    let inbox = &mut reading.inbox;
    let Some((at, request)) = inbox.pending else { return };
    if at != local {
        return;
    }
    if request != Read::Offers {
        return;
    }
    let Some(document) = client.document(handle) else { return };
    if document.state != State::Live && document.state != State::Ended {
        return;
    }
    let Some(latest) = document.latest else { return };
    inbox.pending = None;
    let decoded = match latest {
        Latest::Family(record) => reading.parts.inbox_delivery(record, inbox),
        Latest::Jig(_) => false,
    };
    if !decoded {
        inbox.failed.insert(request).expect("one failure per read at most");
    }
    out.push(Out::Client { event: Event::Unwatch { handle } });
}

pub(super) fn ended(inbox: &mut Inbox, local: u32) {
    let Some((at, request)) = inbox.pending else { return };
    if at != local {
        return;
    }
    match request {
        Read::Offers => {
            inbox.pending = None;
            inbox.failed.insert(request).expect("one failure per read at most");
        }
        Read::Chat(_) => {}
    }
}

pub(super) fn warnings(reading: &Reading, printed: &mut Printed) {
    if printed.status != 0 || reading.inbox.failed.is_empty() {
        return;
    }
    let prefix = reading.parts.diagnostic_prefix();
    if reading.called.json {
        // Only the offers watch and the offered chats’ reads can fail.
        let limits = Limits { depth: 3, length: u32::MAX };
        let mut measured = Encoder::measure(&limits);
        warning_json(&reading.inbox, prefix, &mut measured);
        let mut out = Encoder::write(measured.measured().expect("bounded warnings"), &limits);
        warning_json(&reading.inbox, prefix, &mut out);
        printed.stderr = out.finish();
    } else {
        let mut measured = Text::measure();
        warning_text(&reading.inbox, prefix, &mut measured);
        let mut out = Text::writing_exact(measured);
        warning_text(&reading.inbox, prefix, &mut out);
        printed.stderr = out.finish();
    }
}

fn warning_json(inbox: &Inbox, prefix: &[u8], out: &mut Encoder) {
    out.object_start();
    out.key(b"warnings");
    out.array_start();
    for request in &inbox.failed {
        let mut measured = Text::measure();
        warning(*request, prefix, &mut measured);
        let mut text = Text::writing_exact(measured);
        warning(*request, prefix, &mut text);
        out.string(&text.finish());
    }
    out.array_end();
    out.object_end();
}

fn warning_text(inbox: &Inbox, prefix: &[u8], out: &mut Text) {
    for request in &inbox.failed {
        warning(*request, prefix, out);
        out.put(b"\n");
    }
}

fn warning(request: Read, prefix: &[u8], out: &mut Text) {
    out.put(prefix);
    out.put(b": inbox: could not read ");
    match request {
        Read::Offers => out.put(b"offers"),
        Read::Chat(chat) => {
            out.put(b"project of chat ");
            out.number(chat);
        }
    }
}
