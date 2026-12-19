//! The facts that make a chat's copy watch deliver again: a fact of the work its offers started marks the copy, and
//! a closed chat's copy is not marked by its former work.
use super::{change_start_fixture, restore_forge, task_change_row};
use crate::{Domain, Limits, Work};
use jig_domain_contract::{Connector, Up, requests};
use jig_domain_core::test_access;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Token};
use temper_engine_domain_forge as forge;

const CHAT: u64 = 40;
const OTHER: u64 = 41;

fn name() -> jig_domain_contract::resources::Name {
    jig_domain_contract::resources::Name { connector: 1, path: Box::new([Box::from(b"copy-branch".as_slice())]) }
}

/// A chat holding its copy, open or in its close grace, whose accepted offer started the fixture's change.
fn following(closed: bool) -> (Domain, Env<Limits>, u64) {
    let (mut domain, env, context) = change_start_fixture();
    let work = context.task;
    let mut chat = context.clone();
    chat.task = CHAT;
    chat.lineage = Box::new([]);
    chat.phase = tasks::Phase::Active(tasks::Active::Idle);
    chat.in_grace = closed;
    domain.forge.resource_claimed(name(), chat);
    let ancestor = jig_domain_contract::ops::AncestorContext {
        task: CHAT,
        executor: tasks::Executor::Agent { charter: 1 },
        contract: tasks::Contract::Report { words: 1 },
        requester: tasks::Party::Person(1),
        work: None,
        flags: tasks::Flags::PLAIN,
    };
    let mut moved = context;
    moved.lineage = Box::new([ancestor]);
    domain.forge.keep_procedure_context(moved);
    let mut copy = forge::CopyRecord::new(CHAT, forge::tag(1, 1), [1; 32]);
    copy.older_offers = Box::new([forge::OlderOffer {
        number: 1,
        way: Some(b"change".as_slice().into()),
        landing: false,
        started: Some(work),
    }]);
    restore_forge(&mut domain, &env, forge::Stored::Copy(Box::new(copy)));
    (domain, env, work)
}

/// The tasks whose copy subject the decision so far has marked.
fn marked(domain: &mut Domain) -> Box<[u64]> {
    let mut marked = List::uncapped();
    while let Some(work) = domain.work.pop() {
        if let Work::Connector(Connector(_), Up::Requests(requests::Up::Marked { subjects })) = work {
            for task in [CHAT, OTHER] {
                for subject in &subjects {
                    if *subject == Token::new(forge::copy_subject(task)) {
                        marked.push(task).expect("an uncapped list");
                    }
                }
            }
        }
    }
    marked.into_boxed()
}

/// The copy of the open chat is marked, or of none.
fn expected(marks: bool, closed: bool) -> &'static [u64] {
    if marks && !closed { &[CHAT] } else { &[] }
}

fn decided(task: u64, answered: bool) -> forge::Decided {
    forge::Decided {
        project: 1,
        number: 1,
        party: 1,
        task,
        at: skein_lib::Wall::EPOCH,
        question: b"Which behaviour?".as_slice().into(),
        options: Box::new([b"Small".as_slice().into(), b"Broad".as_slice().into()]),
        took: Some(0),
        why: Box::default(),
        overturned: false,
        reach: temper_protocol_reaches::Reach {
            kind: temper_protocol_reaches::Kind::Tests,
            class: temper_protocol_reaches::Class::Decide,
            reason: temper_protocol_reaches::Reason::Kind,
            dial: temper_protocol_reaches::Dial::AsSet,
            under: 0,
            sets: 0,
            matched: 0,
            words: None,
        },
        answered: if answered { Some(forge::DecisionAnswer { asker: 9, question: 1, head: None }) } else { None },
        goal: None,
    }
}

#[test]
fn a_fact_of_the_work_a_chats_offer_started_marks_its_copy_while_the_chat_is_open() {
    type Fact = fn(u64) -> forge::Stored;
    let facts: [(&str, Fact, bool); 7] = [
        ("the change moved", |work| forge::Stored::ChangeHot(Box::new(task_change_row(work, None).split().1)), true),
        ("a red its goal recorded", |work| forge::Stored::Red(red_of(work)), true),
        ("a milestone's progress", |work| forge::Stored::Milestone(milestone_of(work)), true),
        ("the chat's judgement answered its work's question", |_| forge::Stored::Decided(decided(CHAT, true)), true),
        ("a judgement not yet answered", |_| forge::Stored::Decided(decided(CHAT, false)), false),
        (
            "a change of other work",
            |_| forge::Stored::ChangeHot(Box::new(task_change_row(OTHER + 100, None).split().1)),
            false,
        ),
        ("a red of other work", |_| forge::Stored::Red(red_of(OTHER + 100)), false),
    ];
    for closed in [false, true] {
        for (fact, record, marks) in &facts {
            let (mut domain, _, work) = following(closed);
            marked(&mut domain); // the fixture's own marks are not the fact's
            crate::route::copy_marks::forge_saved(&mut domain, &record(work));
            assert_eq!(marked(&mut domain).as_ref(), expected(*marks, closed), "{fact}, chat closed: {closed}");
        }
    }
}

