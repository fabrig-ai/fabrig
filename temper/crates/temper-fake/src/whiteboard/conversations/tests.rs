//! The focused data check: decode the seed as a worker would and replay it through a fresh fake.
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "ordinary test notation and decoded transcript assertions"
)]
use super::*;
use crate::whiteboard::{
    load,
    tests::{document, seeded},
};
use serde_json::Value;
use skein_fake_forge_domain::{Config, Domain, commit_count};
use skein_fake_llm_domain::{self as fake, api as m};
use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};
use smith_domain::session::llm as smith;
use smith_protocol_translate::Endpoints;
use smith_transcript::v8::{self as wire, Record};
use temper_engine_domain_settings::playground::laying;

const REPO: &[u8] = b"playground/whiteboard";

struct Fixture {
    story: Screenplay,
    numbers: Numbers,
    forged: Forged,
    forge: Domain,
    model: Model,
}

impl Fixture {
    fn new() -> Self {
        let story = load().expect("Whiteboard expansion");
        let deployment = Counters::bootstrap([0; 16], Budgets::On).deployment();
        let numbers = laying::number(story.arrival(), &deployment);
        let forge = seeded(&story);
        let env = Env::<Config> { now: Time::ZERO, wall: Wall::EPOCH, limits: forge.config };
        let mut forge = forge.domain;
        let forged =
            crate::laid::forge(&mut forge, &env, REPO, story.arrival(), &numbers).expect("lay Whiteboard's forge");
        let model = Model {
            endpoint: b"demo-endpoint".as_slice().into(),
            name: b"demo".as_slice().into(),
            dialect: 1,
            account: Some(0),
            affinity: [7; 16],
        };
        Self { story, numbers, forged, forge, model }
    }

    fn render(&self) -> Seed {
        self.story
            .conversations(self.story.arrival(), &self.numbers, &self.forged, &self.model)
            .unwrap_or_else(|why| panic!("{}", text(&why.line())))
    }

    fn task(&self, name: &str) -> u64 {
        self.numbers.task(name.as_bytes()).expect(name)
    }

    fn changed(&self, name: &str) -> &ForgedChange {
        changed(&self.forged, name.as_bytes()).expect(name)
    }

    fn file(&self, commit: Commit, path: &[u8]) -> Option<&[u8]> {
        let object = self.forge.object(commit_count(&commit).expect("fake commit")).expect("laid commit");
        object.tree.get(path).map(AsRef::as_ref)
    }
}

