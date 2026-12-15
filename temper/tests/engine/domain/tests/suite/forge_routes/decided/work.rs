//! The named tool reads classes from the caller's durable work, not from the way file.
use super::*;
use jig_domain_contract::ops::Parameter;
use jig_domain_core::test_access;

const WAY: &[u8] = b"coordinate";
const WORK_DECIDES: &[u8] = b"[reaches]\ntests = \"decide\"\n";
const WORK_ASKS: &[u8] = b"[reaches]\ntests = \"ask\"\n";

fn restore_work(world: &mut World, task: u64, text: Option<&[u8]>) {
    world.drain_cut();
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Work(work)))) =
        world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Work(task))))
    else {
        panic!("the started goal owns its work")
    };
    let mut work = work.clone();
    work.recipes.revision += 1;
    work.recipes.parameters = match text {
        Some(text) => Box::new([Parameter::Bytes { name: 1, value: text.into() }]),
        None => Box::new([]),
    };
    world.store.seed(Box::new([Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Work(work)))]), Box::new([]));
    world.restart_same();
    world.until(Until::Ready);
    assert!(test_access::core(world.root.test_engine()).work(task).is_some(), "restored the caller's work");
    // Restore also accounts for deployment notes; this is not a class decision.
    discard_startup_facts(world);
}

fn discard_startup_facts(world: &mut World) {
    while let Some(fact) = world.root.pop_fact() {
        assert!(matches!(fact, engine::Fact::DrafterNotes { .. }), "{fact:?}");
    }
}

fn project_asks(world: &mut World) {
    set_project_reaches(world, 1, b"[defaults.reaches]\ntests = 'ask'\n", false);
}

#[test]
fn a_goal_brief_lists_the_items_of_its_work_table() {
    let mut brief = temper_limits_fixtures::small().root.brief;
    brief.sections = brief.sections.max(8);
    let world = World::configured_limits(
        true,
        true,
        true,
        1000,
        Gate::default(),
        None,
        StoryLimits { brief: Some(brief), slots: Some(3), kinds: true, ..StoryLimits::default() },
    );
    let (mut world, run) = tracked_world_with_classes(world, b"Fix the tests", Some(CUSTOM_CLASSES));
    let charter = temper_engine_smith::charter(&run);
    let section = charter
        .brief
        .sections
        .iter()
        .find(|section| section.title.as_ref() == b"What may be decided for your person")
        .unwrap_or_else(|| {
            panic!(
                "expected decided section, charter {}, authority {:?}, brief kinds {:?}",
                run.charter,
                run.run.authority.tools,
                run.sections.iter().map(|section| &section.kind).collect::<Vec<_>>(),
            )
        });
    let text = std::str::from_utf8(&section.text).expect("work classes text");
    assert_eq!(text.lines().nth(1), Some("- 8, implementation: Fixes that keep the wire format; decided."));
    let engine::Tool::Decided(mut call) = tool(Kind::Implementation) else { panic!("decided tool") };
    call.under = 8;
    let answer = world.scripted_call(&run, CALL, engine::Tool::Decided(call));
    let engine::CallAnswer::Decided { took: Some(took), reach: Some(judgment), .. } = answer else {
        panic!("the listed item should decide the call: {answer:?}");
    };
    assert_eq!(took.as_ref(), b"Small");
    assert_eq!(judgment.class, Class::Decide);
    assert_eq!(judgment.under, 8);
    world.close();
}

#[test]
fn a_way_supplies_the_kinds_but_always_ask_still_applies() {
    for (way, words, expected, reason) in [
        (
            false,
            b"Review the tests".as_slice(),
            reach(Kind::Tests, Class::Ask, false),
            "tests asks your person unless their dial is hands-off",
        ),
        (true, b"Review the tests", reach(Kind::Tests, Class::Decide, false), ""),
        (
            true,
            b"Review the tests\nAsks: always",
            Reach { reason: Reason::Always, ..reach(Kind::Tests, Class::MustAsk, false) },
            "your words say Asks: always",
        ),
    ] {
        let (mut world, run) = start(way, words);
        project_asks(&mut world);
        discard_startup_facts(&mut world);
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
        assert_answer(&world, &answer, expected, "tests asks your person unless their dial is hands-off");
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
        "tests asks your person unless their dial is hands-off",
    );
    world.close();
}
