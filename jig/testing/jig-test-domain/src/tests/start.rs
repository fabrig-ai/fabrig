//! Scripted store and commit releases (jig/docs/design/domain/engine/restart.md).

#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "the scripted host is ordinary Rust with Vec-backed store pages and typed assertions"
)]
use super::fixtures;
use crate::{Delivery, Domain, Event, Record, Request, Write};
use ::core::mem;
use jig_domain_core::test_access;
use jig_domain_core::{
    self as core,
    engine::{Resume, store},
    start::{Failure, Phase},
};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, ReplyTo, Token};

pub(super) struct Host {
    pub(super) domain: Domain,
    pub(super) env: Env<crate::Limits>,
    rows: Vec<Record>,
    phases: Vec<Phase>,
    commits: Vec<(u64, bool)>,
    cut_wires: bool,
    hold_switch: bool,
    wires: Option<Resume>,
    reads: Vec<u16>,
    stopped: bool,
}

impl Host {
    pub(super) fn new(rows: Vec<Record>) -> Self {
        Self {
            domain: fixtures::domain(),
            env: fixtures::env(),
            rows,
            phases: Vec::new(),
            commits: Vec::new(),
            cut_wires: false,
            hold_switch: false,
            wires: None,
            reads: Vec::new(),
            stopped: false,
        }
    }

    pub(super) fn begin(&mut self) {
        assert!(!self.domain.ready(), "the root must start before accepting work");
        crate::step(&mut self.domain, &self.env, Event::StartBegin { pending: false });
        assert!(!self.domain.ready());
    }

    fn load(&mut self) -> (Token, store::Range) {
        let mut out = Queue::uncapped();
        crate::release(&mut self.domain, &self.env, &mut out);
        let Some(Request::Deliver(Delivery::Store(store::Out::Load { load, range }))) = out.pop() else {
            panic!("engine holds a page load")
        };
        if let Some(report) = out.pop() {
            let Request::ApplicationNow(core::engine::application::Out::Start { phase }) = report else {
                panic!("a page is accompanied only by its start report")
            };
            assert_eq!(phase, self.domain.start_phase());
        }
        assert!(out.is_empty());
        (load, range)
    }

    fn answer(&mut self, load: Token, items: Box<[store::Item]>, next: Option<store::Cursor>) {
        let result = store::Answer::Rows(store::Rows::Start { items, next });
        crate::step(&mut self.domain, &self.env, Event::Store(store::In::Loaded { load, result }));
    }

    fn page(&mut self, load: Token, range: store::Range) {
        let store::Range::Start { ranges, .. } = range else { panic!("start page range") };
        let mut rows = self.rows.clone();
        rows.sort_by_key(Record::key);
        let items = ranges
            .iter()
            .flat_map(|range| {
                rows.iter().filter_map(|row| match row {
                    Record::Core(row) if range.admits(&row.key()) => Some(store::Item::Record(row.clone())),
                    Record::Core(_) | Record::Connector { .. } => None,
                })
            })
            .collect();
        self.answer(load, items, None);
    }

    fn apply(&mut self, number: u64, mut writes: Queue<Write>) -> bool {
        let mut wires = false;
        for _ in 0..writes.len() {
            match writes.pop().expect("commit write") {
                Write::Save(row) => {
                    self.rows.retain(|old| old.key() != row.key());
                    self.rows.push(row);
                }
                Write::Erase(key) => self.rows.retain(|row| row.key() != key),
                Write::Wires => wires = true,
                Write::DropHistory { .. } | Write::Output { .. } | Write::DropTranscript { .. } => {
                    panic!("start preserves transcripts")
                }
                Write::CopySettingsRevision(_) => panic!("fixture keeps the configured settings"),
            }
        }
        self.commits.push((number, wires));
        crate::step(&mut self.domain, &self.env, Event::Committed { number, fill: 0 });
        wires
    }

