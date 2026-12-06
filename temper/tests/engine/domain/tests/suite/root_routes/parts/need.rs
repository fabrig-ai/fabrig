//! Need parts on the root's inbox watches (temper/docs/design/client/forge/parts.md, 3–4).
use super::super::milestones as fixture;
use super::*;
use temper_client_domain_forge::parts::asks;

const PROJECT: u32 = 1;
const OTHER_PROJECT: u32 = 2;
const MILESTONE: u64 = 1; // First created task in a milestone story.
const MILESTONE_TITLE: &[u8] = b"Store shape";
const GOAL_TITLE: &[u8] = b"Ship the store";
const DELEGATE_TITLE: &[u8] = b"Check the store";
const PERSON_TITLE: &[u8] = b"Choose the store layout";
const OWNER: u64 = 1; // The world signs in its first (and only) person.
const INBOX_WATCH: Token = Token::new(810);
const WATCH_ROWS: u32 = 1; // One inbox need or one task query row.
const MAKE_MILESTONE: u8 = 80;
const MAKE_MEMBER: u8 = 81;
const MAKE_DELEGATE: u64 = 82;
const SEND_QUESTION: u64 = 83;
const QUESTION_WORDS: &[u8] = b"Which layout should we keep?";

fn settings(person: bool) -> ([engine::Config; 2], engine::Limits) {
    // A title and its body fit the task's words but not ChangeFrom.title.
    const SPEC_BYTES: u32 = 512;
    let (mut configs, mut bounds) = fixture::settings();
    owner_way_settings(&mut configs, &mut bounds);
    bounds.tasks.spec_bytes = SPEC_BYTES;
    bounds.people.spec_bytes = SPEC_BYTES;
    if person {
        const EXECUTORS: u32 = 3; // Agent, gathering, and person addressed by role.
        temper_engine_domain_world::fixtures::admit_person_reports(&mut bounds, 1);
        bounds.authority.executors = EXECUTORS;
        bounds.tasks.executor_kinds = EXECUTORS;
        bounds.documents.executors = EXECUTORS;
        for config in &mut configs {
            let shape = config.core.defaults.templates.iter_mut().find(|row| row.number == 2).expect("goal shape");
            shape.contract = tasks::Contract::Report { words: tasks::REPORT_FLOOR };
            let kinds: Box<[_]> = Box::new([
                authority::Executor::Charter(1),
                authority::Executor::Procedure(jig_domain_core::GATHERING),
                authority::Executor::Role(0),
            ]);
            config.core.defaults.rules.ceiling.delegation.kinds.clone_from(&kinds);
            let policy = &mut config.core.seed_projects[0].policy.policy;
            policy.ceiling.delegation.kinds.clone_from(&kinds);
            policy.roles[0].authority.delegation.kinds = kinds;
        }
    }
    (configs, bounds)
}

const NEED_MILESTONE: &[u8] = br"
headline = 'Store milestone'
start = 'gathering'
[tasks.gathering]
executor = 'gathering'
gathers = 'goal'
[tasks.goal]
executor = { agent = 'fixture' }
tracked = true
delegates = { report = {} }
[tasks.report]
executor = { agent = 'fixture' }
";
const NEED_GOAL: &[u8] = br"
headline = 'Store goal'
start = 'goal'
[tasks.goal]
executor = { agent = 'fixture' }
tracked = true
delegates = { report = {} }
[tasks.report]
executor = { agent = 'fixture' }
";
const NEED_PERSON: &[u8] = br"
headline = 'Store choice'
start = 'gathering'
[tasks.gathering]
executor = 'gathering'
gathers = 'person'
[tasks.person]
executor = 'person'
contract = 'report'
";

fn world(person: bool) -> Driver {
    let (configs, bounds) = settings(person);
    let mut driver = Driver::configured(Store::with_limits(&bounds), configs, &bounds);
    hello(&mut driver);
    driver.settle();
    driver.sign_in();
    driver.settle();
    driver.adopt_way_home(
        79,
        &[
            (b".temper/ways.toml", b"offer = ['store-milestone', 'store-goal', 'store-person']\n"),
            (b".temper/ways/store-milestone.toml", NEED_MILESTONE),
            (b".temper/ways/store-goal.toml", NEED_GOAL),
            (b".temper/ways/store-person.toml", NEED_PERSON),
            (b".temper/charters/fixture.md", b"+++\nsettings = 'fixture'\n+++\nReport in the fixture.\n"),
        ],
        &[],
    );
    driver
}

fn make_milestone(driver: &mut Driver, to_person: bool) -> u64 {
    let way: &[u8] = if to_person { b"store-person" } else { b"store-milestone" };
    let mut work = temper_engine_domain_world::starting::call(Some(way));
    work.words = MILESTONE_TITLE.into();
    let task = driver.start_work(MAKE_MILESTONE, work);
    assert_eq!(task, MILESTONE);
    task
}

