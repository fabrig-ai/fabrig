use jig_client_kit::harness::{App, ClientId, Duty, Front};
use skein_lib::{Env, Queue, Time, Token, Wall};
use smith_domain_session::llm::{Block, Decoded, Message, Returned, Role, ToolCall};
use temper_client_domain::{
    Action, Event,
    pages::{
        Act,
        chat::{
            Chat,
            document::{Mode, NoteChange, NoteWrite},
        },
    },
};
use temper_client_world::{
    app::{Root, Temper},
    fixtures,
    front::Joint,
};

const CLIENT: ClientId = ClientId(0);
// A bounded pump window covers the client's request and watch continuations.
const ROUNDS: usize = 32;
// The joined front's seeded project and scripted worker.
const PROJECT: u32 = 1;
const WORKER: Token = Token::new(7);
// Two complete note exchanges, including their JSON inputs and rendered outcomes.
const NOTE_TURN_TEXT: u32 = 1024;
type Probe = (Root, Queue<temper_client_domain::Request>, Vec<Message>);
fn limits() -> temper_client_domain::Limits {
    let mut limits = fixtures::domain_limits();
    // Two complete note exchanges are carried together in the second turn.
    limits.client.domain.turn_text = NOTE_TURN_TEXT;
    limits.client.domain.long_text = NOTE_TURN_TEXT;
    limits
}
fn env() -> Env<temper_client_domain::Limits> {
    Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits() }
}
fn pump(front: &mut Joint, probe: &mut Probe) {
    pump_at(front, probe, &env());
}
fn pump_at(front: &mut Joint, probe: &mut Probe, env: &Env<temper_client_domain::Limits>) {
    for _ in 0..ROUNDS {
        Temper::take(&mut probe.0, env, &mut probe.1);
        while let Some(request) = probe.1.pop() {
            match Temper::duty(request) {
                Duty::Wire(request) => front.wire(CLIENT, env.now, env.wall, request),
                Duty::Show { address, .. } => Temper::step(&mut probe.0, env, Temper::went(address), &mut probe.1),
                _ => {}
            }
        }
        for (who, event) in front.poll(env.now, env.wall) {
            assert_eq!(who, CLIENT);
            front.received(who, &event);
            Temper::step(&mut probe.0, env, event, &mut probe.1);
        }
    }
}
fn opened() -> (Joint, u64, Probe) {
    opened_with_goal(false)
}
fn opened_with_goal(goal: bool) -> (Joint, u64, Probe) {
    let mut front = Joint::with_chat_draft(fixtures::SEED, limits());
    let task = if goal {
        fixtures::adopt_change_repository(&mut front);
        let intent = front.engine.chat_ask(PROJECT, b"Write beside us");
        let project = intent.project();
        let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
            intent.ops.into_boxed().into_iter().next()
        else {
            panic!("chat")
        };
        // Leave 400 of the fixture's 500 units for starting its goal.
        batch[0].budget = jig_domain_people::Budget::Named;
        batch[0].authority.spend = 100;
        front.engine.send(temper_engine_domain::Event::Party(temper_engine_domain::PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: skein_lib::ReplyTo::new(Token::new(901)),
                    sign_in: front.engine.session(),
                    key: [57; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Project(project),
                jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        front.engine.settle();
        front.engine.last_assignment().task
    } else {
        fixtures::chat(&mut front, b"Write beside us")
    };
    front.bind(CLIENT, fixtures::PARTY);
    let root = Root::Person(Box::new(temper_client_domain::unlinked(&limits(), fixtures::SEED)));
    let mut probe = (root, Queue::uncapped(), Vec::new());
    Temper::step(&mut probe.0, &env(), Temper::start(fixtures::chat_page(task), Vec::new(), 0), &mut probe.1);
    pump(&mut front, &mut probe);
    (front, task, probe)
}
fn chat(probe: &Probe) -> &Chat {
    probe.0.person().pages().chat().expect("chat page")
}
fn act(front: &mut Joint, probe: &mut Probe, act: Act) {
    Temper::step(&mut probe.0, &env(), Event::Act { action: Action::Pages(act) }.into(), &mut probe.1);
    pump(front, probe);
}
fn write(front: &mut Joint, task: u64, sequence: u32, previous: Option<NoteWrite>, body: &str, probe: &mut Probe) {
    let run = front.assignments.last().expect("running chat assignment").clone();
    assert_eq!(run.task, task);
    let previous =
        previous.map_or_else(String::new, |write| format!(",\"name\":{},\"recalled\":{}", write.note, write.revision));
    let input = format!(
        "{{\"scope\":{{\"kind\":\"goal\",\"project\":{PROJECT},\"goal\":{task}}},\"description\":\"Our draft\",\"body\":\"{}{previous}}}",
        body.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n") + "\""
    );
    // The real root decides NoteWritten and engine-smith renders its acknowledgement.
    let (words, failed) =
        temper_engine_domain_world::host_tool::host_tool(&mut front.engine, &run, sequence, b"note", input.as_bytes());
    assert!(!failed, "note write: {}", String::from_utf8_lossy(&words));
    let id = format!("note-{sequence}").into_bytes().into_boxed_slice();
    let mut turn = temper_worker_domain_world::protocol::session_turn(sequence, 0, 0, sequence == 1);
    probe.2.extend([
        Message {
            role: Role::Assistant,
            content: Box::new([Block::ToolCall(ToolCall {
                id: id.clone(),
                name: b"note".as_slice().into(),
                input: input.into_bytes().into_boxed_slice(),
                call: Decoded::Historical,
                replay: None,
            })]),
        },
        Message {
            role: Role::User,
            content: Box::new([Block::ToolResult {
                id,
                result: Returned::Text { text: words, error: false, replay: None },
            }]),
        },
    ]);
    turn.messages = probe.2.clone().into_boxed_slice();
    let body = smith_protocol_channel::encode_turn(
        &turn,
        &smith_transcript::CEILINGS,
        &temper_worker_domain_world::protocol::endpoints(),
    )
    .expect("note transcript");
    front.engine.send(temper_engine_domain_world::protocol::turn(
        WORKER,
        task,
        run.attempt,
        sequence,
        u64::from(sequence),
        None,
        &body,
    ));
    front.engine.settle();
}
#[test]
fn a_note_call_reads_the_document() {
    let (mut front, task, mut probe) = opened();
    write(&mut front, task, 1, None, "# Our draft\nFirst\n", &mut probe);
    pump(&mut front, &mut probe);
    assert!(front.note_reads >= 2);
    let chat = chat(&probe);
    let draft = chat.draft.as_ref().expect("the call triggered a document read");
    assert_eq!(draft.title.as_ref(), b"Our draft");
    assert_eq!(draft.body.as_ref(), b"# Our draft\nFirst\n");
    assert_eq!(
        chat.newest_write(),
        Some(NoteWrite { note: draft.note, revision: 1, change: NoteChange::First { lines: 2 } })
    );
}
#[test]
fn a_second_note_call_replaces_it() {
    let (mut front, task, mut probe) = opened();
    write(&mut front, task, 1, None, "# Our draft\nFirst\n", &mut probe);
    pump(&mut front, &mut probe);
    let first = chat(&probe).newest_write().expect("first write");
    write(&mut front, task, 2, Some(first), "# Our draft\nSecond\n", &mut probe);
    pump(&mut front, &mut probe);
    let chat = chat(&probe);
    let draft = chat.draft.as_ref().expect("document");
    assert_eq!((draft.note, draft.revision, draft.body.as_ref()), (first.note, 2, b"# Our draft\nSecond\n".as_slice()));
    assert_eq!(
        chat.newest_write(),
        Some(NoteWrite { note: first.note, revision: 2, change: NoteChange::Later { added: 1, removed: 1, first: 2 } })
    );
}
#[test]
fn a_refused_read_leaves_it() {
    let (mut front, task, mut probe) = opened();
    write(&mut front, task, 1, None, "# Our draft\nFirst\n", &mut probe);
    pump(&mut front, &mut probe);
    let first = chat(&probe).newest_write().expect("first write");
    let draft = chat(&probe).draft.clone();
    front.note_read_ends.push_back(jig_client::contract::ReadNone::Refused);
    write(&mut front, task, 2, Some(first), "# Our draft\nSecond\n", &mut probe);
    pump(&mut front, &mut probe);
    assert!(front.note_read_ends.is_empty(), "the read was refused");
    assert_eq!(chat(&probe).draft, draft);
    assert_eq!(chat(&probe).newest_write().expect("second write").revision, 2);
}
#[test]
fn a_chat_opened_again_starts_in_chat() {
    let (mut front, task, mut probe) = opened();
    act(&mut front, &mut probe, Act::Mode { mode: Mode::Draft });
    assert_eq!(chat(&probe).mode, Mode::Draft);
    for address in [fixtures::inbox(), fixtures::chat_page(task)] {
        Temper::step(
            &mut probe.0,
            &env(),
            Event::Went { place: temper_client_domain::Place::Address(address) }.into(),
            &mut probe.1,
        );
        pump(&mut front, &mut probe);
    }
    assert_eq!(chat(&probe).mode, Mode::Chat);
}

const GOAL_DRAFT_BODY: &str = "# Our draft\nFirst\nDraft: other.md\nChat: T99\n";

fn goal_from_document() -> (Joint, u64, u64, Probe) {
    let (mut front, task, mut probe) = opened_with_goal(true);
    write(&mut front, task, 1, None, GOAL_DRAFT_BODY, &mut probe);
    pump(&mut front, &mut probe);
    act(
        &mut front,
        &mut probe,
        Act::OpenStart { draft: Some(b"docs/design/draft/our-draft.md".as_slice().into()), chat: Some(task) },
    );
    assert!(probe.0.person().pages().start().is_some(), "the chat opens the shared sheet");
    act(&mut front, &mut probe, Act::StartGoal);
    let goal = probe.0.person().pages().task().expect("the goal page opens").number;
    (front, task, goal, probe)
}
#[test]
fn a_goal_starts_from_a_document() {
    let (mut front, task, goal, mut probe) = goal_from_document();
    let root = probe.0.person();
    let goal_row = front.engine.task(goal).expect("created goal");
    let expected = format!(
        "our-draft\nDraft: docs/design/draft/our-draft.md\nChat: T{task}\n\nImplement this draft. First commit it, as it stands, at docs/design/draft/our-draft.md.\n\n{GOAL_DRAFT_BODY}\n\nYou are a goal: the work your person asked for, yours to plan and to change; you start no goal but an advisor."
    );
    assert_eq!(goal_row.spec.words.as_ref(), expected.as_bytes());
    assert!(root.pages().start().is_none());
    assert_eq!(root.forge().goals_from(PROJECT, task).collect::<Vec<_>>(), [(goal, env().wall.as_nanos())]);
    assert!(root.pages().task().unwrap().document(root.client()).is_some());
    follow_draft(&mut front, &mut probe, "our-draft.md", task);
    pump(&mut front, &mut probe);
    let root = probe.0.person();
    let chat = root.pages().chat().unwrap();
    assert_eq!(chat.goal_from(root), Some((goal, env().wall.as_nanos())));
    assert_eq!(chat.goal_chip(root).expect("linked goal chip").task, goal);
    act(
        &mut front,
        &mut probe,
        Act::OpenStart { draft: Some(b"docs/design/draft/our-draft.md".as_slice().into()), chat: Some(task) },
    );
    assert!(probe.0.person().pages().start().is_none(), "a linked goal prevents another start");
}

fn follow_draft(front: &mut Joint, probe: &mut Probe, file: &str, chat: u64) {
    use skein_ui::Role;
    let (_, mut view) = Temper::new(fixtures::SEED);
    let mut patches = Queue::with_capacity(Temper::patch_limit(&view));
    Temper::build(&mut view, &probe.0, &mut patches);
    let nodes = Temper::tree(&view).nodes();
    let planning = format!("Planning from {file}: reading it and the designs it cites.");
    let headings = nodes
        .iter()
        .filter(|node| node.role == (Role::Heading { level: 1 }))
        .filter_map(|node| node.name.as_deref().map(String::from_utf8_lossy))
        .collect::<Vec<_>>();
    assert!(headings.iter().any(|heading| heading == &planning), "planning from {file}: {headings:?}");
    let draft = nodes
        .iter()
        .find(|node| node.role == Role::Link && node.name.as_deref() == Some(b"Draft"))
        .expect("the goal's Draft link opens its chat")
        .id;
    let event = Temper::act(&mut view, draft, skein_ui::Act::Press).expect("bound Draft link");
    Temper::step(&mut probe.0, &env(), event, &mut probe.1);
    pump(front, probe);
    assert_eq!(probe.0.person().pages().address(), &fixtures::chat_page(chat));
}

#[test]
fn an_older_goals_page_still_names_its_draft_and_chat() {
    use jig_domain_contract::{
        ops::{Batch, Op},
        requests::ApplicationScope,
    };
    use jig_domain_people as people;
    use temper_client_world::front::account_acts::party_ask;

    let (mut front, _, mut probe) = opened_with_goal(true);
    let words = b"Away\n\nBuild away.md.\nDraft: away.md\nChat: T4";
    let Some(Op::Create { batch: Batch::People(mut batch) }) =
        front.engine.chat_ask(PROJECT, words).ops.into_boxed().into_iter().next()
    else {
        panic!("a goal fixture");
    };
    batch[0].tracked = Some(0);
    batch[0].label = 2;
    batch[0].flags.conversation = false;
    batch[0].flags.listed = true;
    batch[0].budget = people::Budget::AsAllowed { cap: Some(100) };
    let ask = people::PartyIntent::one(ApplicationScope::Project(PROJECT), Op::Create { batch: Batch::People(batch) });
    let people::Outcome::Created { first, .. } = party_ask(&mut front, 58, ask) else { panic!("older goal created") };
    Temper::step(&mut probe.0, &env(), Temper::went(fixtures::task_page(first)), &mut probe.1);
    pump(&mut front, &mut probe);
    follow_draft(&mut front, &mut probe, "away.md", 4);
}

#[test]
fn a_goal_from_the_sheet_asks_its_person_who_answers_under_needs_you() {
    let (mut front, _, goal, mut probe) = goal_from_document();
    answer_person_task(&mut front, goal, &mut probe);
}

fn answer_person_task(front: &mut Joint, goal: u64, probe: &mut Probe) {
    use jig_client::contract::ObjectKey;
    use jig_domain_tasks as tasks;
    use temper_client_domain::{Address, address::Filter, pages::needs};
    use temper_engine_domain as engine;
    // The note's host tool defers rendering; typed driver calls render their own replies.
    front.engine.protocol.defer_render = false;
    let attempt = front.engine.task(goal).expect("running goal").attempt;
    let question = format!(
        "Which colour?\n\n{}\n\nSaw: Both colours work.\nChoice: Blue (recommended)\nChoice: Green",
        "Choose the colour for the work, keeping both options available. ".repeat(10),
    );
    assert!(question.len() > usize::try_from(limits().client.domain.text).expect("document text bound fits usize"));
    let mut child = temper_engine_domain_world::fixtures::report_delegate(question.as_bytes(), Box::new([]));
    child.executor = tasks::Executor::Person(tasks::PersonAddress::Person(fixtures::PARTY));
    child.contract = tasks::Contract::Report { words: 4096 };
    child.authority.tools = tasks::Tools(0);
    child.authority.budget.spend = 0;
    front.engine.call(
        WORKER,
        goal,
        attempt,
        28,
        engine::Call { completion: 28, position: 1, tool: engine::Tool::Delegate { batch: Box::new([child]) } },
    );
    front.engine.settle();
    let Some(engine::CallAnswer::Delegated(children)) = front.engine.answered(28) else {
        panic!("person delegation: {:?}", front.engine.answered(28));
    };
    let child = children[0].task;
    front.engine.answer(WORKER, goal, attempt, 0, tasks::End::Parked, engine::Parts::none());
    front.engine.settle();
    Temper::step(&mut probe.0, &env(), Temper::went(Address::Inbox { filter: Filter::ALL }), &mut probe.1);
    pump(front, probe);
    let root = probe.0.person();
    let temper_client_domain::pages::needs::Need::Card(card) = root
        .pages()
        .needs()
        .shown(root.pages().inbox().expect("inbox"), root.forge().approvals())
        .expect("person question")
    else {
        panic!("inbox card")
    };
    let object = ObjectKey::PersonTask(child);
    assert_eq!(card.object, object);
    let Some(jig_client::contract::ReadValue::PersonTask(person)) = &card.page else { panic!("person question") };
    assert!(person.spec.specification.words.cut, "the engine bounded the document's words");
    let limits = limits();
    let words = temper_client_view::words::Words::english(
        fixtures::FORGE,
        limits.client.domain.text,
        temper_client_view::words::Shell::Browser,
    )
    .expect("browser words fit");
    let bounds = fixtures::view_bounds(&limits, &words);
    let mut view = temper_client_view::View::new(&bounds, &limits, words, fixtures::FORGE);
    let mut blue = None;
    for _ in 0..ROUNDS {
        temper_client_view::build(&mut view, probe.0.person(), env().wall, &mut Queue::uncapped());
        blue = view
            .tree()
            .nodes()
            .iter()
            .find(|node| node.role == skein_ui::Role::Button && node.name.as_deref() == Some(b"Blue"))
            .map(|node| node.id);
        if blue.is_some() {
            break;
        }
        pump(front, probe);
    }
    let action = temper_client_view::act(&mut view, blue.expect("whole question's Blue button"), skein_ui::Act::Press)
        .expect("choice press");
    Temper::step(&mut probe.0, &env(), Event::Act { action }.into(), &mut probe.1);
    pump(front, probe);
    assert!(probe.0.person().pages().needs().held(needs::Subject::Object(object)));
    let mut due = env();
    due.now = due.now.saturating_add(needs::HOLD);
    due.wall = Wall::from_nanos(needs::HOLD.as_nanos());
    Temper::fire(&mut probe.0, &due, &mut probe.1);
    pump_at(front, probe, &due);
    let stored = front.engine.store.rows.get(&engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(child))));
    let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) = stored else {
        panic!("completed person task: {stored:?}");
    };
    assert!(
        matches!(&row.phase, tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words })) if words.as_ref() == b"Blue")
    );
    let resumed = front.assignments.last().expect("goal resumed");
    assert_eq!(resumed.task, goal);
    assert!(
        resumed.messages.iter().any(|message| matches!(
            message.kind,
            tasks::MessageKind::Result(tasks::ResultKind::Report)
        ) && message.words.as_ref() == b"Blue"
            && message.from == tasks::Party::Task(child)),
        "goal wake: {:?}",
        resumed.messages
    );
}

