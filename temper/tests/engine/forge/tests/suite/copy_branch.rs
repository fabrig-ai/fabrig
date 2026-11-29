//! A holder's copy and offer on the fake forge (temper/docs/design/domain/copies/README.md, 2).
use jig_domain_tasks as tasks;
use skein_lib::List;
use temper_engine_domain_forge as top;
use temper_engine_domain_translate::{COPY_SYMBOL, Holdings, forge_name};
use temper_engine_forge_world::{LIMITS, REPO, World, translate};

const PROJECT: u32 = 5;
const HOLDER: u64 = 51;
const CONNECTOR: u16 = 1;
const COPY: &[u8] = b"temper/51/p51";
const OFFER: &[u8] = b"temper/51/o51";
const TAKE_COPY: u64 = 1;
const TAKE_OFFER: u64 = 2;
const RESUME_TAKING: u64 = 3;
const FIRST_DELETE: u64 = 4;
const SECOND_DELETE: u64 = 5;
const FINISH_RELEASE: u64 = 6;
// Each effect has a find, a dispatch and an answer in this fake's clock.
const EFFECT_TICKS: u64 = 5;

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
        Some(&top::Stored::Copy(top::CopyRecord {
            task: HOLDER,
            repository: top::tag(REPO.forge, REPO.repository),
            base,
            copy_head: base,
            offer_head: base,
        }))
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
