//! Where a goal's change lands: the nearest goal branch its requester chain holds, and no other base.
use super::*;
use crate::catch_up;
use crate::recipe_terms;
use jig_domain_contract::ops::AncestorContext;
use skein_lib::{List, Queue, Time, Wall};
use temper_engine_step_kit::{goal_hold, project_charters::owned_repository, start::limits};

const GOAL: u64 = goal_hold::HOLDER;
const COORDINATOR: u64 = 11;
const PRODUCER: u64 = 12;
const LOOSE: u64 = 13;

fn env() -> Env<Limits> {
    Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits() }
}

fn branch(task: u64) -> Box<[u8]> {
    let repository = owned_repository(1);
    tree_branch(&repository, GOAL, b'g', task, None, env().limits.forge.name_bytes).expect("a goal branch name")
}

fn lineage(ancestors: &[u64]) -> Box<[AncestorContext]> {
    let mut lineage = List::with_capacity(3);
    for task in ancestors {
        let ancestor = AncestorContext {
            task: *task,
            executor: tasks::Executor::Agent { charter: 5 },
            contract: tasks::Contract::Report { words: 384 },
            requester: tasks::Party::Person(1),
            work: None,
            flags: tasks::Flags::PLAIN,
        };
        lineage.push(ancestor).expect("room for the ancestor");
    }
    lineage.into_boxed()
}

/// A forge whose goal and its subtree coordinator hold their goal branches, with the tasks' lineages told.
fn forge_of_goals() -> forge::Domain {
    let env = env();
    let config = forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) };
    let configured = [forge::Configured {
        admin_connect: false,
        bot: Box::new([]),
        owned: None,
        git: Box::new([]),
        web: None,
        read_only: false,
        number: 1,
        kind: forge::Kind::Forgejo,
        mode: forge::Mode::Owned,
        asked: true,
    }];
    let mut forge =
        forge::Domain::new(&env.limits.forge, 7, config, &[], &configured, false).expect("bounded forge fixture");
    forge.restore_begin(env.wall);
    let mut records = List::with_capacity(3);
    records.push(forge::Stored::Repository(owned_repository(1))).expect("room for the repository");
    for task in [GOAL, COORDINATOR] {
        let name = forge::Name {
            forge: 1,
            repository: 1,
            what: branch_what(&branch(task), env.limits.forge.name_bytes).expect("a branch name"),
        };
        let hold = forge::Hold {
            name,
            task,
            writer: None,
            beside: None,
            caught_up: None,
            start_head: None,
            dot_goal: forge::DotGoal::Unrecorded,
            design_writers: Box::new([]),
            drift: None,
        };
        records.push(forge::Stored::Hold(hold)).expect("room for the hold");
    }
    for record in records.into_boxed() {
        forge::step(&mut forge, &env.with(env.limits.forge), forge::Event::Restore { record }, &mut Queue::uncapped());
    }
    let restored = forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic };
    forge::step(&mut forge, &env.with(env.limits.forge), restored, &mut Queue::uncapped());
    for (task, ancestors) in
        [(GOAL, &[][..]), (COORDINATOR, &[GOAL][..]), (PRODUCER, &[COORDINATOR, GOAL][..]), (LOOSE, &[][..])]
    {
        let mut context = goal_hold::holder(Box::new([]));
        context.task = task;
        context.root = if task == LOOSE { LOOSE } else { GOAL };
        context.lineage = lineage(ancestors);
        forge.keep_procedure_context(Box::new(context));
    }
    forge
}

#[test]
fn a_change_lands_in_the_nearest_goal_branch_its_requester_chain_holds() {
    let forge = forge_of_goals();
    let env = env();
    let repository = owned_repository(1);
    let main: Box<[u8]> = b"main".as_slice().into();
    let outside = boundary::ChangeLanding::Branch(main.clone());
    let named = boundary::ChangeLanding::Branch(branch(COORDINATOR));
    let goal = boundary::ChangeLanding::Goal;
    for (requester, landing, expected) in [
        // The goal's own change, named or not, lands in its branch.
        (GOAL, None, Ok(branch(GOAL))),
        (GOAL, Some(&goal), Ok(branch(GOAL))),
        // A subtree's change lands in the subtree's branch, not the goal's, and so does its producer's.
        (COORDINATOR, None, Ok(branch(COORDINATOR))),
        (COORDINATOR, Some(&goal), Ok(branch(COORDINATOR))),
        (PRODUCER, None, Ok(branch(COORDINATOR))),
        // A named branch is taken as named; the recipe's own base then decides whether it is allowed.
        (GOAL, Some(&outside), Ok(main.clone())),
        (COORDINATOR, Some(&named), Ok(branch(COORDINATOR))),
        // With no goal branch in its chain a change lands in the repository's landing branch, or is refused.
        (LOOSE, None, Ok(main.clone())),
        (LOOSE, Some(&goal), Err(b"landing goal: this task holds no goal branch in org/repo.".as_slice())),
    ] {
        let landed = change_landing(&forge, &env, requester, &repository, landing);
        match (landed, expected) {
            (Ok(branch), Ok(expected)) => assert_eq!(branch, expected, "task {requester}, {landing:?}"),
            (Err(ChangeRefused::Words(words)), Err(expected)) => assert_eq!(words.as_ref(), expected),
            (landed, expected) => panic!("task {requester}, {landing:?}: {landed:?}, expected {expected:?}"),
        }
    }
}

