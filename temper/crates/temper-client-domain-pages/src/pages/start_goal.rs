//! Starting a goal from a request or a draft (temper/docs/design/client/pages/goal.md, 3).
use super::{Pages, Request, goal, needs::Toasted};
use crate::{Address, Limits, owner::Owner};
use alloc::boxed::Box;
use jig_client::{Client, Key, Outcome, Told, contract as c, shapes};
use skein_lib::{Env, Queue, Writer};
use temper_client_protocol_wire::v1::Record;

#[derive(Debug)]
#[expect(
    clippy::partial_pub_fields,
    reason = "fields are sheet state; correlation and name-following state stay private"
)]
pub struct StartGoal {
    pub project: u32,
    pub given: Option<Box<[u8]>>,
    pub chat: Option<u64>,
    pub landed: Option<super::work::LandedDraft>,
    pub request: Box<[u8]>,
    pub draft: Box<[u8]>,
    pub name: Box<[u8]>,
    pub way: Option<u32>,
    pub default: Option<u32>,
    pub body: Option<Box<[u8]>>,
    pub always: bool,
    pub pending: Option<Key>,
    pub error: Option<Failure>,
    named: bool,
    request_error: Option<RequestError>,
    sent: Option<Sent>,
}
#[derive(Debug)]
pub enum Failure {
    Refused(c::Refusal),
    NotOffered(shapes::NotOffered),
    Outcome(Outcome),
    TooLong,
    TypedProvenance,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RequestError {
    TooLong,
    TypedProvenance,
}

#[derive(Debug)]
enum Sent {
    Create,
    Propose(c::Recipient),
}

/// The goal's title and draft provenance (client/pages/goal.md, 3).
#[must_use]
pub fn words(name: &[u8], path: &[u8], chat: Option<u64>, always: bool) -> Box<[u8]> {
    let path = path.trim_ascii();
    with_words(name, Some(path), chat, &[b"Build ", path, b"."], always)
}

fn request_words(name: &[u8], path: &[u8], chat: Option<u64>, request: &[u8], always: bool) -> Box<[u8]> {
    if path.is_empty() {
        with_words(name, None, chat, &[request], always)
    } else if request.is_empty() {
        words(name, path, chat, always)
    } else {
        with_words(name, Some(path), chat, &[b"Build ", path, b".\n\n", request], always)
    }
}

fn provenance_prefix(line: &[u8]) -> bool {
    line.starts_with(b"Draft: ") || line.starts_with(b"Chat: ")
}

fn request_has_provenance(request: &[u8]) -> bool {
    // Trimming can expose a prefix on the first written line.
    if provenance_prefix(request.trim_ascii_start()) {
        return true;
    }
    for (at, byte) in request.iter().enumerate() {
        if skein_lib::bytes::is_line_end(*byte)
            && let Some(rest) = request.get(at.saturating_add(1)..)
            && provenance_prefix(rest)
        {
            return true;
        }
    }
    false
}

/// Write the title and provenance ahead of the body (temper/docs/design/domain/goal-provenance.md, 1).
pub(super) fn with_words(
    name: &[u8],
    draft: Option<&[u8]>,
    chat: Option<u64>,
    body: &[&[u8]],
    always: bool,
) -> Box<[u8]> {
    const DRAFT: &[u8] = b"\nDraft: ";
    const CHAT: &[u8] = b"\nChat: T";
    const BODY: &[u8] = b"\n\n";
    const ASKS: &[u8] = b"\nAsks: always";
    let mut size = name.len().checked_add(BODY.len()).expect("title and separator fit");
    if let Some(path) = draft {
        size = size.checked_add(DRAFT.len()).expect("draft prefix fits");
        size = size.checked_add(path.len()).expect("draft path fits");
    }
    let number = match chat {
        Some(number) => Some(skein_lib::Decimal::of(number)),
        None => None,
    };
    if let Some(number) = &number {
        size = size.checked_add(CHAT.len()).expect("chat prefix fits");
        size = size.checked_add(number.as_bytes().len()).expect("chat words fit");
    }
    for part in body {
        size = size.checked_add(part.len()).expect("body words fit");
    }
    if always {
        size = size.checked_add(ASKS.len()).expect("asks words fit");
    }
    let mut words = Writer::new(size);
    words.put(name).expect("measured name");
    if let Some(path) = draft {
        words.put(DRAFT).expect("measured draft prefix");
        words.put(path).expect("measured path");
    }
    if let Some(number) = number {
        words.put(CHAT).expect("measured chat prefix");
        words.put(number.as_bytes()).expect("measured chat number");
    }
    words.put(BODY).expect("measured separator");
    for part in body {
        words.put(part).expect("measured body words");
    }
    if always {
        words.put(ASKS).expect("measured asks");
    }
    words.finish()
}

/// The first tracked template not ended by its requester (client/pages/work.md, 1, Ways).
#[must_use]
pub fn default_way(me: &c::Me, project: u32) -> Option<u32> {
    let mut first = None;
    for member in &me.projects {
        if member.project == project {
            for template in &member.templates {
                if template.tracked.is_some() && template.flags.ended_by != c::EndedBy::Requester {
                    first = Some(match first {
                        Some(number) => template.number.min(number),
                        None => template.number,
                    });
                }
            }
        }
    }
    first
}

/// Nothing to fund a goal, and why (client/pages/goal.md, 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfunded {
    Held,
    Empty,
}

