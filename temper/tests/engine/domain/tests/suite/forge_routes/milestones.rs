//! The forge keeps milestone rows, never milestone issues (domain/milestones.md, 8).
use super::goal_landing::{ended, finish_goal, mine, row};
use super::*;
const STEPS: u32 = 1000;

pub(super) fn ask(world: &mut World, key: u8, ask: jig_domain_people::PartyIntent) -> people::Outcome {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: world.signed_in.expect("owner"),
                    key: [key; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    world.until(Until::Ready);
    world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Core(jig_domain_core::Record::People(people::Stored::Answer { key: request, outcome, .. }))
                if request.key == [key; 16] =>
            {
                Some(outcome.clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("party request {key} answered: {:?}", world.web_replies))
}
const MILESTONE: &[u8] = b"milestone";
const WIDE_MILESTONE: &[u8] = b"branch-milestone";

pub(crate) fn milestone(world: &mut World, words: &[u8]) -> u64 {
    milestone_with_budget(world, 180, words, 400)
}

pub(super) fn milestone_with_budget(world: &mut World, key: u8, words: &[u8], budget: u64) -> u64 {
    start_milestone(world, key, words, budget, MILESTONE)
}

pub(crate) fn branch_milestone(world: &mut World, words: &[u8]) -> u64 {
    start_milestone(world, 180, words, 400, WIDE_MILESTONE)
}

fn start_milestone(world: &mut World, key: u8, words: &[u8], budget: u64, way: &[u8]) -> u64 {
    let mut call = work::call(Some(way));
    call.words = words.into();
    call.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: Some(budget) });
    call.values.priority = Some(1);
    let task = goal_branch::start_goal(world, key, call);
    world.until(Until::Ready);
    task
}

pub(super) fn stored(world: &World, task: u64) -> &forge_top::MilestoneRow {
    let Some(Record::Forge { row }) = world.store.rows.get(&Key::Forge(forge_top::Key::Milestone(task))) else {
        panic!("milestone {task} stored")
    };
    let forge_top::Stored::Milestone(row) = row.as_ref() else { panic!("milestone row") };
    row
}
pub(crate) fn conclude_with_goal(world: &mut World, milestone: u64, goal: &engine::Assignment) {
    ask(
        world,
        182,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Conclude { task: milestone },
        ),
    );
    finish_goal(world, goal);
}
fn no_issue(world: &World, task: u64) {
    assert!(!world.store.rows.contains_key(&Key::Forge(forge_top::Key::Issue(task))), "milestones have no issues");
    assert!(!world.store.rows.values().any(|record| matches!(record, Record::Forge { row } if matches!(row.as_ref(), forge_top::Stored::Subscription(subscription) if subscription.task == task))), "milestones have no topics");
}
fn goal(world: &mut World, milestone: u64, own_branch: bool) -> engine::Assignment {
    goal_with_words(world, milestone, own_branch, b"Make a small fix on my branch")
}
pub(super) fn goal_with_words(world: &mut World, milestone: u64, own_branch: bool, words: &[u8]) -> engine::Assignment {
    goal_with_budget(world, 181, milestone, own_branch, words, 300)
}
pub(crate) fn goal_with_budget(
    world: &mut World,
    key: u8,
    milestone: u64,
    own_branch: bool,
    words: &[u8],
    budget: u64,
) -> engine::Assignment {
    goal_with_room(world, key, milestone, own_branch, words, budget, 10)
}

pub(super) fn goal_with_room(
    world: &mut World,
    key: u8,
    milestone: u64,
    own_branch: bool,
    words: &[u8],
    budget: u64,
    room: u32,
) -> engine::Assignment {
    let mut call = gathered_goal(milestone, words, budget, Box::new([]));
    call.values.priority = Some(0);
    let task = temper_engine_domain_world::starting::task(
        world,
        key,
        call,
        if own_branch { WIDE_MILESTONE } else { MILESTONE },
    );
    world.until(Until::ForgeReplies);
    let run = world.assigned.iter().find(|run| run.task == task).expect("goal assigned").clone();
    let delegation = &live_task(world, task).authority.delegation;
    assert!(delegation.tasks >= room, "room for the story's children: expected {room}, got {delegation:?}");
    run
}

