//! Exercising the checked screenplay, not a second version of its fake documents.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    clippy::disallowed_types,
    reason = "ordinary test notation and owned JSON assertions"
)]
#![expect(clippy::default_numeric_fallback, reason = "tool input JSON numbers are not Rust arithmetic units")]
use super::{Screenplay, WHITEBOARD, expand, load};
use crate::{forge, llm};
use serde_json::{Value, json};
use skein_fake_forge_domain::{self as fake, api as f};
use skein_fake_llm_domain::{self as model, api as m};
use skein_fake_peers::forge::Forge;
use skein_lib::{Duration, Env, Queue, ReplyTo, Time, Token, Wall};
use temper_engine_domain_forge_vocabulary::playground_story::{Act, TourPoint as P, TourWhen as W};

const REPO: &[u8] = b"playground/whiteboard";
const MAIN: &[u8] = b"main";
const CONFIG: &[u8] = br#"{"listen":{"socket":"127.0.0.1:0"},"key":"/whiteboard/model-key","tls":null,"models":[{"name":"demo","window":1048576,"output":8192}],"cued":[],"asked":[],"otherwise":[],"pace":{"reply_ms":1200}}"#;

fn document(story: &Screenplay) -> llm::Document {
    llm::Document::decode_with_scripts(CONFIG, Some(story.scripts())).expect("browser document").with_strict(true)
}

fn seeded(story: &Screenplay) -> Forge {
    let listen = "[::1]:8765".parse().expect("loopback");
    let doc = story.forge(listen, b"/whiteboard/admin-token").expect("forge document");
    assert_eq!(doc.listen(), listen);
    doc.seed(13).0
}

#[test]
fn whiteboard_receipts_and_tour_transitions_are_bound_in_order() {
    let play = load().expect("embedded and forge admission");
    let story = play.story();
    assert_eq!(story.project.as_ref(), b"whiteboard");
    assert_eq!(story.repository(), (b"playground".as_slice(), b"whiteboard".as_slice(), MAIN));
    let roster: Vec<_> = story
        .prelude
        .iter()
        .map(|act| match act {
            Act::Chat { name, ask_temper, .. } => (&**name, if *ask_temper { b"ask".as_slice() } else { b"chat" }),
            Act::Work { name, way, .. } | Act::Accept { name, way, .. } => (&**name, &**way),
            Act::Triager { name, .. } => (&**name, b"triager".as_slice()),
            Act::Await { .. } => (b"await".as_slice(), b"".as_slice()),
        })
        .collect();
    assert_eq!(
        roster,
        [
            (b"slow-board-chat".as_slice(), b"ask".as_slice()),
            (b"svg", b"goal"),
            (b"viewers", b"change"),
            (b"undo", b"goal"),
            (b"dependencies-chat", b"chat"),
            (b"dependencies", b"land"),
            (b"offline-chat", b"chat"),
            (b"offline", b"milestone"),
            (b"triager", b"triager"),
            (b"japanese-chat", b"chat"),
            (b"await", b""),
            (b"japanese", b"land"),
        ]
    );
    let Act::Work { after, .. } = story.prelude.get(3).expect("undo") else { panic!("work act") };
    assert_eq!(names(after), [b"svg"]);
    let Act::Accept { chat, goals, .. } = story.prelude.get(7).expect("offline milestone accepted") else {
        panic!("accept act")
    };
    assert_eq!(chat.as_ref(), b"offline-chat");
    assert_eq!(names(goals), [b"queue".as_slice(), b"storage", b"backoff", b"conflict", b"offline-peers"]);
    let Act::Await { landed } = story.prelude.get(10).expect("await before Japanese landing") else {
        panic!("await act")
    };
    let marks = &story.arrival;
    assert_eq!(&**landed, &*marks.landed);
    assert_eq!(
        names(&marks.landed),
        [b"svg".as_slice(), b"viewers", b"undo", b"dependencies", b"queue", b"storage", b"backoff"]
    );
    assert_eq!(marks.question.as_deref(), Some(b"conflict".as_slice()));
    assert_eq!(marks.triager.as_deref(), Some(b"triager".as_slice()));
    let cursor = marks.checking.as_ref().expect("cursor checking at arrival");
    assert_eq!((&*cursor.role, &*cursor.title), (b"triager".as_slice(), b"Fix cursor jitter at high zoom".as_slice()));
    assert_eq!(marks.landing.as_deref(), Some(b"japanese".as_slice()));
    assert!(marks.brief, "a Home brief is an arrival mark");
    let [pair, milestone] = story.tours.as_ref() else { panic!("exactly two tours") };
    for (tour, name, request, transitions) in [
        (
            pair,
            b"pair".as_slice(),
            b"Snap shapes to a grid while dragging".as_slice(),
            &[
                (W::Request, None),
                (W::Offer, Some(P::Offer)),
                (W::Accepted, Some(P::ChatWork)),
                (W::Landed, Some(P::ChatWork)),
            ][..],
        ),
        (
            milestone,
            b"milestone".as_slice(),
            b"Add comments to boards".as_slice(),
            &[
                (W::Request, None),
                (W::Offer, Some(P::Offer)),
                (W::Accepted, Some(P::Work)),
                (W::ConcurrentGoals, Some(P::Work)),
                (W::CiFailed, Some(P::FailedCheck)),
                (W::CiPassedAgain, Some(P::Work)),
                (W::Question, Some(P::Need)),
                (W::MilestoneEnded, Some(P::Work)),
            ][..],
        ),
    ] {
        assert_eq!((&*tour.name, &*tour.request), (name, request));
        assert_eq!(tour.steps.iter().map(|step| (step.when, step.points_at)).collect::<Vec<_>>(), transitions);
    }
}

