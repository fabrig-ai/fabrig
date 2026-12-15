use super::catalogue::sparse_catalogue;
use crate::tests::new_core;
use crate::tests::*;
const OWNER: u64 = 1;
const PROJECT: u32 = 1;
const UNKNOWN: u32 = 99;

#[test]
fn a_policy_change_naming_an_unknown_template_is_refused() {
    let (mut core, _) = make_tree();
    let change = people::PolicyChange::Templates {
        overrides: Box::new([people::TemplateOverride {
            template: UNKNOWN,
            executor: None,
            budget: None,
            deadline: None,
            priority: Some(5),
        }]),
    };
    assert_eq!(core.change_policy(&limits(), OWNER, PROJECT, change), Err(people::Refusal::Unknown));
}

#[test]
fn a_policy_change_past_the_templates_limit_is_refused() {
    let (mut core, _) = make_tree();
    let mut overrides = List::with_capacity(9);
    for _ in 0_u32..9 {
        overrides
            .push(people::TemplateOverride {
                template: UNKNOWN,
                executor: None,
                budget: None,
                deadline: None,
                priority: Some(5),
            })
            .expect("nine overrides");
    }
    let overrides = overrides.into_boxed();
    assert_eq!(
        core.change_policy(&limits(), OWNER, PROJECT, people::PolicyChange::Templates { overrides }),
        Err(people::Refusal::Limit { which: people::LimitKind::Policy })
    );
}

#[test]
fn a_policy_change_overriding_a_template_twice_is_refused_as_a_repeated_identity() {
    let (mut core, _) = make_tree();
    core.settings.current_mut().test_templates(Box::new([template()]));
    let first = people::TemplateOverride {
        template: template().number,
        executor: None,
        budget: None,
        deadline: None,
        priority: Some(5),
    };
    let kept = people::PolicyChange::Templates { overrides: Box::new([first.clone()]) };
    core.change_policy(&limits(), OWNER, PROJECT, kept).expect("one override per template");
    let twice = people::PolicyChange::Templates {
        overrides: Box::new([first.clone(), people::TemplateOverride { priority: Some(7), ..first.clone() }]),
    };
    assert_eq!(
        core.change_policy(&limits(), OWNER, PROJECT, twice),
        Err(people::Refusal::Limit { which: people::LimitKind::Duplicate })
    );
    assert_eq!(core.projects.overrides(PROJECT), Some([first].as_slice()));
}

pub(super) fn template() -> Template {
    Template {
        cadence: None,
        name: None,
        resources: Box::new([people::Symbol { connector: 1, symbol: 7 }]),
        number: PROJECT,
        shown: Box::from(&b"work"[..]),
        executor: people::TemplateExecutor::Chosen,
        contract: tasks::Contract::Report { words: 32 },
        shallower: 1,
        budget: people::TemplateBudget::Given,
        deadline: people::TemplateDeadline::Given,
        tracked: Some(1),
        flags: tasks::Flags {
            ended_by: tasks::EndedBy::Result,
            conversation: false,
            listed: true,
            retention: tasks::Retention::Kept,
        },
        label: 2,
        grace: None,
        llm: None,
    }
}

#[test]
fn project_templates_without_overrides_read_current_templates_for_known_and_unknown_projects() {
    let (mut core, _) = make_tree();
    core.settings.current_mut().test_templates(Box::new([template()]));
    for project in [PROJECT, UNKNOWN] {
        assert_eq!(core.project_templates(project).as_ref(), &[template()], "project {project}");
    }
}

fn core_with_template_override() -> Core {
    let (mut core, limits) = make_tree();
    core.settings.current_mut().test_templates(Box::new([template()]));
    core.change_policy(
        &limits,
        OWNER,
        PROJECT,
        people::PolicyChange::Templates { overrides: Box::new([executor_override(PROJECT)]) },
    )
    .expect("configured charter override");
    core
}

#[test]
fn project_templates_apply_only_the_named_projects_overrides() {
    let core = core_with_template_override();
    for (project, executor) in
        [(PROJECT, people::TemplateExecutor::Charter(PROJECT)), (UNKNOWN, people::TemplateExecutor::Chosen)]
    {
        assert_eq!(
            core.project_templates(project).as_ref(),
            &[Template { executor, ..template() }],
            "project {project}"
        );
    }
}