    pub(super) fn drive(&mut self) {
        for _ in 0..128_u32 {
            let mut out = Queue::uncapped();
            crate::release(&mut self.domain, &self.env, &mut out);
            for _ in 0..out.len() {
                match out.pop().expect("host request") {
                    Request::Deliver(Delivery::Store(store::Out::Load { load, range })) => {
                        self.phases.push(self.domain.start_phase().expect("reported page phase"));
                        self.page(load, range);
                    }
                    Request::Deliver(Delivery::ConnectorLoad { number, after: None }) => {
                        self.phases.push(self.domain.start_phase().expect("reported connector phase"));
                        let records = self
                            .rows
                            .iter()
                            .filter_map(|row| match row {
                                Record::Connector { number: owner, record } if *owner == number => Some(record.clone()),
                                Record::Core(_) | Record::Connector { .. } => None,
                            })
                            .collect();
                        crate::step(&mut self.domain, &self.env, Event::ConnectorPage { number, records, after: None });
                    }
                    Request::Deliver(Delivery::Store(store::Out::Switch)) => {
                        assert_eq!(self.domain.start_phase(), Some(Phase::Switch));
                        self.phases.push(Phase::Switch);
                        if self.hold_switch {
                            let Some(Request::ApplicationNow(core::engine::application::Out::Start { phase })) =
                                out.pop()
                            else {
                                panic!("the switch's phase is also released")
                            };
                            assert_eq!(phase, Some(Phase::Switch));
                            assert!(out.is_empty());
                            return;
                        }
                        crate::step(&mut self.domain, &self.env, Event::Store(store::In::Switched));
                    }
                    Request::Commit { number, writes } => {
                        if self.apply(number, writes) {
                            let mut held = Queue::uncapped();
                            let _released = self.domain.journal.release(&mut held);
                            let Some(Delivery::Resume(continuation)) = held.pop() else {
                                panic!("Wires and its continuation belong to one decision");
                            };
                            assert!(held.is_empty());
                            self.wires = Some(continuation);
                            assert!(!self.domain.ready());
                            if self.cut_wires {
                                return;
                            }
                            crate::step(&mut self.domain, &self.env, Event::Engine(core::Event::Resume(continuation)));
                        }
                    }
                    Request::Deliver(Delivery::System {
                        connector,
                        call: crate::connector::SystemRequest::ReadFact { resource, .. },
                    }) => {
                        self.reads.push(connector);
                        crate::step(
                            &mut self.domain,
                            &self.env,
                            Event::Connector {
                                number: connector,
                                event: crate::connector::Event::System(crate::connector::SystemEvent::Fact {
                                    resource,
                                    fact: crate::connector::Fact {
                                        state: Some(1),
                                        pending: false,
                                        observed: self.env.wall,
                                    },
                                    origin: crate::connector::Origin::Own,
                                }),
                            },
                        );
                    }
                    Request::Stop => {
                        self.stopped = true;
                        return;
                    }
                    Request::StoreCatalogue { .. }
                    | Request::Workers(_)
                    | Request::ClientsCatalogue { .. }
                    | Request::Deliver(_)
                    | Request::Party(_)
                    | Request::Account(_)
                    | Request::Assemble(_)
                    | Request::ApplicationNow(_) => {}
                    Request::Busy { .. } | Request::Staged(_) => {
                        panic!("start host vocabulary")
                    }
                }
            }
            if (self.domain.ready() && self.domain.quiescent()) || self.domain.rehearsed() {
                return;
            }
        }
        panic!("scripted start settles within its phase and commit bound");
    }
}

pub(super) fn seeded_rows() -> Vec<Record> {
    let mut host = Host::new(Vec::new());
    host.begin();
    let (load, range) = host.load();
    host.page(load, range);
    let commit = host.domain.journal.commit().expect("seed commits before inbox loading");
    host.apply(commit.number, commit.writes);
    host.rows
}

/// A runtime watch fixture takes the same start as the application.
pub(super) fn with_sign_in(expiry: skein_lib::Wall) -> (Domain, Env<crate::Limits>) {
    let mut rows = seeded_rows();
    for row in &mut rows {
        if let Record::Core(core::Record::Core(core::CoreRecord::Deployment(header))) = row {
            header.people = 1;
            header.sign_ins = 1;
        }
    }
    rows.extend([
        Record::Core(core::Record::People(people::Stored::Person {
            number: 1,
            identity: people::Identity {
                key: people::IdentityKey { provider: 0, subject: Box::new([1]) },
                login: b"owner".as_slice().into(),
                name: b"Owner".as_slice().into(),
            },
        })),
        Record::Core(core::Record::People(people::Stored::SignIn { number: 1, person: 1, expires: expiry })),
    ]);
    let mut host = Host::new(rows);
    host.begin();
    host.drive();
    assert!(host.domain.ready());
    (host.domain, host.env)
}