fn names(values: &[Box<[u8]>]) -> Vec<&[u8]> {
    values.iter().map(Box::as_ref).collect()
}

#[test]
fn whiteboard_rejects_receipts_and_dependencies_that_do_not_bind() {
    for (pointer, replacement, problem) in [
        ("/arrival/landed/0", json!("slow-board-chat"), b"arrival.landed:".as_slice()),
        ("/prelude/5/chat", json!("japanese-chat"), b"prelude[5].chat:"),
        ("/work/15/after/0", json!("resolve"), b"work.goals:"),
    ] {
        let mut screenplay: Value = serde_json::from_slice(WHITEBOARD).expect("screenplay JSON");
        *screenplay.pointer_mut(pointer).expect("a member to mutate") = replacement;
        let Err(refusal) = expand(&serde_json::to_vec(&screenplay).expect("mutated screenplay")) else {
            panic!("refusal expected at {pointer}");
        };
        assert!(refusal.line().starts_with(problem), "{pointer}: {refusal:?}");
    }
}

#[test]
fn whiteboard_await_requires_nonempty_earlier_landable_receipts() {
    for (replacement, problem) in [
        (json!(["japanese"]), b"prelude[10].await: name does not bind to a receipt of that kind\n".as_slice()),
        (json!(["japanese-chat"]), b"prelude[10].await: name does not bind to a receipt of that kind\n"),
        (json!([]), b"prelude[10].await: must be non-empty\n"),
    ] {
        let mut screenplay: Value = serde_json::from_slice(WHITEBOARD).expect("screenplay JSON");
        *screenplay.pointer_mut("/prelude/10/await").expect("await list") = replacement;
        let Err(refusal) = expand(&serde_json::to_vec(&screenplay).expect("mutated screenplay")) else {
            panic!("invalid await accepted");
        };
        assert_eq!(refusal.line().as_ref(), problem);
    }
}

fn chat_brief(request: &str) -> String {
    format!(
        "Work with your person on the code in your own copy.\n\n## Task\n\n{request}\n[Report: at most 4096 bytes]\n[This task: 88, in project 71]\n[Requested by person 42, Val]\n\n## Exit offers\n\nland, change, goal and milestone\n"
    )
}

fn task_brief(charter: &str, title: &str) -> String {
    format!(
        "{charter}\n\n## Task\n\n{title}\n[Report: at most 4096 bytes]\n[This task: 97, in project 71]\n[Requested by task 109]\n"
    )
}

fn reply(doc: &llm::Document, system: &str, mut messages: Vec<m::Message>, paced: bool) -> m::Answer {
    if messages.is_empty() {
        messages.push(user("Begin this run."));
    }
    let mut domain = doc.domain(13);
    let mut env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: doc.limits() };
    let mut out = Queue::uncapped();
    let query = m::Query {
        credential: Some(0),
        model: b"demo".as_slice().into(),
        system: system.as_bytes().into(),
        messages: messages.into_boxed_slice(),
        tools: Box::new([]),
        choice: m::ToolChoice::None,
        max_tokens: 8192,
        caching: m::Caching::Unscoped,
    };
    model::step(
        &mut domain,
        &env,
        model::Event::Call { call: Token::new(1), reply_to: ReplyTo::new(Token::new(2)), query },
        &mut out,
    );
    if let Some(at) = domain.next_deadline() {
        env.now = at;
        model::fire(&mut domain, &env, &mut out);
    }
    let range =
        if paced { Time::from_nanos(800_000_000)..=Time::from_nanos(1_600_000_000) } else { Time::ZERO..=Time::ZERO };
    assert!(range.contains(&env.now), "wrong pace for {system}");
    let Some(model::Request::Reply { result, .. }) = out.pop() else { panic!("no reply for {system}") };
    result.unwrap_or_else(|error| panic!("expected a complete turn for {system}: {error:?}"))
}

fn user(text: &str) -> m::Message {
    m::Message { role: m::Role::User, parts: Box::new([m::Part::Text { text: text.as_bytes().into() }]) }
}

