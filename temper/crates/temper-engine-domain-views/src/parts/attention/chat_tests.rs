use super::*;
use jig_domain_contract::parts::LiveGoal;
use jig_domain_core::{
    Core, Limits, PartsAsk,
    documents::{MadePart, PartAsk},
};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_codec::Record;
use skein_lib::{Env, Queue, Reader, ReplyTo, Time, Token};
use temper_client_protocol_wire as wire;
use temper_engine_step_kit::{
    assignment::{funded_task, held_assignment},
    change_row::change_row,
    project_charters::owned_repository,
};

pub(in crate::parts) const PROJECT: u32 = 1;
pub(super) const PARTY: u64 = 1;
pub(super) const CHAT: u64 = 1;
pub(super) const FIRST: u64 = 2;
pub(super) const SECOND: u64 = 3;
pub(super) const DELEGATE: u64 = 4;
const SIZE: u32 = 4; // One chat, two changes and a change's delegate.
const CONNECTOR: u16 = 1;
const NOW: Wall = Wall::from_nanos(20);
const OLDEST: Wall = Wall::from_nanos(10);

fn task(core: &mut Core, env: &Env<tasks::Limits>, event: tasks::Event) {
    let mut out = Queue::uncapped();
    tasks::step(&mut core.tasks, env, event, &mut out);
    for request in &out {
        if let tasks::Request::Refused { .. } | tasks::Request::RestoreRefused { .. } = request {
            unreachable!("task fixture refused: {request:?}");
        }
    }
}

pub(super) fn chat() -> (Core, Limits) {
    let mut limits = jig_test_profile::limits().engine;
    limits.tasks.tasks = SIZE;
    limits.tasks.project_tasks = SIZE;
    limits.tasks.tree_tasks = SIZE;
    limits.tasks.depth = 2;
    limits.tasks.delegates = 2;
    let config = jig_test_profile::config(7);
    let declarations = config.declarations();
    let mut core = Core::new(config.core, &declarations, &limits).expect("chat fixture core");
    let env = Env { now: Time::ZERO, wall: NOW, limits: limits.tasks };
    let mut out = Queue::uncapped();
    people::step(
        &mut core.people,
        &env.with(limits.people),
        people::Event::Roles {
            project: PROJECT,
            holdings: Box::new([people::Holding { person: PARTY, role: people::Role::Owner }]),
        },
        &mut out,
    );
    task(&mut core, &env, tasks::Event::Check);
    task(&mut core, &env, tasks::Event::Restored);
    task(
        &mut core,
        &env,
        tasks::Event::OpenPeriod { reply_to: ReplyTo::new(Token::new(1)), project: PROJECT, period: 1, budget: 4 },
    );
    for (number, parent, budget) in
        [(CHAT, None, 4), (FIRST, Some(CHAT), 2), (SECOND, Some(CHAT), 1), (DELEGATE, Some(FIRST), 1)]
    {
        let executor = if number == CHAT {
            tasks::Executor::Agent { charter: 1 }
        } else {
            tasks::Executor::Procedure { connector: CONNECTOR, code: 1 }
        };
        let mut new = funded_task(number, PROJECT, executor, held_assignment().run.authority);
        new.numbers.budget = budget;
        new.authority.budget.spend = budget;
        let creator = if let Some(parent) = parent {
            new.funder = tasks::Funder::Task(parent);
            tasks::Party::Task(parent)
        } else {
            tasks::Party::Deployment { project: PROJECT }
        };
        task(
            &mut core,
            &env,
            tasks::Event::Make {
                reads_project: false,
                maker: None,
                places: Box::new([]),
                reply_to: ReplyTo::new(Token::new(number)),
                creator,
                batch: Box::new([new]),
            },
        );
    }
    (core, limits)
}

pub(in crate::parts) fn changes(project: u32, first: change::State, second: change::State) -> forge::Domain {
    let mut rows = [change_row(None), change_row(None)];
    rows[0].change.state = first;
    rows[1].change.state = second;
    with_changes(project, rows)
}