#[test]
fn project_templates_omit_retired_templates_even_with_retained_project_overrides() {
    let mut core = core_with_template_override();
    let revision = core.settings.current().newest().checked_add(1).expect("next revision");
    drop(crate::settings::apply(
        core.settings.current_mut(),
        &[crate::settings::Item {
            setting: crate::settings::Setting::Template(PROJECT),
            edit: crate::settings::Edit::Removed,
        }],
        revision,
    ));
    assert!(core.project_templates(PROJECT).is_empty());
}

#[test]
fn an_override_replaces_only_the_fields_it_names() {
    let empty =
        people::TemplateOverride { template: PROJECT, executor: None, budget: None, deadline: None, priority: None };
    for (name, overrides, expected) in [
        ("none", empty.clone(), template()),
        (
            "executor",
            people::TemplateOverride { executor: Some(people::TemplateExecutor::Charter(PROJECT)), ..empty.clone() },
            Template { executor: people::TemplateExecutor::Charter(PROJECT), ..template() },
        ),
        (
            "budget",
            people::TemplateOverride {
                budget: Some(people::TemplateBudget::AsAllowed { cap: Some(20) }),
                ..empty.clone()
            },
            Template { budget: people::TemplateBudget::AsAllowed { cap: Some(20) }, ..template() },
        ),
        (
            "deadline",
            people::TemplateOverride {
                deadline: Some(people::TemplateDeadline::Span(Duration::from_secs(2))),
                ..empty.clone()
            },
            Template { deadline: people::TemplateDeadline::Span(Duration::from_secs(2)), ..template() },
        ),
        (
            "priority",
            people::TemplateOverride { priority: Some(5), ..empty },
            Template { tracked: Some(5), ..template() },
        ),
    ] {
        assert_eq!(
            templates::merged(&[template()], core::slice::from_ref(&overrides)).as_ref(),
            core::slice::from_ref(&expected),
            "{name}"
        );
        let (mut core, _) = make_tree();
        core.settings.current_mut().test_templates(Box::new([template()]));
        assert_eq!(templates::current_merged(core.settings.current(), &[overrides]).as_ref(), &[expected], "{name}");
    }
}

#[test]
fn an_override_naming_no_configured_template_serves_nothing() {
    let overrides =
        people::TemplateOverride { template: UNKNOWN, executor: None, budget: None, deadline: None, priority: Some(5) };
    assert_eq!(templates::merged(&[template()], &[overrides]).as_ref(), &[template()]);
}

#[test]
fn a_priority_override_leaves_an_untracked_template_untracked() {
    let untracked = Template { tracked: None, ..template() };
    let overrides =
        people::TemplateOverride { template: PROJECT, executor: None, budget: None, deadline: None, priority: Some(5) };
    assert_eq!(templates::merged(core::slice::from_ref(&untracked), &[overrides]).as_ref(), &[untracked]);
}

const OTHER_CHARTER: u32 = 2;
const FIRST_MODEL: u8 = 0;
const OTHER_MODEL: u8 = 1;
const LOW: u8 = 0;
const HIGH: u8 = 1;
/// One past this fixture's two efforts.
const UNKNOWN_EFFORT: u8 = 2;
/// One past this fixture's two configured models.
const UNKNOWN_MODEL: u8 = 2;

fn choice(main: tasks::ModelEffort, subagents: &[tasks::ModelEffort]) -> tasks::LlmChoice {
    tasks::LlmChoice { later: None, account: None, main: Some(main), subagents: Some(subagents.into()) }
}

fn template_settings() -> Config {
    let mut settings = config(41);
    let first = scripted_model();
    let mut other = scripted_model();
    other.name = Box::from(&b"other"[..]);
    other.efforts = Box::new([]);
    let mut both = settings.defaults.charters.first().expect("fixture charter").clone();
    both.policy.model = first.clone();
    both.policy.alternatives = Box::new([other.clone()]);
    let mut narrow = both.clone();
    narrow.number = OTHER_CHARTER;
    narrow.policy.model = other.clone();
    narrow.policy.alternatives = Box::new([]);
    settings.settings.models = Box::new([first, other]);
    settings.defaults.charters = Box::new([both, narrow]);
    settings.defaults.templates = Box::new([Template {
        executor: people::TemplateExecutor::Charter(PROJECT),
        llm: Some(choice(
            tasks::ModelEffort { model: FIRST_MODEL, effort: Some(HIGH), speed: None },
            &[tasks::ModelEffort { model: OTHER_MODEL, effort: None, speed: None }],
        )),
        ..template()
    }]);
    settings
}

