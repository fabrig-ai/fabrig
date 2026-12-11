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
use temper_engine_domain_forge_vocabulary::playground_story::{
    ChatKind, PieceState, Requester, Seed, SeedCheck, SeedPiece, SeedResult, TourPlace, TourPoint as P, TourWhen as W,
};

const REPO: &[u8] = b"playground/whiteboard";
const MAIN: &[u8] = b"main";
const FORGE_SEED: u64 = 13;
const CONFIG: &[u8] = br#"{"listen":{"socket":"127.0.0.1:0"},"key":"/whiteboard/model-key","tls":null,"models":[{"name":"demo","window":1048576,"output":8192}],"cued":[],"asked":[],"otherwise":[],"pace":{"reply_ms":1200}}"#;

pub(super) fn document(story: &Screenplay) -> llm::Document {
    llm::Document::decode_with_scripts(CONFIG, Some(story.scripts())).expect("browser document").with_strict(true)
}

fn forge_document(story: &Screenplay) -> forge::Document {
    let listen = "[::1]:8765".parse().expect("loopback");
    let doc = story.forge(listen, b"/whiteboard/admin-token").expect("forge document");
    assert_eq!(doc.listen(), listen);
    doc
}

pub(super) fn seeded(story: &Screenplay) -> Forge {
    forge_document(story).seed(FORGE_SEED).0
}

#[test]
fn whiteboard_tour_transitions_are_bound_in_order() {
    let play = load().expect("embedded and forge admission");
    let story = play.story();
    assert_eq!(story.project.as_ref(), b"whiteboard");
    assert_eq!(story.repository(), (b"playground".as_slice(), b"whiteboard".as_slice(), MAIN));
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
                (W::QuestionAnswered, Some(P::Work)),
                (W::MilestoneEnded, Some(P::Work)),
            ][..],
        ),
    ] {
        assert_eq!((&*tour.name, &*tour.request), (name, request));
        assert_eq!(tour.steps.iter().map(|step| (step.when, step.points_at)).collect::<Vec<_>>(), transitions);
        assert!(tour.steps.iter().all(|step| step.panel.is_some()), "every Whiteboard step has browser words");
    }
    let offer = pair.steps[1].panel.as_ref().unwrap();
    assert_eq!(
        offer.waiting.as_deref(),
        Some(b"The agent is reading the drag and grid code, to offer a change.".as_slice())
    );
    assert_eq!(offer.waiting_look[0].at, TourPlace::Chat);
    assert_eq!(utf8(&offer.waiting_look[0].words), "the agent’s reads");
    assert_eq!(offer.waiting_look[1].at, TourPlace::Terminal);
    assert_eq!(offer.waiting_look[1].words.as_ref(), b"the Chats tab");
    let landed = pair.steps[3].panel.as_ref().unwrap();
    assert_eq!(landed.look[0].at, TourPlace::Work);
    assert_eq!(landed.look[0].words.as_ref(), b"checks and review");

    let failed = &milestone.steps[4];
    let panel = failed.panel.as_ref().unwrap();
    assert_eq!(failed.title.as_ref(), b"A red");
    assert_eq!(panel.title.as_deref(), Some(b"A check fails".as_slice()));
    assert_eq!(
        panel.look.iter().map(|look| look.at).collect::<Vec<_>>(),
        [TourPlace::Work, TourPlace::Home, TourPlace::Terminal]
    );
    let question = milestone.steps[6].panel.as_ref().unwrap();
    assert_eq!(
        question.quote.as_deref(),
        Some(b"Resolved comments: hide them for everyone, or only for whoever resolved them?".as_slice())
    );
    assert_eq!(question.look[0].at, TourPlace::Terminal);
    assert_eq!(question.look[0].words.as_ref(), b"the Needs you tab");

    let answered =
        milestone.steps.iter().find(|step| step.when == W::QuestionAnswered).unwrap().panel.as_ref().unwrap();
    assert_eq!(
        answered.words.as_ref(),
        b"Your answer is in. The goal goes on with it, and the milestone lands when it is done."
    );
    assert_eq!(
        answered.look.iter().map(|look| look.at).collect::<Vec<_>>(),
        [TourPlace::Work, TourPlace::Home, TourPlace::Terminal]
    );
}