#[test]
fn turns_decode_and_replay_through_the_shared_model_until_each_arrival_stop() {
    let fixture = Fixture::new();
    let seed = fixture.render();
    let mut replay = Replay::new(&fixture.story);
    let input = Inputs::new(&fixture);
    for chat in &seed.chats {
        let system = input.chat(chat);
        let opening = opening(&chat.conversation);
        match chat.kind {
            // smith-domain-run's prompt::opening sends the Task section in Open mode.
            ChatKind::AskTemper => {
                assert!(opening.starts_with(&[b"## Task\n\n".as_slice(), &chat.words, b"\n"].concat()));
                assert!(
                    text(&opening).contains(&format!("[This task: {}, in project 1]", fixture.task(text(&chat.name))))
                );
            }
            // The work way's copy conversation is finite; the Task is in its system text.
            ChatKind::Copy => assert_eq!(&*opening, BEGIN),
        }
        replay.check(&fixture.model, &system, &chat.conversation, &chat.name);
    }
    for (chat, ending) in
        [("slow-board-chat", "A compacted snapshot"), ("dependencies-chat", "The TypeScript update landed on main.")]
    {
        let last = last_assistant(chat_turns(&seed, chat));
        let [wire::Block::Text(speech)] = last.blocks.as_slice() else { panic!("{chat} ends with a text reply") };
        assert!(text(&speech.text).contains(ending), "{chat}: {speech:?}");
    }
    let last = last_assistant(chat_turns(&seed, "japanese-chat"));
    let [wire::Block::Text(speech), wire::Block::Call(wait)] = last.blocks.as_slice() else {
        panic!("japanese-chat announces the offer and waits")
    };
    let offer = fixture.numbers.offer(b"japanese-chat").expect("translation offer");
    assert_eq!(text(&speech.text), format!("Offer {offer} is ready to accept here."));
    assert_eq!(&*wait.name, b"wait");
    let last = last_assistant(chat_turns(&seed, "offline-chat"));
    let [wire::Block::Text(speech), wire::Block::Call(wait)] = last.blocks.as_slice() else {
        panic!("offline-chat tells the person and waits")
    };
    assert_eq!(&*speech.text, b"Your choice is waiting on Needs you.");
    assert_eq!(&*wait.name, b"wait");

    for agent in &seed.pieces {
        let expected = match &agent.state {
            PieceState::Landed { report: Some(_), .. } => Some("report"),
            PieceState::Ended { result: SeedResult::Change } => Some("change"),
            PieceState::Ended { result: SeedResult::Approved { .. } } => Some("verdict"),
            PieceState::Asking { .. } => Some("wait"),
            PieceState::Landed { report: None, .. }
            | PieceState::Checking { .. }
            | PieceState::Waiting
            | PieceState::Running => None,
        };
        let Some(expected) = expected else {
            assert!(agent.conversation.is_empty(), "{} did not run", text(&agent.name));
            continue;
        };
        assert_eq!(&*opening(&agent.conversation), BEGIN, "{}", text(&agent.name));
        let system = input.piece(agent);
        replay.check(&fixture.model, &system, &agent.conversation, &agent.name);
        if expected == "wait" {
            assert_wait(&agent.conversation);
        } else {
            let last = last_assistant(&agent.conversation);
            let [wire::Block::Call(finish)] = last.blocks.as_slice() else { panic!("{} finishes", text(&agent.name)) };
            assert_eq!(&*finish.name, b"finish");
            let arguments = json(finish);
            assert_eq!(arguments["form"], expected, "{}", text(&agent.name));
            match &agent.state {
                PieceState::Landed { report: Some(words), .. } => assert_eq!(arguments["text"], text(words)),
                PieceState::Ended { result: SeedResult::Approved { words } } => {
                    assert_eq!(&*agent.name, b"viewers/review");
                    assert_eq!(arguments["label"], "1");
                    assert_eq!(arguments["text"], text(words));
                }
                PieceState::Landed { report: None, .. }
                | PieceState::Ended { result: SeedResult::Change }
                | PieceState::Asking { .. }
                | PieceState::Waiting
                | PieceState::Running
                | PieceState::Checking { .. } => {}
            }
        }
    }
    let triager = seed.triager.as_ref().expect("Triager at arrival");
    let opening = opening(&triager.conversation);
    assert!(opening.starts_with(&[b"## Task\n\n".as_slice(), &triager.words, b"\n"].concat()));
    assert!(text(&opening).contains("\nWays: change\n"));
    replay.check(&fixture.model, b"", &triager.conversation, &triager.name);
    assert_wait(&triager.conversation);
}

