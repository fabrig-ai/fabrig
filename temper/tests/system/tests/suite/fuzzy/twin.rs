//! Shared observations for the recorded ladder walks (temper/docs/design/testing/tiers.md, 1.1).
use jig_domain_tasks::{self as tasks, TaskResult};
use serde_json::Value;
use skein_fake_forge_domain::{
    api::{Checks, Protection, Setup},
    object_bytes,
};
use skein_fake_llm_domain::api::{Part, Query, Role as LlmRole};
use smith_domain_session::llm;
use std::fmt::Write;
use temper_engine_domain_forge::{Adoption, Role};
use temper_engine_service_vocabulary::settings;
use temper_system_world::composed::{WalkRepository, World};

pub(super) const HOST: &str = "twin.test";

pub(super) fn repository(repository: &temper_fake::forge::Repository, checks: Checks) -> WalkRepository {
    let protection = Protection {
        branch: repository.landing.clone(),
        contexts: checks.contexts.clone(),
        approvals: 0,
        dismiss_stale: false,
        queue: false,
        linear: false,
        code_owners: false,
        bypassing_users: Box::default(),
    };
    let host = HOST.as_bytes();
    WalkRepository {
        seed: Setup {
            id: repository.id.expect("recorded repository id"),
            name: [&*repository.owner, b"/", &*repository.name].concat().into_boxed_slice(),
            default: repository.landing.clone(),
            tree: repository.tree.clone().expect("recorded widget seed"),
            labels: Box::default(),
            checks,
            workflows: Box::default(),
            protection: Some(protection),
            hooked: false,
        },
        adoption: Adoption {
            project: 1,
            home: true,
            forge: 1,
            host: host.into(),
            owner: repository.owner.clone(),
            name: repository.name.clone(),
            prefix: b"temper/".as_slice().into(),
            role: Role::Owned,
            landing: repository.landing.clone(),
            ci: true,
            checks: Box::default(),
        },
        binding: settings::Forge {
            log_origins: None,
            mode: temper_engine_domain_forge::Mode::Connected,
            number: 1,
            kind: settings::Kind::Forgejo,
            api: jig_protocol_config::Address::Host { name: host.into(), port: 80 },
            transport: settings::Transport::Plaintext,
            git: [b"http://".as_slice(), host].concat().into_boxed_slice(),
            git_program: None,
            web: None,
            app_read_only: false,
            user: 19,
            identity: 4,
        },
        person: 11,
    }
}

pub(super) fn query(world: &World, task: u64, said: usize) -> &Query {
    let mut queries =
        world.observed.queries.iter().filter(|(owner, _, query)| *owner == task && replies(query) == said);
    let (_, _, query) = queries.next().unwrap_or_else(|| {
        let mut seen = world.observed.queries.iter().filter(|(owner, _, _)| *owner == task);
        let turns = seen.clone().map(|(_, _, query)| replies(query)).collect::<Vec<_>>();
        let last = seen.next_back().map(|(_, _, query)| told(query));
        panic!("task {task} with {said} prior replies; saw {turns:?}; last prompt: {last:?}");
    });
    assert!(queries.next().is_none(), "one request for task {task}'s turn {said}");
    query
}

pub(super) fn replies(query: &Query) -> usize {
    query.messages.iter().filter(|message| message.role == LlmRole::Assistant).count()
}

pub(super) fn calls(query: &Query) -> Vec<(&str, Value)> {
    query
        .messages
        .iter()
        .filter(|message| message.role == LlmRole::Assistant)
        .flat_map(|message| &message.parts)
        .filter_map(|part| {
            let Part::ToolCall { name, arguments, .. } = part else { return None };
            Some((utf8(name), serde_json::from_slice(arguments).expect("observed tool JSON")))
        })
        .collect()
}

