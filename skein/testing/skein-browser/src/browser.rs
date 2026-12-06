//! The browser and its operations, each advanced by one reply or event.
//! Looking brings its page forward; the kit takes its own inspector refusal (skein/docs/design/testing/browser-operations.md, 1, and skein/docs/design/testing/browser.md, 7).

#![expect(
    clippy::disallowed_types,
    reason = "bounded entity and command tables reuse Vec slots; capacities are fixed at construction"
)]
#![expect(clippy::manual_find, clippy::manual_map, reason = "the step subset excludes closure-based combinators")]

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::vec::Vec;

use skein_lib::stream::{self, Delimiter, Read};
use skein_lib::{Decimal, Env, List, Queue, Time, Token};

use crate::boundary::{
    Below, Down, Ending, Event, Expect, Go, Key, Match, Point, Query, Rect, Refusal, Seen, States, Trouble,
};
use crate::limits::Limits;
use crate::params::Params;
use crate::wire::decode::{Array, DecodeError, Document, Text, Value};
use crate::wire::encode;

/// CDP's modifier bit for Shift.
const SHIFT: u64 = 8;

const BLOCKED_LEAVE_PROMPT: &[u8] = b"Blocked attempt to show a 'beforeunload' confirmation panel";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Starting,
    Ready,
    Closing,
    Closed,
}

#[derive(Debug)]
struct Person {
    token: Token,
    context: Option<Box<[u8]>>,
    downloads: Option<Box<[u8]>>,
    ready: bool,
    closing: bool,
    closed: bool,
}

#[derive(Debug)]
struct Download {
    guid: Box<[u8]>,
    person: Token,
    page: Token,
    name: Box<[u8]>,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "request reporting and file mode are independent of the page lifecycle"
)]
#[derive(Debug)]
struct Page {
    token: Token,
    person: Token,
    target: Option<Box<[u8]>>,
    session: Option<Box<[u8]>>,
    initial_url: Box<[u8]>,
    requests: bool,
    files: bool,
    chooser: Option<crate::upload::Files>,
    css: render::Css,
    frame: Option<Box<[u8]>>,
    document: document::Root,
    navigating: bool,
    opening: bool,
    load: Option<Load>,
    load_due: Option<Time>,
    closed: bool,
}

#[derive(Clone, Copy, Debug)]
enum Load {
    Opening,
    Go(Token),
}

#[derive(Debug)]
struct Operation {
    token: Token,
    page: Token,
    kind: OpKind,
    due: Option<Time>,
    warned: bool,
}

#[derive(Clone, Copy, Debug)]
enum Entry {
    Insert,
    Compose,
    Keys,
}

#[derive(Debug)]
enum OpKind {
    Go(Go),
    Find {
        query: Query,
        expect: Option<(Expect, Time)>,
        seen: List<Seen>,
        more: u32,
        next: u32,
    },
    Pointer {
        node: u64,
        point: Option<Point>,
        at: Option<(i64, i64)>,
        hit: Option<u64>,
        drop: Option<crate::upload::Files>,
    },
    FileInput(Option<crate::upload::Files>),
    Type {
        text: Box<[u8]>,
        entry: Entry,
    },
    Key {
        key: Key,
        shift: bool,
    },
    Viewport,
    Address,
    Tabs,
    Attribute {
        selector: Box<[u8]>,
        name: Box<[u8]>,
        until: Time,
    },
    Render {
        read: render::Read,
        until: Time,
    },
    Snapshot,
    Screenshot,
}

#[derive(Debug)]
struct Queued {
    read: Option<Token>,
    person: Option<Token>,
    id: u64,
    bytes: Box<[u8]>,
}

#[derive(Debug)]
struct Pending {
    method: &'static [u8],
    id: u64,
    due: Time,
    kind: PendingKind,
}

#[derive(Debug)]
enum PendingKind {
    Version,
    Context(Token),
    Downloads(Token),
    CancelPerson(Token),
    CancelBrowser,
    Target(Token),
    Attach(Token),
    Enable(Token, u8),
    RequestFrame(Token),
    Css(Token),
    Paused(Token),
    Viewport(Token),
    Navigate(Token),
    Step(Token, Step),
    CloseBrowser,
    Release,
    Dialog,
    Transfer(Box<transfer::Pending>),
    ClosePage(Token),
    ClosePerson(Token),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    History,
    Go,
    FrontFind,
    FrontSnapshot,
    FrontScreenshot,
    FindRoot,
    Query,
    Box,
    Scroll,
    Accessibility,
    Quads,
    Metrics,
    Hit,
    Describe,
    MouseMove,
    MouseDown,
    MouseUp,
    TypeNode { node: u64 },
    Focus,
    PasteFocus(u64),
    Insert,
    KeyDown,
    KeyUp,
    Character { offset: usize, down: bool },
    Viewport,
    Address,
    Tabs,
    AttributeRoot,
    AttributeSelector,
    AttributeValue,
    Render(render::Step),
    Snapshot,
    Screenshot,
}

/// A Chromium pipe peer. The owner drives `fire` at `next_deadline` and
/// whenever `work_pending` is true, and settles the child after `Closed`.
#[expect(clippy::struct_excessive_bools, reason = "each pipe demand and room grant is independent")]
#[derive(Debug)]
pub struct Browser {
    owner: Token,
    phase: Phase,
    persons: Vec<Option<Person>>,
    pages: Vec<Option<Page>>,
    ops: Vec<Option<Operation>>,
    pending: Vec<Pending>,
    downloads: Vec<Download>,
    requests: Vec<request::Waiting>,
    next_id: u64,
    outgoing: VecDeque<Queued>,
    events: VecDeque<Event>,
    room: bool,
    command_demanded: bool,
    replies_demanded: bool,
    errors_demanded: bool,
    releasing_documents: bool,
    stderr: Vec<u8>,
}

impl Browser {
    /// The browser token is also the owner of its terminal `Closed` event.
    #[must_use]
    pub fn new(owner: Token, limits: &Limits) -> Browser {
        assert!(crate::limits::valid(limits), "browser limits must be representable");
        Browser {
            owner,
            phase: Phase::Starting,
            persons: Vec::with_capacity(usize::try_from(limits.persons).expect("u32 fits usize")),
            pages: Vec::with_capacity(usize::try_from(limits.pages).expect("u32 fits usize")),
            ops: Vec::with_capacity(usize::try_from(limits.ops).expect("u32 fits usize")),
            pending: Vec::with_capacity(usize::try_from(limits.commands).expect("u32 fits usize")),
            downloads: Vec::with_capacity(usize::try_from(limits.downloads).expect("u32 fits usize")),
            requests: Vec::new(),
            next_id: 1,
            outgoing: VecDeque::with_capacity(usize::try_from(limits.commands).expect("u32 fits usize")),
            events: VecDeque::with_capacity(
                usize::try_from(
                    limits
                        .persons
                        .saturating_add(limits.pages)
                        .saturating_add(limits.ops)
                        .saturating_add(limits.downloads)
                        .saturating_add(4),
                )
                .expect("u32 fits usize"),
            ),
            room: false,
            command_demanded: false,
            replies_demanded: false,
            errors_demanded: false,
            releasing_documents: false,
            stderr: Vec::with_capacity(usize::try_from(limits.stderr).expect("u32 fits usize")),
        }
    }

