//! Committed inbox facts for the renderer's page goldens.
use super::{held_chat, proposal_world, task, text};
use crate::{Scripted, Test, World, test};
use jig_client_domain::contract::{
    self as c, ChipExecutor, Count, DocumentText, Ending, Escalation, InboxGroup, InboxReadGroup, Needs, ObjectKey,
    Phase, Question, Read, ReadValue, Requester, ResultValue, Revision, TaskLine,
};
use jig_client_scripted_engine::{Change, Rows, Source};
use skein_lib::{Time, Wall};
/// Enough distinct objects for an inbox containing every entry kind.
#[must_use]
pub fn limits() -> jig_client_test_domain::Limits {
    let mut limits = test::limits();
    limits.jig.objects = 8;
    limits.client.domain.watches = 16;
    limits.client.domain.rows = 4;
    limits.client.domain.document_bytes = 8192;
    limits
}
#[must_use]
pub fn client(seed: u64) -> (jig_client_test_domain::Domain, jig_client_test_view::View<'static>) {
    test::new(&limits(), seed)
}
/// One row of each inbox kind, with its real card document.
#[must_use]
pub fn inbox() -> World<Test, Scripted> {
    let mut world = proposal_world(91);
    let reply = cards(&mut world);
    rows(&mut world, &reply);
    world
}
fn cards(world: &mut World<Test, Scripted>) -> TaskLine {
    let ReadValue::Task(held) = held_chat(91).front().engine.truth().objects[&ObjectKey::Task(9)].clone() else {
        panic!("held fixture is a task")
    };
    let mut frame = super::frame(7);
    frame.needs = Needs { questions: 1, proposals: 1, escalations: 1, person_tasks: 1, words: 0 };
    frame.needs_total = 4;
    frame.updates.value = 2;
    world.front().engine.act(Time::ZERO, Wall::EPOCH, Change::Me(frame)).expect("golden frame fits");
    let task = task();
    let question = Question {
        task: task.chip.clone(),
        from: Some(Requester::Person(7)),
        message: 1,
        words: DocumentText::complete(text(b"Which option?")),
        since: Wall::EPOCH,
        acts: test::list([]),
        ending: None,
    };
    let mut person_chip = task.chip.clone();
    person_chip.task = 10;
    person_chip.executor = ChipExecutor::Party { party: 7 };
    person_chip.details = Box::new(super::owner_chip(
        c::ChipPhase::Person { address: c::PersonAddress::Party(7), taken_by: None, since: Some(Wall::EPOCH) },
        None,
    ));
    {
        let c::ChipPhaseFacts { details, .. } = person_chip.details.as_mut();
        details.executor = c::Executor::Person(c::PersonAddress::Party(7));
    }
    let person = c::PersonTask {
        task: person_chip,
        revision: Revision { value: 1 },
        requester: Requester::Person(7),
        spec: task.spec.clone(),
        address: c::PersonAddress::Party(7),
        taken_by: None,
        since: Some(Wall::EPOCH),
        stall: None,
        deadline: None,
        contract: c::TaskContractDocument::Report { words: 32 },
        results: test::list([]),
        cut: false,
        acts: test::list([]),
    };
    let mut result_chip = task.chip.clone();
    result_chip.task = 11;
    result_chip.phase = Phase::Done;
    result_chip.details = Box::new(super::owner_chip(c::ChipPhase::Ended, None));
    {
        let c::ChipPhaseFacts { details, .. } = result_chip.details.as_mut();
        details.ended_at = Some(Wall::EPOCH);
        details.ending = Some(c::ChipEnding::Done(ResultValue::Report(DocumentText::complete(text(b"Finished")))));
    }
    let result = c::Result {
        raised: c::Text::empty(),
        task: result_chip,
        ending: Ending::Done,
        value: Some(ResultValue::Report(DocumentText::complete(text(b"Finished")))),
        at: Some(Wall::EPOCH),
        details: None,
        acts: test::list([]),
    };
    for (key, value) in [
        (ObjectKey::Question { task: 9, message: 1 }, ReadValue::Question(Box::new(question))),
        (ObjectKey::Escalation(9), ReadValue::Escalation(Box::new(Escalation { acts: held.acts.clone(), task: held }))),
        (ObjectKey::PersonTask(10), ReadValue::PersonTask(Box::new(person))),
        (ObjectKey::Result(11), ReadValue::Result(Box::new(result))),
    ] {
        world
            .front()
            .engine
            .act(Time::ZERO, Wall::EPOCH, Change::Object { project: 1, key, value })
            .expect("golden object fits");
    }
    reply(task)
}
fn reply(task: c::Task) -> TaskLine {
    TaskLine {
        parts: skein_lib::List::with_capacity(0),
        summary_only: false,
        work: task.work,
        recipe: task.recipe,
        recipes: task.recipes,
        chip: {
            let mut chip = task.chip;
            chip.title = DocumentText::complete(text(b"Hello"));
            chip
        },
        project: 1,
        requester: jig_client_domain::contract::Requester::Person(1),
        tracked: None,
        label: 1,
        flags: reply_flags(),
        changed: Wall::EPOCH,
        last_activity: Wall::EPOCH,
        ended_at: None,
        budget: task.budget,
        waits_on: jig_client_domain::contract::WaitsOn::Nothing,
        wait: None,
        nearest: None,
        phases: jig_client_domain::contract::PhaseCounts {
            waiting: 0,
            idle: 0,
            starting: 0,
            running: 0,
            backing_off: 0,
            closing: 0,
            held: 0,
            done: 0,
            failed: 0,
            cancelled: 0,
        },
        delegates_done: 0,
        delegates_total: 0,
        closer: false,
        ordinary_delegates: jig_client_domain::contract::OrdinaryDelegates::ZERO,
        held_below: 0,
        conversation: Some(jig_client_domain::contract::ConversationRead {
            seen: 0,
            unread: Count { value: 1, limited: false },
        }),
    }
}
fn rows(world: &mut World<Test, Scripted>, reply: &TaskLine) {
    for group in [InboxReadGroup::Needs, InboxReadGroup::Updates] {
        let rows = [
            (1, InboxGroup::Questions, ObjectKey::Question { task: 9, message: 1 }),
            (3, InboxGroup::Escalations, ObjectKey::Escalation(9)),
            (2, InboxGroup::Proposals, ObjectKey::Proposal(super::proposal().key)),
            (4, InboxGroup::PersonTasks, ObjectKey::PersonTask(10)),
            (5, InboxGroup::Results, ObjectKey::Result(11)),
            (6, InboxGroup::Replies, ObjectKey::Task(9)),
        ]
        .into_iter()
        .filter(|(_, kind, _)| InboxReadGroup::of(*kind) == group)
        .map(|(position, kind, object)| {
            crate::stories::inbox_entry(
                object,
                1,
                kind,
                position,
                Wall::EPOCH,
                (kind == InboxGroup::Replies).then(|| Box::new(reply.clone())),
            )
        })
        .collect();
        world
            .front()
            .engine
            .act(
                Time::ZERO,
                Wall::EPOCH,
                Change::Source(Source {
                    party: 7,
                    read: Read::Inbox { group, project: None, kind: None, goal: None, after: None },
                    rows: Rows::Inbox(rows),
                }),
            )
            .expect("golden rows fit");
    }
}

fn reply_flags() -> c::TaskFlags {
    c::TaskFlags {
        ended_by: c::EndedBy::Result,
        conversation: true,
        listed: false,
        retention: c::Retention::ForgottenOnceRead,
    }
}