fn executor_override(number: u32) -> people::TemplateOverride {
    people::TemplateOverride {
        template: PROJECT,
        executor: Some(people::TemplateExecutor::Charter(number)),
        budget: None,
        deadline: None,
        priority: None,
    }
}

fn choice_fits(main: tasks::ModelEffort, subagents: &[tasks::ModelEffort], executor: u32) -> bool {
    let mut settings = template_settings();
    settings.defaults.templates.first_mut().expect("template").llm = Some(choice(main, subagents));
    {
        let current = crate::settings::Current::new(settings.defaults, &limits(), &[]);
        templates::valid(&current, &settings.settings, &[executor_override(executor)])
    }
}

const FIRST_CHOICE: tasks::ModelEffort = tasks::ModelEffort { model: FIRST_MODEL, effort: Some(LOW), speed: None };
const OTHER_CHOICE: tasks::ModelEffort = tasks::ModelEffort { model: OTHER_MODEL, effort: None, speed: None };
const NO_SUBAGENTS: &[tasks::ModelEffort] = &[];

// Setting 8 is empty, setting 39 takes LOW, and the table ends at setting 64.
const HOLE_CHOICE: tasks::ModelEffort = tasks::ModelEffort { model: 7, effort: None, speed: None };
const ADDED_CHOICE: tasks::ModelEffort = tasks::ModelEffort { model: 38, effort: Some(LOW), speed: None };
const PAST_CATALOGUE: tasks::ModelEffort = tasks::ModelEffort { model: 64, effort: None, speed: None };

fn current_choice_fits(main: tasks::ModelEffort, subagents: &[tasks::ModelEffort]) -> bool {
    let mut config = config(41);
    config.settings.models = crate::settings::catalogue::rows(&sparse_catalogue());
    let current = crate::settings::Current::new(config.defaults, &limits(), &[]);
    let value = Template { llm: Some(choice(main, subagents)), ..template() };
    templates::valid_current_executor(&current, &config.settings, &value, value.executor)
}

#[test]
fn a_current_template_executor_refuses_a_catalogue_hole() {
    for invalid in [HOLE_CHOICE, PAST_CATALOGUE] {
        for (main, subagents) in [(invalid, NO_SUBAGENTS), (FIRST_CHOICE, [invalid].as_slice())] {
            assert!(!current_choice_fits(main, subagents), "main {main:?}, subagents {subagents:?}");
        }
    }
}

#[test]
fn a_current_template_executor_accepts_a_model_after_a_gap() {
    for (main, subagents) in [(ADDED_CHOICE, NO_SUBAGENTS), (FIRST_CHOICE, [ADDED_CHOICE].as_slice())] {
        assert!(current_choice_fits(main, subagents), "main {main:?}, subagents {subagents:?}");
    }
}

#[test]
fn compatible_merged_template_choices_are_accepted() {
    for (name, main, subagents, executor) in [
        ("first effort", FIRST_CHOICE, [OTHER_CHOICE].as_slice(), PROJECT),
        ("last effort", tasks::ModelEffort { effort: Some(HIGH), ..FIRST_CHOICE }, NO_SUBAGENTS, PROJECT),
        ("other charter", OTHER_CHOICE, NO_SUBAGENTS, OTHER_CHARTER),
    ] {
        assert!(choice_fits(main, subagents, executor), "{name}");
    }
}

fn with_later(main: tasks::ModelEffort, later: tasks::ModelEffort) -> tasks::LlmChoice {
    tasks::LlmChoice {
        later: Some(tasks::LlmLater { main: Some(later), subagents: Some(Box::new([])) }),
        ..choice(main, NO_SUBAGENTS)
    }
}

