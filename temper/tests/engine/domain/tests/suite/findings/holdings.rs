//! The finding and its owner task agree across commits and restarts (temper/docs/design/domain/finding-holdings.md, 11).
use super::*;
use forge::{FindingHolding, HoldingState};
use jig_domain_core::{CoreRecord, Record as Core};
use skein_lib::Wall;

pub(super) fn delivered(driver: &Driver, number: u32, task: u64, generation: u64) -> &tasks::ConnectorHolding {
    let holding = row(driver, number).holding.as_ref().expect("finding keeps the holding");
    let due = Wall::from_nanos(holding.since.as_nanos() + 1_800_000_000_000);
    assert_eq!(
        holding,
        &FindingHolding {
            generation,
            holder: Some(task),
            since: holding.since,
            state: HoldingState::Delivered,
            due: Some(due),
            raised: false,
            heard: None,
        }
    );
    let subject = format!("finding 1/{number}");
    let kept = connector_holding(driver, task, subject.as_bytes());
    assert_eq!(kept.generation, generation);
    assert!(kept.entry.is_some());
    assert_eq!(kept.state.heard, None);
    kept
}

fn connector_holding<'a>(driver: &'a Driver, task: u64, subject: &[u8]) -> &'a tasks::ConnectorHolding {
    driver
        .task(task)
        .expect("holder live")
        .connector_holdings()
        .iter()
        .find(|kept| kept.subject.as_ref() == subject && kept.connector == 0)
        .expect("jig keeps the holding")
}

pub(super) fn settled(driver: &Driver, number: u32, generation: u64) {
    let holding = row(driver, number).holding.as_ref().expect("finding keeps the last generation");
    assert_eq!(
        (holding.holder, holding.generation, &holding.state, holding.due, holding.raised),
        (None, generation, &HoldingState::Settled, None, false)
    );
}

pub(super) fn offer_and_hear(driver: &mut Driver, run: &engine::Assignment) {
    let entry = delivered(driver, 1, run.task, 1).entry.expect("numbered entry");
    let channel = Token::new(7);
    driver.send(protocol::up(channel, jig_domain_link::LinkUp::Draining, engine::Parts::none()));
    driver.send(protocol::shutdown(channel, run.task, run.attempt, 0));
    driver.settle();
    let returned = Token::new(8);
    driver.send(protocol::lost(channel));
    driver.send(protocol::hello(returned, Box::new([])));
    driver.settle();
    let retry = driver.last_assignment();
    assert_eq!(retry.task, run.task);
    assert!(retry.attempt > run.attempt);
    assert!(
        retry.messages.iter().any(|message| message.number == entry
            && message.words.as_ref() == b"You hold finding 1/1: qa, high, no area: Broken test"),
        "the next run is offered the holding despite the refused topic"
    );
    delivered(driver, 1, retry.task, 1);
    let before = driver.transactions.len();
    driver.send(protocol::turn(returned, retry.task, retry.attempt, 1, 0, Some(entry), b"Read the finding"));
    driver.settle();
    let kept = connector_holding(driver, retry.task, b"finding 1/1").clone();
    let heard = kept.state.heard.expect("the committed fence heard the entry");
    assert_eq!(u64::from(heard.attempt), retry.attempt);
    let finding = row(driver, 1).clone();
    let holding = finding.holding.as_ref().expect("kept receipt");
    assert_eq!(
        (&holding.state, holding.due, holding.raised),
        (&HoldingState::Heard { attempt: heard.attempt, at: heard.at }, None, false)
    );
    assert!(
        driver.transactions[before..].iter().any(|writes| {
            writes.iter().any(|write| {
                matches!(write, Write::Save(Record::Forge { row })
            if matches!(row.as_ref(), forge::Stored::Finding(row) if row == &finding))
            }) && writes.iter().any(|write| {
                matches!(write, Write::Save(Record::Core(Core::Core(CoreRecord::Turn(turn))))
                if turn.task == retry.task && turn.attempt == retry.attempt)
            }) && writes.iter().any(|write| {
                matches!(write, Write::Save(Record::Core(Core::Tasks(tasks::Stored::Live(row))))
                if row.number == retry.task && row.connector_holdings().contains(&kept))
            })
        }),
        "the fence and both halves of the receipt are committed together"
    );
    driver.reopen(driver.restart_configuration());
    driver.send(protocol::hello(
        returned,
        Box::new([protocol::hosting(retry.task, retry.attempt, jig_domain_link::Phase::Active)]),
    ));
    driver.settle();
    assert_eq!(row(driver, 1), &finding);
    assert_eq!(connector_holding(driver, retry.task, b"finding 1/1"), &kept);
}
