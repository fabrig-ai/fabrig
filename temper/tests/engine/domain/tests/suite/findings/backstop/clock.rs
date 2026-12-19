//! The findings alarm through the real engine and its durable store.
use super::*;
use skein_lib::Wall;

const CHANNEL: Token = Token::new(7);
const ONE: &[u8] = b"You hold 1 finding not heard yet: finding 1/1.";

fn file_at(driver: &mut Driver, area: Option<&[u8]>, number: u32) {
    assert_eq!(
        application(driver, Application::FileFinding(file(area))),
        ApplicationAnswer::FileFinding(forge::FileFindingAnswer::Filed { number })
    );
}

fn disconnect(driver: &mut Driver, run: &engine::Assignment) {
    driver.send(protocol::up(CHANNEL, jig_domain_link::LinkUp::Draining, engine::Parts::none()));
    driver.send(protocol::shutdown(CHANNEL, run.task, run.attempt, 0));
    driver.settle();
    driver.send(protocol::lost(CHANNEL));
    driver.settle();
}

fn at(driver: &mut Driver, wall: Wall) {
    let delta = Duration::from_nanos(wall.as_nanos().checked_sub(driver.env.wall.as_nanos()).expect("move forward"));
    driver.advance_to(driver.env.now.saturating_add(delta));
    driver.settle();
    assert_eq!(driver.env.wall, wall);
}

fn plus(wall: Wall, span: Duration) -> Wall {
    Wall::from_nanos(wall.as_nanos() + span.as_nanos())
}

fn holding(driver: &Driver, number: u32) -> &forge::FindingHolding {
    row(driver, number).holding.as_ref().expect("holding kept")
}

fn due(driver: &Driver, number: u32) -> Wall {
    holding(driver, number).due.expect("holding due")
}

fn signals(driver: &Driver, task: u64) -> Vec<&tasks::Word> {
    news(driver, task).into_iter().filter(|word| !word.each && word.words.starts_with(SIGNAL)).collect()
}

#[test]
fn a_restart_signals_an_overdue_finding_at_once() {
    let (mut driver, run) = driver();
    disconnect(&mut driver, &run);
    settings(&mut driver, None, Some(s::AreaOwner::Task(run.task)));
    file_at(&mut driver, None, 1);
    let overdue = plus(due(&driver, 1), Duration::from_secs(600));
    let config = driver.restart_configuration();
    let limits = driver.env.limits;
    let mut resumed = Driver::from_store_at(driver.take_store(), config, &limits, overdue);
    resumed.settle();
    let pending = signals(&resumed, run.task);
    let [word] = pending.as_slice() else { panic!("one signal on restore: {pending:?}") };
    assert_eq!((word.at, word.words.as_ref()), (overdue, ONE));
    assert_eq!(due(&resumed, 1), plus(overdue, PACE));
    assert_eq!(holding(&resumed, 1).generation, 1);
}

#[test]
fn legacy_findings_are_taken_once_but_routed_ones_are_left() {
    let (mut driver, run) = driver();
    disconnect(&mut driver, &run);
    settings(&mut driver, Some(area(s::AreaOwner::Party(1))), Some(s::AreaOwner::Task(run.task)));
    for number in 1..=3 {
        file_at(&mut driver, Some(b"tests"), number);
        assert_eq!(holding(&driver, number).holder, None);
    }
    let mut records = Vec::new();
    for number in 1..=3 {
        let mut old = row(&driver, number).clone();
        if number == 1 {
            old.area = None;
        } else if number == 3 {
            old.state = forge::FindingState::Routed;
            old.goal = Some(run.task);
        }
        records.push(forge::Stored::Finding(old));
    }
    let decoded = from_earlier_layout(records, &driver.env.limits);
    driver.store.seed(decoded, Box::new([]));
    driver.reopen(driver.restart_configuration());
    driver.settle();
    holdings::delivered(&driver, 1, run.task, 1);
    holdings::settled(&driver, 2, 0);
    assert_eq!(row(&driver, 3).holding, None);
    assert!(news(&driver, run.task).is_empty(), "the entry is the first pass's only wake");
    assert!(findings_subscriber(&driver, run.task).is_none());

    let first = due(&driver, 1);
    at(&mut driver, first);
    assert!(findings_subscriber(&driver, run.task).is_some(), "the first signal installs the topic");
    let signalled: Vec<_> = signals(&driver, run.task).iter().map(|word| word.words.as_ref()).collect();
    assert_eq!(signalled, [ONE], "no routed finding is signalled");
    assert_eq!(holding(&driver, 1).generation, 1);
    assert_eq!(holding(&driver, 2).due, None);
    assert_eq!(row(&driver, 3).holding, None);
}