#[must_use]
pub fn unfunded(me: &c::Me, project: u32, way: Option<u32>) -> Option<Unfunded> {
    if let Some(way) = way
        && let Some(template) = shapes::template(me, project, way)
    {
        match template.budget {
            c::TemplateBudget::Amount(_) => return None,
            c::TemplateBudget::AsAllowed { .. } | c::TemplateBudget::Given => {}
        }
    }
    for member in &me.projects {
        if member.project == project
            && let Some(creating) = &member.creating
        {
            if creating.within.budget != 0 {
                return None;
            }
            if let Some(pool) = &member.pool
                && pool.numbers.reserved > 0
            {
                return Some(Unfunded::Held);
            }
            return Some(Unfunded::Empty);
        }
    }
    None
}

#[must_use]
pub fn preferred_way(me: &c::Me, project: u32, configured: Option<u32>) -> Option<u32> {
    if let Some(number) = configured
        && let Some(template) = shapes::template(me, project, number)
        && template.tracked.is_some()
        && template.flags.ended_by != c::EndedBy::Requester
    {
        return Some(number);
    }
    default_way(me, project)
}

pub(super) fn open(pages: &mut Pages, client: &Client, draft: Option<Box<[u8]>>, chat: Option<u64>) {
    if pages.start.is_some() {
        return;
    }
    let Some(me) = pages.me(client) else { return };
    let (mut draft, given) = match (draft, chat) {
        (Some(path), Some(_)) => (path, true),
        (None, None) => (Box::default(), false),
        (Some(_), None) | (None, Some(_)) => return,
    };
    let project = if !given {
        super::conversation_project(pages)
    } else if let Some(page) = &pages.chat {
        match page.task(client) {
            Some(task) => Some(task.project),
            None => None,
        }
    } else if let Some(page) = &pages.task {
        match page.document(client) {
            Some(task) => Some(task.project),
            None => None,
        }
    } else {
        super::conversation_project(pages)
    };
    let Some(project) = project else { return };
    let body = if given && let Some(page) = &pages.chat {
        let Some(task) = page.task(client) else { return };
        let Some(document) = &page.draft else { return };
        if Some(page.task) != chat || document.body.is_empty() {
            return;
        }
        let mut creating = false;
        for member in &me.projects {
            if member.project == task.project && member.creating.is_some() {
                creating = true;
            }
        }
        if !creating {
            return;
        }
        draft = super::chat::sheet::path(&super::chat::document::slug(&document.title));
        Some(document.body.clone())
    } else {
        None
    };
    let draft: Box<[u8]> = draft.trim_ascii().into();
    if given && draft.is_empty() {
        return;
    }
    let file = goal::file_of(&draft);
    let name = file.strip_suffix(b".md").unwrap_or(file).into();
    let way = default_way(me, project);
    pages.start = Some(StartGoal {
        project,
        given: if given { Some(draft.clone()) } else { None },
        chat,
        landed: None,
        request: Box::default(),
        draft,
        name,
        way,
        default: way,
        body,
        always: false,
        pending: None,
        error: None,
        named: false,
        request_error: None,
        sent: None,
    });
}

pub(super) fn open_landed(
    pages: &mut Pages,
    env: &Env<Limits>,
    client: &Client,
    draft: super::work::LandedDraft,
    run: bool,
    out: &mut Queue<Request>,
) {
    if pages.start.is_some() || !draft.listed {
        return;
    }
    let Some(project) = super::work_project(&pages.address) else { return };
    open(pages, client, None, None);
    let me = pages.me(client);
    let Some(start) = &mut pages.start else { return };
    let file = goal::file_of(&draft.path);
    start.project = project;
    start.name = file.strip_suffix(b".md").unwrap_or(file).into();
    start.given = Some(draft.path.clone());
    start.draft.clone_from(&draft.path);
    start.landed = Some(draft);
    if run {
        start.send(env, me, &mut pages.serial, out);
    }
}
impl StartGoal {
    /// The required fields are present and no start is pending.
    #[must_use]
    pub fn ready(&self) -> bool {
        self.pending.is_none()
            && !self.name.trim_ascii().is_empty()
            && (self.request_error.is_some()
                || !self.request.trim_ascii().is_empty()
                || !self.draft.trim_ascii().is_empty())
    }

