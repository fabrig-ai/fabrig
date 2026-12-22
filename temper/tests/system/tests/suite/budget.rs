//! Budget routing and advisory work in the queries supplied to Smith.
use jig_domain_core_vocabulary::documents::task_tree::{TaskLlm, TaskLlmGroup, TaskModel};
use jig_domain_tasks as tasks;
use serde_json::json;
use skein_fake_llm_domain::api::{Part, Query, Script, Turn};
use smith_agent_world::World as Agent;
use temper_engine_domain as engine;
use temper_engine_domain_world::{budget as b, direct::Driver, observed_run::ObservedRun};
use temper_system_world::{composed::call, world};

fn fixture() -> (Driver, engine::Assignment) {
    b::configured([world::config(965), world::config(965)], true)
}

fn tool(name: &[u8], args: &serde_json::Value) -> Turn {
    call(name, &serde_json::to_vec(args).expect("tool JSON"))
}

fn waiting(mut turns: Vec<Turn>) -> Script {
    turns.push(call(b"wait", b"{}"));
    Script { pace: None, cue: Box::default(), turns: turns.into() }
}

fn finish() -> Script {
    Script { pace: None, cue: Box::default(), turns: Box::new([tool(b"finish", &json!({"report":"Done."}))]) }
}

fn run(root: &mut Driver, assignment: &engine::Assignment, script: Script) -> Agent {
    let run = root
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| match delivery {
            engine::Delivery::Assigned { assignment: found, fitted, .. }
                if (found.task, found.attempt) == (assignment.task, assignment.attempt) =>
            {
                Some(ObservedRun::from_delivery(found, fitted))
            }
            _ => None,
        })
        .expect("the matching delivered run");
    let mut agent = world::scripted_waiting_agent_for(&run, None, script);
    world::run_assignment(root, assignment, &mut agent);
    assert!(
        matches!(agent.answer(), smith_domain_run::Answer::Parked { .. } | smith_domain_run::Answer::Accepted { .. }),
        "{:?}",
        agent.answer()
    );
    agent
}

fn occurrences(query: &Query, words: &[u8]) -> usize {
    let count = |text: &[u8]| super::text::occurrences(text, words);
    count(&query.system)
        + query
            .messages
            .iter()
            .flat_map(|message| &message.parts)
            .map(|part| match part {
                Part::Text { text } => count(text),
                Part::ToolCall { .. } | Part::ToolOutput { .. } | Part::Opaque { .. } => 0,
            })
            .sum::<usize>()
}

fn each_query(agent: &Agent, words: &[u8], count: usize) {
    assert_ne!(agent.prompts(), []);
    for query in agent.prompts() {
        assert_eq!(occurrences(query, words), count, "{}", String::from_utf8_lossy(words));
    }
}

#[test]
fn budget_questions_and_answers_reach_each_owners_queries_once() {
    let (mut root, director) = fixture();
    let [a, a1] = b::owners(&mut root, &director);
    b::end(&mut root, &director, tasks::End::Parked);
    b::end(&mut root, &a, tasks::End::Parked);
    let question = b::message(&mut root, &a1, a.task, 112, engine::MessageForm::Question, b::QUESTION);
    b::end(&mut root, &a1, tasks::End::Parked);
    let a = b::latest(&root, a.task);
    let agent = run(
        &mut root,
        &a,
        waiting(vec![tool(
            b"message",
            &json!({
                "target":director.task,"form":"question","words":String::from_utf8_lossy(b::UP)
            }),
        )]),
    );
    each_query(&agent, b::QUESTION, 1);
    let director = b::latest(&root, director.task);
    let up = root.task(a.task).expect("owner").questions[0].number;
    let agent = run(&mut root, &director, waiting(Vec::new()));
    each_query(&agent, b::UP, 1);
    b::ask_person(
        &mut root,
        32,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: director.task,
                words: b::ANSWER.into(),
                kind: jig_domain_contract::ops::MessageKind::Words,
            },
        ),
    );
    let director = b::latest(&root, director.task);
    b::message(&mut root, &director, a.task, 114, engine::MessageForm::Answer { question: up }, b::ANSWER);
    b::end(&mut root, &director, tasks::End::Parked);
    let a = b::latest(&root, a.task);
    let agent = run(
        &mut root,
        &a,
        waiting(vec![tool(
            b"message",
            &json!({
                "target":a1.task,"form":"answer","question":question,"words":String::from_utf8_lossy(b::ANSWER)
            }),
        )]),
    );
    each_query(&agent, b::ANSWER, 1);
    let a1 = b::latest(&root, a1.task);
    let agent = run(&mut root, &a1, finish());
    each_query(&agent, b::ANSWER, 1);
    let a = b::latest(&root, a.task);
    let agent = run(&mut root, &a, finish());
    // The owner keeps the answer until it records it.
    each_query(&agent, b::ANSWER, 1);
    let director = b::latest(&root, director.task);
    let agent = run(&mut root, &director, finish());
    each_query(&agent, b::ANSWER, 1);
    assert!(matches!(agent.answer(), smith_domain_run::Answer::Accepted { .. }));
    b::healthy(&root);
}