fn receipts_at(first: usize, outputs: &[&str]) -> m::Message {
    let parts: Vec<_> = outputs
        .iter()
        .enumerate()
        .map(|(i, output)| m::Part::ToolOutput {
            id: format!("call{}", first.checked_add(i).expect("bounded fixture calls")).into_bytes().into_boxed_slice(),
            output: output.as_bytes().into(),
            is_error: false,
        })
        .collect();
    m::Message { role: m::Role::User, parts: parts.into_boxed_slice() }
}

fn previous() -> m::Message {
    m::Message {
        role: m::Role::Assistant,
        parts: Box::new([m::Part::Text { text: b"previous turn".as_slice().into() }]),
    }
}

fn previous_calls(first: usize, count: usize) -> m::Message {
    let parts: Vec<_> = (first..first.checked_add(count).expect("bounded fixture calls"))
        .map(|i| m::Part::ToolCall {
            id: format!("call{i}").into_bytes().into_boxed_slice(),
            name: b"previous_tool".as_slice().into(),
            arguments: b"{}".as_slice().into(),
        })
        .collect();
    m::Message { role: m::Role::Assistant, parts: parts.into_boxed_slice() }
}

fn step(doc: &llm::Document, system: &str, output: &[&str], paced: bool) -> m::Answer {
    reply(doc, system, vec![previous_calls(0, output.len()), receipts_at(0, output)], paced)
}

fn calls(reply: &m::Answer) -> Vec<(&[u8], Value)> {
    reply
        .parts
        .iter()
        .filter_map(|part| {
            if let m::Part::ToolCall { name, arguments, .. } = part {
                Some((name.as_ref(), serde_json::from_slice(arguments).expect("expanded tool arguments")))
            } else {
                None
            }
        })
        .collect()
}

fn one(answer: &m::Answer, tool: &[u8]) -> Value {
    let calls = calls(answer);
    let [(name, fields)] = calls.as_slice() else { panic!("expected one call to {tool:?}: {calls:?}") };
    assert_eq!(*name, tool);
    fields.clone()
}

fn text(answer: &m::Answer) -> &str {
    let Some(m::Part::Text { text }) = answer.parts.first() else { panic!("words reply: {answer:?}") };
    core::str::from_utf8(text).expect("UTF-8 words")
}

#[test]
fn whiteboard_copy_receipts_route_milestone_questions_and_serve_both_choices() {
    let doc = document(&load().expect("story"));
    for (request, read, goals, paced) in [
        (
            "Plan offline mode",
            "1: # Working offline",
            &[
                ("queue", &[][..]),
                ("storage", &["queue"]),
                ("backoff", &["queue"]),
                ("conflict", &["storage", "backoff"]),
                ("offline-peers", &["conflict"]),
            ][..],
            false,
        ),
        (
            "Add comments to boards",
            "1: // Paint the shapes in board order.",
            &[("threads", &[][..]), ("pins", &["threads"]), ("mentions", &["threads"]), ("resolve", &["pins"])][..],
            true,
        ),
    ] {
        let chat = chat_brief(request);
        let output = one(&step(&doc, &chat, &[read], paced), b"write");
        assert_eq!(output["path"], "/documents/goals.md");
        let plan = temper_protocol_ways::goals::read(output["content"].as_str().expect("written plan").as_bytes())
            .expect("stock worker reads the proposed goal document");
        let graph: Vec<_> = plan
            .goals
            .iter()
            .map(|goal| (core::str::from_utf8(&goal.name).expect("name text"), names(&goal.after)))
            .collect();
        for (i, ((name, after), (want_name, want_after))) in graph.iter().zip(goals).enumerate() {
            assert_eq!(name, want_name, "goal {i}");
            assert_eq!(*after, want_after.iter().map(|name| name.as_bytes()).collect::<Vec<_>>());
        }
        assert_eq!(graph.len(), goals.len());
        let offer = one(&step(&doc, &chat, &["file created"], paced), b"deliver");
        assert_eq!(offer["fields"]["way"], "milestone");
        let announced = step(
            &doc,
            &chat,
            &["offer 67, way `milestone`, at 123456789abc; your checkout stays detached, as expected"],
            paced,
        );
        assert!(text(&announced).contains("67"), "only the real receipt licenses the offer number");
        one(&announced, b"wait");
    }
    check_question(&doc, false);
    check_question(&doc, true);
}

