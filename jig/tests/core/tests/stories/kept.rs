//! Kept-task stories at the core's public entrances (domain/engine/world.md, section 1;
//! domain/tasks/lifecycle-endings.md, section 1). Assertions observe durable rows and party deliveries.
use super::*;
use jig_core_world::world::Setup;
use jig_domain_contract::ops;
use jig_domain_link::{Form, Hello, Hosting, Phase, Scheme};
use jig_test_profile::fixtures::unchanged;

fn amend_dependency(world: &mut World, parent: (u64, u64), target: u64, dependency: u64) {
    let mut amendment = unchanged(b"wait for prerequisite");
    amendment.dependencies = Some(Box::new([dependency]));
    world.send(world.run_act(
        core::CallKey { task: parent.0, attempt: parent.1, completion: 10, position: 0 },
        ReplyTo::new(Token::new(9100)),
        ops::Op::Amend {
            task: target,
            revision: live_row(world, target).revisions.spec,
            change: ops::Amending::Tasks { amendment: Box::new(amendment), keep_parameters: false },
        },
        None,
    ));
    assert_eq!(live_row(world, target).waiting_on.as_ref(), [dependency]);
}

fn ended(world: &World, task: u64, words: &[u8]) {
    let row = world.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(task))));
    assert!(matches!(row, Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(row))))
        if row.phase == tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { raised: Box::new([]), words: words.into() }))));
}

#[test]
fn a_persons_answer_is_refused_while_kept_and_taken_after_met() {
    let (configuration, limits) = person_world_fixture(880);
    let mut world = World::new(Setup { seed: 880, configuration: Some(configuration), limits, ..Setup::default() });
    let parent = world.assignments[0];
    let tasks::Party::Person(person) = live_row(&world, parent.0).requester else { panic!("person requester") };
    let choice = member(&world, tasks::Executor::Person(tasks::PersonAddress::Person(person)), b"answer");
    let choice = delegate(&mut world, parent, 1, choice);
    let dependency = member(&world, tasks::Executor::Agent { charter: 1 }, b"prerequisite");
    let dependency = delegate(&mut world, parent, 2, dependency);
    amend_dependency(&mut world, parent, choice, dependency);
    let before = live_row(&world, choice).clone();
    let answer = |revision| {
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::AnswerPerson {
                task: choice,
                revision,
                result: people::PersonResult::Report { words: b"answered".as_slice().into() },
            },
        )
    };
    ask(&mut world, 210, answer(before.revisions.person));
    jig_core_world::fixtures::refusal(&world, people::Refusal::Kept { pending: Box::new([dependency]) });
    assert_eq!(live_row(&world, choice), &before);
    let run = running(&world, dependency);
    finish(&mut world, run, b"prerequisite done");
    assert!(live_row(&world, choice).waiting_on.is_empty());
    assert!(
        live_row(&world, choice)
            .inbox
            .iter()
            .any(|word| word.kind == tasks::MessageKind::Met { dependency, removed: false })
    );
    let revision = live_row(&world, choice).revisions.person;
    ask(&mut world, 211, answer(revision));
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::PersonAnswered { task: choice }))
    );
    ended(&world, choice, b"answered");
    world.close();
}