#[test]
fn the_next_investigation_runs_with_its_amended_effort() {
    let (mut root, owner) = fixture();
    let mut member = b::delegate(b"Investigate the budget.", 10, 0);
    member.llm = Some(b::choice(0, 0));
    let first = b::make(&mut root, &owner, 101, member);
    b::end(&mut root, &owner, tasks::End::Parked);
    let agent = run(
        &mut root,
        &first,
        waiting(vec![tool(
            b"message",
            &json!({
                "target":owner.task,"form":"question","words":String::from_utf8_lossy(b::FINDING)
            }),
        )]),
    );
    assert_eq!(first.run.policy.model.effort.as_deref(), Some(b"medium".as_slice()));
    assert_eq!(agent.turns()[0].effort.as_deref(), Some(b"medium".as_slice()));
    assert!(agent.prompts().iter().all(|query| query.model.as_ref() == b"fake-1"));
    let owner = b::latest(&root, owner.task);
    let question = root.task(first.task).expect("investigation").questions[0].number;
    let agent = run(
        &mut root,
        &owner,
        waiting(vec![
            tool(
                b"amend",
                &json!({
                    "target":first.task,"revision":0,"amendment":{
                        "llm":{"main":{"model":0,"effort":1}},"reason":String::from_utf8_lossy(b::REASON)
                    }
                }),
            ),
            // Its unanswered question keeps the investigation parked even after the amendment.
            tool(b"message", &json!({"target":first.task,"form":"answer","question":question,"words":"Try again."})),
        ]),
    );
    each_query(&agent, b::FINDING, 1);
    let next = b::latest(&root, first.task);
    assert!(next.attempt > first.attempt);
    let agent = run(&mut root, &next, finish());
    assert_eq!(next.run.policy.model.effort.as_deref(), Some(b"high".as_slice()));
    assert_eq!(agent.turns()[0].effort.as_deref(), Some(b"high".as_slice()));
    assert_eq!(agent.prompts().len(), 1);
    assert_eq!(agent.prompts()[0].model.as_ref(), b"fake-1");
    each_query(&agent, b::REASON, 1);
    let owner = b::latest(&root, owner.task);
    run(&mut root, &owner, finish());
    b::healthy(&root);
}

#[test]
fn one_advisor_reads_the_report_and_returns_its_cause_once() {
    let (mut root, owner) = fixture();
    let investigator = b::make(&mut root, &owner, 101, b::delegate(b"Investigate.", 10, 0));
    b::end(&mut root, &owner, tasks::End::Parked);
    b::report(&mut root, &investigator, b::REPORT);
    let owner = b::latest(&root, owner.task);
    let mut member = b::delegate(b::REPORT, 10, 0);
    member.llm = Some(b::choice(1, 0));
    let advisor = b::make(&mut root, &owner, 103, member);
    let agent = run(&mut root, &owner, waiting(Vec::new()));
    each_query(&agent, b::REPORT, 1);
    assert_ne!(advisor.task, investigator.task);
    assert_eq!(advisor.run.policy.model.name.as_ref(), b"owner");
    let agent = run(
        &mut root,
        &advisor,
        Script {
            pace: None,
            cue: b::REPORT.into(),
            turns: Box::new([tool(b"finish", &json!({"report":String::from_utf8_lossy(b::ADVICE)}))]),
        },
    );
    assert_eq!(agent.prompts().len(), 1);
    assert_eq!(agent.turns().len(), 1);
    assert_eq!(agent.prompts()[0].model.as_ref(), b"owner");
    each_query(&agent, b::REPORT, 1);
    let document = b::document(&mut root, advisor.task);
    assert_eq!(
        document.llm,
        Some(TaskLlm {
            account: None,
            first: TaskLlmGroup {
                main: TaskModel { model: 1, effort: skein_lib::Name::from_checked(b"medium"), speed: None },
                subagents: Box::new([]),
                charter_main: false,
                charter_subagents: false,
            },
            later: None,
        })
    );
    assert_eq!(document.requester, tasks::Party::Task(owner.task));
    assert!(matches!(document.result, Some(jig_domain_core::documents::Ending::Done(
        jig_domain_core::documents::ResultValue::Report(ref text)
    )) if text.bytes.as_ref() == b::ADVICE));
    let owner = b::latest(&root, owner.task);
    let agent = run(&mut root, &owner, waiting(Vec::new()));
    each_query(&agent, b::ADVICE, 1);
    each_query(&agent, b::REPORT, 0);
    root.say(owner.task, 33);
    root.settle();
    let owner = b::latest(&root, owner.task);
    let agent = run(&mut root, &owner, finish());
    each_query(&agent, b::ADVICE, 0);
    b::healthy(&root);
}
