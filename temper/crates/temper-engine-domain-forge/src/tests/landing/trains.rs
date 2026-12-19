//! Trains form from scripted readiness: the connector's own queue order, batches, shares and unit closure.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::as_conversions,
    clippy::arithmetic_side_effects,
    clippy::default_numeric_fallback,
    reason = "ordinary forming stories build their changes and expected members from tables"
)]
use super::*;
use crate::change_way::{ChangeShare, ChangeWay, WayRequirements};
use temper_engine_domain_forge_change as change;

const CHANGE: u64 = fixtures::CHANGE;
const LANDING: u64 = 61;
const HEAD: [u8; 32] = fixtures::HEAD;
const OTHER_REPOSITORY: skein_forge::api::Repository = skein_forge::api::Repository { forge: 1, repository: 3 };

/// The scripted deployment: the root only makes tasks and keeps holds; eligibility,
/// queue order, admission and unit closure are the connector's.
#[derive(Default)]
struct Trains {
    dependencies: Vec<ChangeDependencies>,
    held: Vec<(u64, Box<[u8]>)>,
    next: u64,
}

impl Trains {
    fn judge(&mut self, d: &mut Domain, now: Wall) {
        let waiting = d.waiting_trains();
        for (repository, branch) in waiting {
            loop {
                let held: Vec<_> = self.held.iter().map(|(task, _)| *task).collect();
                let units = d.waiting_units(repository, &branch, &held, &self.dependencies, now);
                if !self.judge_units(d, repository, &branch, &units) {
                    break;
                }
            }
        }
    }

    /// Judge sealed units, including units supplied directly by a scenario.
    /// True if a landing formed or a refusal held a unit.
    fn judge_units(
        &mut self,
        d: &mut Domain,
        repository: skein_forge::api::Repository,
        branch: &[u8],
        units: &[WaitingUnit],
    ) -> bool {
        let selection = d.select_waiting(repository, branch, units);
        if let Some(index) = selection.hold.first() {
            let unit = &units[*index as usize];
            self.held.push((unit.task, d.unit_words(&unit.changes)));
            return true;
        }
        if selection.take.is_empty() {
            return false;
        }
        let selected: Vec<u64> =
            selection.take.iter().flat_map(|index| units[*index as usize].changes.iter().copied()).collect();
        if d.landing_admits(5, &selected).is_err() {
            return false;
        }
        self.next = self.next.max(LANDING);
        let mut row = landing_row(self.next, policy::Phase::Waiting);
        row.landing.branch = branch.into();
        row.landing.round = policy::Round::new(format!("temper/{0}/l{0}", self.next).into_bytes().into());
        let mut members = Vec::new();
        for (number, index) in selection.take.iter().enumerate() {
            for change in &units[*index as usize].changes {
                let mut member = d.forming_member(*change, LIMITS.gates).expect("a registered waiting change");
                member.unit = u16::try_from(number).expect("unit count");
                member.branch = if members.is_empty() {
                    row.landing.round.branch.clone()
                } else {
                    format!("temper/{0}/l{0}-{1}", self.next, members.len() + 1).into_bytes().into()
                };
                members.push(member);
            }
        }
        row.landing.members = members.into_boxed_slice();
        let branches: Vec<_> = row.landing.members.iter().map(|member| member.branch.clone()).collect();
        send(d, Event::Landing { row });
        for branch in branches {
            outputs(d, Event::Hold { entry: 0, task: self.next, resource: branch_name(&branch), from: None });
        }
        self.next += 1;
        true
    }

    /// The landing's members are landed and its row is terminal; the next judgement sees a free train.
    fn land(&mut self, d: &mut Domain, task: u64, now: Wall) {
        end(d, task);
        self.judge(d, now);
    }
}

fn branch_name(branch: &[u8]) -> Name {
    Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: What::Branch(branch.split(|byte| *byte == b'/').map(Box::from).collect()),
    }
}

fn end(d: &mut Domain, task: u64) {
    let mut row = d.landing(task).expect("a formed landing").clone();
    row.landing.phase = policy::Phase::Landed;
    for member in &mut row.landing.members {
        let change = d.changes.get_mut(&member.change).expect("a member");
        let merge = change.change.last_head.expect("a ready member's head");
        member.landed = Some(merge);
        member.recorded = true;
        member.told = true;
        change.change.state = change::State::Landed { merge, since: env().wall };
    }
    let environment = env().with(d.landing.limits);
    landing::save(d, &environment, row, &mut Queue::uncapped());
}