pub(super) fn with_changes(project: u32, rows: [forge::ChangeRow; 2]) -> forge::Domain {
    let limits = temper_engine_step_kit::start::limits().forge;
    let env = Env { now: Time::ZERO, wall: NOW, limits };
    let mut forge = forge::Domain::new(
        &limits,
        7,
        forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) },
        &[],
        &temper_limits_fixtures::start_forge::configured_forges(),
        false,
    )
    .expect("chat fixture forge");
    let mut repo = owned_repository(1);
    repo.project = project;
    let mut out = Queue::uncapped();
    forge.restore_begin(env.wall);
    forge::step(&mut forge, &env, forge::Event::Restore { record: forge::Stored::Repository(repo.clone()) }, &mut out);
    for (mut row, (number, branch)) in rows.into_iter().zip([(FIRST, b"temper/2"), (SECOND, b"temper/3")]) {
        row.task = number;
        row.change.task = number;
        row.repository = repo.provider;
        row.branch = branch.as_slice().into();
        row.change.since = NOW;
        forge::step(&mut forge, &env, forge::Event::Restore { record: forge::Stored::Change(Box::new(row)) }, &mut out);
        assert!(forge.change(number).is_some(), "restore the change in the requested forge step");
    }
    forge
}

pub(in crate::parts) const PRODUCING: change::State = change::State::Producing { requested: false };
pub(in crate::parts) const REPAIRING: change::State =
    change::State::Repairing { why: change::Repair::Ci, requested: true };

fn held(cause: change::Cause, since: Wall) -> change::State {
    change::State::Held { hold: change::Hold::new(cause, since), was: Box::new(PRODUCING) }
}

pub(super) fn read(core: &Core, forge: &forge::Domain, row: TaskLine) -> w::ChangePart {
    let facts = facts(core, &row);
    read_facts(forge, row, facts)
}

fn read_facts(forge: &forge::Domain, row: TaskLine, facts: TaskFacts) -> w::ChangePart {
    let MadePart::Made(bytes) = read_row_part(forge, row, facts, wire::CHANGE_PART) else {
        unreachable!("one made change part");
    };
    let mut reader = Reader::new(&bytes);
    w::ChangePart::decode(&w::CEILINGS, &mut reader).expect("client change part bytes")
}

pub(in crate::parts) fn read_row_part(forge: &forge::Domain, row: TaskLine, facts: TaskFacts, kind: u32) -> MadePart {
    let mut memory = Memory::new();
    let ask = PartsAsk {
        token: Token::new(1),
        party: PARTY,
        kinds: List::from_boxed(Box::new([PartAsk { owner: wire::FORGE, kind, version: wire::CLIENT_VERSION }])),
        rows: List::from_boxed(Box::new([row])),
        facts: List::from_boxed(Box::new([facts])),
    };
    let inputs = super::super::Inputs { card_paths: Map::with_capacity(0), recipe_words: Map::with_capacity(0) };
    read_row_part_with(&mut memory, forge, ask, inputs)
}

fn read_row_part_with(
    memory: &mut Memory,
    forge: &forge::Domain,
    ask: PartsAsk,
    inputs: super::super::Inputs,
) -> MadePart {
    let super::super::Next::Lines { parts, .. } =
        super::super::ask(memory, forge, CONNECTOR, CONNECTOR, ask, inputs, super::super::Full::NONE)
    else {
        unreachable!("line and record parts do not load")
    };
    let [part] = parts.as_slice() else { unreachable!("one part result, got {parts:?}") };
    part.clone()
}

pub(super) fn facts(core: &Core, row: &TaskLine) -> TaskFacts {
    use jig_domain_contract::parts::{Descendant, EndedCounts, TaskHold};
    let mut descendants = List::uncapped();
    for number in [FIRST, SECOND, DELEGATE] {
        let task = core.tasks.task(number).unwrap();
        let hold = match task.phase {
            tasks::Phase::Held { why, .. } => {
                Some(TaskHold { why, since: task.held_since.unwrap_or(task.phase_since) })
            }
            tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => None,
        };
        descendants.push(Descendant { task: number, hold, decision: None, live_goal: None }).unwrap();
    }
    let task = core.tasks.task(row.chip.number).unwrap();
    TaskFacts {
        work_origin_title: None,
        task: task.number,
        root: Some(task.root),
        executor: task.executor(),
        hold: None,
        hold_words: None,
        requester_name: None,
        requester_chain: List::with_capacity(0),
        question: None,
        requester_numbers: Box::new([]),
        goal: None,
        live_goal: None,
        milestone: None,
        concluded_at: None,
        pending: Box::new([]),
        delegates: List::with_capacity(0),
        delegate_lines: List::with_capacity(0),
        delegates_cut: false,
        live_delegates: 0,
        ended: EndedCounts { done: 0, failed: 0, cancelled: Some(0) },
        spent: 0,
        descendants,
    }
}

