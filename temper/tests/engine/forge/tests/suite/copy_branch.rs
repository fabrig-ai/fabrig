//! A holder's copy and offer on the fake forge (temper/docs/design/domain/copies/README.md, 2).
use jig_domain_tasks as tasks;
use skein_lib::List;
use temper_engine_domain_forge as top;
use temper_engine_domain_translate::{COPY_SYMBOL, Holdings, forge_name};
use temper_engine_forge_world::{LIMITS, REPO, World, translate};

const PROJECT: u32 = 5;
pub(super) const HOLDER: u64 = 51;
const CONNECTOR: u16 = 1;
pub(super) const COPY: &[u8] = b"temper/51/p51";
pub(super) const OFFER: &[u8] = b"temper/51/o51";
const TAKE_COPY: u64 = 1;
const TAKE_OFFER: u64 = 2;
const RESUME_TAKING: u64 = 3;
const FIRST_DELETE: u64 = 4;
const SECOND_DELETE: u64 = 5;
const FINISH_RELEASE: u64 = 6;
// Each effect has a find, a dispatch and an answer in this fake's clock.
pub(super) const EFFECT_TICKS: u64 = 5;

fn take(world: &mut World) {
    let scope = Holdings {
        forge: world.domain(),
        connector: CONNECTOR,
        forge_limits: &LIMITS,
        task_limits: &jig_tasks_kit::LIMITS,
    };
    let spec =
        tasks::Spec { job: None, asks: false, words: Box::new([]), inputs: Box::new([]), parameters: Box::new([]) };
    let mut names = List::with_capacity(jig_tasks_kit::LIMITS.holdings);
    let holdings = scope
        .prepare(
            PROJECT,
            HOLDER,
            HOLDER,
            tasks::Executor::Person(tasks::PersonAddress::Person(1)),
            &spec,
            &[],
            false,
            &[COPY_SYMBOL],
            None,
            &mut names,
        )
        .expect("resolve the copy symbol");
    for (holding, entry) in holdings.into_iter().zip([TAKE_COPY, TAKE_OFFER]) {
        let tasks::Holding::Write { resource, .. } = holding else { panic!("copy write holding") };
        let resource = forge_name(CONNECTOR, &resource, LIMITS.name_bytes).expect("forge resource");
        world.event(top::Event::Hold { entry, task: HOLDER, resource, from: None });
    }
    world.run_for(EFFECT_TICKS);
    world.event(top::Event::ContinueGoalBranch { task: HOLDER, entry: RESUME_TAKING });
    world.run_for(EFFECT_TICKS);
}

#[test]
fn cancelling_a_copy_holder_removes_its_two_refs_and_record() {
    let mut world = World::new(HOLDER);
    world.adopt();
    let base = world.branch(b"main");
    take(&mut world);
    assert_eq!((world.branch(COPY), world.branch(OFFER)), (base, base));
    let base = translate::commit(base);
    assert_eq!(
        world.stored().get(&top::Key::Copy(HOLDER)),
        Some(&top::Stored::Copy(Box::new(top::CopyRecord::new(HOLDER, top::tag(REPO.forge, REPO.repository), base))))
    );

    world.event(top::Event::Release {
        task: HOLDER,
        root: HOLDER,
        ending: top::ReleaseEnding::Cancelled,
        reason: None,
        entry: FIRST_DELETE,
    });
    world.run_for(EFFECT_TICKS);
    for entry in [SECOND_DELETE, FINISH_RELEASE] {
        world.event(top::Event::ContinueRelease { task: HOLDER, entry });
        world.run_for(EFFECT_TICKS);
    }
    assert!(!world.has_branch(COPY));
    assert!(!world.has_branch(OFFER));
    assert!(!world.stored().contains_key(&top::Key::Copy(HOLDER)));
}

use skein_fake_forge_domain::api as raw;

pub(super) fn held_world(mut world: World) -> World {
    world.adopt();
    take(&mut world);
    world
}

pub(super) fn ref_name(branch: &[u8]) -> top::Name {
    top::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: top::routing::branch_what(branch, LIMITS.name_bytes).expect("copy ref name"),
    }
}

pub(super) fn claim(world: &mut World, attempt: u64) {
    world.event(top::Event::Claim {
        task: HOLDER,
        attempt,
        writes: Box::new([ref_name(COPY), ref_name(OFFER)]),
        designs: Box::new([]),
        holders: Box::new([]),
    });
    world.event(top::Event::CopyAssigned { task: HOLDER, turn: top::CopyTurn { attempt, start: None }, files: None });
}

pub(super) fn finish_turn(world: &mut World, attempt: u64) {
    world.event(top::Event::Finished { task: HOLDER, attempt, lost: false });
    world.event(top::Event::Lost { task: HOLDER, attempt });
    world.run_for(EFFECT_TICKS);
}

pub(super) fn offer_write(world: &mut World, attempt: u64, commit: u64, exit: top::OfferExit) -> raw::Op {
    let (answer, write) = offer_admit(world, attempt, commit, exit);
    assert!(!answer.standing, "a checked write was expected");
    write
}

