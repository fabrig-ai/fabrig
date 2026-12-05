use super::*;
use crate::tests::{adopted, domain, env, fixtures, outputs};
use crate::{Event, Stored};
use jig_domain_contract::{Ask, effects, lifecycle, ops::Parameter, recipes::Recipes, resources};

const HOLDER: u64 = 8;
const ENTRY: u64 = 12;
const CHARTER: u32 = 14;
const STANDING: u64 = 47;
const PROJECT: u32 = 1;
const OTHER_PROJECT: u32 = 2;

fn branch(bytes: &[u8]) -> Name {
    let repo = adopted().provider;
    Name {
        connector: 1,
        path: Box::new([repo.forge.to_be_bytes().into(), repo.repository.to_be_bytes().into(), bytes.into()]),
    }
}

fn copy_context(task: u64, revision: u64, parameter: u64) -> Box<RunContext> {
    let mut context = fixtures::holder_context(task);
    context.project = adopted().project;
    context.recipe = Some(b"copy".as_slice().into());
    context.recipes = Some(Box::new(Recipes {
        origin: None,
        name: b"development".as_slice().into(),
        shown: Box::new([]),
        source: Box::new([]),
        revision,
        parameters: Box::new([Parameter::Number { name: 1, value: parameter }]),
        recipes: Box::new([]),
    }));
    context
}

fn tell(d: &mut Domain, notice: resources::Ask) {
    outputs(d, Event::Ask(Ask::Resources(notice)));
}

fn standing(d: &mut Domain, project: u32, task: Option<u64>) {
    outputs(d, Event::Ask(Ask::Effects(effects::Ask::CharterHolder { project, charter: CHARTER, label: 3, task })));
}

#[test]
fn a_hold_keeps_its_context() {
    let mut d = domain();
    let resource = branch(b"temper/7/p8");
    let context = copy_context(HOLDER, 1, 10);
    tell(
        &mut d,
        resources::Ask::Hold { task: HOLDER, resource: resource.clone(), entry: ENTRY, context: context.clone() },
    );
    assert_eq!(d.resource_holder_context(&resource), Some(context.as_ref()));
}

#[test]
fn moved_recipes_replace_the_context_for_all_the_tasks_holdings() {
    let mut d = fixtures::adopted_domain();
    let held = branch(b"temper/7/p8");
    let claimed = branch(b"temper/7/o8");
    let before = copy_context(HOLDER, 1, 10);
    let after = copy_context(HOLDER, 2, 20);
    tell(&mut d, resources::Ask::HoldTaken { task: HOLDER, resource: held.clone(), context: before.clone() });
    tell(&mut d, resources::Ask::HoldClaimed { task: HOLDER, resource: claimed, context: before });
    tell(&mut d, resources::Ask::HolderMoved { task: HOLDER, context: after.clone() });
    assert_eq!(d.resource_holder_context(&held), Some(after.as_ref()));
    tell(&mut d, resources::Ask::HoldReleased { task: HOLDER, resource: held });
    assert_eq!(d.copy_holders(after.project, env().limits.name_bytes).as_slice(), [after.as_ref()]);
}

#[test]
fn a_copy_claim_counts_once_before_and_after_taking() {
    let mut d = fixtures::adopted_domain();
    let context = copy_context(HOLDER, 1, 10);
    let resource = branch(b"temper/7/p8");
    let offer = branch(b"temper/7/o8");
    let bounds = env().limits.name_bytes;
    let goal = 7;
    tell(
        &mut d,
        resources::Ask::HoldTaken { task: goal, resource: branch(b"temper/7/g7"), context: copy_context(goal, 1, 10) },
    );
    tell(&mut d, resources::Ask::HoldClaimed { task: HOLDER, resource: resource.clone(), context: context.clone() });
    tell(&mut d, resources::Ask::HoldClaimed { task: HOLDER, resource: offer.clone(), context: context.clone() });
    assert_eq!(d.resource_holder_context(&resource), None);
    assert_eq!(d.copy_holders(context.project, bounds).as_slice(), [context.as_ref()]);
    assert!(d.copy_holders(OTHER_PROJECT, bounds).is_empty());

    tell(&mut d, resources::Ask::HoldTaken { task: HOLDER, resource: resource.clone(), context: context.clone() });
    tell(&mut d, resources::Ask::HoldTaken { task: HOLDER, resource: offer.clone(), context: context.clone() });
    assert_eq!(d.copy_holders(context.project, bounds).as_slice(), [context.as_ref()]);
    assert_eq!(d.resource_holder_context(&resource), Some(context.as_ref()));

    tell(&mut d, resources::Ask::HoldReleased { task: HOLDER, resource: resource.clone() });
    assert_eq!(d.resource_holder_context(&resource), None);
    assert_eq!(d.copy_holders(context.project, bounds).as_slice(), [context.as_ref()]);
    tell(&mut d, resources::Ask::HoldReleased { task: HOLDER, resource: offer });
    assert!(d.copy_holders(context.project, bounds).is_empty());
    assert!(!d.task_facts.holding_tasks.contains_key(&HOLDER));
}