#[test]
fn a_change_recipe_joins_only_the_admitted_child_of_its_same_project_requester() {
    const NAME: &[u8] = b"qualify";
    let (core, limits) = chat();
    let mut forge = changes(PROJECT, PRODUCING, PRODUCING);
    let env = Env { now: Time::ZERO, wall: NOW, limits: temper_engine_step_kit::start::limits().forge };
    forge::step(
        &mut forge,
        &env,
        forge::Event::Delegated {
            task: FIRST,
            child: DELEGATE,
            kind: change::Delegate::Gate { number: 1, head: [1; 32] },
            close_at: None,
            recipe: Some(forge::change_way::DelegateRecipe { name: NAME.into(), doing: None }),
        },
        &mut Queue::uncapped(),
    );
    for (project, requester, task, expected) in [
        (PROJECT, FIRST, DELEGATE, Some(NAME)),
        (PROJECT, FIRST, SECOND, None),
        (PROJECT + 1, FIRST, DELEGATE, None),
        (PROJECT, SECOND, DELEGATE, None),
    ] {
        let mut row = d::task_line(&core, &limits, PARTY, core.tasks.task(task).unwrap(), None).unwrap();
        row.project = project;
        row.requester = tasks::Party::Task(requester);
        assert_eq!(read(&core, &forge, row).recipe.as_deref(), expected, "{project}/{requester}/{task}");
    }
}

#[test]
fn a_change_part_sends_only_its_own_step_in_its_project() {
    let (core, limits) = chat();
    let forge = changes(PROJECT, held(change::Cause::Repairs, OLDEST), REPAIRING);
    for (task, project, step) in [
        (FIRST, PROJECT, Some(w::ChangeStep::Building)),
        (SECOND, PROJECT, Some(w::ChangeStep::Repairing)),
        (CHAT, PROJECT, None),
        (DELEGATE, PROJECT, None),
        (FIRST, PROJECT + 1, None),
    ] {
        let mut row = d::task_line(&core, &limits, PARTY, core.tasks.task(task).unwrap(), None).unwrap();
        row.project = project;
        assert_eq!(read(&core, &forge, row).step, step, "project {project}, task {task}");
    }
}

#[test]
fn a_change_save_marks_step_moves_not_saves_with_the_same_step() {
    const DEPTH: u32 = 2;
    const HEAD: [u8; 32] = [1; 32];
    let forge = changes(PROJECT, PRODUCING, PRODUCING);
    let mut memory = Memory::new();
    restored(&mut memory, &forge);
    let (_, mut hot) = forge.change(FIRST).unwrap().clone().split();
    assert_eq!(change_saved(&mut memory, &forge, DEPTH, &hot), None, "restore seeds the saved step");

    hot.change.state = change::State::Gating { head: HEAD, asked: Box::new([]) };
    let marks = change_saved(&mut memory, &forge, DEPTH, &hot).expect("building to reviewing marks the change");
    assert!(marks.as_slice().contains(&FIRST));

    hot.change.state = change::State::CancellingGates { head: HEAD };
    assert_eq!(change_saved(&mut memory, &forge, DEPTH, &hot), None, "both states are reviewing");

    hot.change.state = change::State::Checking { head: HEAD };
    let marks = change_saved(&mut memory, &forge, DEPTH, &hot).expect("leaving a step marks the change");
    assert!(marks.as_slice().contains(&FIRST));
}

#[test]
fn a_change_leaving_its_repair_marks_its_goal_milestone_and_chat() {
    const DEPTH: u32 = 2;
    const HEAD: [u8; 32] = [1; 32];
    const GOAL: u64 = 30;
    const MILESTONE: u64 = 31;
    let mut first = change_row(None);
    first.change.state = REPAIRING;
    first.goal = Some(GOAL);
    first.milestone = Some(MILESTONE);
    let forge = with_changes(PROJECT, [first, change_row(None)]);
    let mut memory = Memory::new();
    restored(&mut memory, &forge);
    let (_, mut hot) = forge.change(FIRST).unwrap().clone().split();
    assert_eq!(change_saved(&mut memory, &forge, DEPTH, &hot), None, "restore seeds the saved repair");
    hot.change.state = change::State::Checking { head: HEAD };
    let marks = change_saved(&mut memory, &forge, DEPTH, &hot).expect("leaving the repair marks the piece");
    for task in [FIRST, GOAL, MILESTONE] {
        assert!(marks.as_slice().contains(&task), "task {task} is marked: {marks:?}");
    }
    assert_eq!(change_saved(&mut memory, &forge, DEPTH, &hot), None, "the same step marks nothing again");
}