#[test]
fn begin_holds_the_seed_until_its_commit_is_released() {
    let mut host = Host::new(Vec::new());
    host.begin();
    let (load, range) = host.load();
    assert_eq!(host.domain.start_phase(), Some(Phase::LoadCore));
    assert_eq!(range, store::Range::Start { ranges: Box::new(core::RestoreRange::LIVE), after: None });
    host.page(load, range);
    assert!(!host.domain.ready());
    let commit = host.domain.journal.commit().expect("empty store seeds in one decision");
    let mut held = Queue::uncapped();
    let _released = host.domain.journal.release(&mut held);
    assert!(held.is_empty(), "seed continuation waits for durability");
    host.apply(commit.number, commit.writes);
    let _released = host.domain.journal.release(&mut held);
    let Some(Delivery::Resume(_)) = held.pop() else { panic!("seed holds its start continuation") };
    assert!(held.is_empty());
    let mut settings = false;
    for row in &host.rows {
        if let Record::Core(core::Record::Core(core::CoreRecord::Settings(_))) = row {
            settings = true;
        }
    }
    assert!(settings);
    assert_eq!(host.commits, [(1, false)]);
}

#[test]
fn empty_store_opens_after_the_wires_continuation() {
    let mut host = Host::new(Vec::new());
    host.begin();
    host.drive();
    assert!(host.domain.ready());
    assert_eq!(
        host.phases,
        [
            Phase::LoadCore,
            Phase::LoadInbox,
            Phase::RestoreConnector { connector: 1 },
            Phase::RestoreConnector { connector: 2 },
            Phase::Sweep,
            Phase::Switch
        ]
    );
    assert!(host.wires.is_some());
    assert_eq!(host.commits.first(), Some(&(1, false)));
    assert!(host.commits.iter().any(|(_, wires)| *wires));
}

#[test]
fn rehearsal_stops_at_switch_without_wires_or_system_reads() {
    let mut host = Host::new(populated_rows());
    host.domain.rehearse();
    assert!(!host.domain.rehearsed());
    host.begin();
    host.drive();
    assert!(host.domain.rehearsed());
    assert_eq!(host.domain.start_phase(), Some(Phase::Switch));
    assert_eq!(host.domain.start_failure(), None);
    assert_eq!(host.phases.last(), Some(&Phase::Sweep));
    assert!(test_access::core(&host.domain.engine).tasks.task(1).is_some(), "the live fixture was restored and linked");
    assert!(!host.domain.ready());
    assert!(host.reads.is_empty(), "no connector reached its system");
    assert!(host.wires.is_none());
    assert!(host.commits.iter().all(|(_, wires)| !wires));
    let mut out = Queue::uncapped();
    crate::release(&mut host.domain, &host.env, &mut out);
    assert!(out.is_empty(), "the switch has no request or later work");
}

fn policy() -> people::PolicyValue {
    people::PolicyValue {
        ceiling: people::Authority {
            tools: 1023,
            models: None,
            grants: Box::new([]),
            delegation: people::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
            spend: 100,
            deadline: None,
            notes: 0,
            note_resources: Box::new([]),
        },
        escalation_role: None,
        period_spend: 100,
        projections: Box::new([]),
        roles: Box::new([]),
        requirements: Box::new([]),
        permissions: Box::new([]),
        templates: Box::new([]),
    }
}

