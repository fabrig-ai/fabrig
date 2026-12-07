//! Run preparation chooses instructions and messages for its reasons (jig/docs/design/domain/engine/executors.md, 1).
use super::briefs::{SERVING, assert_no_claim, plan_fixture, section, tree_core_with_sections};
use crate::engine::{Peer, Request};
use crate::routing::run::{
    parts::{offered_kinds, run_instructions},
    preparation,
};
use crate::tests::*;
use jig_domain_contract::parts;
use jig_domain_link::{Form, Scheme};
use tasks::Reasons;

fn part(on: Reasons, instructions: &[u8]) -> CharterPart {
    CharterPart { on, instructions: instructions.into() }
}

#[test]
fn run_parts_follow_reasons_in_order_and_own_instructions_replace_them() {
    let mut charter = config(1).defaults.charters[0].clone();
    charter.policy.resume = false;
    charter.policy.instructions = b"S".as_slice().into();
    let parts = Box::new([part(Reasons::FIRST, b"F"), part(Reasons::QUESTION, b"Q")]);
    let none: Box<[CharterPart]> = Box::new([]);
    for (name, parts, own, reasons, instructions, offered) in [
        ("none", none, None, Reasons::FIRST, b"S".as_slice(), Reasons::ALL),
        ("first", parts.clone(), None, Reasons::FIRST, b"S\n\nF", Reasons::EMPTY),
        (
            "first and question",
            parts.clone(),
            None,
            Reasons::FIRST.union(Reasons::QUESTION),
            b"S\n\nF\n\nQ",
            Reasons::QUESTION,
        ),
        ("question", parts.clone(), None, Reasons::QUESTION, b"S\n\nQ", Reasons::QUESTION),
        ("unmatched", parts.clone(), None, Reasons::RESULT, b"S", Reasons::EMPTY),
        (
            "both read once",
            Box::new([part(Reasons::QUESTION.union(Reasons::RESULT), b"QR")]),
            None,
            Reasons::QUESTION.union(Reasons::RESULT),
            b"S\n\nQR",
            Reasons::QUESTION.union(Reasons::RESULT),
        ),
        (
            "whole selected on",
            Box::new([part(Reasons::QUESTION.union(Reasons::RESULT), b"QR")]),
            None,
            Reasons::QUESTION,
            b"S\n\nQR",
            Reasons::QUESTION.union(Reasons::RESULT),
        ),
        ("own", parts.clone(), Some(b"own".as_slice()), Reasons::FIRST, b"own", Reasons::ALL),
        ("empty own", parts, Some(b"".as_slice()), Reasons::FIRST, b"", Reasons::ALL),
    ] {
        charter.parts = parts;
        assert_eq!(
            run_instructions(&charter, None, own, reasons, false).as_ref(),
            instructions,
            "{name}: instructions"
        );
        assert_eq!(offered_kinds(&charter, None, own.is_some(), reasons, false), offered, "{name}: offered");
    }
}

