//! Project reads the exact retained batch rather than current delegate membership.
use crate::tests::*;

#[test]
fn project_reads_the_whole_last_created_batch_after_ending_and_refuses_a_partial_list() {
    let (mut core, mut limits) = tree_core();
    let (authenticated, auth_limits) = watch_core();
    core.people = authenticated.people;
    limits.people = auth_limits.people;
    let mut parent = new_row(&core, 100, tasks::Funder::Period { project: 1, period: 1 }, None);
    parent.executor = tasks::Executor::Procedure { connector: RECURRING, code: 1 };
    parent.numbers = tasks::Numbers { budget: 0, spent: 0, spent_below: 0, reserved: 0 };
    parent.authority.delegation.kinds = Box::new([tasks::AuthorityExecutor::Charter(1)]);
    let mut first = new_row(&core, 1, tasks::Funder::Task(100), None);
    first.authority.delegation.kinds = Box::new([]);
    let mut second = first.clone();
    second.number = 2;
    parent.recurring = Some(Box::new(tasks::RecurringTemplate {
        key: 1,
        batch: Box::new([first, second]),
        overlap: tasks::RecurringOverlap::Skip,
    }));
    send_task(
        &mut core,
        &limits,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(1)),
            creator: tasks::Party::Deployment { project: 1 },
            batch: Box::new([parent]),
        },
    );
    send_task(&mut core, &limits, tasks::Event::TickRecurring { task: 100, period: 1 });
    send_task(&mut core, &limits, tasks::Event::RecurringBatch { task: 100, period: 1, numbers: Box::new([101, 102]) });
    assert_eq!(core.tasks.task(100).unwrap().recurring().unwrap().last_batch.as_ref(), [101, 102]);
    for child in [101, 102] {
        send_task(
            &mut core,
            &limits,
            tasks::Event::Cancel {
                reply_to: ReplyTo::new(Token::new(1)),
                by: tasks::Party::Task(100),
                operation: tasks::Cancel { task: child, reason: Box::new([]), grace: None, message: None },
            },
        );
        send_task(&mut core, &limits, tasks::Event::EffectsSettled { task: child });
        send_task(&mut core, &limits, tasks::Event::Settled { task: child });
        assert!(core.tasks.task(child).is_none());
    }
    assert!(core.tasks.task(100).unwrap().delegates.is_empty());
    let Document::Project(project) =
        make(&core, &limits, 1, &Subject::Project { project: 1 }, &window(), Wall::EPOCH).unwrap()
    else {
        panic!("project")
    };
    let line = project.recurring.get(0).unwrap();
    assert_eq!(line.last_batch.len(), 2);
    assert_eq!(line.last_batch.get(0), Some(&101));
    assert_eq!(line.last_batch.get(1), Some(&102));
    limits.documents.lines = 1;
    assert_eq!(
        make(&core, &limits, 1, &Subject::Project { project: 1 }, &window(), Wall::EPOCH),
        Err(Missing::TooLarge)
    );
}

#[test]
fn each_period_of_a_recurring_procedure_makes_its_members_funded_by_that_period() {
    let (mut core, limits) = tree_core();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut member = new_row(&core, 1, tasks::Funder::Period { project: 1, period: 0 }, None);
    member.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    member.numbers.budget = 10;
    member.authority.budget.spend = 10;
    let mut authority = member.authority.clone();
    authority.delegation.kinds = Box::new([tasks::AuthorityExecutor::Charter(1)]);
    authority.delegation.tasks = 2;
    authority.delegation.depth = 1;
    authority.budget.spend = 30;
    let template =
        tasks::RecurringTemplate { key: 1, batch: Box::new([member]), overlap: tasks::RecurringOverlap::Skip };
    drop(step(
        &mut core,
        &env,
        CoreEvent::Application(application::In::StartRecurring { project: 1, authority, template }),
    ));
    let [master] = core.tasks.recurring_tasks(1)[..] else { panic!("one recurring procedure") };
    let [first] = core.tasks.task(master).expect("master live").delegates[..] else { panic!("one period batch") };
    let funded_by = |core: &Core, task: u64, period: u64| {
        let Some(row) = core.tasks.task(task) else { panic!("task {task} live") };
        row.funder == tasks::Funder::Recurring { project: 1, task: master, period }
    };
    assert!(funded_by(&core, first, 1), "the first period's member");
    assert_eq!(core.tasks.task(first).expect("member").requester, tasks::Party::Task(master));
    send_task(
        &mut core,
        &limits,
        tasks::Event::Cancel {
            reply_to: ReplyTo::new(Token::new(1)),
            by: tasks::Party::Task(master),
            operation: tasks::Cancel { task: first, reason: Box::new([]), grace: None, message: None },
        },
    );
    send_task(&mut core, &limits, tasks::Event::EffectsSettled { task: first });
    send_task(&mut core, &limits, tasks::Event::Settled { task: first });
    drop(step(
        &mut core,
        &env,
        CoreEvent::Application(application::In::Period { project: 1, period: 2, budget: 1_000, next: None }),
    ));
    let [next] = core.tasks.task(master).expect("master live").delegates[..] else { panic!("one period batch") };
    assert_ne!(next, first);
    assert!(funded_by(&core, next, 2), "the next period's member");
}