fn populated_rows() -> Vec<Record> {
    let mut rows = seeded_rows();
    for row in &mut rows {
        if let Record::Core(core::Record::Core(core::CoreRecord::Deployment(header))) = row {
            header.projects = 1;
            header.people = 1;
            header.tasks = 1;
        }
    }
    rows.extend([
        Record::Core(core::Record::People(people::Stored::Person {
            number: 1,
            identity: people::Identity {
                key: people::IdentityKey { provider: 0, subject: b"owner".as_slice().into() },
                login: Box::new([]),
                name: Box::new([]),
            },
        })),
        Record::Core(core::Record::People(people::Stored::Roles {
            project: 1,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
        })),
        Record::Core(core::Record::People(people::Stored::Policy {
            project: 1,
            name: Box::from("Project"),
            value: policy(),
        })),
    ]);
    let mut source = fixtures::domain();
    let env = fixtures::env();
    let mut out = Queue::uncapped();
    let task_env = env.with(env.limits.engine.tasks);
    for event in [
        tasks::Event::Check,
        tasks::Event::Restored,
        tasks::Event::OpenPeriod { reply_to: ReplyTo::new(Token::new(1)), project: 1, period: 1, budget: 100 },
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(2)),
            creator: tasks::Party::Person(1),
            batch: Box::new([tasks::New {
                wake_mark: false,
                recipe: None,
                recipes: None,
                symbols: Box::new([]),
                charter: None,
                cadence: None,
                charter_scope: tasks::CharterScope::Project,
                number: 1,
                project: 1,
                label: 0,
                flags: tasks::Flags::PLAIN,
                executor: tasks::Executor::Agent { charter: 1 },
                llm: None,
                spec: tasks::Spec {
                    job: None,
                    asks: false,
                    words: b"live work".as_slice().into(),
                    parameters: Box::new([]),
                    inputs: Box::new([]),
                },
                contract: tasks::Contract::Report { words: 128 },
                deadline: tasks::Deadline::Named,
                authority: fixtures::run().authority,
                numbers: tasks::Numbers { budget: 100, spent: 0, spent_below: 0, reserved: 0 },
                funder: tasks::Funder::Period { project: 1, period: 1 },
                dependencies: Box::new([]),
                holdings: Box::new([]),
                wake: tasks::WakePolicy::DEFAULT,
                recurring: None,
                tracked: None,
            }]),
        },
    ] {
        tasks::step(&mut test_access::core_mut(&mut source.engine).tasks, &task_env, event, &mut out);
    }
    assert!(test_access::core(&source.engine).tasks.task(1).is_some());
    for _ in 0..out.len() {
        let request = out.pop().expect("fixture task output");
        if let tasks::Request::Save { record } = request {
            rows.retain(|old| old.key() != Record::Core(core::Record::Tasks(record.clone())).key());
            rows.push(Record::Core(core::Record::Tasks(record)));
        }
    }
    rows.sort_by_key(Record::key);
    rows
}

#[test]
fn people_project_and_live_task_open_in_the_core_phase_order() {
    let mut host = Host::new(populated_rows());
    host.begin();
    host.drive();
    assert!(host.domain.ready());
    assert_eq!(
        host.phases,
        [
            Phase::LoadCore,
            Phase::LoadInbox,
            Phase::RestoreConnector { connector: 1 },
            Phase::RestoreConnector { connector: 2 },
            Phase::Sweep,
            Phase::Switch
        ]
    );
    assert!(test_access::core(&host.domain.engine).tasks.task(1).is_some());
}

#[test]
fn cold_start_discards_the_unreleased_wires_continuation() {
    let mut first = Host::new(Vec::new());
    first.cut_wires = true;
    first.begin();
    first.drive();
    assert!(first.wires.is_some(), "crash at durable Wires before its release");
    let rows = mem::take(&mut first.rows);
    drop(first);
    let mut restarted = Host::new(rows);
    restarted.begin();
    restarted.drive();
    assert!(restarted.domain.ready());
}

#[test]
fn project_policy_past_its_bytes_refuses_at_load_core_before_switch() {
    let mut rows = seeded_rows();
    for row in &mut rows {
        if let Record::Core(core::Record::Core(core::CoreRecord::Deployment(header))) = row {
            header.projects = 1;
        }
    }
    rows.push(Record::Core(core::Record::People(people::Stored::Policy {
        project: 1,
        name: Box::from("Project"),
        value: policy(),
    })));
    let mut host = Host::new(rows);
    host.env.limits.engine.policy_bytes = 1;
    host.begin();
    host.drive();
    assert_eq!(host.domain.start_failure(), Some((Some(Phase::LoadCore), Failure::ProjectPolicy { project: 1 })));
    assert!(!host.domain.ready());
    assert!(host.stopped);
    assert_eq!(host.phases, [Phase::LoadCore]);
    assert!(host.commits.iter().all(|(_, wires)| !wires));
}

#[test]
fn missing_link_is_retained_until_the_core_link_pass() {
    let mut host = Host::new(seeded_rows());
    host.begin();
    let (load, _) = host.load();
    let record = core::Key::People(people::Key::Roles(1));
    let target = core::Key::People(people::Key::Person(1));
    host.answer(
        load,
        Box::new([store::Item::Missing { record: record.clone(), target: target.clone() }]),
        Some(store::Cursor { interval: 0, after: Box::new([1]) }),
    );
    assert_eq!(host.domain.start_phase(), Some(Phase::LoadCore));
    assert_eq!(host.domain.start_failure(), None);
    assert!(!host.domain.ready());
    host.drive();
    assert_eq!(
        host.domain.start_failure(),
        Some((Some(Phase::Link), Failure::Link { record, linked: core::start::Linked::Record(target) }))
    );
    assert!(host.stopped);
}

