//! Notes' machine (jig's domain/engine/decisions.md, sections 1.3 and 1.6, and domain/engine/briefs.md, section 2).
//! It holds one pending operation and the recently used scope indexes, never
//! entry bodies beyond the pending operation. [`step`] is its entry point;
//! the parent echoes each store load token and commits emitted writes.
//!
//! | State | Event | Next | Emits |
//! |---|---|---|---|
//! | idle | drop project | waiting for project lines | load |
//! | waiting for project lines | loaded | waiting or idle | erases and load, or answer |
//! | waiting for project lines | load failed | waiting for project lines | load |
//! | idle | erase charter | waiting for goal lines | load |
//! | waiting for goal lines | loaded | checking executors or idle | check or answer |
//! | checking executors | matched | waiting for goal lines | erases and load |
//! | waiting for goal lines or checking executors | load failed | idle | partial answer |
//! | idle | write or edit | waiting for entry | load |
//! | waiting for entry | loaded | waiting for scope or idle | load, writes, or refusal |
//! | waiting for scope | loaded | waiting or idle | load, writes, or refusal |
//! | idle | index or recall | waiting for store or idle | load or answer |
//! | waiting for read | loaded | waiting or idle | load or answer |

use alloc::boxed::Box;
use skein_lib::{Env, Map, Queue, Token, Wall};

use crate::boundary::{Author, Change, Entry, Event, Key, Line, New, Range, Record, Refusal, Request, Rows, Scope};
use crate::drop_project::{self, Dropping};
use crate::erase_charter::{self, Erasing};
use crate::limits::Limits;
use crate::lines::splice_with_first_line;
use crate::read::{self, Cached, ReadPending};
use crate::{LineChange, LineRange, line_change};

/// One write waiting for the store.
#[derive(Hash, Debug)]
pub(crate) struct Pending {
    owner: Token,
    load_owner: Token,
    action: Action,
    phase: Phase,
}

#[derive(Hash, Debug)]
enum Action {
    Write { entry: New, recalled: Option<u32> },
    WriteLines { entry: New, recalled: u32, range: LineRange, first_line: Option<Box<[u8]>> },
    Edit { party: u64, name: u64, scope: Scope, change: Change },
}

#[derive(Hash, Debug)]
enum Phase {
    Entry,
    Count { scope: Scope, count: u32, after: Option<u64> },
}

/// The notes child keeps pending work and scope indexes; entries live in the store.
#[derive(Hash, Debug)]
pub struct Domain {
    pending: Option<Pending>,
    pub(crate) read: Option<ReadPending>,
    pub(crate) dropping: Option<Dropping>,
    pub(crate) erasing: Option<Erasing>,
    pub(crate) indexes: Map<Scope, Cached>,
    pub(crate) clock: u64,
    next_load: u64,
}

impl Domain {
    /// Create an empty notes child.
    #[must_use]
    pub fn new(limits: &Limits) -> Domain {
        Domain {
            pending: None,
            read: None,
            dropping: None,
            erasing: None,
            indexes: Map::with_capacity(limits.scopes),
            clock: 0,
            next_load: 1,
        }
    }

    /// Whether a call is waiting for a store page.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.pending.is_some() || self.read.is_some() || self.dropping.is_some() || self.erasing_charter()
    }

    /// Whether the current notes operation is a charter walk.
    #[must_use]
    pub fn erasing_charter(&self) -> bool {
        self.erasing.is_some()
    }

    /// The number of scope indexes held in memory.
    #[must_use]
    pub fn cached_scopes(&self) -> u32 {
        self.indexes.len()
    }

    /// Whether a scope's index is currently held.
    #[must_use]
    pub fn holds(&self, scope: &Scope) -> bool {
        self.indexes.contains_key(scope)
    }

    /// The lowest name with an exact description in a previously indexed scope.
    #[must_use]
    pub fn first_described(&self, scope: &Scope, description: &[u8]) -> Option<u64> {
        let index = self.indexes.get(scope).expect("scope is indexed");
        for (name, line) in &index.lines {
            if line.description.as_ref() == description {
                return Some(*name);
            }
        }
        None
    }

    pub(crate) fn next_load_token(&mut self) -> Token {
        let token = Token::new(self.next_load);
        self.next_load = self.next_load.checked_add(1).expect("store load token space is sufficient");
        token
    }

    pub(crate) fn invalidate(&mut self, scope: &Scope) {
        drop(self.indexes.remove(scope));
    }
}

