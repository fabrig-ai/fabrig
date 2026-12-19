//! Entry-point tests use ordinary Rust to script the parent and inspect outputs.
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::wildcard_enum_match_arm,
    clippy::match_like_matches_macro,
    reason = "unit tests build fixtures and inspect selected child events"
)]
use crate::{
    Amendment, Authority, Budget, Cancel, Contract, Delegation, Domain, EscalationDecision, EscalationHolder,
    EscalationOutcome, Event, Executor, Funder, Hold, Key, Limits, MessageKind, Models, New, Numbers, Parameter, Party,
    PersonAddress, Release, Request, Retries, Retry, Revisions, Scopes, Spec, Stored, TaskResult, Tools, WakePolicy,
    step,
};
use alloc::{boxed::Box, collections::BTreeMap};
use skein_lib::{Duration, Env, Queue, ReplyTo, Time, Token, Wall};

const STOPPED_TASK: u64 = 1;
const REQUESTER: u64 = 9;
const CONTINUE_MESSAGE: u64 = 1;

const RETRY: Retry = Retry { retries: 2, base: Duration::from_millis(10), max: Duration::from_secs(1) };

pub(crate) const LIMITS: Limits = Limits {
    charter_parts: 8,
    placed_holds: 16,
    project_placed_holds: 8,
    party_placed_holds: 4,
    exemptions: 1,
    tasks: 16,
    funders: 32,
    project_tasks: 16,
    project_goals: 2,
    tree_tasks: 16,
    depth: 4,
    delegates: 8,
    references: 8,
    subscriptions: 8,
    batch: 8,
    batch_bytes: 131_072,
    dependencies: 8,
    holdings: 4,
    hold_kinds: 4,
    resource_reports: 64,
    pools: 8,
    hold_segments: 4,
    hold_bytes: 64,
    hold_waiters: 8,
    grace: Duration::from_secs(600),
    hold_wait: Duration::from_secs(10),
    circle: 8,
    inputs: 4,
    spec_bytes: 64,
    parameters: 4,
    result_bytes: 32,
    run_inbox: 8,
    inbox_messages: 8,
    inbox_bytes: 128,
    message_bytes: 32,
    proposal_stall: Duration::from_millis(10),
    escalation_stall: Duration::from_secs(3600),
    person_stall: Duration::from_secs(3600),
    saved_resources: 2,
    contract_choices: 4,
    charters: 2,
    charter_documents: 2,
    authority_grants: 4,
    authority_segments: 4,
    authority_bytes: 64,
    executor_kinds: 3,
    retries: Retries {
        transient: RETRY,
        permanent: RETRY,
        run: RETRY,
        agent: RETRY,
        lost: RETRY,
        invalid: RETRY,
        infrastructure: RETRY,
    },
    facts: 16,
    room_refusals: 2,
};

#[must_use]
fn authority() -> Authority {
    Authority {
        tools: Tools(0),
        models: Models::All,
        grants: Box::new([]),
        delegation: Delegation { kinds: Box::new([]), tasks: 16, depth: 4 },
        budget: Budget { spend: 100, deadline: None },
        notes: Scopes(0),
        note_resources: Box::new([]),
    }
}

pub(super) fn person_report(number: u64, dependencies: &[u64], address: PersonAddress) -> New {
    let mut row = task(number, dependencies);
    row.executor = Executor::Person(address);
    row.contract = Contract::Report { words: crate::REPORT_FLOOR };
    row
}

#[must_use]
pub(super) fn task(number: u64, dependencies: &[u64]) -> New {
    New {
        wake_mark: false,
        recipe: None,
        recipes: None,
        symbols: Box::new([]),
        charter: None,
        cadence: None,
        charter_scope: crate::CharterScope::Project,
        deadline: crate::Deadline::Named,
        label: 0,
        flags: crate::Flags::PLAIN,
        number,
        project: 1,
        executor: Executor::Agent { charter: 1 },
        llm: None,
        spec: Spec { job: None, asks: false, words: Box::new([1]), parameters: Box::new([]), inputs: Box::new([]) },
        contract: Contract::Report { words: 32 },
        authority: authority(),
        numbers: Numbers { budget: 100, spent: 0, spent_below: 0, reserved: 0 },
        funder: Funder::Period { project: 1, period: 0 },
        dependencies: dependencies.into(),
        holdings: Box::new([]),
        wake: WakePolicy::DEFAULT,
        recurring: None,
        tracked: None,
    }
}

pub(super) struct Harness {
    pub(super) domain: Domain,
    pub(super) env: Env<Limits>,
    pub(super) stored: BTreeMap<Key, Stored>,
}

pub(super) fn to() -> ReplyTo {
    ReplyTo::new(Token::new(1))
}

impl Harness {
    pub(super) fn new() -> Self {
        Self::with_charter_capacity(1)
    }

    pub(super) fn with_person_reports() -> Self {
        let mut h = Self::new();
        h.admit_person_reports();
        h
    }

    pub(super) fn admit_person_reports(&mut self) {
        self.env.limits.result_bytes = crate::REPORT_FLOOR;
        // Two larger delegate-result reservations, with the original room left over.
        self.env.limits.inbox_bytes = LIMITS.inbox_bytes + 2 * (crate::REPORT_FLOOR - LIMITS.result_bytes);
    }

    fn with_charter_capacity(projects: u32) -> Self {
        let mut test = Self {
            domain: Domain::new(
                &LIMITS,
                crate::tests::KEPT,
                91,
                1,
                crate::tests::charters(),
                crate::tests::catalogue(),
            )
            .with_project_charter_capacity(projects),
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits: LIMITS },
            stored: BTreeMap::new(),
        };
        test.send(Event::Check);
        test.send(Event::Restored);
        test.send(Event::OpenPeriod { reply_to: to(), project: 1, period: 0, budget: 10_000 });
        test
    }

    pub(super) fn send(&mut self, event: Event) -> Vec<Request> {
        let mut out = Queue::uncapped();
        step(&mut self.domain, &self.env, event, &mut out);
        let mut requests = Vec::new();
        while let Some(request) = out.pop() {
            match &request {
                Request::Save { record } => {
                    self.stored.insert(record.key(), record.clone());
                }
                Request::Erase { key } => {
                    self.stored.remove(key);
                }
                _ => {}
            }
            requests.push(request);
        }
        requests
    }

    pub(super) fn make(&mut self, batch: Vec<New>) {
        let out = self.send(Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: to(),
            creator: Party::Person(9),
            batch: batch.into_boxed_slice(),
        });
        assert!(
            out.iter().any(|request| match request {
                Request::Made { .. } => true,
                _ => false,
            }),
            "{out:?}"
        );
    }

    fn revisions(&self, number: u64) -> Revisions {
        self.domain.task(number).expect("task live").revisions
    }

    pub(super) fn amend(&mut self, number: u64, amendment: Amendment) {
        let message = self.domain.task(number).unwrap().last_message.checked_add(1).expect("test message room");
        let out = self.send(Event::Amend {
            reads_project: false,
            operation: crate::Amend {
                funder: None,
                task: number,
                message,
                stop_run: false,
                amendment: Box::new(amendment),
            },
            places: Box::new([]),
            reply_to: to(),
            by: Party::Person(9),
        });
        assert!(
            out.iter().any(|request| match request {
                Request::Done { .. } => true,
                _ => false,
            }),
            "{out:?}"
        );
    }

    pub(super) fn route(&mut self, number: u64, holder: EscalationHolder, entry: u64) {
        let revision = self.revisions(number).hold;
        self.send(Event::RoutedEscalation { task: number, revision, holder, entry });
    }

    pub(super) fn restart(&mut self) {
        self.domain = Domain::new(
            &self.env.limits,
            crate::tests::KEPT,
            91,
            self.domain.newest(),
            self.domain.charters().into(),
            self.domain.catalogue.clone(),
        );
        let rows: Vec<_> = self
            .stored
            .values()
            .filter(|row| match row {
                Stored::Live(_) | Stored::Ledger(_) | Stored::Stub(_) | Stored::Work(_) => true,
                _ => false,
            })
            .cloned()
            .collect();
        for stored in rows {
            let out = self.send(Event::Restore { record: stored });
            assert!(
                !out.iter().any(|request| match request {
                    Request::RestoreRefused { .. } => true,
                    _ => false,
                }),
                "{out:?}"
            );
        }
        self.send(Event::Check);
        let out = self.send(Event::Restored);
        assert!(
            !out.iter().any(|request| match request {
                Request::RestoreRefused { .. } => true,
                _ => false,
            }),
            "{out:?}"
        );
    }
}

fn spec(words: &[u8]) -> Spec {
    Spec { job: None, asks: false, words: words.into(), parameters: Box::new([]), inputs: Box::new([]) }
}

pub(super) fn amendment() -> Amendment {
    Amendment {
        wake_mark: None,
        cadence: None,
        name: None,
        tracked: None,
        addressed: None,
        release: None,
        instructions: None,
        spec: None,
        wake: None,
        dependencies: None,
        authority: None,
        llm: None,
        reason: Box::new([1]),
    }
}

#[test]
fn a_rejection_records_the_deciders_kind() {
    for (holder, by) in [
        (EscalationHolder::Task(2), crate::EscalationDecider::Task(2)),
        (EscalationHolder::Person(9), crate::EscalationDecider::Person(9)),
        (EscalationHolder::Role { project: 1, role: 7 }, crate::EscalationDecider::Person(9)),
    ] {
        let mut test = Harness::new();
        test.make(vec![task(1, &[]), task(2, &[])]);
        test.send(Event::HoldTask { task: 1, why: Hold::Stopped });
        test.route(1, holder, 1);
        let revision = test.revisions(1).hold;
        let reason: Box<[u8]> = Box::from(b"leave held".as_slice());
        test.send(Event::DecideEscalation {
            reply_to: to(),
            task: 1,
            revision,
            by,
            entry: None,
            decision: EscalationDecision::Reject { reason: reason.clone() },
        });
        let expected = crate::Escalation::Rejected { revision, by, reason };
        assert_eq!(test.domain.task(1).expect("held task").escalation, expected);
        test.restart();
        assert_eq!(test.domain.task(1).expect("restored held task").escalation, expected);
    }
}

#[test]
fn a_decider_must_have_the_waiting_holders_kind() {
    for (holder, by) in [
        (EscalationHolder::Task(2), crate::EscalationDecider::Person(2)),
        (EscalationHolder::Person(2), crate::EscalationDecider::Task(2)),
        (EscalationHolder::Role { project: 1, role: 7 }, crate::EscalationDecider::Task(2)),
    ] {
        let mut test = Harness::new();
        test.make(vec![task(1, &[]), task(2, &[])]);
        test.send(Event::HoldTask { task: 1, why: Hold::Stopped });
        test.route(1, holder, 1);
        let before = test.domain.task(1).expect("held task").clone();
        let out = test.send(Event::DecideEscalation {
            reply_to: to(),
            task: 1,
            revision: before.revisions.hold,
            by,
            entry: None,
            decision: EscalationDecision::Reject { reason: Box::from(b"leave held".as_slice()) },
        });
        assert!(out.iter().any(|request| match request {
            Request::EscalationDecided { outcome: EscalationOutcome::Stale, .. } => true,
            _ => false,
        }));
        assert_eq!(test.domain.task(1), Some(&before));
    }
}

#[test]
fn a_hold_changes_revision_for_a_new_hold_or_reason_but_not_a_pass() {
    let mut test = Harness::new();
    test.make(vec![task(1, &[])]);
    test.send(Event::HoldTask { task: 1, why: Hold::Stopped });
    let first = test.revisions(1);
    assert_eq!(first, Revisions { hold: 1, spec: 0, person: 0 });
    test.route(1, EscalationHolder::Person(9), 1);
    let out = test.send(Event::DecideEscalation {
        reply_to: to(),
        task: 1,
        revision: first.hold,
        by: crate::EscalationDecider::Person(9),
        entry: Some(2),
        decision: EscalationDecision::Pass { holder: EscalationHolder::Role { project: 1, role: 7 } },
    });
    assert!(out.iter().any(|request| match request {
        Request::EscalationDecided { outcome: EscalationOutcome::Passed { revision: 1 }, .. } => true,
        _ => false,
    }));
    assert_eq!(test.revisions(1), first);
    test.restart();
    assert_eq!(test.revisions(1), first);
    test.send(Event::HoldTask { task: 1, why: Hold::Stopped });
    assert_eq!(test.revisions(1), first);
    let out = test.send(Event::HoldTask { task: 1, why: Hold::Budget });
    assert!(out.iter().any(|request| match request {
        Request::EscalationNeeded { context } if context.escalation.revision() == 2 => true,
        _ => false,
    }));
    assert_eq!(test.revisions(1), Revisions { hold: 2, ..first });
    test.route(1, EscalationHolder::Person(9), 3);
    test.send(Event::Release {
        reply_to: to(),
        by: Party::Person(9),
        operation: Release { task: 1, revision: None, again: None, message: None },
    });
    assert_eq!(test.revisions(1), Revisions { hold: 2, ..first });
    test.send(Event::HoldTask { task: 1, why: Hold::Budget });
    assert_eq!(test.revisions(1), Revisions { hold: 3, ..first });
}