pub(super) fn offer_admit(
    world: &mut World,
    attempt: u64,
    commit: u64,
    exit: top::OfferExit,
) -> (top::OfferAdmission, raw::Op) {
    let expected = world.branch(OFFER);
    let way = exit.way.clone();
    let facts = top::CopyPush {
        rewind: false,
        exit: Some(Box::new(exit)),
        offer: Some(top::OfferFacts {
            wake: false,
            way: Some(way),
            hook: None,
            title: b"Offer".as_slice().into(),
            body: b"Checked tree".as_slice().into(),
            finish: top::FinishHook::None,
        }),
    };
    let answer =
        world.admit_copy_push(&ref_name(OFFER), (HOLDER, attempt), expected, commit, facts).expect("checked offer");
    (answer, raw::Op::Git(raw::Git::Push { branch: OFFER.into(), commit, expected: Some(expected) }))
}

fn land_exit() -> top::OfferExit {
    top::OfferExit {
        landing: None,
        goals: Box::default(),
        way: b"land".as_slice().into(),
        revision: 1,
        recipe: Box::default(),
        recipe_digest: None,
        spend: None,
        prompt: Box::default(),
        offered_ways: Box::default(),
    }
}

#[test]
fn an_offer_whose_push_did_not_land_is_dropped_on_readback() {
    let mut world = held_world(World::new(HOLDER));
    let before = world.branch(OFFER);
    let attempt = 1;
    claim(&mut world, attempt);
    world.push_attempt(&ref_name(COPY), (HOLDER, attempt), COPY, b"file", b"unoffered edit");
    let copy_head = world.branch(COPY);
    let _not_sent = offer_write(&mut world, attempt, copy_head, land_exit());
    // A later delivery can contain that candidate without the offer ref
    // ever having been at the abandoned commit.
    world.push_attempt(&ref_name(COPY), (HOLDER, attempt), COPY, b"file", b"checked follow-up");
    let later = world.branch(COPY);
    let write = offer_write(&mut world, attempt, later, land_exit());
    assert_eq!(world.branch(OFFER), before);
    assert_eq!(world.external(write, 1), raw::Answer::Pushed(raw::Pushed::Pushed));
    finish_turn(&mut world, attempt);
    let row = world.domain().copy(HOLDER).expect("retained copy");
    let tip = translate::commit(later);
    assert_eq!((row.copy_head, row.offer_head), (tip, tip));
    let offer = row.offer.as_ref().expect("the later offer landed");
    assert_eq!((row.next_offer, offer.number, offer.commit), (3, 2, tip));
}

#[test]
fn settled_deliveries_keep_the_other_exits_at_their_commits() {
    let mut world = held_world(World::new(HOLDER));
    let goal = top::OfferGoal {
        name: b"reads".as_slice().into(),
        title: b"Read the store".as_slice().into(),
        after: Box::default(),
        budget: 105,
        budget_line: Some(3),
        words: b"The reads the pages draw.".as_slice().into(),
    };
    let mut commits = Vec::new();
    for (attempt, way, digest) in [
        (1, b"land".as_slice(), None),
        (2, b"hand-it-over".as_slice(), Some([9; 32])),
        (3, b"milestone".as_slice(), Some([10; 32])),
        (4, b"hand-it-over".as_slice(), Some([9; 32])),
    ] {
        claim(&mut world, attempt);
        world.push_attempt(&ref_name(COPY), (HOLDER, attempt), COPY, b"file", &attempt.to_be_bytes());
        let commit = world.branch(COPY);
        let write = offer_write(
            &mut world,
            attempt,
            commit,
            top::OfferExit {
                landing: None,
                goals: if way == b"milestone" { Box::new([goal.clone()]) } else { Box::default() },
                way: way.into(),
                revision: 3,
                recipe: Box::default(),
                recipe_digest: digest,
                spend: Some(105),
                prompt: b"A prompt kept by the admission".as_slice().into(),
                offered_ways: Box::default(),
            },
        );
        let before_settlement = world.wall();
        assert_eq!(world.external(write, 1), raw::Answer::Pushed(raw::Pushed::Pushed));
        finish_turn(&mut world, attempt);
        let offer = world.domain().copy(HOLDER).unwrap().offer(u32::try_from(attempt).unwrap()).unwrap();
        assert!((before_settlement..=world.wall()).contains(&offer.kept_at));
        assert_eq!(world.branch(OFFER), commit);
        let id = translate::commit(commit);
        assert_eq!(world.domain().copy(HOLDER).unwrap().offer_head, id);
        commits.push(id);
    }
    let row = world.domain().copy(HOLDER).unwrap();
    assert_eq!(row.next_offer, 5);
    for (number, index, digest) in [(1, 0, None), (3, 2, Some([10; 32])), (4, 3, Some([9; 32]))] {
        let offer = row.offer(number).expect("standing whole offer");
        assert_eq!(
            (offer.commit, offer.state, offer.recipe_digest, offer.spend),
            (commits[index], top::CopyOfferState::Standing, digest, Some(105))
        );
    }
    assert_eq!(row.offer(3).unwrap().goals.as_ref(), core::slice::from_ref(&goal));
    assert!(row.offer(4).unwrap().goals.is_empty());
    assert!(row.offer(2).is_none());
    assert_eq!(
        row.older_offers.as_ref(),
        [top::OlderOffer { number: 2, way: Some(b"hand-it-over".as_slice().into()), landing: false, started: None }]
    );
    world.restart();
    let offers = world.domain().offers(1, &[HOLDER], world.wall());
    assert_eq!(offers.rows.iter().map(|offer| offer.number).collect::<Vec<_>>(), [1, 3, 4]);
    assert!(!offers.cut);
}

