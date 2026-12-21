//! Agent kind names follow the kept activation.

use super::*;
use crate::engine::party as wire_party;
use contract::settings::RunNames;
use tasks::{Active, End, Hold, Phase};

const GOAL: &[u8] = b"goal";
const GOAL_NUMBER: u32 = 33;
const DESIGNER: &[u8] = b"designer";
const DESIGNER_MARK: u8 = 2; // The fixture's startup mark, not the hash (1).
const COORDINATOR: &[u8] = b"coordinator";
const COORDINATOR_MARK: u8 = 2; // FNV-1a fallback.
const LEAD: &[u8] = b"lead";
const LEAD_MARK: u8 = 3; // FNV-1a fallback.
const STEWARD: &[u8] = b"steward";
const FIRST: u64 = 1;
const NEXT: u64 = 2;
const PARTY: u64 = 1;
const WATCHER: Token = Token::new(30);
const SIGN_IN: u64 = 10;
const REPLY: Token = Token::new(520);
const ONE_TASK: u32 = 1;

fn runs(first: &[u8], later: &[u8]) -> RunNames {
    RunNames { first: first.into(), later: later.into() }
}

fn named_fixture() -> (Core, Env<Limits>) {
    fixture_with_names(
        &[],
        &[0, 1, PROJECT],
        2,
        Box::new([AgentKindMark { name: DESIGNER.into(), mark: DESIGNER_MARK }]),
        Box::new([AgentRunNames { charter: GOAL.into(), runs: runs(DESIGNER, COORDINATOR) }]),
        GOAL,
    )
}

fn task(core: &mut Core, env: &Env<Limits>, event: tasks::Event) -> Queue<Output> {
    step(core, env, CoreEvent::Tasks(event))
}

fn make_from(core: &mut Core, env: &Env<Limits>, creator: tasks::Party, new: tasks::New) {
    let number = new.number;
    let out = task(
        core,
        env,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(REPLY),
            creator,
            batch: Box::new([new]),
        },
    );
    assert!(core.tasks.task(number).is_some(), "task {number} was refused: {out:?}");
}

fn unbound_goal() -> (Core, Env<Limits>) {
    let (mut core, env) = named_fixture();
    let mut new = maker(&core, CAREFUL);
    new.flags.conversation = true; // No nothing-awaited notice wakes this parked conversation.
    make_from(&mut core, &env, tasks::Party::Person(PARTY), new);
    assert_eq!(core.tasks.task(PARENT).unwrap().scope(), None);
    (core, env)
}

fn prepare(core: &mut Core, env: &Env<Limits>, number: u64) {
    drop(task(core, env, tasks::Event::Prepare { reply_to: ReplyTo::new(REPLY), task: number }));
    assert_eq!(phase(core, number), &Phase::Active(Active::Preparing));
}

fn start(core: &mut Core, env: &Env<Limits>, number: u64, attempt: u64) {
    prepare(core, env, number);
    let reasons = core.tasks.run_context(number).unwrap().reasons;
    drop(task(
        core,
        env,
        tasks::Event::Claim {
            task: number,
            attempt,
            resumed: false,
            budget: 1,
            reply_to: ReplyTo::new(REPLY),
            session_end: None,
            fresh: None,
            account: None,
            reasons,
            offered: Reasons::ALL,
            writes: Box::new([]),
            sources: None,
        },
    ));
    drop(task(core, env, tasks::Event::Started { task: number, attempt }));
    assert_eq!(phase(core, number), &Phase::Active(Active::Running { attempt }));
}

fn phase(core: &Core, number: u64) -> &Phase {
    &core.tasks.task(number).unwrap().phase
}

fn end(core: &mut Core, env: &Env<Limits>, number: u64, end: End) {
    drop(task(
        core,
        env,
        tasks::Event::Activation {
            reads_project: false,
            reply_to: ReplyTo::new(REPLY),
            task: number,
            attempt: FIRST,
            end,
            saved: None,
            cause: tasks::Cause::Unpriced,
            stopped: tasks::RunStop::empty(),
        },
    ));
}

fn send(core: &mut Core, env: &Env<Limits>, to: u64, from: tasks::Party, number: u64, kind: tasks::MessageKind) {
    drop(task(
        core,
        env,
        tasks::Event::Message {
            reply_to: ReplyTo::new(REPLY),
            project: PROJECT,
            operation: tasks::Message {
                task: to,
                word: tasks::Word {
                    number,
                    from,
                    kind,
                    words: b"About the work".as_slice().into(),
                    at: env.wall,
                    hits: 1,
                    forced: false,
                    each: false,
                    eligible: false,
                    passed: None,
                },
            },
        },
    ));
}