fn gathered_goal(milestone: u64, words: &[u8], budget: u64, after: Box<[u64]>) -> engine::StartWork {
    let mut call = work::call(None);
    call.into = Some(milestone);
    call.words = words.into();
    call.after = after;
    call.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: Some(budget) });
    call
}

pub(crate) fn world() -> World {
    world_with_tree(None)
}

fn world_with_tree(tree_tasks: Option<u32>) -> World {
    let world = World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits {
            slots: Some(2),
            tree_tasks,
            spec_bytes: Some(1024),
            delegation_depth: Some(5),
            ..StoryLimits::default()
        }),
    );
    let mut world = method(world);
    world.send(protocol::hello_slots(Token::new(7), 2, Box::new([])));
    world
}

pub(super) fn method(mut world: World) -> World {
    goal_branch::method_room(&mut world);
    let held = milestone_way(true);
    let direct = milestone_way(false);
    work::method_world(world, &[
        (b".temper/ways.toml", b"offer = ['milestone', 'branch-milestone', 'untracked']\n[defaults]\ngates = { base = [], held = [] }\n"),
        (b".temper/ways/milestone.toml", direct.as_bytes()),
        (b".temper/ways/branch-milestone.toml", held.as_bytes()),
        (b".temper/ways/untracked.toml", UNTRACKED),
        goal_branch::COORDINATOR,
        goal_branch::BUILDER,
    ])
}

const UNTRACKED: &[u8] = br#"
headline = "Untracked coordinator"
start = "goal"
[tasks.goal]
executor = { agent = "coordinator" }
contract = "report"
tracked = false
delegates = { change = {} }
[tasks.change]
executor = "change"
into = "base"
producer = "build"
gates = []
[tasks.build]
executor = { agent = "builder" }
contract = "change"
"#;

fn milestone_way(held: bool) -> String {
    let holds = if held { "holds = ['branch']\nlands = 'whole'\ninto = 'base'\ngates = []" } else { "" };
    let into = if held { "parent" } else { "base" };
    format!(
        r#"
headline = "Milestone"
start = "milestone"
[tasks.milestone]
executor = "gathering"
gathers = "goal"
[tasks.goal]
executor = {{ agent = "coordinator" }}
contract = "report"
tracked = true
priority = 0
{holds}
delegates = {{ change = {{}} }}
[tasks.change]
executor = "change"
into = "{into}"
producer = "build"
gates = []
[tasks.build]
executor = {{ agent = "builder" }}
contract = "change"
"#
    )
}

fn registered(world: &mut World, goal: &engine::Assignment) -> forge_top::ChangeRow {
    let before = world.assigned.len();
    let Some(engine::CallAnswer::Delegated(made)) = mine(world, goal, 101, br#"{"words":"Small fix"}"#) else {
        panic!("change registered")
    };
    let row = row(world, made[0].task);
    reviews::next_assignment(world, before);
    row
}

fn finish_registered(world: &mut World, goal: &engine::Assignment, row: &forge_top::ChangeRow) {
    let producer = world.assigned.last().expect("change producer").clone();
    assert_ne!(producer.task, goal.task);
    let base = goal_branch::branch_tip(world, &row.base);
    let head = early_start::push(world, &producer, base, b"file");
    goal_landing::status(world, head, raw::Check::Passed);
    early_start::finish(world, &producer, b"Small fix");
    await_landed(world, row.task);
    if let Some(milestone) = row.milestone {
        conclude_with_goal(world, milestone, goal);
    } else {
        finish_goal(world, goal);
    }
}