pub(super) fn told(query: &Query) -> String {
    query
        .messages
        .iter()
        .filter(|message| message.role == LlmRole::User)
        .flat_map(|message| &message.parts)
        .filter_map(|part| match part {
            Part::Text { text } | Part::ToolOutput { output: text, .. } => Some(utf8(text)),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn heard_tool(query: &Query, words: &str) -> bool {
    query
        .messages
        .iter()
        .flat_map(|message| &message.parts)
        .any(|part| matches!(part, Part::ToolOutput { output, is_error: false, .. } if utf8(output).contains(words)))
}

pub(super) fn chat_text(world: &World, chat: u64) -> String {
    world
        .committed_turns(chat)
        .iter()
        .flat_map(|turn| &turn.messages)
        .filter(|message| message.role == llm::Role::Assistant)
        .flat_map(|message| &message.content)
        .filter_map(|block| block.text().map(utf8))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn done(world: &World, task: u64) -> &TaskResult {
    let row = world.ended_task(task).unwrap_or_else(|| panic!("task {task} ended"));
    let tasks::Phase::Ended(tasks::Ending::Done(result)) = &row.phase else {
        panic!("task {task} succeeded: {:?}", row.phase)
    };
    result
}

pub(super) fn utf8(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).expect("the peer's text is UTF-8")
}

pub(super) fn hex(commit: u64) -> String {
    object_bytes(commit).iter().fold(String::new(), |mut hex, byte| {
        write!(hex, "{byte:02x}").expect("commit hex");
        hex
    })
}

const CARD_TITLE: &str = "Should the CSV export plan go ahead?";
const GO_AHEAD: &str = "Go ahead with the plan";
const WAIT: &str = "Wait for changes to the plan";
const WHY: &str = "You asked to see the plan before any changes.";
pub(super) const RELAY: &str = "Proceed with the plan. Write fruit,count as the CSV header.";

/// Replay the takes with the work entrance, chat card and goal tools.
pub(super) fn ways_tape(tape: &mut serde_json::Value, question: u64, reply_turn: usize) {
    use serde_json::json;
    let rows = tape["cued"].as_array_mut().expect("recording cues");
    let chat = &mut rows[0];
    assert_eq!(chat["cue"], "## Replying");
    chat["cue"] = "Work with your person on the code in your own copy.".into();
    let turns = chat["turns"].as_array_mut().expect("chat turns");
    let first = &mut turns[0]["lines"][0];
    assert_eq!(first["call"], "goal");
    let words = first["arguments"]["words"].as_str().expect("goal brief");
    let body = format!("{words}\nAsks: always");
    *first = json!({"call":"deliver","arguments":{"fields":{"way":"goal","title":"Add CSV export","body":body}}});
    // The person's accept makes goal 2, rather than a delegate tool result naming it.
    let judged = json!({"finish":"tool_calls","lines":[{"call":"decided","arguments":{
        "answers":question,"question":CARD_TITLE,"options":[GO_AHEAD, WAIT],"took":0,"why":WHY,
        "kind":"implementation","paths":["src/main.rs"]
    }}],"tokens":96});
    let lines = turns[2]["lines"].as_array_mut().expect("recorded chat lines");
    if lines.first().is_some_and(|line| line["take"] == "WORK") {
        lines.remove(0);
        lines[0]["arguments"]["target"] = 2.into();
        turns.insert(2, judged);
    } else {
        assert_eq!(lines[0]["call"], "wait");
        turns[2] = judged;
    }
    let landing = turns.pop().expect("chat's landing turn");
    assert_eq!(turns.len(), reply_turn);
    turns.push(json!({"finish":"tool_calls","lines":[{"call":"message","arguments":{
        "target":2,"form":"answer","question":question,"words":RELAY
    }}],"tokens":36}));
    turns.push(json!({"finish":"tool_calls","lines":[{"call":"wait","arguments":{}}],"tokens":13}));
    turns.push(landing);
    let goal = &mut rows[1];
    assert_eq!(goal["cue"], "You are a goal: the work your person asked for");
    goal["cue"] = "[This task: 2,".into();
    for turn in goal["turns"].as_array_mut().expect("goal turns") {
        for line in turn["lines"].as_array_mut().expect("goal lines") {
            match line["call"].as_str() {
                Some("change") => line["call"] = "start".into(),
                Some("goal") if line["arguments"]["advisor"] == true => line["call"] = "start".into(),
                Some("goal") => *line = json!({"call":"read_task","arguments":{"task":2}}),
                _ => (),
            }
        }
    }
    if let Some(at) =
        rows.iter().position(|row| row["cue"].as_str().is_some_and(|cue| cue.starts_with("You are an advisor:")))
    {
        let mut advisor = rows.remove(at);
        advisor["cue"] = "[This task: 3,".into();
        // The advisor's two drafts exceed the report ceiling before it finishes with a shorter report.
        for turn in [5, 6] {
            let draft = &mut advisor["turns"][turn]["lines"][0];
            assert_eq!(draft["call"], "finish");
            let report = draft["arguments"]["text"].as_str().expect("advisor's draft report");
            draft["arguments"]["text"] = report.repeat(4096 / report.len() + 1).into();
        }
        rows.insert(0, advisor);
    }
}

/// Read the goal's original question and find it in the chat's durable activity.
pub(super) fn check_plan(world: &mut World, chat: u64, goal: u64, message: u64, plan: &str) {
    use jig_domain_core::reads::PageRow;
    use jig_domain_tasks as tasks;
    let question = world.task_question(chat, message);
    let from = tasks::Party::Task(goal);
    assert_eq!((question.task.number, question.message, question.from), (chat, message, from));
    assert_eq!(question.words.bytes.as_ref(), plan.as_bytes());

    let mut before = None;
    loop {
        let activity = world.task_activity(chat, before.clone());
        if activity.rows.iter().any(|row| {
            let PageRow::Activity { line, .. } = row else { return false };
            match &line.line {
                tasks::Line::Heard(received) => {
                    (received.number, received.from, received.words.as_ref()) == (message, from, plan.as_bytes())
                }
                tasks::Line::Words { message: number, by, words, .. } => {
                    (*number, *by, words.as_ref()) == (message, from, plan.as_bytes())
                }
                _ => false,
            }
        }) {
            return;
        }
        let next = activity.next.expect("the plan is in the chat activity");
        assert_ne!(before.as_ref(), Some(&next), "the activity read makes progress");
        before = Some(next);
    }
}

/// Read the approval as the owner's one waiting card (temper/docs/design/domain/copies/following.md, 5).
pub(super) fn waiting_card(world: &mut World, chat: u64, goal: u64, card: u64, question: u64, plan: &str) -> u64 {
    use jig_domain_core::{documents, reads::PageRow};
    use jig_domain_tasks as tasks;

    let inbox = world.inbox_needs();
    let chat_turn = &world.observed.queries.iter().rev().find(|(owner, _, _)| *owner == chat).expect("chat turn").2;
    let [PageRow::Inbox(need)] = inbox.rows.as_slice() else {
        panic!("one waiting card: {inbox:?}; chat heard: {}", told(chat_turn));
    };
    assert!(!inbox.cut && inbox.next.is_none());
    assert!(matches!(&need.task, documents::TaskLink::Live(chip) if chip.number == card));
    assert_eq!(need.object, documents::InboxObject::PersonTask);
    assert!(heard_tool(
        chat_turn,
        &format!("Your question waits for your person as task {card}; once they answer, answer question {question}")
    ));
    let task = world.task_overview(card);
    assert_eq!(task.contract, documents::ContractLine::Report { words: 4096 });
    let person = world.party.person.expect("authenticated owner");
    assert_eq!(task.executor, tasks::Executor::Person(tasks::PersonAddress::Person(person)));
    let words =
        format!("{CARD_TITLE}\n\n{WHY}\n\nYour work asks: {plan}\n\nChoice: {GO_AHEAD} (recommended)\nChoice: {WAIT}");
    assert_eq!(task.words.bytes.as_ref(), words.as_bytes());
    let tree = world.task_tree(chat);
    assert_eq!(tree.root.number, chat);
    assert_eq!(tree.root.phase, documents::PhaseLine::Active(tasks::Active::Idle));
    assert_eq!(
        tree.rows.iter().map(|row| (row.chip.number, row.parent)).collect::<Vec<_>>(),
        [(goal, chat), (card, chat)]
    );
    assert!(tree.next.is_none() && tree.folded.is_empty(), "no unshown work");
    task.person_revision.expect("the owner's shown revision")
}

/// The next chat turn hears the card's exact report and answers the goal in the chat's own words.
pub(super) fn check_card_relay(
    world: &World,
    chat: u64,
    goal: u64,
    card: u64,
    question: u64,
    turn: usize,
    person: &serde_json::Value,
) {
    use serde_json::json;
    let answer = person["answer"].as_str().expect("person's answer");
    let plan = person["question"].as_str().expect("the plan");
    let heard = told(query(world, chat, turn));
    let result = format!("Result from task {card}:\n{answer}");
    assert!(
        heard.find(plan).expect("chat hears the plan")
            < heard.find(&result).unwrap_or_else(|| panic!("chat hears its card's report: {heard}"))
    );
    let sent = calls(query(world, chat, turn + 1));
    let answers = sent.iter().filter(|(name, args)| *name == "message" && args["form"] == "answer").collect::<Vec<_>>();
    assert_eq!(answers, [&("message", json!({"target":goal,"form":"answer","question":question,"words":RELAY}))]);
    assert!(!told(query(world, chat, turn + 1)).contains("Refused:"));
}

pub(super) fn ask_chat(world: &mut World, key: u8, words: &[u8]) {
    use jig_fake_parties::{Ask, Task};
    let key_task = temper_engine_domain::Key::Core(jig_domain_core::Key::Tasks(jig_domain_tasks::Key::Live(1)));
    let release = match world.store.rows.get(&key_task) {
        Some(temper_engine_domain::Record::Core(jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::Live(
            row,
        )))) if matches!(row.phase, jig_domain_tasks::Phase::Held { .. }) => Some(row.revisions.hold),
        _ => None,
    };
    world.act(Ask::Say { task: Task::Number(1), words: words.into(), release }, [key; 16]);
    world.run();
}