fn names(values: &[Box<[u8]>]) -> Vec<&[u8]> {
    values.iter().map(Box::as_ref).collect()
}

fn utf8(bytes: &[u8]) -> &str {
    core::str::from_utf8(bytes).expect("authored text")
}

fn texts(values: &[Box<[u8]>]) -> Vec<&str> {
    values.iter().map(|value| utf8(value)).collect()
}

fn piece<'a>(seed: &'a Seed, name: &str) -> &'a SeedPiece {
    seed.pieces.iter().find(|piece| utf8(&piece.name) == name).expect(name)
}

#[test]
fn whiteboard_arrives_with_work_chats_and_a_brief() {
    use PieceState::{Asking, Checking, Ended, Landed, Running, Waiting};
    let play = load().expect("Whiteboard");
    let seed = play.arrival();
    let mut in_flight = Vec::new();
    let mut landed = Vec::new();
    let mut questions = Vec::new();
    for row in &seed.pieces {
        match &row.state {
            Checking { .. } | Running => in_flight.push(utf8(&row.title)),
            Asking { .. } => questions.push(utf8(&row.title)),
            Landed { .. } if !row.name.contains(&b'/') => landed.push(utf8(&row.title)),
            Waiting | Landed { .. } | Ended { .. } => (),
        }
        assert!(row.conversation.is_empty());
    }
    assert_eq!(in_flight, ["Offline mode", "Add Japanese translations", "Fix cursor jitter at high zoom"]);
    assert_eq!(questions, ["Merge edits made offline on reconnect"]);
    assert_eq!(
        landed,
        [
            "Export a board as SVG",
            "Show who's viewing a board",
            "Undo across reconnects",
            "Bump dependencies",
            "Queue edits while offline",
            "Keep boards in the browser's storage",
            "Reconnect with backoff",
        ]
    );
    let expected = [
        ("Bump dependencies", "dependencies"),
        ("Plan offline mode", "offline"),
        ("Add Japanese translations", "japanese"),
    ];
    assert_eq!(seed.chats.len(), expected.len());
    for (chat, (request, work)) in seed.chats.iter().zip(expected) {
        assert_eq!(utf8(&chat.words), request);
        assert!(chat.conversation.is_empty());
        assert_eq!(chat.kind, ChatKind::Copy);
        let row = piece(seed, work);
        let offer = chat.offer.as_ref().expect("copy chat offers its work");
        assert!(offer.accepted);
        assert_eq!(offer.title, row.title);
        assert_eq!(offer.way, row.way);
        assert_eq!(row.requester, Requester::Chat(chat.name.clone()));
    }
    let role = seed.triager.as_ref().expect("standing Triager");
    assert_eq!(utf8(&role.name), "triager");
    assert_eq!(
        utf8(&role.now),
        "#12: started the cursor jitter fix.\n#13 PDF export and #14 board sorting are left for you."
    );
    assert!(role.conversation.is_empty());
    assert_eq!(piece(seed, "cursor").requester, Requester::Triager);
    assert_eq!(utf8(&piece(seed, "japanese").way), "land");
    assert_eq!(piece(seed, "offline-peers").state, Waiting);
    assert_eq!(texts(&piece(seed, "offline-peers").after), ["conflict"]);
    let conflict = piece(seed, "conflict");
    assert_eq!(conflict.requester, Requester::Piece(Box::from(b"offline".as_slice())));
    let Asking { question, choices, .. } = &conflict.state else { panic!("conflict is asking") };
    assert_eq!(
        utf8(question),
        "Two people moved the same shape while offline: keep the last move, or keep both and flag it?"
    );
    assert_eq!(texts(choices), ["Keep the last move", "Keep both and flag it"]);
    let brief = seed.brief.as_ref().expect("Home brief");
    assert_eq!(
        utf8(&brief.points),
        "- 7 landed today, Offline mode is three fifths done, and one question waits for you."
    );
}