fn check_question(doc: &llm::Document, toured: bool) {
    let (request, title, words, choices) = if toured {
        (
            "Add comments to boards",
            "Resolve comments and keep their history",
            "Resolved comments: hide them for everyone, or only for whoever resolved them?",
            [("Hide them for everyone", "everyone"), ("Hide them only for whoever resolved them", "resolver")],
        )
    } else {
        (
            "Plan offline mode",
            "Merge edits made offline on reconnect",
            "Two people moved the same shape while offline: keep the last move, or keep both and flag it?",
            [("Keep the last move", "keep-last"), ("Keep both and flag it", "keep-both")],
        )
    };
    let goal = task_brief("You run one goal.", title);
    let first = one(&reply(doc, &goal, vec![], toured), b"decided");
    assert!(first.get("answers").is_none(), "goal asks instead of answering its own choice");
    let message = one(
        &step(doc, &goal, &["Ask: your person. Ask your requester with message, as a question."], toured),
        b"message",
    );
    assert_eq!(message["target"], 109);
    assert_eq!(message["form"], "question");
    assert!(message["words"].as_str().expect("question words").starts_with(words));
    for receipt in ["Message 273 sent", "Sent message 273; task 109 reads no questions, so it went to task 88"] {
        one(&step(doc, &goal, &[receipt], toured), b"wait");
    }
    let chat = chat_brief(request);
    let received = format!("Question from task 97 (passed from task 109):\n{words}");
    let read = one(&step(doc, &chat, &[&received], toured), b"read_task");
    assert_eq!(read["task"], 97, "read the named asker, not the conversation or the milestone");
    let credit = "Task 97, spec revision 0\nState: active\nDependencies:\nAnswer target 97, question 273 answerer person 42, activity 5\nWords from 0:";
    let release = one(&step(doc, &chat, &[credit], toured), b"decided");
    assert_eq!(release["answers"], 273);
    assert_eq!(release["kind"], "implementation");
    if toured {
        // A live chat gets the question in its wait receipt, not as a new request.
        let messages = || vec![user(&chat), previous_calls(0, 1), receipts_at(0, &[&received])];
        let read = one(&reply(doc, "", messages(), true), b"read_task");
        assert_eq!(read["task"], 97);
        let mut pending = messages();
        pending.push(previous_calls(1, 1));
        pending.push(receipts_at(1, &[credit]));
        assert_eq!(one(&reply(doc, "", pending, true), b"decided")["answers"], 273);
    }
    let suggested = step(
        doc,
        &chat,
        &["Ask: its way asks. Your suggestion is waiting beside question 273 for your person."],
        toured,
    );
    one(&suggested, b"wait");
    for (answer, policy) in choices {
        let build = one(&reply(doc, &goal, vec![user(answer)], toured), b"start");
        let words = build["words"].as_str().expect("build words");
        assert!(words.contains(&format!("\nChosen policy: {policy}\n")));
        assert_eq!(build["recipe"], "change");
        let implementation = task_brief("You write the change.", words);
        let written = one(&step(doc, &implementation, &["missing path"], toured), b"write");
        assert!(written["content"].as_str().expect("the chosen patch").contains(&format!("'{policy}'")));
    }
    let reminded = reply(
        doc,
        &goal,
        vec![user(
            "17: You heard message 86 and left it: record it with mark_read or a note's records, or defer it naming what you wait for.",
        )],
        toured,
    );
    let acknowledged = calls(&reminded);
    let [(mark, arguments), (waiting, _)] = acknowledged.as_slice() else { panic!("record and wait") };
    assert_eq!((*mark, *waiting), (b"mark_read".as_slice(), b"wait".as_slice()));
    assert_eq!(arguments["messages"], json!([86]));
    let denied = reply(doc, &goal, vec![user(choices[0].0), previous(), user("An unrelated wake")], toured);
    one(&denied, b"decided");
    let note = one(&step(doc, &goal, &["Delegated tasks: 311"], toured), b"note");
    assert_eq!(note["scope"], json!({"kind":"goal","project":71,"goal":97}));
    one(&step(doc, &goal, &["Note 16 revision 1 written · 1 lines"], toured), b"wait");
    assert_eq!(one(&reply(doc, &goal, vec![user("Result from task 311:\n316")], toured), b"finish")["form"], "report");
}