#[test]
fn merged_template_choices_outside_the_effective_charter_are_refused() {
    for (name, llm, executor, resumes) in [
        (
            "missing main effort",
            choice(tasks::ModelEffort { effort: None, ..FIRST_CHOICE }, NO_SUBAGENTS),
            PROJECT,
            false,
        ),
        (
            "unknown main model",
            choice(tasks::ModelEffort { model: UNKNOWN_MODEL, effort: None, speed: None }, NO_SUBAGENTS),
            PROJECT,
            false,
        ),
        (
            "main effort past end",
            choice(tasks::ModelEffort { effort: Some(UNKNOWN_EFFORT), ..FIRST_CHOICE }, NO_SUBAGENTS),
            PROJECT,
            false,
        ),
        ("main outside charter", choice(FIRST_CHOICE, NO_SUBAGENTS), OTHER_CHARTER, false),
        ("sub-agent outside charter", choice(OTHER_CHOICE, &[FIRST_CHOICE]), OTHER_CHARTER, false),
        (
            "sub-agent missing effort",
            choice(FIRST_CHOICE, &[tasks::ModelEffort { effort: None, ..FIRST_CHOICE }]),
            PROJECT,
            false,
        ),
        (
            "sub-agent effort past end",
            choice(FIRST_CHOICE, &[tasks::ModelEffort { effort: Some(UNKNOWN_EFFORT), ..FIRST_CHOICE }]),
            PROJECT,
            false,
        ),
        (
            "sub-agent takes no effort",
            choice(FIRST_CHOICE, &[tasks::ModelEffort { effort: Some(LOW), ..OTHER_CHOICE }]),
            PROJECT,
            false,
        ),
        ("unknown executor", choice(FIRST_CHOICE, NO_SUBAGENTS), UNKNOWN, false),
        ("later outside charter", with_later(OTHER_CHOICE, FIRST_CHOICE), OTHER_CHARTER, false),
        ("later under resuming charter", with_later(FIRST_CHOICE, OTHER_CHOICE), PROJECT, true),
    ] {
        let mut settings = template_settings();
        for charter in &mut settings.defaults.charters {
            charter.policy.resume = resumes;
        }
        let template = settings.defaults.templates.first_mut().unwrap();
        template.llm = Some(llm);
        template.executor = people::TemplateExecutor::Charter(executor);
        let mut limits = limits();
        limits.tasks.charters = OTHER_CHARTER;
        limits.run_bytes = 4096;
        let current = crate::settings::Current::new(settings.defaults, &limits, &[]);
        assert!(!templates::valid(&current, &settings.settings, &[executor_override(executor)]), "{name}: policy");
        assert_eq!(
            crate::settings::check(&current, &settings.settings, &[1], &limits),
            Err(crate::settings::Failure {
                setting: crate::settings::Setting::Template(PROJECT),
                fault: crate::settings::Fault::Reference,
                detail: None
            }),
            "{name}: configuration"
        );
    }
}

#[test]
fn template_defaults_and_edits_keep_only_the_members_they_name() {
    use crate::routing::{party::dispatch::Routed, settings::dispatch};
    use crate::settings::{Change, Decider, Edit, Item, Running, Setting, Value};

    let mut configuration = template_settings();
    let mut limits = limits();
    limits.tasks.charters = 2;
    limits.run_bytes = 4096;
    let executor = people::TemplateExecutor::Charter(OTHER_CHARTER);
    configuration.defaults.charters[1].policy.resume = true;
    let named = tasks::LlmChoice { account: None, main: None, subagents: Some(Box::new([OTHER_CHOICE])), later: None };
    let mut partial =
        tasks::LlmChoice { later: Some(tasks::LlmLater { main: None, subagents: None }), ..named.clone() };
    configuration.defaults.templates = Box::new([Template { executor, llm: Some(partial.clone()), ..template() }]);
    let mut core = new_core(configuration, &limits).unwrap();
    let setting = Setting::Template(PROJECT);
    assert_eq!(core.settings.current().template(PROJECT).unwrap().llm, Some(named));

    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut work = Queue::uncapped();
    let mut routed = Routed::new(&mut work);
    let room = dispatch::route_writes(&env.limits).unwrap();
    let edit = |choice| Change {
        against: 1,
        running: Running::Stays,
        items: Box::new([Item {
            setting,
            edit: Edit::Set(Value::Template(Box::new(Template { executor, llm: Some(choice), ..template() }))),
        }]),
    };
    partial.subagents = Some(Box::new([FIRST_CHOICE]));
    assert_eq!(
        dispatch::decide(&mut core, &env, &mut routed, Decider::Party(OWNER), None, edit(partial.clone()), room),
        Err(people::Refusal::NotWellFormed {
            at: 0,
            why: people::Malformed::Settings { setting, fault: crate::settings::Fault::Reference, detail: None },
        }),
    );
    partial.subagents = Some(Box::new([]));
    assert_eq!(dispatch::decide(&mut core, &env, &mut routed, Decider::Party(OWNER), None, edit(partial), room), Ok(2),);
    let kept = tasks::LlmChoice { account: None, main: None, subagents: Some(Box::new([])), later: None };
    assert_eq!(core.settings.current().template(PROJECT).unwrap().llm, Some(kept));
}