/// Decide one event and emit writes or a store load.
pub fn step(domain: &mut Domain, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    match event {
        Event::DropProject { owner, project } => drop_project::start(domain, owner, project, out),
        Event::EraseCharter { owner, charter } => erase_charter::start(domain, owner, charter, out),
        Event::CharterMatched { owner, scopes } => erase_charter::matched(domain, owner, scopes, out),
        Event::Index { owner, scopes, most } => read::index(domain, &env.limits, owner, scopes, most, out),
        Event::Recall { owner, by, page } => read::recall(domain, &env.limits, owner, by, page, out),
        Event::Write { owner, entry, recalled } => {
            if domain.busy() {
                push(out, Request::Refused { owner, why: Refusal::Busy });
            } else if !valid_new(&entry, &env.limits) {
                push(out, Request::Refused { owner, why: new_refusal(&entry, &env.limits) });
            } else {
                begin(domain, owner, Action::Write { entry, recalled }, out);
            }
        }
        Event::WriteLines { owner, entry, recalled, range, first_line } => {
            if domain.busy() {
                push(out, Request::Refused { owner, why: Refusal::Busy });
            } else if !valid_new(&entry, &env.limits) {
                push(out, Request::Refused { owner, why: new_refusal(&entry, &env.limits) });
            } else {
                match entry.scope {
                    Scope::Party { .. } => push(
                        out,
                        Request::Refused {
                            owner,
                            why: Refusal::PastBound {
                                bytes: u32::try_from(entry.body.len()).unwrap_or(u32::MAX),
                                bound: 0,
                            },
                        },
                    ),
                    Scope::Deployment | Scope::Project { .. } | Scope::Goal { .. } | Scope::Resources { .. } => {
                        begin(domain, owner, Action::WriteLines { entry, recalled, range, first_line }, out);
                    }
                }
            }
        }
        Event::Edit { owner, party, name, scope, change } => {
            if domain.busy() {
                push(out, Request::Refused { owner, why: Refusal::Busy });
            } else if !valid_scope(&scope, &env.limits) || !valid_change(&scope, &change, &env.limits) {
                let why = change_refusal(&scope, &change, &env.limits);
                push(out, Request::Refused { owner, why });
            } else {
                begin(domain, owner, Action::Edit { party, name, scope, change }, out);
            }
        }
        Event::LoadFailed { owner } => {
            if domain.erasing_charter() {
                erase_charter::failed(domain, owner, out);
                return;
            }
            if domain.dropping.is_some() {
                drop_project::failed(domain, owner, out);
                return;
            }
            let pending = domain.pending.take();
            match pending {
                Some(pending) if pending.load_owner == owner => {
                    push(out, Request::Refused { owner: pending.owner, why: Refusal::Busy });
                }
                Some(pending) => domain.pending = Some(pending),
                None => read::failed(domain, owner, out),
            }
        }
        Event::Loaded { owner, rows, more } => {
            if domain.erasing_charter() {
                assert!(rows.records.capacity() <= env.limits.load_rows, "the store page fits its bound");
                erase_charter::loaded(domain, owner, rows, out);
            } else if domain.dropping.is_some() {
                drop_project::loaded(domain, &env.limits, owner, rows, out);
            } else if domain.pending.is_some() {
                loaded(domain, env, owner, rows, more, out);
            } else {
                read::loaded(domain, &env.limits, owner, rows, more, out);
            }
        }
    }
}

fn begin(domain: &mut Domain, owner: Token, action: Action, out: &mut Queue<Request>) {
    let name = match &action {
        Action::Write { entry, recalled: _ } | Action::WriteLines { entry, .. } => entry.name,
        Action::Edit { party: _, name, scope: _, change: _ } => *name,
    };
    let load_owner = domain.next_load_token();
    domain.pending = Some(Pending { owner, load_owner, action, phase: Phase::Entry });
    push(out, Request::Load { owner: load_owner, range: Range::Entry { name } });
}