#[test]
fn tool_results_and_news_name_the_laid_tasks_notes_offers_and_commits() {
    let fixture = Fixture::new();
    let seed = fixture.render();
    let note = |name: &[u8]| fixture.numbers.note(name).expect("laid note");
    assert_eq!(fixture.numbers.conversation_site(), None);

    // temper-engine-smith/src/answers.rs: CallAnswer::Delegated, CallAnswer::Sent, note_written.
    let conflict = &agent(&seed, "conflict").conversation;
    let question = fixture.numbers.question(b"conflict").expect("laid question");
    assert_eq!(said(conflict, "message"), format!("Message {question} sent"));
    assert_eq!(json(&call(conflict, "message"))["target"], fixture.task("offline"));
    for (goal, child) in [
        ("svg", "svg/change"),
        ("undo", "undo/change"),
        ("queue", "queue/change"),
        ("storage", "storage/change"),
        ("backoff", "backoff/change"),
    ] {
        let turns = &agent(&seed, goal).conversation;
        assert_eq!(said(turns, "start"), format!("Delegated tasks: {}", fixture.task(child)), "{goal}");
        assert_eq!(
            said(turns, "note"),
            format!("Note {} revision 1 written · 1 lines", note(goal.as_bytes())),
            "{goal}"
        );
        let scope = json(&call(turns, "note"))["scope"].clone();
        assert_eq!(scope["goal"], fixture.task(goal));
        assert_eq!(scope["project"], 1_u32); // First project path without at_site.
        // temper-engine-domain-translate/src/inbox.rs: inbox_words for Result.
        let merge = fixture.changed(child).merge.expect("landed child change");
        assert!(user_words(turns).contains(&format!(
            "Result from task {}:\n{}",
            fixture.task(child),
            text(&commit_text(&merge))
        )));
    }
    let triager = &seed.triager.as_ref().expect("Triager").conversation;
    assert_eq!(said(triager, "start"), format!("Delegated tasks: {}", fixture.task("cursor")));
    assert_eq!(said(triager, "note"), format!("Note {} revision 1 written · 2 lines", note(b"triager")));
    let now = json(&call(triager, "note"));
    assert_eq!(now["headline"], "#12: started the cursor jitter fix.");
    assert_eq!(now["scope"]["goal"], fixture.task("triager"));
    assert_eq!(now["scope"]["project"], 1_u32);

    // temper-worker-domain/src/smith_delivery.rs: offer_text, detached/no branch.
    let dependencies = fixture.changed("dependencies");
    let japanese = fixture.changed("japanese");
    for (chat, way, head) in [
        ("dependencies-chat", "land", dependencies.head),
        ("offline-chat", "milestone", fixture.forged.home),
        ("japanese-chat", "land", japanese.head),
    ] {
        let offer = fixture.numbers.offer(chat.as_bytes()).expect("numbered offer");
        let turns = chat_turns(&seed, chat);
        assert_eq!(
            said(turns, "deliver"),
            format!(
                "offer {offer}, way `{way}`, at {}; your checkout stays detached, as expected",
                text(&commit_text(&head))
            )
        );
        assert!(fixture.forge.object(commit_count(&head).expect("fake commit")).is_some());
    }
    // temper-engine-domain-translate/src/copy_news.rs: landed, with the receiving task
    // as sender (jig-domain-core/src/effects/connector.rs: connector_news).
    let landing_prefix = text(&commit_text(&dependencies.merge.expect("dependencies landed")))[..12].to_owned();
    assert!(user_words(chat_turns(&seed, "dependencies-chat")).contains(&format!(
        "{}: Your work landed: task {}, `Bump dependencies`, into main at {landing_prefix}",
        fixture.task("dependencies-chat"),
        fixture.task("dependencies")
    )));
    assert!(!user_words(chat_turns(&seed, "japanese-chat")).contains("Your work landed:"));
    // temper-engine-domain-translate/src/inbox.rs: inbox_words for a passed Question.
    let offline = chat_turns(&seed, "offline-chat");
    let PieceState::Asking { question: words, choices, .. } = &agent(&seed, "conflict").state else {
        panic!("conflict has a question and choices")
    };
    assert!(user_words(offline).contains(&format!(
        "Question from task {} (passed from task {}):\n{}\nChoice: {}\nChoice: {}",
        fixture.task("conflict"),
        fixture.task("offline"),
        text(words),
        text(&choices[0]),
        text(&choices[1]),
    )));
    // temper-engine-smith/src/answers.rs: task_read_questions and decided_feedback.
    assert!(said(offline, "read_task").contains(&format!(
        "Answer target {}, question {question} answerer task {}",
        fixture.task("conflict"),
        fixture.task("offline-chat"),
    )));
    assert_eq!(json(&call(offline, "decided"))["answers"], question);
    let card = fixture.numbers.card(b"conflict").expect("laid card");
    assert!(said(offline, "decided").contains(&format!("waits for your person as task {card}")));

    assert_files_at_their_commits(&fixture, &seed);
}