#[test]
fn a_held_change_outside_the_live_tree_shows_on_its_goal_and_milestone_parts() {
    const RETAINED: u64 = 50;
    const MILESTONE: u64 = 51;
    let (core, limits) = chat();
    let row = chat_line(&core, &limits);
    let mut forge = changes(PROJECT, PRODUCING, PRODUCING);
    let mut retained = change_row(None);
    retained.task = RETAINED;
    retained.change.task = RETAINED;
    retained.repository = owned_repository(1).provider;
    retained.branch = b"temper/50".as_slice().into();
    retained.change.since = NOW;
    retained.change.state = held(change::Cause::Failed, OLDEST);
    retained.goal = Some(CHAT);
    retained.milestone = Some(MILESTONE);
    let env = Env { now: Time::ZERO, wall: NOW, limits: temper_engine_step_kit::start::limits().forge };
    let record = forge::Stored::Change(Box::new(retained));
    forge::step(&mut forge, &env, forge::Event::Restore { record }, &mut Queue::uncapped());
    let held = Some(w::Attention::ForgeHeld(w::AttentionForgeHeld { since: OLDEST.as_nanos(), hold: w::Hold::Failed }));
    assert_eq!(goal(&forge, &row, &facts(&core, &row), 0), held, "the goal's part");
    let mut milestone_row = row.clone();
    milestone_row.chip.number = MILESTONE;
    let totals = forge::MilestoneTotals {
        task: MILESTONE,
        done: 0,
        failed: 0,
        closed: 0,
        live: 0,
        ended: None,
        last_landing: None,
        spent: 0,
        reds: 0,
    };
    assert_eq!(milestone(&forge, &milestone_row, &facts(&core, &row), None, &totals), held, "the milestone's part");
}

fn chat_line(core: &Core, limits: &Limits) -> TaskLine {
    let row = core.tasks.task(CHAT).expect("live chat");
    d::task_line(core, limits, PARTY, row, None).expect("visible chat")
}

pub(in crate::parts) fn chat_facts() -> (TaskLine, TaskFacts) {
    let (core, limits) = chat();
    let row = chat_line(&core, &limits);
    let facts = facts(&core, &row);
    (row, facts)
}

#[test]
fn a_card_need_uses_the_questions_source_and_kept_reach() {
    use temper_protocol_reaches::{Class, Dial, Kind, Reach, Reason};
    use w::{NeedNode, NeedNodeKind};
    const CARD: u64 = 10;
    const QUESTION: u64 = 6;

    let mut row = change_row(None);
    row.questions.open = Box::new([change::Open {
        asker: DELEGATE,
        number: QUESTION,
        line: b"Add a dependency?".as_slice().into(),
        words: b"Add a dependency?".as_slice().into(),
        stands: change::Stands::Asked,
        person: None,
    }]);
    let mut forge = with_changes(PROJECT, [row, change_row(None)]);
    let (core, limits) = chat();
    let mut chat_context = core.tasks.run_context(CHAT).expect("chat context");
    chat_context.requester = tasks::Party::Person(PARTY);
    let copy = forge::CopyRecord::new(CHAT, 1, [1; 32]);
    let env = Env { now: Time::ZERO, wall: NOW, limits: temper_engine_step_kit::start::limits().forge };
    forge::step(
        &mut forge,
        &env,
        forge::Event::Restore { record: forge::Stored::Copy(Box::new(copy)) },
        &mut Queue::uncapped(),
    );
    forge.resource_claimed(
        jig_domain_contract::resources::Name { connector: CONNECTOR, path: Box::new([]) },
        chat_context,
    );

    let reach = Reach {
        kind: Kind::Dependency,
        class: Class::Ask,
        reason: Reason::Kind,
        under: 0,
        sets: 0,
        matched: 0,
        dial: Dial::AsSet,
        words: None,
    };
    forge.keep_chat_card(forge::ChatCard { chat: CHAT, card: CARD, asker: FIRST, question: QUESTION, reach });
    let source = core.tasks.run_context(FIRST).expect("question's source");
    let path = super::super::card_path(&forge, CHAT, &source).expect("source path");
    let mut row = chat_line(&core, &limits);
    let mut facts = facts(&core, &row);
    row.chip.number = CARD;
    facts.task = CARD;
    let need = super::super::need_part(&forge, &row.chip, tasks::Party::Task(CHAT), &facts, Some(&path))
        .expect("live card need");
    let link = need.card.expect("card link");
    assert_eq!(link.asker, FIRST);
    assert_eq!(link.question, QUESTION);
    assert_eq!(link.reach, temper_protocol_reaches::reach_record(&reach));
    assert_eq!(
        need.path.as_slice(),
        [
            NeedNode { task: DELEGATE, kind: NeedNodeKind::Build },
            NeedNode { task: FIRST, kind: NeedNodeKind::Change },
            NeedNode { task: CHAT, kind: NeedNodeKind::Chat },
        ]
    );
}