#[test]
fn preparation_offers_person_words_and_keeps_an_uncovered_question() {
    let (mut core, mut limits) = make_tree();
    let charter = core.settings.current_mut().test_charter_mut(1);
    charter.policy.resume = false;
    charter.policy.instructions = b"S".as_slice().into();
    charter.parts = Box::new([part(Reasons::FIRST, b"F")]);
    // A skipped question comes first, so the run-inbox cap is applied after filtering.
    limits.tasks.run_inbox = 1;
    for (number, from, kind) in [
        (1, tasks::Party::Task(2), tasks::MessageKind::Question),
        (2, tasks::Party::Person(1), tasks::MessageKind::Words),
    ] {
        send_task(
            &mut core,
            &limits,
            tasks::Event::Message {
                reply_to: ReplyTo::new(Token::new(number)),
                project: 1,
                operation: tasks::Message {
                    task: 1,
                    word: tasks::Word {
                        forced: false,
                        number,
                        from,
                        kind,
                        words: b"person".as_slice().into(),
                        at: Wall::EPOCH,
                        hits: 1,
                        eligible: true,
                        each: false,
                        passed: None,
                    },
                },
            },
        );
    }
    runs::run_choice::host(&mut core, &limits, Token::new(7), &[b"scripted"]);
    watch_outputs(&mut core, &limits, CoreEvent::Account(accounts::Event::Want));
    watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Account(accounts::Event::Component(accounts::FromComponent::Granted {
            form: Form::Credential(Scheme::Bearer),
            account: 1,
            generation: 1,
            valid: Duration::from_secs(60),
        })),
    );
    send_task(&mut core, &limits, tasks::Event::Prepare { reply_to: ReplyTo::new(Token::new(1)), task: 1 });
    core.preparation.keep_context(1, core.tasks.run_context(1).unwrap());
    preparation::begin(&mut core, 1).expect("fixture attempt");
    core.begin_transcript(1, 0, None);
    let reasons = core.preparation.context(1).unwrap().reasons;
    let out = plan_fixture(&mut core, &limits, 1);
    let mut prepared = None;
    for request in &out {
        if let Some(Assignment { run, messages, attempt, .. }) = super::briefs::agent_assignment(request) {
            prepared = Some((run, messages, *attempt));
        }
    }
    let (run, messages, attempt) = prepared.expect("prepared run");
    assert_eq!(run.policy.instructions.as_ref(), b"S\n\nF");
    let mut numbers = List::with_capacity(limits.tasks.run_inbox);
    for word in messages {
        numbers.push(word.number).unwrap();
    }
    assert_eq!(numbers.as_slice(), [2]);
    let proof = core.runs.proof(1).unwrap();
    assert_eq!(proof.outstanding.as_ref(), [2]);
    assert_eq!(proof.offered, Some(2));
    let claimed = core.tasks.task(1).unwrap();
    assert_eq!(claimed.attempt, attempt);
    assert_eq!(claimed.run().unwrap().reasons, reasons);
    assert_eq!(claimed.offered(), Reasons::EMPTY);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Arrival {
    BeforeBrief,
    DuringResult,
    DuringNotes,
    BeforeComplete,
    DuringPlan,
}

fn preparing_parts(parts: bool, questions: bool) -> (Core, Limits) {
    let (mut core, limits) = tree_core_with_sections(&[SERVING], limits().brief);
    let mut root = new_row(&core, 1, tasks::Funder::Period { project: 1, period: 1 }, Some(4));
    root.wake.questions = questions;
    root.wake.words = tasks::WakeRule::Never;
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([root]));
    let child = new_row(&core, 2, tasks::Funder::Task(1), None);
    fixtures::make_batch(&mut core, &limits, tasks::Party::Task(1), Box::new([child]));
    // Asking its requester keeps a live sender's phase unchanged in the prepared brief.
    send_task(&mut core, &limits, tasks::Event::Prepare { reply_to: ReplyTo::new(Token::new(2)), task: 2 });
    send_task(
        &mut core,
        &limits,
        tasks::Event::Claim {
            sources: None,
            fresh: None,
            session_end: None,
            reply_to: ReplyTo::new(Token::new(2)),
            task: 2,
            attempt: 1,
            resumed: false,
            budget: 1,
            account: None,
            writes: Box::new([]),
            reasons: Reasons::FIRST,
            offered: Reasons::ALL,
        },
    );
    let charter = core.settings.current_mut().test_charter_mut(1);
    charter.policy.resume = false;
    charter.policy.instructions = b"S".as_slice().into();
    if parts {
        charter.parts = Box::new([part(Reasons::FIRST, b"F"), part(Reasons::QUESTION, b"Q")]);
    }
    runs::run_choice::host(&mut core, &limits, Token::new(7), &[b"scripted"]);
    runs::run_choice::account(&mut core, &limits, accounts::Event::Want);
    runs::run_choice::granted(&mut core, &limits, 1);
    send_task(&mut core, &limits, tasks::Event::Prepare { reply_to: ReplyTo::new(Token::new(1)), task: 1 });
    core.preparation.keep_context(1, core.tasks.run_context(1).unwrap());
    preparation::begin(&mut core, 1).expect("fixture attempt");
    core.begin_transcript(1, 0, None);
    (core, limits)
}