fn loaded(domain: &mut Domain, env: &Env<Limits>, owner: Token, rows: Rows, more: bool, out: &mut Queue<Request>) {
    let mut pending = domain.pending.take().expect("a store page answers an outstanding load");
    assert!(pending.load_owner == owner, "a store page echoes its load token");
    assert!(rows.records.capacity() <= env.limits.load_rows, "the store page fits its bound");
    match pending.phase {
        Phase::Entry => {
            assert!(!more, "an entry lookup fits one page");
            let mut found = None;
            for record in rows.records.as_slice() {
                match record {
                    Record::Entry(entry) => {
                        assert!(found.is_none(), "one globally named entry");
                        found = Some(entry.clone());
                    }
                    Record::Line(_) => unreachable!("entry lookup returns entries"),
                }
            }
            entry_loaded(domain, pending, found, env, out);
        }
        Phase::Count { scope, mut count, mut after } => {
            assert!(!rows.records.is_empty() || !more, "a continued page advances");
            for record in rows.records.as_slice() {
                match record {
                    Record::Line(line) => {
                        assert!(line.scope == scope, "scope load returns its own lines");
                        match after {
                            None => {}
                            Some(last) => assert!(line.name > last, "scope lines are ordered"),
                        }
                        count = count.checked_add(1).expect("scope count fits u32");
                        after = Some(line.name);
                    }
                    Record::Entry(_) => unreachable!("scope load returns lines"),
                }
            }
            if more {
                pending.phase = Phase::Count { scope: scope.clone(), count, after };
                pending.load_owner = domain.next_load_token();
                push(out, Request::Load { owner: pending.load_owner, range: Range::Lines { scope, after } });
                domain.pending = Some(pending);
            } else if count >= scope_entries(&scope, &env.limits) {
                push(out, Request::Refused { owner: pending.owner, why: Refusal::Full });
            } else {
                match pending.action {
                    Action::Write { entry, recalled: None } => {
                        domain.invalidate(&entry.scope);
                        let change = line_change(None, &entry.body);
                        save_new(pending.owner, entry, 1, env.wall, change, out);
                    }
                    Action::Write { entry: _, recalled: Some(_) } | Action::WriteLines { .. } | Action::Edit { .. } => {
                        unreachable!("only a new entry counts a scope")
                    }
                }
            }
        }
    }
}

#[expect(clippy::too_many_lines, reason = "entry lookup decides each write and party edit in one decision")]
fn entry_loaded(
    domain: &mut Domain,
    mut pending: Pending,
    found: Option<Entry>,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) {
    let wall = env.wall;
    match pending.action {
        Action::Write { entry, recalled } => match found {
            None => match recalled {
                None => {
                    let scope = entry.scope.clone();
                    pending.action = Action::Write { entry, recalled: None };
                    pending.phase = Phase::Count { scope: scope.clone(), count: 0, after: None };
                    pending.load_owner = domain.next_load_token();
                    push(out, Request::Load { owner: pending.load_owner, range: Range::Lines { scope, after: None } });
                    domain.pending = Some(pending);
                }
                Some(_) => push(out, Request::Refused { owner: pending.owner, why: Refusal::Missing }),
            },
            Some(old) => match recalled {
                None => push(out, Request::Refused { owner: pending.owner, why: Refusal::Exists }),
                Some(recalled) => {
                    assert!(old.name == entry.name, "entry lookup returns the named entry");
                    if old.revision != recalled || old.scope != entry.scope {
                        push(
                            out,
                            Request::Refused { owner: pending.owner, why: Refusal::Moved { revision: old.revision } },
                        );
                    } else if let Some(revision) = old.revision.checked_add(1) {
                        domain.invalidate(&entry.scope);
                        let change = line_change(Some(&old.body), &entry.body);
                        save_new(pending.owner, entry, revision, wall, change, out);
                    } else {
                        push(out, Request::Refused { owner: pending.owner, why: Refusal::RevisionExhausted });
                    }
                }
            },
        },
        Action::WriteLines { mut entry, recalled, range, first_line } => match found {
            None => push(out, Request::Refused { owner: pending.owner, why: Refusal::Missing }),
            Some(old) => {
                assert!(old.name == entry.name, "entry lookup returns the named entry");
                if old.revision != recalled || old.scope != entry.scope {
                    push(
                        out,
                        Request::Refused { owner: pending.owner, why: Refusal::Moved { revision: old.revision } },
                    );
                    return;
                }
                let body = match splice_with_first_line(
                    &old.body,
                    range,
                    &entry.body,
                    first_line.as_deref(),
                    env.limits.body_bytes,
                ) {
                    Ok(body) => body,
                    Err(why) => {
                        push(out, Request::Refused { owner: pending.owner, why });
                        return;
                    }
                };
                let Some(revision) = old.revision.checked_add(1) else {
                    push(out, Request::Refused { owner: pending.owner, why: Refusal::RevisionExhausted });
                    return;
                };
                let change = line_change(Some(&old.body), &body);
                entry.body = body;
                if entry.references.is_empty() {
                    entry.references = old.references;
                }
                domain.invalidate(&entry.scope);
                save_new(pending.owner, entry, revision, wall, change, out);
            }
        },
        Action::Edit { party, name, scope, change } => match found {
            None => push(out, Request::Refused { owner: pending.owner, why: Refusal::Missing }),
            Some(mut old) => match change {
                Change::Correct { description, body, references, recalled } => {
                    assert!(old.name == name, "entry lookup returns the named entry");
                    if old.revision != recalled || old.scope != scope {
                        push(
                            out,
                            Request::Refused { owner: pending.owner, why: Refusal::Moved { revision: old.revision } },
                        );
                    } else if let Some(revision) = old.revision.checked_add(1) {
                        let change = line_change(Some(&old.body), &body);
                        old.description = description;
                        old.body = body;
                        old.references = references;
                        old.author = Author::Party { party };
                        old.revision = revision;
                        old.changed = wall;
                        domain.invalidate(&old.scope);
                        save_entry(pending.owner, old, change, out);
                    } else {
                        push(out, Request::Refused { owner: pending.owner, why: Refusal::RevisionExhausted });
                    }
                }
                Change::Delete { recalled } => {
                    assert!(old.name == name, "entry lookup returns the named entry");
                    if old.revision == recalled && old.scope == scope {
                        domain.invalidate(&old.scope);
                        push(out, Request::Erase { key: Key::Entry { name } });
                        push(out, Request::Erase { key: Key::Line { scope: old.scope, name } });
                        push(out, Request::Deleted { owner: pending.owner, name });
                    } else {
                        push(
                            out,
                            Request::Refused { owner: pending.owner, why: Refusal::Moved { revision: old.revision } },
                        );
                    }
                }
            },
        },
    }
}