fn assert_files_at_their_commits(fixture: &Fixture, seed: &Seed) {
    let dependencies = fixture.changed("dependencies");
    let japanese = fixture.changed("japanese");
    // Smith's workspace read/written outcomes (smith-protocol-llm/src/render.rs).
    for (chat, path, base) in [
        ("dependencies-chat", b"package.json".as_slice(), dependencies.base),
        ("offline-chat", b"docs/offline.md", fixture.forged.home),
        ("japanese-chat", b"client/src/i18n/en.json", japanese.base),
    ] {
        let turns = chat_turns(seed, chat);
        let result = receipt(turns, "read");
        let wire::Returned::Outcome(outcome) = result else { panic!("typed file outcome for {chat}") };
        let wire::Outcome::Read(read) = &outcome.value else { panic!("read outcome for {chat}") };
        assert_eq!(Some(read.content.as_ref()), fixture.file(base, path), "{chat} sees its pre-edit checkout");
    }
    let package = b"package.json";
    assert_ne!(fixture.file(dependencies.base, package), fixture.file(dependencies.head, package));
    for (chat, created) in [("dependencies-chat", false), ("offline-chat", true), ("japanese-chat", true)] {
        let wire::Returned::Outcome(outcome) = receipt(chat_turns(seed, chat), "write") else { panic!("typed write") };
        assert_eq!(outcome.value, wire::Outcome::Written(wire::Written { created }), "{chat}");
    }
    // temper-engine-smith/src/answers.rs: forge_answer_at PullFiles -> file_text.
    let viewers = fixture.changed("viewers");
    let review = &agent(seed, "viewers/review").conversation;
    let read = json(&call(review, "read_issues"));
    assert_eq!(read["what"], "pull_files");
    assert_eq!(read["number"], viewers.pull);
    assert_eq!(read["commit"], text(&commit_text(&viewers.head)));
    let path = b"client/src/ui/viewers.ts";
    let before = text(fixture.file(viewers.base, path).unwrap_or(b"[absent]"));
    let after = text(fixture.file(viewers.head, path).expect("viewers change wrote the file"));
    assert!(said(review, "read_issues").contains(&format!("{}\n{before}\n->\n{after}", text(path))));
}

#[test]
fn a_parked_question_uses_the_fresh_choice_instead_of_asking_again() {
    let fixture = Fixture::new();
    let seed = fixture.render();
    let conflict = agent(&seed, "conflict");
    let frames = &conflict.conversation;
    let mut replay = Replay::new(&fixture.story);
    let system = Inputs::new(&fixture).piece(conflict);
    let mut history = frames.iter().flat_map(|frame| model_messages(frame)).collect::<Vec<_>>();
    let last = last_assistant(frames);
    let [wire::Block::Call(wait)] = last.blocks.as_slice() else { panic!("wait is the only outstanding call") };
    assert_eq!(&*wait.name, b"wait");
    let PieceState::Asking { choices, .. } = &conflict.state else { panic!("conflict waits on its question") };
    let answer = choices.get(1).expect("keep both");
    history.push(m::Message {
        role: m::Role::User,
        parts: Box::new([
            Part::ToolOutput {
                id: wait.id.clone(),
                output: b"Messages arrived. Read them before continuing.".as_slice().into(),
                is_error: false,
            },
            Part::Text { text: answer.clone() },
        ]),
    });
    let answer = replay.pick(&fixture.model, &system, &history);
    let [Part::ToolCall { name, arguments, .. }] = answer.parts.as_ref() else { panic!("one start: {answer:?}") };
    assert_eq!(&**name, b"start");
    let arguments: Value = serde_json::from_slice(arguments).expect("start JSON");
    assert!(arguments["words"].as_str().expect("child spec").contains("Chosen policy: keep-both"));
}

#[test]
#[ignore = "host timing diagnostic, run by name"]
#[expect(clippy::print_stderr, reason = "named timing diagnostic reports its wall reading")]
fn conversations_timing() {
    let fixture = Fixture::new();
    let start = std::time::Instant::now();
    let seed = fixture.render();
    let elapsed = start.elapsed().as_nanos();
    core::hint::black_box(seed);
    eprintln!("timing conversations: wall_ns={elapsed}");
}