#[test]
fn a_milestones_change_keeps_its_goals_person_title_and_draft() {
    let mut world = world();
    let milestone = milestone(&mut world, b"Red findings");
    let tasks::Party::Person(person) = live_task(&world, milestone).requester else { panic!("milestone maker") };
    let goal = goal_with_words(
        &mut world,
        milestone,
        false,
        b"R2 Reds blamed\n\nDraft: temper/docs/design/draft/after-landing-repairs.md \t\r\nDraft: ignored\nmore",
    );
    let row = registered(&mut world, &goal);
    assert_eq!((row.goal, row.milestone, row.person), (Some(goal.task), Some(milestone), Some(person)));
    assert_eq!(row.goal_title.as_deref(), Some(b"R2 Reds blamed".as_slice()));
    assert_eq!(row.draft.as_deref(), Some(b"temper/docs/design/draft/after-landing-repairs.md".as_slice()));
    finish_registered(&mut world, &goal, &row);
    world.close();
}

#[test]
fn a_direct_goals_change_keeps_its_person_without_a_draft() {
    let (mut world, goal, _) = goal_branch::running_goal();
    let tasks::Party::Person(person) = live_task(&world, goal.task).requester else { panic!("direct requester") };
    let row = registered(&mut world, &goal);
    assert_eq!((row.goal, row.milestone, row.person), (Some(goal.task), None, Some(person)));
    assert_eq!(row.goal_title.as_deref(), Some(b"Make a small fix on my branch".as_slice()));
    assert_eq!(row.draft, None);
    finish_registered(&mut world, &goal, &row);
    world.close();
}

#[test]
fn an_untracked_changes_row_keeps_no_goal_facts() {
    let mut world = world();
    let mut call = goal_branch::goal_request(goal_branch::DEFAULT_WORDS);
    call.way = Some(b"untracked".as_slice().into());
    call.values.priority = None;
    let goal = goal_branch::assign_goal(&mut world, 181, call);
    let row = registered(&mut world, &goal);
    assert_eq!((row.goal, row.milestone, row.person), (None, None, None));
    assert_eq!(row.goal_title, None);
    assert_eq!(row.draft, None);
    finish_registered(&mut world, &goal, &row);
    world.close();
}

#[test]
fn a_changes_goal_words_keep_the_first_draft_trimmed_and_fit_at_utf8_boundaries() {
    let mut world = world();
    let milestone = milestone(&mut world, b"Red findings");
    let title = "é".repeat(130);
    let path = "€".repeat(87);
    let words = format!("{title}\nnot Draft: ignored\nDraft: {path} \t\r\nDraft: ignored");
    let goal = goal_with_words(&mut world, milestone, false, words.as_bytes());
    let row = registered(&mut world, &goal);
    assert_eq!(row.goal_title.as_deref(), Some(format!("{}…", "é".repeat(126)).as_bytes()));
    assert_eq!(row.draft.as_deref(), Some(format!("{}…", "€".repeat(84)).as_bytes()));
    finish_registered(&mut world, &goal, &row);
    world.close();
}

