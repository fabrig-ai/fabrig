use super::*;
use forge::settings as s;
use jig_domain_contract::settings::Facts;
use skein_forge::api::Repository;
use skein_lib::{Time, Wall};
use temper_engine_domain_ways::{Resolving, WorkValues, resolve, work::offers};
use temper_engine_step_kit::{goal_hold, start::limits};
use temper_protocol_temper_dir::{Questions, read_change};

const CONNECTOR: u16 = 7;
const FOLLOW_CODE: u32 = 7;
const STEP: u64 = 1;
const PROJECT: u32 = 5;
const OWNER: u64 = 9;
const FOLLOW_TASK: u64 = goal_hold::HOLDER;
const FOLLOW: u32 = 1;
const SOURCE: Repository = Repository { forge: 3, repository: 1 };
const SOURCE_BRANCH: &[u8] = b"upstream";
const TARGET: Repository = Repository { forge: 1, repository: 1 };
const AFTER: Commit = [0x12; 32];
// The delegate needs four parameters and room for the recipe text and landing brief.
const PARAMETERS: u32 = 4;
const SPEC_BYTES: u32 = 4096;
const MINIMUM_SPEND: u64 = 6;
const FOLLOW_BUDGET: u64 = 40;
const TASK_ROOM: u32 = 4;
const DEPTH: u32 = 3;

struct OfferedFollow {
    forge: forge::Domain,
    env: Env<Limits>,
    context: tasks::RunContext,
    resolved: Resolved,
}

fn offered_follow() -> OfferedFollow {
    let mut limits = limits();
    limits.tasks.parameters = PARAMETERS;
    limits.tasks.spec_bytes = SPEC_BYTES;
    // A repository resource names its kind, host, organization and repository.
    limits.authority.segments = 4;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut forge = change::tests::adopted();
    let mut rules = jig_test_profile::start_values::core_config(1, 1).defaults.rules;
    rules.minimum_run_spend = MINIMUM_SPEND;
    forge.revise_charter_floors(&Facts::rules_only(1, rules).current);

    let setting = s::Follow {
        source: s::FollowSource { repository: SOURCE, branch: SOURCE_BRANCH.into(), paths: Box::new([]) },
        target: s::FollowTarget { repository: TARGET, branch: Box::new([]) },
        owner: s::FollowOwner::Task(OWNER),
        start: s::FollowStart::Owner,
        way: None,
        check: s::FollowCheck {
            workflow: b"check.yml".as_slice().into(),
            artifact: b"result".as_slice().into(),
            format: temper_engine_domain_forge_tiers::Format::Lines,
        },
    };
    let key = s::SettingKey { kind: 12, scope: PROJECT, number: FOLLOW, slot: s::SettingSlot::Change };
    let edit = s::Edit::Set(s::SizedValue { size: 128, value: s::Value::Follow(setting) });
    let row = forge::FollowRow {
        project: PROJECT,
        follow: FOLLOW,
        source: SOURCE,
        branch: SOURCE_BRANCH.into(),
        heard: Some(AFTER),
        task: Some(FOLLOW_TASK),
        stopped: None,
        queue: Box::new([forge::FollowEntry {
            before: [0; 32],
            after: AFTER,
            pull: None,
            commits: Box::new([forge::FollowCommit { id: AFTER, message: b"Port the handoff".as_slice().into() }]),
            more_commits: 0,
            files: None,
            more_files: 0,
            change: None,
            state: forge::FollowState::NotMade,
            word: false,
            remake: false,
            notice_owed: false,
        }]),
        skips: Box::new([]),
        parity: None,
        questions: Box::new([]),
        pending: None,
    };
    for record in [forge::Stored::Setting(s::SettingRow { key, edit }), forge::Stored::Follow(row)] {
        forge::step(&mut forge, &env.with(env.limits.forge), forge::Event::Restore { record }, &mut Queue::uncapped());
    }
    let mut context = tasks::RunContext {
        project: PROJECT,
        requester: tasks::Party::Task(OWNER),
        executor: tasks::Executor::Procedure { connector: CONNECTOR, code: FOLLOW_CODE },
        procedure_pending: true,
        recipe: None,
        recipes: None,
        work_root: None,
        tasks_left: TASK_ROOM,
        numbers: tasks::Numbers { budget: FOLLOW_BUDGET, spent: 8, spent_below: 6, reserved: 0 },
        ..goal_hold::holder(Box::new([]))
    };
    context.authority.delegation.depth = DEPTH;
    context.authority.delegation.tasks = TASK_ROOM;
    context.authority.budget.spend = FOLLOW_BUDGET;
    forge.offer_procedure_step(CONNECTOR, FOLLOW_CODE, STEP, Box::new(context.clone()));

    let way = offers::follow_change(b"project 5", &offers::Catalog::Stock, None).expect("stock follow way");
    let input = Resolving {
        ways: None,
        stock: true,
        name: way.name.clone(),
        source: b"stock".as_slice().into(),
        revision: 0,
        values: &WorkValues::EMPTY,
        charters: &[],
        composed: &[],
        deployment: &[(b"implementer".as_slice().into(), 1), (b"reviewer".as_slice().into(), 2)],
        shapes: &jig_test_profile::fixtures::templates(),
        text_bytes: SPEC_BYTES,
        requester: tasks::PersonAddress::Person(1),
        forge: CONNECTOR,
    };
    let resolved = resolve(&input, &way).expect("stock change resolves");
    OfferedFollow { forge, env, context, resolved }
}