fn goal(driver: &mut Driver, milestone: Option<u64>, words: &[u8]) -> engine::Assignment {
    let mut work = temper_engine_domain_world::starting::call(milestone.is_none().then_some(b"store-goal".as_slice()));
    work.words = words.into();
    work.into = milestone;
    work.values.budget = Some(tasks::TemplateBudget::Amount(20));
    let task = driver.start_work(MAKE_MEMBER, work);
    assigned_task(driver, task)
}

fn make_delegate(driver: &mut Driver, goal: &engine::Assignment) -> u64 {
    let mut member = plain_delegate(DELEGATE_TITLE);
    member.authority.budget.spend = 5;
    member.authority.tools = tasks::Tools(jig_domain_core::ToolFamilies::JIG.message.0);
    let member = driver.recipe_member(goal.task, b"report", member);
    call_batch(driver, goal, MAKE_DELEGATE, Box::new([member]))[0]
}

fn delegate(driver: &mut Driver, goal: &engine::Assignment) -> engine::Assignment {
    let task = make_delegate(driver, goal);
    driver.answer(Token::new(7), goal.task, goal.attempt, 0, tasks::End::Parked, engine::Parts::none());
    driver.settle();
    assigned_task(driver, task)
}

fn live_record(row: tasks::TaskRecord) -> Record {
    Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(Box::new(row))))
}

fn offered_question(driver: &mut Driver, asker: &engine::Assignment, target: u64) -> d::InboxObject {
    tool_call(
        driver,
        asker,
        SEND_QUESTION,
        engine::Tool::Message { target, form: engine::MessageForm::Question, words: QUESTION_WORDS.into() },
    );
    let Some(engine::CallAnswer::Sent { message, deferred: false, .. }) = driver.answered(SEND_QUESTION) else {
        panic!("asker's question: {:?}", driver.answered(SEND_QUESTION));
    };
    let number = *message;
    // Plant the next durable observation: the asker's question has been offered
    // to a person. Restore projects this credit into the party's needs.
    let mut row = live(driver, asker.task).clone();
    let credit = row.questions.iter_mut().find(|credit| credit.number == number).expect("asker's open credit");
    credit.offer = Some(tasks::QuestionOffer {
        holder: tasks::EscalationHolder::Person(OWNER),
        since: driver.env.wall,
        relay: None,
        holding: None,
        context: None,
    });
    driver.store.seed(Box::new([live_record(row)]), Box::new([]));
    d::InboxObject::Question { message: number }
}

fn goal_question(driver: &mut Driver, milestone: u64) -> (engine::Assignment, d::InboxObject) {
    let goal = goal(driver, Some(milestone), GOAL_TITLE);
    // The delegate reads its own questions, so only the offer reaches OWNER's inbox.
    let delegate = make_delegate(driver, &goal);
    let question = offered_question(driver, &goal, delegate);
    (goal, question)
}

fn delegate_question(
    driver: &mut Driver,
    milestone: Option<u64>,
    words: &[u8],
) -> (u64, engine::Assignment, d::InboxObject) {
    let goal = goal(driver, milestone, words);
    let delegate = delegate(driver, &goal);
    let question = offered_question(driver, &delegate, goal.task);
    (goal.task, delegate, question)
}

fn restore(mut driver: Driver, asker: &engine::Assignment) -> Driver {
    let config = driver.restart_configuration();
    let bounds = driver.env.limits;
    let mut restored = Driver::from_store_at(driver.take_store(), config, &bounds, driver.env.wall);
    restored.forge = driver.forge.take();
    restored.connect_forges();
    let hosting = protocol::hosting(asker.task, asker.attempt, jig_domain_link::Phase::Active);
    restored.send(hello_with(Token::new(7), 1, Duration::from_secs(1), Box::new([hosting])));
    for _ in 0..200 {
        if restored.root.ready() {
            break;
        }
        restored.advance(true);
        assert_eq!(restored.root.start_stop(), None, "restore the need fixture");
    }
    restored.pump();
    restored.sign_in();
    restored.pump();
    restored
}

fn requested_part() -> d::PartAsk {
    let ask = asks(wire::NEED_PART);
    d::PartAsk { owner: ask.owner, kind: ask.kind, version: ask.version }
}

fn load_counts(driver: &Driver) -> (usize, usize, usize) {
    (driver.loads.len(), driver.point_loads.len(), driver.note_loads.len())
}