/// Step under the deployment's own limits, not the fixtures'.
fn send(d: &mut Domain, event: Event) {
    let environment = env().with(d.landing.limits);
    let mut out = Queue::uncapped();
    if let Event::Restore { .. } = &event {
        d.restore_begin(Wall::EPOCH);
    }
    step(d, &environment, event, &mut out);
}

fn limits(landings: u32, members: u32) -> Limits {
    Limits { landings, landing_members: members, ..LIMITS }
}

fn deployment(limits: &Limits, batch: u16) -> Domain {
    let mut d = landing_fixture_with(domain_with_limits(limits));
    d.changes.remove(&CHANGE);
    assert!(d.project_batch(5, batch));
    d
}

fn at(seconds: u64) -> Wall {
    Wall::from_nanos(env().wall.as_nanos() + seconds * 1_000_000_000)
}

fn ready(d: &mut Domain, task: u64, base: &[u8], since: Wall) {
    ready_in(d, task, REPO, base, since, None);
}

fn ready_in(
    d: &mut Domain,
    task: u64,
    repository: skein_forge::api::Repository,
    base: &[u8],
    since: Wall,
    way: Option<ChangeWay>,
) {
    let mut row = fixtures::opening_row();
    row.task = task;
    row.change.task = task;
    row.repository = repository;
    row.base = base.into();
    row.branch = format!("temper/{task}").into_bytes().into();
    row.pull = Some(task);
    row.change.way = change::Way::Turn;
    row.change.state = change::State::Ready { head: HEAD, ready_since: since };
    row.change.ready_since = Some(since);
    row.change.last_head = Some(HEAD);
    row.way_policy = way.map(Box::new);
    row.pending = None;
    row.effect = change::EffectResult::None;
    send(d, Event::Change { row });
}

fn members(d: &Domain, task: u64) -> Vec<u64> {
    d.landing(task).expect("a formed landing").landing.members.iter().map(|member| member.change).collect()
}

fn adopt_other_repository(d: &mut Domain) {
    let mut other = adopted();
    other.provider = OTHER_REPOSITORY;
    other.name = Box::from(b"other".as_slice());
    send(d, Event::Restore { record: Stored::Repository(other) });
}

#[test]
fn one_train_forms_one_landing_and_its_next_without_a_new_ready_event() {
    let mut d = deployment(&limits(8, 3), 1);
    let mut root = Trains::default();
    ready(&mut d, CHANGE, b"main", env().wall);
    ready(&mut d, CHANGE + 1, b"main", env().wall);
    root.judge(&mut d, env().wall);
    assert_eq!(d.landing_of(CHANGE), Some(LANDING));
    assert_eq!(members(&d, LANDING), [CHANGE]);
    assert_eq!(d.landing_of(CHANGE + 1), None);
    root.land(&mut d, LANDING, env().wall);
    assert_eq!(d.landing_of(CHANGE + 1), Some(LANDING + 1));
    root.land(&mut d, LANDING + 1, env().wall);
    assert_eq!(d.landing(LANDING + 1).unwrap().landing.phase, policy::Phase::Landed);
}

#[test]
fn a_joined_unit_across_repositories_is_held_with_its_words_and_again_on_release() {
    let mut d = deployment(&limits(8, 3), 1);
    adopt_other_repository(&mut d);
    let mut root = Trains::default();
    let (first, second) = (CHANGE, CHANGE + 1);
    ready(&mut d, first, b"main", env().wall);
    ready_in(&mut d, second, OTHER_REPOSITORY, b"main", env().wall, None);
    root.dependencies.push(ChangeDependencies { change: first, pending: Box::new([second]) });
    root.judge(&mut d, env().wall);
    assert_eq!(d.landing_of(first), None);
    assert_eq!(d.landing_of(second), None);
    let words = root.held.iter().find(|(task, _)| *task == first).expect("first change held").1.clone();
    let words = String::from_utf8(words.into_vec()).expect("hold text");
    assert!(words.starts_with("unit of 2 changes: C"));
    assert!(words.contains(&first.to_string()));
    assert!(words.contains(&second.to_string()));
    assert!(words.ends_with("lands with the merge queue's later batches"));
    root.held.retain(|(task, _)| *task != first);
    root.judge(&mut d, env().wall);
    assert!(root.held.iter().any(|(task, _)| *task == first), "the release holds the same unit again");
    assert_eq!(d.landing_of(first), None);
    ready(&mut d, CHANGE + 2, b"main", env().wall);
    root.judge(&mut d, env().wall);
    assert!(d.landing_of(CHANGE + 2).is_some(), "a refused unit does not block its train");
}