#[test]
fn a_goal_from_goals_asks_its_person_and_the_answer_wakes_it() {
    let (mut front, _, mut probe) = opened_with_goal(true);
    Temper::step(
        &mut probe.0,
        &env(),
        Temper::went(temper_client_domain::Address::Goals {
            project: PROJECT,
            filter: temper_client_domain::GoalsFilter::All,
        }),
        &mut probe.1,
    );
    pump(&mut front, &mut probe);
    let limits = limits();
    let words = fixtures::phrasebooks(&limits);
    let bounds = fixtures::view_bounds(&limits, &words);
    let mut view = temper_client_view::View::new(&bounds, &limits, words, fixtures::FORGE);
    temper_client_view::build(&mut view, probe.0.person(), env().wall, &mut Queue::uncapped());
    let button = view
        .tree()
        .nodes()
        .iter()
        .find(|node| node.role == skein_ui::Role::Button && node.name.as_deref() == Some(b"Start one"))
        .expect("Goals start button")
        .id;
    let action = temper_client_view::act(&mut view, button, skein_ui::Act::Press).expect("start action");
    assert_eq!(action, Action::Pages(Act::OpenStart { draft: None, chat: None }));
    Temper::step(&mut probe.0, &env(), Event::Act { action }.into(), &mut probe.1);
    pump(&mut front, &mut probe);
    assert_eq!(probe.0.person().pages().start().expect("sheet").project, PROJECT);
    act(&mut front, &mut probe, Act::StartDraft { words: b" docs/design/draft/our-draft.md ".as_slice().into() });
    act(&mut front, &mut probe, Act::StartGoal);
    let goal = probe.0.person().pages().task().expect("goal page").number;
    assert_eq!(
        front.engine.task(goal).expect("goal").spec.words.as_ref(),
        b"our-draft\nDraft: docs/design/draft/our-draft.md\n\nBuild docs/design/draft/our-draft.md."
    );
    answer_person_task(&mut front, goal, &mut probe);
}