fn decode(parts: &List<d::RowPart>) -> w::NeedPart {
    let [d::RowPart::Made(record)] = parts.as_slice() else { panic!("exactly one made need part: {parts:?}") };
    wire::decode_need_part(record, &w::CEILINGS).expect("decode need part")
}

fn watch_document(driver: &mut Driver, watcher: Token, subject: d::Watched) -> &d::Document {
    driver.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher,
        sign_in: driver.session(),
        subject,
        window: d::Window { rows: WATCH_ROWS, after: None },
    }));
    driver.pump();
    driver
        .delivered
        .iter()
        .find_map(|delivery| match delivery {
            Delivery::Document { watcher: named, document } if *named == watcher => Some(document.as_ref()),
            _ => None,
        })
        .expect("watch delivered")
}

fn watched(driver: &mut Driver, task: u64, object: d::InboxObject) -> w::NeedPart {
    let before = load_counts(driver);
    let document = watch_document(
        driver,
        INBOX_WATCH,
        d::Watched::Inbox { project: Some(PROJECT), parts: List::from_boxed(Box::new([requested_part()])) },
    );
    let d::Document::Inbox(inbox) = document else { panic!("expected inbox, received {document:?}") };
    let row = inbox
        .needs
        .iter()
        .find(|row| row.object == object && matches!(&row.task, d::TaskLink::Live(chip) if chip.number == task))
        .unwrap_or_else(|| panic!("need for {task} {object:?}: {:?}", inbox.needs));
    let part = decode(&row.parts);
    assert_eq!(load_counts(driver), before, "an inbox need part issues no store load");
    part
}

fn from(task: u64, title: &[u8]) -> w::ChangeFrom {
    w::ChangeFrom { task, title: title.into() }
}

fn below_milestone(milestone: u64, goal: u64, goal_title: &[u8], requester: w::ChangeFrom) -> w::NeedPart {
    w::NeedPart {
        requester: Some(requester),
        milestone: Some(from(milestone, MILESTONE_TITLE)),
        goal: Some(from(goal, goal_title)),
        path: List::with_capacity(0),
        card: None,
    }
}

#[test]
fn a_chats_need_carries_the_path_from_the_changes_producer() {
    use crate::forge_routes::work::copies::delegate::{Always, AskingHandover, asking_handover};
    use temper_protocol_reaches::Class;
    use w::NeedNodeKind::{Build, Change, Chat};

    const WAIT_FOR_JUDGEMENT: Duration = Duration::from_secs(10 * 60);
    const DELIVERY_TICKS: u32 = 200;
    let AskingHandover { mut world, chat, producer, change, question, .. } =
        asking_handover("decide", Class::Decide, Always::Neither, false, 8);
    world.jump(WAIT_FOR_JUDGEMENT);
    world.renew_sign_in();
    world.watch_refusals = Some(Vec::new());
    world.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher: INBOX_WATCH,
        sign_in: world.signed_in.expect("inbox reader"),
        subject: d::Watched::Inbox { project: Some(PROJECT), parts: List::from_boxed(Box::new([requested_part()])) },
        window: d::Window { rows: WATCH_ROWS, after: None },
    }));
    for _ in 0..DELIVERY_TICKS {
        if world.documents.iter().any(|(watcher, _)| *watcher == INBOX_WATCH) {
            break;
        }
        assert_eq!(world.watch_refusals.as_deref(), Some([].as_slice()), "the watch is admitted");
        world.tick();
    }
    let (_, d::Document::Inbox(inbox)) =
        world.documents.iter().find(|(watcher, _)| *watcher == INBOX_WATCH).expect("inbox delivered")
    else {
        panic!("expected an inbox document");
    };
    let object = d::InboxObject::Question { message: question };
    let row = inbox.needs.iter().find(|row| row.object == object).expect("the relayed question is a need");
    let d::TaskLink::Live(chip) = &row.task else { panic!("expected a live question link: {:?}", row.task) };
    assert_eq!(chip.number, chat.task, "the need links to the chat that was asked");
    assert_eq!(
        decode(&row.parts).path.as_slice(),
        &[
            w::NeedNode { task: producer.task, kind: Build },
            w::NeedNode { task: change, kind: Change },
            w::NeedNode { task: chat.task, kind: Chat },
        ],
    );
    world.close();
}

#[test]
fn a_delegates_need_names_its_goal_and_milestone_without_loading() {
    let mut driver = world(false);
    let milestone = make_milestone(&mut driver, false);
    let (goal, delegate, question) = delegate_question(&mut driver, Some(milestone), GOAL_TITLE);
    let mut restored = restore(driver, &delegate);
    assert_eq!(
        watched(&mut restored, delegate.task, question),
        below_milestone(milestone, goal, GOAL_TITLE, from(goal, GOAL_TITLE)),
    );
}

