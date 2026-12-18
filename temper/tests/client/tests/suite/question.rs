//! Inbox questions and the conversation around them, client/pages/README.md and client/root.md, 1.6.
use jig_client_kit::harness::{ClientId, Fault, FrontFault, Until, World};
use skein_fake_person::{Face, Find, Found, Step, Target, TreeFace};
use skein_lib::Duration;
use skein_ui::Role;
use skein_world::domain::Verdict;
use std::fmt::Write;
use temper_client_domain::Address;
use temper_client_world::{app::Temper, fixtures as f, front::Joint};

type Pages = World<Temper, Joint>;
const QUESTION: &[u8] = b"Which approach first?\nKeep the fallback?";
const ANSWER: &[u8] = b"Use the careful approach.\nKeep the fallback: yes.";

fn see(find: Find) -> Step<Address> {
    Step::See { find, within: f::WITHIN }
}

struct Question {
    asker: u64,
    number: u64,
}

impl Question {
    fn read(world: &mut Pages, chat: u64) -> Self {
        let engine = &world.front().engine;
        let asker = engine.task(chat).expect("question chat").delegates[0];
        let number = engine.task(asker).expect("asking delegate").questions[0].number;
        Self { asker, number }
    }

    fn acknowledged(&self) -> Step<Address> {
        Step::See {
            find: Find::text(format!("You answered question {} in your inbox", self.number).as_bytes()),
            within: f::ANSWER_WITHIN,
        }
    }
}

fn setup() -> (Pages, ClientId, u64, Question) {
    let mut world = f::world(f::SEED);
    let task = f::question(world.front(), QUESTION);
    let question = Question::read(&mut world, task);
    let client = world.client(f::PARTY, f::inbox());
    (world, client, task, question)
}

fn drawing(world: &Pages, client: ClientId) -> String {
    let mut drawing = String::new();
    for node in world.tree(client).nodes() {
        let text: Vec<u8> = node.text.as_slice().iter().flat_map(|run| run.text.iter().copied()).collect();
        writeln!(
            drawing,
            "{:?} size={} name={:?} text={:?}",
            node.role,
            node.size,
            node.name.as_deref().map(String::from_utf8_lossy),
            String::from_utf8_lossy(&text)
        )
        .expect("write drawing to String");
    }
    drawing
}

fn follow(world: &mut Pages, client: ClientId, steps: Vec<Step<Address>>) {
    world.person(client, steps);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}\n{}", drawing(world, client));
}

fn draft(world: &mut Pages, client: ClientId) {
    follow(
        world,
        client,
        vec![
            see(Find::named(Role::TextArea, b"Answer words")),
            Step::Type { find: Find::named(Role::TextArea, b"Answer words"), words: ANSWER.into() },
        ],
    );
}

fn confirm_held(world: &mut Pages, client: ClientId, task: u64, question: &Question) {
    follow(world, client, vec![see(Find::exactly_named(Role::Button, b"Undo")), see(Find::text(b"Answered"))]);
    let message = jig_domain_tasks::MessageKind::QuestionAnswered { question: question.number };
    let chat = world.front().engine.task(task).expect("chat still open");
    assert!(!chat.inbox.iter().any(|word| word.kind == message), "the held answer has not been sent");
}

fn answer() -> Step<Address> {
    Step::Press { find: Find::exactly_named(Role::Button, b"Answer") }
}

fn node(world: &Pages, client: ClientId, find: &Find) -> skein_ui::NodeId {
    let Found::Node(node) = TreeFace::new(world.tree(client)).find(find) else {
        panic!("missing {find:?}\n{}", drawing(world, client));
    };
    node
}