fn assert_kind(core: &Core, env: &Env<Limits>, number: u64, expected: &[u8]) {
    let row = core.tasks.task(number).unwrap();
    let chip = chip_from_row_with_core(core, &env.limits, row).unwrap();
    assert_eq!(chip.details.kind.as_deref(), Some(expected));
}

fn assert_name(core: &Core, env: &Env<Limits>, number: u64, expected: &[u8], mark: u8) {
    assert_kind(core, env, number, expected);
    let doc =
        crate::documents::make(core, &env.limits, PARTY, &Subject::Summary { project: PROJECT }, &window(), env.wall)
            .unwrap();
    assert_summary(&doc, expected, mark);
}

fn assert_summary(document: &Document, name: &[u8], mark: u8) {
    let Document::Summary(summary) = document else { panic!("expected a project summary") };
    assert_eq!(summary.names.as_slice(), &[SummaryName { name: name.into(), count: ONE_TASK, mark }]);
}

#[test]
fn a_park_idle_ends_the_first_name_before_the_next_wake() {
    let (mut core, env) = unbound_goal();
    start(&mut core, &env, PARENT, FIRST);
    assert_name(&core, &env, PARENT, DESIGNER, DESIGNER_MARK);
    end(&mut core, &env, PARENT, End::Parked);
    assert_eq!(phase(&core, PARENT), &Phase::Active(Active::Idle));
    assert_kind(&core, &env, PARENT, COORDINATOR);
    send(&mut core, &env, PARENT, tasks::Party::Person(PARTY), 1, tasks::MessageKind::Words);
    start(&mut core, &env, PARENT, NEXT);
    assert_name(&core, &env, PARENT, COORDINATOR, COORDINATOR_MARK);
}

#[test]
fn a_retry_keeps_the_first_name() {
    let (mut core, mut env) = unbound_goal();
    start(&mut core, &env, PARENT, FIRST);
    end(&mut core, &env, PARENT, End::Failed(tasks::Class::Run));
    env.now = core.tasks.next_deadline().expect("run retry backoff");
    env.wall = Wall::from_nanos(env.now.as_nanos());
    assert_kind(&core, &env, PARENT, DESIGNER);
    drop(fire(&mut core, &env, Timer::Tasks));
    start(&mut core, &env, PARENT, NEXT);
    assert_name(&core, &env, PARENT, DESIGNER, DESIGNER_MARK);
}

#[test]
fn a_park_kept_by_an_own_question_keeps_the_first_name() {
    const QUESTION: u64 = 1;
    let (mut core, env) = named_fixture();
    let requester = maker(&core, REQUESTED);
    parent(&mut core, &env, requester);
    let mut asking = member(&core, CHILD, tasks::Funder::Task(PARENT));
    asking.executor = CAREFUL;
    make_from(&mut core, &env, tasks::Party::Task(PARENT), asking);
    start(&mut core, &env, CHILD, FIRST);
    send(&mut core, &env, PARENT, tasks::Party::Task(CHILD), QUESTION, tasks::MessageKind::Question);
    assert_eq!(tasks::own_question(core.tasks.task(CHILD).unwrap()), Some(QUESTION));
    end(&mut core, &env, CHILD, End::Parked);
    assert_eq!(phase(&core, CHILD), &Phase::Active(Active::Idle));
    assert_kind(&core, &env, CHILD, DESIGNER);
    send(&mut core, &env, CHILD, tasks::Party::Task(PARENT), 2, tasks::MessageKind::Answer { question: QUESTION });
    start(&mut core, &env, CHILD, NEXT);
    assert_name(&core, &env, CHILD, DESIGNER, DESIGNER_MARK);
}

fn watch(core: &mut Core, env: &Env<Limits>, subject: Watched) -> Box<Document> {
    drop(finish_decision(core, env));
    let document = delivered(step(
        core,
        env,
        CoreEvent::Party(wire_party::In::Watch { watcher: WATCHER, sign_in: SIGN_IN, subject, window: window() }),
    ));
    drop(step(core, env, CoreEvent::Party(wire_party::In::Delivered { watcher: WATCHER })));
    document
}

fn delivered(mut out: Queue<Output>) -> Box<Document> {
    while let Some(request) = out.pop() {
        if let Output::Port(Request::Held(Peer::Party(wire_party::Out::Delivery { watcher: WATCHER, document }))) =
            request
        {
            return document;
        }
    }
    panic!("expected a watch delivery");
}

fn watch_goal_chip(core: &mut Core, env: &Env<Limits>) -> Box<Document> {
    let mut tasks = List::with_capacity(1);
    tasks.push(PARENT).unwrap();
    watch(core, env, Watched::Chips { tasks })
}

