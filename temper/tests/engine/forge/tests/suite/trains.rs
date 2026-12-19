//! Derived trains against the independent forge.
use temper_engine_domain_forge::{
    self as top,
    change_way::{ChangeShare, ChangeWay, WayRequirements},
};
use temper_engine_domain_forge_change as change;
use temper_engine_domain_forge_landing as landing;
use temper_engine_forge_world::{
    REPO, World, changes,
    landings::{self, CHANGE, LANDING, Trains},
    public,
};

fn world() -> World {
    let mut world = World::trains();
    world.adopt();
    assert!(world.project_landing(
        landings::PROJECT,
        change::Way::Turn,
        Box::new([top::RepositoryGates {
            repository: REPO,
            tiers: Box::new([]),
            gates: Box::new([landing::Gate {
                name: Box::from(b"gate".as_slice()),
                workflow: Box::from(b"gate.yml".as_slice()),
                ignored: Box::new([]),
                blocking: true,
                base: false,
                report: None,
            }]),
        }])
    ));
    world
}
fn prove(world: &mut World, task: u64) {
    for position in 0..80 {
        let entry = task * 100 + position * 2;
        landings::step_landing(world, task, entry);
        let member = world.landing(task).landing.members[0].change;
        changes::change_step_task(world, member, entry + 1, change::Status::Passed, Box::new([]), false, false);
        if matches!(world.landing(task).landing.phase, landing::Phase::Turn { .. }) {
            return;
        }
    }
    panic!("train never took its own turn: {:?}", world.landing(task));
}
#[test]
fn a_goals_branch_and_main_take_their_turns_side_by_side() {
    let mut world = world();
    let mut root = Trains::default();
    world.produce(b"temper/g1");
    landings::ready_on(&mut world, CHANGE, b"temper/51", b"temper/g1");
    landings::ready_on(&mut world, 52, b"temper/52", b"main");
    root.judge(&mut world);
    let goal = world.landing_of(CHANGE).expect("goal train");
    let main = world.landing_of(52).expect("main train");
    assert_ne!(goal, main);
    assert_eq!(world.landing(goal).landing.branch.as_ref(), b"temper/g1");
    prove(&mut world, goal);
    prove(&mut world, main);
    root.land(&mut world, goal);
    root.land(&mut world, main);
    assert_eq!(world.landing(goal).landing.phase, landing::Phase::Landed);
    assert_eq!(world.landing(main).landing.phase, landing::Phase::Landed);
}
#[test]
fn two_repositories_mains_take_their_turns_side_by_side() {
    let mut world = public::world(1000);
    let mut root = Trains::default();
    public::ready(&mut world, public::CHANGE, public::BRANCH);
    public::ready(&mut world, public::SECOND, public::OTHER_BRANCH);
    root.judge(&mut world);
    let first = world.landing_of(public::CHANGE).expect("first train");
    let second = world.landing_of(public::SECOND).expect("second train");
    assert_ne!(first, second);
    prove(&mut world, first);
    prove(&mut world, second);
    root.land(&mut world, first);
    root.land(&mut world, second);
    assert_eq!(world.landing(first).landing.phase, landing::Phase::Landed);
    assert_eq!(world.landing(second).landing.phase, landing::Phase::Landed);
}
#[test]
fn a_restart_forms_a_free_train_from_its_waiting_change() {
    let mut world = batched();
    let mut root = Trains::default();
    waiting(&mut world, 3, b"main");
    assert_eq!(world.landing_of(CHANGE), None);
    root.restart(&mut world);
    assert_eq!(world.landing_of(CHANGE), Some(LANDING));
    root.restart(&mut world);
    assert_eq!(world.landing_of(CHANGE), Some(LANDING));
    assert_eq!(world.landing(LANDING).landing.branch.as_ref(), b"main");
    assert_eq!(members(&world, LANDING), [CHANGE, CHANGE + 1, CHANGE + 2]);
}
fn batched() -> World {
    let mut world = world();
    world.batch(3);
    world
}
fn waiting(world: &mut World, count: u64, base: &[u8]) {
    for index in 0..count {
        let task = CHANGE + index;
        landings::ready_on(world, task, format!("temper/{task}").as_bytes(), base);
    }
}
fn members(world: &World, task: u64) -> Vec<u64> {
    world.landing(task).landing.members.iter().map(|member| member.change).collect()
}
pub(super) fn recorded(way: Option<&[u8]>, share: Option<ChangeShare>) -> ChangeWay {
    ChangeWay {
        producer: None,
        producer_recipe: None,
        producer_doing: None,
        landing: WayRequirements { ci: false, up_to_date: false, approvals: Box::new([]) },
        gates: Box::new([]),
        rules: Box::new([]),
        way: way.map(Into::into),
        priority: None,
        share,
    }
}

pub(super) fn shared_ready(world: &mut World, task: u64, way: ChangeWay) {
    landings::ready_on_with_way(world, task, format!("temper/{task}").as_bytes(), b"main", Some(Box::new(way)));
}