fn save_new(owner: Token, new: New, revision: u32, changed: Wall, change: LineChange, out: &mut Queue<Request>) {
    save_entry(
        owner,
        Entry {
            name: new.name,
            scope: new.scope,
            description: new.description,
            body: new.body,
            references: new.references,
            author: new.author,
            revision,
            changed,
        },
        change,
        out,
    );
}

fn save_entry(owner: Token, entry: Entry, change: LineChange, out: &mut Queue<Request>) {
    let line = Line {
        scope: entry.scope.clone(),
        name: entry.name,
        description: entry.description.clone(),
        revision: entry.revision,
    };
    let name = entry.name;
    let revision = entry.revision;
    push(out, Request::Save { record: Record::Entry(entry) });
    push(out, Request::Save { record: Record::Line(line) });
    push(out, Request::Written { owner, name, revision, change });
}

/// Check a write's bounded shape before a parent retains its payload.
#[must_use]
pub fn valid_new(entry: &New, limits: &Limits) -> bool {
    valid_scope(&entry.scope, limits)
        && valid_text(&entry.description, description_bound(&entry.scope, limits), true)
        && valid_text(&entry.body, body_bound(&entry.scope, limits), false)
        && valid_references(&entry.references, limits)
}

/// What a write's shape rejects: a party's line or a body past its bound says so.
#[must_use]
pub fn new_refusal(entry: &New, limits: &Limits) -> Refusal {
    text_refusal(&entry.scope, &entry.description, &entry.body, limits)
}

fn text_refusal(scope: &Scope, description: &[u8], body: &[u8], limits: &Limits) -> Refusal {
    let description_bytes = u32::try_from(description.len()).unwrap_or(u32::MAX);
    let body_bytes = u32::try_from(body.len()).unwrap_or(u32::MAX);
    match scope {
        Scope::Party { .. }
            if description.len() > usize::try_from(limits.party_bytes).expect("line bound fits usize") =>
        {
            return Refusal::PastBound { bytes: description_bytes, bound: limits.party_bytes };
        }
        Scope::Party { .. }
        | Scope::Deployment
        | Scope::Project { .. }
        | Scope::Goal { .. }
        | Scope::Resources { .. } => {}
    }
    let bound = body_bound(scope, limits);
    if body.len() > usize::try_from(bound).expect("body bound fits usize") {
        Refusal::PastBound { bytes: body_bytes, bound }
    } else {
        Refusal::Oversized
    }
}