#[test]
fn whiteboard_expands_the_agents_and_changes_its_ways_reached() {
    use PieceState::{Ended, Landed};
    let play = load().expect("Whiteboard");
    let seed = play.arrival();
    assert_eq!(seed.pieces.len(), 25);
    for (goal, path) in [
        ("svg", "client/src/ui/export.ts"),
        ("undo", "client/src/sync/undo.ts"),
        ("queue", "client/src/sync/queue.ts"),
        ("storage", "client/src/sync/offline.ts"),
        ("backoff", "client/src/sync/retry.ts"),
    ] {
        let parent = piece(seed, goal);
        let Landed { files, report: Some(report) } = &parent.state else { panic!("landed goal reports") };
        assert!(files.is_empty());
        assert!(!report.is_empty());
        let change = piece(seed, &format!("{goal}/change"));
        assert_eq!(utf8(&change.way), "change");
        let Landed { files, report: None } = &change.state else { panic!("goal's change has landed") };
        let [file] = files.as_ref() else { panic!("one file per goal's change") };
        assert_eq!(utf8(&file.path), path);
        child(seed, parent, change);
        let build = piece(seed, &format!("{goal}/change/build"));
        assert_eq!(build.state, Ended { result: SeedResult::Change });
        child(seed, change, build);
    }
    for name in ["viewers", "cursor"] {
        let build = piece(seed, &format!("{name}/build"));
        assert_eq!(utf8(&build.way), "build");
        assert_eq!(build.state, Ended { result: SeedResult::Change });
        child(seed, piece(seed, name), build);
    }
    let review = piece(seed, "viewers/review");
    assert_eq!(utf8(&review.way), "review");
    assert_eq!(
        review.state,
        Ended { result: SeedResult::Approved { words: Box::from(b"The change is ready at this head.".as_slice()) } }
    );
    child(seed, piece(seed, "viewers"), review);
}

fn child(seed: &Seed, parent: &SeedPiece, child: &SeedPiece) {
    assert_eq!(child.requester, Requester::Piece(parent.name.clone()));
    let names: Vec<_> = seed.pieces.iter().map(|row| row.name.as_ref()).collect();
    assert!(
        names.iter().position(|name| *name == parent.name.as_ref())
            < names.iter().position(|name| *name == child.name.as_ref())
    );
    assert!(parent.times.created >= child.times.created);
    assert!(child.times.created >= child.times.activity);
    assert!(child.times.activity >= parent.times.activity);
}

fn screenplay() -> Value {
    serde_json::from_slice(WHITEBOARD).expect("screenplay JSON")
}

fn refuse(screenplay: &Value, member: &str) {
    let Err(refusal) = expand(&serde_json::to_vec(screenplay).expect("mutated screenplay")) else {
        panic!("refusal expected at {member}");
    };
    assert!(refusal.line().starts_with(member.as_bytes()), "{member}: {refusal:?}");
}

fn mutations(cases: &[(&str, Value, &str)]) {
    for (pointer, replacement, problem) in cases {
        let mut screenplay = screenplay();
        *screenplay.pointer_mut(pointer).expect("a member to mutate") = replacement.clone();
        refuse(&screenplay, problem);
    }
}

#[test]
fn whiteboard_rejects_unbound_names_and_dependencies() {
    mutations(&[
        ("/chats/0/offer", json!("missing"), "chats[0].offer:"),
        ("/work/0/name", json!("svg/change"), "work[0].name:"),
        ("/chats/0/name", json!("svg"), "chats[0].name:"),
        ("/work/2/after/0", json!("missing"), "work[2].after:"),
        ("/work/15/after/0", json!("resolve"), "work[15].after:"),
    ]);
}