#[test]
fn a_unit_within_one_repository_passing_the_landing_bound_says_so() {
    let d = deployment(&limits(8, 3), 1);
    let words = d.unit_words(&[1, 2, 3, 4]);
    assert_eq!(
        String::from_utf8(words.into_vec()).unwrap(),
        "unit of 4 changes: C1, C2, C3, C4: unit passes forge.landing_members"
    );
}

#[test]
fn a_dependency_given_after_forming_does_not_join_anything() {
    let mut d = deployment(&limits(8, 3), 1);
    adopt_other_repository(&mut d);
    let mut root = Trains::default();
    ready(&mut d, CHANGE, b"main", env().wall);
    root.judge(&mut d, env().wall);
    let first = d.landing_of(CHANGE).expect("formed");
    let before = d.landing(first).unwrap().clone();
    ready_in(&mut d, CHANGE + 1, OTHER_REPOSITORY, b"main", env().wall, None);
    root.dependencies.push(ChangeDependencies { change: CHANGE, pending: Box::new([CHANGE + 1]) });
    root.judge(&mut d, env().wall);
    assert_eq!(d.landing(first), Some(&before));
    let second = d.landing_of(CHANGE + 1).expect("its own sealed unit");
    assert_ne!(second, first);
    assert_eq!(root.held, Vec::<(u64, Box<[u8]>)>::new());
}

#[test]
fn full_live_slots_wait_without_holding_and_form_when_a_slot_frees() {
    let mut d = deployment(&limits(2, 3), 1);
    let mut root = Trains::default();
    for (task, base) in [(CHANGE, b"main".as_slice()), (CHANGE + 1, b"temper/g1"), (CHANGE + 2, b"temper/g2")] {
        ready(&mut d, task, base, env().wall);
        root.judge(&mut d, env().wall);
    }
    assert_eq!(d.landing_of(CHANGE + 2), None);
    assert_eq!(root.held, Vec::<(u64, Box<[u8]>)>::new());
    root.land(&mut d, LANDING, env().wall);
    assert_eq!(d.landing_of(CHANGE + 2), Some(LANDING + 2));
    assert_eq!(root.held, Vec::<(u64, Box<[u8]>)>::new());
}

#[test]
fn an_aged_low_priority_change_is_next_ahead_of_a_later_high_priority_change() {
    let mut d = deployment(&limits(8, 3), 1);
    let mut root = Trains::default();
    let (low, high, late) = (CHANGE, CHANGE + 1, CHANGE + 2);
    ready(&mut d, low, b"main", env().wall);
    ready(&mut d, high, b"main", env().wall);
    send(&mut d, Event::Priority { task: high, priority: 9 });
    // Age the queued changes past the window before the first landing forms.
    let later = at(31);
    root.judge(&mut d, later);
    assert_eq!(members(&d, LANDING), [low], "past the window the oldest ready time is first");
    ready(&mut d, late, b"main", later);
    send(&mut d, Event::Priority { task: late, priority: 0 });
    root.judge(&mut d, later);
    assert_eq!(d.landing_of(high), None);
    assert_eq!(d.landing_of(late), None);
    root.land(&mut d, LANDING, later);
    assert_eq!(d.landing_of(high), Some(LANDING + 1));
    assert_eq!(d.landing_of(late), None);
}

fn waiting(d: &mut Domain, count: u64, base: &[u8]) {
    for index in 0..count {
        ready(d, CHANGE + index, base, env().wall);
    }
}

