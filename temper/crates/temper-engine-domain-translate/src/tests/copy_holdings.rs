use crate::{COPY_SYMBOL, Holdings};
use jig_domain_core::HoldingsRefusal;
use jig_domain_tasks as tasks;
use skein_lib::List;
use temper_engine_domain_forge as forge;
use temper_engine_forge_world::{LIMITS, World};

const PROJECT: u32 = 5;
const CONNECTOR: u16 = 1;
const ROOT: u64 = 7;
const HOLDER: u64 = 8;
const COPY: &[u8] = b"temper/7/p8";
const OFFER: &[u8] = b"temper/7/o8";

fn resolve(world: &World, names: &mut List<forge::Name>) -> Result<Box<[tasks::Holding]>, Option<HoldingsRefusal>> {
    let tasks = jig_tasks_kit::domain(&jig_tasks_kit::LIMITS, 21);
    let limits = super::task_limits();
    let scope = Holdings {
        forge: world.domain(),
        tasks: &tasks,
        connector: CONNECTOR,
        forge_limits: &LIMITS,
        task_limits: &limits,
    };
    let spec =
        tasks::Spec { job: None, asks: false, words: Box::new([]), inputs: Box::new([]), parameters: Box::new([]) };
    scope.prepare(
        PROJECT,
        ROOT,
        HOLDER,
        tasks::Executor::Person(tasks::PersonAddress::Person(1)),
        &spec,
        None,
        false,
        &[COPY_SYMBOL],
        names,
    )
}

#[test]
fn the_copy_symbol_resolves_to_two_exclusive_write_holdings() {
    let mut world = World::new(21);
    world.adopt();
    let mut names = List::with_capacity(super::task_limits().holdings);
    let holdings = resolve(&world, &mut names).expect("a writable home");
    let [copy, offer] = holdings.as_ref() else { panic!("two write holdings") };
    for (holding, branch) in [(copy, COPY), (offer, OFFER)] {
        let tasks::Holding::Write { resource, kind, idle_bound: Some(bound) } = holding else {
            panic!("write holding with an idle bound")
        };
        assert_eq!(bound.span, skein_lib::Duration::from_secs(259_200));
        assert_eq!(bound.words.as_ref(), b"release it to keep it, or cancel it to close it.");
        let [_, _, path] = resource.path.as_ref() else { panic!("forge resource") };
        assert_eq!((*kind, path.as_ref()), (1, branch));
        let name = crate::forge_name(CONNECTOR, resource, LIMITS.name_bytes).expect("forge branch");
        assert!(names.as_slice().contains(&name));
        assert_eq!(world.domain().resource_facts(&name), Some((forge::Access::Owned, forge::resources::BRANCH_HOLD)));
    }
}

#[test]
fn a_copy_start_names_the_missing_home_and_reports_no_holdings() {
    let world = World::new(21);
    let mut names = List::with_capacity(super::task_limits().holdings);
    let refusal = crate::copy_home(world.domain(), PROJECT).unwrap_err();
    assert_eq!(refusal, b"a copy needs a project with an adopted home");
    assert_eq!(resolve(&world, &mut names), Err(Some(HoldingsRefusal::Symbol { symbol: COPY_SYMBOL })));
    assert!(names.is_empty());
}

#[test]
fn a_copy_start_refuses_an_unwritable_home_before_reporting_holdings() {
    let mut world = World::new(21);
    world.adopt();
    let mut repository = world.domain().home(PROJECT).expect("fixture home").clone();
    repository.kinds.push = false;
    world.event(forge::Event::Restore { record: forge::Stored::Repository(repository) });
    let mut names = List::with_capacity(super::task_limits().holdings);
    let refusal = crate::copy_home(world.domain(), PROJECT).unwrap_err();
    assert_eq!(refusal, b"a copy needs a project home its work may write");
    assert_eq!(resolve(&world, &mut names), Err(Some(HoldingsRefusal::Symbol { symbol: COPY_SYMBOL })));
    assert!(names.is_empty());
}