#[test]
fn whiteboard_rejects_look_lists_past_three_and_unbound_places() {
    mutations(&[
        (
            "/tours/0/steps/1/panel/waiting_look/0/at",
            json!("/chats/212"),
            "tours[0].steps[1].panel.waiting_look[0].at:",
        ),
        (
            "/tours/0/steps/1/panel/waiting_look",
            json!(vec![json!({"at":"chat","words":"the reads"}); 4]),
            "tours[0].steps[1].panel.waiting_look:",
        ),
    ]);
}

#[test]
fn whiteboard_rejects_states_a_piece_cannot_have_reached() {
    mutations(&[
        ("/work/1/at/state", json!("running"), "work[1].at.state:"),
        (
            "/work/3/at",
            json!({"state":"landed", "created":900, "activity":570, "reviewed":true}),
            "work[3].at.reviewed:",
        ),
        ("/work/9/after", json!([]), "work[9].after:"),
        ("/work/9/after/0", json!("backoff"), "work[9].after:"),
        ("/work/0/at/activity", json!(580), "work[2].after:"),
    ]);
    let mut screenplay = screenplay();
    let unresolved = screenplay["work"][8]["question"].clone();
    let goal = screenplay["work"][0].as_object_mut().expect("goal record");
    goal.remove("change").expect("goal's direct route");
    goal.insert("question".to_owned(), unresolved);
    refuse(&screenplay, "work[0].at.state:");
}

#[test]
fn whiteboard_rejects_times_outside_the_life_of_work() {
    mutations(&[
        ("/work/0/at/activity", json!(981), "work[0].at.activity:"),
        ("/work/5/at/created", json!(861), "work[5].at:"),
        ("/work/8/at/activity", json!(19), "work[8].at:"),
        ("/work/1/at/activity", json!(958), "work[1].at.activity:"),
    ]);
}

#[test]
fn whiteboard_rejects_ci_states_the_repository_cannot_reach() {
    let stall = temper_engine_service_vocabulary::limits::stock().forge.change_policy.stall;
    let beyond = stall
        .as_nanos()
        .checked_div(1_000_000_000)
        .expect("nanoseconds per second")
        .checked_add(1)
        .expect("one second past the stall");
    mutations(&[
        ("/work/10/at/checks", json!([{"context":"lint","left":53}]), "work[10].at.checks:"),
        ("/work/10/at/checks/0/context", json!("unit"), "work[10].at.checks[0].context:"),
        ("/work/10/at/checks/0/ago", json!(61), "work[10].at.checks[0]:"),
        ("/work/10/at/checks/0", json!({"context":"lint"}), "work[10].at.checks[0]:"),
        ("/work/10/at/checks/2", json!({"context":"e2e","left":1}), "work[10].at.checks[2]:"),
        ("/work/10/at/checks/2", json!({"context":"e2e","ago":0}), "work[10].at.checks[2]:"),
        ("/work/10/at/checks/1/left", json!(beyond), "work[10].at.checks[1].left:"),
    ]);
}

#[test]
fn whiteboard_checks_the_expanded_forge_document_bound() {
    const ROLE_FILES: usize = 2; // Expansion appends the role and its charter.
    let mut screenplay = screenplay();
    let tree = screenplay["tree"].as_array_mut().expect("tree");
    let limit = usize::try_from(forge::limits().limits.files).expect("file limit fits") - ROLE_FILES;
    for i in tree.len()..limit {
        tree.push(json!({"path":format!("extra-{i}"),"content":"More files."}));
    }
    expand(&serde_json::to_vec(&screenplay).expect("full tree")).expect("the forge admits its limit");
    screenplay["tree"].as_array_mut().expect("tree").push(json!({"path":"excess","content":"One file too many."}));
    refuse(&screenplay, "repositories[0].tree:");
}