#[test]
fn a_batch_takes_three_in_queue_order_and_the_next_takes_the_rest() {
    let mut d = deployment(&limits(8, 3), 3);
    let mut root = Trains::default();
    waiting(&mut d, 5, b"main");
    // Queue order is priority, not the changes table's task order.
    for (offset, priority) in [(2, 0), (0, 1), (1, 2), (3, 3), (4, 4)] {
        send(&mut d, Event::Priority { task: CHANGE + offset, priority });
    }
    root.judge(&mut d, env().wall);
    assert_eq!(members(&d, LANDING), [CHANGE + 2, CHANGE, CHANGE + 1]);
    for (index, member) in d.landing(LANDING).unwrap().landing.members.iter().enumerate() {
        assert_eq!(member.unit, u16::try_from(index).expect("member count"));
        let branch = if index == 0 {
            format!("temper/{LANDING}/l{LANDING}")
        } else {
            format!("temper/{LANDING}/l{LANDING}-{}", index + 1)
        };
        assert_eq!(member.branch.as_ref(), branch.as_bytes());
        assert_eq!(d.hold(&branch_name(branch.as_bytes())).expect("held from making").task, LANDING);
    }
    assert_eq!(d.landing_of(CHANGE + 3), None);
    assert_eq!(d.landing_of(CHANGE + 4), None);
    // Forming observes a terminal landing; running its batch is a separate rule.
    root.land(&mut d, LANDING, env().wall);
    assert_eq!(members(&d, LANDING + 1), [CHANGE + 3, CHANGE + 4]);
}

#[test]
fn a_train_that_asks_a_pull_request_takes_one_unit_even_with_batch_three() {
    // Main and a direct goal branch take the project's batch; any other branch takes one whole unit.
    for (branch, taken) in [(b"main".as_slice(), 3), (b"temper/7/g7", 3), (b"develop", 1)] {
        let mut d = deployment(&limits(8, 3), 3);
        let mut root = Trains::default();
        waiting(&mut d, 3, branch);
        root.judge(&mut d, env().wall);
        let expected: Vec<u64> = (CHANGE..CHANGE + taken).collect();
        assert_eq!(members(&d, LANDING), expected, "{}", String::from_utf8_lossy(branch));
        if taken == 1 {
            assert_eq!(d.landing_of(CHANGE + 1), None);
        }
    }
}

#[test]
fn a_formed_batch_is_sealed_against_a_later_ready_change() {
    let mut d = deployment(&limits(8, 3), 3);
    let mut root = Trains::default();
    waiting(&mut d, 2, b"main");
    root.judge(&mut d, env().wall);
    ready(&mut d, CHANGE + 2, b"main", env().wall);
    root.judge(&mut d, env().wall);
    assert_eq!(members(&d, LANDING), [CHANGE, CHANGE + 1]);
    assert_eq!(d.landing_of(CHANGE + 2), None);
    root.land(&mut d, LANDING, env().wall);
    assert_eq!(members(&d, LANDING + 1), [CHANGE + 2]);
}

#[test]
fn selection_takes_whole_units_and_passes_refusals() {
    struct Case {
        sizes: &'static [usize],
        batch: u16,
        bound: u32,
        refused: Option<usize>,
        take: &'static [u32],
        hold: &'static [u32],
    }
    for case in [
        Case { sizes: &[1, 1, 1], batch: 2, bound: 3, refused: None, take: &[0, 1], hold: &[] },
        Case { sizes: &[3], batch: 2, bound: 3, refused: None, take: &[0], hold: &[] },
        Case { sizes: &[1, 2], batch: 2, bound: 3, refused: None, take: &[0], hold: &[] },
        Case { sizes: &[1, 1], batch: 3, bound: 3, refused: Some(0), take: &[1], hold: &[0] },
        Case { sizes: &[3, 1], batch: 2, bound: 2, refused: None, take: &[1], hold: &[0] },
    ] {
        let units: Vec<_> = case
            .sizes
            .iter()
            .enumerate()
            .map(|(index, size)| WaitingUnit {
                task: 0,
                changes: (0..*size as u64).collect(),
                refused: case.refused == Some(index),
            })
            .collect();
        let got = select_units(&units, case.batch, case.bound);
        assert_eq!(got.take.as_ref(), case.take, "{:?}", case.sizes);
        assert_eq!(got.hold.as_ref(), case.hold, "{:?}", case.sizes);
    }
}