    pub(super) fn request_field(&mut self, words: Box<[u8]>, bound: u32) {
        if self.chat.is_some() || self.pending.is_some() {
            return;
        }
        let trimmed = words.trim_ascii();
        let size = skein_lib::length::usize_of(bound);
        let over = trimmed.len() > size;
        // Keep the refusal even if the displayed prefix drops the offending line.
        self.request_error = if request_has_provenance(&words) {
            Some(RequestError::TypedProvenance)
        } else if over {
            Some(RequestError::TooLong)
        } else {
            None
        };
        self.request = if words.len() <= size {
            words
        } else if over {
            super::composer::held(words, bound).0
        } else {
            trimmed.into()
        };
        self.error = None;
    }

    pub(super) fn draft_field(&mut self, words: Box<[u8]>) {
        if self.given.is_some() || self.pending.is_some() {
            return;
        }
        if !self.named {
            let file = goal::file_of(words.trim_ascii());
            self.name = file.strip_suffix(b".md").unwrap_or(file).into();
        }
        self.draft = words;
        self.error = None;
    }

    pub(super) fn name(&mut self, words: Box<[u8]>) {
        if self.pending.is_none() {
            self.named = true;
            self.name = words;
            self.error = None;
        }
    }
    pub(super) fn asks(&mut self, always: bool) {
        if self.pending.is_none() {
            self.always = always;
            self.error = None;
        }
    }
    pub(super) fn way(&mut self, me: Option<&c::Me>, number: u32) {
        if self.pending.is_none()
            && let Some(me) = me
            && let Some(template) = shapes::template(me, self.project, number)
            && template.tracked.is_some()
            && template.flags.ended_by != c::EndedBy::Requester
        {
            self.way = Some(number);
            self.error = None;
        }
    }
    pub(super) fn send(&mut self, env: &Env<Limits>, me: Option<&c::Me>, serial: &mut u64, out: &mut Queue<Request>) {
        if !self.ready() {
            return;
        }
        let name = self.name.trim_ascii();
        if self.request_error == Some(RequestError::TypedProvenance)
            || provenance_prefix(name)
            || skein_lib::bytes::line_end(&self.name).is_some()
            || skein_lib::bytes::line_end(&self.draft).is_some()
        {
            self.error = Some(Failure::TypedProvenance);
            return;
        }
        let Some(me) = me else { return };
        if unfunded(me, self.project, self.way).is_some() {
            return;
        }
        let Some(way) = self.way else {
            self.error = Some(Failure::NotOffered(shapes::NotOffered::Template));
            return;
        };
        self.draft = self.draft.trim_ascii().into();
        let request = self.request.trim_ascii();
        let receiving = &env.limits.client.domain;
        let field_bound = if self.body.is_some() { receiving.long_text } else { receiving.text };
        let bound = if request.is_empty() { field_bound } else { receiving.long_text };
        if self.request_error == Some(RequestError::TooLong)
            || c::Text::new(self.name.clone(), field_bound).is_err()
            || c::Text::new(self.draft.clone(), field_bound).is_err()
        {
            self.error = Some(Failure::TooLong);
            return;
        }
        let mut bytes = if let Some(body) = &self.body {
            super::chat::sheet::snapshot(name, &self.draft, body, self.chat)
        } else {
            request_words(name, &self.draft, self.chat, request, self.always)
        };
        if self.body.is_some() && self.always {
            let mut writer = Writer::new(bytes.len().checked_add(b"\nAsks: always".len()).expect("asks words fit"));
            writer.put(&bytes).expect("measured snapshot");
            writer.put(b"\nAsks: always").expect("measured asks");
            bytes = writer.finish();
        }
        let Ok(words) = c::Text::new(bytes, bound) else {
            self.error = Some(Failure::TooLong);
            return;
        };
        let executor = match shapes::template(me, self.project, way) {
            Some(template) => match template.executor {
                c::TemplateExecutor::Charter(charter) => c::Executor::Agent { charter },
                c::TemplateExecutor::Chosen => c::Executor::Agent { charter: 1 },
            },
            None => c::Executor::Agent { charter: 1 },
        };
        let mut budget = 0;
        for member in &me.projects {
            if member.project == self.project
                && let Some(creating) = &member.creating
            {
                budget = creating.within.budget;
            }
        }
        let draft = shapes::GoalDraft { words, executor, budget, deadline: None, priority: None, llm: None };
        let reason: &[u8] = if self.draft.is_empty() { b"Started from its request" } else { b"Started from its draft" };
        let reason = c::Text::new(reason.into(), bound);
        let Ok(reason) = reason else {
            self.error = Some(Failure::TooLong);
            return;
        };
        let (ask, sent) = match shapes::set_goal_from(me, self.project, way, draft, reason) {
            shapes::Judged::Create(ask) => (ask, Sent::Create),
            shapes::Judged::Propose { ask, to } => (ask, Sent::Propose(to)),
            shapes::Judged::Refused(why) => {
                self.error = Some(Failure::Refused(why));
                return;
            }
            shapes::Judged::NotOffered(why) => {
                self.error = Some(Failure::NotOffered(why));
                return;
            }
        };
        *serial = serial.checked_add(1).expect("page keys fit");
        let key = Key { asker: Owner::Pages.asker(), number: *serial };
        self.pending = Some(key);
        self.sent = Some(sent);
        self.error = None;
        out.push(Request::Client(jig_client::Event::Send {
            key,
            name: None,
            request: jig_client::Ask::Jig(Box::new(ask)),
        }));
    }
}

