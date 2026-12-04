//! The named tool reads classes from the caller's durable work, not from the way file.
use super::*;
use jig_domain_contract::ops::Parameter;
use jig_domain_core::test_access;

const WAY: &[u8] = b"testing";
const WORK_DECIDES: &[u8] = b"[reaches]\ntests = \"decide\"\n";
const WORK_ASKS: &[u8] = b"[reaches]\ntests = \"ask\"\n";

fn restore_work(world: &mut World, task: u64, text: Option<&[u8]>) {
    world.drain_cut();
    let revision = test_access::core(world.root.test_engine()).work(task).map_or(1, |work| work.revision + 1);
    let mut row = live_task(world, task).clone();
    let tasks::Executor::Agent { charter } = row.executor() else { panic!("work's agent") };
    let recipe: Box<[u8]> = b"start".as_slice().into();
    row.work = task;
    row.recipe = Some(recipe.clone());
    let parameters: Box<[Parameter]> = match text {
        Some(text) => Box::new([Parameter::Bytes { name: 1, value: text.into() }]),
        None => Box::new([]),
    };
    let works = tasks::WorkRecord {
        root: task,
        project: row.project,
        charters: 0,
        start: recipe.clone(),
        recipes: Box::new(tasks::Recipes {
            name: WAY.into(),
            shown: Box::new([]),
            source: b"stock".as_slice().into(),
            revision,
            parameters,
            recipes: Box::new([tasks::Recipe {
                name: recipe,
                delegates: Box::new([]),
                gathers: None,
                parameters: Box::new([]),
                template: tasks::RecipeTemplate {
                    executor: tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Deployment(charter)),
                    contract: tasks::Contract::Report { words: 1 },
                    shallower: 1,
                    budget: tasks::TemplateBudget::Given,
                    deadline: tasks::TemplateDeadline::Given,
                    tracked: row.tracked,
                    flags: row.flags,
                    label: 2,
                    grace: None,
                    llm: None,
                    resources: Box::new([]),
                    wake: None,
                },
            }]),
        }),
    };
    world.store.seed(
        Box::new([
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Work(Box::new(works)))),
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(Box::new(row)))),
        ]),
        Box::new([]),
    );
    world.restart_same();
    world.until(Until::Ready);
    assert!(test_access::core(world.root.test_engine()).work(task).is_some(), "restored the caller's work");
}

fn project_asks(world: &mut World) {
    classes(
        world,
        Classes {
            items: Box::new([Item {
                subject: Subject::Kind(Kind::Tests),
                words: Box::new([]),
                class: Class::Ask,
                act: None,
            }]),
            sets: Box::new([]),
        },
    );
}

#[test]
fn a_way_supplies_the_kinds_but_always_ask_still_applies() {
    for (way, words, expected, reason) in [
        (
            false,
            b"Review the tests".as_slice(),
            reach(Kind::Tests, Class::Ask, false),
            "tests asks your person while they are here",
        ),
        (true, b"Review the tests", reach(Kind::Tests, Class::Decide, false), ""),
        (
            true,
            b"Review the tests\nAsks: always",
            Reach { reason: Reason::Always, ..reach(Kind::Tests, Class::AskAway, false) },
            "your words say Asks: always",
        ),
    ] {
        let (mut world, run) = start(true, words);
        project_asks(&mut world);
        if way {
            restore_work(&mut world, run.task, Some(WORK_DECIDES));
        }
        let answer = world.scripted_call(&run, CALL, tool(Kind::Tests));
        assert_answer(&world, &answer, Some(expected), reason);
        assert_row(&world, &run, Some(expected));
        assert!(world.root.pop_fact().is_none());
        world.close();
    }
}

#[test]
fn missing_or_invalid_work_classes_ask_by_the_project_and_name_the_work() {
    for (text, why) in
        [(None, "missing classes text"), (Some(b"[reaches]\ntests = \"wait\"\n".as_slice()), "invalid classes text")]
    {
        let (mut world, run) = start(true, b"Review the tests");
        project_asks(&mut world);
        restore_work(&mut world, run.task, text);
        let answer = world.scripted_call(&run, CALL, tool(Kind::Tests));
        let expected = Some(reach(Kind::Tests, Class::Ask, false));
        assert_answer(&world, &answer, expected, "tests asks your person while they are here");
        assert_row(&world, &run, expected);
        assert_eq!(
            world.root.pop_fact(),
            Some(engine::Fact::WorkClassesUnreadable(engine::WorkClassesDiagnostic {
                work: run.task,
                way: WAY.into(),
                why,
            }))
        );
        assert!(world.root.pop_fact().is_none());
        world.close();
    }
}

#[test]
fn a_named_decision_replays_after_the_work_classes_change() {
    let (mut world, run) = start(true, b"Review the tests");
    project_asks(&mut world);
    restore_work(&mut world, run.task, Some(WORK_DECIDES));
    let original = world.scripted_call(&run, CALL, tool(Kind::Tests));
    let completion = live_task(&world, run.task).turn();
    assert_answer(&world, &original, Some(reach(Kind::Tests, Class::Decide, false)), "");
    world.until(Until::Ready);
    let before = rows(&world);

    restore_work(&mut world, run.task, Some(WORK_ASKS));
    let answer =
        world.scripted_call_at(&run, CALL + 1, engine::Call { completion, position: 1, tool: tool(Kind::Tests) });
    assert_eq!(answer, original);
    assert_eq!(rows(&world), before, "the named replay writes no second decision");
    let fresh = world.scripted_call(&run, CALL + 2, tool(Kind::Tests));
    assert_answer(
        &world,
        &fresh,
        Some(reach(Kind::Tests, Class::Ask, false)),
        "tests asks your person while they are here",
    );
    world.close();
}