#[test]
fn a_chat_joins_its_changes_and_their_live_tasks_in_attention_order() {
    let (mut core, limits) = chat();
    for (story, first, second, expected) in [
        ("no facts", PRODUCING, PRODUCING, None),
        (
            "repairing",
            PRODUCING,
            REPAIRING,
            Some(w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci })),
        ),
        (
            "hold outranks a repair",
            REPAIRING,
            held(change::Cause::Repairs, OLDEST),
            Some(w::Attention::ForgeHeld(w::AttentionForgeHeld { since: OLDEST.as_nanos(), hold: w::Hold::Repairs })),
        ),
        (
            "older before lower",
            held(change::Cause::Failed, NOW),
            held(change::Cause::Repairs, OLDEST),
            Some(w::Attention::ForgeHeld(w::AttentionForgeHeld { since: OLDEST.as_nanos(), hold: w::Hold::Repairs })),
        ),
        (
            "lower breaks a tie",
            held(change::Cause::Failed, OLDEST),
            held(change::Cause::Repairs, OLDEST),
            Some(w::Attention::ForgeHeld(w::AttentionForgeHeld { since: OLDEST.as_nanos(), hold: w::Hold::Failed })),
        ),
    ] {
        let forge = changes(PROJECT, first, second);
        assert_eq!(read(&core, &forge, chat_line(&core, &limits)).attention, expected, "{story}");
    }

    let env = Env { now: Time::ZERO, wall: OLDEST, limits: limits.tasks };
    let why = tasks::Hold::EffectFailed;
    task(&mut core, &env, tasks::Event::HoldTask { task: DELEGATE, why });
    let forge = changes(PROJECT, REPAIRING, PRODUCING);
    let got = read(&core, &forge, chat_line(&core, &limits)).attention;
    let Some(w::Attention::Held(held)) = got else { unreachable!("the delegate's hold outranks the repair: {got:?}") };
    assert_eq!((held.task, held.since), (DELEGATE, OLDEST.as_nanos()));
}

#[test]
fn a_nested_task_hold_repairs_only_with_its_own_goal_or_closer() {
    const GOAL: LiveGoal = LiveGoal { task: CHAT, hold: None, closer: Some(FIRST) };
    const GOAL_PAUSED: TaskHold = TaskHold { why: tasks::Hold::Placed { hold: 1 }, since: NOW };
    let (mut core, limits) = chat();
    let env = Env { now: Time::ZERO, wall: OLDEST, limits: limits.tasks };
    task(&mut core, &env, tasks::Event::HoldTask { task: DELEGATE, why: tasks::Hold::EffectFailed });
    let row = chat_line(&core, &limits);
    let facts = facts(&core, &row);
    let forge = changes(PROJECT, PRODUCING, PRODUCING);
    for (goal_hold, decision, repairing) in [
        (None, HoldDecision::Task(CHAT), true),
        (None, HoldDecision::Task(FIRST), true),
        (None, HoldDecision::Task(SECOND), false),
        (None, HoldDecision::Rejected, false),
        (None, HoldDecision::OutsideProject, false),
        (Some(GOAL_PAUSED), HoldDecision::Task(FIRST), false),
    ] {
        let mut facts = facts.clone();
        facts.hold = goal_hold;
        let child = facts.descendants.get_mut(2).expect("nested task");
        child.live_goal = Some(LiveGoal { hold: goal_hold, ..GOAL });
        child.decision = Some(decision);
        let got = read_facts(&forge, row.clone(), facts).attention;
        let (repair, payload) = match got {
            Some(w::Attention::HeldRepairing(payload)) => (true, payload),
            Some(w::Attention::Held(payload)) => (false, payload),
            other => panic!("expected the task's hold: {other:?}"),
        };
        assert_eq!(repair, repairing, "{decision:?}");
        assert_eq!((payload.task, payload.since), (DELEGATE, OLDEST.as_nanos()));
        assert_eq!(
            temper_client_domain::parts::decode_hold_category(&payload.hold),
            Some(jig_client::contract::HoldCategory::EffectFailed),
        );
    }
}

