use jig_domain_host as host;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_fake_llm_domain::api::{Finish, Line, Script, Turn};
use skein_lib::{ReplyTo, Token};
use smith_agent_world::Job;
use smith_domain_run as run;
use temper_engine_domain as engine;
use temper_engine_domain::Delivery;
use temper_engine_domain::{Key, Record};
use temper_system_world::{composed::call, world};

#[test]
fn a_chat_answers_through_a_smith_run_and_a_committed_root_result() {
    // A judged result belongs to a Finite report task, not a chat that parks on finish.
    let inspect = Turn {
        lines: Box::new([
            Line::Call { name: b"read".as_slice().into(), arguments: br#"{"path":"README.md"}"#.as_slice().into() },
            Line::Call { name: b"list".as_slice().into(), arguments: br#"{"path":"."}"#.as_slice().into() },
        ]),
        finish: Finish::ToolCalls,
        tokens: 40,
    };
    let finish =
        Turn { tokens: 40, ..call(b"finish", br#"{"report":"Answer: 42; checks expect 43.","source":"README.md"}"#) };
    let mut world = world::report(
        b"@report",
        Script { pace: None, cue: b"@report".as_slice().into(), turns: Box::new([inspect, finish]) },
    );
    world.run();
    let run::Answer::Accepted { outcome: run::outcome::Declared::Report(report), .. } = world.agent.answer() else {
        panic!("Smith did not answer with a report: {:?}", world.agent.answer());
    };
    let ended = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(world.assignment.task)));
    let result = world.root.store.rows.get(&ended);
    assert!(
        matches!(result, Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row))))
        if matches!(&row.phase, tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words , .. }))
            if words == &report.text)),
        "the root did not commit Smith's report: {result:?}"
    );
}

#[test]
fn a_chat_parks_and_resumes_from_its_concrete_smith_transcript() {
    let mut world = world::chat(b"@chat", Job::Waiting);
    world.run();
    // smith says its words and waits in one turn.
    assert!(matches!(world.agent.answer(), run::Answer::Parked { turns: 1, .. }), "{:?}", world.agent.answer());
    let prior = world.agent.turns().len();
    world.say_and_resume(b"continue", 42, Job::Waiting);
    assert_eq!(world.assignment.transcript.len(), prior);
    world.run();
    assert!(world.agent.turns().first().expect("resumed turn").sequence > 1);
}

#[test]
fn a_person_stops_a_smith_run_and_releases_the_chat() {
    let mut world = world::chat(b"@waiting", Job::Waiting);
    let task = world.assignment.task;
    let attempt = world.assignment.attempt;
    world.root.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(980)),
                sign_in: world.root.session(),
                key: [80; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Stop { task, reason: Box::from(b"Parking the task".as_slice()) },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    world.root.settle();
    assert!(world.root.delivered.iter().any(|item| matches!(item,
        Delivery::Link { down: host::LinkDown::Cancel { run, attempt: current }, .. }
            if run.raw() == task && current.raw() == attempt)));
    world.agent = world::cancelled_agent_for(&world.assignment, Job::Waiting);
    world.run();
    assert!(matches!(world.agent.answer(), run::Answer::Failed { failure: run::RunFailure::Cancelled, .. }));
    let revision = world.root.task(task).expect("held chat").revisions.hold;
    world.root.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(981)),
                sign_in: world.root.session(),
                key: [81; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Release { task, revision, again: None },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    world.root.settle();
    assert!(world.root.delivered.iter().any(|item| matches!(item,
        Delivery::WebReply { reply: people::Reply::Outcome(people::Outcome::Released { task: released }), .. }
            if *released == task)));
}

#[test]
fn a_smith_host_call_uses_the_roots_committed_answer() {
    let mut world = world::chat(b"@bridge", Job::Reporting);
    world.agent = world::scripted_agent_for(
        &world.assignment,
        Script {
            pace: None,
            cue: b"@bridge".as_slice().into(),
            turns: Box::new([
                Turn {
                    lines: Box::new([Line::Call {
                        name: b"message".as_slice().into(),
                        arguments: br#"{"target":1,"form":"words","words":"check the plan"}"#.as_slice().into(),
                    }]),
                    finish: Finish::ToolCalls,
                    tokens: 20,
                },
                Turn {
                    lines: Box::new([Line::Call {
                        name: b"finish".as_slice().into(),
                        arguments: br#"{"report":"The call was answered."}"#.as_slice().into(),
                    }]),
                    finish: Finish::ToolCalls,
                    tokens: 20,
                },
            ]),
        },
    );
    world.run();
    assert_eq!(world.agent.host_submissions().len(), 1);
    assert_eq!(world.root.protocol.answers.len(), 1, "the root rendered one committed call answer");
    assert_eq!(world.agent.host_terminals().len(), 1);
}