#[test]
fn whiteboard_stock_openings_select_their_own_way() {
    let doc = document(&load().expect("story"));
    let source = super::source::read(WHITEBOARD).expect("source");
    // Put somebody else's title above the task and below its authority lines.
    // The title alone must never supersede the stock Task opening.
    let boilerplate =
        "You run one goal. Other work: Export a board as SVG; Snap dragged shapes to the grid; Add comments to boards.";
    for (title, first, toured) in [
        ("Export a board as SVG", b"start".as_slice(), false),
        ("Undo across reconnects", b"start", false),
        ("Show who's viewing a board", b"read", false),
        ("Write the SVG exporter", b"read", false),
        ("Retain the undo stack", b"read", false),
        ("Queue offline operations", b"read", false),
        ("Store board snapshots", b"read", false),
        ("Back off socket retries", b"read", false),
        ("Label disconnected peers", b"read", false),
        ("Fix cursor jitter at high zoom", b"read", false),
        ("Snap dragged shapes to the grid", b"read", true),
        ("Keep comment threads in the board's document", b"start", true),
        ("Pin comments on the canvas", b"start", true),
        ("Mention people by email and webhook", b"start", true),
        ("Store comment threads", b"read", true),
        ("Queue mention notifications", b"read", true),
        ("Merge concurrent moves", b"read", false),
        ("Hide resolved comment pins", b"read", true),
    ] {
        let brief = task_brief(boilerplate, title);
        let opener = reply(&doc, &brief, vec![], toured);
        let tools = calls(&opener);
        assert_eq!(tools.first().expect("script tool").0, first, "stock brief for {title}");
    }
    let pair = chat_brief("Snap shapes to a grid while dragging");
    for (brief, user_words) in [(pair.as_str(), "Add comments to boards"), ("", "Snap shapes to a grid while dragging")]
    {
        assert_eq!(
            one(&reply(&doc, brief, vec![user(user_words)], true), b"read")["path"],
            "client/src/shapes/drag.ts"
        );
    }
    assert_eq!(
        one(&step(&doc, &pair, &["2: export const dragX = () => 0;"], true), b"read")["path"],
        "client/src/canvas/grid.ts"
    );
    let offer = step(&doc, &pair, &["2: export const spacing = 16;"], true);
    assert!(text(&offer).contains("grid"), "the chat explains what it will do before the offer");
    assert_eq!(one(&offer, b"deliver")["fields"]["way"], "change");
    assert!(
        text(&reply(
            &doc,
            &pair,
            vec![user("Your work landed: task 2, `Snap dragged shapes to the grid`, into main at abc (offer 1).")],
            true
        ))
        .contains("corners")
    );
    for (request, read, edited) in [
        ("Bump dependencies", "1: {\"devDependencies\":{}}", "package.json"),
        ("Add Japanese translations", "1: {\"share\":\"Share board\"}", "client/src/i18n/ja.json"),
    ] {
        let brief = chat_brief(request);
        one(&reply(&doc, &brief, vec![], false), b"read");
        assert_eq!(one(&step(&doc, &brief, &[read], false), b"write")["path"], edited);
        assert_eq!(one(&step(&doc, &brief, &["file created"], false), b"deliver")["fields"]["way"], "land");
    }
    let ask = chat_brief("Why does a big board load slowly?");
    assert!(text(&reply(&doc, &ask, vec![], false)).contains("compacted snapshot"));
    let status = "Since the last brief: 0 hours; 7 pieces of work landed into main.\nLandings, newest first:\n";
    for (facts, expected) in [
        ("Open findings: none\n", source.status.as_ref()),
        (
            "Milestones:\n- Comments on boards: ended at 1970-01-01T00:02Z; 3 of 4 goals done, 1 failed\nOpen findings: none\n",
            source.status.as_ref(),
        ),
        (
            "Milestones:\n- Comments on boards: complete at 1970-01-01T00:02Z; 4 of 4 goals done\nOpen findings: none\n",
            source.status_comments_complete.as_ref(),
        ),
    ] {
        let words = format!("{status}{facts}");
        let brief = task_brief("You write the few lines at the top of a project's home page", &words);
        let report = one(&reply(&doc, &brief, vec![], false), b"finish");
        assert_eq!(report["text"], core::str::from_utf8(expected).expect("story text"), "{facts}");
    }
    let otherwise = task_brief(boilerplate, "Explain the SQLite write queue");
    let off = reply(&doc, &otherwise, vec![user("What should I ask?")], true);
    assert!(
        text(&off).contains("Snap shapes to a grid while dragging") && text(&off).contains("Add comments to boards")
    );
}

#[test]
fn whiteboard_second_triager_wake_updates_now_without_starting_again() {
    let doc = document(&load().expect("story"));
    let system = "You are the project's triager.";
    // Standing runs send the complete Task section as user text, not system text.
    let mut opening = task_brief("", "Triage Whiteboard's open issues");
    let after = |opening: &str, outputs: &[&str]| {
        reply(&doc, system, vec![user(opening), previous_calls(0, outputs.len()), receipts_at(0, outputs)], false)
    };
    let listed =
        "#12 Cursor jitters when zoomed past 400%\n#13 Export to PDF?\n#14 The board list doesn't sort by last edit";
    for (wake, now) in [
        (false, ""),
        (
            true,
            "Note 31 revision 7: now\n#12: started the cursor jitter fix.\n#13 PDF export and #14 board sorting are left for you.\n",
        ),
    ] {
        if wake {
            opening.push_str("\n## Now\n\nNote 31, revision 7, written at 123 ns since Unix epoch.\n#12: started the cursor jitter fix.");
        }
        let opener = reply(&doc, system, vec![user(&opening)], false);
        let read = calls(&opener);
        assert_eq!(read.iter().map(|(name, _)| *name).collect::<Vec<_>>(), [b"recall".as_slice(), b"read_issues"]);
        let branch = after(&opening, &[now, listed]);
        let note = if wake {
            let note = one(&branch, b"note");
            assert_eq!(note["name"], 31);
            assert_eq!(note["recalled"], 7);
            note
        } else {
            let started = one(&branch, b"start");
            assert_eq!(started["way"], "change");
            assert!(
                started["words"]
                    .as_str()
                    .expect("Triager's start words")
                    .starts_with("Fix cursor jitter at high zoom\n")
            );
            one(&after(&opening, &["Delegated tasks: 42"]), b"note")
        };
        assert_eq!(note["description"], "now");
        assert!(note["body"].as_str().expect("Now's words").contains("#13 PDF export and #14 board sorting"));
        assert_eq!(note["scope"]["goal"], 97);
        one(&after(&opening, &["Note 31 revision 8 written · 1 lines"]), b"wait");
    }
}