/// Kept beside the kit's `a_milestones_dependent_goal_starts_when_the_first_ends`: this one's point is
/// starting at the first goal's landing with the tiers silent (wait = Landed), which the port drops with its tiers.
#[test]
fn a_milestones_dependent_goal_starts_when_the_first_ends_at_its_landing() {
    use temper_engine_domain_world::tier_runs::{self, LANDING_TICKS, Tier, task, tier, until};
    let mut brief = temper_limits_fixtures::small().root.brief;
    brief.briefs = 4;
    let mut world = World::configured_limits(
        true,
        true,
        false,
        STEPS,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits {
            // Do not let even the baseline tier run produce a judgement.
            tier: Some(Tier { wait: temper_engine_domain_forge_change::Wait::Landed, silent: true, ..Tier::default() }),
            brief: Some(brief),
            slots: Some(4),
            tasks: Some(32),
            tree_tasks: Some(64),
            task_delegates: Some(16),
            authority_batch: Some(8),
            tasks_batch: Some(8),
            result_bytes: Some(1024),
            delegation_depth: Some(5),
            ..StoryLimits::default()
        }),
    )
    .with_goal_closer();
    world.env.limits.tasks.project_goals = 3; // The milestone and its two goals coexist.
    let client = world.env.limits.forge.client;
    let mut world = method(world.with_forge_client(client));
    world.send(protocol::hello_slots(Token::new(7), 4, Box::new([])));
    let milestone = branch_milestone(&mut world, b"Two goals");
    let first = temper_engine_domain_world::starting::task(
        &mut world,
        181,
        gathered_goal(milestone, goal_branch::DEFAULT_WORDS, 200, Box::new([])),
        WIDE_MILESTONE,
    );
    let second = temper_engine_domain_world::starting::task(
        &mut world,
        182,
        gathered_goal(milestone, b"Wait for the first goal", 200, Box::new([first])),
        WIDE_MILESTONE,
    );
    assert_eq!(task(&world, first).requester, tasks::Party::Task(milestone));
    assert_eq!(task(&world, second).requester, tasks::Party::Task(milestone));
    assert_eq!(task(&world, second).dependencies.as_ref(), &[first]);
    assert!(!world.assigned.iter().any(|run| run.task == second));
    let goal = reviews::next_assignment(&mut world, 0);
    assert_eq!(goal.task, first);
    let change = tiers::produce(&mut world, &goal, 93, b"file", b"first goal's work");
    await_landed(&mut world, change);
    let (landing, _) = land_goal_branch(&mut world, milestone, &goal);
    let dependent = task(&world, second);
    let waiting = format!("dependent {second} starts at the first goal's landing: {:?}", dependent.phase);
    until(&mut world, LANDING_TICKS, &waiting, |world| world.assigned.iter().any(|run| run.task == second));
    assert!(matches!(task(&world, first).phase, tasks::Phase::Ended(tasks::Ending::Done(_))));
    assert!(matches!(task(&world, change).phase, tasks::Phase::Ended(tasks::Ending::Done(_))));
    assert!(tiers::result(&world, landing).contains("Ended at landing; after landing judges it later."));
    assert_eq!(tier(&world).record.sequence, 0, "no tier judgement releases the dependent");
    assert_eq!(tier_runs::red_news(&world, second).len(), 0);
}