#[test]
fn amendments_move_only_the_spec_and_changed_person_question() {
    let mut test = Harness::with_person_reports();
    let person = person_report(1, &[], PersonAddress::Person(10));
    test.make(vec![person]);
    test.amend(1, amendment());
    assert_eq!(test.revisions(1), Revisions { hold: 0, spec: 0, person: 0 });
    let mut change = amendment();
    change.spec =
        Some(Spec { job: None, asks: false, words: Box::new([2]), parameters: Box::new([]), inputs: Box::new([]) });
    test.amend(1, change.clone());
    assert_eq!(test.revisions(1), Revisions { hold: 0, spec: 1, person: 1 });
    test.amend(1, change);
    assert_eq!(test.revisions(1), Revisions { hold: 0, spec: 1, person: 1 });
    let mut change = amendment();
    let mut narrowed = authority();
    narrowed.tools = Tools(1);
    change.authority = Some(narrowed);
    test.amend(1, change);
    assert_eq!(test.revisions(1), Revisions { hold: 0, spec: 2, person: 1 });
    test.restart();
    assert_eq!(test.revisions(1), Revisions { hold: 0, spec: 2, person: 1 });
}

#[test]
fn an_amendment_naming_no_authority_keeps_the_authority_the_funder_and_the_budget() {
    let mut test = Harness::new();
    let mut target = task(1, &[]);
    target.numbers.budget = 50;
    target.authority.budget.spend = 50;
    test.make(vec![target]);
    let before = test.domain.task(1).unwrap().clone();
    let mut change = amendment();
    change.spec = Some(Spec {
        job: None,
        asks: false,
        words: Box::from(b"revised plan".as_slice()),
        parameters: Box::new([]),
        inputs: Box::new([]),
    });
    test.amend(1, change);
    let after = test.domain.task(1).unwrap();
    assert_eq!(after.spec.words.as_ref(), b"revised plan");
    assert_eq!(after.revisions.spec, before.revisions.spec + 1);
    assert_eq!(
        (&after.authority, after.funder, after.numbers),
        (&before.authority, before.funder, before.numbers),
        "only the words moved"
    );
}

#[test]
fn a_dependency_result_moves_only_its_person_tasks_revision_and_ended_rows_keep_it() {
    let mut test = Harness::with_person_reports();
    test.env.wall = Wall::from_nanos(1_000_000_000);
    let address = PersonAddress::Person(10);
    let input = person_report(1, &[], address);
    let dependent = person_report(2, &[1], address);
    test.make(vec![input, dependent]);
    let out = test.send(Event::AnswerPerson {
        reply_to: to(),
        task: 1,
        person: 10,
        result: TaskResult::Report { raised: Box::new([]), words: Box::new([1]) },
    });
    assert!(
        out.iter().any(|request| match request {
            Request::Done { .. } => true,
            _ => false,
        }),
        "{out:?}"
    );
    test.send(Event::EffectsSettled { task: 1 });
    test.send(Event::Settled { task: 1 });
    assert_eq!(test.revisions(2), Revisions { hold: 0, spec: 0, person: 1 });
    test.restart();
    assert_eq!(test.revisions(2), Revisions { hold: 0, spec: 0, person: 1 });
    let out = test.send(Event::AnswerPerson {
        reply_to: to(),
        task: 2,
        person: 10,
        result: TaskResult::Report { raised: Box::new([]), words: Box::new([1]) },
    });
    assert!(
        out.iter().any(|request| match request {
            Request::Done { .. } => true,
            _ => false,
        }),
        "{out:?}"
    );
    test.send(Event::EffectsSettled { task: 2 });
    let out = test.send(Event::Settled { task: 2 });
    assert!(out.iter().any(|request| match request {
        Request::Save { record: Stored::Ended(row) }
            if row.revisions == Revisions { hold: 0, spec: 0, person: 1 }
                && row.person_answer() == Some(crate::PersonAnswer { by: 10, at: test.env.wall }) =>
            true,
        _ => false,
    }));
}

#[test]
fn parameters_wake_policy_and_dependencies_each_move_only_the_spec() {
    let mut test = Harness::new();
    test.make(vec![task(1, &[]), task(2, &[1])]);
    let mut change = amendment();
    change.spec = Some(Spec {
        job: None,
        asks: false,
        words: Box::new([1]),
        parameters: Box::new([Parameter::Number { name: 1, value: 2 }]),
        inputs: Box::new([]),
    });
    test.amend(2, change);
    assert_eq!(test.revisions(2), Revisions { hold: 0, spec: 1, person: 0 });
    let mut change = amendment();
    let mut wake = WakePolicy::DEFAULT;
    wake.answers = !wake.answers;
    change.wake = Some(wake);
    test.amend(2, change);
    assert_eq!(test.revisions(2), Revisions { hold: 0, spec: 2, person: 0 });
    let mut change = amendment();
    change.dependencies = Some(Box::new([]));
    test.amend(2, change);
    assert_eq!(test.revisions(2), Revisions { hold: 0, spec: 3, person: 0 });
}

fn activity(test: &Harness, task: u64) -> Vec<crate::ActivityLine> {
    test.stored
        .values()
        .filter_map(|row| match row {
            Stored::Activity(row) if row.task == task => Some(row.clone()),
            _ => None,
        })
        .collect()
}

fn write(test: &mut Harness, number: u64, message: u64) {
    test.send(Event::Message {
        reply_to: to(),
        project: 1,
        operation: crate::Message {
            task: number,
            word: crate::Word {
                forced: false,
                number: message,
                from: Party::Person(9),
                kind: MessageKind::Words,
                words: Box::from(&b"Whole words"[..]),
                at: test.env.wall,
                hits: 1,
                eligible: true,
                each: false,
                passed: None,
            },
        },
    });
}

#[test]
fn activity_keeps_whole_words_after_a_committed_turn_takes_them() {
    let mut test = Harness::new();
    test.make(vec![task(1, &[])]);
    write(&mut test, 1, 1);
    test.send(Event::Prepare { reply_to: to(), task: 1 });
    test.send(Event::Claim {
        sources: None,
        fresh: None,
        session_end: None,
        offered: crate::Reasons::ALL,
        reasons: crate::Reasons::FIRST,
        account: None,
        reply_to: to(),
        task: 1,
        attempt: 1,
        resumed: false,
        budget: 10,
        writes: Box::new([]),
    });
    test.send(Event::Started { task: 1, attempt: 1 });
    test.send(Event::Turn {
        refused: Box::new([]),
        reply_to: to(),
        task: 1,
        attempt: 1,
        turn: 1,
        read: Some(1),
        offered: Some(1),
        outstanding: Box::new([1]),
        holding_offers: Box::new([]),
        cumulative: 1,
    });
    assert!(test.domain.task(1).unwrap().inbox.is_empty());
    let lines = activity(&test, 1);
    assert!(lines.iter().any(|row| match &row.line {
        crate::Line::Words { message: 1, by: Party::Person(9), words, .. } => words.as_ref() == b"Whole words",
        _ => false,
    }));
}

#[test]
fn activity_orders_an_amendments_message_and_decision_and_keeps_both_settings() {
    let mut test = Harness::new();
    test.make(vec![task(1, &[])]);
    let first = test.domain.task(1).unwrap().activity;
    let before = test.domain.task(1).unwrap().spec.clone();
    let mut change = amendment();
    let after = Spec { job: None, words: Box::from(&b"Changed"[..]), ..before.clone() };
    change.spec = Some(after.clone());
    test.env.wall = Wall::from_nanos(8);
    test.amend(1, change);
    let lines = activity(&test, 1);
    assert_eq!(lines[usize::try_from(first).unwrap()].position, first + 1);
    let crate::Line::Heard(word) = &lines[usize::try_from(first).unwrap()].line else { panic!() };
    assert_eq!(word.kind, MessageKind::Amendment { revision: 1 });
    assert_eq!(
        lines[usize::try_from(first).unwrap() + 1].line,
        crate::Line::Decided { revision: 1, proposal: None, llm: None }
    );
    assert_eq!(lines[usize::try_from(first).unwrap() + 1].at, Wall::from_nanos(8));
    let Stored::History(row) = &test.stored[&Key::History { task: 1, revision: 1 }] else { panic!() };
    let change = row.amendment.as_ref().unwrap();
    assert_eq!(change.before.spec, before);
    assert_eq!(change.after.spec, after);
}

#[test]
fn activity_positions_continue_after_restart_and_the_ended_task_keeps_its_lines() {
    let mut test = Harness::new();
    test.make(vec![task(1, &[])]);
    write(&mut test, 1, 1);
    let before = activity(&test, 1);
    test.restart();
    test.env.wall = Wall::from_nanos(5);
    write(&mut test, 1, 2);
    test.send(Event::Cancel {
        reply_to: to(),
        by: Party::Person(9),
        operation: Cancel { task: 1, reason: Box::from(&b"Ended"[..]), grace: None, message: None },
    });
    test.send(Event::EffectsSettled { task: 1 });
    test.send(Event::Settled { task: 1 });
    assert!(test.domain.task(1).is_none());
    let after = activity(&test, 1);
    assert_eq!(&after[..before.len()], before.as_slice());
    for (index, row) in after.iter().enumerate() {
        assert_eq!(row.position, u64::try_from(index).unwrap() + 1);
    }
    let Stored::Ended(row) = &test.stored[&Key::Ended(1)] else { panic!() };
    assert_eq!(row.activity, after.last().unwrap().position);
}

#[test]
fn activity_keeps_each_news_admission_before_the_unread_hints_merge() {
    let mut test = Harness::new();
    test.make(vec![task(1, &[])]);
    let reply = test.send(Event::SubscribeTopic {
        reply_to: to(),
        task: 1,
        subscription: crate::Subscription {
            number: 10,
            kind: crate::SubscriptionKind::Topic { connector: 1, topic: 1 },
        },
    });
    assert!(reply.iter().any(|request| match request {
        Request::Done { .. } => true,
        _ => false,
    }));
    for number in [1, 2] {
        test.env.wall = Wall::from_nanos(number);
        test.send(Event::Notice {
            task: 1,
            word: crate::Word {
                forced: false,
                number,
                from: Party::Deployment { project: 1 },
                kind: MessageKind::News { subscription: 10, class: crate::NewsClass::Kept },
                words: Box::from([u8::try_from(number).unwrap()]),
                at: test.env.wall,
                hits: 1,
                eligible: true,
                each: false,
                passed: None,
            },
        });
    }
    let row = test.domain.task(1).unwrap();
    assert_eq!(row.inbox.len(), 1);
    assert_eq!(row.inbox[0].at, Wall::from_nanos(1));
    assert_eq!(row.inbox[0].hits, 2);
    let messages: Vec<_> = activity(&test, 1)
        .into_iter()
        .filter_map(|row| match row.line {
            crate::Line::Heard(word) => Some(word),
            _ => None,
        })
        .collect();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].at, Wall::from_nanos(1));
    assert_eq!(messages[1].at, Wall::from_nanos(2));
    assert_eq!(messages[1].hits, 1);
}