fn recorded(way: Option<&[u8]>, share: Option<ChangeShare>) -> ChangeWay {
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

fn share(alone: bool, with: Option<&[&[u8]]>, at_most: Option<u16>) -> ChangeShare {
    ChangeShare {
        alone,
        with: with.map(|names| names.iter().map(|name| (*name).into()).collect()),
        at_most,
        combine: None,
    }
}

const NIGHT: &[u8] = b"night-batch";
const HAND: &[u8] = b"hand-it-over";

fn night() -> ChangeWay {
    recorded(Some(NIGHT), Some(share(false, Some(&[NIGHT]), Some(4))))
}

fn shared_train(batch: u16, ways: impl IntoIterator<Item = ChangeWay>) -> Domain {
    let mut d = deployment(&limits(4, 4), batch);
    for (index, way) in ways.into_iter().enumerate() {
        let task = CHANGE + u64::try_from(index).expect("fixture change count");
        ready_in(&mut d, task, REPO, b"main", env().wall, Some(way));
    }
    d
}

fn assert_train(d: &mut Domain, expected: &[&[u64]]) {
    let mut trains = Trains::default();
    for (index, members_expected) in expected.iter().enumerate() {
        let landing = LANDING + u64::try_from(index).expect("fixture landing count");
        trains.judge(d, env().wall);
        assert_eq!(members(d, landing), *members_expected, "landing {landing}");
        assert_eq!(trains.held, [], "a share mismatch waits, never holds a change");
        if index + 1 < expected.len() {
            end(d, landing);
        }
    }
}

#[test]
fn shares_cap_the_total_members_in_both_directions() {
    for caps in [[Some(2); 4], [Some(2), None, None, None], [None, None, Some(2), None]] {
        let ways = caps.map(|cap| recorded(Some(NIGHT), cap.map(|cap| share(false, None, Some(cap)))));
        let mut d = shared_train(4, ways);
        assert_train(&mut d, &[&[CHANGE, CHANGE + 1], &[CHANGE + 2, CHANGE + 3]]);
    }
}

#[test]
fn shares_keep_an_alone_unit_separate_on_either_side() {
    let alone = recorded(Some(NIGHT), Some(share(true, None, None)));
    let open = recorded(Some(HAND), None);
    let mut first = shared_train(4, [alone.clone(), open.clone(), open.clone()]);
    assert_train(&mut first, &[&[CHANGE], &[CHANGE + 1, CHANGE + 2]]);
    let mut second = shared_train(4, [open.clone(), alone, open]);
    assert_train(&mut second, &[&[CHANGE], &[CHANGE + 1], &[CHANGE + 2]]);
}

#[test]
fn shares_stop_at_the_first_incompatible_way_without_skipping_it() {
    let mut d = shared_train(4, [night(), night(), recorded(Some(HAND), None), night()]);
    assert_train(&mut d, &[&[CHANGE, CHANGE + 1], &[CHANGE + 2], &[CHANGE + 3]]);
}

#[test]
fn shares_require_the_joining_way_to_admit_the_previous_way() {
    let mut d = shared_train(4, [recorded(Some(HAND), None), night()]);
    assert_train(&mut d, &[&[CHANGE], &[CHANGE + 1]]);
}

#[test]
fn shares_with_named_ways_reject_a_change_of_no_way() {
    let unnamed = recorded(None, None);
    let mut restricted = shared_train(4, [night(), unnamed.clone()]);
    assert_train(&mut restricted, &[&[CHANGE], &[CHANGE + 1]]);
    let mut open = shared_train(4, [recorded(Some(NIGHT), Some(share(false, None, None))), unnamed]);
    assert_train(&mut open, &[&[CHANGE, CHANGE + 1]]);
}

#[test]
fn shares_do_not_split_or_refuse_the_first_sealed_unit() {
    let capped = recorded(Some(NIGHT), Some(share(false, None, Some(1))));
    let units = [WaitingUnit { task: CHANGE, changes: Box::new([CHANGE, CHANGE + 1]), refused: false }];
    // Supply the sealed shape of a `with` closure; this test starts at packing, not at closure formation.
    for batch in [1, 4] {
        let mut d = shared_train(batch, [capped.clone(), capped.clone()]);
        let mut trains = Trains::default();
        assert!(trains.judge_units(&mut d, REPO, b"main", &units));
        assert_eq!(members(&d, LANDING), [CHANGE, CHANGE + 1]);
        assert!(d.landing(LANDING).unwrap().landing.members.iter().all(|member| member.unit == 0));
    }
}
