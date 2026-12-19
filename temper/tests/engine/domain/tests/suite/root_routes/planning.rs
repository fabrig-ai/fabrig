//! Owner plans and sub-owners.
use super::*;

fn finish(driver: &mut Driver, run: &engine::Assignment, words: &[u8]) {
    driver.answer(
        Token::new(7),
        run.task,
        run.attempt,
        0,
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: words.into() },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    driver.settle();
}

#[test]
fn an_answer_starts_a_fresh_owner_that_recalls_its_plan_with_ordered_successful_attempts() {
    const PLAN: &[u8] = b"M1: build; M2: check; ask for B's files";
    let (mut configs, mut bounds) = batch_settings(2, 1, 500, false, false, false);
    owner_way_settings(&mut configs, &mut bounds);
    bounds.waits.question = Duration::from_secs(1);
    for config in &mut configs {
        config.core.defaults.charters[0].policy.resume = false;
        config.core.defaults.rules.ceiling.notes = authority::Scopes(7);
        let policy = &mut config.core.seed_projects[0].policy.policy;
        policy.ceiling.notes = authority::Scopes(7);
        policy.roles[0].authority.notes = authority::Scopes(7);
    }
    let mut driver = Driver::configured(Store::new(), configs, &bounds);
    driver.send(hello_with(Token::new(7), 2, Duration::from_secs(1), Box::new([])));
    driver.settle();
    driver.sign_in();
    driver.settle();
    let director = direct_work(&mut driver, 12, b"owners");
    let director = assigned_task(&driver, director);
    let mut a = report_delegate(b"A", Box::new([]));
    a.authority.notes = tasks::Scopes(7);
    a.authority.budget.spend = 30;
    let a = driver.recipe_member(director.task, b"report", a);
    let a = call_batch(&mut driver, &director, 950, Box::new([a]))[0];
    let first = assigned_task(&driver, a);
    tool_call(
        &mut driver,
        &first,
        951,
        new_note(b"mission plan", PLAN, notes::Author::Task { task: a, attempt: first.attempt }),
    );
    let note = written_note_name(&driver, 951);
    tool_call(
        &mut driver,
        &first,
        952,
        engine::Tool::Message { target: director.task, form: engine::MessageForm::Question, words: PLAN.into() },
    );
    let Some(engine::CallAnswer::Sent { message: question, deferred: false, .. }) = driver.answered(952).cloned()
    else {
        panic!("question sent")
    };
    driver.send(protocol::turn(Token::new(7), a, first.attempt, 1, 0, None, b"old planning turn"));
    driver.settle();
    driver.answer(Token::new(7), a, first.attempt, 0, tasks::End::Parked, engine::Parts::none());
    driver.settle();
    assert_eq!(live(&driver, a).phase, tasks::Phase::Active(tasks::Active::Idle));
    let before = attempts(&driver, a);
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].end, Some(tasks::EndKind::Parked));
    driver.send(protocol::turn(Token::new(7), director.task, director.attempt, 1, 0, Some(question), b"Question read"));
    driver.settle();
    let due = driver.env.now.as_nanos() + bounds.waits.question.as_nanos();
    driver.fire_at(Duration::from_nanos(due));
    driver.settle();
    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Message {
                    task: a,
                    words: b"green light".as_slice().into(),
                    kind: jig_domain_contract::ops::MessageKind::Answer { question },
                },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(953)),
                    sign_in: driver.session(),
                    key: [95; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    let fresh = driver.last_assignment();
    assert_eq!(fresh.task, a);
    assert!(
        fresh.attempt > first.attempt,
        "answer delivery: {:?}",
        driver.delivered.iter().rev().take(6).collect::<Vec<_>>()
    );
    assert!(!fresh.run.policy.resume);
    assert!(fresh.transcript.is_empty());
    assert_eq!(fresh.messages.iter().filter(|word| word.kind == tasks::MessageKind::Answer { question }).count(), 1);
    tool_call(&mut driver, &fresh, 954, engine::Tool::Recall { by: notes::Recall::Name { name: note }, page: 0 });
    assert!(matches!(driver.answered(954), Some(engine::CallAnswer::NoteRecalled { entries, more: false })
        if entries.len() == 1 && entries[0].body.as_ref() == PLAN && entries[0].revision == 1));
    finish(&mut driver, &fresh, b"plan recalled");
    let after = attempts(&driver, a);
    assert_eq!(after.len(), 2);
    assert_eq!(&after[..1], before);
    assert_eq!(after[1].end, Some(tasks::EndKind::Finished));
    assert!(after.windows(2).all(|pair| pair[0].attempt < pair[1].attempt
        && pair[0].ended.zip(pair[1].claimed).is_some_and(|(ended, claimed)| ended <= claimed)));
}

fn attempts(driver: &Driver, task: u64) -> Vec<tasks::AttemptRow> {
    driver
        .store
        .rows
        .values()
        .filter_map(|row| match row {
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Attempt(row))) if row.task == task => {
                Some(row.clone())
            }
            _ => None,
        })
        .collect()
}