fn member() -> Delegate {
    Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        deadline: tasks::Deadline::Named,
        executor: tasks::Executor::Procedure { connector: 0, code: CHANGE_CODE },
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: b"A change".as_slice().into(),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Change { connector: 0, kind: 1, words: 384, choices: Box::new([]) },
        authority: goal_hold::holder(Box::new([])).authority,
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(tasks::WakePolicy::DEFAULT),
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: people::Budget::Named,
    }
}

#[test]
fn a_recipe_refuses_a_change_naming_a_landing_other_than_its_own_base() {
    const WORDS: &[u8] = b"landing: the recipe decides where this change lands; omit landing or name that branch";
    let forge = forge_of_goals();
    let env = env();
    let repository = owned_repository(1);
    let context = tasks::DelegationContext {
        project: 5,
        requester: tasks::Party::Task(GOAL),
        deciding: true,
        authority: goal_hold::holder(Box::new([])).authority,
        numbers: tasks::Numbers { budget: 100, spent: 0, spent_below: 0, reserved: 0 },
        tasks_left: 20,
    };
    let main: Box<[u8]> = b"main".as_slice().into();
    for (requester, landing, base, refused) in [
        // Omitted, or naming the goal or its branch: the recipe's base is where the change lands.
        (GOAL, None, branch(GOAL), false),
        (GOAL, Some(boundary::ChangeLanding::Goal), branch(GOAL), false),
        (GOAL, Some(boundary::ChangeLanding::Branch(branch(GOAL))), branch(GOAL), false),
        // Naming main, a whole goal's child would bypass the goal's isolation.
        (GOAL, Some(boundary::ChangeLanding::Branch(main.clone())), branch(GOAL), true),
        // A held subtree's child lands in the subtree's branch, not in its goal's branch or in main.
        (COORDINATOR, None, branch(COORDINATOR), false),
        (COORDINATOR, Some(boundary::ChangeLanding::Branch(main)), branch(COORDINATOR), true),
        (COORDINATOR, Some(boundary::ChangeLanding::Branch(branch(GOAL))), branch(COORDINATOR), true),
    ] {
        let mut change = boundary::ChangeCall::words(b"A child".as_slice().into(), None);
        change.landing = landing.clone();
        let setup = recipe_terms::Setup {
            task: requester,
            context: &context,
            change: &change,
            repository: &repository,
            base,
            text: None,
            llm: boundary::ChangeLlm::default(),
            direct: false,
        };
        let result = recipe_terms::prepare(&forge, 0, &env, &mut member(), setup);
        let words = match &result {
            Err(ChangeRefused::Words(words)) => words.as_ref() == WORDS,
            Ok(()) | Err(ChangeRefused::Refusal(_)) => false,
        };
        assert_eq!(words, refused, "task {requester}, {landing:?}: {result:?}");
    }
}

#[test]
fn a_recipe_lands_into_the_repositorys_branch_or_into_the_parent_goal_branch_it_holds() {
    use temper_protocol_temper_dir as dir;
    const NO_PARENT: &[u8] = b"the recipe lands into parent, but the parent holds no branch in this repository";
    let forge = forge_of_goals();
    let env = env();
    let repository = owned_repository(1);
    let main: Box<[u8]> = b"main".as_slice().into();
    for (parent, into, expected) in [
        (Some(GOAL), dir::Into::Base, Ok(main.clone())),
        (None, dir::Into::Base, Ok(main)),
        // A held subtree lands whole into the branch its parent goal holds.
        (Some(GOAL), dir::Into::Parent, Ok(branch(GOAL))),
        (Some(COORDINATOR), dir::Into::Parent, Ok(branch(COORDINATOR))),
        (None, dir::Into::Parent, Err(NO_PARENT)),
        (Some(LOOSE), dir::Into::Parent, Err(NO_PARENT)),
    ] {
        match (catch_up::destination(&forge, &env, parent, &repository, into), expected) {
            (Ok(base), Ok(expected)) => assert_eq!(base, expected, "{parent:?}"),
            (Err(ChangeRefused::Words(words)), Err(expected)) => assert_eq!(words.as_ref(), expected),
            (landed, expected) => panic!("{parent:?}: {landed:?}, expected {expected:?}"),
        }
    }
}