#[test]
fn sent_words_follow_prepared_parts_and_always_complete_their_route() {
    for (name, parts, own, from, kind, appended) in [
        ("kept question", true, false, tasks::Party::Task(2), tasks::MessageKind::Question, false),
        ("person words", true, false, tasks::Party::Person(1), tasks::MessageKind::Words, true),
        ("no parts", false, false, tasks::Party::Task(2), tasks::MessageKind::Question, true),
        ("own instructions", true, true, tasks::Party::Task(2), tasks::MessageKind::Question, true),
    ] {
        let (mut core, limits) = preparing_parts(parts, true);
        if own {
            let mut row = core.tasks.task(1).unwrap().clone();
            row.agent_mut().expect("agent fixture").instructions = Some(b"own".as_slice().into());
            fixtures::restore(&mut core, &limits, Box::new([row]));
        }
        let prepared = core.preparation.context(1).unwrap().clone();
        let word = tasks::Word {
            forced: false,
            number: 1,
            from,
            kind,
            words: b"arriving".as_slice().into(),
            at: Wall::EPOCH,
            hits: 1,
            eligible: true,
            each: false,
            passed: None,
        };
        let request = Token::new(11);
        let key = CallKey { task: 2, attempt: 1, completion: 1, position: 0 };
        let flight = core.flights.fly_call(request, RoutedCall::Message(key));
        let route = core.sent(flight, 1, &word, limits.tasks.inbox_messages, limits.tasks.tasks);
        let SentRoute::Call { request: completed, key: caller, message } = route else {
            panic!("{name}: sent word completes its call");
        };
        assert_eq!((completed, caller, message), (request, key, word.number), "{name}: terminal route");
        let mut expected = prepared;
        if appended {
            expected.inbox = Box::new([word]);
            expected.last_message = 1;
        }
        assert_eq!(core.preparation.context(1), Some(&expected), "{name}: prepared snapshot");
        assert!(core.flights.land_task(flight).is_none(), "{name}: route consumed once");
    }
}

fn arrive(core: &mut Core, limits: &Limits, from: tasks::Party, kind: tasks::MessageKind) -> Box<[Output]> {
    watch_outputs(
        core,
        limits,
        CoreEvent::Tasks(tasks::Event::Message {
            reply_to: ReplyTo::new(Token::new(1)),
            project: 1,
            operation: tasks::Message {
                task: 1,
                word: tasks::Word {
                    forced: false,
                    number: 1,
                    from,
                    kind,
                    words: b"arriving".as_slice().into(),
                    at: Wall::EPOCH,
                    hits: 1,
                    eligible: true,
                    each: false,
                    passed: None,
                },
            },
        }),
    )
}

fn notes_load(out: &[Output]) -> Token {
    for request in out {
        if let Output::Port(Request::Held(held)) = request
            && let Peer::Store(engine_store::Out::Load { load: owner, range: engine_store::Range::Notes(_) }) = held
        {
            return *owner;
        }
    }
    panic!("preparation loads notes");
}

fn finish_brief(core: &mut Core, limits: &Limits, mut owner: Token) {
    // The fixture reads its goal, project and deployment scopes.
    const SCOPES: u32 = 3;
    let mut out: Box<[Output]> = Box::new([]);
    for _ in 0..SCOPES {
        out = watch_store_outputs(core, limits, point_answer(owner, None, false));
        for request in &out {
            if let Output::Port(Request::Held(held)) = request
                && let Peer::Store(engine_store::Out::Load { load: next, range: engine_store::Range::Notes(_) }) = held
            {
                owner = *next;
            }
        }
    }
    let mut planned = false;
    for request in &out {
        if let Output::Port(Request::Ask(
            jig_domain_contract::Connector(SERVING),
            contract::Ask::Parts(parts::Ask::Plan(plan)),
        )) = request
            && plan.task == 1
        {
            planned = true;
        }
    }
    assert!(planned, "preparation plans its brief");
}