#[test]
fn settings_changes_and_restore_check_retained_template_speeds() {
    use crate::settings::{self as s, Changed, Edit, Failure, Fault, Item, Setting, Value};

    for (speed, accepted) in [(b"fast".as_slice(), true), (tasks::STANDARD_SPEED, true), (b"priority", false)] {
        let (mut config, limits) = super::charters::with_model_speeds();
        config.defaults.templates = Box::new([template()]);
        config.defaults.charters[0].policy.resume = false;
        config.defaults.models = Box::default();
        let current = s::Current::new(config.defaults.clone(), &limits, &[]);
        let choice = with_later(
            FIRST_CHOICE,
            tasks::ModelEffort { speed: skein_lib::Name::from_checked(speed), ..FIRST_CHOICE },
        );
        let value = Value::Template(Box::new(Template {
            executor: people::TemplateExecutor::Charter(PROJECT),
            llm: Some(choice.clone()),
            ..template()
        }));
        let setting = Setting::Template(PROJECT);
        let failure = Failure { setting, fault: Fault::Reference, detail: None };
        let items = [Item { setting, edit: Edit::Set(value.clone()) }];
        assert_eq!(
            s::check_change(&current, &items, &config.settings, &config.connectors, &limits),
            if accepted { Ok(()) } else { Err(failure) },
            "change with {speed:?}",
        );

        let mut core = new_core(config, &limits).unwrap();
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let _begin = core.start_begin(false, env.wall);
        let mut head = core.settings.current().newest_head().clone();
        head.against = 1;
        head.number = 2;
        assert!(core.restore_setting(
            s::Record::Revision {
                history: false,
                revision: s::Revision { head, items: Box::default(), applications: Box::default() },
            },
            &limits,
        ));
        assert!(core.restore_setting(
            s::Record::Changed { setting, changed: Changed { value: Some(value), revision: 2 } },
            &limits,
        ));
        assert_eq!(core.settings_restored(&env), accepted, "restore with {speed:?}");
        if accepted {
            assert_eq!(core.settings.current().template(PROJECT).unwrap().llm, Some(choice));
        } else {
            assert_eq!(core.start_failure(), Some(crate::start::Failure::Settings { failure, changed: true }));
        }
    }
}