    #[must_use]
    pub fn work_pending(&self) -> bool {
        !self.events.is_empty()
            || (self.phase == Phase::Starting && self.pending.is_empty())
            || (self.room && self.sendable().is_some())
    }

    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        if self.work_pending() {
            return Some(Time::ZERO);
        }
        let mut next: Option<Time> = None;
        for pending in &self.pending {
            next = Some(match next {
                Some(at) => at.min(pending.due),
                None => pending.due,
            });
        }
        for op in &self.ops {
            let at = match op {
                Some(op) => op.due,
                None => None,
            };
            if let Some(at) = at {
                next = Some(match next {
                    Some(old) => old.min(at),
                    None => at,
                });
            }
        }
        for page in self.pages.iter().flatten() {
            if let Some(at) = page.load_due {
                next = Some(match next {
                    Some(old) => old.min(at),
                    None => at,
                });
            }
        }
        next
    }

    #[must_use]
    pub fn stderr_tail(&self) -> &[u8] {
        &self.stderr
    }

    pub fn reclaim(&mut self) {
        for person in &mut self.persons {
            if let Some(state) = person
                && state.closed
            {
                *person = None;
            }
        }
        for page in &mut self.pages {
            if let Some(state) = page
                && state.closed
            {
                *page = None;
            }
        }
    }

    fn person(&self, token: Token) -> Option<&Person> {
        for person in self.persons.iter().flatten() {
            if person.token == token && !person.closed {
                return Some(person);
            }
        }
        None
    }
    fn person_mut(&mut self, token: Token) -> Option<&mut Person> {
        for person in self.persons.iter_mut().flatten() {
            if person.token == token && !person.closed {
                return Some(person);
            }
        }
        None
    }
    fn page(&self, token: Token) -> Option<&Page> {
        for page in self.pages.iter().flatten() {
            if page.token == token && !page.closed {
                return Some(page);
            }
        }
        None
    }
    fn page_mut(&mut self, token: Token) -> Option<&mut Page> {
        for page in self.pages.iter_mut().flatten() {
            if page.token == token && !page.closed {
                return Some(page);
            }
        }
        None
    }
    fn op(&self, token: Token) -> Option<&Operation> {
        for op in self.ops.iter().flatten() {
            if op.token == token {
                return Some(op);
            }
        }
        None
    }
    fn op_mut(&mut self, token: Token) -> Option<&mut Operation> {
        for op in self.ops.iter_mut().flatten() {
            if op.token == token {
                return Some(op);
            }
        }
        None
    }
    fn remove_op(&mut self, token: Token) -> Option<Operation> {
        for op in &mut self.ops {
            if let Some(candidate) = op
                && candidate.token == token
            {
                return op.take();
            }
        }
        None
    }
    fn insert_person(&mut self, person: Person, limit: u32) -> bool {
        for slot in &mut self.persons {
            if match slot {
                Some(state) => state.closed,
                None => true,
            } {
                *slot = Some(person);
                return true;
            }
        }
        if self.persons.len() >= usize::try_from(limit).expect("u32 fits usize") {
            return false;
        }
        self.persons.push(Some(person));
        true
    }
    fn insert_page(&mut self, page: Page, limit: u32) -> bool {
        for slot in &mut self.pages {
            if match slot {
                Some(state) => state.closed,
                None => true,
            } {
                *slot = Some(page);
                return true;
            }
        }
        if self.pages.len() >= usize::try_from(limit).expect("u32 fits usize") {
            return false;
        }
        self.pages.push(Some(page));
        true
    }
    fn insert_op(&mut self, op: Operation, limit: u32) -> bool {
        for slot in &mut self.ops {
            if slot.is_none() {
                *slot = Some(op);
                return true;
            }
        }
        if self.ops.len() >= usize::try_from(limit).expect("u32 fits usize") {
            return false;
        }
        self.ops.push(Some(op));
        true
    }

    fn queue_command(
        &mut self,
        env: &Env<Limits>,
        method: &'static [u8],
        session: Option<&[u8]>,
        args: &Params<'_>,
        kind: PendingKind,
    ) -> bool {
        if self.pending.len() >= usize::try_from(env.limits.commands).expect("u32 fits usize") {
            return false;
        }
        let limit = if let Params::GiveFiles { .. } = args { transfer::command_limit(env) } else { env.limits.command };
        let Some(params) = args.encode(limit) else {
            return false;
        };
        let Some(id) = self.next_id.checked_add(1) else {
            return false;
        };
        let Ok(bytes) = encode::command(self.next_id, method, session, &params, limit) else {
            return false;
        };
        let person = if let PendingKind::Target(page) = kind {
            match self.page(page) {
                Some(page) => Some(page.person),
                None => None,
            }
        } else {
            None
        };
        self.pending.push(Pending { method, id: self.next_id, due: env.now.saturating_add(env.limits.answer), kind });
        let command = Queued { read: None, person, id: self.next_id, bytes };
        self.next_id = id;
        self.outgoing.push_back(command);
        true
    }

    fn queue_page(
        &mut self,
        env: &Env<Limits>,
        page: Token,
        method: &'static [u8],
        args: &Params<'_>,
        kind: PendingKind,
    ) -> bool {
        let session = match self.page(page) {
            Some(page) => page.session.clone(),
            None => None,
        };
        let (op, address) =
            if let PendingKind::Step(op, step) = kind { (Some(op), step == Step::Address) } else { (None, false) };
        let queued = self.queue_command(env, method, session.as_deref(), args, kind);
        if queued
            && (method.starts_with(b"Accessibility.")
                || method.starts_with(b"DOM.")
                || method == b"Runtime.evaluate"
                || method == b"Page.bringToFront"
                || method == b"CSS.getComputedStyleForNode"
                || address)
        {
            if let Some(command) = self.outgoing.back_mut() {
                command.read = Some(page);
            }
            if let Some(op) = op
                && let Some(Operation {
                    kind: OpKind::Find { expect: Some((_, until)), .. } | OpKind::Render { until, .. },
                    ..
                }) = self.op(op)
            {
                let until = *until;
                if let Some(pending) = self.pending.last_mut() {
                    pending.due = pending.due.min(until);
                }
            }
        }
        queued
    }

    fn sendable(&self) -> Option<usize> {
        for (index, command) in self.outgoing.iter().enumerate() {
            if let Some(person) = command.person {
                let waiting = match self.person(person) {
                    Some(person) => !person.ready || person.closing,
                    None => true,
                };
                if waiting {
                    continue;
                }
            }
            if let Some(page) = command.read
                && let Some(page) = self.page(page)
                && page.navigating
            {
                continue;
            }
            return Some(index);
        }
        None
    }

    fn flush(&mut self, env: &Env<Limits>, below: &mut Queue<Down>) {
        if self.phase == Phase::Closed {
            return;
        }
        if self.releasing_documents {
            self.release_retired_documents(env);
        }
        if self.room
            && let Some(index) = self.sendable()
            && let Some(command) = self.outgoing.remove(index)
        {
            below.push(Down::Commands(stream::Down::Send(command.bytes)));
            self.room = false;
            below.push(Down::Commands(stream::Down::Demand {
                read: Read::Nothing,
                room: env.limits.command.saturating_add(1),
            }));
            self.command_demanded = true;
        }
    }

    fn emit(&mut self, above: &mut Queue<Event>) {
        if let Some(event) = self.events.pop_front() {
            above.push(event);
        }
    }

    fn start(&mut self, env: &Env<Limits>, below: &mut Queue<Down>) {
        if self.phase != Phase::Starting || !self.pending.is_empty() {
            return;
        }
        let sent = self.queue_command(env, b"Browser.getVersion", None, &Params::Empty, PendingKind::Version);
        assert!(sent, "version command fits startup limits");
        if !self.command_demanded {
            below.push(Down::Commands(stream::Down::Demand {
                read: Read::Nothing,
                room: env.limits.command.saturating_add(1),
            }));
            self.command_demanded = true;
        }
        if !self.replies_demanded {
            let nul = Delimiter::new(b"\0").expect("NUL is a delimiter");
            below.push(Down::Replies(stream::Down::Demand {
                read: Read::Scan { until: nul, max: env.limits.message.saturating_add(1) },
                room: 0,
            }));
            self.replies_demanded = true;
        }
        if !self.errors_demanded {
            below.push(Down::Errors(stream::Down::Demand {
                read: Read::Line { max: env.limits.stderr.max(1) },
                room: 0,
            }));
            self.errors_demanded = true;
        }
    }

    #[expect(clippy::too_many_lines, reason = "one match dispatches each public browser request")]
    fn request(&mut self, env: &Env<Limits>, request: crate::boundary::Request) {
        use crate::boundary::Request;
        match request {
            Request::Person { person, downloads } => {
                if self.phase != Phase::Ready || self.person(person).is_some() {
                    self.events.push_back(Event::Closed { owner: person });
                    return;
                }
                if let Some(directory) = &downloads
                    && (!directory.starts_with(b"/")
                        || directory.contains(&0)
                        || directory.len() > usize::try_from(env.limits.command).expect("u32 fits usize"))
                {
                    self.events.push_back(Event::Closed { owner: person });
                    return;
                }
                let ok = self.insert_person(
                    Person { token: person, context: None, downloads, ready: false, closing: false, closed: false },
                    env.limits.persons,
                );
                if !ok
                    || !self.queue_command(
                        env,
                        b"Target.createBrowserContext",
                        None,
                        &Params::Empty,
                        PendingKind::Context(person),
                    )
                {
                    self.close_person_local(person);
                }
            }
            Request::Page { person, page, url, requests, files } => {
                let context = match self.person(person) {
                    Some(person) if !person.closing => person.context.clone(),
                    Some(_) | None => None,
                };
                let Some(context) = context else {
                    self.events.push_back(Event::Closed { owner: page });
                    return;
                };
                if self.page(page).is_some() {
                    self.events.push_back(Event::Closed { owner: page });
                    return;
                }
                let added = self.insert_page(
                    Page {
                        token: page,
                        person,
                        target: None,
                        session: None,
                        initial_url: url,
                        requests,
                        files,
                        chooser: None,
                        css: render::Css::Disabled,
                        frame: None,
                        document: document::Root::Empty,
                        navigating: false,
                        opening: true,
                        load: None,
                        load_due: None,
                        closed: false,
                    },
                    env.limits.pages,
                );
                if !added
                    || !self.queue_command(
                        env,
                        b"Target.createTarget",
                        None,
                        &Params::Target { url: b"about:blank", context: &context },
                        PendingKind::Target(page),
                    )
                {
                    self.close_page_local(page);
                }
            }
            Request::Go { page, op, to } => {
                if !self.admit_op(env, page, op, OpKind::Go(to)) {
                    return;
                }
                self.start_go(env, op);
            }
            Request::Find { page, op, query } => {
                let seen = List::with_capacity(env.limits.matches);
                if !self.admit_op(env, page, op, OpKind::Find { query, expect: None, seen, more: 0, next: 0 }) {
                    return;
                }
                self.start_find(env, op);
            }
            Request::Await { page, op, query, expect, within } => {
                let seen = List::with_capacity(env.limits.matches);
                let until = env.now.saturating_add(within);
                if !self.admit_op(
                    env,
                    page,
                    op,
                    OpKind::Find { query, expect: Some((expect, until)), seen, more: 0, next: 0 },
                ) {
                    return;
                }
                self.start_find(env, op);
            }
            Request::Press { page, op, node, at } => {
                if !self.admit_op(env, page, op, OpKind::Pointer { node, point: at, at: None, hit: None, drop: None }) {
                    return;
                }
                self.issue_step(env, op, b"DOM.scrollIntoViewIfNeeded", &Params::Backend(node), Step::Scroll);
            }
            Request::Choose { page, op, files } => self.arm_chooser(env, page, op, files),
            Request::Drop { page, op, node, files } => self.drop_files(env, page, op, node, files),
            Request::Paste { page, op, node, files } => self.paste_files(env, page, op, node, files),
            Request::Type { page, op, node, text } => {
                let inspect = text.contains(&b'\r') || text.contains(&b'\n');
                if !self.admit_op(env, page, op, OpKind::Type { text, entry: Entry::Insert }) {
                    return;
                }
                if inspect {
                    self.issue_step(env, op, b"DOM.describeNode", &Params::Backend(node), Step::TypeNode { node });
                } else {
                    self.issue_step(env, op, b"DOM.focus", &Params::Backend(node), Step::Focus);
                }
            }
            Request::Compose { page, op, node, text } => {
                if !self.admit_op(env, page, op, OpKind::Type { text, entry: Entry::Compose }) {
                    return;
                }
                self.issue_step(env, op, b"DOM.focus", &Params::Backend(node), Step::Focus);
            }
            Request::Keys { page, op, node, text } => {
                if !self.admit_op(env, page, op, OpKind::Type { text, entry: Entry::Keys }) {
                    return;
                }
                self.issue_step(env, op, b"DOM.focus", &Params::Backend(node), Step::Focus);
            }
            Request::Key { page, op, key, shift } => {
                if let Key::Letter { letter, .. } = key
                    && !letter.is_ascii_lowercase()
                {
                    self.events.push_back(Event::Refused {
                        op,
                        why: Refusal::Protocol,
                        detail: cut_text(
                            Box::from(b"Key: letter must be lowercase a to z".as_slice()),
                            env.limits.text,
                        ),
                    });
                    return;
                }
                if !self.admit_op(env, page, op, OpKind::Key { key, shift }) {
                    return;
                }
                self.issue_key(env, op, key, shift, true);
            }
            Request::Tabs { page, op } => {
                if self.admit_op(env, page, op, OpKind::Tabs)
                    && !self.queue_command(
                        env,
                        b"Target.getTargets",
                        None,
                        &Params::Empty,
                        PendingKind::Step(op, Step::Tabs),
                    )
                {
                    self.finish_refused(op, Refusal::Limit);
                }
            }
            Request::Viewport { page, op, width, height } => {
                if self.admit_op(env, page, op, OpKind::Viewport) {
                    self.issue_step(
                        env,
                        op,
                        b"Emulation.setDeviceMetricsOverride",
                        &Params::Viewport { width: u64::from(width), height: u64::from(height), mobile: false },
                        Step::Viewport,
                    );
                }
            }
            Request::Address { page, op } => {
                if !self.admit_op(env, page, op, OpKind::Address) {
                    return;
                }
                self.issue_step(env, op, b"Page.getNavigationHistory", &Params::Empty, Step::Address);
            }
            Request::Attribute { page, op, selector, name } => {
                let limit = usize::try_from(env.limits.text).expect("text fits usize");
                if selector.len() > limit || name.len() > limit {
                    self.events.push_back(Event::Refused { op, why: Refusal::Limit, detail: Box::default() });
                    return;
                }
                let until = env.now.saturating_add(env.limits.answer);
                if self.admit_op(env, page, op, OpKind::Attribute { selector, name, until }) {
                    self.start_attribute(env, op);
                }
            }
            Request::Snapshot { page, op } => {
                if !self.admit_op(env, page, op, OpKind::Snapshot) {
                    return;
                }
                self.issue_step(env, op, b"Page.bringToFront", &Params::Empty, Step::FrontSnapshot);
            }
            Request::Screenshot { page, op } => {
                if !self.admit_op(env, page, op, OpKind::Screenshot) {
                    return;
                }
                self.issue_step(env, op, b"Page.bringToFront", &Params::Empty, Step::FrontScreenshot);
            }
            Request::Elements { page, op, selector } => {
                let limit = usize::try_from(env.limits.text).expect("text fits usize");
                if let Some(selector) = &selector
                    && selector.len() > limit
                {
                    self.events.push_back(Event::Refused { op, why: Refusal::Limit, detail: Box::default() });
                    return;
                }
                self.read_render(env, page, op, render::Read::Elements { selector, tree: None });
            }
            Request::Style { page, op, node } => {
                self.read_render(env, page, op, render::Read::Style { node, waiting_css: false });
            }
            Request::Rect { page, op, node } => self.read_render(env, page, op, render::Read::Rect(node)),
            Request::Close { entity } => self.close(env, entity),
        }
    }

    fn admit_op(&mut self, env: &Env<Limits>, page: Token, token: Token, kind: OpKind) -> bool {
        let unavailable = match self.page(page) {
            Some(page) => page.opening,
            None => true,
        };
        if self.phase != Phase::Ready || unavailable || self.op(token).is_some() {
            self.events.push_back(Event::Refused { op: token, why: Refusal::Gone, detail: Box::default() });
            return false;
        }
        if let OpKind::Go(_) = &kind {
            for active in self.ops.iter().flatten() {
                if active.page == page
                    && let OpKind::Go(_) = active.kind
                {
                    self.events.push_back(Event::Refused { op: token, why: Refusal::Limit, detail: Box::default() });
                    return false;
                }
            }
        }
        let accepted = self.insert_op(Operation { token, page, kind, due: None, warned: false }, env.limits.ops);
        if !accepted {
            self.events.push_back(Event::Refused { op: token, why: Refusal::Limit, detail: Box::default() });
        }
        accepted
    }

    fn start_go(&mut self, env: &Env<Limits>, op: Token) {
        let Some(op_state) = self.op(op) else {
            return;
        };
        let OpKind::Go(to) = &op_state.kind else {
            return;
        };
        let page = op_state.page;
        let to = to.clone();
        if let Some(page_state) = self.page_mut(page)
            && let Go::Address(_) | Go::Reload = to
        {
            page_state.load = Some(Load::Go(op));
            page_state.load_due = Some(env.now.saturating_add(env.limits.answer));
        }
        if let Some(op_state) = self.op_mut(op) {
            op_state.due = Some(env.now.saturating_add(env.limits.answer));
        }
        match to {
            Go::Address(url) => self.issue_step(env, op, b"Page.navigate", &Params::Url(&url), Step::Go),
            Go::Reload => self.issue_step(env, op, b"Page.reload", &Params::Empty, Step::Go),
            Go::Back | Go::Forward => {
                self.issue_step(env, op, b"Page.getNavigationHistory", &Params::Empty, Step::History);
            }
        }
    }

    fn start_find(&mut self, env: &Env<Limits>, op: Token) {
        self.issue_step(env, op, b"Page.bringToFront", &Params::Empty, Step::FrontFind);
    }

    fn find_document(&mut self, env: &Env<Limits>, op: Token) {
        let Some(op_state) = self.op(op) else {
            return;
        };
        let OpKind::Find { query, .. } = &op_state.kind else {
            return;
        };
        match query.within {
            Some(root) => self.issue_step(env, op, b"DOM.resolveNode", &Params::Backend(root), Step::FindRoot),
            None => {
                let cached = match self.page(op_state.page) {
                    Some(page) => page.document.current(),
                    None => None,
                };
                if let Some(object) = cached {
                    let object = Box::from(object);
                    self.query_document(env, op, &object);
                } else {
                    self.issue_step(env, op, b"Runtime.evaluate", &Params::Document, Step::FindRoot);
                }
            }
        }
    }

    fn issue_step(&mut self, env: &Env<Limits>, op: Token, method: &'static [u8], params: &Params<'_>, step: Step) {
        let Some(op_state) = self.op(op) else {
            return;
        };
        let page = op_state.page;
        if !self.queue_page(env, page, method, params, PendingKind::Step(op, step)) {
            self.finish_refused(op, Refusal::Limit);
        }
    }

    fn issue_key(&mut self, env: &Env<Limits>, op: Token, key: Key, shift: bool, down: bool) {
        let (mut name, mut code, mut windows, mut text) = key_info(key);
        let mut modifiers = if shift { SHIFT } else { 0 };
        let letter_name;
        let letter_code;
        if let Key::Letter { letter, alt } = key {
            letter_name = [if shift { letter.to_ascii_uppercase() } else { letter }];
            letter_code = [b'K', b'e', b'y', letter.to_ascii_uppercase()];
            name = &letter_name;
            code = &letter_code;
            windows = u64::from(letter.to_ascii_uppercase());
            text = if alt { b"" } else { name };
            if alt {
                modifiers |= 1;
            }
        }
        let kind = if down { b"keyDown".as_slice() } else { b"keyUp".as_slice() };
        let step = if down { Step::KeyDown } else { Step::KeyUp };
        self.issue_step(
            env,
            op,
            b"Input.dispatchKeyEvent",
            &Params::Key {
                kind,
                key: name,
                code,
                windows,
                text,
                modifiers: if key == Key::SelectAll { 2 } else { modifiers },
                command: (key == Key::SelectAll && down).then_some(b"selectAll".as_slice()),
            },
            step,
        );
    }

    #[expect(clippy::disallowed_methods, reason = "keys decode the requested UTF-8 characters at the browser boundary")]
    fn issue_character(&mut self, env: &Env<Limits>, op: Token, offset: usize, down: bool) {
        let Some((text, Entry::Keys)) = self.type_detail(op) else { return };
        let Ok(value) = core::str::from_utf8(&text) else {
            self.finish_protocol(op, cut_text(Box::from(b"Keys: text is not UTF-8".as_slice()), env.limits.text));
            return;
        };
        let character = match value.get(offset..) {
            Some(tail) => tail.chars().next(),
            None => None,
        };
        let Some(character) = character else {
            self.finish_done(op);
            return;
        };
        let mut bytes = [0; 4];
        let text = character.encode_utf8(&mut bytes).as_bytes();
        let ascii = u8::try_from(character.to_ascii_uppercase()).unwrap_or(0);
        let digit = [b'D', b'i', b'g', b'i', b't', ascii];
        let letter = [b'K', b'e', b'y', ascii];
        let code = if ascii.is_ascii_digit() {
            digit.as_slice()
        } else if ascii.is_ascii_alphabetic() {
            letter.as_slice()
        } else {
            b""
        };
        let windows = if ascii.is_ascii_alphanumeric() { u64::from(ascii) } else { 0 };
        let kind = if down { b"keyDown".as_slice() } else { b"keyUp".as_slice() };
        let next = if down { offset } else { offset.checked_add(text.len()).expect("character within text") };
        self.issue_step(
            env,
            op,
            b"Input.dispatchKeyEvent",
            &Params::Key { kind, key: text, code, windows, text, modifiers: 0, command: None },
            Step::Character { offset: next, down },
        );
    }

    fn finish_refused(&mut self, op: Token, why: Refusal) {
        self.finish_refusal(op, why, Box::default());
    }

    fn finish_protocol(&mut self, op: Token, detail: Box<[u8]>) {
        self.finish_refusal(op, Refusal::Protocol, detail);
    }

    fn finish_refusal(&mut self, op: Token, why: Refusal, detail: Box<[u8]>) {
        if let Some(operation) = self.remove_op(op) {
            if let Some(page) = self.page_mut(operation.page)
                && let Some(Load::Go(waiting)) = page.load
                && waiting == op
            {
                page.load = None;
                page.load_due = None;
            }
            self.events.push_back(Event::Refused { op, why, detail });
        }
    }
    fn finish_done(&mut self, op: Token) {
        if self.remove_op(op).is_some() {
            self.events.push_back(Event::Done { op });
        }
    }

    fn close_page_local(&mut self, token: Token) {
        self.requests.retain(|request| request.page != token);
        self.pending.retain(|pending| {
            if let PendingKind::Transfer(transfer) = &pending.kind
                && transfer.page == token
            {
                self.outgoing.retain(|command| command.id != pending.id);
                return false;
            }
            true
        });
        let mut closing = Vec::new();
        for op in self.ops.iter().flatten() {
            if op.page == token {
                closing.push(op.token);
            }
        }
        for op in closing {
            self.finish_refused(op, Refusal::Crashed);
        }
        if let Some(page) = self.page_mut(token) {
            page.closed = true;
            page.document = document::Root::Empty;
            page.chooser = None;
            page.load = None;
            page.load_due = None;
            self.events.push_back(Event::Closed { owner: token });
        }
    }
    fn close_person_local(&mut self, token: Token) {
        let mut closing = Vec::new();
        for page in self.pages.iter().flatten() {
            if page.person == token && !page.closed {
                closing.push(page.token);
            }
        }
        for page in closing {
            self.close_page_local(page);
        }
        self.downloads.retain(|download| download.person != token);
        if let Some(person) = self.person_mut(token) {
            person.closed = true;
            self.events.push_back(Event::Closed { owner: token });
        }
    }
    fn close_browser_local(&mut self) {
        if self.phase == Phase::Closed {
            return;
        }
        let mut closing = Vec::new();
        for person in self.persons.iter().flatten() {
            if !person.closed {
                closing.push(person.token);
            }
        }
        for person in closing {
            self.close_person_local(person);
        }
        self.phase = Phase::Closed;
        self.events.push_back(Event::Closed { owner: self.owner });
    }
    fn close(&mut self, env: &Env<Limits>, entity: Token) {
        if entity == self.owner {
            if self.phase == Phase::Closed || self.phase == Phase::Closing {
                return;
            }
            self.phase = Phase::Closing;
            for person in self.persons.iter_mut().flatten() {
                person.closing = true;
            }
            self.close_browser_downloads(env);
            return;
        }
        let target = match self.page(entity) {
            Some(page) => page.target.clone(),
            None => None,
        };
        if let Some(target) = target {
            if !self.queue_command(
                env,
                b"Target.closeTarget",
                None,
                &Params::TargetId(&target),
                PendingKind::ClosePage(entity),
            ) {
                self.close_page_local(entity);
            }
            return;
        }
        if let Some(person) = self.person_mut(entity) {
            if person.closing {
                return;
            }
            person.closing = true;
            self.close_person_downloads(env, entity);
        }
    }
}