#[test]
fn an_uncertain_release_needs_exactly_one_repeat_choice() {
    let mut test = Harness::new();
    test.make(vec![task(1, &[])]);
    test.send(Event::HoldTask { task: 1, why: Hold::Uncertain { entry: 6 } });
    let before = test.domain.task(1).unwrap().clone();
    let refused = test.send(Event::Release {
        reply_to: to(),
        by: Party::Person(9),
        operation: Release { task: 1, revision: None, again: None, message: None },
    });
    assert!(refused.iter().any(|request| match request {
        Request::Refused { .. } => true,
        _ => false,
    }));
    assert_eq!(test.domain.task(1).unwrap(), &before);
    let out = test.send(Event::Release {
        reply_to: to(),
        by: Party::Person(9),
        operation: Release { task: 1, revision: None, again: Some(false), message: Some(2) },
    });
    assert!(out.iter().any(|request| match request {
        Request::ResolveUncertain { task: 1, entry: 6, again: false } => true,
        _ => false,
    }));
}

#[test]
fn a_measured_procedure_is_due_with_its_hold_revision_after_restore() {
    let mut test = Harness::new();
    let mut procedure = task(1, &[]);
    procedure.executor = Executor::Procedure { connector: 1, code: 7 };
    procedure.llm = None;
    test.make(vec![procedure]);
    test.send(Event::HoldTask { task: 1, why: Hold::Procedure });
    let revision = test.revisions(1).hold;
    let out = test.send(Event::Measure { reply_to: to(), by: Party::Person(9), task: 1 });
    assert!(out.iter().any(|request| match request {
        Request::Done { .. } => true,
        _ => false,
    }));
    test.restart();
    let row = test.domain.task(1).expect("restored live task");
    assert_eq!(test.domain.procedure_due(1), Some((1, 7, 1)));
    assert_eq!(row.due_reason, crate::Why::Measured);
    assert_eq!(row.revisions.hold, revision);
    assert_eq!(row.tries(), crate::Tries::NONE);
}

#[test]
#[expect(clippy::too_many_lines, reason = "keeps the release, restart and late run answers in one ordered scenario")]
fn words_release_a_stop_before_its_cancelled_run_answers() {
    let mut test = Harness::new();
    test.make(vec![task(1, &[])]);
    test.send(Event::Prepare { reply_to: to(), task: 1 });
    test.send(Event::Claim {
        sources: None,
        fresh: None,
        session_end: None,
        offered: crate::Reasons::ALL,
        reasons: crate::Reasons::FIRST,
        account: None,
        reply_to: to(),
        task: 1,
        attempt: 1,
        resumed: false,
        budget: 10,
        writes: Box::new([]),
    });
    test.send(Event::Started { task: 1, attempt: 1 });
    test.send(place(1, 9, 91));
    let word = crate::Word {
        forced: false,
        number: CONTINUE_MESSAGE,
        from: Party::Person(REQUESTER),
        kind: MessageKind::Words,
        words: Box::new([1]),
        at: Wall::EPOCH,
        hits: 1,
        eligible: false,
        each: false,
        passed: None,
    };
    let out = compound::compound(
        &mut test,
        vec![
            crate::Operation::Message(crate::Message { task: STOPPED_TASK, word }),
            crate::Operation::Release(Release { task: STOPPED_TASK, revision: None, again: None, message: None }),
        ],
        10_000,
    );
    assert!(out.iter().any(|request| match request {
        Request::Done { .. } => true,
        _ => false,
    }));
    assert!(match test.domain.task(1).unwrap().phase {
        crate::Phase::Active(crate::Active::Running { attempt: 1 }) => true,
        _ => false,
    });
    assert!(test.domain.task(1).unwrap().run().unwrap().narrowing, "retain the cancelled attempt until its terminal");
    let out = test.send(Event::Activation {
        reads_project: false,
        reply_to: to(),
        task: 1,
        attempt: 1,
        end: crate::End::Parked,
        cause: crate::Cause::Unpriced,
        saved: None,
        stopped: crate::RunStop::empty(),
    });
    assert!(out.iter().any(|request| match request {
        Request::Activate { .. } => true,
        _ => false,
    }));
    assert_eq!(test.domain.task(1).unwrap().due_reason, crate::Why::Released);
    test.restart();
    assert_eq!(test.domain.task(1).unwrap().due_reason, crate::Why::Released);
    test.send(Event::Prepare { reply_to: to(), task: 1 });
    test.send(Event::Claim {
        sources: None,
        fresh: None,
        session_end: None,
        offered: crate::Reasons::ALL,
        reasons: crate::Reasons::FIRST,
        account: None,
        reply_to: to(),
        task: 1,
        attempt: 2,
        resumed: false,
        budget: 10,
        writes: Box::new([]),
    });
    test.send(Event::Started { task: 1, attempt: 2 });
    let mut change = amendment();
    let mut authority = test.domain.task(1).unwrap().authority.clone();
    authority.budget.spend = 90;
    change.authority = Some(authority);
    test.send(Event::Amend {
        reads_project: false,
        operation: crate::Amend { funder: None, task: 1, message: 2, stop_run: true, amendment: Box::new(change) },
        places: Box::new([]),
        reply_to: to(),
        by: Party::Person(9),
    });
    assert!(test.domain.task(1).unwrap().run().unwrap().narrowing);
    assert_eq!(test.domain.task(1).unwrap().due_reason, crate::Why::Narrowed);
    test.send(Event::Activation {
        reads_project: false,
        reply_to: to(),
        task: 1,
        attempt: 2,
        end: crate::End::Parked,
        cause: crate::Cause::Unpriced,
        saved: None,
        stopped: crate::RunStop::empty(),
    });
    assert_eq!(test.domain.task(1).unwrap().due_reason, crate::Why::Narrowed);
}

#[test]
fn a_narrowing_stops_the_run_and_its_next_attempt_is_offered_the_amendment_once() {
    use super::closer_funds::{answer, start};
    let mut test = Harness::new();
    test.make(vec![task(1, &[])]);
    start(&mut test, 1, 3);
    let first = test.domain.task(1).unwrap().attempt;
    let revision = test.revisions(1).spec;
    let mut change = amendment();
    let mut narrower = test.domain.task(1).unwrap().authority.clone();
    narrower.budget.spend = 5;
    change.authority = Some(narrower);
    change.instructions = Some(Box::from(b"Take the new direction".as_slice()));
    let out = test.send(Event::Amend {
        reads_project: false,
        operation: crate::Amend { funder: None, task: 1, message: 2, stop_run: true, amendment: Box::new(change) },
        places: Box::new([]),
        reply_to: to(),
        by: Party::Person(9),
    });
    assert!(out.contains(&Request::Stop { task: 1, attempt: first }), "{out:?}");
    assert!(test.domain.task(1).unwrap().run().unwrap().narrowing);
    answer(&mut test, 1, 0, crate::End::Parked);
    let context = test.domain.run_context(1).expect("the task is due again");
    let offered: Vec<_> = context
        .inbox
        .iter()
        .filter(|word| word.kind == MessageKind::Amendment { revision: revision + 1 })
        .map(|word| word.words.as_ref())
        .collect();
    assert_eq!(offered, [b"Take the new direction".as_slice()], "the amendment, once");
    start(&mut test, 1, 3);
    let row = test.domain.task(1).unwrap();
    assert!(row.attempt > first);
    assert_eq!((row.revisions.spec, row.numbers.budget), (revision + 1, 5));
    assert_eq!(row.instructions(), Some(b"Take the new direction".as_slice()));
    assert!(!row.run().unwrap().narrowing, "the narrowing ended with the old run");
}

#[test]
fn an_amendment_releases_only_the_named_hold_and_preflights_both_changes() {
    let mut h = Harness::new();
    h.make(vec![task(1, &[])]);
    h.send(place(1, 9, 91));
    let revision = h.revisions(1).hold;
    let mut change = amendment();
    change.release = Some(revision);
    change.spec =
        Some(Spec { job: None, asks: false, words: Box::new([8]), parameters: Box::new([]), inputs: Box::new([]) });
    h.amend(1, change.clone());
    assert_eq!(h.domain.task(1).unwrap().spec.words.as_ref(), &[8]);
    assert!(match h.domain.task(1).unwrap().phase {
        crate::Phase::Held { .. } => false,
        _ => true,
    });
    h.send(Event::HoldTask { task: 1, why: Hold::Budget });
    h.amend(1, change);
    assert!(match h.domain.task(1).unwrap().phase {
        crate::Phase::Held { why: Hold::Budget, .. } => true,
        _ => false,
    });
    let held = h.revisions(1).hold;
    let mut bad = amendment();
    bad.release = Some(held);
    bad.dependencies = Some(Box::new([99]));
    let before = h.domain.task(1).unwrap().clone();
    h.send(Event::Amend {
        reads_project: false,
        operation: crate::Amend {
            funder: None,
            task: 1,
            message: before.last_message + 1,
            stop_run: false,
            amendment: Box::new(bad),
        },
        places: Box::new([]),
        reply_to: to(),
        by: Party::Person(9),
    });
    assert_eq!(h.domain.task(1), Some(&before));
    crate::domain::task_mut(&mut h.domain, 1).unwrap().record.revision = u64::MAX - 1;
    let before = h.domain.task(1).unwrap().clone();
    let mut change = amendment();
    change.release = Some(held);
    h.send(Event::Amend {
        reads_project: false,
        operation: crate::Amend {
            funder: None,
            task: 1,
            message: before.last_message + 1,
            stop_run: false,
            amendment: Box::new(change),
        },
        places: Box::new([]),
        reply_to: to(),
        by: Party::Person(9),
    });
    assert_eq!(h.domain.task(1), Some(&before));
}

#[test]
fn capacity_history_distinguishes_project_shape_from_room_and_survives_diagnostic_draining() {
    let mut h = Harness::new();
    h.make(vec![task(1, &[])]);
    h.env.limits.project_tasks = 1;
    let mut wrong = task(2, &[]);
    wrong.project = 2;
    let denied = h.send(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: to(),
        creator: Party::Task(1),
        batch: Box::new([wrong]),
    });
    assert!(denied.iter().any(|r| match r {
        Request::Refused { problem, .. } => problem.why == crate::Refusal::Project && problem.capacity.is_none(),
        _ => false,
    }));
    assert!(h.domain.capacity_refusals().is_empty());
    for number in 2..=4 {
        h.env.wall = Wall::from_nanos(number);
        let denied = h.send(Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: to(),
            creator: Party::Person(9),
            batch: Box::new([task(number, &[])]),
        });
        assert!(denied.iter().any(|r| match r {
            Request::Refused { problem, .. } => problem.capacity.is_some(),
            _ => false,
        }));
    }
    let rows = h.domain.capacity_refusals();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows.get(0).unwrap().at, Wall::from_nanos(3));
    assert_eq!(rows.get(1).unwrap().at, Wall::from_nanos(4));
    assert_eq!(rows.get(1).unwrap().request.project, Some(1));
    assert_eq!(rows.get(1).unwrap().request.by, Party::Person(9));
    assert_eq!(rows.get(1).unwrap().request.action, crate::CapacityAction::Batch { first: Some(4), members: 1 });
    assert_eq!(rows.get(1).unwrap().request.cause, crate::CapacityCause::ProjectTasks { limit: 1 });
    assert_eq!(h.domain.capacity_refusals_lost(), 1);
    while h.domain.pop_fact().is_some() {}
    assert_eq!(h.domain.capacity_refusals(), rows);
    assert!(h.domain.task(4).is_none());
    let mut cold = Harness::new();
    cold.domain = Domain::new(&LIMITS, crate::tests::KEPT, 91, 1, crate::tests::charters(), crate::tests::catalogue());
    for row in h.stored.values() {
        match row {
            Stored::Live(_) | Stored::Ledger(_) => {
                cold.send(Event::Restore { record: row.clone() });
            }
            _ => {}
        }
    }
    cold.send(Event::Check);
    cold.send(Event::Restored);
    assert!(cold.domain.ready());
    assert!(cold.domain.capacity_refusals().is_empty(), "room history is live-only");
    assert_eq!(cold.domain.capacity_refusals_lost(), 0);
}

