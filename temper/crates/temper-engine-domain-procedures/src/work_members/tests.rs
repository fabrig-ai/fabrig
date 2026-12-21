#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "tests build fixtures and compare texts with strings"
)]

use super::{Inputs, Making, Refusal, Requester, WorkSettings, authority, check_deadline, core, gather, tasks};
use alloc::string::String;
use jig_domain_core_vocabulary::{authority as offered, people};
use skein_lib::{Duration, Wall};
use temper_engine_domain_ways::WorkDeadline;
use temper_engine_domain_ways::work::{MemberValues, creation, fill};
use temper_engine_step_kit::goal_hold;

// These walls are in the simulated world's time.
const ROLE: Wall = Wall::from_nanos(Duration::from_secs(1_796_083_200).as_nanos()); // 2026-12-01T00:00:00Z
const SECOND: u64 = Duration::from_secs(1).as_nanos();
const MILESTONE: u64 = goal_hold::HOLDER;

fn role() -> offered::Authority {
    offered::Authority {
        tools: offered::Tools(0),
        models: offered::Models::All,
        grants: Box::new([]),
        delegation: offered::Delegation { kinds: Box::new([]), tasks: 5, depth: 3 },
        budget: offered::Budget { spend: 1_000, deadline: Some(ROLE) },
        notes: offered::Scopes(0),
        note_resources: Box::new([]),
    }
}

fn ask(deadline: Option<WorkDeadline>) -> temper_engine_domain_boundary::StartWork {
    let mut call = creation(1, b"Start it".as_slice().into());
    call.values.deadline = deadline;
    call
}

/// The goal recipe of the step kit's work, with this deadline.
fn goal(deadline: tasks::TemplateDeadline) -> tasks::Recipe {
    let recipes = goal_hold::holder(Box::new([])).recipes.expect("the work's recipes");
    let mut recipe = recipes.named(goal_hold::GOAL).expect("the goal recipe").clone();
    recipe.template.deadline = deadline;
    recipe
}

/// What a start makes of its first task: the delegate and the wall its recipe and the person's request leave it.
fn first_task(recipe: &tasks::Recipe, deadline: Option<WorkDeadline>) -> core::Delegate {
    let call = ask(deadline);
    let values = Making { call: &call, requester: Requester::Person(1), offer: Some(&Ok(role())), caller: None };
    let (authority, budget, _) = authority(&values, None, recipe).expect("a person's authority");
    let values = MemberValues {
        call: &call,
        charter: None,
        executor: tasks::Executor::Person(tasks::PersonAddress::Person(1)),
        authority,
        budget,
        llm: None,
        ignored: Box::default(),
        parameters: Box::default(),
        first: true,
    };
    fill(recipe, values).delegate
}

fn words(refusal: Result<(), Refusal>) -> Option<Box<[u8]>> {
    let Err(refusal) = refusal else { return None };
    let Refusal::Words(words) = refusal else { panic!("a refusal in words") };
    Some(words)
}

#[test]
fn into_requires_the_root_of_a_way_that_gathers() {
    const CONNECTOR: u16 = 1;
    let call = ask(None);
    let values = || Making { call: &call, requester: Requester::Person(1), offer: None, caller: None };
    let forge = crate::change::tests::adopted();
    let settings = WorkSettings::new(&jig_test_profile::start_values::core_config(1, 1).defaults);
    let inputs = Inputs { forge: &forge, settings: &settings, models: &[], model_offer: &[], connector: CONNECTOR };
    let mut fix = goal_hold::holder(Box::new([]));
    let recipes = fix.recipes.as_mut().expect("a work root's recipes");
    recipes.name = b"fix".as_slice().into();
    recipes.recipes[0].template.executor =
        tasks::RecipeExecutor::Procedure { connector: CONNECTOR, code: temper_engine_domain_translate::CHANGE_CODE };
    let mut plain = fix.clone();
    plain.recipes = None;
    plain.work_root = None;
    let mut child = fix.clone();
    child.task += 1;
    for (row, expected) in [
        (&plain, b"--into: task 10 has no way".as_slice()),
        (&child, b"--into: name the work's root task"),
        (&fix, b"--into: way `fix` starts with a change; --into needs a gathering"),
    ] {
        let Err(Refusal::Words(words)) = gather(inputs, Wall::EPOCH, row, values()) else {
            panic!("a refusal in words for task {}", row.task)
        };
        assert_eq!(words.as_ref(), expected);
    }
}