#[test]
fn a_goals_need_names_itself_below_its_requesting_milestone() {
    let mut driver = world(false);
    let milestone = make_milestone(&mut driver, false);
    let (goal, question) = goal_question(&mut driver, milestone);
    let mut restored = restore(driver, &goal);
    assert_eq!(
        watched(&mut restored, goal.task, question),
        below_milestone(milestone, goal.task, GOAL_TITLE, from(milestone, MILESTONE_TITLE)),
    );
}

fn requester_only(task: u64) -> w::NeedPart {
    w::NeedPart {
        requester: Some(from(task, GOAL_TITLE)),
        milestone: None,
        goal: None,
        path: List::with_capacity(0),
        card: None,
    }
}

#[test]
fn a_need_without_a_milestone_names_only_its_requester() {
    let mut driver = world(false);
    let (goal, delegate, question) = delegate_question(&mut driver, None, GOAL_TITLE);
    let mut restored = restore(driver, &delegate);
    assert_eq!(watched(&mut restored, delegate.task, question), requester_only(goal));
}

#[test]
fn a_person_task_names_itself_below_its_requesting_milestone() {
    let mut driver = world(true);
    let milestone = make_milestone(&mut driver, true);
    let mut work = temper_engine_domain_world::starting::call(None);
    work.words = PERSON_TITLE.into();
    work.into = Some(milestone);
    work.values.budget = Some(tasks::TemplateBudget::Amount(5));
    let task = driver.start_work(MAKE_MEMBER, work);
    assert_eq!(
        watched(&mut driver, task, d::InboxObject::PersonTask),
        below_milestone(milestone, task, PERSON_TITLE, from(milestone, MILESTONE_TITLE)),
    );
}

#[test]
fn a_need_does_not_name_a_milestone_across_projects() {
    let mut driver = world(false);
    let milestone = make_milestone(&mut driver, false);
    let (_, _, _) = delegate_question(&mut driver, Some(milestone), GOAL_TITLE);
    // Link refuses a persisted work graph crossing projects before it can
    // feed the inbox projection.
    let mut foreign = live(&driver, milestone).clone();
    foreign.project = OTHER_PROJECT;
    driver.store.seed(Box::new([live_record(foreign)]), Box::new([]));
    let config = driver.restart_configuration();
    let bounds = driver.env.limits;
    let mut restored = Driver::from_store_at(driver.take_store(), config, &bounds, driver.env.wall);
    restored.broken("this fixture exercises a refused cross-project work link");
    for _ in 0..200 {
        if restored.root.start_stop().is_some() {
            break;
        }
        restored.advance(true);
    }
    assert_eq!(
        restored.root.start_stop(),
        Some(engine::StartStop::Core {
            phase: Some(jig_domain_core::start::Phase::Link),
            failure: jig_domain_core::start::Failure::Accounting {
                key: jig_domain_core::Key::Tasks(tasks::Key::Live(milestone))
            },
        })
    );
    assert!(!restored.root.ready());
}

#[test]
fn a_need_cuts_its_chip_title_before_a_split_character() {
    const PREFIX_BYTES: usize = 255; // The next two-byte character straddles ChangeFrom.title's 256-byte bound.
    let prefix = "a".repeat(PREFIX_BYTES);
    let words = format!("{prefix}é\nThe body is not the title.");
    let mut driver = world(false);
    let milestone = make_milestone(&mut driver, false);
    let (goal, delegate, question) = delegate_question(&mut driver, Some(milestone), words.as_bytes());
    let mut restored = restore(driver, &delegate);
    assert_eq!(
        watched(&mut restored, delegate.task, question),
        below_milestone(milestone, goal, prefix.as_bytes(), from(goal, prefix.as_bytes())),
    );
}

#[test]
fn task_queries_and_inbox_watches_make_the_same_need_part() {
    const QUERY_WATCH: Token = Token::new(811);
    let mut driver = world(false);
    let milestone = make_milestone(&mut driver, false);
    let (goal, question) = goal_question(&mut driver, milestone);
    let mut restored = restore(driver, &goal);
    let mut query = query(wire::NEED_PART);
    query.requester = Some(tasks::Party::Task(milestone));
    let document = watch_document(&mut restored, QUERY_WATCH, d::Watched::Query { query });
    let d::Document::Lines(lines) = document else { panic!("expected task lines, received {document:?}") };
    let row = lines.lines.iter().find(|row| row.chip.number == goal.task).expect("goal's query row");
    let query_part = decode(&row.parts);
    let expected = below_milestone(milestone, goal.task, GOAL_TITLE, from(milestone, MILESTONE_TITLE));
    assert_eq!((watched(&mut restored, goal.task, question), query_part), (expected.clone(), expected),);
}