// Exact paragraph counts also catch a retry drawing the same answer twice.
fn assert_one_answer(world: &mut Pages, client: ClientId, question: &Question) {
    let acknowledgement = format!("You answered question {} in your inbox", question.number);
    assert_eq!(
        world
            .tree(client)
            .nodes()
            .iter()
            .filter(|node| { node.role == Role::Paragraph && node.name.as_deref() == Some(acknowledgement.as_bytes()) })
            .count(),
        1,
        "one acknowledgement in the chat\n{}",
        drawing(world, client)
    );
    // The asking task's durable activity keeps one whole answer, including line breaks.
    let answers: Vec<_> = world
        .front()
        .engine
        .store
        .rows
        .values()
        .filter_map(|record| {
            if let temper_engine_domain::Record::Core(jig_domain_core::Record::Tasks(
                jig_domain_tasks::Stored::Activity(line),
            )) = record
                && line.task == question.asker
                && let jig_domain_tasks::Line::Words {
                    kind: jig_domain_tasks::MessageKind::Answer { question: number },
                    words,
                    ..
                } = &line.line
                && *number == question.number
            {
                Some(words.as_ref())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(answers, [ANSWER], "one whole answer on the asking task");
}

#[test]
fn a_passed_up_plan_counts_once_in_needs_and_work() {
    const PLAN: &[u8] = b"Plan: add CSV export to widget. May I proceed?";
    const PARTY_WAIT: Duration = Duration::from_secs(4);
    let mut world = f::world(f::SEED);
    let chat = f::agreed_question_with_wait(world.front(), PLAN, PARTY_WAIT);
    let question = Question::read(&mut world, chat);
    let until = world.front().engine.env.now.saturating_add(PARTY_WAIT);
    let outcome = world.run(Until::Time(until));
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    let asker = world.front().engine.task(question.asker).expect("goal waiting for the plan's go-ahead");
    let offer =
        asker.questions.iter().find(|credit| credit.number == question.number).and_then(|credit| credit.offer.as_ref());
    assert!(matches!(offer.map(|offer| offer.holder), Some(jig_domain_tasks::EscalationHolder::Role { .. })));

    let home = f::project();
    let Address::Home { project } = home else { panic!("the project's Home") };
    let client = world.client(f::PARTY, home);
    // The adopted repository has its own ways, and the plan came from a project chat.
    super::work::open_dashboard(&mut world, client, project);
    follow(&mut world, client, vec![see(Find::exactly_named(Role::Link, b"Needs you 1"))]);
    let facts = temper_client_domain::pages::home::facts(world.root(client).person(), project, skein_lib::Wall::EPOCH);
    assert!(facts.delivered && facts.left() == 0, "all To begin steps are known and complete: {facts:?}");
    assert_eq!(facts.skip, temper_client_domain::pages::home::Skip::NotSkipped);
    let tile = super::dashboard::work_tile(world.tree(client));
    let words: Vec<u8> =
        tile.iter().flat_map(|node| node.text.iter()).flat_map(|run| run.text.iter().copied()).collect();
    assert_eq!(String::from_utf8_lossy(&words), "Work 1 · needs you 1");

    follow(
        &mut world,
        client,
        vec![
            Step::Go {
                address: Address::Inbox {
                    filter: temper_client_domain::address::Filter { project: Some(project), kind: None, goal: None },
                },
            },
            see(Find::exactly_named(Role::Heading { level: 1 }, b"Inbox")),
            see(Find::exactly_named(Role::Paragraph, b"1")),
            see(Find::text(PLAN)),
        ],
    );
    super::work::open_dashboard(&mut world, client, project);
    let flight = Target::ExactRole { role: Role::Region, name: "In flight · 1".as_bytes().into() };
    follow(&mut world, client, vec![see(Find::text(b"needs you").within(Box::new([flight])))]);
}

#[test]
fn double_press_waits_for_confirmation_and_delivers_one_answer() {
    let (mut world, client, task, question) = setup();
    draft(&mut world, client);
    let due = world.now().saturating_add(temper_client_domain::pages::needs::HOLD);
    let button = node(&world, client, &Find::exactly_named(Role::Button, b"Answer"));
    world.fault(Fault::DoublePress { client, node: button });
    confirm_held(&mut world, client, task, &question);
    world.fault_at(due, FrontFault::Slow { span: Duration::from_millis(100) });
    follow(&mut world, client, vec![Step::Go { address: f::chat_page(task) }, question.acknowledged()]);
    assert_one_answer(&mut world, client, &question);
}

#[test]
fn lost_confirmation_retries_without_losing_the_answer() {
    let (mut world, client, task, question) = setup();
    draft(&mut world, client);
    follow(&mut world, client, vec![answer()]);
    confirm_held(&mut world, client, task, &question);
    world.fault(FrontFault::NoAnswer);
    follow(&mut world, client, vec![Step::Go { address: f::chat_page(task) }, question.acknowledged()]);
    assert_eq!(world.front().answers_to_lose(), 0, "the first confirmation was lost");
    assert_one_answer(&mut world, client, &question);
}