fn reviewer(head: &str, title: &str) -> String {
    format!(
        "Review the change at its head. Pair in related work: Snap dragged shapes to the grid.\n\n## Task\n\nReview this change at the named head\nPull request: #17\nBranch: temper/99\nBase: main\nHead: {head}\nJudge this review.\nVerdict 1 approves; verdict 2 requests changes. Its pull request's title, supporting evidence: {title}\n[Verdict: at most 4096 bytes]\n[This task: 94, in project 71]\n[Requested by task 92]\n"
    )
}

#[test]
fn whiteboard_review_reads_each_heads_content_and_only_repairs_centre_snapping() {
    const FIRST: &str = "0000000000000000000000000000000000000017";
    const SECOND: &str = "0000000000000000000000000000000000000018";
    let doc = document(&load().expect("story"));
    let title = "Snap dragged shapes to the grid";
    let bad = "client/src/shapes/drag.ts at 0000000000000000000000000000000000000017:\nexport const dragX = (pointer: number, offset: number, width: number) => snap(pointer - offset + width / 2) - width / 2;";
    let good = "client/src/shapes/drag.ts at 0000000000000000000000000000000000000018:\nexport const dragX = (pointer: number, offset: number, _width: number) => snap(pointer - offset);";
    for (head, file, label) in [(FIRST, bad, "2"), (SECOND, good, "1")] {
        let brief = reviewer(head, title);
        let read = one(&reply(&doc, &brief, vec![], true), b"read_forge");
        assert_eq!(read, json!({"what":"file","path":"client/src/shapes/drag.ts","commit":head}));
        let verdict = one(&step(&doc, &brief, &[file], true), b"finish");
        assert_eq!(verdict["label"], label);
        let words = verdict["text"].as_str().expect("review words");
        if label == "2" {
            assert!(words.contains("corner, not its centre"));
        }
    }
    let second = reviewer(SECOND, title);
    let stale = reply(
        &doc,
        &second,
        vec![previous_calls(0, 1), receipts_at(0, &[bad]), previous(), user("An unrelated notice")],
        true,
    );
    one(&stale, b"read_forge");
    for title in ["Show who's viewing a board", "Fix cursor jitter at high zoom", "Land Export a board as SVG"] {
        let brief = reviewer(FIRST, title);
        assert_eq!(
            one(&reply(&doc, &brief, vec![], false), b"read_issues"),
            json!({"what":"pull_files","number":17,"commit":FIRST})
        );
        assert_eq!(
            one(
                &step(&doc, &brief, &["client/src/ui/viewers.ts\nBefore contents\n->\nAfter contents"], false),
                b"finish"
            )["label"],
            "1"
        );
    }
    let repair = task_brief(
        "Keep the change and repair only what the gate requests.",
        "Repair gate 4 (review) at 000000000000: changes requested",
    );
    assert_eq!(calls(&reply(&doc, &repair, vec![], true)).len(), 2);
    let write = step(&doc, &repair, &[bad], true);
    let changes = calls(&write);
    assert_eq!(changes.len(), 2);
    assert!(changes.iter().any(|(tool, args)| *tool == b"write"
        && args["content"].as_str().expect("replacement lines").contains("snap(pointer - offset)")));
    assert_eq!(one(&step(&doc, &repair, &["file written", "file written"], true), b"finish")["form"], "change");
}