#[test]
fn an_older_placed_hold_does_not_hide_an_unresolved_hold() {
    const PLACED: u64 = 1;
    let (row, mut facts) = chat_facts();
    let child = facts.descendants.get_mut(0).expect("first change");
    child.hold = Some(TaskHold { why: tasks::Hold::Placed { hold: PLACED }, since: OLDEST });
    let forge = changes(PROJECT, PRODUCING, held(change::Cause::Failed, NOW));
    assert_eq!(
        read_facts(&forge, row, facts).attention,
        Some(w::Attention::ForgeHeld(w::AttentionForgeHeld { since: NOW.as_nanos(), hold: w::Hold::Failed })),
    );
}

#[test]
fn an_independent_forge_hold_is_not_relabelled_as_repairing() {
    let (row, mut facts) = chat_facts();
    let child = facts.descendants.get_mut(0).expect("first change");
    child.hold = Some(TaskHold { why: tasks::Hold::Budget, since: OLDEST });
    child.live_goal = Some(LiveGoal { task: CHAT, hold: None, closer: None });
    child.decision = Some(HoldDecision::Task(CHAT));
    let forge = changes(PROJECT, held(change::Cause::Failed, NOW), PRODUCING);
    assert_eq!(
        read_facts(&forge, row, facts).attention,
        Some(w::Attention::ForgeHeld(w::AttentionForgeHeld { since: NOW.as_nanos(), hold: w::Hold::Failed })),
    );
}

pub(in crate::parts) fn blamed_red(row: &TaskLine) -> forge::findings::Finding {
    use forge::findings as f;
    f::Finding {
        filed_tests: None,
        proof: None,
        claims: 0,
        claim: None,
        rate: None,
        trials: None,
        ask: None,
        proved: None,
        project: row.project,
        number: 1,
        kind: f::FindingKind::Red,
        severity: f::Severity::High,
        area: None,
        state: f::FindingState::New,
        title: b"Prior landing failed".as_slice().into(),
        body: Box::new([]),
        filer: f::Filer::Task(FIRST),
        at: OLDEST,
        why: None,
        hander: None,
        goal: None,
        reason: None,
        signature: None,
        seen: None,
        blame: Some(f::FindingBlame {
            strength: f::BlameStrength::Owned,
            landings: Box::new([f::BlamedLanding {
                commit: [1; 32],
                goals: Box::new([f::BlamedGoal { goal: row.chip.number, milestone: None, person: None }]),
                members: Box::new([]),
            }]),
            moved: None,
        }),
        cleared: None,
        repair: None,
        escalation: None,
        holding: None,
    }
}

#[test]
fn a_goals_change_part_does_not_carry_its_failure_or_reds() {
    let (core, limits) = chat();
    let mut row = chat_line(&core, &limits);
    row.tracked = Some(1);
    let mut forge = changes(PROJECT, PRODUCING, PRODUCING);
    let red = blamed_red(&row);
    let env = Env { now: Time::ZERO, wall: NOW, limits: temper_engine_step_kit::start::limits().forge };
    forge::step(
        &mut forge,
        &env,
        forge::Event::Restore { record: forge::Stored::Finding(red) },
        &mut Queue::uncapped(),
    );
    assert_eq!(
        goal(&forge, &row, &facts(&core, &row), forge.goal_reds_owed(row.project, row.chip.number)),
        Some(w::Attention::Reds(w::AttentionReds { owed: 1 }))
    );
    assert_eq!(read(&core, &forge, row.clone()).attention, None);

    row.ended_at = Some(NOW);
    row.chip.details.ending = Some(d::Ending::Failed(d::Text { bytes: b"No result".as_slice().into(), cut: false }));
    assert_eq!(
        goal(&forge, &row, &facts(&core, &row), forge.goal_reds_owed(row.project, row.chip.number)),
        Some(w::Attention::Failed(w::AttentionFailed { at: Some(NOW.as_nanos()) }))
    );
    assert_eq!(read(&core, &forge, row).attention, None);
}