#[test]
fn pending_task_proposal_room_keeps_original_action_and_excludes_wrong_project() {
    let mut h = Harness::new();
    h.make(vec![task(1, &[])]);
    let proposal = crate::Proposal {
        number: 7,
        proposer: 1,
        project: 1,
        action: crate::ProposalAction::Release { task: 1 },
        reason: Box::new([]),
        as_holder: false,
        state: crate::ProposalState::Pending {
            holder: crate::ProposalHolder::Person(9),
            since: Wall::EPOCH,
            holding: None,
        },
    };
    let accepted = h.send(Event::Propose { reply_to: to(), proposal: proposal.clone() });
    assert!(accepted.iter().any(|r| match r {
        Request::Done { .. } => true,
        _ => false,
    }));
    let mut newer = proposal;
    newer.number = 8;
    newer.project = 2;
    h.send(Event::Propose { reply_to: to(), proposal: newer.clone() });
    assert!(h.domain.capacity_refusals().is_empty());
    newer.project = 1;
    h.env.wall = Wall::from_nanos(17);
    h.send(Event::Propose { reply_to: to(), proposal: newer });
    let rows = h.domain.capacity_refusals();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows.get(0).unwrap().at, Wall::from_nanos(17));
    assert_eq!(rows.get(0).unwrap().request.action, crate::CapacityAction::Proposal { number: 8 });
    assert_eq!(rows.get(0).unwrap().request.cause, crate::CapacityCause::Proposals { limit: 1 });
    assert_eq!(h.domain.proposal(1, 7).unwrap().number, 7);
    h.env.limits.inbox_messages = 1;
    h.env.limits.run_inbox = 1;
    h.env.wall = Wall::from_nanos(23);
    let prior = h.domain.task(1).unwrap().clone();
    let denied = h.send(Event::Message {
        reply_to: to(),
        project: 1,
        operation: crate::Message {
            task: 1,
            word: crate::Word {
                forced: false,
                number: 9,
                from: Party::Person(9),
                kind: MessageKind::Words,
                words: Box::new([1]),
                at: Wall::EPOCH,
                hits: 1,
                eligible: true,
                each: false,
                passed: None,
            },
        },
    });
    assert!(denied.iter().any(|r| match r {
        Request::Refused { problem, .. } => problem.capacity.is_some(),
        _ => false,
    }));
    let rows = h.domain.capacity_refusals();
    let message = rows.get(1).unwrap();
    assert_eq!(message.at, Wall::from_nanos(23));
    assert_eq!(message.request.action, crate::CapacityAction::Message { task: 1, number: 9 });
    assert_eq!(message.request.cause, crate::CapacityCause::Inbox { task: 1, messages: 1, bytes: LIMITS.inbox_bytes });
    assert_eq!(h.domain.task(1).unwrap(), &prior, "refused words change no admitted inbox or task row");
}

#[test]
fn zero_capacity_history_counts_real_source_room_without_retaining_payloads() {
    let limits = Limits { funders: 0, room_refusals: 0, ..LIMITS };
    let env = Env { now: Time::ZERO, wall: Wall::from_nanos(21), limits };
    let mut domain =
        Domain::new(&limits, crate::tests::KEPT, 1, 1, crate::tests::charters(), crate::tests::catalogue());
    let mut out = Queue::uncapped();
    step(&mut domain, &env, Event::Check, &mut out);
    step(&mut domain, &env, Event::Restored, &mut out);
    while out.pop().is_some() {}
    step(&mut domain, &env, Event::OpenPeriod { reply_to: to(), project: 1, period: 4, budget: 100 }, &mut out);
    let Request::Refused { problem, .. } = out.pop().unwrap() else { panic!("source full") };
    let fact = problem.capacity.unwrap();
    assert_eq!(fact.action, crate::CapacityAction::Source { funder: Funder::Period { project: 1, period: 4 } });
    assert_eq!(fact.cause, crate::CapacityCause::Funders { limit: 0 });
    assert!(domain.capacity_refusals().is_empty());
    assert_eq!(domain.capacity_refusals_lost(), 1);
    assert_eq!(domain.capacity_mark(), 1);
}

#[test]
fn lifecycle_wall_times_keep_the_first_start_through_duplicate_reports_holds_and_restore() {
    let mut h = Harness::new();
    h.env.wall = Wall::from_nanos(3);
    h.make(vec![task(1, &[])]);
    assert_eq!(h.domain.task(1).unwrap().phase_since, Wall::from_nanos(3));
    h.env.wall = Wall::from_nanos(5);
    h.send(Event::Prepare { reply_to: to(), task: 1 });
    h.env.wall = Wall::from_nanos(7);
    h.send(Event::Claim {
        sources: None,
        fresh: None,
        session_end: None,
        offered: crate::Reasons::ALL,
        reasons: crate::Reasons::FIRST,
        account: None,
        reply_to: to(),
        task: 1,
        attempt: 1,
        resumed: false,
        budget: 10,
        writes: Box::new([]),
    });
    assert_eq!(h.domain.task(1).unwrap().run_since(), None);
    h.env.wall = Wall::from_nanos(11);
    h.send(Event::Started { task: 1, attempt: 1 });
    let started = Some(Wall::from_nanos(11));
    h.env.wall = Wall::from_nanos(13);
    h.send(Event::Started { task: 1, attempt: 1 });
    h.send(Event::Started { task: 1, attempt: 2 });
    assert_eq!(h.domain.task(1).unwrap().run_since(), started);
    assert_eq!(h.domain.task(1).unwrap().phase_since, Wall::from_nanos(11));
    h.env.wall = Wall::from_nanos(17);
    h.send(Event::HoldTask { task: 1, why: Hold::Budget });
    h.route(1, EscalationHolder::Person(9), 1);
    h.restart();
    assert_eq!(h.domain.task(1).unwrap().phase_since, Wall::from_nanos(17));
    assert_eq!(h.domain.task(1).unwrap().run_since(), started);
    h.env.wall = Wall::from_nanos(19);
    h.send(Event::Release {
        reply_to: to(),
        by: Party::Person(9),
        operation: Release { task: 1, revision: None, again: None, message: None },
    });
    assert_eq!(h.domain.task(1).unwrap().run_since(), started);
    assert_eq!(h.domain.task(1).unwrap().phase_since, Wall::from_nanos(19));
}

#[test]
fn retry_observations_distinguish_attempt_failures_from_preparation_refusals_and_survive_restore() {
    let mut h = Harness::new();
    h.make(vec![task(1, &[]), task(2, &[])]);
    h.send(Event::Prepare { reply_to: to(), task: 1 });
    h.send(Event::Claim {
        sources: None,
        fresh: None,
        session_end: None,
        offered: crate::Reasons::ALL,
        reasons: crate::Reasons::FIRST,
        account: None,
        reply_to: to(),
        task: 1,
        attempt: 1,
        resumed: false,
        budget: 10,
        writes: Box::new([]),
    });
    h.env.wall = Wall::from_nanos(20);
    h.send(Event::Activation {
        reads_project: false,
        reply_to: to(),
        task: 1,
        attempt: 1,
        end: crate::End::Failed(crate::Class::Lost),
        saved: None,
        cause: crate::Cause::Unpriced,
        stopped: crate::RunStop::empty(),
    });
    let failed = Some(crate::RetryNotice::Failed { class: crate::Class::Lost, count: 1, allowance: 2, reason: None });
    assert_eq!(h.domain.task(1).unwrap().run().unwrap().retry_notice, failed);
    assert_eq!(h.domain.task(1).unwrap().phase_since, Wall::from_nanos(20));
    h.env.wall = Wall::from_nanos(23);
    h.send(Event::Prepare { reply_to: to(), task: 2 });
    h.send(Event::PreparationPaused { task: 2, reason: b"brief: no brief slot is free".as_slice().into() });
    let refused =
        Some(crate::RetryNotice::Refused { count: 1, reason: Some(b"brief: no brief slot is free".as_slice().into()) });
    assert_eq!(h.domain.task(2).unwrap().run().unwrap().retry_notice, refused);
    h.restart();
    assert_eq!(h.domain.task(1).unwrap().run().unwrap().retry_notice, failed);
    assert_eq!(h.domain.task(2).unwrap().run().unwrap().retry_notice, refused);
    assert_eq!(h.domain.task(2).unwrap().phase_since, Wall::from_nanos(23));
}

mod chat;

mod positions;

mod tracking;

mod compound;

mod text;

mod dependencies;

#[test]
fn replacing_charter_models_replaces_the_table_and_keeps_live_tasks() {
    let mut h = Harness::new();
    h.make(vec![task(1, &[])]);
    let before = h.domain.task(1).unwrap().clone();
    let charters = versions(&[(7, 2, Some(&[1]))]);
    h.send(Event::Charters {
        newest: 2,
        charters: charters.clone(),
        catalogue: crate::tests::catalogue_with(Box::new([crate::EffortLevels::empty(), crate::EffortLevels::empty()])),
    });
    assert_eq!(h.domain.charters(), charters.as_ref());
    assert_eq!(h.domain.task(1), Some(&before));
}

fn versions(rows: &[(u32, u32, Option<&[u8]>)]) -> Box<[crate::CharterModels]> {
    rows.iter()
        .map(|&(number, revision, models)| crate::CharterModels {
            resumes: false,
            number,
            revision,
            models: models.map(Box::from),
            later: None,
            extra: Box::default(),
            efforts: models.unwrap_or(&[]).iter().map(|_| crate::EffortLevels::empty()).collect(),
            speeds: Box::default(),
        })
        .collect()
}

fn settings_charters(test: &mut Harness, newest: u32, rows: &[(u32, u32, Option<&[u8]>)]) {
    test.send(Event::Charters {
        newest,
        charters: versions(rows),
        catalogue: crate::tests::catalogue_with(Box::new([crate::EffortLevels::empty(), crate::EffortLevels::empty()])),
    });
    assert_eq!(test.domain.newest(), newest);
}

fn settings_claim(test: &mut Harness, number: u64) -> Vec<Request> {
    test.send(Event::Claim {
        sources: None,
        fresh: None,
        session_end: None,
        offered: crate::Reasons::ALL,
        reasons: crate::Reasons::FIRST,
        reply_to: to(),
        task: number,
        attempt: 1,
        resumed: false,
        budget: 10,
        account: None,
        writes: Box::new([]),
    })
}

fn settings_end(test: &mut Harness, number: u64) {
    test.send(Event::Cancel {
        reply_to: to(),
        by: Party::Person(9),
        operation: Cancel { task: number, reason: Box::new([]), grace: None, message: None },
    });
    test.send(Event::EffectsSettled { task: number });
    test.send(Event::Settled { task: number });
    assert!(test.domain.task(number).is_none());
}

#[test]
fn a_task_records_the_newest_revision_whatever_its_parents() {
    let mut h = Harness::with_person_reports();
    settings_charters(&mut h, 3, &[(1, 1, Some(&[0]))]);
    let mut goal = task(1, &[]);
    goal.tracked = Some(1);
    goal.numbers.budget = 1000;
    goal.authority.budget.spend = 1000;
    let mut procedure = goal.clone();
    procedure.number = 2;
    procedure.tracked = None;
    procedure.executor = Executor::Procedure { connector: 1, code: 1 };
    h.make(vec![goal, procedure]);
    settings_charters(&mut h, 4, &[(1, 1, Some(&[0]))]);
    let mut delegate = task(3, &[]);
    delegate.funder = Funder::Task(1);
    let out = h.send(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: to(),
        creator: Party::Task(1),
        batch: Box::new([delegate]),
    });
    assert!(
        out.iter().any(|r| match r {
            Request::Made { .. } => true,
            _ => false,
        }),
        "{out:?}"
    );
    let mut step_task = task(4, &[]);
    step_task.funder = Funder::Task(2);
    let decision = crate::ProcedureDecision {
        card: None,
        batch: Box::new([step_task]),
        ..crate::ProcedureDecision::new(crate::StepEnd::Wait)
    };
    let out = h.send(Event::Procedure { reads_project: false, reply_to: to(), task: 2, step: 1, read: None, decision });
    assert!(
        out.iter().any(|r| match r {
            Request::Made { .. } => true,
            _ => false,
        }),
        "{out:?}"
    );
    let person = person_report(5, &[], PersonAddress::Person(9));
    h.make(vec![person]);
    for number in [1, 2] {
        assert_eq!(h.domain.task(number).unwrap().settings, crate::SettingsRevision { task: 3, run: None });
    }
    for number in [3, 4, 5] {
        assert_eq!(h.domain.task(number).unwrap().settings, crate::SettingsRevision { task: 4, run: None });
    }
    assert_eq!(h.domain.holders(3), 1);
    assert_eq!(h.domain.holders(4), 2);
}