#[test]
fn whiteboard_seeds_one_root_and_runs_the_pins_head_then_its_repair() {
    let play = load().expect("story");
    let doc = document(&play);
    let mut forge = seeded(&play);
    let root = forge.domain.branch(REPO, MAIN).expect("landing branch");
    assert_eq!(forge.domain.branches(REPO).len(), 1);
    let seed = forge.domain.object(root).expect("root object");
    assert_eq!((seed.parent, seed.merge_parent), (None, None));
    assert_eq!((&seed.author, &seed.committer), (&None, &None));
    assert_eq!(seed.time, 0, "seed at the fake clock");
    assert!(seed.tree.len() >= 50, "whiteboard has a lived-in tree");
    for path in [
        b"README.md".as_slice(),
        b"client/src/shapes/drag.ts",
        b"server/src/doc.rs",
        b"protocol/messages.ts",
        b"docs/offline.md",
        b".forgejo/workflows/ci.yml",
    ] {
        assert!(!seed.tree.get(path).expect("seed file").is_empty(), "{path:?}");
    }
    assert!(seed.tree.get(b".ci/e2e".as_slice()).is_none(), "the seed is green");
    for (number, title) in [
        (12, "Cursor jitters when zoomed past 400%"),
        (13, "Export to PDF?"),
        (14, "The board list doesn't sort by last edit"),
    ] {
        let answer = forge
            .domain
            .inspect(&forge.config, REPO, &f::Read::Item { number, after: 0, since: None })
            .expect("seed issue");
        let f::Answer::Item { item, comments, more } = answer else { panic!("issue answer") };
        assert_eq!(
            (item.number, item.kind, item.state, item.title.as_ref()),
            (number, f::Kind::Issue, f::State::Open, title.as_bytes())
        );
        assert!(!item.body.is_empty() && comments.is_empty() && !more);
    }
    assert_eq!(
        forge.domain.inspect(&forge.config, REPO, &f::Read::Item { number: 11, after: 0, since: None }),
        Err(f::Error::Missing(f::What::Item))
    );
    let mut tree: Vec<_> =
        seed.tree.iter().map(|(path, content)| f::File { path: path.clone(), content: content.clone() }).collect();
    let mut env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: forge.config.clone() };
    fake::grant(&mut forge.domain, REPO, forge::OWNER, f::Permission::Write);
    let pins = task_brief("Read only what the change needs, then write it in its files.", "Draw comment pins");
    let changes = step(&doc, &pins, &["missing path"], true);
    assert_eq!(calls(&changes).len(), 2);
    apply(&mut tree, &changes);
    assert_eq!(
        one(
            &reply(
                &doc,
                &pins,
                vec![
                    previous_calls(0, 1),
                    receipts_at(0, &["missing path"]),
                    previous_calls(1, 1),
                    receipts_at(1, &["file created"])
                ],
                true
            ),
            b"finish"
        )["form"],
        "change"
    );
    let broken = push(&mut forge, &env, root, &tree);
    sequence(&mut forge, &mut env, broken, f::Check::Failed, PINS_PACE_MS);
    let brief = task_brief("Keep the work that passed.", "Repair CI at 000000000000: / e2e (pull_request)");
    let paths =
        calls(&reply(&doc, &brief, vec![], true)).into_iter().map(|(_, args)| args["path"].clone()).collect::<Vec<_>>();
    assert!(paths.contains(&json!(".ci/e2e")) && paths.contains(&json!("client/src/canvas/pins.ts")));
    let remove =
        step(&doc, &brief, &["1: fail\n2: A pin drifts from its shape when zoomed.\n(2 of 2 lines; skipped 0)"], true);
    assert_eq!(one(&remove, b"remove")["path"], ".ci/e2e");
    apply(&mut tree, &remove);
    apply(&mut tree, &step(&doc, &brief, &["removed"], true));
    assert_eq!(one(&step(&doc, &brief, &["file written", "file created"], true), b"finish")["form"], "change");
    let repaired = push(&mut forge, &env, broken, &tree);
    sequence(&mut forge, &mut env, repaired, f::Check::Passed, PINS_PACE_MS);
    assert!(forge.domain.object(repaired).expect("repaired object").tree.get(b".ci/e2e".as_slice()).is_none());
}

const QUEUE_EDIT: (&[u8], &[u8]) = (
    b"client/src/sync/queue.ts",
    b"export const pending: string[] = [];\nexport const enqueue = (op: string) => pending.push(op);\n",
);
const TRANSLATIONS: (&[u8], &[u8]) = (b"client/src/i18n/ja.json", "{\"untitled\":\"無題\"}\n".as_bytes());

#[test]
fn whiteboard_queue_update_does_not_inherit_the_translations_pace() {
    let (mut forge, mut env, head) = update_with_main(QUEUE_EDIT, TRANSLATIONS);
    // The screenplay supplies no default CI delay.
    sequence(&mut forge, &mut env, head, f::Check::Passed, 0..=0);
}

#[test]
fn whiteboard_translations_update_keeps_the_translations_pace() {
    let (mut forge, mut env, head) = update_with_main(TRANSLATIONS, QUEUE_EDIT);
    // whiteboard.json's `client/src/i18n/ja.json` rule.
    sequence(&mut forge, &mut env, head, f::Check::Passed, 52_000..=60_000);
}

fn update_with_main(work: (&[u8], &[u8]), main: (&[u8], &[u8])) -> (Forge, Env<fake::Config>, u64) {
    const WORK: &[u8] = b"work";
    let mut forge = seeded(&load().expect("story"));
    let mut env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: forge.config.clone() };
    fake::grant(&mut forge.domain, REPO, forge::OWNER, f::Permission::Write);
    let root = forge.domain.branch(REPO, MAIN).expect("landing branch");
    call(&mut forge, &env, f::Op::Write(f::Write::CreateBranch { branch: WORK.into(), commit: root }));
    for (branch, (path, content)) in [(WORK, work), (MAIN, main)] {
        fake::advance(&mut forge.domain, &env, REPO, branch, path, content, forge::OWNER).expect("branch edit");
    }
    let f::Answer::Created(number) = call(
        &mut forge,
        &env,
        f::Op::Write(f::Write::OpenPull {
            title: b"Whiteboard work".as_slice().into(),
            body: Box::new([]),
            head: WORK.into(),
            base: MAIN.into(),
            opens_empty: false,
        }),
    ) else {
        panic!("a pull to update");
    };
    // Settle both parents' checks before observing the updated head's run.
    let mut out = Queue::uncapped();
    while let Some(at) = forge.domain.next_deadline() {
        env.now = at;
        fake::fire(&mut forge.domain, &env, &mut out);
        out.clear();
        forge.domain.reclaim();
    }
    assert_eq!(
        call(&mut forge, &env, f::Op::Write(f::Write::Update { number, style: f::UpdateStyle::Merge })),
        f::Answer::Done
    );
    let head = forge.domain.branch(REPO, WORK).expect("updated branch");
    (forge, env, head)
}