fn field_text(value: Value<'_>, key: &[u8]) -> Option<Box<[u8]>> {
    value.get(key)?.text()
}

fn field_u64(value: Value<'_>, key: &[u8]) -> Option<u64> {
    value.get(key)?.u64()
}

fn field_i64(value: Value<'_>, key: &[u8]) -> Option<i64> {
    value.get(key)?.i64()
}

fn field_array<'a>(value: Value<'a>, key: &[u8]) -> Option<Array<'a>> {
    value.get(key)?.array()
}

fn opt_field<'a>(value: Option<Value<'a>>, key: &[u8]) -> Option<Value<'a>> {
    value?.get(key)
}

fn opt_text(value: Option<Value<'_>>) -> Option<Box<[u8]>> {
    value?.text()
}

fn opt_bool(value: Option<Value<'_>>) -> Option<bool> {
    value?.bool()
}

fn opt_array(value: Option<Value<'_>>) -> Option<Array<'_>> {
    value?.array()
}

fn collect_seen(nodes: Array<'_>, query: &Query, text_limit: u32, seen: &mut List<Seen>) -> u32 {
    let mut more = 0_u32;
    let paragraphs =
        if query.matching == Match::ParagraphText { Some(crate::find::Paragraphs::new(nodes.clone())) } else { None };
    for node in nodes {
        let Some(backend) = field_u64(node, b"backendDOMNodeId") else { continue };
        let name = match query.matching {
            Match::Words if !query.name.is_empty() => {
                let Some(name) = crate::find::matching_name(node, &query.name) else { continue };
                Some(name)
            }
            Match::ParagraphText => {
                if let Some(paragraphs) = &paragraphs
                    && !paragraphs.matches(node, &query.name)
                {
                    continue;
                }
                None
            }
            Match::Exact | Match::Words => None,
        };
        if seen.room() == 0 {
            more = more.saturating_add(1);
            continue;
        }
        let name = match name {
            Some(name) => name.into_prefix(usize::try_from(text_limit).expect("u32 fits usize")),
            None => ax_text(node, b"name", text_limit),
        };
        seen.push(Seen {
            node: backend,
            role: ax_text(node, b"role", text_limit),
            name,
            value: ax_text(node, b"value", text_limit),
            states: ax_states(node),
            rect: None,
        })
        .expect("room for a retained match");
    }
    more
}

fn ax_states(node: Value<'_>) -> States {
    let mut states =
        States { focused: false, disabled: false, checked: false, expanded: false, selected: false, pressed: false };
    if let Some(properties) = field_array(node, b"properties") {
        for property in properties {
            let name = field_text(property, b"name");
            let value = ax_property_bool(property);
            match name.as_deref() {
                Some(b"focused") => states.focused = value,
                Some(b"disabled") => states.disabled = value,
                Some(b"checked") => states.checked = value,
                Some(b"expanded") => states.expanded = value,
                Some(b"selected") => states.selected = value,
                Some(b"pressed") => states.pressed = value,
                _ => {}
            }
        }
    }
    states
}

fn ax_text(node: Value<'_>, key: &[u8], limit: u32) -> Box<[u8]> {
    let value = opt_field(node.get(key), b"value");
    let text = match value {
        Some(value) => value.decoded_text().unwrap_or(Text::Plain(b"")),
        None => Text::Plain(b""),
    };
    text.into_prefix(usize::try_from(limit).expect("u32 fits usize"))
}

fn ax_disabled(node: Value<'_>) -> bool {
    if let Some(properties) = field_array(node, b"properties") {
        for property in properties {
            if field_text(property, b"name").as_deref() == Some(b"disabled") {
                return ax_property_bool(property);
            }
        }
    }
    false
}

fn ax_property_bool(property: Value<'_>) -> bool {
    let value = opt_field(property.get(b"value"), b"value");
    match opt_bool(value) {
        Some(value) => value,
        None => opt_text(value).as_deref() == Some(b"true"),
    }
}

fn parse_rect(result: Value<'_>) -> Option<Rect> {
    let mut quads = result.get(b"quads")?.array()?;
    let quad = quads.next()?;
    quad_rect(quad.array()?)
}

fn quad_rect(mut points: Array<'_>) -> Option<Rect> {
    let mut left = points.next()?;
    let mut top = points.next()?;
    let mut right = left;
    let mut bottom = top;
    for _ in 1_u8..4_u8 {
        let x = points.next()?;
        let y = points.next()?;
        if x.pixel_difference(left)? < 0 {
            left = x;
        }
        if right.pixel_difference(x)? < 0 {
            right = x;
        }
        if y.pixel_difference(top)? < 0 {
            top = y;
        }
        if bottom.pixel_difference(y)? < 0 {
            bottom = y;
        }
    }
    Some(Rect {
        x: left.pixel_floor()?,
        y: top.pixel_floor()?,
        width: right.pixel_difference(left)?.try_into().ok()?,
        height: bottom.pixel_difference(top)?.try_into().ok()?,
    })
}

fn viewport_offset(result: Value<'_>) -> Option<(i64, i64)> {
    let viewport = match result.get(b"cssVisualViewport") {
        Some(viewport) => viewport,
        None => match result.get(b"cssLayoutViewport") {
            Some(viewport) => viewport,
            None => result.get(b"layoutViewport")?,
        },
    };
    Some((viewport.get(b"pageX")?.whole_pixels()?, viewport.get(b"pageY")?.whole_pixels()?))
}

fn subtree_has(root: Option<Value<'_>>, backend: u64) -> bool {
    let Some(root) = root else {
        return false;
    };
    let mut nodes = Vec::new();
    nodes.push(root);
    while let Some(node) = nodes.pop() {
        if field_u64(node, b"backendNodeId") == Some(backend) {
            return true;
        }
        for key in [b"children".as_slice(), b"shadowRoots".as_slice(), b"pseudoElements".as_slice()] {
            if let Some(children) = opt_array(node.get(key)) {
                for child in children {
                    nodes.push(child);
                }
            }
        }
    }
    false
}

fn snapshot(result: Value<'_>, limit: u32, text_limit: u32) -> Box<[u8]> {
    let mut out = Vec::new();
    let cap = usize::try_from(limit).expect("u32 fits usize");
    if let Some(nodes) = field_array(result, b"nodes") {
        for node in nodes {
            let role = ax_text(node, b"role", text_limit);
            let name = ax_text(node, b"name", text_limit);
            let value = ax_text(node, b"value", text_limit);
            for part in [role.as_ref(), b" ", name.as_ref(), b" ", value.as_ref(), b"\n"] {
                let room = cap.saturating_sub(out.len());
                if room == 0 {
                    break;
                }
                out.extend_from_slice(part.get(..room.min(part.len())).expect("within part"));
            }
            if out.len() == cap {
                break;
            }
        }
    }
    out.into_boxed_slice()
}

/// A request from the test.
pub fn down(
    browser: &mut Browser,
    env: &Env<Limits>,
    request: crate::boundary::Request,
    above: &mut Queue<Event>,
    below: &mut Queue<Down>,
) {
    if browser.phase == Phase::Closed {
        return;
    }
    browser.request(env, request);
    browser.flush(env, below);
    browser.emit(above);
}

/// An event from a child pipe.
pub fn up(browser: &mut Browser, env: &Env<Limits>, event: Below, above: &mut Queue<Event>, below: &mut Queue<Down>) {
    if browser.phase == Phase::Closed {
        match event {
            Below::Errors(stream::Up::Bytes(bytes)) => browser.keep_stderr(env, &bytes),
            Below::Commands(_)
            | Below::Replies(_)
            | Below::Errors(stream::Up::End | stream::Up::Failed(_) | stream::Up::Room) => {}
        }
        browser.emit(above);
        return;
    }
    match event {
        Below::Commands(stream::Up::Room) => {
            browser.room = true;
            browser.command_demanded = false;
        }
        Below::Commands(broken @ (stream::Up::Failed(_) | stream::Up::End | stream::Up::Bytes(_))) => {
            browser.pipe_ended(env, b"commands pipe", broken);
        }
        Below::Replies(broken @ (stream::Up::End | stream::Up::Failed(_) | stream::Up::Room)) => {
            browser.pipe_ended(env, b"replies pipe", broken);
        }
        Below::Replies(stream::Up::Bytes(bytes)) => {
            browser.replies_demanded = false;
            browser.framed_message(env, bytes);
            if browser.phase != Phase::Closed {
                let nul = Delimiter::new(b"\0").expect("NUL is a delimiter");
                below.push(Down::Replies(stream::Down::Demand {
                    read: Read::Scan { until: nul, max: env.limits.message.saturating_add(1) },
                    room: 0,
                }));
                browser.replies_demanded = true;
            }
        }
        Below::Errors(stream::Up::Bytes(bytes)) => {
            browser.errors_demanded = false;
            browser.keep_stderr(env, &bytes);
            if browser.phase != Phase::Closed {
                below.push(Down::Errors(stream::Down::Demand {
                    read: Read::Line { max: env.limits.stderr.max(1) },
                    room: 0,
                }));
                browser.errors_demanded = true;
            }
        }
        Below::Errors(stream::Up::End | stream::Up::Failed(_)) => browser.errors_demanded = false,
        Below::Errors(stream::Up::Room) => {}
    }
    browser.flush(env, below);
    browser.emit(above);
}

/// One deadline or queued output, called while the loop reports work due.
pub fn fire(browser: &mut Browser, env: &Env<Limits>, now: Time, above: &mut Queue<Event>, below: &mut Queue<Down>) {
    if browser.phase == Phase::Starting && browser.pending.is_empty() {
        browser.start(env, below);
        browser.emit(above);
        return;
    }
    let mut expired = None;
    for (index, pending) in browser.pending.iter().enumerate() {
        if pending.due <= now {
            expired = Some(index);
            break;
        }
    }
    if let Some(index) = expired {
        let pending = browser.pending.swap_remove(index);
        browser.outgoing.retain(|command| command.id != pending.id);
        match pending.kind {
            PendingKind::Step(op, _) => {
                if let Some(Operation { kind: OpKind::Find { expect: Some((_, until)), .. }, .. }) = browser.op(op)
                    && *until <= now
                {
                    if let Some(Operation { kind: OpKind::Find { seen, more, .. }, .. }) = browser.remove_op(op) {
                        browser.events.push_back(Event::Missed { op, seen, more });
                    }
                } else {
                    browser.finish_refused(op, Refusal::Timeout);
                }
            }
            PendingKind::Release | PendingKind::Dialog => {}
            PendingKind::Transfer(transfer) => browser.transfer_failed(env, &transfer, Refusal::Timeout, b"timed out"),
            PendingKind::Css(page) => browser.css_refused(env, page, Refusal::Timeout, b""),
            PendingKind::Paused(page) => browser.interception_failed(page),
            PendingKind::Version | PendingKind::CancelBrowser | PendingKind::CloseBrowser => {
                browser.end(Ending::Unanswered, bounded_detail(pending.method, env.limits.text));
            }
            PendingKind::Context(person)
            | PendingKind::Downloads(person)
            | PendingKind::CancelPerson(person)
            | PendingKind::ClosePerson(person) => browser.close_person_local(person),
            PendingKind::Target(page)
            | PendingKind::Attach(page)
            | PendingKind::RequestFrame(page)
            | PendingKind::Enable(page, _)
            | PendingKind::Viewport(page)
            | PendingKind::Navigate(page)
            | PendingKind::ClosePage(page) => browser.close_page_local(page),
        }
    } else {
        let mut due = None;
        for op in browser.ops.iter().flatten() {
            if let Some(at) = op.due
                && at <= now
            {
                due = Some(op.token);
                break;
            }
        }
        if let Some(op) = due {
            browser.fire_op(env, op);
        } else {
            let mut page_due = None;
            for page in browser.pages.iter().flatten() {
                if let Some(at) = page.load_due
                    && at <= now
                {
                    page_due = Some(page.token);
                    break;
                }
            }
            if let Some(page) = page_due {
                browser.close_page_local(page);
            }
        }
    }
    browser.flush(env, below);
    browser.emit(above);
}

fn key_info(key: Key) -> (&'static [u8], &'static [u8], u64, &'static [u8]) {
    match key {
        Key::Enter => (b"Enter", b"Enter", 13, b"\r"),
        Key::Escape => (b"Escape", b"Escape", 27, b""),
        Key::Tab => (b"Tab", b"Tab", 9, b"\t"),
        Key::PageUp => (b"PageUp", b"PageUp", 33, b""),
        Key::PageDown => (b"PageDown", b"PageDown", 34, b""),
        Key::End => (b"End", b"End", 35, b""),
        Key::Backspace => (b"Backspace", b"Backspace", 8, b""),
        Key::ArrowUp => (b"ArrowUp", b"ArrowUp", 38, b""),
        Key::ArrowDown => (b"ArrowDown", b"ArrowDown", 40, b""),
        Key::ArrowLeft => (b"ArrowLeft", b"ArrowLeft", 37, b""),
        Key::ArrowRight => (b"ArrowRight", b"ArrowRight", 39, b""),
        Key::SelectAll => (b"a", b"KeyA", 65, b""),
        Key::Letter { .. } => (b"", b"", 0, b""),
    }
}

impl Browser {
    fn fire_op(&mut self, env: &Env<Limits>, token: Token) {
        let Some(op) = self.op_mut(token) else { return };
        op.due = None;
        match op.kind {
            OpKind::Find { .. } => self.start_find(env, token),
            OpKind::Attribute { .. } => self.start_attribute(env, token),
            OpKind::Render { .. } => self.start_render(env, token),
            OpKind::Go(_)
            | OpKind::Pointer { .. }
            | OpKind::FileInput(_)
            | OpKind::Type { .. }
            | OpKind::Key { .. }
            | OpKind::Tabs
            | OpKind::Viewport
            | OpKind::Address
            | OpKind::Snapshot
            | OpKind::Screenshot => self.finish_refused(token, Refusal::Timeout),
        }
    }

    fn keep_stderr(&mut self, env: &Env<Limits>, bytes: &[u8]) {
        let limit = usize::try_from(env.limits.stderr).expect("u32 fits usize");
        let room_for_old = limit.saturating_sub(bytes.len());
        self.stderr.drain(..self.stderr.len().saturating_sub(room_for_old));
        self.stderr.extend_from_slice(bytes.get(bytes.len().saturating_sub(limit)..).unwrap_or_default());
    }

    fn pipe_ended(&mut self, env: &Env<Limits>, pipe: &[u8], up: stream::Up) {
        let fault = match up {
            stream::Up::End => b"end".as_slice(),
            stream::Up::Failed(stream::Fault::Reset) => b"reset",
            stream::Up::Failed(stream::Fault::Invalid) => b"invalid",
            stream::Up::Failed(stream::Fault::Other) => b"other fault",
            stream::Up::Room => b"unexpected room",
            stream::Up::Bytes(_) => b"unexpected bytes",
        };
        self.end(Ending::Pipe, protocol_detail(pipe, fault, env.limits.text));
    }

    fn framed_message(&mut self, env: &Env<Limits>, bytes: Box<[u8]>) {
        let decoded = Document::from_frame(bytes, env.limits.message);
        self.decoded_message(env, decoded);
    }

    #[cfg(test)]
    fn message(&mut self, env: &Env<Limits>, bytes: &[u8]) {
        let decoded = Document::parse(bytes, env.limits.message);
        self.decoded_message(env, decoded);
    }

    fn decoded_message(&mut self, env: &Env<Limits>, decoded: Result<Document, DecodeError>) {
        match decoded {
            Ok(document) => self.message_document(env, &document),
            Err(error) => {
                let detail = match error {
                    DecodeError::MissingNul => b"missing NUL delimiter".as_slice(),
                    DecodeError::TooLong => b"past the message limit",
                    DecodeError::TooDeep => b"nested too deep",
                    DecodeError::Syntax => b"not JSON",
                };
                self.end(Ending::Message, bounded_detail(detail, env.limits.text));
            }
        }
    }

    fn message_document(&mut self, env: &Env<Limits>, document: &Document) {
        let root = document.root();
        if let Some(id) = field_u64(root, b"id") {
            if self.unsent(id) {
                let digits = Decimal::of(id);
                self.end(Ending::Unsent, bounded_detail(digits.as_bytes(), env.limits.text));
                return;
            }
            let mut at = None;
            for (index, pending) in self.pending.iter().enumerate() {
                if pending.id == id {
                    at = Some(index);
                    break;
                }
            }
            let Some(at) = at else {
                // A command that reached its deadline or whose operation
                // closed may still answer later. Its id is never reused.
                if let Some(result) = root.get(b"result")
                    && let Some(object) = result_object(result)
                {
                    let session = field_text(root, b"sessionId");
                    self.release_late_object(env, session.as_deref(), &object);
                }
                return;
            };
            let pending = self.pending.swap_remove(at);
            if let Some(error) = root.get(b"error") {
                self.command_error(env, pending.method, pending.kind, error);
                return;
            }
            let Some(result) = root.get(b"result") else {
                self.command_error(env, pending.method, pending.kind, root);
                return;
            };
            self.reply(env, pending.method, pending.kind, result);
        } else if let Some(method) = field_text(root, b"method") {
            self.notification(env, &method, root);
        } else {
            self.end(Ending::Neither, bounded_detail(b"neither a reply nor an event", env.limits.text));
        }
    }

    fn unsent(&self, id: u64) -> bool {
        if id == 0 || id >= self.next_id {
            return true;
        }
        for command in &self.outgoing {
            if command.id == id {
                return true;
            }
        }
        false
    }

    fn command_error(&mut self, env: &Env<Limits>, method: &[u8], kind: PendingKind, error: Value<'_>) {
        let message = field_text(error, b"message").unwrap_or(Box::from(b"malformed reply".as_slice()));
        if self.retry_read(env, &kind, &message) {
            return;
        }
        let why = if contains(&message, b"No node found at given location") {
            Refusal::Covered
        } else if node_missing(&message) {
            Refusal::Gone
        } else {
            Refusal::Protocol
        };
        match kind {
            PendingKind::Release | PendingKind::Dialog => {}
            PendingKind::Transfer(transfer) => self.transfer_failed(env, &transfer, why, &message),
            PendingKind::Css(page) => self.css_refused(env, page, Refusal::Protocol, &message),
            PendingKind::Paused(page) => self.interception_failed(page),
            PendingKind::Version | PendingKind::CancelBrowser | PendingKind::CloseBrowser => {
                self.end(Ending::Refused, protocol_detail(method, &message, env.limits.text));
            }
            PendingKind::Context(person)
            | PendingKind::Downloads(person)
            | PendingKind::CancelPerson(person)
            | PendingKind::ClosePerson(person) => self.close_person_local(person),
            PendingKind::Target(page)
            | PendingKind::Attach(page)
            | PendingKind::RequestFrame(page)
            | PendingKind::Enable(page, _)
            | PendingKind::Viewport(page)
            | PendingKind::Navigate(page)
            | PendingKind::ClosePage(page) => self.close_page_local(page),
            PendingKind::Step(op, step) => {
                if step == Step::Render(render::Step::Rect) && message.as_ref() == b"Could not compute box model." {
                    self.render_done(op, Event::Rect { op, rect: None });
                    return;
                }
                let reason = if step == Step::AttributeSelector
                    || step == Step::Render(render::Step::Select)
                    || (why == Refusal::Gone
                        && (step == Step::MouseMove || step == Step::MouseDown || step == Step::MouseUp))
                {
                    Refusal::Protocol
                } else if (step == Step::Scroll || step == Step::Quads)
                    && let Some(Operation { kind: OpKind::Pointer { drop: Some(_), .. }, .. }) = self.op(op)
                    && (contains(&message, b"does not have a layout object")
                        || message.as_ref() == b"Could not compute box model.")
                {
                    Refusal::Hidden
                } else if step == Step::Hit && why == Refusal::Gone {
                    Refusal::Covered
                } else {
                    why
                };
                if reason == Refusal::Protocol {
                    self.finish_protocol(op, protocol_detail(method, &message, env.limits.text));
                } else {
                    self.finish_refused(op, reason);
                }
            }
        }
    }

    fn retry_read(&mut self, env: &Env<Limits>, kind: &PendingKind, message: &[u8]) -> bool {
        if let PendingKind::Step(op, Step::FindRoot | Step::Query) = kind
            && message == b"Node with given id does not belong to the document"
        {
            self.finish_refused(*op, Refusal::Gone);
            return true;
        }
        if let PendingKind::Step(op, Step::FindRoot | Step::Query) = kind
            && (contains(message, b"context") || contains(message, b"object"))
        {
            if let Some(Operation { page, kind: OpKind::Find { query, .. }, .. }) = self.op(*op)
                && query.within.is_none()
            {
                self.retire_document(*page);
            }
            if let Some(op) = self.op_mut(*op) {
                op.due = Some(env.now.saturating_add(env.limits.poll));
            }
            return true;
        }
        if let PendingKind::Step(
            op,
            Step::AttributeSelector | Step::AttributeValue | Step::Render(render::Step::Select),
        ) = kind
            && node_missing(message)
        {
            // A replaced node invalidated a frontend id. Start again
            // from the document, under the original deadline.
            let again = env.now.saturating_add(env.limits.poll);
            if let Some(Operation { kind: OpKind::Attribute { until, .. } | OpKind::Render { until, .. }, due, .. }) =
                self.op_mut(*op)
                && again < *until
            {
                *due = Some(again);
            } else {
                self.finish_refused(*op, Refusal::Gone);
            }
            return true;
        }
        false
    }

    fn reply(&mut self, env: &Env<Limits>, method: &[u8], kind: PendingKind, result: Value<'_>) {
        match kind {
            PendingKind::Release | PendingKind::Dialog | PendingKind::Paused(_) => {}
            PendingKind::Transfer(transfer) => self.transfer_reply(env, *transfer, result),
            PendingKind::Css(page) => self.css_enabled(env, page),
            PendingKind::Version => {
                let version = field_text(result, b"product").unwrap_or_default();
                self.phase = Phase::Ready;
                self.events.push_back(Event::Ready { version });
            }
            PendingKind::Context(person) => {
                let context = field_text(result, b"browserContextId");
                if let (Some(state), Some(context)) = (self.person_mut(person), context) {
                    state.context = Some(context.clone());
                    let directory = state.downloads.clone();
                    if !self.queue_command(
                        env,
                        b"Browser.setDownloadBehavior",
                        None,
                        &Params::Downloads { context: &context, directory: directory.as_deref() },
                        PendingKind::Downloads(person),
                    ) {
                        self.close_person_local(person);
                    }
                } else {
                    self.close_person_local(person);
                }
            }
            PendingKind::Downloads(person) => {
                if let Some(state) = self.person_mut(person) {
                    state.ready = true;
                }
            }
            PendingKind::CancelPerson(person) => self.close_person_downloads(env, person),
            PendingKind::CancelBrowser => self.close_browser_downloads(env),
            PendingKind::Target(page) => {
                let target = field_text(result, b"targetId");
                if let Some(target) = target {
                    if let Some(page_state) = self.page_mut(page) {
                        page_state.target = Some(target.clone());
                    }
                    if !self.queue_command(
                        env,
                        b"Target.attachToTarget",
                        None,
                        &Params::AttachTarget(&target),
                        PendingKind::Attach(page),
                    ) {
                        self.close_page_local(page);
                    }
                } else {
                    self.close_page_local(page);
                }
            }
            PendingKind::Attach(page) => {
                let session = field_text(result, b"sessionId");
                if let Some(session) = session {
                    if let Some(page_state) = self.page_mut(page) {
                        page_state.session = Some(session);
                    }
                    self.enable(env, page, 0);
                } else {
                    self.close_page_local(page);
                }
            }
            PendingKind::Enable(page, index) => self.enable(env, page, index.saturating_add(1)),
            PendingKind::RequestFrame(page) => self.request_frame(env, page, result),
            PendingKind::Viewport(page) => {
                let url = match self.page(page) {
                    Some(page) => Some(page.initial_url.clone()),
                    None => None,
                };
                if let Some(url) = url {
                    if let Some(page_state) = self.page_mut(page) {
                        page_state.load = Some(Load::Opening);
                        page_state.load_due = Some(env.now.saturating_add(env.limits.answer));
                    }
                    if !self.queue_page(env, page, b"Page.navigate", &Params::Url(&url), PendingKind::Navigate(page)) {
                        self.close_page_local(page);
                    }
                }
            }
            PendingKind::Navigate(page) => {
                if result.get(b"errorText").is_some() {
                    self.close_page_local(page);
                }
            }
            PendingKind::Step(op, step) => self.step_reply(env, op, method, step, result),
            PendingKind::CloseBrowser => self.close_browser_local(),
            PendingKind::ClosePage(page) => self.close_page_local(page),
            PendingKind::ClosePerson(person) => self.close_person_local(person),
        }
    }

    const ENABLE_FILES: u8 = 6;
    const ENABLE_CHOOSER: u8 = 7;

    fn enable(&mut self, env: &Env<Limits>, page: Token, index: u8) {
        // AX queries only use AX ids within one reply. DOM.getDocument
        // enables DOM events implicitly; other DOM reads need no subscription.
        const DOMAINS: [&[u8]; 4] = [b"Page.enable", b"Runtime.enable", b"Log.enable", b"Inspector.enable"];
        let position = usize::from(index);
        if let Some(method) = DOMAINS.get(position) {
            if !self.queue_page(env, page, method, &Params::Empty, PendingKind::Enable(page, index)) {
                self.close_page_local(page);
            }
        } else if position == DOMAINS.len() && self.page_requests(page) {
            if !self.queue_page(env, page, b"Network.enable", &Params::Network, PendingKind::Enable(page, index)) {
                self.close_page_local(page);
            }
        } else if position == DOMAINS.len().saturating_add(1) && self.page_requests(page) {
            if !self.queue_page(env, page, b"Page.getFrameTree", &Params::Empty, PendingKind::RequestFrame(page)) {
                self.close_page_local(page);
            }
        } else if index <= Self::ENABLE_FILES && self.page_files(page) {
            if !self.queue_page(
                env,
                page,
                b"Fetch.enable",
                &Params::FetchEnable,
                PendingKind::Enable(page, Self::ENABLE_FILES),
            ) {
                self.close_page_local(page);
            }
        } else if index <= Self::ENABLE_CHOOSER {
            if !self.queue_page(
                env,
                page,
                b"Page.setInterceptFileChooserDialog",
                &Params::InterceptChooser,
                PendingKind::Enable(page, Self::ENABLE_CHOOSER),
            ) {
                self.close_page_local(page);
            }
        } else if !self.queue_page(
            env,
            page,
            b"Emulation.setDeviceMetricsOverride",
            &Params::Viewport { width: 1280, height: 800, mobile: false },
            PendingKind::Viewport(page),
        ) {
            self.close_page_local(page);
        }
    }

    /// Takes the warning for the page's go, even if it was already reported.
    fn warn_go(&mut self, page: Token) -> bool {
        for operation in self.ops.iter_mut().flatten() {
            if operation.page == page
                && let OpKind::Go(_) = operation.kind
            {
                if !operation.warned {
                    operation.warned = true;
                    self.events.push_back(Event::Warned { op: operation.token });
                }
                return true;
            }
        }
        false
    }

    fn dialog(&mut self, env: &Env<Limits>, page: Token, params: Value<'_>) {
        let kind = field_text(params, b"type").unwrap_or_default();
        let accept = kind.as_ref() == b"beforeunload" && self.warn_go(page);
        if !self.queue_page(env, page, b"Page.handleJavaScriptDialog", &Params::Dialog { accept }, PendingKind::Dialog)
        {
            self.close_page_local(page);
        }
        if !accept {
            let message = field_text(params, b"message").unwrap_or_default();
            let limit = usize::try_from(env.limits.text).expect("text limit fits usize");
            let length = kind.len().saturating_add(2).saturating_add(message.len()).min(limit);
            let mut text = skein_lib::Writer::new(length);
            for part in [kind.as_ref(), b": ", message.as_ref()] {
                let kept = part.len().min(text.room());
                text.put(part.get(..kept).expect("prefix of part")).expect("text room checked");
            }
            self.events.push_back(Event::Trouble {
                page,
                trouble: Trouble::Dialog,
                text: text.finish(),
                url: Box::default(),
            });
        }
    }

    fn notification_page(&self, session: Option<&[u8]>) -> Option<Token> {
        for candidate in self.pages.iter().flatten() {
            if !candidate.closed && candidate.session.as_deref() == session {
                return Some(candidate.token);
            }
        }
        None
    }

    #[expect(clippy::too_many_lines, reason = "each enabled CDP event selects its own bounded fields")]
    fn notification(&mut self, env: &Env<Limits>, method: &[u8], root: Value<'_>) {
        let session = field_text(root, b"sessionId");
        let page = self.notification_page(session.as_deref());
        let params = root.get(b"params");
        match method {
            b"Fetch.requestPaused" => {
                if let (Some(page), Some(params)) = (page, params) {
                    self.request_paused(env, page, params);
                }
            }
            b"Network.requestWillBeSent" => {
                if let (Some(page), Some(params)) = (page, params) {
                    self.request_sent(env, page, params);
                }
            }
            b"Network.dataReceived" | b"Network.loadingFinished" | b"Network.loadingFailed" => {
                if let (Some(page), Some(params)) = (page, params) {
                    self.request_answered(env, page, params);
                }
            }
            b"Browser.downloadWillBegin" => {
                if let Some(params) = params {
                    self.download_begin(env, params);
                }
            }
            b"Browser.downloadProgress" => {
                if let Some(params) = params {
                    self.download_progress(env, params);
                }
            }
            b"Page.fileChooserOpened" => {
                if let Some(page) = page {
                    self.chooser_opened(env, page, params);
                }
            }
            b"Page.javascriptDialogOpening" => {
                if let (Some(page), Some(params)) = (page, params) {
                    self.dialog(env, page, params);
                }
            }
            b"Page.frameRequestedNavigation" | b"Page.frameStartedLoading" => {
                if let (Some(page), Some(params)) = (page, params) {
                    let frame = frame_id(params, b"frameId", env.limits.text);
                    let mut began = false;
                    if let Some(page) = self.page_mut(page)
                        && (page.frame.is_none() || page.frame == frame)
                        && !page.navigating
                    {
                        page.navigating = true;
                        began = true;
                    }
                    if began {
                        self.retire_document(page);
                        self.restart_reads(page, env.now, true);
                    }
                }
            }
            b"Page.frameNavigated" => self.frame_navigated(env, page, params),
            b"Page.navigatedWithinDocument" => {
                if let Some(page) = page {
                    self.retire_document(page);
                    self.loaded(page);
                }
            }
            b"Page.loadEventFired" => {
                if let Some(page) = page {
                    self.loaded(page);
                }
            }
            b"Runtime.executionContextsCleared" | b"Runtime.executionContextDestroyed" => {
                if let Some(page) = page {
                    self.retire_document(page);
                    if let Some(state) = self.page(page)
                        && !state.navigating
                    {
                        self.restart_reads(page, env.now.saturating_add(env.limits.poll), false);
                    }
                }
            }
            b"Runtime.exceptionThrown" => {
                if let (Some(page), Some(params)) = (page, params) {
                    let text = opt_text(opt_field(params.get(b"exceptionDetails"), b"text")).unwrap_or_default();
                    self.trouble(page, Trouble::Exception, text, Box::default(), env.limits.text);
                }
            }
            b"Runtime.consoleAPICalled" => {
                if let (Some(page), Some(params)) = (page, params)
                    && field_text(params, b"type").as_deref() == Some(b"error")
                {
                    let first = match field_array(params, b"args") {
                        Some(mut args) => args.next(),
                        None => None,
                    };
                    let content = match first {
                        Some(arg) => match arg.get(b"value") {
                            Some(value) => Some(value),
                            None => arg.get(b"description"),
                        },
                        None => None,
                    };
                    let text = opt_text(content).unwrap_or_default();
                    self.trouble(page, Trouble::Console, text, Box::default(), env.limits.text);
                }
            }
            b"Log.entryAdded" => {
                if let (Some(page), Some(params)) = (page, params) {
                    let entry = params.get(b"entry");
                    if opt_text(opt_field(entry, b"level")).as_deref() == Some(b"error") {
                        let text = opt_text(opt_field(entry, b"text")).unwrap_or_default();
                        let source = opt_field(entry, b"source");
                        if text.starts_with(BLOCKED_LEAVE_PROMPT)
                            && opt_text(source).as_deref() == Some(b"intervention")
                            && self.warn_go(page)
                        {
                            return;
                        }
                        if let Some(Page { css: render::Css::Enabling, .. }) = self.page(page)
                            && opt_text(source).as_deref() == Some(b"security")
                            && inspector_self_load_refused(&text)
                        {
                            return;
                        }
                        let url = opt_text(opt_field(entry, b"url")).unwrap_or_default();
                        self.trouble(page, Trouble::Log, text, url, env.limits.text);
                    }
                }
            }
            b"Inspector.targetCrashed" => {
                if let Some(page) = page {
                    self.trouble(page, Trouble::Crash, Box::default(), Box::default(), env.limits.text);
                    self.close_page_local(page);
                }
            }
            b"Target.targetCrashed" => {
                if let Some(params) = params {
                    let target = field_text(params, b"targetId");
                    let mut page = None;
                    for candidate in self.pages.iter().flatten() {
                        if !candidate.closed && candidate.target.as_deref() == target.as_deref() {
                            page = Some(candidate.token);
                            break;
                        }
                    }
                    if let Some(page) = page {
                        self.trouble(page, Trouble::Crash, Box::default(), Box::default(), env.limits.text);
                        self.close_page_local(page);
                    }
                }
            }
            _ => {}
        }
    }

    fn frame_navigated(&mut self, env: &Env<Limits>, page: Option<Token>, params: Option<Value<'_>>) {
        if let (Some(page), Some(frame)) = (page, opt_field(params, b"frame"))
            && frame.get(b"parentId").is_none()
            && let Some(state) = self.page_mut(page)
        {
            state.frame = frame_id(frame, b"id", env.limits.text);
            if !state.navigating {
                self.retire_document(page);
                self.restart_reads(page, env.now, true);
            }
        }
        if let Some(page) = page
            && opt_text(opt_field(params, b"type")).as_deref() == Some(b"BackForwardCacheRestore")
            && opt_field(opt_field(params, b"frame"), b"parentId").is_none()
        {
            self.loaded(page);
        }
    }

    fn trouble(&mut self, page: Token, trouble: Trouble, text: Box<[u8]>, url: Box<[u8]>, limit: u32) {
        self.events.push_back(Event::Trouble { page, trouble, text: cut_text(text, limit), url: cut_text(url, limit) });
    }

    fn restart_reads(&mut self, page: Token, at: Time, attributes: bool) {
        for op in self.ops.iter_mut().flatten() {
            if op.page == page && restarts_on_document(&op.kind, attributes) && (attributes || op.due.is_none()) {
                op.due = Some(at);
            }
        }
        let ops = &self.ops;
        let outgoing = &mut self.outgoing;
        self.pending.retain(|pending| {
            if let PendingKind::Step(token, _) = pending.kind {
                for op in ops.iter().flatten() {
                    if op.token == token && op.page == page && restarts_on_document(&op.kind, attributes) {
                        outgoing.retain(|command| command.id != pending.id);
                        return false;
                    }
                }
            }
            true
        });
    }

    fn loaded(&mut self, page: Token) {
        let load = match self.page_mut(page) {
            Some(page) => {
                page.navigating = false;
                page.load_due = None;
                page.load.take()
            }
            None => None,
        };
        match load {
            Some(Load::Opening) => {
                if let Some(page_state) = self.page_mut(page) {
                    page_state.opening = false;
                }
                self.events.push_back(Event::Opened { page });
            }
            Some(Load::Go(op)) => self.finish_done(op),
            None => {}
        }
    }

    fn end(&mut self, why: Ending, detail: Box<[u8]>) {
        for slot in &mut self.ops {
            if let Some(op) = slot.take() {
                self.events.push_back(Event::Refused { op: op.token, why: Refusal::Crashed, detail: Box::default() });
            }
        }
        self.events.push_back(Event::Ended { why, detail });
        self.crash();
    }

    fn crash(&mut self) {
        self.pending.clear();
        self.outgoing.clear();
        self.close_browser_local();
    }
}

fn result_object(value: Value<'_>) -> Option<Box<[u8]>> {
    let object = match value.get(b"result") {
        Some(object) => object,
        None => value.get(b"object")?,
    };
    field_text(object, b"objectId")
}

fn frame_id(value: Value<'_>, key: &[u8], limit: u32) -> Option<Box<[u8]>> {
    let text = field_text(value, key)?;
    let length = text.len().min(usize::try_from(limit).expect("u32 fits usize"));
    Some(Box::from(text.get(..length).expect("length is within frame identity")))
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    crate::find::words(haystack, needle)
}

#[cfg(test)]
mod tests {
    use super::{Document, ax_states, contains};

    #[test]
    fn pressed_reads_only_true_accessibility_properties() {
        const ROWS: &[(&[u8], bool)] = &[
            (br#"{"properties":[{"name":"pressed","value":{"type":"tristate","value":"true"}}]}"#, true),
            (br#"{"properties":[{"name":"pressed","value":{"type":"boolean","value":true}}]}"#, true),
            (br#"{"properties":[{"name":"pressed","value":{"type":"tristate","value":"false"}}]}"#, false),
            (br#"{"properties":[{"name":"pressed","value":{"type":"tristate","value":"mixed"}}]}"#, false),
            (b"{}", false),
        ];
        for &(json, expected) in ROWS {
            let document = Document::parse(json, 1024).expect("valid accessibility node");
            assert_eq!(ax_states(document.root()).pressed, expected, "node {json:?}");
        }
    }

    #[test]
    fn contains_takes_an_empty_needle() {
        const HAYSTACKS: &[&[u8]] = &[b"browser", b""];
        for haystack in HAYSTACKS {
            assert!(contains(haystack, b""), "haystack {haystack:?}");
        }
    }
}

impl Browser {
    fn op_page(&self, token: Token) -> Option<Token> {
        Some(self.op(token)?.page)
    }

    fn pointer_node(&self, token: Token) -> Option<u64> {
        if let OpKind::Pointer { node, .. } = &self.op(token)?.kind { Some(*node) } else { None }
    }

    fn pointer_hit_node(&self, token: Token) -> Option<u64> {
        if let OpKind::Pointer { hit, .. } = &self.op(token)?.kind { *hit } else { None }
    }

    fn type_detail(&self, token: Token) -> Option<(Box<[u8]>, Entry)> {
        if let OpKind::Type { text, entry } = &self.op(token)?.kind { Some((text.clone(), *entry)) } else { None }
    }

    fn key_state(&self, token: Token) -> Option<(Key, bool)> {
        if let OpKind::Key { key, shift } = &self.op(token)?.kind { Some((*key, *shift)) } else { None }
    }

    fn query_document(&mut self, env: &Env<Limits>, token: Token, object: &[u8]) {
        let Some(Operation { kind: OpKind::Find { query, .. }, .. }) = self.op(token) else { return };
        let query = query.clone();
        let name = match query.matching {
            Match::Exact => Some(query.name.as_ref()),
            Match::Words | Match::ParagraphText => None,
        };
        let role = (query.matching != Match::ParagraphText).then_some(query.role.as_ref());
        self.issue_step(env, token, b"Accessibility.queryAXTree", &Params::Query { object, role, name }, Step::Query);
    }

    #[expect(clippy::too_many_lines, reason = "one match lists the reply transition for each operation step")]
    fn step_reply(&mut self, env: &Env<Limits>, token: Token, method: &[u8], step: Step, result: Value<'_>) {
        match step {
            Step::FrontFind => self.find_document(env, token),
            Step::FrontSnapshot => {
                self.issue_step(env, token, b"Accessibility.getFullAXTree", &Params::Empty, Step::Snapshot);
            }
            Step::FrontScreenshot => {
                self.issue_step(env, token, b"Page.captureScreenshot", &Params::Empty, Step::Screenshot);
            }
            Step::History => {
                let current = field_i64(result, b"currentIndex");
                let entries = field_array(result, b"entries");
                let direction = if let Some(Operation { kind: OpKind::Go(Go::Back), .. }) = self.op(token) {
                    Some(-1_i64)
                } else if let Some(Operation { kind: OpKind::Go(Go::Forward), .. }) = self.op(token) {
                    Some(1_i64)
                } else {
                    None
                };
                let Some(current) = current else {
                    self.finish_protocol(token, protocol_detail(method, b"malformed reply", env.limits.text));
                    return;
                };
                let Some(entries) = entries else {
                    self.finish_protocol(token, protocol_detail(method, b"malformed reply", env.limits.text));
                    return;
                };
                let Some(direction) = direction else {
                    self.finish_protocol(token, protocol_detail(method, b"malformed reply", env.limits.text));
                    return;
                };
                let Some(wanted) = current.checked_add(direction) else {
                    self.finish_refused(token, Refusal::Gone);
                    return;
                };
                let mut entry_id = None;
                for (index, entry) in entries.enumerate() {
                    if i64::try_from(index).ok() == Some(wanted) {
                        entry_id = field_u64(entry, b"id");
                        break;
                    }
                }
                if let Some(id) = entry_id {
                    if let Some(page) = self.op_page(token)
                        && let Some(page_state) = self.page_mut(page)
                    {
                        page_state.load = Some(Load::Go(token));
                        page_state.load_due = Some(env.now.saturating_add(env.limits.answer));
                    }
                    self.issue_step(env, token, b"Page.navigateToHistoryEntry", &Params::HistoryEntry(id), Step::Go);
                } else {
                    self.finish_refused(token, Refusal::Gone);
                }
            }
            Step::Go => {
                if result.get(b"errorText").is_some() {
                    let error = field_text(result, b"errorText").unwrap_or(Box::from(b"malformed reply".as_slice()));
                    self.finish_protocol(token, protocol_detail(method, &error, env.limits.text));
                    return;
                }
                let page = self.op_page(token);
                if let Some(page) = page
                    && let Some(page_state) = self.page_mut(page)
                {
                    page_state.load = Some(Load::Go(token));
                }
            }
            Step::FindRoot => {
                if let Some(object) = result_object(result) {
                    self.found_root(env, token, object);
                } else {
                    self.finish_protocol(token, protocol_detail(method, b"malformed reply", env.limits.text));
                }
            }
            Step::Query => {
                let Some(nodes) = field_array(result, b"nodes") else {
                    self.finish_protocol(token, protocol_detail(method, b"malformed reply", env.limits.text));
                    return;
                };
                if let Some(op) = self.op_mut(token)
                    && let OpKind::Find { query, seen, more, next, .. } = &mut op.kind
                {
                    seen.clear();
                    *more = collect_seen(nodes, query, env.limits.text, seen);
                    *next = 0;
                }
                let needs_box = if let Some(Operation { kind: OpKind::Find { query, seen, .. }, .. }) = self.op(token) {
                    query.boxes && !seen.is_empty()
                } else {
                    false
                };
                if needs_box {
                    self.next_find_box(env, token);
                } else {
                    self.finish_find(env, token);
                }
            }
            Step::Box => {
                let rect = parse_rect(result);
                if let Some(op) = self.op_mut(token)
                    && let OpKind::Find { seen, next, .. } = &mut op.kind
                {
                    if let Some(seen) = seen.get_mut(*next) {
                        seen.rect = rect;
                    }
                    *next = next.saturating_add(1);
                }
                let remaining = if let Some(Operation { kind: OpKind::Find { seen, next, .. }, .. }) = self.op(token) {
                    *next < seen.len()
                } else {
                    false
                };
                if remaining {
                    self.next_find_box(env, token);
                } else {
                    self.finish_find(env, token);
                }
            }
            Step::Scroll => {
                if let Some(Operation { kind: OpKind::Pointer { node, drop, .. }, .. }) = self.op(token) {
                    let node = *node;
                    if drop.is_some() {
                        self.issue_step(env, token, b"DOM.getContentQuads", &Params::Quads(node), Step::Quads);
                    } else {
                        self.issue_step(
                            env,
                            token,
                            b"Accessibility.getPartialAXTree",
                            &Params::Backend(node),
                            Step::Accessibility,
                        );
                    }
                }
            }
            Step::Accessibility => {
                let first = match field_array(result, b"nodes") {
                    Some(mut nodes) => nodes.next(),
                    None => None,
                };
                let disabled = match first {
                    Some(node) => ax_disabled(node),
                    None => false,
                };
                if disabled {
                    self.finish_refused(token, Refusal::Disabled);
                    return;
                }
                let node = self.pointer_node(token);
                if let Some(node) = node {
                    self.issue_step(env, token, b"DOM.getContentQuads", &Params::Quads(node), Step::Quads);
                }
            }
            Step::Quads => {
                let Some(rect) = parse_rect(result) else {
                    self.finish_refused(token, Refusal::Hidden);
                    return;
                };
                let point = match self.op(token) {
                    Some(Operation { kind: OpKind::Pointer { point, .. }, .. }) => *point,
                    Some(_) | None => None,
                };
                let Some((x, y)) = crate::find::position(rect, point) else {
                    self.finish_refused(token, Refusal::Hidden);
                    return;
                };
                if let Some(op) = self.op_mut(token)
                    && let OpKind::Pointer { at, .. } = &mut op.kind
                {
                    *at = Some((x, y));
                }
                self.issue_step(env, token, b"Page.getLayoutMetrics", &Params::Empty, Step::Metrics);
            }
            Step::Metrics => {
                // Quads and mouse events use viewport coordinates; the DOM
                // hit test uses document coordinates after a scroll.
                let offset = viewport_offset(result);
                let at = match self.op(token) {
                    Some(Operation { kind: OpKind::Pointer { at, .. }, .. }) => *at,
                    Some(_) | None => None,
                };
                if let (Some((x, y)), Some((page_x, page_y))) = (at, offset) {
                    self.issue_step(
                        env,
                        token,
                        b"DOM.getNodeForLocation",
                        &Params::Point { x: x.saturating_add(page_x), y: y.saturating_add(page_y) },
                        Step::Hit,
                    );
                } else {
                    self.finish_protocol(token, protocol_detail(method, b"malformed reply", env.limits.text));
                }
            }
            Step::Hit => {
                let hit = field_u64(result, b"backendNodeId");
                let node = self.pointer_node(token);
                match (hit, node) {
                    (Some(hit), Some(node)) if hit == node => self.pointer_hit(env, token, hit),
                    (Some(hit), Some(node)) => {
                        if let Some(op) = self.op_mut(token)
                            && let OpKind::Pointer { hit: slot, .. } = &mut op.kind
                        {
                            *slot = Some(hit);
                        }
                        self.issue_step(
                            env,
                            token,
                            b"DOM.describeNode",
                            &Params::Describe { backend: node, depth: -1 },
                            Step::Describe,
                        );
                    }
                    _ => self.finish_refused(token, Refusal::Covered),
                }
            }
            Step::Describe => {
                let hit = self.pointer_hit_node(token);
                if let Some(hit) = hit
                    && subtree_has(result.get(b"node"), hit)
                {
                    self.pointer_hit(env, token, hit);
                    return;
                }
                self.finish_refused(token, Refusal::Covered);
            }
            Step::MouseMove => self.mouse(env, token, Step::MouseDown),
            Step::MouseDown => self.mouse(env, token, Step::MouseUp),
            Step::Viewport | Step::MouseUp | Step::Insert | Step::KeyUp => self.finish_done(token),
            Step::TypeNode { node } => {
                let name = match result.get(b"node") {
                    Some(node) => field_text(node, b"nodeName"),
                    None => None,
                };
                let Some(name) = name else {
                    self.finish_protocol(token, protocol_detail(method, b"malformed reply", env.limits.text));
                    return;
                };
                if name.as_ref() == b"INPUT"
                    && let Some(Operation { kind: OpKind::Type { text, .. }, .. }) = self.op_mut(token)
                {
                    // A person's paste strips CR/LF in single-line inputs. Chromium's
                    // insertText would turn them into spaces before the value sanitizer.
                    let mut pasted = Vec::with_capacity(text.len());
                    for byte in text.iter() {
                        if *byte != b'\r' && *byte != b'\n' {
                            pasted.push(*byte);
                        }
                    }
                    *text = pasted.into_boxed_slice();
                }
                self.issue_step(env, token, b"DOM.focus", &Params::Backend(node), Step::Focus);
            }
            Step::PasteFocus(node) => self.focused_paste(env, token, node),
            Step::Focus => {
                let detail = self.type_detail(token);
                match detail {
                    Some((text, Entry::Compose)) => self.issue_step(
                        env,
                        token,
                        b"Input.imeSetComposition",
                        &Params::Composition(&text),
                        Step::Insert,
                    ),
                    Some((text, Entry::Insert)) => {
                        self.issue_step(env, token, b"Input.insertText", &Params::Text(&text), Step::Insert);
                    }
                    Some((_, Entry::Keys)) => self.issue_character(env, token, 0, true),
                    None => {}
                }
            }
            Step::Character { offset, down } => self.issue_character(env, token, offset, !down),
            Step::KeyDown => {
                let key = self.key_state(token);
                if let Some((key, shift)) = key {
                    self.issue_key(env, token, key, shift, false);
                }
            }
            Step::AttributeRoot | Step::AttributeSelector | Step::AttributeValue => {
                self.attribute_reply(env, token, method, step, result);
            }
            Step::Render(step) => self.render_reply(env, token, method, step, result),
            Step::Tabs => self.tabs_reply(env, token, result),
            Step::Address => {
                let current = field_i64(result, b"currentIndex");
                let entries = field_array(result, b"entries");
                let (Some(current), Some(entries)) = (current, entries) else {
                    self.finish_protocol(token, protocol_detail(method, b"malformed reply", env.limits.text));
                    return;
                };
                let mut url = None;
                for (index, entry) in entries.enumerate() {
                    if i64::try_from(index).ok() == Some(current) {
                        url = field_text(entry, b"url");
                        break;
                    }
                }
                let Some(url) = url else {
                    self.finish_protocol(token, protocol_detail(method, b"malformed reply", env.limits.text));
                    return;
                };
                if url.len() > usize::try_from(env.limits.text).expect("text limit fits usize") {
                    self.finish_refused(token, Refusal::Limit);
                } else if self.remove_op(token).is_some() {
                    self.events.push_back(Event::Address { op: token, url });
                }
            }
            Step::Snapshot => {
                let text = snapshot(result, env.limits.snapshot, env.limits.text);
                if self.remove_op(token).is_some() {
                    self.events.push_back(Event::Snapshot { op: token, text });
                }
            }
            Step::Screenshot => {
                let png = match field_text(result, b"data") {
                    Some(base64) => {
                        skein_lib::base64::decode(skein_lib::base64::Alphabet::Standard, &base64, env.limits.screenshot)
                            .ok()
                    }
                    None => None,
                };
                if let Some(png) = png {
                    if self.remove_op(token).is_some() {
                        self.events.push_back(Event::Screenshot { op: token, png });
                    }
                } else {
                    self.finish_refused(token, Refusal::Limit);
                }
            }
        }
    }

    fn next_find_box(&mut self, env: &Env<Limits>, token: Token) {
        let node = if let Some(Operation { kind: OpKind::Find { seen, next, .. }, .. }) = self.op(token) {
            match seen.get(*next) {
                Some(seen) => Some(seen.node),
                None => None,
            }
        } else {
            None
        };
        if let Some(node) = node {
            self.issue_step(env, token, b"DOM.getContentQuads", &Params::Quads(node), Step::Box);
        } else {
            self.finish_find(env, token);
        }
    }

    fn finish_find(&mut self, env: &Env<Limits>, token: Token) {
        let Some(mut op) = self.remove_op(token) else {
            return;
        };
        let OpKind::Find { query, expect, seen, more, .. } = op.kind else {
            return;
        };
        match expect {
            None => self.events.push_back(Event::Found { op: token, seen, more }),
            Some((expect, until)) => {
                let count = seen.len().saturating_add(more);
                let met = match expect {
                    Expect::Present => count > 0,
                    Expect::Count(wanted) => count == wanted,
                    Expect::Absent => count == 0,
                };
                if met {
                    self.events.push_back(Event::Met { op: token, seen });
                } else if env.now >= until {
                    self.events.push_back(Event::Missed { op: token, seen, more });
                } else {
                    op.kind = OpKind::Find {
                        query,
                        expect: Some((expect, until)),
                        seen: List::with_capacity(env.limits.matches),
                        more: 0,
                        next: 0,
                    };
                    op.due = Some(env.now.saturating_add(env.limits.poll).min(until));
                    let accepted = self.insert_op(op, env.limits.ops);
                    assert!(accepted, "the same operation's slot is reusable");
                }
            }
        }
    }

    fn mouse(&mut self, env: &Env<Limits>, token: Token, step: Step) {
        let method = b"Input.dispatchMouseEvent";
        let at = if let Some(Operation { kind: OpKind::Pointer { at, .. }, .. }) = self.op(token) { *at } else { None };
        let Some((x, y)) = at else {
            self.finish_protocol(token, protocol_detail(method, b"malformed reply", env.limits.text));
            return;
        };
        let (kind, pressed) = match step {
            Step::MouseMove => (b"mouseMoved".as_slice(), false),
            Step::MouseDown => (b"mousePressed".as_slice(), true),
            Step::MouseUp => (b"mouseReleased".as_slice(), false),
            Step::History
            | Step::Go
            | Step::FrontFind
            | Step::FrontSnapshot
            | Step::FrontScreenshot
            | Step::FindRoot
            | Step::Query
            | Step::Box
            | Step::Scroll
            | Step::Accessibility
            | Step::Quads
            | Step::Metrics
            | Step::Hit
            | Step::Describe
            | Step::TypeNode { .. }
            | Step::Focus
            | Step::PasteFocus(_)
            | Step::Insert
            | Step::KeyDown
            | Step::KeyUp
            | Step::Character { .. }
            | Step::AttributeRoot
            | Step::AttributeSelector
            | Step::AttributeValue
            | Step::Render(_)
            | Step::Tabs
            | Step::Viewport
            | Step::Address
            | Step::Snapshot
            | Step::Screenshot => unreachable!("only mouse steps reach mouse"),
        };
        self.issue_step(env, token, b"Input.dispatchMouseEvent", &Params::Mouse { kind, x, y, pressed }, step);
    }
}

mod attribute;
mod tabs;

#[cfg(test)]
#[path = "browser/type_tests.rs"]
mod type_tests;

#[cfg(test)]
mod download_tests;

mod document;
mod download;
mod files;
mod render;
mod request;
mod transfer;

#[cfg(test)]
mod request_tests;

#[cfg(test)]
mod cdp_tests;

#[cfg(test)]
mod credit_tests;
#[cfg(test)]
mod ending_tests;

#[cfg(test)]
mod press_tests;

fn restarts_on_document(kind: &OpKind, navigation: bool) -> bool {
    match kind {
        OpKind::Find { query, .. } => navigation || query.within.is_none(),
        OpKind::Attribute { .. } | OpKind::Render { .. } => navigation,
        OpKind::Go(_)
        | OpKind::Pointer { .. }
        | OpKind::FileInput(_)
        | OpKind::Type { .. }
        | OpKind::Key { .. }
        | OpKind::Tabs
        | OpKind::Viewport
        | OpKind::Address
        | OpKind::Snapshot
        | OpKind::Screenshot => false,
    }
}

fn inspector_self_load_refused(text: &[u8]) -> bool {
    const FRAME: &[u8] = b" from frame with URL ";
    if let Some(urls) = text.strip_prefix(b"Unsafe attempt to load URL ")
        && let Some(at) = skein_lib::bytes::find(urls, FRAME)
        && let Some((url, frame)) = urls.split_at_checked(at)
        && !url.is_empty()
        && let Some(frame) = frame.strip_prefix(FRAME)
        && let Some(after_url) = frame.strip_prefix(url)
    {
        return after_url.starts_with(b".");
    }
    false
}

fn node_missing(message: &[u8]) -> bool {
    contains(message, b"No node found")
        || contains(message, b"Node is detached from document")
        || contains(message, b"Could not find node")
        || contains(message, b"Cannot find node")
        || contains(message, b"No node with given id")
}

fn cut_text(text: Box<[u8]>, limit: u32) -> Box<[u8]> {
    let limit = usize::try_from(limit).expect("u32 fits usize");
    if text.len() > limit { Box::from(text.get(..limit).expect("text is longer than limit")) } else { text }
}

fn bounded_detail(detail: &[u8], limit: u32) -> Box<[u8]> {
    let length = detail.len().min(usize::try_from(limit).expect("text limit fits usize"));
    Box::from(detail.get(..length).expect("prefix within detail"))
}

fn protocol_detail(method: &[u8], message: &[u8], limit: u32) -> Box<[u8]> {
    let limit = usize::try_from(limit).expect("text limit fits usize");
    let length = method.len().saturating_add(2).saturating_add(message.len()).min(limit);
    let mut text = skein_lib::Writer::new(length);
    for part in [method, b": ", message] {
        let kept = part.len().min(text.room());
        text.put(part.get(..kept).expect("prefix of part")).expect("text room checked");
    }
    text.finish()
}