fn planned_change(plan: &Plan) -> &Delegate {
    let executor = tasks::Executor::Procedure { connector: CONNECTOR, code: CHANGE_CODE };
    for op in &plan.decision.ops {
        if let Op::Create { batch: Batch::Tasks(batch) } = op {
            for child in batch {
                if child.executor == executor {
                    return child;
                }
            }
        }
    }
    panic!("the follow offers a change delegate");
}

#[test]
fn a_follow_refuses_short_spend_only_when_budgets_are_on() {
    const REFUSAL: &[u8] =
        b"the follow cannot fund or describe its next change within its authority and specification bound";
    let OfferedFollow { forge, env, mut context, resolved } = offered_follow();
    // Out of 40, 14 was spent. Half of what is neither spent nor reserved is the next share.
    for (budgets, reserved, expected) in [
        (Budgets::On, 15, Err(REFUSAL)),
        (Budgets::On, 14, Err(REFUSAL)),
        (Budgets::On, 12, Ok(7)),
        (Budgets::Off, 15, Ok(5)),
        (Budgets::Off, 14, Ok(6)),
    ] {
        context.numbers.reserved = reserved;
        let planned = plan(&forge, CONNECTOR, &env, &context, &resolved, budgets);
        let spend = match &planned {
            Ok(Some(planned)) => {
                let child = planned_change(planned);
                assert_eq!(child.budget, people::Budget::Named);
                Ok(child.authority.budget.spend)
            }
            Ok(None) => panic!("an offered follow plans its queued change"),
            Err(words) => Err(words.as_ref()),
        };
        assert_eq!(spend, expected, "{budgets:?}, reserved {reserved}");
    }
}

fn parameter_text(spec: &tasks::Spec, number: u32) -> &[u8] {
    for parameter in &spec.parameters {
        if let tasks::Parameter::Bytes { name, value } = parameter
            && *name == number
        {
            return value;
        }
    }
    panic!("no text for parameter {number}");
}

#[test]
fn a_stock_follow_delegate_carries_its_own_recipe_and_landing() {
    let OfferedFollow { forge, env, context, resolved } = offered_follow();
    let row = forge.follow_task(FOLLOW_TASK).expect("follow queue");
    let setting = forge.follow(PROJECT, FOLLOW).expect("follow setting");
    let entry = row.queue.first().expect("queued landing");
    let child = delegate(
        &forge,
        CONNECTOR,
        &env,
        &delegation(&context),
        row,
        entry,
        setting,
        MINIMUM_SPEND + 1,
        1,
        &resolved,
        Budgets::On,
    )
    .expect("stock follow delegate");

    let recipes = child.recipes.expect("the delegate carries a work's own recipes");
    assert_eq!(recipes.name.as_ref(), b"change");
    assert_eq!(recipes.revision, 0);
    assert_eq!(child.recipe.as_deref(), Some(b"change".as_slice()));
    assert!(recipes.named(b"change").is_some(), "the named start is among the delegate's recipes");

    let resource = forge::tag(TARGET.forge, TARGET.repository);
    let target = tasks::Parameter::Resource { name: 1, connector: CONNECTOR, resource };
    assert!(child.spec.parameters.contains(&target), "the change targets the follow's target repository");
    assert_eq!(parameter_text(&child.spec, 2), b"main", "an empty target branch uses the target's landing");
    let recipe_text = parameter_text(&child.spec, forge::WAY_CHANGE);
    assert_eq!(read_change(recipe_text).expect("the way's change text").questions, Questions::Up);
    let provenance =
        change_follows(parameter_text(&child.spec, 18), env.limits.forge.follow_merge).expect("follow provenance");
    assert_eq!(provenance.follow, FOLLOW);
    assert_eq!(provenance.commits.as_ref(), &[AFTER]);
    assert!(child.spec.words.starts_with(b"Follow org/extra 121212121212: Port the handoff\n"));
}