// The memory store starts after layout conversion. Write the finding with the
// earlier layout (no holding member), then apply its derived read conversion.
fn from_earlier_layout(rows: Vec<forge::Stored>, limits: &engine::Limits) -> Box<[Record]> {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use temper_protocol_store::{OWNER_SET, records};
    let current = OWNER_SET.families[0].current;
    let previous = current.replace(" holding: option FindingHolding = none", "");
    assert!(previous.len() < current.len());
    let current = schema::parse(current.as_bytes()).expect("current store schema");
    let previous = schema::parse(previous.as_bytes()).expect("earlier finding layout");
    let current_root = current.root(b"Row", Some(b"finding")).expect("current finding variant");
    let previous_root = previous.root(b"Row", Some(b"finding")).expect("earlier finding variant");
    let write = Plan::between(Mode::Read, &current, current_root, &[], &previous, previous_root, &[])
        .expect("a layout without the holding member");
    let load = Plan::between(Mode::Read, &previous, previous_root, &[], &current, current_root, &[])
        .expect("the missing holding defaults to none");
    let mut workspace = Workspace::new();
    assert!(workspace.fit(&write) && workspace.fit(&load));
    let mut old = skein_lib::Buffer::with_capacity(8192);
    let mut normalized = skein_lib::Buffer::with_capacity(8192);
    let bounds = temper_protocol_store::bounds(&limits.forge, limits.tasks.spec_bytes).expect("store limits");
    rows.into_iter()
        .map(|row| {
            let current = records::encode(&row);
            write.convert(&current, &mut old, &mut workspace).expect("write the pre-holdings row");
            assert!(old.as_slice().len() < current.len(), "the holding member was not written");
            load.convert(old.as_slice(), &mut normalized, &mut workspace).expect("convert the previous layout");
            let row = records::decode(normalized.as_slice(), &bounds).expect("read the converted finding");
            assert!(matches!(&row, forge::Stored::Finding(finding) if finding.holding.is_none()));
            Record::Forge { row: Box::new(row) }
        })
        .collect()
}

#[test]
fn a_due_page_is_one_commit_and_its_news_keeps_whole_subjects() {
    let mut limits = limits();
    limits.forge.findings_per_project = 40;
    limits.tasks.inbox_messages = 40;
    limits.tasks.message_bytes = 64;
    let (mut driver, run) = configured_driver(&limits, configuration(), 0, 1);
    disconnect(&mut driver, &run);
    settings(&mut driver, None, Some(s::AreaOwner::Task(run.task)));
    file_at(&mut driver, None, 1);
    let mut holder = driver.task(run.task).expect("triager kept").clone();
    let prior = holder.connector_holdings()[0].clone();
    let finding = row(&driver, 1).clone();
    let first = due(&driver, 1);
    let mut header = driver.store.header();
    let mut rows = vec![];
    let mut entries = holder.connector_holdings().to_vec();
    for number in 2..=40 {
        header.messages += 1;
        let subject = format!("finding 1/{number}").into_bytes().into_boxed_slice();
        entries.push(tasks::ConnectorHolding { subject, entry: Some(header.messages), ..prior.clone() });
        rows.push(Record::Forge {
            row: Box::new(forge::Stored::Finding(forge::Finding { number, ..finding.clone() })),
        });
    }
    holder.agent_mut().expect("triager kept").connector_holdings = entries.into_boxed_slice();
    rows.push(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(Box::new(holder)))));
    rows.push(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(header))));
    driver.store.seed(rows.into_boxed_slice(), Box::new([]));
    driver.reopen(driver.restart_configuration());
    driver.settle();
    let before = driver.transactions.len();
    at(&mut driver, first);
    let mut pages = vec![];
    for transaction in &driver.transactions[before..] {
        let mut numbers = vec![];
        for write in transaction {
            if let Write::Save(Record::Forge { row }) = write
                && let forge::Stored::Finding(row) = row.as_ref()
            {
                numbers.push(row.number);
                assert_eq!(row.holding.as_ref().and_then(|held| held.due), Some(plus(first, PACE)));
            }
        }
        if numbers.is_empty() {
            continue;
        }
        let words = transaction
            .iter()
            .find_map(|write| match write {
                Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))))
                    if row.number == run.task =>
                {
                    row.inbox.iter().find(|word| !word.each && word.words.starts_with(SIGNAL))
                }
                _ => None,
            })
            .expect("the page's merged news is committed with it");
        let sub = findings_subscriber(&driver, run.task).expect("findings topic").number;
        assert_eq!(words.kind, tasks::MessageKind::News { subscription: sub, class: tasks::NewsClass::Wakes });
        pages.push((numbers, words.words.as_ref()));
    }
    assert_eq!(
        pages,
        [
            ((1..=32).collect::<Vec<_>>(), b"You hold 32 findings not heard yet: finding 1/1, and 31 more.".as_slice()),
            ((33..=40).collect::<Vec<_>>(), b"You hold 8 findings not heard yet: finding 1/33, and 7 more.".as_slice()),
        ]
    );
}
