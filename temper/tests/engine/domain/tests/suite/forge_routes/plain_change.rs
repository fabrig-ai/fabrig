//! A plain repository request starts a change in its way (temper/docs/design/domain/ways/README.md, 2).
use super::*;

#[test]
fn a_plain_change_starts_in_its_way_without_a_goal() {
    use temper_engine_domain_world::starting;

    const WORDS: &[u8] = b"Add CSV export to widget";
    let mut world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits { scripted_ways: true, ..StoryLimits::default() },
    );
    world.adopt();
    world.send(protocol::hello_slots(Token::new(7), 2, Box::new([])));
    let mut call = starting::call(Some(b"change"));
    call.words = WORDS.into();
    let change_task = starting::task(&mut world, 93, call, b"change");
    let row = live_task(&world, change_task);
    assert_eq!(row.requester, tasks::Party::Person(1));
    assert_eq!(row.executor(), tasks::Executor::Procedure { connector: 0, code: 2 });
    assert_eq!(row.spec.words.as_ref(), WORDS);
    let producer = reviews::producer_for(&mut world, change_task);
    assert_eq!(live_task(&world, producer.task).requester, tasks::Party::Task(change_task));
    assert!(task_brief(&producer).windows(WORDS.len()).any(|part| part == WORDS));
    let branch = world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::ChangeCold(row) if row.task == change_task => Some(row.branch.clone()),
                _ => None,
            },
            Record::Core(_) => None,
        })
        .expect("the change's branch");
    let base = world.main_tip();
    change_tool::deliver_change_from(&mut world, &producer, &branch, b"Small fix", base);
    let gate = forge_top::change_way::way_gate_number(0);
    let row = light_rules::change_row(&world, change_task);
    let [review] = row.change.gates.as_ref() else { panic!("one way gate: {:?}", row.change.gates) };
    assert_eq!(review.number, gate);
    assert!(review.blocking);
    let [cap] = row.change.capped_reviews.as_ref() else { panic!("the stock review is capped") };
    assert_eq!((cap.number, cap.max_verdicts), (gate, 1));
    assert_eq!(world.merges, 0, "CI alone does not land a stock change");
    light_rules::approve_review_gate(&mut world, change_task, gate);
    for _ in 0..200 {
        world.tick();
        if world.store.rows.contains_key(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(change_task)))) {
            break;
        }
    }
    assert_eq!(world.assigned.len(), 2, "one producer and one reviewer");
    assert_eq!(world.merges, 1, "the plain change lands on the independent fake forge");
    assert!(
        matches!(
            world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(change_task)))),
            Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row))))
                if matches!(row.phase, tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Change { .. })))
        ),
        "the change reports its landed result: {:?}",
        world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(change_task))))
    );
    let main = world.fake.branch(b"org/repo", b"main").expect("landed main");
    assert_eq!(
        world.fake.object(main).expect("merge object").tree.get(b"file".as_slice()).map(AsRef::as_ref),
        Some(b"fixed".as_slice())
    );
    assert!(
        !world.store.rows.values().any(|record| matches!(record,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row)))
            if row.tracked.is_some())),
        "no goal task exists"
    );
}