#[test]
fn a_start_is_refused_a_deadline_past_its_bound_or_none_and_kept_one_within_it() {
    const LATE: &[u8] = b"deadline: way `deliver`'s `goal` asks 2026-12-01T00:00:01Z, later than 2026-12-01T00:00:00Z, the latest your role allows; start it with --deadline no later than that";
    const NONE: &[u8] = b"deadline: way `deliver`'s `goal` asks no deadline, later than 2026-12-01T00:00:00Z, the latest your role allows; start it with --deadline no later than that";
    let span = |seconds| tasks::TemplateDeadline::Span(Duration::from_secs(seconds));
    let at = |wall: u64| Some(WorkDeadline::At(Wall::from_nanos(wall)));
    let created = Wall::from_nanos(ROLE.as_nanos() - 60 * SECOND);
    for (case, recipe, asked, expected) in [
        ("a wall a second late", span(60), at(ROLE.as_nanos() + SECOND), Some(LATE)),
        ("no deadline", span(60), Some(WorkDeadline::None), Some(NONE)),
        ("a wall at the bound", span(60), at(ROLE.as_nanos()), None),
        ("a recipe's span within the bound", span(30), None, None),
        ("a span reaching the bound", span(60), None, None),
        ("a span past the bound", span(61), None, Some(LATE)),
    ] {
        let member = first_task(&goal(recipe), asked);
        let refusal = check_deadline(b"deliver", b"goal", &member, created, ROLE, None, true);
        assert_eq!(words(refusal).as_deref(), expected, "{case}");
    }
}

#[test]
fn a_goal_under_a_milestone_is_refused_a_span_past_the_milestones_end_naming_it() {
    // The milestone ends 2 minutes in; the goal's recipe asks 300 s from the 30 s mark.
    let bound = Wall::from_nanos(120 * SECOND);
    let created = Wall::from_nanos(30 * SECOND);
    let member = first_task(&goal(tasks::TemplateDeadline::Span(Duration::from_secs(300))), None);
    let refusal = check_deadline(b"gather", b"goal", &member, created, bound, Some(MILESTONE), false);
    let expected = "deadline: way `gather`'s `goal` asks 1970-01-01T00:05:30Z, later than 1970-01-01T00:02:00Z, when task 10 ends; its recipe's deadline must end by then";
    assert_eq!(words(refusal).as_deref(), Some(expected.as_bytes()));
    let fits = first_task(&goal(tasks::TemplateDeadline::Span(Duration::from_secs(90))), None);
    assert_eq!(words(check_deadline(b"gather", b"goal", &fits, created, bound, Some(MILESTONE), false)), None);
}

#[test]
fn a_task_under_a_parent_takes_the_parents_end_when_it_is_the_earlier_and_ignores_its_own_request() {
    let end = Wall::from_nanos(120 * SECOND);
    let mut parent = goal_hold::holder(Box::new([]));
    parent.authority.budget.deadline = Some(end);
    let call = ask(Some(WorkDeadline::At(Wall::from_nanos(30 * SECOND))));
    let recipe = goal(tasks::TemplateDeadline::Given);
    for (case, offered_end, expected) in [
        ("an offer past the parent's end", Some(ROLE), (Some(end), Some(MILESTONE))),
        ("an offer with no end", None, (Some(end), Some(MILESTONE))),
        (
            "an offer before the parent's end",
            Some(Wall::from_nanos(60 * SECOND)),
            (Some(Wall::from_nanos(60 * SECOND)), None),
        ),
    ] {
        let mut offer = role();
        offer.budget.deadline = offered_end;
        let values = Making { call: &call, requester: Requester::Person(1), offer: Some(&Ok(offer)), caller: None };
        let (authority, budget, bound_by) = authority(&values, Some(&parent), &recipe).expect("a person's authority");
        let values = MemberValues {
            call: &call,
            charter: None,
            executor: tasks::Executor::Person(tasks::PersonAddress::Person(1)),
            authority,
            budget,
            llm: None,
            ignored: Box::default(),
            parameters: Box::default(),
            first: false,
        };
        let member = fill(&recipe, values).delegate;
        assert_eq!((member.authority.budget.deadline, bound_by), expected, "{case}");
        assert_eq!(member.deadline, tasks::Deadline::Named, "{case}: the request's wall is the first task's alone");
    }
}