#[test]
fn a_milestones_first_projection_keeps_its_project_and_utf8_name_without_an_issue() {
    for (words, name) in [
        (b"Store shape\n\nIts words".to_vec(), b"Store shape".to_vec()),
        (format!("{}€\nWords", "é".repeat(127)).into_bytes(), "é".repeat(127).into_bytes()),
    ] {
        let mut world = world();
        let milestone = milestone(&mut world, &words);
        assert_eq!(
            stored(&world, milestone),
            &forge_top::MilestoneRow {
                project: 1,
                task: milestone,
                name: name.into_boxed_slice(),
                last_landing: None,
                ended: None
            }
        );
        no_issue(&world, milestone);
        assert!(world.writes.is_empty(), "no milestone issue is made or updated");
        world.close();
    }
}
fn land(world: &mut World, goal: &engine::Assignment, call: u64, landing: Option<&str>) -> u64 {
    let before = world.assigned.len();
    let input = match landing {
        Some(landing) => format!("{{\"words\":\"Small fix\",\"landing\":\"{landing}\"}}"),
        None => r#"{"words":"Small fix"}"#.into(),
    };
    let answer = mine(world, goal, call, input.as_bytes());
    let Some(engine::CallAnswer::Delegated(made)) = answer else {
        panic!(
            "change {call}: {answer:?}; errors={:?}; replies={:?}; goal={:?}",
            world.call_errors,
            world.answers,
            live_task(world, goal.task).phase
        )
    };
    let task = made[0].task;
    let producer = reviews::next_assignment(world, before);
    let base = goal_branch::branch_tip(world, &row(world, task).base);
    let head = early_start::push(world, &producer, base, format!("file-{call}").as_bytes());
    goal_landing::status(world, head, raw::Check::Passed);
    early_start::finish(world, &producer, b"Small fix");
    await_landed(world, task);
    task
}
fn await_landed(world: &mut World, task: u64) {
    for _ in 0..STEPS {
        world.tick();
        if ended(world, task).is_some() {
            break;
        }
    }
    assert!(
        matches!(row(world, task).change.state, temper_engine_domain_forge_change::State::Landed { .. }),
        "{:?}",
        row(world, task)
    );
    world.until(Until::Ready);
}
#[test]
fn a_milestones_goal_lands_its_changes_on_its_tree_branch_then_lands_it_whole() {
    let mut world = world();
    goal_landing::project_plan(&mut world);
    let milestone = branch_milestone(&mut world, b"Store shape");
    let main = goal_branch::branch_tip(&mut world, b"main");
    let goal = goal(&mut world, milestone, true);
    let branch = format!("temper/{milestone}/g{}", goal.task).into_bytes();
    let old_branch = format!("temper/{}/g{}", goal.task, goal.task).into_bytes();
    assert_eq!(goal_branch::forge_hold(&world, &branch).expect("goal holds tree branch").task, goal.task);
    assert!(goal_branch::forge_hold(&world, &old_branch).is_none());
    assert_eq!(goal_branch::branch_tip(&mut world, &branch), main);
    assert_eq!(stored(&world, milestone).last_landing, None);

    let first = land(&mut world, &goal, 101, None);
    assert_eq!(row(&world, first).base.as_ref(), branch);
    let first_tip = goal_branch::branch_tip(&mut world, &branch);
    assert_ne!(first_tip, main);
    assert_eq!(goal_branch::branch_tip(&mut world, b"main"), main);
    assert_eq!(stored(&world, milestone).last_landing, None);

    let second = land(&mut world, &goal, 102, Some("goal"));
    assert_eq!(row(&world, second).base.as_ref(), branch);
    let second_tip = goal_branch::branch_tip(&mut world, &branch);
    assert_ne!(second_tip, first_tip);
    assert_eq!(goal_branch::branch_tip(&mut world, b"main"), main);
    assert_eq!(stored(&world, milestone).last_landing, None);

    let assigned = world.assigned.len();
    let landing = super::goal_closer::start_landing(&mut world, &goal);
    assert_eq!(row(&world, landing).branch.as_ref(), branch);
    assert_eq!(row(&world, landing).base.as_ref(), b"main");
    assert_eq!(world.assigned.len(), assigned, "landing the whole branch needs no producer");
    goal_landing::status(&mut world, second_tip, raw::Check::Passed);
    await_landed(&mut world, landing);
    let landed = goal_branch::branch_tip(&mut world, b"main");
    assert_ne!(landed, main);
    for path in [b"file-101", b"file-102"] {
        assert_eq!(
            world.external(1, raw::Op::Read(raw::Read::File { commit: landed, path: path.as_slice().into() })),
            raw::Answer::File(b"added".as_slice().into()),
        );
    }
    let temper_engine_domain_forge_change::State::Landed { since, .. } = row(&world, landing).change.state else {
        panic!("whole goal landed")
    };
    assert_eq!(
        stored(&world, milestone).last_landing,
        Some(forge_top::MilestoneLanding { at: since, goal: goal.task, change: landing }),
    );
    world.renew_sign_in();
    ask(
        &mut world,
        182,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Conclude { task: milestone },
        ),
    );
    finish_goal(&mut world, &goal);
    world.close();
}

#[test]
fn the_changes_subject_enriches_landed_rows_after_the_forge_makes_them() {
    let mut world = world();
    let milestone = milestone(&mut world, b"Store shape");
    let goal = goal(&mut world, milestone, false);
    let change = land(&mut world, &goal, 101, Some("main"));
    let session = world.signed_in.expect("owner");
    // The first read starts any ended-row load; a fresh watch sees its answer.
    let _ = world.oracle_document(session, 1, forge_top::changes_subject(1));
    let Some(forge_top::Document::Changes(view)) = world.oracle_document(session, 1, forge_top::changes_subject(1))
    else {
        panic!("changes subject")
    };
    for rows in [&view.landed, &view.landed_default] {
        let row = rows.iter().find(|row| row.task == change).expect("landed change");
        assert_eq!(row.goal.as_ref().map(|from| from.task), Some(goal.task));
        assert_eq!(
            row.goal.as_ref().unwrap().title.as_ref(),
            live_task(&world, goal.task).spec.words.split(|byte| *byte == b'\n').next().unwrap()
        );
        assert_eq!(
            row.milestone,
            Some(forge_top::ChangeFrom { task: milestone, title: b"Store shape".as_slice().into() })
        );
        assert_eq!(row.chat, None);
    }
    ask(
        &mut world,
        182,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Conclude { task: milestone },
        ),
    );
    finish_goal(&mut world, &goal);
    world.close();
}