#[test]
fn releasing_a_queued_claim_leaves_the_resource_holder_alone() {
    const CLAIMANT: u64 = 9;
    let mut d = fixtures::adopted_domain();
    let holder = copy_context(HOLDER, 1, 10);
    let claim = copy_context(CLAIMANT, 2, 20);
    let resource = branch(b"temper/7/p8");
    let bounds = env().limits.name_bytes;
    tell(&mut d, resources::Ask::HoldTaken { task: HOLDER, resource: resource.clone(), context: holder.clone() });
    tell(&mut d, resources::Ask::HoldClaimed { task: CLAIMANT, resource: resource.clone(), context: claim.clone() });
    assert_eq!(d.copy_holders(holder.project, bounds).as_slice(), [holder.as_ref(), claim.as_ref()]);
    tell(&mut d, resources::Ask::HoldReleased { task: CLAIMANT, resource: resource.clone() });
    assert_eq!(d.resource_holder_context(&resource), Some(holder.as_ref()));
    assert_eq!(d.copy_holders(holder.project, bounds).as_slice(), [holder.as_ref()]);
}

#[test]
fn charter_holder_notices_keep_only_label_three_for_the_named_project_charter() {
    let mut d = domain();
    standing(&mut d, PROJECT, Some(STANDING));
    standing(&mut d, OTHER_PROJECT, Some(69));
    for task in [Some(HOLDER), None] {
        outputs(
            &mut d,
            Event::Ask(Ask::Effects(effects::Ask::CharterHolder {
                project: PROJECT,
                charter: CHARTER,
                label: 4,
                task,
            })),
        );
        assert_eq!(d.standing_task(PROJECT, CHARTER), Some(STANDING));
    }
    standing(&mut d, PROJECT, None);
    assert_eq!(d.standing_task(PROJECT, CHARTER), None);
    assert_eq!(d.standing_task(OTHER_PROJECT, CHARTER), Some(69));
}

#[test]
fn restoration_notices_rebuild_holders_claimants_and_standing_tasks() {
    const CLAIMANT: u64 = 9;
    let mut d = domain();
    let held = branch(b"temper/7/p8");
    let claimed = branch(b"temper/7/p9");
    let holder = copy_context(HOLDER, 2, 20);
    let claimant = copy_context(CLAIMANT, 3, 30);
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Ask(Ask::Lifecycle(lifecycle::Ask::Restore { interests: Box::new([]) })));
    assert_eq!(d.resource_holder_context(&held), None);
    assert_eq!(d.standing_task(PROJECT, CHARTER), None);
    standing(&mut d, PROJECT, Some(STANDING));
    tell(&mut d, resources::Ask::HoldTaken { task: HOLDER, resource: held.clone(), context: holder.clone() });
    tell(&mut d, resources::Ask::HoldClaimed { task: CLAIMANT, resource: claimed.clone(), context: claimant.clone() });

    assert_eq!(d.standing_task(PROJECT, CHARTER), Some(STANDING));
    assert_eq!(d.resource_holder_context(&held), Some(holder.as_ref()));
    assert_eq!(d.resource_holder_context(&claimed), None);
    assert_eq!(
        d.copy_holders(holder.project, env().limits.name_bytes).as_slice(),
        [holder.as_ref(), claimant.as_ref()]
    );
}
