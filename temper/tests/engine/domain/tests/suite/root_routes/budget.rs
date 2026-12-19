//! Questions, delegation and effort decisions below the real loop.
use super::*;
use jig_domain_core::{documents, reads};
use jig_domain_core_vocabulary::documents::task_tree::{TaskLlm, TaskLlmGroup, TaskModel};
use temper_engine_domain_world::budget as b;

fn fixture(conversation: bool) -> (Driver, engine::Assignment) {
    b::configured([config(965), config(965)], conversation)
}

fn assert_task_llm(task: &documents::Task, model: u8, effort: &[u8]) {
    let effort = skein_lib::Name::from_checked(effort).expect("effort name");
    assert_eq!(
        task.llm,
        Some(TaskLlm {
            account: None,
            first: TaskLlmGroup {
                main: TaskModel { model, effort: Some(effort), speed: None },
                subagents: Box::new([]),
                charter_main: false,
                charter_subagents: false,
            },
            later: None,
        })
    );
}

fn inbox(driver: &mut Driver) -> Vec<documents::InboxEntry> {
    let reads::Answer::Page(page) = b::read(
        driver,
        reads::Read::Inbox {
            group: reads::Group::Needs,
            filter: reads::Filter { project: Some(1), goal: None },
            from: None,
        },
    ) else {
        panic!("inbox")
    };
    assert!(!page.cut);
    assert!(page.next.is_none());
    page.rows
        .into_iter()
        .filter_map(|row| match row {
            reads::PageRow::Inbox(entry) => Some(entry.clone()),
            _ => None,
        })
        .collect()
}

fn lines(driver: &Driver, task: u64) -> Vec<&tasks::ActivityLine> {
    driver
        .store
        .rows
        .values()
        .filter_map(|row| match row {
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Activity(line))) if line.task == task => {
                Some(line)
            }
            _ => None,
        })
        .collect()
}

fn heard_once(driver: &Driver, task: u64, message: u64, from: u64, kind: &tasks::MessageKind, words: &[u8]) {
    assert_eq!(
        lines(driver, task)
            .iter()
            .filter(|line| match &line.line {
                tasks::Line::Words { message: number, by, kind: found, words: text } =>
                    *number == message && *by == tasks::Party::Task(from) && found == kind && text.as_ref() == words,
                _ => false,
            })
            .count(),
        1
    );
}