fn kept_goal_part(memory: &mut Memory, forge: &forge::Domain, row: &TaskLine, facts: &TaskFacts) -> w::GoalPart {
    use super::super::{Making, make};
    let inputs = super::super::Inputs { card_paths: Map::with_capacity(0), recipe_words: Map::with_capacity(0) };
    let Making::Made(MadePart::Made(bytes)) = make(memory, forge, row, facts, &inputs, wire::GOAL_PART) else {
        unreachable!("kept notes let the goal part answer from memory")
    };
    wire::decode_goal_part(&bytes, &w::CEILINGS).expect("goal part")
}

#[test]
fn a_finding_mark_refreshes_the_count_beneath_an_unchanged_hold() {
    use super::super::Notes;
    use forge::findings::{FindingCleared, FindingWrite};
    const OWED: u32 = 1; // One uncleared finding blames the goal.
    let (row, facts) = chat_facts();
    let mut forge = changes(PROJECT, held(change::Cause::Failed, OLDEST), PRODUCING);
    let limits = temper_engine_step_kit::start::limits().forge;
    let mut memory = Memory::new();
    memory.entry(row.project, row.chip.number).notes = Some(Notes { report: None, document: None });
    let original = kept_goal_part(&mut memory, &forge, &row, &facts);
    let hold = Some(w::Attention::ForgeHeld(w::AttentionForgeHeld { since: OLDEST.as_nanos(), hold: w::Hold::Failed }));
    assert_eq!((original.attention, original.reds_owed), (hold.clone(), 0));

    let red = blamed_red(&row);
    let cleared = forge::findings::Finding { cleared: Some(FindingCleared { run: 1, at: NOW }), ..red.clone() };
    for (finding, owed) in [(red, OWED), (cleared, 0)] {
        let mut out = Queue::uncapped();
        forge.commit_finding(&limits, FindingWrite { row: finding, erase: None }, &mut out);
        let mut marked = false;
        for request in &out {
            marked |= *request == (forge::Request::PartMarked { task: row.chip.number });
        }
        assert!(marked, "finding write marks the goal part");
        let part = kept_goal_part(&mut memory, &forge, &row, &facts);
        assert_eq!((part.attention, part.reds_owed), (hold.clone(), owed));
    }
}

fn refused_close() -> (forge::Domain, TaskLine, TaskFacts) {
    let (row, mut facts) = chat_facts();
    let child = facts.descendants.get_mut(2).expect("close change under its closer");
    assert_eq!(child.task, DELEGATE);
    child.hold = Some(TaskHold { why: tasks::Hold::EffectFailed, since: OLDEST });
    child.decision = Some(HoldDecision::Task(CHAT));
    child.live_goal = Some(LiveGoal { task: CHAT, hold: None, closer: Some(FIRST) });
    (refused_close_rows(None), row, facts)
}

fn refused_close_rows(failures: Option<forge::CloseFailures>) -> forge::Domain {
    use temper_engine_domain_forge_closer as c;
    let mut forge = changes(PROJECT, PRODUCING, PRODUCING);
    let env = Env { now: Time::ZERO, wall: NOW, limits: temper_engine_step_kit::start::limits().forge };
    let mut out = Queue::uncapped();
    let mut close = change_row(None);
    close.task = DELEGATE;
    close.change.task = DELEGATE;
    close.repository = owned_repository(1).provider;
    close.goal = Some(CHAT);
    close.close = Some(b"close request".as_slice().into());
    close.close_failures = failures;
    close.change.state = change::State::Held {
        was: Box::new(change::State::Producing { requested: true }),
        hold: change::Hold::new(change::Cause::CloseRefused, OLDEST),
    };
    forge::step(&mut forge, &env, forge::Event::Restore { record: forge::Stored::Change(Box::new(close)) }, &mut out);
    let closer = forge::CloserRow {
        task: FIRST,
        goal: CHAT,
        closer: c::Closer { running: Some(c::Running { step: c::Step::Close, change: DELEGATE }), ..c::Closer::new() },
        making: None,
        close_changes: Box::new([DELEGATE]),
        catch_up_changes: Box::new([]),
        superseded: Box::new([]),
        landing_changes: Box::new([]),
        done: false,
        relay: c::relay::Relay::new(),
    };
    forge::step(&mut forge, &env, forge::Event::Restore { record: forge::Stored::Closer(closer) }, &mut out);
    forge
}