fn answer_plan(core: &mut Core, limits: &Limits) {
    watch_connector_outputs(
        core,
        limits,
        SERVING,
        contract::Up::Parts(parts::Up::Planned {
            task: 1,
            workspace: parts::Workspace::None,
            sections: Box::new([section(b"context", Token::new(19), 1, 128)]),
        }),
    );
}

fn finish_section(core: &mut Core, limits: &Limits) -> Box<[Output]> {
    watch_connector_outputs(
        core,
        limits,
        SERVING,
        contract::Up::Parts(parts::Up::Sized { task: 1, section: Token::new(19), size: 1 }),
    )
}

#[test]
fn arrivals_adding_reasons_invalidate_preparation_and_other_words_follow_parts() {
    for arrival in [
        Arrival::BeforeBrief,
        Arrival::DuringResult,
        Arrival::DuringNotes,
        Arrival::BeforeComplete,
        Arrival::DuringPlan,
    ] {
        for (name, parts, questions, from, kind, kept) in [
            ("new question", true, true, tasks::Party::Task(2), tasks::MessageKind::Question, false),
            ("non-waking question", true, false, tasks::Party::Task(2), tasks::MessageKind::Question, false),
            ("non-waking words", true, false, tasks::Party::Task(2), tasks::MessageKind::Words, true),
            ("person words", true, true, tasks::Party::Person(1), tasks::MessageKind::Words, false),
            ("no parts", false, true, tasks::Party::Task(2), tasks::MessageKind::Question, false),
        ] {
            let (mut core, limits) = preparing_parts(parts, questions);
            let prepared = core.preparation.context(1).unwrap().clone();
            let mut result = None;
            if arrival == Arrival::DuringResult {
                let mut out = crate::routing::run::results::begin(&mut core, &mut Queue::uncapped(), 1, Box::new([12]));
                loads::resume_waiting(&mut core, &limits, &mut out);
                let mut requests = List::with_capacity(out.len());
                while let Some(request) = out.pop() {
                    requests.push(request).unwrap();
                }
                result = Some(runs::result_reads::requested(requests.as_slice(), 12));
            }
            let mut owner = None;
            if arrival != Arrival::BeforeBrief && arrival != Arrival::DuringResult {
                let out = last_empty_window_page(&mut core, &limits, 1);
                owner = Some(notes_load(&out));
            }
            if arrival == Arrival::BeforeComplete || arrival == Arrival::DuringPlan {
                finish_brief(&mut core, &limits, owner.unwrap());
            }
            if arrival == Arrival::BeforeComplete {
                answer_plan(&mut core, &limits);
            }
            drop(arrive(&mut core, &limits, from, kind));
            assert_eq!(core.preparation.contexts().contains_key(&1), kept, "{arrival:?}: {name}: context current");
            if !kept {
                let row = core.tasks.task(1).unwrap();
                assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Due), "{arrival:?}: {name}: due again");
                assert_eq!(row.run().unwrap().refusals, 0);
                assert_eq!(row.tries(), tasks::Tries::NONE);
                assert!(row.run().unwrap().retry_notice.is_none());
                assert!(
                    core.preparation.due_tasks().contains_key(&1),
                    "{arrival:?}: {name}: remembers the next activation"
                );
                assert_no_claim(&core, 1);
                continue;
            }
            assert_eq!(core.preparation.context(1), Some(&prepared), "{arrival:?}: prepared facts retained");
            if arrival == Arrival::BeforeBrief || arrival == Arrival::DuringResult {
                let out = match result {
                    Some(load) => watch_store_outputs(
                        &mut core,
                        &limits,
                        ended_answer(load, Some(Box::new(fixtures::ended_report(12, tasks::Party::Person(1)))), false),
                    ),
                    None => last_empty_window_page(&mut core, &limits, 1),
                };
                owner = Some(notes_load(&out));
            }
            if arrival != Arrival::BeforeComplete && arrival != Arrival::DuringPlan {
                finish_brief(&mut core, &limits, owner.unwrap());
            }
            if arrival != Arrival::BeforeComplete {
                answer_plan(&mut core, &limits);
            }
            let out = finish_section(&mut core, &limits);
            let mut budget = None;
            for request in &out {
                if let Some(Assignment { run, messages, attempt, .. }) = super::briefs::agent_assignment(request) {
                    assert_eq!(run.policy.instructions.as_ref(), b"S\n\nF", "{arrival:?}: prepared instructions");
                    assert!(messages.is_empty(), "{arrival:?}: kept word absent at start");
                    budget = Some(*attempt);
                }
            }
            let Some(attempt) = budget else { panic!("{arrival:?}: prepared run reaches claim") };
            let row = core.tasks.task(1).unwrap();
            assert_eq!(row.attempt, attempt, "{arrival:?}: claim made");
            assert_eq!(row.run().unwrap().reasons, prepared.reasons, "{arrival:?}: prepared reasons claimed");
            assert_eq!(row.offered(), Reasons::EMPTY);
            assert_eq!(row.run().unwrap().refusals, 0);
            assert_eq!(row.inbox.len(), 1, "{arrival:?}: kept word keeps its place");
        }
    }
}