fn assert_delivered_kind(document: &Document, name: &[u8]) {
    let Document::Chips(chips) = document else { panic!("expected named chips") };
    let chip = chips.get(0).expect("watched task's chip");
    assert_eq!(chip.number, PARENT);
    assert_eq!(chip.details.kind.as_deref(), Some(name));
}

#[test]
fn a_held_task_delivers_the_later_name_when_its_activation_ends() {
    let (mut core, env) = unbound_goal();
    start(&mut core, &env, PARENT, FIRST);
    drop(task(&mut core, &env, tasks::Event::HoldTask { task: PARENT, why: Hold::Budget }));
    let Phase::Held { why: Hold::Budget, was: tasks::Was::Active(Active::Running { attempt: FIRST }), .. } =
        phase(&core, PARENT)
    else {
        panic!("held while the first attempt was running");
    };
    assert_delivered_kind(&watch_goal_chip(&mut core, &env), DESIGNER);
    end(&mut core, &env, PARENT, End::Parked);
    let Phase::Held { why: Hold::Budget, .. } = phase(&core, PARENT) else { panic!("still held") };
    assert_delivered_kind(&delivered(finish_decision(&mut core, &env)), COORDINATOR);
}

fn take_named(
    core: &mut Core,
    env: &Env<Limits>,
    revision: u64,
    binding: &[u8],
    names: Option<RunNames>,
    followers: Box<[Box<[u8]>]>,
) {
    let input = named_set(revision, binding, names);
    assert!(saved(
        &step(core, env, CoreEvent::Application(application::In::Charters { set: input.clone(), followers })),
        &input
    ));
}

fn named_set(revision: u64, binding: &[u8], names: Option<RunNames>) -> ProjectCharters {
    let mut input = set(revision);
    input.project = PROJECT;
    input.charters[0].name = binding.into();
    input.charters[0].settings = NAME.into();
    input.charters[0].runs = names;
    input
}

#[test]
fn project_bindings_choose_run_names_without_using_the_settings_charter_name() {
    for (binding, names, first, later) in [
        (GOAL, None, DESIGNER, COORDINATOR),
        (GOAL, Some(runs(LEAD, STEWARD)), LEAD, STEWARD),
        (LEAD, None, LEAD, LEAD),
    ] {
        let (mut core, env) = named_fixture();
        take_named(&mut core, &env, REVISION, binding, names, Box::new([]));
        let mut new = maker(&core, CAREFUL);
        new.charter = Some(CharterRef::Project(binding.into()));
        make_from(&mut core, &env, tasks::Party::Person(PARTY), new);
        let row = core.tasks.task(PARENT).unwrap();
        assert_eq!((row.executor(), row.charters), (REQUESTED, REVISION));
        // A non-standing task still reads the set it bound, not the newest set.
        take_named(&mut core, &env, NEXT_SET, binding, Some(runs(b"other-first", b"other-later")), Box::new([]));
        start(&mut core, &env, PARENT, FIRST);
        assert_kind(&core, &env, PARENT, first);
        end(&mut core, &env, PARENT, End::Parked);
        send(&mut core, &env, PARENT, tasks::Party::Person(PARTY), 1, tasks::MessageKind::Words);
        start(&mut core, &env, PARENT, NEXT);
        assert_kind(&core, &env, PARENT, later);
    }
}

#[test]
fn a_composed_charter_uses_the_settings_charters_run_names() {
    let (mut core, env) = named_fixture();
    named_sets(&mut core, &env, REVISION, GOAL, PROJECT_WORDS);
    let mut new = maker(&core, REQUESTED);
    new.charter = Some(composed_scope());
    make_from(&mut core, &env, tasks::Party::Person(PARTY), new);
    let row = core.tasks.task(PARENT).unwrap();
    assert_eq!((row.scope(), row.executor()), (Some(&composed_scope()), CAREFUL));
    start(&mut core, &env, PARENT, FIRST);
    assert_name(&core, &env, PARENT, DESIGNER, DESIGNER_MARK);
    end(&mut core, &env, PARENT, End::Parked);
    assert_kind(&core, &env, PARENT, COORDINATOR);
}

