//! B0's recorded question, approval, review and landing on the composed world.
use jig_domain_core::documents::PhaseLine;
use jig_domain_tasks::{self as tasks, TaskResult};
use serde_json::Value;
use skein_fake_forge_domain::Observation;
use skein_fake_llm_domain::api::Query;
use smith_protocol_llm_world::fixture::Dialect;
use temper_engine_service_stock::stock::REVIEW_INSTRUCTIONS;
use temper_recordings::b0::{FORGE, LLM as TAPE, PERSON};
use temper_system_world::composed::{World, provider::Playback, review_rule};

use super::twin::{self, RELAY, calls, chat_text, done, heard_tool, hex, query, replies, repository, told, utf8};

const SEED: u64 = 17;

const CHAT: u64 = 1;
const GOAL: u64 = 2;
const ADVISOR: u64 = 3;
const CARD: u64 = 4;
const CHANGE: u64 = 5;
const PRODUCER: u64 = 6;
const REVIEWER: u64 = 7;
const QUESTION: u64 = 3;
const REPLY_TURN: usize = 6;
const LANDING_TURN: usize = REPLY_TURN + 2;
const CUES: [(u64, &str); 5] = [
    (CHAT, "Work with your person on the code in your own copy."),
    (GOAL, "[This task: 2,"),
    (ADVISOR, "[This task: 3,"),
    (PRODUCER, "Add CSV export to the widget in src/main.rs."),
    (REVIEWER, "Review this change at the named head"),
];

fn words<'a>(person: &'a Value, field: &str) -> &'a str {
    person[field].as_str().expect("B0 person's words")
}

#[test]
fn a_green_light_in_the_inbox_lets_the_change_land() {
    let person: Value = serde_json::from_slice(PERSON).expect("B0 person's script");
    let mut tape: Value = serde_json::from_slice(TAPE).expect("B0 LLM tape");
    twin::ways_tape(&mut tape, QUESTION, REPLY_TURN);
    let bytes = serde_json::to_vec(&tape).expect("ways tape");
    let document = temper_fake::llm::Document::decode(&bytes).expect("B0 LLM document").with_strict(true);
    let playback = Playback::new(&document, Dialect::OpenAi.configuration(), SEED);
    let forge = temper_fake::forge::Document::decode(FORGE).expect("B0 forge document");
    let [widget] = forge.repositories() else { panic!("one widget repository") };
    let repository = repository(widget, temper_fake::forge::checks(widget.ci.as_ref()));
    let mut world =
        World::recorded_walk(SEED, playback, repository, review_rule(), words(&person, "request").as_bytes());
    let seed = world.branch(b"main");
    let starting = world.forge_observations().len();
    let branches = world.branches();
    world.run();
    twin::ask_chat(&mut world, 60, b"What plan did the goal give?");
    let revision = twin::waiting_card(&mut world, CHAT, GOAL, CARD, QUESTION, words(&person, "question"));
    check_waiting(&mut world, &person);
    assert_eq!(world.branch(b"main"), seed, "main stays at the seed until approval");
    assert_eq!(world.branches(), branches);
    assert!(
        world.forge_observations()[starting..].iter().all(|seen| !matches!(
            seen,
            Observation::Moved { .. } | Observation::Opened { kind: skein_fake_forge_domain::api::Kind::Pull, .. }
        )),
        "no push or pull before the answer"
    );
    let checkpoint = world.forge_observations().len();
    world.answer_inbox_card(CARD, revision, words(&person, "answer").as_bytes());
    world.finish_goal();
    world.run();
    // Only nudge while the chat has not yet taken its recorded landing turn.
    for (key, reminder) in [(61, b"Which change landed?".as_slice()), (62, b"Tell me what landed?".as_slice())] {
        if world.observed.queries.iter().any(|(task, _, query)| *task == CHAT && replies(query) == LANDING_TURN) {
            break;
        }
        twin::ask_chat(&mut world, key, reminder);
    }
    check_agents(&world, &person);
    check_landing(&mut world, checkpoint, &person);
    assert_eq!(world.task_overview(CHAT).chip.phase, PhaseLine::Active(tasks::Active::Idle));
    let mut operations = skein_lib::List::with_capacity(1);
    operations
        .push(jig_domain_contract::ops::Op::Cancel {
            task: CHAT,
            reason: b"Close the chat.".as_slice().into(),
            grace: None,
        })
        .expect("one close act");
    let reply = world.notes_act(
        jig_domain_people::PartyIntent {
            scope: jig_domain_contract::requests::ApplicationScope::Project(1),
            ops: operations,
            compound: true,
        },
        [46; 16],
    );
    assert!(matches!(reply, jig_domain_people::Reply::Outcome(jig_domain_people::Outcome::Compound { .. })));
    world.run();
    assert!(world.ended_task(CHAT).is_some(), "the chat close joins its end");
    let inbox = world.inbox_needs();
    assert!(inbox.rows.is_empty() && inbox.next.is_none(), "no waiting entry remains");
}