fn subscribe_after_plan(core: &mut Core, limits: &Limits) -> u64 {
    let attempt = core.preparation.attempt(1).expect("first preparation has an attempt");
    let out = last_empty_window_page(core, limits, 1);
    finish_brief(core, limits, notes_load(&out));
    answer_plan(core, limits);
    let subscription = contract::topics::Subscription {
        number: 31,
        kind: tasks::SubscriptionKind::Topic { connector: SERVING, topic: 31 },
    };
    watch_connector_outputs(
        core,
        limits,
        SERVING,
        contract::Up::Topics(contract::topics::Up::Subscribe {
            reply: ReplyTo::new(Token::new(251)),
            task: 1,
            subscription,
        }),
    );
    assert_eq!(core.tasks.task(1).unwrap().subscriptions.as_ref(), &[subscription]);
    attempt
}

#[test]
fn a_subscription_after_plan_keeps_the_preparation_and_claims_its_attempt() {
    let (mut core, limits) = preparing_parts(true, true);
    let attempt = subscribe_after_plan(&mut core, &limits);
    let out = finish_section(&mut core, &limits);
    let mut claimed = None;
    for request in &out {
        if let Some(assignment) = super::briefs::agent_assignment(request) {
            claimed = Some(assignment.attempt);
            break;
        }
    }
    assert_eq!(claimed, Some(attempt), "the preparation reaches claim with its original attempt");
    assert_eq!(core.tasks.task(1).unwrap().attempt, attempt);
}

#[test]
fn a_newly_offered_word_after_plan_still_retires_the_preparation() {
    let (mut core, limits) = preparing_parts(true, true);
    subscribe_after_plan(&mut core, &limits);
    drop(arrive(&mut core, &limits, tasks::Party::Person(1), tasks::MessageKind::Words));
    assert!(!core.preparation.contexts().contains_key(&1));
    assert!(core.preparation.attempt(1).is_none());
    assert_eq!(core.tasks.task(1).unwrap().phase, tasks::Phase::Active(tasks::Active::Due));
}