// Query-only brief projections are never persisted. Independently feed the
// decoded conversation and the same projection to the standalone fake domain.
struct Inputs<'a> {
    fixture: &'a Fixture,
    files: Files,
}
impl<'a> Inputs<'a> {
    fn new(fixture: &'a Fixture) -> Self {
        let files =
            Files::new(fixture.story.arrival(), &fixture.forged, &fixture.story.repository).expect("forge facts");
        Self { fixture, files }
    }
    fn chat(&self, chat: &SeedChat) -> Box<[u8]> {
        let f = self.fixture;
        chat_scene(f.story.arrival(), chat, &f.numbers, &f.forged, fixture_site(), &f.story.repository.landing)
            .expect("chat inputs")
            .system
    }
    fn piece(&self, agent: &SeedPiece) -> Box<[u8]> {
        let f = self.fixture;
        match &agent.state {
            PieceState::Ended { result } => {
                change_scene(f.story.arrival(), agent, result, &f.numbers, &f.forged, &self.files, fixture_site())
            }
            PieceState::Asking { .. }
            | PieceState::Landed { .. }
            | PieceState::Waiting
            | PieceState::Running
            | PieceState::Checking { .. } => {
                goal_scene(f.story.arrival(), agent, &f.numbers, &f.forged, fixture_site())
            }
        }
        .expect("agent inputs")
        .system
    }
}

struct Replay {
    fake: fake::Domain,
    env: Env<fake::Config>,
}
impl Replay {
    fn new(story: &Screenplay) -> Self {
        let document = document(story);
        Self {
            fake: document.domain(crate::backends::SEED),
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits: document.limits() },
        }
    }

    fn pick(&mut self, model: &Model, system: &[u8], history: &[m::Message]) -> m::Answer {
        let query = m::Query {
            credential: model.account,
            model: model.name.clone(),
            system: system.into(),
            messages: history.into(),
            tools: Box::new([]),
            choice: m::ToolChoice::None,
            max_tokens: self.env.limits.answer_tokens,
            caching: m::Caching::Unscoped,
        };
        let mut out = Queue::uncapped();
        fake::step(
            &mut self.fake,
            &self.env,
            fake::Event::Call { call: Token::new(1), reply_to: ReplyTo::new(Token::new(2)), query },
            &mut out,
        );
        if let Some(at) = self.fake.next_deadline() {
            self.env.now = at;
            fake::fire(&mut self.fake, &self.env, &mut out);
        }
        let Some(fake::Request::Reply { result, .. }) = out.pop() else { panic!("complete answer") };
        self.fake.reclaim();
        result.expect("the shared fake accepts the decoded transcript prefix")
    }

    fn check(&mut self, model: &Model, system: &[u8], frames: &Conversation, name: &[u8]) {
        assert!(!frames.is_empty(), "{} has a conversation", text(name));
        let mut history = Vec::new();
        for (index, frame) in frames.iter().enumerate() {
            let turn = decode(frame);
            assert_eq!(
                turn.place,
                u32::try_from(index.checked_add(1).expect("bounded turn number")).expect("turn index")
            );
            assert!(turn.system.is_none());
            assert_eq!(turn.opening.is_some(), index == 0);
            if let Some(opening) = turn.opening {
                assert_eq!(opening.backend, wire::Backend::Direct);
                assert_eq!(opening.account, model.account);
                assert_eq!(opening.affinity.key, model.affinity);
            }
            assert_eq!(turn.endpoint, model.endpoint);
            assert_eq!(turn.model, model.name);
            assert_eq!(turn.dialect, model.dialect);
            let [user, assistant] = model_messages(frame);
            assert_eq!(user.role, m::Role::User);
            assert_eq!(assistant.role, m::Role::Assistant);
            history.push(user);
            let picked = self.pick(model, system, &history);
            assert_eq!(assistant.parts, picked.parts, "{} turn {}", text(name), turn.place);
            history.push(assistant);
        }
    }
}

fn model_messages(frame: &[u8]) -> [m::Message; 2] {
    let place = decode(frame).place;
    let endpoints = Endpoints::new(List::with_capacity(0));
    let turn = smith_protocol_translate::decode_turn(frame, place, &wire::CEILINGS, &endpoints)
        .expect("Smith decodes the wire turn");
    let [user, assistant] = turn.messages.into_vec().try_into().expect("one fresh user message, then one assistant");
    [model_message(user), model_message(assistant)]
}