#[test]
fn a_dependency_reorders_write_hold_grants_and_both_waiters_end_in_that_order() {
    let mut world = plan_world(881);
    configure_resources(&mut world);
    let parent = world.assignments[0];
    let mut children = Vec::new();
    for completion in 1..=3 {
        let child = resource_member(&world, 1, b"exclusive work");
        children.push(delegate(&mut world, parent, completion, child));
    }
    let [holder, first, second] = children.as_slice() else { panic!("holder and two waiters") };
    assert!(live_row(&world, *holder).holds_taken);
    for waiter in [first, second] {
        assert_eq!(live_row(&world, *waiter).phase, tasks::Phase::Waiting);
        assert!(!live_row(&world, *waiter).holds_taken);
    }
    amend_dependency(&mut world, parent, *first, *second);
    let start = world.commits.len();
    for task in [holder, second, first] {
        assert!(live_row(&world, *task).holds_taken);
        let run = running(&world, *task);
        finish(&mut world, run, b"exclusive done");
        ended(&world, *task, b"exclusive done");
    }
    let mut grants = Vec::new();
    let mut ends = Vec::new();
    for commit in &world.commits[start..] {
        for write in commit {
            if let root::Write::Save(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))) = write
                && [*first, *second].contains(&row.number)
                && row.holds_taken
                && !grants.contains(&row.number)
            {
                grants.push(row.number);
            }
            if let root::Write::Save(root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(row)))) = write
                && [*first, *second].contains(&row.number)
            {
                ends.push(row.number);
            }
        }
    }
    assert_eq!(grants, [*second, *first]);
    assert_eq!(ends, [*second, *first]);
    world.close();
}

fn kept_pair(seed: u64) -> (World, u64, u64, (u64, u64)) {
    let mut world = plan_world(seed);
    let parent = world.assignments[0];
    let child = member(&world, tasks::Executor::Agent { charter: 1 }, b"kept report");
    let kept = delegate(&mut world, parent, 1, child);
    let dependency = member(&world, tasks::Executor::Agent { charter: 1 }, b"prerequisite");
    let dependency = delegate(&mut world, parent, 2, dependency);
    let run = running(&world, kept);
    amend_dependency(&mut world, parent, kept, dependency);
    (world, kept, dependency, run)
}

#[test]
fn a_party_reads_the_kept_agents_activity_naming_its_pending_dependency() {
    let (mut world, kept, dependency, run) = kept_pair(882);
    finish(&mut world, run, b"saved report");
    world.reads = Some(jig_core_world::reads::Parties::new(world.store.applied));
    jig_core_world::reads::ask(&mut world, 1, core::reads::Read::Activity { task: kept, before: None });
    let core::reads::Answer::Page(page) = jig_core_world::reads::latest(&world) else { panic!("activity page") };
    assert!(page.rows.iter().any(|row| matches!(row,
        core::reads::PageRow::Activity { line, .. }
            if line.task == kept && line.line == tasks::Line::Kept { attempt: run.1, pending: Box::new([dependency]), question: None })));
    world.close();
}

#[test]
fn a_kept_delegate_restarts_then_wakes_and_finishes_after_its_dependency_is_done() {
    let (mut world, kept, dependency, run) = kept_pair(883);
    finish(&mut world, run, b"saved report");
    let dependency_run = running(&world, dependency);
    let parent = world.assignments[0];
    let assignments = world.assignments.iter().filter(|(task, _)| *task == kept).count();
    let (configuration, limits) = jig_core_world::faults::plan_fixture(883);
    world.restart_with(configuration);
    // The surviving worker reconnects with its two live runs. Credentials are
    // lent anew after a cold restart, as in the core world's restart stories.
    world.send(root::Event::Engine(jig_domain_core::Event::Host(
        jig_domain_core::engine::host::Channel(Token::new(7)),
        jig_domain_core::engine::host::In::Hello {
            worker: 0,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                bounds: jig_test_profile::fixtures::bounds(),
                stop_bound: skein_lib::Duration::from_millis(100),
                slots: limits.engine.fleet.slots,
                workstreams: Box::new([]),
                hosting: [parent, dependency_run]
                    .map(|(task, attempt)| Hosting {
                        run: Token::new(task),
                        attempt: Token::new(attempt),
                        phase: Phase::Active,
                    })
                    .into(),
            },
        },
    )));
    world.send(root::Event::Engine(core::Event::Account(jig_domain_accounts::Event::Component(
        jig_domain_accounts::FromComponent::Granted {
            form: Form::Credential(Scheme::Bearer),
            account: 1,
            generation: 1,
            valid: skein_lib::Duration::from_secs(60),
        },
    ))));
    assert_eq!(live_row(&world, kept).waiting_on.as_ref(), [dependency]);
    assert_eq!(live_row(&world, kept).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(world.assignments.iter().filter(|(task, _)| *task == kept).count(), assignments);
    let dependency_run = running(&world, dependency);
    finish(&mut world, dependency_run, b"prerequisite done");
    let resumed = running(&world, kept);
    assert_ne!(resumed, run);
    assert!(live_row(&world, kept).waiting_on.is_empty());
    assert!(
        live_row(&world, kept)
            .inbox
            .iter()
            .any(|word| word.kind == tasks::MessageKind::Met { dependency, removed: false })
    );
    finish(&mut world, resumed, b"resumed report");
    ended(&world, kept, b"resumed report");
    world.close();
}