#[test]
fn a_policy_override_checks_the_speed_in_the_resolved_charter() {
    let (mut core, limits) = make_tree();
    let mut catalogue_model = scripted_model();
    speed_example(&mut catalogue_model);
    // Keep the catalogue choice valid, so only the effective charter distinguishes the cases.
    core.settings.configured_mut().models = Box::new([catalogue_model.clone()]);
    for (speed, model, accepted) in [
        (b"fast".as_slice(), catalogue_model, true),
        (tasks::STANDARD_SPEED, scripted_model(), true),
        (b"fast", scripted_model(), false),
    ] {
        let mut charter = core.charter(PROJECT).unwrap().clone();
        charter.policy.model = model;
        core.settings.current_mut().resolved.insert(PROJECT, charter).unwrap();
        let choice =
            choice(FIRST_CHOICE, &[tasks::ModelEffort { speed: skein_lib::Name::from_checked(speed), ..FIRST_CHOICE }]);
        core.settings.current_mut().test_templates(Box::new([Template { llm: Some(choice.clone()), ..template() }]));
        let overrides = Box::new([executor_override(PROJECT)]);
        let change = people::PolicyChange::Templates { overrides };
        let before = template_policy(&core);
        let outcome = core.change_policy(&limits, OWNER, PROJECT, change);
        if accepted {
            assert!(outcome.is_ok(), "declared speed or standard: {speed:?}");
            let merged = core.project_templates(PROJECT);
            assert_eq!(merged[0].executor, people::TemplateExecutor::Charter(PROJECT));
            assert_eq!(merged[0].llm, Some(choice));
        } else {
            assert_eq!(outcome, Err(people::Refusal::Authority { proposable: None, lacking: people::Lack::Shape }));
            assert_eq!(template_policy(&core), before);
        }
    }
}

fn template_core() -> (Core, Limits) {
    let (mut core, limits) = make_tree();
    let configured = template_settings();
    *core.settings.configured_mut() = configured.settings;
    *core.settings.current_mut() = crate::settings::Current::new(configured.defaults, &limits, &[]);
    (core, limits)
}

fn template_policy(core: &Core) -> people::PolicyValue {
    let templates = core.projects.overrides(PROJECT).unwrap_or_default();
    policy::snapshot(
        core.authority.policy(PROJECT).expect("policy"),
        core.projects.permissions(PROJECT).expect("permissions"),
        templates,
    )
    .expect("snapshot")
}

fn requester_template(conversation: bool) -> Template {
    let mut value = template();
    value.executor = people::TemplateExecutor::Charter(PROJECT);
    value.flags.ended_by = tasks::EndedBy::Requester;
    value.flags.conversation = conversation;
    value
}

#[test]
fn requester_template_overrides_refuse_invalid_ending_authority_without_changing_policy() {
    let (mut core, limits) = make_tree();
    core.settings.current_mut().test_templates(Box::new([requester_template(false)]));
    let templates = templates::current_merged(core.settings.current(), &[]);
    let before = template_policy(&core);
    let change = people::PolicyChange::Templates { overrides: Box::new([executor_override(PROJECT)]) };
    assert_eq!(
        core.change_policy(&limits, OWNER, PROJECT, change),
        Err(people::Refusal::Authority { proposable: None, lacking: people::Lack::Shape }),
    );
    assert_eq!(template_policy(&core), before);
    assert_eq!(templates::current_merged(core.settings.current(), &[]), templates);
    assert_eq!(core.projects.overrides(PROJECT).expect("seed overrides"), []);
}

#[test]
fn a_standing_template_admits_a_chosen_agent_charter() {
    for executor in [people::TemplateExecutor::Charter(PROJECT), people::TemplateExecutor::Chosen] {
        let mut config = config(41);
        let mut value = template();
        value.executor = executor;
        value.flags.ended_by = tasks::EndedBy::Standing;
        value.flags.conversation = false;
        value.tracked = None;
        assert!(templates::valid_executor(&value, executor, &config.defaults.charters, &config.settings.models));
        config.defaults.templates = Box::new([value.clone()]);
        let current = crate::settings::Current::new(config.defaults, &limits(), &[]);
        assert!(templates::valid_current_executor(&current, &config.settings, &value, executor));
        assert_eq!(crate::settings::check(&current, &config.settings, &config.connectors, &limits()), Ok(()));
        value.flags.conversation = true;
        assert!(!templates::valid_current_executor(&current, &config.settings, &value, executor));
        value.flags.conversation = false;
        value.tracked = Some(1);
        assert!(!templates::valid_current_executor(&current, &config.settings, &value, executor));
    }
}

#[test]
fn startup_refuses_a_requester_charter_without_conversation() {
    let mut config = config(41);
    config.defaults.templates = Box::new([requester_template(false)]);
    let current = crate::settings::Current::new(config.defaults, &limits(), &[]);
    assert_eq!(
        crate::settings::check(&current, &config.settings, &config.connectors, &limits()),
        Err(crate::settings::Failure {
            setting: crate::settings::Setting::Template(1),
            fault: crate::settings::Fault::Shape,
            detail: None
        })
    );
}