fn check_waiting(world: &mut World, person: &Value) {
    assert_eq!(world.party.last_task, Some(CHAT));
    assert!(chat_text(world, CHAT).contains("I’ve asked the work to wait for your go-ahead"));
    twin::check_plan(world, CHAT, GOAL, QUESTION, words(person, "question"));
    let _ = done(world, ADVISOR);
    let advisor = query(world, ADVISOR, 7);
    assert!(calls(advisor).iter().all(|(name, _)| matches!(*name, "list" | "read" | "finish")));
    assert!(heard_tool(advisor, "const TABLE"), "the advisor read the widget source");
    assert!(heard_tool(query(world, GOAL, 4), "Message 3 sent"));
    assert!(
        !world.observed.queries.iter().filter(|(task, _, _)| *task == GOAL).any(|(_, _, query)| {
            calls(query).iter().any(|(name, args)| *name == "start" && args["advisor"] != true)
        }),
        "the goal has not asked for a change"
    );
}

fn check_agents(world: &World, person: &Value) {
    // Each wire query carries the cue for its own task, not a later cue inside a quotation.
    for (task, turns) in [(CHAT, LANDING_TURN + 1), (GOAL, 8), (ADVISOR, 8), (PRODUCER, 8), (REVIEWER, 4)] {
        let selected = world
            .observed
            .queries
            .iter()
            .filter(|(owner, _, _)| *owner == task)
            .map(|(_, _, query)| replies(query))
            .collect::<Vec<_>>();
        assert!(selected.iter().copied().eq(0..turns), "task {task}'s recorded turns: {selected:?}");
    }
    for (task, _, query) in &world.observed.queries {
        let system = utf8(&query.system);
        let own = CUES.iter().filter_map(|(task, cue)| system.find(cue).map(|at| (at, task))).min();
        assert_eq!(own.map(|(_, found)| found), Some(task));
    }
    let chat = query(world, CHAT, LANDING_TURN);
    let chat_calls = calls(chat);
    let goals: Vec<_> = chat_calls.iter().filter(|(name, _)| *name == "deliver").collect();
    assert_eq!(goals.len(), 1, "one agreed goal call");
    assert_eq!(goals[0].1["fields"]["way"], "goal");
    assert_eq!(
        world.observed.queries.iter().filter(|(task, _, query)| *task == GOAL && replies(query) == 0).count(),
        1
    );
    let question = chat_calls
        .iter()
        .find(|(name, args)| *name == "message" && args["form"] == "question")
        .expect("chat's question");
    assert_eq!(question.1["target"], GOAL, "the take bound the goal's number as a JSON number");
    twin::check_card_relay(world, CHAT, GOAL, CARD, QUESTION, REPLY_TURN, person);

    let asked = calls(query(world, GOAL, 4));
    let question = asked
        .iter()
        .find(|(name, args)| *name == "message" && args["form"] == "question")
        .expect("goal's plan question");
    assert_eq!(question.1["target"], CHAT, "the requester take bound the chat's number");
    assert_eq!(question.1["words"], words(person, "question"));
    let approved = query(world, GOAL, 5);
    assert!(
        told(approved).lines().any(|line| line == format!("{CHAT} answers question {QUESTION}: {RELAY}")),
        "the goal hears the chat's answer: {}",
        told(approved)
    );
    assert!(calls(approved).iter().all(|(name, args)| *name != "start" || args["advisor"] == true));
    assert!(heard_tool(query(world, GOAL, 6), &format!("Delegated tasks: {CHANGE}")));
    assert_eq!(
        calls(query(world, GOAL, 7)).iter().filter(|(name, args)| *name == "start" && args["advisor"] != true).count(),
        1
    );
}