fn model_message(message: smith::Message) -> m::Message {
    let parts: Vec<_> = message
        .content
        .into_iter()
        .map(|block| match block {
            smith::Block::Text { text, .. } => Part::Text { text },
            smith::Block::ToolCall(call) => Part::ToolCall { id: call.id, name: call.name, arguments: call.input },
            smith::Block::ToolResult { id, result } => {
                let (output, is_error) = match result {
                    smith::Returned::Text { text, error, .. } => (text, error),
                    smith::Returned::Owned { outcome } => smith_protocol_llm::render_outcome(
                        &outcome,
                        &smith_domain_tools::Namespace::One,
                        crate::ANSWER_BYTES,
                    )
                    .expect("render Smith workspace outcome"),
                    smith::Returned::Invalid { .. } | smith::Returned::NotRun { .. } | smith::Returned::Withdrawn => {
                        panic!("unsupported result {result:?}")
                    }
                };
                Part::ToolOutput { id, output, is_error }
            }
            smith::Block::Opaque { .. } | smith::Block::Refusal { .. } => panic!("unsupported block {block:?}"),
        })
        .collect();
    let role = match message.role {
        smith::Role::User => m::Role::User,
        smith::Role::Assistant => m::Role::Assistant,
    };
    m::Message { role, parts: parts.into_boxed_slice() }
}

fn decode(frame: &[u8]) -> wire::Turn {
    wire::Turn::decode(&wire::CEILINGS, &mut skein_lib::Reader::new(frame)).expect("v8 body")
}
fn text(bytes: &[u8]) -> &str {
    core::str::from_utf8(bytes).expect("UTF-8")
}
fn json(call: &wire::Call) -> Value {
    serde_json::from_slice(&call.input).expect("tool JSON")
}
fn agent<'a>(seed: &'a Seed, name: &str) -> &'a SeedPiece {
    piece(seed, name.as_bytes()).expect(name)
}
fn chat_turns<'a>(seed: &'a Seed, name: &str) -> &'a Conversation {
    &seed.chats.iter().find(|chat| chat.name.as_ref() == name.as_bytes()).expect(name).conversation
}
fn opening(turns: &Conversation) -> Box<[u8]> {
    let turn = decode(turns.first().expect("opening turn"));
    let first = turn.messages.get(0).expect("user opening");
    let [wire::Block::Text(text)] = first.blocks.as_slice() else { panic!("opening is one user text") };
    text.text.clone()
}
fn last_assistant(turns: &Conversation) -> wire::Message {
    decode(turns.last().expect("last turn")).messages.last().expect("assistant blocks").clone()
}
fn assert_wait(conversation: &Conversation) {
    let last = last_assistant(conversation);
    let [wire::Block::Call(wait)] = last.blocks.as_slice() else { panic!("one unanswered wait") };
    assert_eq!(&*wait.name, b"wait");
}
fn call(turns: &Conversation, name: &str) -> wire::Call {
    for frame in turns {
        let turn = decode(frame);
        for block in &turn.messages.last().expect("assistant").blocks {
            if let wire::Block::Call(call) = block
                && call.name.as_ref() == name.as_bytes()
            {
                return call.clone();
            }
        }
    }
    panic!("no {name} call")
}
fn receipt(turns: &Conversation, name: &str) -> wire::Returned {
    let id = call(turns, name).id;
    for frame in turns {
        let turn = decode(frame);
        for block in &turn.messages.get(0).expect("user").blocks {
            if let wire::Block::Result(got) = block
                && got.id == id
            {
                return got.returned.clone();
            }
        }
    }
    panic!("no result for {name}")
}
fn said(turns: &Conversation, name: &str) -> String {
    let wire::Returned::Said(said) = receipt(turns, name) else { panic!("{name} responds with text") };
    assert!(!said.error);
    text(&said.text).to_owned()
}
fn user_words(turns: &Conversation) -> String {
    let mut words = String::new();
    for frame in turns {
        let turn = decode(frame);
        for block in &turn.messages.get(0).expect("user").blocks {
            if let wire::Block::Text(words_part) = block {
                words.push_str(text(&words_part.text));
            }
        }
    }
    words
}
