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
    let tasks = jig_tasks_kit::domain(&jig_tasks_kit::LIMITS, HOLDER);
    let scope = Holdings {
        forge: world.domain(),
        tasks: &tasks,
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
            None,
            false,
            &[COPY_SYMBOL],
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
        Some(&top::Stored::Copy(top::CopyRecord::new(HOLDER, top::tag(REPO.forge, REPO.repository), base)))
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

pub(super) fn held_world(seed: u64) -> World {
    let mut world = World::new(seed);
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
    world.event(top::Event::CopyAssigned { task: HOLDER, turn: top::CopyTurn { attempt, start: None } });
}

pub(super) fn finish_turn(world: &mut World, attempt: u64) {
    world.event(top::Event::Finished { task: HOLDER, attempt, lost: false });
    world.event(top::Event::Lost { task: HOLDER, attempt });
    world.run_for(EFFECT_TICKS);
}

pub(super) fn offer_write(world: &mut World, attempt: u64, commit: u64) -> raw::Op {
    let expected = world.branch(OFFER);
    let facts = top::CopyPush {
        rewind: false,
        offer: Some(top::OfferFacts {
            title: b"Offer".as_slice().into(),
            body: b"Checked tree".as_slice().into(),
            finish: top::FinishHook::None,
        }),
    };
    world.admit_copy_push(&ref_name(OFFER), (HOLDER, attempt), expected, commit, facts);
    raw::Op::Git(raw::Git::Push { branch: OFFER.into(), commit, expected: Some(expected) })
}

#[test]
fn an_offer_whose_push_did_not_land_is_dropped_on_readback() {
    let mut world = held_world(HOLDER);
    let before = world.branch(OFFER);
    let attempt = 1;
    claim(&mut world, attempt);
    world.push_attempt(&ref_name(COPY), (HOLDER, attempt), COPY, b"file", b"unoffered edit");
    let copy_head = world.branch(COPY);
    let _not_sent = offer_write(&mut world, attempt, copy_head);
    // A later delivery can contain that candidate without the offer ref
    // ever having been at the abandoned commit.
    world.push_attempt(&ref_name(COPY), (HOLDER, attempt), COPY, b"file", b"checked follow-up");
    let later = world.branch(COPY);
    let write = offer_write(&mut world, attempt, later);
    assert_eq!(world.branch(OFFER), before);
    assert_eq!(world.external(write, 1), raw::Answer::Pushed(raw::Pushed::Pushed));
    finish_turn(&mut world, attempt);
    let row = world.domain().copy(HOLDER).expect("retained copy");
    let tip = translate::commit(later);
    assert_eq!((row.copy_head, row.offer_head), (tip, tip));
    let offer = row.offer.as_ref().expect("the later offer landed");
    assert_eq!((row.next_offer, offer.number, offer.commit), (2, 1, tip));
}