/// The same authenticated Changes document used by the page.
fn changes(world: &mut World) -> forge_top::ChangesView {
    let session = world.signed_in.expect("owner");
    let Some(forge_top::Document::Changes(view)) = world.oracle_document(session, 1, forge_top::changes_subject(1))
    else {
        panic!("changes subject")
    };
    view
}

fn land_goal_branch(world: &mut World, milestone: u64, goal: &engine::Assignment) -> (u64, u64) {
    let branch = format!("temper/{milestone}/g{}", goal.task);
    let head = goal_branch::branch_tip(world, branch.as_bytes());
    let landing = super::goal_closer::start_landing(world, goal);
    let record = row(world, landing);
    goal_landing::pass_landing_ci(world, &record, translate::commit(head));
    await_landed(world, landing);
    super::goal_closer::wait_ended(world, goal.task);
    (landing, head)
}

#[test]
fn only_a_goals_default_branch_landings_replace_its_milestones_landing_across_restart() {
    // Three goals and all their recipe descendants count, even after they end.
    let mut world = world_with_tree(Some(24));
    let milestone = branch_milestone(&mut world, b"Store shape\nThe way root names the work");
    let work = Some(forge_top::WorkLanding {
        piece: forge_top::ChangeFrom { task: milestone, title: b"Store shape".as_slice().into() },
        inside: None,
    });
    let goal = goal(&mut world, milestone, true);
    assert!(world.store.rows.contains_key(&Key::Forge(forge_top::Key::Issue(goal.task))), "the goal has its issue");
    let on_held = land(&mut world, &goal, 101, Some("goal"));
    let view = changes(&mut world);
    let held = view.landed.iter().find(|row| row.task == on_held).expect("held branch landing");
    assert_eq!(held.title.as_ref(), b"Small fix");
    assert_eq!(held.work, work);
    assert!(!view.landed_default.iter().any(|row| row.task == on_held));
    let (first, _) = land_goal_branch(&mut world, milestone, &goal);
    assert_eq!((row(&world, first).goal, row(&world, first).milestone), (Some(goal.task), Some(milestone)));
    let landing = stored(&world, milestone).last_landing.clone().expect("first landing");
    let temper_engine_domain_forge_change::State::Landed { since, .. } = row(&world, first).change.state else {
        panic!("landed")
    };
    assert_eq!(landing, forge_top::MilestoneLanding { at: since, goal: goal.task, change: first });
    let keys = [
        Key::Forge(forge_top::Key::Milestone(milestone)),
        Key::Forge(forge_top::Key::ChangeCold(first)),
        Key::Forge(forge_top::Key::ChangeHot(first)),
        Key::Forge(forge_top::Key::ProjectFacts { project: 1 }),
    ];
    let rows = keys.each_ref().map(|key| world.store.rows.get(key).expect("coexisting restart rows").clone());
    restart(&mut world);
    world.until(Until::Ready);
    assert!(world.root.ready(), "the mixed-family startup walk completes");
    for (key, expected) in keys.iter().zip(&rows) {
        assert_eq!(world.store.rows.get(key), Some(expected), "restart keeps {key:?}");
    }
    world.sign_in();
    let view = changes(&mut world);
    let main = view.landed_default.iter().find(|row| row.task == first).expect("main capture after restart");
    assert_eq!(main.work, work);
    assert_ne!(main.title.as_ref(), b"Store shape");
    let next = goal_with_budget(&mut world, 184, milestone, true, b"Second goal", 300);
    land(&mut world, &next, 102, Some("goal"));
    let (second, _) = land_goal_branch(&mut world, milestone, &next);
    let later = stored(&world, milestone).last_landing.clone().expect("later landing");
    assert!(later.at > landing.at);
    assert_eq!((later.goal, later.change), (next.task, second));
    let last = goal_with_budget(&mut world, 185, milestone, true, b"Third goal", 300);
    let other = land(&mut world, &last, 103, Some("goal"));
    assert_eq!(row(&world, other).milestone, Some(milestone));
    assert_eq!(stored(&world, milestone).last_landing, Some(later));
    world.signed_in = None;
    world.sign_in();
    ask(
        &mut world,
        182,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Conclude { task: milestone },
        ),
    );
    finish_goal(&mut world, &last);
    no_issue(&world, milestone);
    world.close();
}
fn restart(world: &mut World) {
    for _ in 0..STEPS {
        if world.pending.is_empty() && world.events.is_empty() && world.store.pending.is_empty() {
            break;
        }
        world.tick();
    }
    world.restart_same();
}
fn settled(world: &World, task: u64) {
    use jig_domain_core::{CoreKey, Key as CoreKeyKind, ProjectionKey};
    assert!(
        !world.store.rows.contains_key(&Key::Core(CoreKeyKind::Core(CoreKey::Projection(ProjectionKey::Goal(task))))),
        "milestone projection settled"
    );
}
#[test]
fn a_milestones_end_keeps_its_counts_outcome_spend_and_wall_without_an_issue() {
    for outcome in
        [forge_top::MilestoneOutcome::Complete, forge_top::MilestoneOutcome::Ended, forge_top::MilestoneOutcome::Closed]
    {
        let mut world = world();
        let milestone = milestone(&mut world, b"Store shape");
        let goal = goal(&mut world, milestone, false);
        assert!(matches!(
            ask(
                &mut world,
                182,
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    jig_domain_contract::ops::Op::Conclude { task: milestone }
                )
            ),
            people::Outcome::Concluded { .. }
        ));
        assert!(stored(&world, milestone).ended.is_none(), "concluded waits for its last goal");
        match outcome {
            forge_top::MilestoneOutcome::Complete => finish_goal(&mut world, &goal),
            forge_top::MilestoneOutcome::Ended => goal_landing::finish_run(
                &mut world,
                &goal,
                tasks::TaskResult::Failure { reason: b"cannot finish".as_slice().into() },
            ),
            forge_top::MilestoneOutcome::Closed => {
                ask(
                    &mut world,
                    183,
                    jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(1),
                        jig_domain_contract::ops::Op::Cancel {
                            task: milestone,
                            reason: b"close".as_slice().into(),
                            grace: None,
                        },
                    ),
                );
                goal_landing::finish_run(
                    &mut world,
                    &goal,
                    tasks::TaskResult::Report { raised: Box::new([]), words: b"stopped".as_slice().into() },
                );
            }
        }
        world.until(Until::Ready);
        let task = ended(&world, milestone).expect("milestone ended");
        let end = stored(&world, milestone).ended.as_ref().expect("forge end");
        assert_eq!(
            end,
            &forge_top::MilestoneEnd {
                at: task.ended_at.expect("end wall"),
                outcome,
                done: u32::from(outcome == forge_top::MilestoneOutcome::Complete),
                failed: u32::from(outcome == forge_top::MilestoneOutcome::Ended),
                closed: u32::from(outcome == forge_top::MilestoneOutcome::Closed),
                spent: task.numbers.spent + task.numbers.spent_below
            }
        );
        assert!(end.spent > 0, "settled goal spend is retained");
        settled(&world, milestone);
        no_issue(&world, milestone);
        let retained = stored(&world, milestone).clone();
        restart(&mut world);
        world.until(Until::Ready);
        assert_eq!(stored(&world, milestone), &retained);
        settled(&world, milestone);
        world.close();
    }
}