#[test]
fn a_running_standing_task_follows_new_run_names_and_marks_the_summary() {
    let (mut core, mut env) = named_fixture();
    take_named(&mut core, &env, REVISION, GOAL, None, Box::new([]));
    let mut new = maker(&core, CAREFUL);
    new.flags.ended_by = tasks::EndedBy::Standing;
    make_from(&mut core, &env, tasks::Party::Person(PARTY), new);
    start(&mut core, &env, PARENT, FIRST);
    assert_summary(&watch(&mut core, &env, Watched::Summary { project: PROJECT }), DESIGNER, DESIGNER_MARK);
    take_named(&mut core, &env, NEXT_SET, GOAL, Some(runs(LEAD, STEWARD)), Box::new([GOAL.into()]));
    let row = core.tasks.task(PARENT).unwrap();
    assert_eq!(row.charters, NEXT_SET);
    assert_eq!(row.phase, Phase::Active(Active::Running { attempt: FIRST }));
    assert_kind(&core, &env, PARENT, LEAD);
    drop(finish_decision(&mut core, &env));
    env.now = core.watches.summary_deadline().expect("kind move marks the watched summary");
    drop(fire(&mut core, &env, Timer::People));
    let document = delivered(finish_decision(&mut core, &env));
    assert_summary(&document, LEAD, LEAD_MARK);
}

fn rename_goal_charter(core: &mut Core, env: &Env<Limits>, name: &[u8]) {
    let mut charter = core.charter(GOAL_NUMBER).unwrap().clone();
    charter.name = Some(name.into());
    change_charter(core, env, GOAL_NUMBER, s::Value::Charter(Box::new(charter)), s::Running::Stays);
}

#[test]
fn a_rename_marks_chips_only_when_the_kind_changes() {
    const RENAMED: &[u8] = b"planner";
    let (mut core, env) = unbound_goal();
    start(&mut core, &env, PARENT, FIRST);
    // Put the fixture charter under an owner's change so the name can be edited.
    let current = core.settings.current_mut();
    let setting = s::Setting::Charter(GOAL_NUMBER);
    let value = current.defaults.remove(&setting).unwrap().value;
    let revision = current.newest();
    let _previous = current.changes.insert(setting, s::Changed { revision, value: Some(value) }).unwrap();
    assert_delivered_kind(&watch_goal_chip(&mut core, &env), DESIGNER);
    rename_goal_charter(&mut core, &env, DESIGNER);
    assert!(finish_decision(&mut core, &env).is_empty(), "the displayed name stayed designer");
    rename_goal_charter(&mut core, &env, RENAMED);
    assert_delivered_kind(&delivered(finish_decision(&mut core, &env)), RENAMED);
}

#[test]
fn a_preparing_job_is_counted_under_job_with_mark_zero() {
    const JOB_PROJECT: u32 = 1;
    const JOB_MARK: u8 = 0;
    let (mut core, limits) = jobs::due_job_without_host(Box::new([]));
    let env = Env { limits, now: Time::ZERO, wall: Wall::EPOCH };
    prepare(&mut core, &env, PARENT);
    let snapshot = summary::make(&core, &limits, JOB_PROJECT, env.now);
    assert_summary(&Document::Summary(snapshot.document), b"job", JOB_MARK);
}

#[test]
fn a_running_standing_task_without_a_follower_keeps_its_binding() {
    let (mut core, env) = named_fixture();
    let mut new = maker(&core, CAREFUL);
    new.flags.ended_by = tasks::EndedBy::Standing;
    make_from(&mut core, &env, tasks::Party::Person(PARTY), new);
    start(&mut core, &env, PARENT, FIRST);
    let before = core.tasks.task(PARENT).unwrap().clone();
    let session = before.session().expect("a running session");
    let mut stock = named_set(NEXT_SET + 1, GOAL, None);
    stock.charters = Box::default();
    let changes = [
        named_set(REVISION, GOAL, Some(runs(LEAD, STEWARD))),
        named_set(NEXT_SET, GOAL, Some(runs(DESIGNER, COORDINATOR))),
        stock,
    ];
    for input in changes {
        let revision = input.revision;
        let out = step(
            &mut core,
            &env,
            CoreEvent::Application(application::In::Charters { set: input, followers: Box::default() }),
        );
        assert_eq!(core.project_charters(PROJECT), revision);
        for output in &out {
            if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Activity(row))))) = output {
                assert!(
                    row.task != PARENT
                        || row.line != tasks::Line::SessionEnded { attempt: FIRST, end: tasks::SessionEnd::Rules },
                    "the running standing task was not stopped by the new set"
                );
            }
        }
        let row = core.tasks.task(PARENT).unwrap();
        assert_eq!((row.charters, row.scope()), (0, None));
        assert_eq!(row.phase, Phase::Active(Active::Running { attempt: FIRST }));
        assert_eq!(row.session().expect("the session stayed open").first, session.first);
        assert_eq!((row.executor(), row.settings.task), (before.executor(), before.settings.task));
        assert_eq!(
            (row.requester, row.funder, row.numbers.budget),
            (before.requester, before.funder, before.numbers.budget)
        );
    }
}