pub(in crate::parts) fn own_refused_close(failures: forge::CloseFailures) -> (forge::Domain, TaskLine, TaskFacts) {
    const FAILED_CHECK_JOB: u32 = 1;
    let (mut core, limits) = chat();
    let env = Env { now: Time::ZERO, wall: OLDEST, limits: limits.tasks };
    let why = forge::hold_account::task_hold_kind(change::Cause::CloseRefused);
    task(&mut core, &env, tasks::Event::HoldTask { task: DELEGATE, why });
    let row = d::task_line(&core, &limits, PARTY, core.tasks.task(DELEGATE).unwrap(), None).unwrap();
    let mut facts = facts(&core, &row);
    facts.descendants.clear();
    facts.hold = Some(TaskHold { why, since: OLDEST });
    facts.live_goal = Some(LiveGoal { task: CHAT, hold: None, closer: Some(FIRST) });
    facts.requester_numbers = Box::new([FIRST, CHAT]);
    facts.ended.failed = FAILED_CHECK_JOB;
    (refused_close_rows(Some(failures)), row, facts)
}

#[test]
fn a_refused_close_keeps_its_special_reason_while_routing() {
    let (forge, row, mut facts) = refused_close();
    facts.descendants.get_mut(2).expect("close change").decision = None;
    let got = read_facts(&forge, row, facts).attention;
    let Some(w::Attention::CloseRepairing(repair)) = got else { panic!("expected close-specific repair: {got:?}") };
    assert_eq!(repair.refusal, Some(w::CloseFailures { names: List::with_capacity(0), more: 0 }));
}

#[test]
fn a_close_waiting_outside_its_goal_or_rejected_stays_held() {
    const OUTSIDE_GOAL: u64 = 29;
    let (forge, row, mut facts) = refused_close();
    let held =
        Some(w::Attention::ForgeHeld(w::AttentionForgeHeld { hold: w::Hold::CloseRefused, since: OLDEST.as_nanos() }));
    for decision in [HoldDecision::Task(OUTSIDE_GOAL), HoldDecision::OutsideProject, HoldDecision::Rejected] {
        facts.descendants.get_mut(2).unwrap().decision = Some(decision);
        assert_eq!(goal(&forge, &row, &facts, 0), held, "{decision:?}");
    }
}

#[test]
fn the_goals_own_hold_outranks_its_close_repair() {
    let (forge, row, mut facts) = refused_close();
    facts.hold = Some(TaskHold { why: tasks::Hold::EffectFailed, since: NOW });
    facts.descendants.get_mut(2).unwrap().decision = Some(HoldDecision::OutsideProject);
    let Some(w::Attention::Held(held)) = goal(&forge, &row, &facts, 0) else { unreachable!("goal hold") };
    assert_eq!(held.task, CHAT);
}

#[test]
fn an_ended_goal_does_not_inherit_a_close_repair() {
    let (forge, mut row, mut facts) = refused_close();
    row.chip.phase = PhaseLine::Ended;
    let held =
        Some(w::Attention::ForgeHeld(w::AttentionForgeHeld { hold: w::Hold::CloseRefused, since: OLDEST.as_nanos() }));
    // The part can be answered at the end edge, before the connector forgets its closer.
    assert_eq!(goal(&forge, &row, &facts, 0), held);
    facts.descendants.clear();
    assert_eq!(goal(&forge, &row, &facts, 0), held);
}

#[test]
fn whole_goal_counts_use_direct_live_delegates_not_descendants() {
    use super::super::Notes;
    const DIRECT: u32 = 2; // The fixture has two direct children and a grandchild.
    let (row, mut facts) = chat_facts();
    let forge = changes(PROJECT, PRODUCING, PRODUCING);
    let mut memory = Memory::new();
    memory.entry(row.project, row.chip.number).notes = Some(Notes { report: None, document: None });
    facts.live_delegates = DIRECT;
    assert_eq!(kept_goal_part(&mut memory, &forge, &row, &facts).live_tasks, Some(DIRECT));
    facts.root = None;
    assert_eq!(kept_goal_part(&mut memory, &forge, &row, &facts).live_tasks, None);
}