fn check_landing(world: &mut World, checkpoint: usize, person: &Value) {
    world.assert_review_ci();
    let observations = &world.forge_observations()[checkpoint..];
    let opened: Vec<_> = observations
        .iter()
        .enumerate()
        .filter_map(|(at, seen)| {
            let Observation::Opened {
                kind: skein_fake_forge_domain::api::Kind::Pull,
                number,
                title,
                body,
                branches,
                ..
            } = seen
            else {
                return None;
            };
            Some((at, *number, utf8(title), utf8(body), branches.as_ref().expect("pull branches")))
        })
        .collect();
    let &[(opened_at, pull, title, body, branches)] = opened.as_slice() else { panic!("one pull opened: {opened:?}") };
    let merges: Vec<_> = observations
        .iter()
        .enumerate()
        .filter_map(|(at, seen)| {
            let Observation::Merged { number, head, commit, base, .. } = seen else { return None };
            Some((at, *number, *head, *commit, base.as_ref()))
        })
        .collect();
    let &[(merged_at, merged_pull, merged_head, merge, b"main")] = merges.as_slice() else {
        panic!("one merge to main: {merges:?}")
    };
    assert_eq!((merged_pull, merged_head), (pull, branches.commit), "CI and review designate the merged head");
    let pushed_at = observations
        .iter()
        .position(|seen| {
            matches!(seen,
                Observation::Moved { branch, to, .. } if branch == &branches.head && *to == merged_head
            )
        })
        .expect("the worker pushed the pull's head");
    let green_at = observations
        .iter()
        .position(|seen| {
            matches!(seen,
                Observation::Reported { commit, context, state: skein_fake_forge_domain::api::Check::Passed, .. }
                    if *commit == merged_head && context.as_ref() == temper_fake::forge::CONTEXT
            )
        })
        .expect("the check was green on the merged head");
    assert!(pushed_at < opened_at && opened_at < merged_at, "push, open, land");
    assert!(pushed_at < green_at && green_at < merged_at, "CI sees the push before landing");
    let merge_id = hex(merge);
    check_review(query(world, REVIEWER, 3), pull, title, body, branches);

    let delivered = told(query(world, GOAL, 7));
    let delivered_id = delivered
        .split_once(&format!("Result from task {CHANGE}:"))
        .and_then(|(_, result)| result.split_whitespace().next())
        .expect("goal hears the change's merge id");
    assert_eq!(delivered_id, merge_id);
    let pull_name = format!("Pull request #{pull}");
    let TaskResult::Report { words: report, .. } = done(world, GOAL) else { panic!("goal reports") };
    let report = utf8(report);
    for name in [merge_id.as_str(), pull_name.as_str(), "merged into main"] {
        assert!(report.contains(name), "goal's report must name {name}: {report}");
    }
    let chat = chat_text(world, CHAT);
    let last = chat.lines().next_back().expect("chat's last reply");
    for name in [merge_id.as_str(), pull_name.as_str(), words(person, "last_word")] {
        assert!(last.contains(name), "chat's last reply must name {name}: {last}");
    }
    let (head, tree) = world.branch(b"main");
    assert_eq!(head, merge);
    let source = tree.get(b"src/main.rs".as_slice()).expect("widget source landed");
    assert!(utf8(source).contains(r#"writeln!(writer, "fruit,count")?;"#), "the CSV header landed");
    assert_eq!(source.as_slice(), recorded_write().as_bytes(), "the walk's whole program landed");
    let _ = done(world, PRODUCER);
    let TaskResult::Verdict { code: 1, words: verdict, .. } = done(world, REVIEWER) else {
        panic!("reviewer approved")
    };
    assert!(utf8(verdict).starts_with("Approve."));
}

fn check_review(query: &Query, pull: u64, title: &str, body: &str, branches: &skein_fake_forge_domain::Branches) {
    let brief = utf8(&query.system);
    assert!(brief.contains(REVIEW_INSTRUCTIONS));
    let pull_at = brief.find("## Pull request").expect("review's pull section");
    let branch = utf8(&branches.head);
    let base = utf8(&branches.base);
    let head = hex(branches.commit);
    let subject = format!("Pull request: #{pull}\nBranch: {branch}\nBase: {base}\nHead: {head}\n");
    assert!(brief.find(&subject).expect("named review subject") < pull_at);
    for words in [
        format!("Title: {title}"),
        format!("Body: {body}"),
        "Files and diff:".into(),
        "File: src/main.rs".into(),
        "After:\n".into(),
        "fruit,count".into(),
    ] {
        assert!(brief[pull_at..].contains(&words), "review includes {words}: {brief}");
    }
    let calls = calls(query);
    assert_eq!(calls[0].0, "read_issues");
    assert_eq!(calls[0].1["number"], pull);
    assert!(heard_tool(query, &format!("Pull {pull} head {branch} commit {head}")), "numbered pull read succeeds");
    assert_eq!(calls[1].0, "read_issues");
    assert_eq!(calls[1].1["number"], pull);
    assert_eq!(calls[1].1["commit"], head);
    assert_eq!(calls[2].0, "read_ci");
    assert_eq!(calls[2].1["commit"], head);
    assert!(heard_tool(query, "fn write_csv"), "reviewer read the produced source");
    assert!(!told(query).contains("Error:"), "successful source review: {}", told(query));
}

fn recorded_write() -> String {
    let tape: Value = serde_json::from_slice(TAPE).expect("recorded tape");
    tape["cued"][3]["turns"]
        .as_array()
        .expect("producer turns")
        .iter()
        .flat_map(|turn| turn["lines"].as_array().expect("turn lines"))
        .find(|line| line["call"] == "write" && line["arguments"]["path"] == "src/main.rs")
        .expect("recorded src/main.rs write")["arguments"]["content"]
        .as_str()
        .expect("recorded source")
        .into()
}