#[test]
fn an_incompatible_template_edit_leaves_the_entire_policy_unchanged() {
    let (mut core, limits) = template_core();
    let before = template_policy(&core);
    let change = people::PolicyChange::Templates { overrides: Box::new([executor_override(OTHER_CHARTER)]) };
    assert_eq!(
        core.change_policy(&limits, OWNER, PROJECT, change),
        Err(people::Refusal::Authority { proposable: None, lacking: people::Lack::Shape }),
    );
    assert_eq!(template_policy(&core), before);
}

#[test]
fn stored_template_overrides_keep_their_values_without_rechecking_admission() {
    let (original, limits) = template_core();
    let before = template_policy(&original);
    for (name, overrides) in [
        ("incompatible", Box::<[people::TemplateOverride]>::from([executor_override(OTHER_CHARTER)])),
        ("unknown charter", Box::from([executor_override(UNKNOWN)])),
        ("duplicate template", Box::from([executor_override(PROJECT), executor_override(PROJECT)])),
    ] {
        let mut core = new_core(config(41), &limits).expect("restoring core");
        let _start = core.start_begin(false, Wall::EPOCH);
        let mut restored = before.clone();
        restored.period_spend = 1;
        restored.templates = overrides;
        assert!(core.restore_policy(&limits, PROJECT, Box::from("Project 1"), restored.clone()), "{name}");
        assert_eq!(core.projects.overrides(PROJECT), Some(restored.templates.as_ref()), "{name}");
    }
}

#[test]
fn a_valid_template_override_changes_and_restores_the_policy() {
    let (mut core, limits) = template_core();
    let overrides: Box<[people::TemplateOverride]> = Box::new([executor_override(PROJECT)]);
    let (value, _) = core
        .change_policy(&limits, OWNER, PROJECT, people::PolicyChange::Templates { overrides: overrides.clone() })
        .expect("compatible override");
    clear_projects(&mut core, &limits);
    assert!(core.restore_policy(&limits, PROJECT, Box::from("Project 1"), value));
    assert_eq!(core.projects.overrides(PROJECT), Some(overrides.as_ref()));
}

#[test]
fn prospective_templates_follow_set_removal_and_reset_without_publishing() {
    use crate::settings::{self as s, Edit, Item, Setting, Value};
    let (mut core, _) = make_tree();
    core.settings.current_mut().test_templates(Box::new([template()]));
    let changed = Template { shown: Box::from(b"changed".as_slice()), ..template() };
    let added = Template { number: 33, ..template() };
    let set = |value: Template| Item {
        setting: Setting::Template(value.number),
        edit: Edit::Set(Value::Template(Box::new(value))),
    };
    drop(s::apply(core.settings.current_mut(), &[set(changed.clone()), set(added.clone())], 2));
    let before = core.project_templates(PROJECT);
    for (name, items, expected) in [
        ("unchanged", Box::<[Item]>::from([]), Box::<[Template]>::from([changed.clone(), added.clone()])),
        ("set", Box::<[Item]>::from([set(template())]), Box::<[Template]>::from([template(), added.clone()])),
        (
            "remove default",
            Box::<[Item]>::from([Item { setting: Setting::Template(PROJECT), edit: Edit::Removed }]),
            Box::<[Template]>::from([added.clone()]),
        ),
        (
            "reset default",
            Box::<[Item]>::from([Item { setting: Setting::Template(PROJECT), edit: Edit::Reset }]),
            Box::<[Template]>::from([template(), added]),
        ),
        (
            "reset addition",
            Box::<[Item]>::from([Item { setting: Setting::Template(33), edit: Edit::Reset }]),
            Box::<[Template]>::from([changed.clone()]),
        ),
        (
            "remove addition",
            Box::<[Item]>::from([Item { setting: Setting::Template(33), edit: Edit::Removed }]),
            Box::<[Template]>::from([changed]),
        ),
    ] {
        assert_eq!(s::check::templates(core.settings.current(), &items).as_ref(), expected.as_ref(), "{name}");
        assert_eq!(core.project_templates(PROJECT), before, "{name} leaves accepted settings alone");
    }
}