#[test]
fn a_run_records_its_tasks_revision_until_its_attempt_ends() {
    let mut h = Harness::new();
    settings_charters(&mut h, 3, &[(1, 1, Some(&[0]))]);
    h.make(vec![task(1, &[]), task(2, &[])]);
    settings_charters(&mut h, 4, &[(1, 1, Some(&[0]))]);
    h.send(Event::Prepare { reply_to: to(), task: 1 });
    assert_eq!(h.domain.task(1).unwrap().settings.run, Some(3));
    let out = settings_claim(&mut h, 1);
    assert!(
        out.iter().any(|request| match request {
            Request::Save { record: Stored::Live(row) } =>
                row.settings == crate::SettingsRevision { task: 3, run: Some(3) },
            _ => false,
        }),
        "{out:?}"
    );
    h.send(Event::Activation {
        reads_project: false,
        reply_to: to(),
        task: 1,
        attempt: 1,
        end: crate::End::Parked,
        cause: crate::Cause::Unpriced,
        saved: None,
        stopped: crate::RunStop::empty(),
    });
    assert_eq!(h.domain.task(1).unwrap().settings.run, None);
    h.send(Event::Prepare { reply_to: to(), task: 2 });
    assert_eq!(h.domain.task(2).unwrap().settings.run, Some(3));
    h.send(Event::PreparationPaused { task: 2, reason: b"brief: no brief slot is free".as_slice().into() });
    assert_eq!(h.domain.task(2).unwrap().settings.run, None);
}

fn settings_choice(model: u8) -> crate::LlmChoice {
    crate::LlmChoice {
        later: None,
        account: None,
        main: Some(crate::ModelEffort { model, effort: None, speed: None }),
        subagents: Some(Box::new([])),
    }
}

fn settings_agent(number: u64, model: u8) -> New {
    let mut new = task(number, &[]);
    new.executor = Executor::Agent { charter: 7 };
    new.authority.models = Models::Named(3);
    new.llm = Some(settings_choice(model));
    new
}

fn settings_amend(test: &mut Harness, number: u64, model: u8) -> Vec<Request> {
    let mut change = amendment();
    change.llm = Some(settings_choice(model));
    amend_settings_choice(test, number, change)
}

fn amend_settings_choice(test: &mut Harness, number: u64, change: Amendment) -> Vec<Request> {
    test.send(Event::Amend {
        reads_project: false,
        operation: crate::Amend {
            funder: None,
            task: number,
            message: test.domain.task(number).unwrap().last_message.checked_add(1).unwrap(),
            stop_run: false,
            amendment: Box::new(change),
        },
        places: Box::new([]),
        reply_to: to(),
        by: Party::Person(9),
    })
}

#[test]
fn an_amended_speed_reads_the_tasks_charter_version() {
    const CHARTER: u32 = 7;
    const TASK: u64 = 1;
    const MODEL: u8 = 0;
    let mut h = Harness::new();
    let retained = skein_lib::Name::from_checked(b"fast").unwrap();
    let newest = skein_lib::Name::from_checked(b"ultrafast").unwrap();
    let mut charters = versions(&[(CHARTER, 2, Some(&[MODEL])), (CHARTER, 1, Some(&[MODEL]))]);
    charters[0].speeds = Box::new([crate::DeclaredSpeed { model: MODEL, name: newest }]);
    charters[1].speeds = Box::new([crate::DeclaredSpeed { model: MODEL, name: retained }]);
    h.send(Event::Charters {
        newest: 1,
        charters: Box::new([charters[1].clone()]),
        catalogue: crate::tests::catalogue_with(Box::new([crate::EffortLevels::empty(), crate::EffortLevels::empty()])),
    });
    h.make(vec![settings_agent(TASK, MODEL)]);
    h.send(Event::Charters {
        newest: 2,
        charters,
        catalogue: crate::tests::catalogue_with(Box::new([crate::EffortLevels::empty(), crate::EffortLevels::empty()])),
    });
    let mut choice = settings_choice(MODEL);
    choice.main.as_mut().unwrap().speed = Some(newest);
    let mut change = amendment();
    change.llm = Some(choice.clone());
    let refused = amend_settings_choice(&mut h, TASK, change);
    choice.main.as_mut().unwrap().speed = Some(retained);
    let mut change = amendment();
    change.llm = Some(choice.clone());
    h.amend(TASK, change);
    assert!(
        refused.iter().any(|request| match request {
            Request::Refused { problem, .. } =>
                problem.why == crate::Refusal::Llm { model: MODEL, why: crate::LlmFault::Speed },
            _ => false,
        }),
        "{refused:?}"
    );
    assert_eq!(h.domain.task(TASK).unwrap().llm(), Some(&choice));
}

#[test]
fn an_amended_llm_choice_is_checked_against_its_own_charter_version() {
    let mut h = Harness::new();
    settings_charters(&mut h, 1, &[(7, 1, Some(&[0]))]);
    h.make(vec![settings_agent(1, 0)]);
    settings_charters(&mut h, 2, &[(7, 2, Some(&[1])), (7, 1, Some(&[0]))]);
    assert_eq!(h.domain.charter_models(7, 1), Some([0].as_slice()));
    assert_eq!(h.domain.charter_models(7, 2), Some([1].as_slice()));
    assert_eq!(h.domain.default_llm(7, Models::All).unwrap().main.unwrap().model, 1);
    let before = h.domain.task(1).unwrap().clone();
    let out = settings_amend(&mut h, 1, 1);
    assert!(
        out.iter().any(|r| match r {
            Request::Refused { problem, .. } =>
                problem.why == crate::Refusal::Llm { model: 1, why: crate::LlmFault::Charter },
            _ => false,
        }),
        "{out:?}"
    );
    assert_eq!(h.domain.task(1), Some(&before));
    let mut change = amendment();
    change.llm = Some(settings_choice(0));
    h.amend(1, change);
    let out = h.send(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: to(),
        creator: Party::Person(9),
        batch: Box::new([settings_agent(2, 0)]),
    });
    assert!(
        out.iter().any(|r| match r {
            Request::Refused { problem, .. } =>
                problem.why == crate::Refusal::Llm { model: 0, why: crate::LlmFault::Charter },
            _ => false,
        }),
        "{out:?}"
    );
    h.make(vec![settings_agent(2, 1)]);
    assert_eq!(h.domain.task(2).unwrap().settings.task, 2);
}

const EFFORT_TASK: u64 = 1;
const EFFORT_CHARTER: u32 = 7;
const EFFORT_MODEL: u8 = 1;
const OTHER_MODEL: u8 = 0;
const HELD_LEVELS: &[&[u8]] = &[b"high", b"low"];
const CURRENT_LEVELS: &[&[u8]] = &[b"low", b"new"];

fn effort_amendment(held: &[&[u8]], current: &[&[u8]], initial: crate::LlmChoice) -> Harness {
    use crate::tests::effort_levels;
    const HELD: u32 = 1;
    const NEWEST: u32 = 2;
    let mut h = Harness::new();
    let version = |revision, levels| crate::CharterModels {
        number: EFFORT_CHARTER,
        revision,
        resumes: false,
        models: Some(Box::new([EFFORT_MODEL, OTHER_MODEL])),
        later: None,
        extra: Box::default(),
        efforts: Box::new([effort_levels(levels), crate::EffortLevels::empty()]),
        speeds: Box::default(),
    };
    let older = version(HELD, held);
    h.send(Event::Charters {
        newest: HELD,
        charters: Box::new([older.clone()]),
        catalogue: crate::tests::catalogue_with(Box::new([crate::EffortLevels::empty(), effort_levels(held)])),
    });
    let mut member = settings_agent(EFFORT_TASK, initial.main.unwrap().model);
    member.llm = Some(initial);
    h.make(vec![member]);
    h.send(Event::Charters {
        newest: NEWEST,
        charters: Box::new([older, version(NEWEST, current)]),
        catalogue: crate::tests::catalogue_with(Box::new([crate::EffortLevels::empty(), effort_levels(current)])),
    });
    h
}

fn effort_choices(effort: Option<u8>) -> [crate::LlmChoice; 4] {
    let other = settings_choice(OTHER_MODEL);
    let main = crate::ModelEffort { model: EFFORT_MODEL, effort, speed: None };
    [
        crate::LlmChoice { main: Some(main), ..other.clone() },
        crate::LlmChoice { subagents: Some(Box::new([main])), ..other.clone() },
        crate::LlmChoice {
            later: Some(crate::LlmLater { main: Some(main), subagents: Some(Box::default()) }),
            ..other.clone()
        },
        crate::LlmChoice {
            later: Some(crate::LlmLater { main: other.main, subagents: Some(Box::new([main])) }),
            ..other
        },
    ]
}

#[test]
fn an_amendment_finds_the_catalogue_name_at_a_different_held_position() {
    const CURRENT_LOW: u8 = 0;
    let mut h = effort_amendment(HELD_LEVELS, CURRENT_LEVELS, settings_choice(OTHER_MODEL));
    for choice in effort_choices(Some(CURRENT_LOW)) {
        let mut change = amendment();
        change.llm = Some(choice.clone());
        h.amend(EFFORT_TASK, change);
        assert_eq!(h.domain.task(EFFORT_TASK).unwrap().llm(), Some(&choice));
    }
}

#[test]
fn creation_binds_names_and_replacement_compares_them_not_tokens() {
    const INITIAL_LOW: u8 = 1;
    const REORDERED_LOW: u8 = 0;
    let reordered: &[&[u8]] = &[b"low", b"high"];
    for (initial, equal) in effort_choices(Some(INITIAL_LOW)).into_iter().zip(effort_choices(Some(REORDERED_LOW))) {
        let mut h = effort_amendment(HELD_LEVELS, reordered, initial.clone());
        let low = selected_effort(INITIAL_LOW, b"low");
        let row = h.domain.task(EFFORT_TASK).unwrap();
        assert_eq!(row.effort_names(), Some(&[low][..]));
        let before = row.revisions.spec;
        h.amend(EFFORT_TASK, Amendment { llm: Some(equal), ..amendment() });
        let row = h.domain.task(EFFORT_TASK).unwrap();
        assert_eq!(row.revisions.spec, before, "reordering alone changes no spec");
        assert_eq!(row.llm(), Some(&initial), "an equal request retains the original tokens");
        assert_eq!(row.effort_names(), Some(&[low][..]));

        h.amend(EFFORT_TASK, Amendment { llm: Some(initial.clone()), ..amendment() });
        let row = h.domain.task(EFFORT_TASK).unwrap();
        assert_eq!(row.llm(), Some(&initial), "the same token now names high");
        assert_eq!(row.revisions.spec, before + 1);
        let high = selected_effort(INITIAL_LOW, b"high");
        assert_eq!(row.effort_names(), Some(&[high][..]));
        let Stored::History(history) = &h.stored[&Key::History { task: EFFORT_TASK, revision: row.revision }] else {
            panic!("amendment history")
        };
        let saved = history.amendment.as_ref().unwrap();
        assert_eq!(saved.before.effort_names.as_deref(), Some(&[low][..]));
        assert_eq!(saved.after.effort_names.as_deref(), Some(&[high][..]));
    }
}

#[test]
fn an_amendment_to_another_model_without_effort_replaces_the_choice_and_moves_the_spec_once() {
    const LOW: u8 = 1;
    let initial = crate::LlmChoice {
        main: Some(crate::ModelEffort { model: EFFORT_MODEL, effort: Some(LOW), speed: None }),
        ..settings_choice(EFFORT_MODEL)
    };
    let mut h = effort_amendment(HELD_LEVELS, HELD_LEVELS, initial);
    let before = h.domain.task(EFFORT_TASK).unwrap().revisions.spec;
    let to = settings_choice(OTHER_MODEL);
    // The same amendment twice moves the spec once.
    for moved in [before + 1, before + 1] {
        let mut change = amendment();
        change.llm = Some(to.clone());
        h.amend(EFFORT_TASK, change);
        let row = h.domain.task(EFFORT_TASK).unwrap();
        assert_eq!(row.llm(), Some(&to));
        assert_eq!(row.revisions.spec, moved);
    }
}

fn selected_effort(position: u8, name: &[u8]) -> crate::SavedEffort {
    crate::SavedEffort {
        model: EFFORT_MODEL,
        position: Some(position),
        name: Some(skein_lib::Name::from_checked(name).unwrap()),
        held_default: false,
    }
}