#[test]
fn an_idle_kept_agents_inbox_waits_without_waking_then_delivers_after_met() {
    let mut world = plan_world(884);
    let parent = world.assignments[0];
    let child = member(&world, tasks::Executor::Agent { charter: 1 }, b"idle report");
    let kept = delegate(&mut world, parent, 1, child);
    let run = running(&world, kept);
    world.await_timer(kept);
    world.send(root::Event::Answer {
        read: None,
        refused: Box::new([]),
        channel: Token::new(7),
        task: run.0,
        attempt: run.1,
        cumulative: 0,
        end: tasks::End::Parked,
    });
    let child = member(&world, tasks::Executor::Agent { charter: 1 }, b"prerequisite");
    let dependency = delegate(&mut world, parent, 2, child);
    amend_dependency(&mut world, parent, kept, dependency);
    let assigned = world.assignments.len();
    let delivered = world.inbound.len();
    ask(
        &mut world,
        212,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: kept,
                words: b"waiting words".as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Words,
            },
        ),
    );
    let message = live_row(&world, kept)
        .inbox
        .iter()
        .find(|word| word.words.as_ref() == b"waiting words")
        .expect("message waits in durable inbox")
        .clone();
    world.advance(skein_lib::Duration::from_millis(1));
    assert_eq!(live_row(&world, kept).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(world.assignments.len(), assigned);
    assert!(!world.inbound[delivered..].iter().any(|word| word.number == message.number));
    let dependency_run = running(&world, dependency);
    finish(&mut world, dependency_run, b"prerequisite done");
    assert!(live_row(&world, kept).waiting_on.is_empty());
    assert_eq!(world.assignments.len(), assigned + 1);
    let assignment = world.assigned.as_ref().expect("kept task resumes");
    assert_eq!(assignment.task, kept);
    assert_eq!(assignment.messages.iter().filter(|word| word.number == message.number).count(), 1);
    assert!(assignment.messages.iter().any(|word| word.kind == tasks::MessageKind::Met { dependency, removed: false }));
    world.close();
}

#[test]
fn a_requester_question_parks_the_run_then_its_answer_resumes_it() {
    requester_question_parks_and_resumes(
        885,
        tasks::TaskResult::Report { raised: Box::new([]), words: b"waiting report".as_slice().into() },
    );
}

#[test]
fn a_failure_finished_under_its_question_parks_and_the_answer_resumes_it() {
    requester_question_parks_and_resumes(
        886,
        tasks::TaskResult::Failure { reason: b"cannot proceed".as_slice().into() },
    );
}

fn ask_requester(world: &mut World, run: (u64, u64), parent: u64) -> u64 {
    world.send(world.run_act(
        core::CallKey { task: run.0, attempt: run.1, completion: 1, position: 0 },
        ReplyTo::new(Token::new(9201)),
        ops::Op::Message { task: parent, kind: tasks::MessageKind::Question, words: b"proceed?".as_slice().into() },
        None,
    ));
    live_row(world, run.0)
        .questions
        .first()
        .unwrap_or_else(|| panic!("question not admitted: {:?}", world.answers.last()))
        .number
}