fn apply(tree: &mut Vec<f::File>, answer: &m::Answer) {
    for (tool, args) in calls(answer) {
        let path = args["path"].as_str().expect("file operation path").as_bytes();
        match tool {
            b"write" => {
                let content = args["content"].as_str().expect("file text").as_bytes().into();
                if let Some(old) = tree.iter_mut().find(|file| file.path.as_ref() == path) {
                    old.content = content;
                } else {
                    tree.push(f::File { path: path.into(), content });
                }
            }
            b"remove" => {
                let i = tree.iter().position(|file| file.path.as_ref() == path).expect("file to remove");
                tree.remove(i);
            }
            _ => panic!("not a file operation: {tool:?}"),
        }
    }
}

fn push(forge: &mut Forge, env: &Env<fake::Config>, base: u64, tree: &[f::File]) -> u64 {
    let commit = fake::commit(&mut forge.domain, &forge.config, base, tree.into(), b"pins")
        .expect("new object")
        .expect("changed tree");
    let op = f::Op::Git(f::Git::Push { branch: MAIN.into(), commit, expected: Some(base) });
    let f::Answer::Pushed { .. } = call(forge, env, op) else { panic!("a push answered") };
    commit
}

fn call(forge: &mut Forge, env: &Env<fake::Config>, op: f::Op) -> f::Answer {
    let mut out = Queue::uncapped();
    fake::step(
        &mut forge.domain,
        env,
        fake::Event::Call { reply_to: ReplyTo::new(Token::new(1)), user: forge::OWNER, repository: REPO.into(), op },
        &mut out,
    );
    if out.is_empty() && forge.domain.is_due(env.now) {
        fake::fire(&mut forge.domain, env, &mut out);
    }
    let Some(fake::Request::Reply { result, .. }) = out.pop() else { panic!("forge answered") };
    forge.domain.reclaim();
    result.expect("accepted call")
}

// whiteboard.json's `client/src/canvas/pins.ts` rule.
const PINS_PACE_MS: core::ops::RangeInclusive<u64> = 6_000..=10_000;

fn sequence(
    forge: &mut Forge,
    env: &mut Env<fake::Config>,
    head: u64,
    e2e: f::Check,
    pace_ms: core::ops::RangeInclusive<u64>,
) {
    use f::Check::{Passed, Pending};
    assert_status(forge, head, [Pending; 3]);
    for states in [[Passed, Pending, Pending], [Passed, Passed, Pending], [Passed, Passed, e2e]] {
        let start = env.now;
        let mut out = Queue::uncapped();
        let run = loop {
            let at = forge.domain.next_deadline().expect("a job or its predecessor has a deadline");
            env.now = at;
            fake::fire(&mut forge.domain, env, &mut out);
            forge.domain.reclaim();
            if let Some(event) = out.pop() {
                let fake::Request::Hook { .. } = event else { panic!("only CI hook deliveries can precede a job") };
                assert!(out.is_empty());
            } else {
                break at;
            }
        };
        let earliest = start.saturating_add(Duration::from_millis(*pace_ms.start()));
        let latest = start.saturating_add(Duration::from_millis(*pace_ms.end()));
        assert!((earliest..=latest).contains(&run), "job finished at {run:?}, expected {earliest:?}..={latest:?}");
        assert_status(forge, head, states);
    }
    let mut out = Queue::uncapped();
    while forge.domain.is_due(env.now) {
        fake::fire(&mut forge.domain, env, &mut out);
        let Some(fake::Request::Hook { .. }) = out.pop() else { panic!("only CI hook deliveries remain") };
        forge.domain.reclaim();
    }
    assert_eq!(forge.domain.next_deadline(), None);
}

fn assert_status(forge: &Forge, head: u64, checks: [f::Check; 3]) {
    let result = forge.domain.inspect(&forge.config, REPO, &f::Read::Statuses { commit: head }).expect("CI query");
    let f::Answer::Statuses(statuses) = result else { panic!("statuses") };
    assert_eq!(statuses.len(), 3);
    for (context, want) in [b"lint".as_slice(), b"unit", b"e2e"].into_iter().zip(checks) {
        assert_eq!(
            statuses.iter().find(|row| row.context.as_ref() == context).expect("CI context").state,
            want,
            "{context:?}"
        );
    }
}