const NEWER: u64 = LANDING + 1;
const NEWER_MEMBERS: [u64; 2] = [CHANGE + 1, CHANGE + 2];
const STUCK: landing::Stuck = landing::Stuck::Train { landing: LANDING };

fn starts_with_two_live_landings(recorded: bool) -> World {
    let mut world = world();
    let mut trains = Trains::default();
    world.produce_file(b"temper/51", b"first", b"older");
    trains.ready(&mut world, CHANGE, b"temper/51");
    for change in NEWER_MEMBERS {
        let branch = format!("temper/{change}");
        world.produce_file(branch.as_bytes(), branch.as_bytes(), b"newer");
        landings::ready_change(&mut world, change, branch.as_bytes());
    }
    // Seed the disjoint second landing in the store, not through forming:
    // a running train would never admit it while the first holds the train.
    let mut row = landings::landing_row(world.change(NEWER_MEMBERS[0]));
    row.landing.task = NEWER;
    row.landing.round = landing::Round::new(format!("temper/{NEWER}/l{NEWER}").into_bytes().into());
    row.landing.members = NEWER_MEMBERS
        .iter()
        .enumerate()
        .map(|(index, task)| {
            let mut member = landings::landing_row(world.change(*task)).landing.members[0].clone();
            member.unit = u16::try_from(index).expect("member");
            member.branch = if index == 0 {
                row.landing.round.branch.clone()
            } else {
                format!("temper/{NEWER}/l{NEWER}-2").into_bytes().into()
            };
            world.event(top::Event::Hold {
                entry: 0,
                task: NEWER,
                resource: top::Name {
                    forge: REPO.forge,
                    repository: REPO.repository,
                    what: top::What::Branch(member.branch.split(|byte| *byte == b'/').map(Into::into).collect()),
                },
                from: None,
            });
            member
        })
        .collect();
    if recorded {
        let mut change = world.change(NEWER_MEMBERS[0]).clone();
        let merge = change.change.last_head.expect("existing commit");
        change.change.state = change::State::Landed { merge, since: world.wall() };
        world.event(top::Event::Change { row: change });
        let member = &mut row.landing.members[0];
        member.landed = Some(merge);
        member.recorded = true;
        member.told = true;
    }
    world.seed_landing_at_restart(row);
    world.run_for(1);
    assert_eq!(world.landing_of(CHANGE), Some(LANDING));
    assert_eq!(world.landing_of(NEWER_MEMBERS[1]), Some(NEWER));
    world
}

fn newer_first_step(world: &mut World) -> landings::LandingStep {
    let heard = super::landing_batches::heard(landing::Preparation::Absent, b"");
    landings::read_landing_step(world, NEWER, 710, heard)
}

#[test]
fn a_newer_restored_landing_ends_without_moving_its_members_in_the_queue() {
    let mut world = starts_with_two_live_landings(false);
    let ready = NEWER_MEMBERS.map(|member| world.change(member).change.state.clone());
    let first = newer_first_step(&mut world);
    assert_eq!(first.decision, landing::Decision::End(STUCK));
    assert_eq!(first.entry, None, "no write before the verdict");
    let reason = format!("cannot move: landing {LANDING} holds its train");
    let news = format!("landing {NEWER}: cancelled: {reason}");
    assert_eq!(first.news, NEWER_MEMBERS.map(|member| (member, Box::from(news.as_bytes()))));
    // The scripted root accepts End as a task cancellation, as the root route's
    // own test shows with jig. Return its closing to the connector.
    world.event(top::Event::SettleEffects { task: NEWER, root: NEWER, ending: top::ReleaseEnding::Cancelled });
    assert_eq!(world.landing(NEWER).landing.phase, landing::Phase::Cancelled);
    for (member, state) in NEWER_MEMBERS.into_iter().zip(ready) {
        assert!(matches!(state, change::State::Ready { .. }));
        assert_eq!(world.change(member).change.state, state, "same readiness and first-ready time");
        assert_eq!(world.landing_of(member), None);
    }
    landings::drive_landing(&mut world, LANDING);
    assert_eq!(world.landing(LANDING).landing.phase, landing::Phase::Landed);
}

#[test]
fn a_newer_restored_landing_with_a_landed_prefix_holds_with_read_hold_words() {
    let mut world = starts_with_two_live_landings(true);
    let first = newer_first_step(&mut world);
    assert_eq!(first.decision, landing::Decision::Hold(landing::Hold::Stuck(STUCK)));
    let reason = format!("cannot move: landing {LANDING} holds its train");
    let news = format!("landing {NEWER}: held: {reason}");
    assert_eq!(first.news, NEWER_MEMBERS.map(|member| (member, Box::from(news.as_bytes()))));
    let Some(top::Document::Landing(show)) = world.document(landings::PROJECT, NEWER) else { panic!("landing show") };
    assert_eq!(show.read_hold.as_deref(), Some(reason.as_bytes()));
}