#[test]
fn whiteboard_leaves_minutes_of_ci_on_the_two_in_flight_heads() {
    use SeedCheck::{Blocked, Passed, Running};
    let play = load().expect("Whiteboard");
    let doc = play.forge("127.0.0.1:0".parse().expect("loopback"), b"/whiteboard/admin-token").expect("forge");
    let Some(forge::Ci::Sequence { head_pace, .. }) = &doc.repositories().first().expect("Whiteboard repository").ci
    else {
        panic!("CI sequence")
    };
    for (name, expected, window) in [
        ("cursor", vec![Running { left: Duration::from_secs(151) }, Blocked, Blocked], 150..=180),
        (
            "japanese",
            vec![Passed { ago: Duration::from_secs(5) }, Running { left: Duration::from_secs(103) }, Blocked],
            60..=120,
        ),
    ] {
        let PieceState::Checking { files, checks } = &piece(play.arrival(), name).state else { panic!("pending CI") };
        assert_eq!(checks.as_ref(), expected);
        let pace = head_pace
            .iter()
            .find(|pace| files.iter().any(|file| file.path == pace.path))
            .expect("the head has a pace rule");
        let mut min = Duration::ZERO;
        let mut max = Duration::ZERO;
        for check in checks {
            let (lo, hi) = match check {
                Passed { .. } => (Duration::ZERO, Duration::ZERO),
                Running { left } => (*left, *left),
                Blocked => (pace.min, pace.max),
            };
            min = min.saturating_add(lo);
            max = max.saturating_add(hi);
        }
        let start = Duration::from_secs(*window.start());
        let end = Duration::from_secs(*window.end());
        assert!(start <= min && max <= end, "{name}: {min:?}..={max:?} is outside {window:?} seconds");
    }
}

#[test]
#[ignore = "host timing diagnostic, run by name"]
#[expect(clippy::print_stderr, reason = "named timing diagnostic reports its wall reading")]
fn expansion_timing() {
    let start = std::time::Instant::now();
    let play = load().expect("Whiteboard");
    let elapsed = start.elapsed().as_nanos();
    core::hint::black_box(play);
    eprintln!("timing expansion: wall_ns={elapsed}");
}