const CHANGE: u64 = 73;
const CHANGE_BRANCH: &[u8] = b"temper/73/c73";

fn step_handed_change(world: &mut World, entry: u64) {
    use temper_engine_domain_forge_change as change;
    world.event(top::Event::StepChange {
        task: CHANGE,
        entry,
        heard: change::Heard {
            delegate_running: false,
            flake: false,
            no_test: false,
            delegate_live: false,
            review_request: None,
            closer_waiting: false,
            start_conflict: None,
            lacking: None,
            spend: None,
            delegate: change::Status::Unknown,
            effect: change::EffectResult::None,
            released: false,
            cancelled: false,
        },
        merge_job: false,
        gates: Box::new([]),
        queue_repair_active: false,
        pending: Box::new([]),
        kept: false,
    });
    world.run_for(EFFECT_TICKS);
}

#[test]
fn a_restored_copy_hold_releases_to_one_waking_message() {
    use temper_engine_domain_forge_change as change;
    let mut world = World::new(73);
    world.adopt();
    take(&mut world);
    world.landing_ci(b"main", true);
    world.event(top::Event::Subscribe {
        subscription: top::Subscriber {
            named: false,
            task: HOLDER,
            number: 9,
            topic: top::Topic::Copy { holder: HOLDER },
            own_change: None,
            goal_tasks: None,
            paths: Box::new([]),
        },
    });
    world.produce(CHANGE_BRANCH);
    let head = translate::commit(world.branch(CHANGE_BRANCH));
    let base = translate::commit(world.branch(b"main"));
    let mut copy = top::CopyRecord::new(HOLDER, top::tag(REPO.forge, REPO.repository), base);
    copy.change =
        Some(top::CopyChange { wake: None, task: CHANGE, offer: 1, commit: Some(head), landed: false, onto: None });
    world.event(top::Event::Restore { record: top::Stored::Copy(Box::new(copy)) });
    let mut row = temper_engine_forge_world::changes::change_row();
    row.task = CHANGE;
    row.person = Some(1);
    row.change.task = CHANGE;
    row.branch = CHANGE_BRANCH.into();
    row.opened_source = Some(top::ChangeSource { branch: OFFER.into(), at: Some(head), finish: None });
    row.kept = Some(head);
    row.change.state = change::State::Queued { head, ready_since: world.wall() };
    row.change.last_head = Some(head);
    row.pull = Some(world.open_pull(CHANGE_BRANCH, b"main"));
    world.event(top::Event::Change { row });
    world.event(top::Event::ReviewRequested { task: CHANGE, head });
    world.take_seen();
    step_handed_change(&mut world, 100);
    let seen = world.take_seen();
    assert!(
        seen.iter().any(|request| matches!(
            request,
            top::Request::ChangeDecision {
                task: CHANGE,
                decision: change::Decision::Hold(change::Cause::Copy { holder: HOLDER }),
                ..
            }
        )),
        "{:?}",
        seen.iter()
            .filter_map(|request| match request {
                top::Request::ChangeDecision { decision, .. } => Some(decision),
                _ => None,
            })
            .collect::<Vec<_>>()
    );
    assert_eq!(
        seen.iter()
            .filter(|request| matches!(request, top::Request::News {
        task: HOLDER, subscription: 9, class: top::Class::Kept, news: top::News::Copy { words, .. }, ..
    } if words.windows(b"Review requested changes".len()).any(|word| word == b"Review requested changes")))
            .count(),
        1
    );
    world.restart();
    world.take_seen();
    let release = top::TaskRelease { revision: 3, at: world.wall(), measure: false };
    for _ in 0..2 {
        world.event(top::Event::ReleaseChange { task: CHANGE, release: Some(release.clone()) });
        step_handed_change(&mut world, 101);
    }
    let seen = world.take_seen();
    assert_eq!(
        seen.iter()
            .filter(|request| matches!(request, top::Request::News {
        task: HOLDER, subscription: 9, class: top::Class::Wakes, news: top::News::Copy { words, .. }, ..
    } if words.starts_with(b"Person 1 asks you to repair change 73 at ")))
            .count(),
        1
    );
    assert!(seen.iter().any(|request| matches!(
        request,
        top::Request::ChangeDecision { task: CHANGE, decision: change::Decision::Wait { until: None }, .. }
    )));
    assert!(seen.iter().all(|request| !matches!(
        request,
        top::Request::ChangeDecision {
            task: CHANGE,
            decision: change::Decision::Delegate(change::Delegate::Repair(_)),
            ..
        }
    )));
}
