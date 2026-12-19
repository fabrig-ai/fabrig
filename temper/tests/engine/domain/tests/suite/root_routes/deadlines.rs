//! Deadline ordering belongs to the injected clock.
use super::*;

// A one-second delegate span made at ten seconds, its creator parked before its wall.
const MADE: Duration = Duration::from_secs(10);
const SPAN: Duration = Duration::from_secs(1);
const PAST: Duration = Duration::from_millis(11_001);
const LATER: Wall = Wall::from_nanos(20_000_000_000);
// Director, owner, subowner and implementer occupy one slot each.
const TASKS: u32 = 4;
const DEPTH: u32 = 3;
// Four retained calls: three delegations and the pass.
const CALLS: u32 = 4;
// The batch fixture's 150-unit director funds the 80-unit owner. Its 40-unit
// subowner funds the 10-unit implementer and the fixture's five-unit runs.
const OWNER_SPEND: u64 = 80;
const SUBOWNER_SPEND: u64 = 40;

fn delegator(words: &[u8], spend: u64, depth: u32) -> engine::Delegate {
    let mut member = report_delegate(words, Box::new([]));
    member.authority.budget.spend = spend;
    member.authority.delegation =
        tasks::Delegation { kinds: Box::new([tasks::AuthorityExecutor::Charter(1)]), tasks: depth, depth };
    member
}

fn family() -> (Driver, engine::Assignment, engine::Assignment, engine::Assignment, engine::Assignment) {
    let (mut configuration, mut bounds) = batch_settings(TASKS, DEPTH, 500, false, false, false);
    report_tree_settings(&mut configuration, &mut bounds);
    bounds.call_records = CALLS;
    bounds.journal.writes = EXTENDED_BATCH_WRITES;
    let driver = Driver::configured(Store::new(), configuration, &bounds);
    let (mut driver, director) = batch_root(driver, TASKS, start_report_tree);
    let mut owner = delegator(b"owner", OWNER_SPEND, 2);
    owner.authority.budget.deadline = Some(LATER);
    let owner = driver.recipe_member(director.task, b"owner", owner);
    let owner = call_batch(&mut driver, &director, 701, Box::new([owner]))[0];
    let owner = assigned_task(&driver, owner);
    turn(&mut driver, &director, 1, 0);
    driver.settle();
    driver.fire_at(MADE);
    driver.settle();
    let mut subowner = delegator(b"subowner", SUBOWNER_SPEND, 1);
    subowner.deadline = tasks::Deadline::Span(SPAN);
    let subowner = driver.recipe_member(owner.task, b"subowner", subowner);
    let subowner = call_batch(&mut driver, &owner, 702, Box::new([subowner]))[0];
    let subowner = assigned_task(&driver, subowner);
    turn(&mut driver, &owner, 1, 0);
    driver.settle();
    let a5 = child(&mut driver, &subowner);
    turn(&mut driver, &subowner, 1, 0);
    driver.settle();
    (driver, director, owner, subowner, a5)
}

fn child(driver: &mut Driver, subowner: &engine::Assignment) -> engine::Assignment {
    let member = driver.recipe_member(subowner.task, b"report", report_delegate(b"a5", Box::new([])));
    let child = call_batch(driver, subowner, 703, Box::new([member]))[0];
    assigned_task(driver, child)
}

fn held(driver: &mut Driver, subowner: &engine::Assignment, park_at: Duration) {
    driver.fire_at(park_at);
    driver.settle();
    park_task(driver, subowner);
    driver.fire_at(PAST);
    driver.settle();
}

fn pass(driver: &mut Driver, owner: &engine::Assignment, subowner: u64) {
    tool_call(
        driver,
        owner,
        704,
        engine::Tool::DecideEscalation { task: subowner, revision: 1, decision: engine::EscalationDecision::Pass },
    );
}

fn empty_person_inbox(driver: &mut Driver) {
    use jig_domain_core::reads;
    driver.send(engine::Event::Party(engine::PartyInput::Read {
        reply_to: ReplyTo::new(Token::new(707)),
        sign_in: driver.session(),
        read: Box::new(reads::Read::Inbox {
            group: reads::Group::Needs,
            filter: reads::Filter { project: None, goal: None },
            from: None,
        }),
    }));
    driver.settle();
    let page = driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| match delivery {
            Delivery::Read { answer: reads::Answer::Page(page), .. } => Some(page),
            _ => None,
        })
        .expect("person's inbox");
    assert!(page.rows.is_empty() && !page.cut && page.next.is_none());
}

#[test]
fn a_deadline_hold_passes_from_owner_to_director_once() {
    let (mut driver, director, owner, subowner, running) = family();
    held(&mut driver, &subowner, MADE);
    assert!(
        matches!(live(&driver, running.task).phase, tasks::Phase::Active(tasks::Active::Running { .. })),
        "the held creator's running delegate goes on"
    );
    pass(&mut driver, &owner, subowner.task);
    driver.fire_at(Duration::from_secs(12));
    driver.settle();
    assert!(matches!(
        driver.answered(704),
        Some(engine::CallAnswer::EscalationDecided { outcome: tasks::EscalationOutcome::Passed { .. }, .. })
    ));
    assert!(matches!(live(&driver, subowner.task).escalation,
        tasks::Escalation::Waiting { revision: 1, holder: tasks::EscalationHolder::Task(task), .. } if task == director.task));
    assert_eq!(messages_to(&driver, &owner).len(), 1);
    assert_eq!(messages_to(&driver, &director).len(), 1);
    empty_person_inbox(&mut driver);
    assert!(matches!(live(&driver, subowner.task).phase, tasks::Phase::Held { why: tasks::Hold::Deadline, .. }));
}