pub(super) fn told(
    pages: &mut Pages,
    env: &Env<Limits>,
    client: &Client,
    told: &Told,
    out: &mut Queue<Request>,
) -> bool {
    if let Told::Answered { key, .. } = told
        && pages.draft_starts.remove(key)
    {
        return true;
    }
    let Some(start) = &mut pages.start else { return false };
    let Some(pending) = start.pending else { return false };
    let outcome = match told {
        Told::Answered { key, outcome } if *key == pending => outcome,
        Told::Pending { key } if *key == pending => {
            match client.pending(pending) {
                Some(pending) if pending.progress == jig_client::Progress::Unknown => {}
                Some(_) | None => return true,
            }
            &Outcome::Unknown
        }
        Told::Link { .. }
        | Told::Pending { .. }
        | Told::Answered { .. }
        | Told::Kept { .. }
        | Told::Dropped { .. }
        | Told::Changed { .. }
        | Told::Text { .. }
        | Told::Ended { .. }
        | Told::Page { .. } => return false,
    };
    start.pending = None;
    let sent = start.sent.take();
    if let Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(done))) = outcome {
        match sent {
            Some(Sent::Create) => {
                if let c::Outcome::Document(c::DocumentOutcome::Created { first, .. }) = done {
                    if let Some(chat) = start.chat {
                        let what = crate::forge::dismissed::PersonFact::GoalFrom {
                            project: start.project,
                            chat,
                            goal: *first,
                            at: env.wall.as_nanos(),
                        };
                        if let Some(request) = crate::forge::dismissed::ask(what, &env.limits.forge) {
                            pages.serial = pages.serial.checked_add(1).expect("page keys fit");
                            let key = Key { asker: Owner::Pages.asker(), number: pages.serial };
                            out.push(Request::Client(jig_client::Event::Send { key, name: None, request }));
                        }
                    }
                    if let Some(draft) = &start.landed {
                        mark_started(
                            start.project,
                            draft,
                            *first,
                            env,
                            &mut pages.serial,
                            &mut pages.draft_starts,
                            out,
                        );
                    }
                    out.push(Request::Show { address: Address::Task { task: *first } });
                    pages.start = None;
                    return true;
                }
            }
            Some(Sent::Propose(to)) => {
                if let Some(chat) = &mut pages.chat {
                    chat.proposed = Some(to.clone());
                }
                pages.needs.say(Toasted::Proposed { to }, env.now);
                pages.start = None;
                return true;
            }
            None => {}
        }
    }
    start.error = Some(Failure::Outcome(outcome.clone()));
    true
}

fn mark_started(
    project: u32,
    draft: &super::work::LandedDraft,
    goal: u64,
    env: &Env<Limits>,
    serial: &mut u64,
    pending: &mut skein_lib::Set<Key>,
    out: &mut Queue<Request>,
) {
    use temper_client_protocol_wire::v1 as w;
    let Ok(repository) = ({
        let value = w::DraftRepository { owner: draft.owner.clone(), name: draft.name.clone() };
        match value.encode(&w::CEILINGS) {
            Ok(_) => Ok(value),
            Err(problem) => Err(problem),
        }
    }) else {
        return;
    };
    let change = w::DraftChange::Started(w::StartedDraft { goal });
    if let Some(request) =
        crate::forge::drafts::ask(project, Some(repository), draft.path.clone(), change, &env.limits.forge)
    {
        *serial = serial.checked_add(1).expect("page keys fit");
        let key = Key { asker: Owner::Pages.asker(), number: *serial };
        pending.insert(key).expect("one key per draft start");
        out.push(Request::Client(jig_client::Event::Send { key, name: None, request }));
    }
}