#[test]
fn overlay_run_preparation_selects_default_then_overlay_parts() {
    let (mut core, mut limits) = make_tree();
    limits.run_bytes = 2048;
    let charter = core.settings.current_mut().test_charter_mut(1);
    charter.policy.resume = false;
    charter.policy.instructions = b"S".as_slice().into();
    charter.parts = Box::new([part(Reasons::FIRST, b"F")]);
    charter.policy.turns = 0;
    charter.policy.time = Duration::ZERO;
    let overlay = crate::settings::Overlay {
        instructions: b"O".as_slice().into(),
        parts: Box::new([part(Reasons::FIRST, b"OF"), part(Reasons::RESULT, b"skip")]),
        turns: Some(100),
        ..crate::settings::Overlay::empty()
    };
    let items = [crate::settings::Item {
        setting: crate::settings::Setting::Charter(1),
        edit: crate::settings::Edit::Set(crate::settings::Value::Overlay(Box::new(overlay))),
    }];
    crate::settings::check_change(
        core.settings.current(),
        &items,
        core.settings.configured(),
        core.config.connectors(),
        &limits,
    )
    .unwrap();
    drop(crate::settings::apply(core.settings.current_mut(), &items, 1));
    charters::rebuild(core.settings.current_mut(), &limits);
    // A skipped question comes first, so the run-inbox cap is applied after filtering.
    limits.tasks.run_inbox = 1;
    for (number, from, kind) in [
        (1, tasks::Party::Task(2), tasks::MessageKind::Question),
        (2, tasks::Party::Person(1), tasks::MessageKind::Words),
    ] {
        send_task(
            &mut core,
            &limits,
            tasks::Event::Message {
                reply_to: ReplyTo::new(Token::new(number)),
                project: 1,
                operation: tasks::Message {
                    task: 1,
                    word: tasks::Word {
                        forced: false,
                        number,
                        from,
                        kind,
                        words: b"person".as_slice().into(),
                        at: Wall::EPOCH,
                        hits: 1,
                        eligible: true,
                        each: false,
                        passed: None,
                    },
                },
            },
        );
    }
    runs::run_choice::host(&mut core, &limits, Token::new(7), &[b"scripted"]);
    watch_outputs(&mut core, &limits, CoreEvent::Account(accounts::Event::Want));
    watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Account(accounts::Event::Component(accounts::FromComponent::Granted {
            form: Form::Credential(Scheme::Bearer),
            account: 1,
            generation: 1,
            valid: Duration::from_secs(60),
        })),
    );
    send_task(&mut core, &limits, tasks::Event::Prepare { reply_to: ReplyTo::new(Token::new(1)), task: 1 });
    core.preparation.keep_context(1, core.tasks.run_context(1).unwrap());
    preparation::begin(&mut core, 1).expect("fixture attempt");
    core.begin_transcript(1, 0, None);
    let reasons = core.preparation.context(1).unwrap().reasons;
    let out = plan_fixture(&mut core, &limits, 1);
    let mut prepared = None;
    for request in &out {
        if let Some(Assignment { run, messages, attempt, .. }) = super::briefs::agent_assignment(request) {
            prepared = Some((run, messages, *attempt));
        }
    }
    let (run, messages, attempt) = prepared.expect("prepared run");
    assert_eq!(run.policy.instructions.as_ref(), b"S\n\nO\n\nF\n\nOF");
    assert_eq!((run.policy.turns, run.policy.time), (100, Duration::ZERO));
    let mut numbers = List::with_capacity(limits.tasks.run_inbox);
    for word in messages {
        numbers.push(word.number).unwrap();
    }
    assert_eq!(numbers.as_slice(), [2]);
    let proof = core.runs.proof(1).unwrap();
    assert_eq!(proof.outstanding.as_ref(), [2]);
    assert_eq!(proof.offered, Some(2));
    let claimed = core.tasks.task(1).unwrap();
    assert_eq!(claimed.attempt, attempt);
    assert_eq!(claimed.run().unwrap().reasons, reasons);
    assert_eq!(claimed.offered(), Reasons::EMPTY);
}