pub(crate) fn member(deadline: tasks::Deadline, wall: Option<Wall>) -> core::Delegate {
    let mut member = goal_hold::holder(Box::new([]));
    member.authority.budget.deadline = wall;
    core::Delegate {
        wake_mark: false,
        charter: None,
        recipe: None,
        recipes: None,
        executor: tasks::Executor::Agent { charter: 5 },
        charter_scope: tasks::CharterScope::Project,
        spec: tasks::Spec {
            asks: false,
            job: None,
            words: Box::new([]),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Report { words: 1 },
        authority: member.authority,
        deadline,
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: None,
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: people::Budget::Named,
    }
}

fn judged(
    member: &core::Delegate,
    (wall, bound): (u64, u64),
    parent: Option<u64>,
    person_start: bool,
) -> Option<String> {
    let at = |seconds| Wall::from_nanos(Duration::from_secs(seconds).as_nanos());
    let (wall, bound) = (at(wall), at(bound));
    match check_deadline(b"nest", b"inner", member, wall, bound, parent, person_start) {
        Ok(()) => None,
        Err(Refusal::Words(words)) => Some(String::from_utf8_lossy(&words).into_owned()),
        Err(other) => panic!("a refusal in words: {other:?}"),
    }
}

#[test]
fn a_recipe_deadline_past_its_parents_end_is_refused_naming_both_walls_and_the_remedy() {
    let span = |seconds| member(tasks::Deadline::Span(Duration::from_secs(seconds)), None);
    let named =
        |wall: u64| member(tasks::Deadline::Named, Some(Wall::from_nanos(Duration::from_secs(wall).as_nanos())));
    let past = "deadline: way `nest`'s `inner` asks 1970-01-01T00:05:30Z, later than 1970-01-01T00:02:00Z";
    for (what, member, parent, person_start, expected) in [
        (
            "a span past the parent's end",
            span(300),
            Some(10),
            false,
            Some(alloc::format!("{past}, when task 10 ends; its recipe's deadline must end by then")),
        ),
        (
            "a person's start past the end it was given",
            span(300),
            Some(10),
            true,
            Some(alloc::format!("{past}, when task 10 ends; start it with --deadline no later than that")),
        ),
        (
            "a span past what the role allows",
            span(300),
            None,
            false,
            Some(alloc::format!("{past}, the latest your role allows; its recipe's deadline must end by then")),
        ),
        ("a span inside the end", span(60), Some(10), false, None),
        ("a span ending at the end", span(90), Some(10), false, None),
        (
            "a named wall past the end",
            named(330),
            Some(10),
            false,
            Some(alloc::format!("{past}, when task 10 ends; its recipe's deadline must end by then")),
        ),
        ("a named wall inside the end", named(100), Some(10), false, None),
        (
            "no deadline where one is bound",
            member(tasks::Deadline::Named, None),
            Some(10),
            false,
            Some(String::from(
                "deadline: way `nest`'s `inner` asks no deadline, later than 1970-01-01T00:02:00Z, when task 10 ends; its recipe's deadline must end by then",
            )),
        ),
    ] {
        // The call is made at 30 s, and the parent ends at 120 s.
        assert_eq!(judged(&member, (30, 120), parent, person_start), expected, "{what}");
    }
}