#[test]
fn an_amendment_refuses_an_effort_missing_from_either_declaration() {
    const CURRENT_NEW: u8 = 1;
    for (held, current, effort) in [
        (HELD_LEVELS, CURRENT_LEVELS, Some(CURRENT_NEW)),
        (&[][..], CURRENT_LEVELS, None),
        (HELD_LEVELS, &[][..], None),
    ] {
        let mut h = effort_amendment(held, current, settings_choice(OTHER_MODEL));
        let before = h.domain.task(EFFORT_TASK).unwrap().clone();
        for choice in effort_choices(effort) {
            let mut change = amendment();
            change.llm = Some(choice);
            let out = amend_settings_choice(&mut h, EFFORT_TASK, change);
            let wanted = crate::Refusal::Llm { model: EFFORT_MODEL, why: crate::LlmFault::Effort };
            let fault = out.iter().find_map(|r| match r {
                Request::Refused { problem, .. } => Some(problem.why),
                _ => None,
            });
            assert_eq!(fault, Some(wanted));
            assert_eq!(h.domain.task(EFFORT_TASK), Some(&before));
        }
    }
}

#[test]
fn narrowing_authority_keeps_a_choice_admitted_without_levels() {
    const CHARTER_MODEL_ONLY: Models = Models::Named(1 << EFFORT_MODEL);
    let mut h = effort_amendment(&[], CURRENT_LEVELS, settings_choice(EFFORT_MODEL));
    let mut authority = h.domain.task(EFFORT_TASK).unwrap().authority.clone();
    authority.models = CHARTER_MODEL_ONLY;
    let mut change = amendment();
    change.authority = Some(authority);
    h.amend(EFFORT_TASK, change);
    let row = h.domain.task(EFFORT_TASK).unwrap();
    assert_eq!((row.authority.models, row.llm()), (CHARTER_MODEL_ONLY, Some(&settings_choice(EFFORT_MODEL))));
}

#[test]
fn a_removed_charters_older_version_still_serves_the_task_that_reads_it() {
    let mut h = Harness::new();
    settings_charters(&mut h, 1, &[(7, 1, Some(&[0]))]);
    h.make(vec![settings_agent(1, 0)]);
    settings_charters(&mut h, 2, &[(7, 1, Some(&[0])), (7, 2, None)]);
    assert_eq!(h.domain.charter_models(7, 0), None);
    assert_eq!(h.domain.charter_models(7, 1), Some([0].as_slice()));
    assert_eq!(h.domain.charter_models(7, 2), None);
    assert_eq!(h.domain.default_llm(7, Models::All), None);
    let out = settings_amend(&mut h, 1, 1);
    assert!(
        out.iter().any(|r| match r {
            Request::Refused { problem, .. } =>
                problem.why == crate::Refusal::Llm { model: 1, why: crate::LlmFault::Charter },
            _ => false,
        }),
        "{out:?}"
    );
    let mut change = amendment();
    change.llm = Some(settings_choice(0));
    h.amend(1, change);
    let out = h.send(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: to(),
        creator: Party::Person(9),
        batch: Box::new([settings_agent(2, 0)]),
    });
    assert!(
        out.iter().any(|r| match r {
            Request::Refused { problem, .. } => problem.why == crate::Refusal::Executor,
            _ => false,
        }),
        "{out:?}"
    );
    h.restart();
    assert_eq!(h.domain.task(1).unwrap().settings.task, 1);
    assert_eq!(h.domain.holders(1), 1);
}

#[test]
fn live_holders_count_each_revision_once_and_reach_zero_as_the_last_ends() {
    let mut h = Harness::new();
    let mut procedure = task(4, &[]);
    procedure.executor = Executor::Procedure { connector: 1, code: 1 };
    h.make(vec![task(1, &[]), task(2, &[]), procedure]);
    settings_charters(&mut h, 2, &[(1, 1, Some(&[0]))]);
    h.make(vec![task(3, &[])]);
    h.send(Event::Prepare { reply_to: to(), task: 3 });
    settings_claim(&mut h, 3);
    assert_eq!(h.domain.holders(1), 2);
    assert_eq!(h.domain.holders(2), 1);
    settings_end(&mut h, 1);
    assert_eq!(h.domain.holders(1), 1);
    settings_end(&mut h, 2);
    assert_eq!(h.domain.holders(1), 0);
    h.send(Event::Activation {
        reads_project: false,
        reply_to: to(),
        task: 3,
        attempt: 1,
        end: crate::End::Parked,
        cause: crate::Cause::Unpriced,
        saved: None,
        stopped: crate::RunStop::empty(),
    });
    assert_eq!(h.domain.holders(2), 1);
    settings_end(&mut h, 3);
    assert_eq!(h.domain.holders(2), 0);
}

#[test]
fn a_restart_keeps_each_tasks_revision_and_rebuilds_the_holders() {
    let mut h = Harness::new();
    h.make(vec![task(1, &[]), task(2, &[])]);
    settings_end(&mut h, 1);
    settings_charters(&mut h, 2, &[(1, 1, Some(&[0]))]);
    h.make(vec![task(3, &[])]);
    h.send(Event::Prepare { reply_to: to(), task: 3 });
    settings_claim(&mut h, 3);
    let live = [h.domain.task(2).unwrap().settings, h.domain.task(3).unwrap().settings];
    let ended = h.stored[&Key::Ended(1)].clone();
    let counts = [h.domain.holders(1), h.domain.holders(2)];
    h.restart();
    assert_eq!(h.domain.newest(), 2);
    assert_eq!(h.domain.task(2).unwrap().settings, live[0]);
    assert_eq!(h.domain.task(3).unwrap().settings, live[1]);
    assert_eq!(h.stored[&Key::Ended(1)], ended);
    assert_eq!([h.domain.holders(1), h.domain.holders(2)], counts);
}

#[test]
fn abandoned_preparations_clear_the_run_revision_but_held_attempts_keep_it() {
    let mut h = Harness::new();
    h.make(vec![task(1, &[]), task(2, &[]), task(3, &[])]);
    h.send(Event::Prepare { reply_to: to(), task: 1 });
    h.restart();
    assert_eq!(h.domain.task(1).unwrap().settings.run, None);
    h.send(Event::Prepare { reply_to: to(), task: 1 });
    h.send(Event::HoldTask { task: 1, why: Hold::Budget });
    assert_eq!(h.domain.task(1).unwrap().settings.run, None);
    h.send(Event::Prepare { reply_to: to(), task: 2 });
    settings_end(&mut h, 2);
    let Stored::Ended(ended) = &h.stored[&Key::Ended(2)] else { panic!("ended task") };
    assert_eq!(ended.settings.run, None);
    h.send(Event::Prepare { reply_to: to(), task: 3 });
    settings_claim(&mut h, 3);
    h.send(Event::HoldTask { task: 3, why: Hold::Budget });
    assert_eq!(h.domain.task(3).unwrap().settings.run, Some(1));
    h.route(1, EscalationHolder::Person(9), 1);
    h.route(3, EscalationHolder::Person(9), 3);
    h.restart();
    assert_eq!(h.domain.task(3).unwrap().settings.run, Some(1));
    h.send(Event::Activation {
        reads_project: false,
        reply_to: to(),
        task: 3,
        attempt: 1,
        end: crate::End::Parked,
        cause: crate::Cause::Unpriced,
        saved: None,
        stopped: crate::RunStop::empty(),
    });
    assert_eq!(h.domain.task(3).unwrap().settings.run, None);
}

#[test]
fn restored_holders_count_a_distinct_run_revision_until_its_terminal() {
    let mut h = Harness::new();
    settings_charters(&mut h, 2, &[(1, 1, Some(&[0]))]);
    h.make(vec![task(1, &[])]);
    h.send(Event::Prepare { reply_to: to(), task: 1 });
    settings_claim(&mut h, 1);
    let Stored::Live(row) = h.stored.get_mut(&Key::Live(1)).unwrap() else { panic!("live claim") };
    row.settings.run = Some(1);
    h.restart();
    assert_eq!(h.domain.holders(1), 1);
    assert_eq!(h.domain.holders(2), 1);
    h.send(Event::Activation {
        reads_project: false,
        reply_to: to(),
        task: 1,
        attempt: 1,
        end: crate::End::Parked,
        cause: crate::Cause::Unpriced,
        saved: None,
        stopped: crate::RunStop::empty(),
    });
    assert_eq!(h.domain.holders(1), 0);
    assert_eq!(h.domain.holders(2), 1);
    settings_end(&mut h, 1);
    assert_eq!(h.domain.holders(2), 0);
}

#[test]
fn released_names_only_revisions_with_no_holders_after_the_whole_step() {
    let mut h = Harness::new();
    h.make(vec![task(1, &[])]);
    let prepared = h.send(Event::Prepare { reply_to: to(), task: 1 });
    assert!(!prepared.iter().any(|r| match r {
        Request::Released { .. } => true,
        _ => false,
    }));
    settings_claim(&mut h, 1);
    let terminal = h.send(Event::Activation {
        reads_project: false,
        reply_to: to(),
        task: 1,
        attempt: 1,
        end: crate::End::Parked,
        cause: crate::Cause::Unpriced,
        saved: None,
        stopped: crate::RunStop::empty(),
    });
    assert!(!terminal.iter().any(|r| match r {
        Request::Released { .. } => true,
        _ => false,
    }));
    h.make(vec![task(2, &[])]);
    assert_eq!(h.domain.holding(1, 1), (Box::<[u64]>::from([1]), 1));
    settings_end(&mut h, 1);
    h.send(Event::Cancel {
        reply_to: to(),
        by: Party::Person(9),
        operation: Cancel { task: 2, reason: Box::new([]), grace: None, message: None },
    });
    h.send(Event::EffectsSettled { task: 2 });
    let ended = h.send(Event::Settled { task: 2 });
    assert_eq!(
        ended
            .iter()
            .filter(|r| match r {
                Request::Released { revision: 1 } => true,
                _ => false,
            })
            .count(),
        1
    );
    assert_eq!(h.domain.holding(1, 1), (Box::<[u64]>::from([]), 0));
}

#[test]
fn a_move_sets_the_newest_for_those_that_may_and_counts_those_that_stay() {
    let mut h = Harness::with_person_reports();
    settings_charters(&mut h, 1, &[(7, 1, Some(&[0, 1])), (1, 1, Some(&[0]))]);
    h.make(vec![settings_agent(1, 0), settings_agent(2, 1), task(3, &[])]);
    h.send(Event::Prepare { reply_to: to(), task: 1 });
    settings_claim(&mut h, 1);
    settings_charters(&mut h, 2, &[(7, 1, Some(&[0, 1])), (1, 1, Some(&[0]))]);
    let mut procedure = task(5, &[]);
    procedure.executor = Executor::Procedure { connector: 1, code: 1 };
    let person = person_report(6, &[], PersonAddress::Person(9));
    h.make(vec![settings_agent(4, 0), procedure, person]);
    settings_charters(&mut h, 3, &[(7, 1, Some(&[0, 1])), (7, 3, Some(&[0])), (1, 1, Some(&[0])), (1, 3, None)]);
    assert!(h.domain.may_move(1));
    assert!(!h.domain.may_move(2));
    assert!(!h.domain.may_move(3));
    assert!(!h.domain.may_move(5));
    let mut held = skein_lib::Map::with_capacity(crate::tests::KEPT.revisions + 1);
    h.domain.held_after_moves(None, 3, h.domain.charters(), None, &mut held);
    assert_eq!(held.len(), 1);
    assert!(held.contains_key(&1));
    let out = h.send(Event::MoveToNewest { from: None });
    assert!(out.contains(&Request::MovedToNewest { moved: 2, stayed: 2 }), "{out:?}");
    for number in [1, 4] {
        let Stored::Live(row) = &h.stored[&Key::Live(number)] else { panic!("live moved task") };
        assert_eq!(row.settings.task, 3);
    }
    assert_eq!(h.domain.task(1).unwrap().settings.run, Some(1));
    for number in [2, 3] {
        assert_eq!(h.domain.task(number).unwrap().settings.task, 1);
    }
    for number in [5, 6] {
        assert_eq!(h.domain.task(number).unwrap().settings.task, 2);
    }
    assert_eq!(h.domain.holders(1), 3);
    assert_eq!(h.domain.holders(2), 0);
    assert_eq!(h.domain.holders(3), 2);
}

const ABSENCE_TASK: u64 = 1;
const REORDERED_TASK: u64 = 2;
const LATER_TASK: u64 = 3;
const MOVE_HELD: u32 = 1;
const MOVE_NEWEST: u32 = 2;