#[test]
fn waits_for_an_open_question_and_pending_dependency_survive_restart() {
    let seed = 887;
    let (configuration, mut limits) = jig_core_world::faults::plan_fixture(seed);
    // Two result reservations and a question must fit in the requester's inbox together.
    limits.engine.tasks.inbox_messages = 10;
    limits.engine.tasks.inbox_bytes = 1024;
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
    let parent = world.assignments[0];
    let kept = member(&world, tasks::Executor::Agent { charter: 1 }, b"kept report");
    let kept = delegate(&mut world, parent, 1, kept);
    let dependency = member(&world, tasks::Executor::Agent { charter: 1 }, b"prerequisite");
    let dependency = delegate(&mut world, parent, 2, dependency);
    let run = running(&world, kept);
    world.advance(skein_lib::Duration::from_millis(1));
    let question = ask_requester(&mut world, run, parent.0);
    world.advance(skein_lib::Duration::from_millis(1));
    amend_dependency(&mut world, parent, kept, dependency);
    finish(&mut world, run, b"kept by the question and dependency");
    let before = task_waits(&mut world, kept);
    assert_eq!(before.0[0].object, core::WaitObject::Question { number: question, answerer: parent.0 });
    assert_eq!(before.0[1].object, core::WaitObject::Task(dependency));
    assert_eq!(before.0[1].kind, core::WaitKind::Dependency);
    let (configuration, _) = jig_core_world::faults::plan_fixture(seed);
    world.restart_with(configuration);
    assert_eq!(task_waits(&mut world, kept), before);
    world.close();
}

fn task_waits(world: &mut World, task: u64) -> (Vec<core::Wait>, u32) {
    world.reads = Some(jig_core_world::reads::Parties::new(world.store.applied));
    jig_core_world::reads::ask(world, 1, core::reads::Read::Task { task });
    let core::reads::Answer::Document(document) = jig_core_world::reads::latest(world) else { panic!("task document") };
    let core::documents::Document::Task(task) = &**document else { panic!("task document") };
    (task.waits.as_slice().to_vec(), task.wait_count)
}

fn requester_question_parks_and_resumes(seed: u64, result: tasks::TaskResult) {
    let mut world = plan_world(seed);
    let parent = world.assignments[0];
    let child = member(&world, tasks::Executor::Agent { charter: 1 }, b"question report");
    let child = delegate(&mut world, parent, 1, child);
    let run = running(&world, child);
    let question = ask_requester(&mut world, run, parent.0);
    let assignments = world.assignments.len();
    world.send(root::Event::Answer {
        read: None,
        refused: Box::new([]),
        channel: Token::new(7),
        task: run.0,
        attempt: run.1,
        cumulative: 0,
        end: tasks::End::Finished { result, cancel_delegates: false },
    });
    assert_eq!(live_row(&world, child).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(live_row(&world, child).tries(), tasks::Tries::NONE);
    assert_eq!(world.assignments.len(), assignments);
    world.reads = Some(jig_core_world::reads::Parties::new(world.store.applied));
    jig_core_world::reads::ask(&mut world, 1, core::reads::Read::Activity { task: child, before: None });
    let core::reads::Answer::Page(page) = jig_core_world::reads::latest(&world) else { panic!("activity page") };
    assert!(page.rows.iter().any(|row| matches!(row,
    core::reads::PageRow::Activity { line, .. } if line.task == child && matches!(
        &line.line, tasks::Line::Kept { pending, question: Some(named), .. }
            if pending.is_empty() && *named == question
    ))));
    world.send(world.run_act(
        core::CallKey { task: parent.0, attempt: parent.1, completion: 2, position: 0 },
        ReplyTo::new(Token::new(9202)),
        ops::Op::Message {
            task: child,
            kind: tasks::MessageKind::Answer { question },
            words: b"yes".as_slice().into(),
        },
        None,
    ));
    let resumed = running(&world, child);
    assert_ne!(resumed, run);
    assert!(live_row(&world, child).questions.is_empty());
    assert!(
        live_row(&world, child)
            .inbox
            .iter()
            .any(|word| word.kind == tasks::MessageKind::Answer { question }
                && word.from == tasks::Party::Task(parent.0))
    );
    finish(&mut world, resumed, b"resumed question report");
    ended(&world, child, b"resumed question report");
    world.close();
}