#[test]
fn a_fact_of_that_work_ending_marks_its_copy_while_the_chat_is_open() {
    type Fact = fn(u64) -> forge::Key;
    let facts: [(&str, Fact, bool); 4] = [
        ("a red its goal ended", |work| forge::Key::Red { goal: work, key: b"missing-tests".as_slice().into() }, true),
        ("the change erased", forge::Key::ChangeHot, true),
        ("a red of other work ended", |_| forge::Key::Red { goal: OTHER + 100, key: Box::default() }, false),
        ("a fact no copy follows", |_| forge::Key::ChatCard { chat: CHAT, card: 1 }, false),
    ];
    for closed in [false, true] {
        for (fact, key, marks) in &facts {
            let (mut domain, _, work) = following(closed);
            marked(&mut domain);
            crate::route::copy_marks::forge_erased(&mut domain, &key(work));
            assert_eq!(marked(&mut domain).as_ref(), expected(*marks, closed), "{fact}, chat closed: {closed}");
        }
    }
}

#[test]
fn a_card_of_the_chat_that_ends_marks_its_copy() {
    use crate::route::{core, store};
    for (ended, marks) in [(true, true), (false, false)] {
        let (mut domain, env, card) = following(false);
        let reach = temper_protocol_reaches::Reach {
            kind: temper_protocol_reaches::Kind::Tests,
            class: temper_protocol_reaches::Class::MustAsk,
            reason: temper_protocol_reaches::Reason::Kind,
            dial: temper_protocol_reaches::Dial::AsSet,
            under: 0,
            sets: 0,
            matched: 0,
            words: None,
        };
        restore_forge(
            &mut domain,
            &env,
            forge::Stored::ChatCard(forge::ChatCard { chat: CHAT, card, asker: 9, question: 1, reach }),
        );
        let mut row = test_access::core(&domain.engine).tasks.task(card).expect("the live task").clone();
        row.requester = tasks::Party::Task(CHAT);
        let stored = if ended {
            row.phase = tasks::Phase::Ended(tasks::Ending::Failed { reason: b"cancelled".as_slice().into() });
            tasks::Stored::Ended(Box::new(row))
        } else {
            tasks::Stored::Live(Box::new(row))
        };
        let mut decision = crate::store_route::load_decision(&mut domain, &env.limits);
        marked(&mut domain);
        let write = store::Write::Save(core::Record::Tasks(stored));
        crate::route::copy_marks::core_write(&mut domain, &env, &mut decision, &write);
        assert_eq!(marked(&mut domain).as_ref(), expected(marks, false), "the card's task ended: {ended}");
    }
}

fn red_of(goal: u64) -> forge::Red {
    forge::Red {
        goal,
        key: b"missing-tests".as_slice().into(),
        head: Box::new([0xab; 20]),
        why: b"The tests fail".as_slice().into(),
        by: forge::Filer::Task(goal),
        at: 1,
        generation: 1,
    }
}

fn milestone_of(task: u64) -> forge::MilestoneRow {
    forge::MilestoneRow { project: 1, task, name: b"Ship it".as_slice().into(), last_landing: None, ended: None }
}

/// The subjects of every mark the decision so far has made, in order.
fn marks(domain: &mut Domain) -> Box<[u64]> {
    let mut marks = List::uncapped();
    while let Some(work) = domain.work.pop() {
        if let Work::Connector(Connector(_), Up::Requests(requests::Up::Marked { subjects })) = work {
            for subject in &subjects {
                marks.push(subject.raw()).expect("an uncapped list");
            }
        }
    }
    marks.into_boxed()
}

#[test]
fn a_mark_of_a_copy_marks_the_chats_list_beside_it_once() {
    let copy = forge::copy_subject(CHAT);
    // (what the forge marks, what the decision marks)
    for (rule, tasks, expected) in [
        ("a copy", &[copy][..], &[copy, forge::CHATS_SUBJECT][..]),
        (
            "a copy beside the offers",
            &[copy, forge::OFFERS_SUBJECT],
            &[copy, forge::OFFERS_SUBJECT, forge::CHATS_SUBJECT],
        ),
        ("a copy and the chats already", &[copy, forge::CHATS_SUBJECT], &[copy, forge::CHATS_SUBJECT]),
        ("the offers alone", &[forge::OFFERS_SUBJECT], &[forge::OFFERS_SUBJECT]),
    ] {
        let (mut domain, _, _) = following(false);
        marks(&mut domain); // the fixture's own marks are not these
        crate::route::forge_route::marked(&mut domain, tasks);
        assert_eq!(marks(&mut domain).as_ref(), expected, "{rule}");
    }
}