fn bound_move_cohort(conversation: bool) -> (Harness, Box<[crate::CharterModels]>) {
    use crate::tests::effort_levels;

    let mut h = Harness::new();
    let mut charters = versions(&[(EFFORT_CHARTER, MOVE_HELD, Some(&[OTHER_MODEL, EFFORT_MODEL]))]);
    charters[0].efforts = Box::new([crate::EffortLevels::empty(), effort_levels(&[b"high", b"low", b"medium"])]);
    h.send(Event::Charters {
        newest: MOVE_HELD,
        catalogue: crate::tests::catalogue_with(charters[0].efforts.clone()),
        charters: charters.clone(),
    });
    let absent = settings_agent(ABSENCE_TASK, OTHER_MODEL);
    let mut reordered = settings_agent(REORDERED_TASK, EFFORT_MODEL);
    let choice = reordered.llm.as_mut().expect("explicit choice");
    choice.main.as_mut().unwrap().effort = Some(0); // high
    let mut later = reordered.clone();
    later.number = LATER_TASK;
    let choice = later.llm.as_mut().expect("explicit choice");
    choice.later = Some(crate::LlmLater {
        main: choice.main,
        subagents: Some(Box::new([crate::ModelEffort { effort: Some(1), ..choice.main.unwrap() }])), // low
    });
    h.make(
        [absent, reordered, later]
            .into_iter()
            .map(|mut member| {
                member.flags.conversation = conversation;
                member
            })
            .collect(),
    );
    let mut newest = charters[0].clone();
    newest.revision = MOVE_NEWEST;
    newest.efforts = Box::new([effort_levels(&[b"low"]), effort_levels(&[b"medium", b"high"])]);
    (h, Box::new([charters[0].clone(), newest]))
}

#[test]
fn bound_effort_moves_predict_the_same_holders_and_keep_prepared_work() {
    let (mut h, charters) = bound_move_cohort(false);
    let mut charters = charters.into_vec();
    // Low is still offered for this model, but not by the destination charter.
    charters.push(crate::CharterModels {
        number: EFFORT_CHARTER + 1,
        revision: MOVE_NEWEST,
        resumes: false,
        models: Some(Box::new([EFFORT_MODEL])),
        later: None,
        extra: Box::default(),
        efforts: Box::new([crate::tests::effort_levels(&[b"low"])]),
        speeds: Box::default(),
    });
    let charters = charters.into_boxed_slice();
    let retained = [selected_effort(0, b"high")];
    assert_eq!(h.domain.task(ABSENCE_TASK).unwrap().effort_names(), Some(&[][..]));
    assert_eq!(h.domain.task(REORDERED_TASK).unwrap().effort_names(), Some(retained.as_slice()));
    let saved = [selected_effort(0, b"high"), selected_effort(1, b"low")];
    assert_eq!(h.domain.task(LATER_TASK).unwrap().effort_names(), Some(saved.as_slice()));
    h.send(Event::Prepare { reply_to: to(), task: REORDERED_TASK });
    let mut held = skein_lib::Map::with_capacity(crate::tests::KEPT.revisions + 1);
    h.domain.held_after_moves(None, MOVE_NEWEST, &charters, None, &mut held);
    assert_eq!(held.iter().map(|(&revision, ())| revision).collect::<Vec<_>>(), [MOVE_HELD]);
    assert_eq!(h.domain.incompatible_charters(&charters, 2), (Box::from([ABSENCE_TASK, LATER_TASK]), 0));
    h.send(Event::Charters {
        newest: MOVE_NEWEST,
        catalogue: crate::tests::catalogue_with(charters[1].efforts.clone()),
        charters,
    });
    let out = h.send(Event::MoveToNewest { from: None });
    assert!(out.contains(&Request::MovedToNewest { moved: 1, stayed: 2 }), "{out:?}");
    for number in [ABSENCE_TASK, LATER_TASK] {
        assert_eq!(h.domain.task(number).unwrap().settings, crate::SettingsRevision { task: MOVE_HELD, run: None });
    }
    let row = h.domain.task(REORDERED_TASK).unwrap();
    assert_eq!(row.settings, crate::SettingsRevision { task: MOVE_NEWEST, run: Some(MOVE_HELD) });
    assert_eq!(row.effort_names(), Some(retained.as_slice()));
    assert_eq!(h.domain.holders(MOVE_HELD), 3);
    assert_eq!(h.domain.holders(MOVE_NEWEST), 1);
    let out = h.send(Event::MoveToNewest { from: Some(MOVE_HELD) });
    assert!(out.contains(&Request::MovedToNewest { moved: 0, stayed: 2 }), "{out:?}");
}

#[test]
fn conversation_preparation_checks_absence_and_the_later_subagents_bound_name() {
    let (mut h, charters) = bound_move_cohort(true);
    h.send(Event::Charters {
        newest: MOVE_NEWEST,
        catalogue: crate::tests::catalogue_with(charters[1].efforts.clone()),
        charters,
    });
    for (number, revision) in [(ABSENCE_TASK, MOVE_HELD), (REORDERED_TASK, MOVE_NEWEST), (LATER_TASK, MOVE_HELD)] {
        let out = h.send(Event::Prepare { reply_to: to(), task: number });
        assert!(out.contains(&Request::Done { reply_to: to() }), "{out:?}");
        assert_eq!(
            h.domain.task(number).unwrap().settings,
            crate::SettingsRevision { task: revision, run: Some(revision) }
        );
    }
}

#[test]
fn move_from_one_revision_leaves_the_others() {
    let mut h = Harness::new();
    h.make(vec![task(1, &[])]);
    settings_charters(&mut h, 2, &[(1, 1, Some(&[0]))]);
    h.make(vec![task(2, &[])]);
    settings_charters(&mut h, 3, &[(1, 1, Some(&[0]))]);
    let out = h.send(Event::MoveToNewest { from: Some(1) });
    assert!(out.contains(&Request::MovedToNewest { moved: 1, stayed: 0 }), "{out:?}");
    assert_eq!(h.domain.task(1).unwrap().settings.task, 3);
    assert_eq!(h.domain.task(2).unwrap().settings.task, 2);
    let out = h.send(Event::MoveToNewest { from: Some(3) });
    assert!(out.contains(&Request::MovedToNewest { moved: 0, stayed: 0 }));
}

#[test]
fn a_conversation_moves_as_its_run_is_prepared_and_one_that_may_not_stays() {
    let mut h = Harness::new();
    settings_charters(&mut h, 1, &[(7, 1, Some(&[0, 1]))]);
    let mut first = settings_agent(1, 0);
    first.flags.conversation = true;
    let mut second = settings_agent(2, 1);
    second.flags.conversation = true;
    h.make(vec![first, second]);
    settings_charters(&mut h, 2, &[(7, 1, Some(&[0, 1])), (7, 2, Some(&[0]))]);
    for number in [1, 2] {
        h.send(Event::Prepare { reply_to: to(), task: number });
    }
    assert_eq!(h.domain.task(1).unwrap().settings, crate::SettingsRevision { task: 2, run: Some(2) });
    assert_eq!(h.domain.task(2).unwrap().settings, crate::SettingsRevision { task: 1, run: Some(1) });
    assert_eq!(h.domain.holders(1), 1);
    assert_eq!(h.domain.holders(2), 1);
}

#[test]
fn the_last_holder_moving_releases_its_revision() {
    let mut h = Harness::new();
    h.make(vec![task(1, &[]), task(2, &[])]);
    settings_charters(&mut h, 2, &[(1, 1, Some(&[0]))]);
    let out = h.send(Event::MoveToNewest { from: None });
    assert_eq!(
        out.iter()
            .filter(|request| match request {
                Request::Released { revision: 1 } => true,
                _ => false,
            })
            .count(),
        1
    );
    assert_eq!(h.domain.holders(1), 0);
    assert_eq!(h.domain.holders(2), 2);
}

#[test]
#[expect(clippy::too_many_lines, reason = "both admissions show the same charter selection against one setup")]
fn a_recurring_tasks_period_batch_and_an_accepted_proposals_tasks_are_made_on_the_newest() {
    let mut h = Harness::new();
    let mut master = task(100, &[]);
    master.executor = Executor::Procedure { connector: 1, code: 1 };
    master.contract = Contract::Report { words: 0 };
    master.numbers = Numbers { budget: 0, spent: 0, spent_below: 0, reserved: 0 };
    master.recurring = Some(Box::new(crate::RecurringTemplate {
        key: 1,
        batch: Box::new([task(1, &[])]),
        overlap: crate::RecurringOverlap::Skip,
    }));
    let out = h.send(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: to(),
        creator: Party::Deployment { project: 1 },
        batch: Box::new([master]),
    });
    assert!(
        out.iter().any(|request| match request {
            Request::Made { .. } => true,
            _ => false,
        }),
        "{out:?}"
    );
    assert_eq!(h.domain.task(100).expect("template made").settings.task, 1);
    settings_charters(&mut h, 2, &[(1, 1, Some(&[0]))]);
    h.send(Event::OpenPeriod { reply_to: to(), project: 1, period: 1, budget: 1000 });
    let due = h.send(Event::TickRecurring { task: 100, period: 1 });
    assert!(due.contains(&Request::RecurringDue { task: 100, period: 1, members: 1 }), "{due:?}");
    h.send(Event::RecurringBatch { task: 100, period: 1, numbers: Box::new([101]) });
    let Stored::Live(row) = &h.stored[&Key::Live(101)] else { panic!("period task saved") };
    assert_eq!(row.settings, crate::SettingsRevision { task: 2, run: None });
    assert_eq!(row.funder, Funder::Recurring { project: 1, task: 100, period: 1 });
    assert_eq!(h.domain.task(100).expect("template retained").settings.task, 1);

    let mut proposer = task(200, &[]);
    proposer.funder = Funder::Period { project: 1, period: 1 };
    h.make(vec![proposer]);
    let mut member = task(201, &[]);
    member.funder = Funder::Task(200);
    let batch = Box::new([member]);
    let out = h.send(Event::Propose {
        reply_to: to(),
        proposal: crate::Proposal {
            number: 300,
            proposer: 200,
            project: 1,
            action: crate::ProposalAction::Batch(batch.clone()),
            reason: b"Please make this delegate".as_slice().into(),
            as_holder: false,
            state: crate::ProposalState::Pending {
                holder: crate::ProposalHolder::Person(9),
                since: h.env.wall,
                holding: None,
            },
        },
    });
    assert!(
        out.iter().any(|request| match request {
            Request::Done { .. } => true,
            _ => false,
        }),
        "{out:?}"
    );
    assert!(h.domain.task(200).expect("pending proposer").proposal.is_some());
    assert!(!h.stored.contains_key(&Key::Live(201)));
    settings_charters(&mut h, 3, &[(1, 1, Some(&[0]))]);
    // As at the parent boundary, acceptance applies its action before deciding the proposal.
    let made = h.send(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: to(),
        creator: Party::Task(200),
        batch,
    });
    assert!(
        made.iter().any(|request| match request {
            Request::Made { .. } => true,
            _ => false,
        }),
        "{made:?}"
    );
    let accepted = h.send(Event::DecideProposal {
        reply_to: to(),
        proposer: 200,
        proposal: 300,
        message: Some(301),
        by: Party::Person(9),
        decision: crate::ProposalDecision::Accept,
    });
    assert!(
        accepted.iter().any(|request| match request {
            Request::ProposalDecided {
                proposer: 200, number: 300, outcome: crate::ProposalOutcome::Accepted, ..
            } => true,
            _ => false,
        }),
        "{accepted:?}"
    );
    let Stored::Live(row) = &h.stored[&Key::Live(201)] else { panic!("accepted task saved") };
    assert_eq!(row.settings, crate::SettingsRevision { task: 3, run: None });
    assert_eq!(h.domain.task(200).expect("proposer kept its revision").settings.task, 2);
}

fn place(task: u64, person: u64, number: u64) -> Event {
    Event::Place {
        reply_to: to(),
        hold: crate::PlacedHold {
            number,
            project: 1,
            owner: crate::Owner::Party { person },
            mode: crate::Mode::Stop,
            scope: crate::Scope::Subtree { task },
            reason: Box::from(b"Parked".as_slice()),
            placed_at: 0,
            revision: 1,
            exempt: Box::new([]),
            lifted: false,
        },
    }
}