fn chat_brief(request: &str) -> String {
    format!(
        "Work with your person on the code in your own copy.\n\n## Task\n\n{request}\n[This task: 88, in project 71]\n[Requested by person 42, Val]\n\n## Exit offers\n\nland, change, goal and milestone\n"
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
    let credit = "Task 97, spec revision 0\nState: active\nDependencies:\nAnswer target 97, question 273 answerer task 88, activity 5\nWords from 0:";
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
    let carded = "Ask: your words say Asks: always. Your question waits for your person as task 303; once they answer, answer question 273 with `message`, in the answer form.";
    one(&step(doc, &chat, &[carded], toured), b"wait");
    for (answer, policy) in choices {
        let result = format!("Result from task 303:\n{answer}\nA private note for the chat only.");
        let history = vec![user(&received), user(credit), user(carded), previous(), user(&result)];
        let relayed = one(&reply(doc, &chat, history, toured), b"message");
        assert_eq!(relayed["target"], 97);
        assert_eq!(relayed["question"], 273);
        assert_eq!(relayed["form"], "answer");
        let words = relayed["words"].as_str().expect("the chat's answer");
        assert_eq!(words, format!("{answer}\n\nUse that policy in the change for this goal."));
        let build = one(&reply(doc, &goal, vec![user(words)], toured), b"start");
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
    let status = "Since the last brief: 0 hours; 7 pieces of work landed into main.\nLandings, newest first:\n";
    for (facts, expected) in [
        ("Open findings: none\n", source.arrival.brief.as_ref().expect("brief").points.as_ref()),
        (
            "Milestones:\n- Comments on boards: ended at 1970-01-01T00:02Z; 3 of 4 goals done, 1 failed\nOpen findings: none\n",
            source.arrival.brief.as_ref().expect("brief").points.as_ref(),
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
fn whiteboard_ask_temper_answers_its_suggested_questions() {
    let doc = document(&load().expect("Whiteboard"));
    let source = super::source::read(WHITEBOARD).expect("source");
    let system = "You are temper; you explain how work runs.";
    let otherwise = utf8(&source.otherwise);
    for (question, starts_with) in [
        ("Briefly, how does temper work, from my ask to main?", "You ask in a chat."),
        (
            "What can I configure through you, and what is set in whiteboard's .temper/ files instead?",
            "How whiteboard's work runs lives in its .temper/ files",
        ),
    ] {
        // Requester-ended runs send the Task section as user text, not system text.
        let opening = task_brief("", question);
        let answer = reply(&doc, system, vec![user(&opening)], false);
        let [m::Part::Text { text: words }] = answer.parts.as_ref() else { panic!("one text block: {answer:?}") };
        let words = utf8(words);
        assert!(words.starts_with(starts_with), "{question}: {words}");
        assert_eq!(words.split("\n\n").count(), 3);
        assert_eq!(answer.finish, m::Finish::Stop);

        let said = m::Message { role: m::Role::Assistant, parts: answer.parts };
        let follow_up = reply(&doc, system, vec![user(&opening), said, user("What is on the agenda?")], true);
        assert_eq!(text(&follow_up), otherwise);
    }
    let unknown = task_brief("", "What is on the agenda?");
    assert_eq!(text(&reply(&doc, system, vec![user(&unknown)], true)), otherwise);
}

#[test]
fn whiteboard_copy_chat_uses_the_plain_task_cue_on_follow_up() {
    let doc = document(&load().expect("Whiteboard"));
    let brief = chat_brief("Add Japanese translations");
    let reply = reply(
        &doc,
        &brief,
        vec![
            previous_calls(0, 1),
            receipts_at(0, &["Offer 1, way `land`"]),
            user("Change 27 landed at e8d7da001b0181d6000000000000001700000000"),
            user("How did that landing go?"),
        ],
        false,
    );
    assert_eq!(text(&reply), "Japanese board labels landed on main.");
}

#[test]
fn whiteboard_second_triager_wake_updates_now_without_starting_again() {
    let story = load().expect("story");
    let doc = document(&story);
    let system = "You are the project's triager.";
    // Standing runs send the complete Task section as user text, not system text.
    let mut opening = task_brief("", utf8(&story.arrival().triager.as_ref().unwrap().words));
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
            opening.push_str("\n## Now\n\nNote 31, revision 7, written at 123 ns since Unix epoch.\n#12: started the cursor jitter fix.\n\n## Notes\n\n31 r7: now\n");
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
fn the_laying_host_and_peer_share_whiteboards_seed() {
    let screenplay = load().expect("Whiteboard screenplay");
    let document = forge_document(&screenplay);
    let (domain, config) = document.seed_domain(FORGE_SEED);
    let token = crate::credential::credential(FORGE_SEED, crate::credential::ADMIN_TOKEN);
    let (_peer, shared) = forge::peer(&document, &token, FORGE_SEED).expect("ordinary forge peer");
    let peer = shared.borrow();
    assert_eq!(config, peer.config);
    assert_eq!(domain.metadata(REPO).expect("seed repository"), peer.domain.metadata(REPO).expect("peer repository"));
    assert_eq!(domain.branch(REPO, MAIN), Some(1));
    assert_eq!(domain.branch(REPO, MAIN), peer.domain.branch(REPO, MAIN));
    // Whiteboard's issues precede any laid pull requests.
    for number in [12, 13, 14] {
        let query = f::Read::Item { number, after: 0, since: None };
        let issue = domain.inspect(&config, REPO, &query).expect("seed issue");
        assert_eq!(issue, peer.domain.inspect(&peer.config, REPO, &query).expect("peer issue"));
    }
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
    sequence(&mut forge, &mut env, head, f::Check::Passed, 3_000..=5_000);
}

#[test]
fn whiteboard_pair_update_keeps_its_pace_after_a_milestone_edit() {
    let (mut forge, mut env, head) = update_with_main(
        (b"client/src/shapes/drag.ts", b"export const dragX = (pointer: number) => pointer;\n"),
        (b"client/src/sync/comments.ts", b"export const threads = new Map();\n"),
    );
    sequence(&mut forge, &mut env, head, f::Check::Passed, 3_000..=5_000);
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
const PINS_PACE_MS: core::ops::RangeInclusive<u64> = 1_500..=2_500;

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