#[test]
fn populated_fixture_contains_a_live_task_and_its_people_and_project() {
    let rows = populated_rows();
    let (mut live, mut person, mut project) = (false, false, false);
    for row in &rows {
        if let Record::Core(core::Record::Tasks(tasks::Stored::Live(_))) = row {
            live = true;
        }
        if let Record::Core(core::Record::People(people::Stored::Person { .. })) = row {
            person = true;
        }
        if let Record::Core(core::Record::People(people::Stored::Policy { .. })) = row {
            project = true;
        }
    }
    assert!(live && person && project);
}

#[test]
fn wires_commit_holds_its_continuation_before_any_connector_read() {
    let mut host = Host::new(Vec::new());
    host.hold_switch = true;
    host.begin();
    host.drive();
    assert_eq!(host.domain.start_phase(), Some(Phase::Switch));
    assert_eq!(host.reads, []);
    crate::step(&mut host.domain, &host.env, Event::Store(store::In::Switched));
    assert_eq!(host.domain.start_phase(), Some(Phase::Wires));
    let commit = host.domain.journal.commit().expect("Wires asks for durability");
    let mut held = Queue::uncapped();
    let _released = host.domain.journal.release(&mut held);
    assert!(held.is_empty());
    assert!(!host.domain.ready());
    assert!(host.apply(commit.number, commit.writes));
    let _released = host.domain.journal.release(&mut held);
    let Some(Delivery::Resume(continuation)) = held.pop() else { panic!("Wires holds its own continuation") };
    assert!(held.is_empty());
    crate::step(&mut host.domain, &host.env, Event::Engine(core::Event::Resume(continuation)));
    assert_eq!(host.domain.start_phase(), None);
    let mut released = Queue::uncapped();
    crate::release(&mut host.domain, &host.env, &mut released);
    let mut read = false;
    for request in &released {
        if let Request::Deliver(Delivery::System { call: crate::connector::SystemRequest::ReadFact { .. }, .. }) =
            request
        {
            read = true;
        }
    }
    assert!(read);
}

#[test]
fn a_store_page_refusal_stops_with_its_cause_and_phase() {
    use jig_protocol_store::restore::{Cause, Failure as PageFailure, RangeFailure};
    let mut host = Host::new(Vec::new());
    host.begin();
    let failure = PageFailure { cause: Cause::Range(RangeFailure::Cursor), row: None };
    let (load, _) = host.load();
    crate::step(&mut host.domain, &host.env, Event::StartPageRefused { load: Some(load), failure: failure.clone() });
    assert_eq!(host.domain.start_page_failure(), Some(&(Phase::LoadCore, failure)));
    assert_eq!(host.domain.start_failure(), None);
    assert!(!host.domain.ready());
    assert!(host.domain.journal.idle());
    host.answer(load, Box::new([]), None);
    host.drive();
    assert!(host.stopped);
    assert_eq!(host.commits.len(), 0);
    assert!(host.domain.journal.commit().is_none());
    let mut out = Queue::uncapped();
    crate::release(&mut host.domain, &host.env, &mut out);
    assert!(out.is_empty(), "stop is reported once");
}

#[test]
fn restoring_numbering_keeps_the_next_page_and_numbers_the_first_commit() {
    const COMMITS: u64 = 41;
    let mut host = Host::new(seeded_rows());
    let index = host
        .rows
        .iter()
        .position(|row| row.key() == crate::Key::Core(core::Key::Core(core::CoreKey::Deployment)))
        .expect("seeded deployment header");
    let Record::Core(core::Record::Core(core::CoreRecord::Deployment(mut header))) = host.rows.remove(index) else {
        panic!("deployment header")
    };
    header.commits = COMMITS;
    host.begin();
    let (load, _) = host.load();
    let cursor = store::Cursor { interval: 0, after: Box::new([1]) };
    host.answer(
        load,
        Box::new([store::Item::Record(core::Record::Core(core::CoreRecord::Deployment(header)))]),
        Some(store::Cursor { interval: cursor.interval, after: cursor.after.clone() }),
    );
    let (next_load, range) = host.load();
    assert_ne!(next_load, load);
    assert_eq!(range, store::Range::Start { ranges: Box::new(core::RestoreRange::LIVE), after: Some(cursor) });
    host.page(next_load, range);
    host.drive();
    assert!(host.domain.ready());
    assert_eq!(host.commits.first().map(|(number, _)| *number), Some(COMMITS + 1));
}
