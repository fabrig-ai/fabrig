//! A task's new change always relays (temper/docs/design/domain/forge/change/questions.md, 1).
use super::goal_questions::{ANSWER, QUESTION};
use super::{engine, goal_branch, goal_closer, goal_questions, questions};
use temper_engine_domain_forge_change::Route;

#[test]
fn a_stock_goal_starts_a_change_that_relays_and_answers() {
    const CHANGE_RECIPE: &[u8] = b"change";
    let (mut world, goal, _) = goal_branch::running_stock_goal();
    let mut call = engine::ChangeCall::words(b"Add a file".as_slice().into(), None);
    call.recipe = Some(CHANGE_RECIPE.into());
    let answer = world.scripted_call(
        &goal,
        93,
        engine::Tool::Start {
            batch: Box::new([engine::StartCall { call, advisor: None, agree: None, wake_mark: false }]),
        },
    );
    let engine::CallAnswer::Delegated(changes) = answer else { panic!("start: {answer:?}") };
    let [change] = changes.as_ref() else { panic!("one child") };
    let change = change.task;
    let producer = goal_questions::next_producer(&mut world, change);
    assert_eq!(questions::row(&world, change).questions.route, Route::Up);
    let question = world.producer_question(&producer, 100, QUESTION);
    goal_questions::park(&mut world, &producer);
    let up = goal_questions::passed_up(&mut world, goal.task, change, QUESTION);
    let goal = goal_closer::controlling_goal(&mut world, &goal);
    world.goal_answer(&goal, 105, change, up, ANSWER);
    goal_questions::resumed(&mut world, &producer, change, question, ANSWER);
    world.close();
}

#[test]
fn new_way_records_ignore_the_stored_questions_setting() {
    use engine::Record;
    use engine::ways::RECIPE_CHANGE;
    use jig_domain_core::test_access::core;
    use jig_domain_tasks::Parameter;
    use temper_engine_domain_forge::{self as forge, settings};
    use temper_engine_domain_world::forge_routes::Until;
    use temper_protocol_temper_dir::{Questions, read_change};

    const PROJECT: u32 = 1;
    const QUESTIONS_KIND: u32 = 6;
    const QUESTIONS_SETTING: u32 = 1;
    const START: u8 = 190;
    for (stock, setting) in [true, false]
        .into_iter()
        .flat_map(|stock| [None, Some(Route::None), Some(Route::Up)].into_iter().map(move |setting| (stock, setting)))
    {
        let adopt = if stock { temper_engine_domain_world::starting::adopted } else { goal_branch::method };
        let (mut world, request) = goal_branch::stock_goal_world_at(adopt);
        if let Some(route) = setting {
            let key = settings::SettingKey {
                kind: QUESTIONS_KIND,
                scope: PROJECT,
                number: QUESTIONS_SETTING,
                slot: settings::SettingSlot::Change,
            };
            let value = settings::Value::Questions(route);
            let value = settings::SizedValue { size: temper_engine_smith::kinds::size(&value), value };
            let row = settings::SettingRow { key, edit: settings::Edit::Set(value.clone()) };
            world.until(Until::Ready);
            world.store.seed(Box::new([Record::Forge { row: Box::new(forge::Stored::Setting(row)) }]), Box::new([]));
            world.restart_same();
            world.until(Until::Ready);
            assert_eq!(world.root.forge().setting(QUESTIONS_KIND, PROJECT, QUESTIONS_SETTING), Some(&value));
        }
        let goal = goal_branch::start_goal(&mut world, START, request);
        let kept = core(world.root.test_engine()).work(goal).expect("goal's way");
        let change = kept.named(b"change").expect("goal's change recipe");
        let text = change
            .parameters
            .iter()
            .find_map(|parameter| match parameter {
                Parameter::Bytes { name: RECIPE_CHANGE, value } => Some(value),
                _ => None,
            })
            .expect("the change recipe holds its resolved text");
        assert_eq!(read_change(text).expect("resolved change text").questions, Questions::Up, "{stock} {setting:?}");
        world.close();
    }
}