#[test]
#[expect(clippy::too_many_lines, reason = "the whole story checks the durable read before the two-owner delegation")]
fn an_answer_descends_two_owners_before_the_investigation_starts() {
    let (mut driver, director) = fixture(true);
    let [a, a1] = b::owners(&mut driver, &director);
    let question = b::message(&mut driver, &a1, a.task, 103, engine::MessageForm::Question, b::QUESTION);
    driver.send(protocol::turn(b::CHANNEL, a.task, a.attempt, 1, 0, Some(question), b"read question"));
    driver.settle();
    let up = b::message(&mut driver, &a, director.task, 104, engine::MessageForm::Question, b::UP);
    driver.send(protocol::turn(b::CHANNEL, director.task, director.attempt, 1, 0, Some(up), b"read owner's question"));
    driver.settle();
    // The work's top question reaches the person at its task-holder bound.
    let at = driver.env.now.as_nanos() + driver.env.limits.waits.question.as_nanos();
    driver.fire_at(Duration::from_nanos(at));
    driver.settle();
    let before = inbox(&mut driver);
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].object, documents::InboxObject::Question { message: up });
    assert!(before[0].reply.is_none());
    b::end(&mut driver, &a1, tasks::End::Parked);
    b::end(&mut driver, &a, tasks::End::Parked);
    b::end(&mut driver, &director, tasks::End::Parked);
    let kept = inbox(&mut driver);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].object, before[0].object, "parking and rereading keep the question");
    assert!(kept[0].reply.is_none());
    b::ask_person(
        &mut driver,
        32,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: a.task,
                words: b::ANSWER.into(),
                kind: jig_domain_contract::ops::MessageKind::Answer { question: up },
            },
        ),
    );
    assert_eq!(inbox(&mut driver), []);
    let a = b::latest(&driver, a.task);
    let person_answer = a
        .messages
        .iter()
        .find(|m| m.kind == tasks::MessageKind::Answer { question: up })
        .expect("person's answer reaches A without a chat call")
        .number;
    heard_once(&driver, a.task, person_answer, director.task, &tasks::MessageKind::Answer { question: up }, b::ANSWER);
    driver.send(protocol::turn(b::CHANNEL, a.task, a.attempt, 1, 0, Some(person_answer), b"heard answer"));
    driver.settle();
    let answer = b::message(&mut driver, &a, a1.task, 105, engine::MessageForm::Answer { question }, b::ANSWER);
    let a1 = b::latest(&driver, a1.task);
    assert_eq!(a1.messages.iter().filter(|m| m.number == answer).count(), 1);
    driver.send(protocol::turn(b::CHANNEL, a1.task, a1.attempt, 1, 0, Some(answer), b"heard budget answer"));
    driver.settle();
    let heard = driver
        .transactions
        .iter()
        .position(|writes| {
            writes.iter().any(|write| matches!(write,
        Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Activity(line))))
        if line.task == a1.task && matches!(line.line, tasks::Line::Turn { read: Some(m), .. } if m == answer)
    ))
        })
        .expect("answer committed before delegation");
    let mut investigate = b::delegate(b"Investigate the budget.", 10, 0);
    investigate.llm = Some(b::choice(0, 0));
    let a5 = b::make(&mut driver, &a1, 106, investigate);
    let made = driver
        .transactions
        .iter()
        .position(|writes| {
            writes.iter().any(|write| matches!(write,
        Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(task)))) if task.number == a5.task
    ))
        })
        .expect("investigator saved");
    assert!(made > heard, "delegation follows the read");
    assert_task_llm(&b::document(&mut driver, a5.task), 0, b"medium");
    heard_once(&driver, a.task, question, a1.task, &tasks::MessageKind::Question, b::QUESTION);
    heard_once(&driver, director.task, up, a.task, &tasks::MessageKind::Question, b::UP);
    heard_once(&driver, a1.task, answer, a.task, &tasks::MessageKind::Answer { question }, b::ANSWER);
    b::report(&mut driver, &a5, b::REPORT);
    b::report(&mut driver, &a1, b"Investigation done.");
    b::report(&mut driver, &a, b"Work done.");
    let director = b::latest(&driver, director.task);
    let read = messages_to(&driver, &director).last().expect("report delivered").0;
    driver.send(protocol::turn(b::CHANNEL, director.task, director.attempt, 1, 0, Some(read), b"Done."));
    driver.settle();
    // A work task parks only while something can wake it. Keep a check-in
    // armed until the requester closes the director.
    let at = Wall::from_nanos(driver.env.wall.as_nanos() + Duration::from_secs(30).as_nanos());
    tool_call(
        &mut driver,
        &director,
        107,
        engine::Tool::Subscribe { kind: tasks::SubscriptionKind::Timer { at, period: None } },
    );
    assert!(matches!(driver.answered(107), Some(engine::CallAnswer::Subscribed { .. })));
    b::end(&mut driver, &director, tasks::End::Parked);
    assert_eq!(live(&driver, director.task).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert!(driver.store.rows.values().any(|row| matches!(row,
        Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(row)))
            if (row.task, row.attempt, row.turn) == (director.task, director.attempt, 1) && row.transcript.as_ref() == b"Done."
    )));
    b::ask_person(
        &mut driver,
        33,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Cancel { task: director.task, reason: Box::new([]), grace: None },
        ),
    );
    for (run, requester) in [
        (&director, tasks::Party::Person(1)),
        (&a, tasks::Party::Task(director.task)),
        (&a1, tasks::Party::Task(a.task)),
        (&a5, tasks::Party::Task(a1.task)),
    ] {
        let doc = b::document(&mut driver, run.task);
        assert_eq!(doc.chip.number, run.task);
        assert_eq!(doc.project, 1);
        assert_eq!(doc.requester, requester);
        if run.task == director.task {
            assert!(matches!(doc.result, Some(documents::Ending::Cancelled { .. })));
        } else {
            assert!(matches!(doc.result, Some(documents::Ending::Done(_))));
        }
    }
    let owner = b::document(&mut driver, a.task);
    assert_eq!(owner.goal, Some(a.task));
    assert_eq!(owner.authority.ceiling.deadline, Some(b::A_DEADLINE));
    let subowner = b::document(&mut driver, a1.task);
    assert_eq!(subowner.authority.ceiling.deadline, Some(b::A1_DEADLINE));
    assert_eq!(subowner.authority.depth, 1);
    b::healthy(&driver);
}