#[test]
fn a_refused_release_refuses_its_acceptance_and_changes_nothing() {
    let mut h = Harness::new();
    h.make(vec![task(200, &[]), task(201, &[])]);
    h.send(place(200, 1, 400));
    h.send(Event::Propose {
        reply_to: to(),
        proposal: crate::Proposal {
            number: 401,
            proposer: 201,
            project: 1,
            action: crate::ProposalAction::ReleasePlaced { task: 200, hold: 400, revision: 1 },
            reason: Box::new([]),
            as_holder: false,
            state: crate::ProposalState::Pending {
                holder: crate::ProposalHolder::Person(1),
                since: h.env.wall,
                holding: None,
            },
        },
    });
    // Inject the stale boundary case: ordinary lifting would already withdraw it.
    h.domain.placed.get_mut(&400).expect("retained hold").revision = 2;
    let before = h.domain.task(200).expect("held task").clone();
    let pending = h.domain.task(201).expect("proposer").clone();
    let stored = h.stored.clone();
    let out = h.send(Event::DecideProposal {
        reply_to: to(),
        proposer: 201,
        proposal: 401,
        message: Some(402),
        by: Party::Person(1),
        decision: crate::ProposalDecision::Accept,
    });
    assert!(out.iter().any(|r| match r {
        Request::Refused { problem, .. } => problem.why == crate::Refusal::HoldRevision { revision: 2 },
        _ => false,
    }));
    assert_eq!(h.domain.task(200), Some(&before));
    assert_eq!(h.domain.task(201), Some(&pending));
    assert_eq!(h.stored, stored);
}

#[test]
fn a_release_acceptance_reserves_the_siblings_withdrawal_and_release_revisions() {
    let mut h = Harness::new();
    h.make(vec![task(200, &[]), task(201, &[])]);
    h.send(place(200, 1, 400));
    for proposer in [200, 201] {
        h.send(Event::Propose {
            reply_to: to(),
            proposal: crate::Proposal {
                number: 401 + proposer,
                proposer,
                project: 1,
                action: crate::ProposalAction::ReleasePlaced { task: 200, hold: 400, revision: 1 },
                reason: Box::new([]),
                as_holder: false,
                state: crate::ProposalState::Pending {
                    holder: crate::ProposalHolder::Person(1),
                    since: h.env.wall,
                    holding: None,
                },
            },
        });
    }
    crate::domain::task_mut(&mut h.domain, 200).expect("held proposer").record.revision = u64::MAX - 1;
    let target = h.domain.task(200).expect("held target").clone();
    let pending = h.domain.task(201).expect("accepting proposer").clone();
    let out = h.send(Event::DecideProposal {
        reply_to: to(),
        proposer: 201,
        proposal: 602,
        message: Some(700),
        by: Party::Person(1),
        decision: crate::ProposalDecision::Accept,
    });
    assert!(out.iter().any(|r| match r {
        Request::Refused { problem, .. } => problem.why == crate::Refusal::State,
        _ => false,
    }));
    assert_eq!(h.domain.task(200), Some(&target));
    assert_eq!(h.domain.task(201), Some(&pending));
    assert!(!h.domain.placed_hold(400).expect("unchanged hold").lifted);
}

#[test]
fn served_chat_comes_from_the_task_tree_and_requires_a_person_conversation() {
    let mut h = Harness::new();
    let mut chat = task(1, &[]);
    chat.flags.conversation = true;
    chat.numbers.budget = 1000;
    chat.authority.budget.spend = 1000;
    h.make(vec![chat]);
    let mut delegate = task(2, &[]);
    delegate.funder = Funder::Task(1);
    let out = h.send(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: to(),
        creator: Party::Task(1),
        batch: Box::new([delegate]),
    });
    assert!(
        out.iter().any(|r| match r {
            Request::Made { .. } => true,
            _ => false,
        }),
        "{out:?}"
    );
    assert_eq!(h.domain.served_chat(2), Some(1));
    assert_eq!(h.domain.served_chat(1), None);
    assert_eq!(h.domain.served_chat(999), None);
    let id = h.domain.names.get(&1).copied().expect("live chat");
    h.domain.tasks.get_mut(id).expect("live chat").record.flags.conversation = false;
    assert_eq!(h.domain.served_chat(2), None);
}

#[test]
fn a_proposal_s_lines_name_it_and_say_its_making() {
    let mut h = Harness::new();
    h.make(vec![task(1, &[])]);
    let proposal = crate::Proposal {
        number: 7,
        proposer: 1,
        project: 1,
        action: crate::ProposalAction::Release { task: 1 },
        reason: Box::from(b"release".as_slice()),
        as_holder: false,
        state: crate::ProposalState::Pending {
            holder: crate::ProposalHolder::Person(9),
            since: Wall::EPOCH,
            holding: None,
        },
    };
    for (change, state, made) in [
        (crate::Change::Proposed, proposal.state.clone(), true),
        (crate::Change::ProposalPassed, proposal.state.clone(), false),
        (crate::Change::ProposalAccepted, crate::ProposalState::Accepted { by: Party::Person(9) }, false),
        (
            crate::Change::ProposalRejected,
            crate::ProposalState::Rejected { by: Party::Person(9), reason: Box::from(b"no".as_slice()) },
            false,
        ),
        (crate::Change::ProposalWithdrawn, crate::ProposalState::Withdrawn, false),
    ] {
        let mut out = Queue::uncapped();
        crate::positions::history(
            &mut h.domain,
            &h.env,
            crate::Proposal { state, ..proposal.clone() },
            Party::Person(9),
            change,
            &mut out,
        );
        let lines: Vec<_> = core::iter::from_fn(|| out.pop())
            .filter_map(|request| match request {
                Request::Save { record: Stored::Activity(row) } => Some(row.line),
                _ => None,
            })
            .collect();
        assert_eq!(
            lines,
            vec![crate::Line::Decided {
                revision: h.domain.task(1).unwrap().revision,
                proposal: Some(crate::DecidedProposal { number: 7, made }),
                llm: None,
            }],
            "{change:?}"
        );
    }
}

#[test]
fn a_bound_creation_checks_and_records_the_effective_executor_without_changing_its_request() {
    for reference in [
        crate::CharterRef::Project(b"implementer".as_slice().into()),
        crate::CharterRef::Composed { way: b"sample".as_slice().into(), recipe: b"child".as_slice().into() },
    ] {
        let mut test = Harness::with_charter_capacity(1);
        test.domain.set_project_charters(1, 7);
        let mut asked = task(10, &[]);
        asked.charter = Some(reference.clone());
        asked.executor = Executor::Agent { charter: 2 };
        let mut out = Queue::uncapped();
        crate::step_with_charters(
            &mut test.domain,
            &test.env,
            Event::Make {
                reads_project: false,
                maker: None,
                places: Box::new([]),
                reply_to: to(),
                creator: Party::Person(9),
                batch: Box::new([asked.clone()]),
            },
            &[Some(crate::CharterBinding { charter: 1, scope: reference.clone() })],
            false,
            &mut out,
        );
        let row = test.domain.task(10).expect("only the effective charter is offered");
        assert_eq!(row.executor(), Executor::Agent { charter: 1 });
        assert_eq!(row.scope(), Some(&reference));
        assert_eq!(row.charters, 7);
        assert_eq!(asked.executor, Executor::Agent { charter: 2 });
        assert_eq!(asked.charter.as_ref(), Some(&reference));
    }
}

#[test]
fn a_timeline_event_keeps_the_title_at_its_write() {
    use crate::timeline::TimelineKind;
    const TASK: u64 = 12;
    const NAME: &[u8] = b"Login fix";
    let mut h = Harness::new();
    let mut row = task(TASK, &[]);
    row.spec = spec(b"Fix the login page\nIt fails on Safari");
    h.make(vec![row]);
    h.amend(TASK, Amendment { name: Some(NAME.into()), ..amendment() });
    let fact = h.stored.values().find_map(|row| {
        let Stored::Timeline(fact) = row else { return None };
        (fact.address == TASK && fact.event.kind == TimelineKind::Amended { actor: Party::Person(REQUESTER) })
            .then_some(fact)
    });
    assert_eq!(fact.expect("the rename event").event.task.title.as_ref(), NAME);
}

#[test]
fn a_need_answer_keeps_the_title_at_its_write() {
    use crate::timeline::{NeedIdentity, NeedObject, NeedQuestion, NeedScope, NeedText, PersonForm, TimelineKind};
    const TASK: u64 = 12;
    const ANSWERER: u64 = 10;
    const PROJECT: u32 = 1;
    const NAME: &[u8] = b"Login fix";
    let mut h = Harness::with_person_reports();
    let address = PersonAddress::Person(ANSWERER);
    let mut row = person_report(TASK, &[], address);
    row.spec = spec(b"Fix the login page\nIt fails on Safari");
    h.make(vec![row]);
    let need = NeedIdentity { task: TASK, object: NeedObject::PersonTask };
    let question = NeedQuestion::PersonTask {
        words: NeedText { bytes: b"Can you check Safari?".as_slice().into(), cut: false },
        form: PersonForm::Words,
    };
    let scope = NeedScope { project: PROJECT, audience: Box::new([address]) };
    h.domain.expose_need(TASK, need, question, scope, h.env.wall, &mut Queue::uncapped());
    h.amend(TASK, Amendment { name: Some(NAME.into()), ..amendment() });
    h.send(Event::AnswerPerson {
        reply_to: to(),
        task: TASK,
        person: ANSWERER,
        result: TaskResult::Report { raised: Box::new([]), words: b"Checked".as_slice().into() },
    });
    let answer = h.stored.values().find_map(|row| {
        let Stored::Timeline(fact) = row else { return None };
        match fact.event.kind {
            TimelineKind::NeedAnswered { .. } => Some(fact),
            _ => None,
        }
    });
    assert_eq!(answer.expect("the answer event").event.task.title.as_ref(), NAME);
}

#[test]
fn timeline_keeps_the_admitted_batches_not_their_walls_or_retries() {
    use crate::timeline::TimelineKind;
    let mut h = Harness::new();
    h.make(vec![task(1, &[])]);
    let child = |number| {
        let mut row = task(number, &[]);
        row.funder = Funder::Task(1);
        row.numbers.budget = 10;
        row.authority.budget.spend = 10;
        row
    };
    for batch in [vec![child(2), child(3)], vec![child(3)], vec![child(4)]] {
        h.send(Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: to(),
            creator: Party::Task(1),
            batch: batch.into_boxed_slice(),
        });
    }
    h.amend(3, amendment());
    let amended = h.stored.values().find(|row| {
        let Stored::Timeline(fact) = row else { return false };
        fact.event.kind == TimelineKind::Amended { actor: Party::Person(9) }
    });
    let Some(Stored::Timeline(amended)) = amended else { panic!("has accepted amendment") };
    assert_eq!(amended.event.task.task, 3);
    assert_eq!(amended.address, 3);
    let seen: Vec<_> = h
        .stored
        .values()
        .filter_map(|row| {
            let Stored::Timeline(row) = row else { return None };
            let TimelineKind::Delegated { first, members } = &row.event.kind else { return None };
            assert_eq!(row.event.task.task, 1);
            assert_eq!(row.address, 1);
            Some((*first, members.iter().map(|member| member.task).collect::<Vec<_>>()))
        })
        .collect();
    assert_eq!(seen, [(true, vec![2, 3]), (false, vec![4])]);
    let mut grandchild = child(5);
    grandchild.funder = Funder::Task(2);
    grandchild.numbers.budget = 2;
    grandchild.authority.budget.spend = 2;
    h.send(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: to(),
        creator: Party::Task(2),
        batch: Box::new([grandchild]),
    });
    assert!(h.domain.task(5).is_some());
    for number in [5, 2] {
        for event in [
            Event::Cancel {
                reply_to: to(),
                by: Party::Person(9),
                operation: Cancel { task: number, reason: Box::from(&b"Ended"[..]), grace: None, message: None },
            },
            Event::EffectsSettled { task: number },
            Event::Settled { task: number },
        ] {
            for request in h.send(event) {
                if let Request::Save { record: Stored::Timeline(row) } = request {
                    panic!("cancellation wrote a timeline event: {row:?}");
                }
            }
        }
        assert!(h.stored.contains_key(&Key::Ended(number)));
    }
}