fn description_bound(scope: &Scope, limits: &Limits) -> u32 {
    match scope {
        Scope::Party { .. } => limits.party_bytes,
        Scope::Deployment | Scope::Project { .. } | Scope::Goal { .. } | Scope::Resources { .. } => {
            limits.description_bytes
        }
    }
}

fn body_bound(scope: &Scope, limits: &Limits) -> u32 {
    match scope {
        Scope::Party { .. } => 0,
        Scope::Deployment | Scope::Project { .. } | Scope::Goal { .. } | Scope::Resources { .. } => limits.body_bytes,
    }
}

fn scope_entries(scope: &Scope, limits: &Limits) -> u32 {
    match scope {
        Scope::Party { .. } => limits.party_entries,
        Scope::Deployment | Scope::Project { .. } | Scope::Goal { .. } | Scope::Resources { .. } => {
            limits.entries_per_scope
        }
    }
}

/// Check one durable entry before a parent admits it from a store page.
#[must_use]
pub fn valid_entry(entry: &Entry, limits: &Limits) -> bool {
    let author_valid = match entry.author {
        Author::Party { party } => party != 0,
        Author::Task { task, attempt } => task != 0 && attempt != 0,
    };
    entry.name != 0
        && entry.revision != 0
        && author_valid
        && valid_scope(&entry.scope, limits)
        && valid_text(&entry.description, description_bound(&entry.scope, limits), true)
        && valid_text(&entry.body, body_bound(&entry.scope, limits), false)
        && valid_references(&entry.references, limits)
}

fn valid_references(references: &skein_lib::List<u64>, limits: &Limits) -> bool {
    if references.capacity() > limits.references {
        return false;
    }
    for reference in references {
        if *reference == 0 {
            return false;
        }
    }
    true
}

/// Check a durable scope index line before a parent admits it from a store page.
#[must_use]
pub fn valid_line(line: &Line, limits: &Limits) -> bool {
    line.name != 0
        && line.revision != 0
        && valid_scope(&line.scope, limits)
        && valid_text(&line.description, description_bound(&line.scope, limits), true)
}

fn change_refusal(scope: &Scope, change: &Change, limits: &Limits) -> Refusal {
    match scope {
        Scope::Party { .. } => match change {
            Change::Correct { description, body, .. } => text_refusal(scope, description, body, limits),
            Change::Delete { .. } => Refusal::Oversized,
        },
        Scope::Deployment | Scope::Project { .. } | Scope::Goal { .. } | Scope::Resources { .. } => Refusal::Oversized,
    }
}

fn valid_change(scope: &Scope, change: &Change, limits: &Limits) -> bool {
    match change {
        Change::Correct { description, body, references, recalled: _ } => {
            valid_text(description, description_bound(scope, limits), true)
                && valid_text(body, body_bound(scope, limits), false)
                && references.capacity() <= limits.references
        }
        Change::Delete { recalled: _ } => true,
    }
}

/// Check a scope's bounded shape before a parent retains its query payload.
#[must_use]
pub fn valid_scope(scope: &Scope, limits: &Limits) -> bool {
    match scope {
        Scope::Deployment | Scope::Project { .. } | Scope::Goal { .. } | Scope::Party { .. } => true,
        Scope::Resources { project: _, connector: _, pattern } => {
            let segments_fit = match u32::try_from(pattern.segments.len()) {
                Ok(segments) => segments <= limits.pattern_bytes,
                Err(_) => false,
            };
            let bytes_fit = match u32::try_from(pattern_bytes(pattern)) {
                Ok(bytes) => bytes <= limits.pattern_bytes,
                Err(_) => false,
            };
            segments_fit && bytes_fit
        }
    }
}

fn pattern_bytes(pattern: &crate::Pattern) -> usize {
    let mut total = 0_usize;
    for segment in &pattern.segments {
        total = total.saturating_add(segment.len());
    }
    let last = match &pattern.last {
        crate::Last::Exact(bytes) | crate::Last::Open(bytes) => bytes.len(),
    };
    total.saturating_add(last)
}

fn valid_text(bytes: &[u8], bound: u32, one_line: bool) -> bool {
    let fits = match u32::try_from(bytes.len()) {
        Ok(len) => len <= bound,
        Err(_) => false,
    };
    fits && (!one_line || (!bytes.contains(&b'\n') && !bytes.contains(&b'\r')))
}

pub(crate) fn push(out: &mut Queue<Request>, request: Request) {
    out.push(request);
}
