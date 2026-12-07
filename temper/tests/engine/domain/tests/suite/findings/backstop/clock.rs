//! The findings alarm through the real engine and its durable store.
use super::*;
use skein_lib::Wall;

const CHANNEL: Token = Token::new(7);
const LATER: Token = Token::new(8);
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
fn finding_due_instants_are_independent() {
    let (mut driver, run) = driver();
    disconnect(&mut driver, &run);
    settings(&mut driver, None, Some(s::AreaOwner::Task(run.task)));
    file_at(&mut driver, None, 1);
    let start = driver.env.wall;
    at(&mut driver, plus(start, Duration::from_secs(600)));
    driver.delivered.clear();
    driver.sign_in();
    driver.settle();
    file_at(&mut driver, None, 2);
    let (first, second) = (due(&driver, 1), due(&driver, 2));
    assert_eq!(first, plus(start, PACE));
    assert_eq!(second, plus(driver.env.wall, PACE));
    at(&mut driver, Wall::from_nanos(first.as_nanos() - 1));
    assert_eq!(signals(&driver, run.task), [] as [&tasks::Word; 0]);
    at(&mut driver, first);
    assert_eq!(due(&driver, 1), plus(first, PACE));
    assert_eq!(due(&driver, 2), second);
    let pending = signals(&driver, run.task);
    let [word] = pending.as_slice() else { panic!("one signal at the first due: {pending:?}") };
    assert_eq!((word.at, word.words.as_ref()), (first, ONE));
    at(&mut driver, second);
    let pending = signals(&driver, run.task);
    let [word] = pending.as_slice() else { panic!("merged signal at the second due: {pending:?}") };
    assert_eq!(word.words.as_ref(), b"You hold 1 finding not heard yet: finding 1/2.");
    assert_eq!(due(&driver, 2), plus(second, PACE));
}

#[test]
fn a_blocked_finding_retries_at_its_due_after_backlog_frees_a_holding() {
    let mut limits = limits();
    limits.tasks.inbox_messages = 4;
    limits.tasks.run_inbox = 1;
    let (mut driver, run) = driver_with_limits(&limits);
    disconnect(&mut driver, &run);
    settings(&mut driver, None, Some(s::AreaOwner::Task(run.task)));
    for number in 1..=4 {
        file_at(&mut driver, None, number);
        holdings::delivered(&driver, number, run.task, 1);
    }
    let waiting = 5;
    file_at(&mut driver, None, waiting);
    let blocked = holding(&driver, waiting).clone();
    assert_eq!(
        (blocked.holder, blocked.generation, &blocked.state),
        (Some(run.task), 1, &forge::HoldingState::Blocked)
    );
    let first = due(&driver, waiting);

    at(&mut driver, first);
    let second = plus(first, PACE);
    assert_eq!(holding(&driver, waiting), &forge::FindingHolding { due: Some(second), ..blocked.clone() });
    assert_eq!(driver.task(run.task).unwrap().connector_holdings().len(), 4);

    driver.delivered.clear();
    driver.sign_in();
    driver.settle();
    assert_eq!(
        application(
            &mut driver,
            Application::TriageFinding(forge::TriageFinding { project: 1, number: 1, act: forge::Triage::Backlog })
        ),
        ApplicationAnswer::TriageFinding(forge::TriageFindingAnswer::Triaged)
    );
    holdings::settled(&driver, 1, 1);
    let live = driver.task(run.task).unwrap().connector_holdings();
    assert_eq!(live.len(), 3);
    assert!(live.iter().all(|held| held.subject.as_ref() != b"finding 1/1"));

    at(&mut driver, Wall::from_nanos(second.as_nanos() - 1));
    assert_eq!(holding(&driver, waiting).state, forge::HoldingState::Blocked);
    at(&mut driver, second);
    assert_eq!(
        holding(&driver, waiting),
        &forge::FindingHolding { state: forge::HoldingState::Delivered, due: Some(plus(second, PACE)), ..blocked }
    );
    let kept = driver.task(run.task).unwrap().connector_holdings();
    assert_eq!(kept.len(), 4);
    assert!(
        kept.iter().any(|held| held.subject.as_ref() == b"finding 1/5" && held.generation == 1 && held.entry.is_some())
    );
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
fn identical_waiting_news_is_unchanged() {
    let (mut driver, run) = driver();
    disconnect(&mut driver, &run);
    settings(&mut driver, None, Some(s::AreaOwner::Task(run.task)));
    file_at(&mut driver, None, 1);
    file_at(&mut driver, None, 2);
    let first = due(&driver, 1);
    at(&mut driver, first);
    let subscription = findings_subscriber(&driver, run.task).expect("findings topic").number;
    let pending = signals(&driver, run.task);
    let [word] = pending.as_slice() else { panic!("one signal per holder: {pending:?}") };
    assert_eq!(word.kind, tasks::MessageKind::News { subscription, class: tasks::NewsClass::Wakes });
    assert_eq!(word.words.as_ref(), b"You hold 2 findings not heard yet: finding 1/1, finding 1/2.");
    assert_eq!((word.at, word.hits), (first, 1));
    let word = (*word).clone();
    let before = driver.task(run.task).expect("live triager").clone();
    driver.delivered.clear();
    let next = due(&driver, 1);
    at(&mut driver, next);
    assert_eq!(signals(&driver, run.task), [&word]);
    assert_eq!(driver.task(run.task), Some(&before), "same wake and same inbox");
    assert!(!driver.delivered.iter().any(|out| matches!(out, Delivery::Assigned { .. })));
    assert_eq!(due(&driver, 1), plus(next, PACE));
}

#[test]
fn the_backstop_raises_then_a_later_fence_hears_it() {
    let mut limits = limits();
    limits.waits.host = Duration::from_secs(8 * 60 * 60);
    limits.forge.waits = limits.waits;
    let (mut driver, run) = driver_with_limits(&limits);
    disconnect(&mut driver, &run);
    settings(&mut driver, None, Some(s::AreaOwner::Task(run.task)));
    file_at(&mut driver, None, 1);
    let start = holding(&driver, 1).since;
    for number in 1..12 {
        at(&mut driver, plus(start, Duration::from_secs(30 * 60 * number)));
    }
    let end = plus(start, Duration::from_secs(6 * 60 * 60));
    at(&mut driver, Wall::from_nanos(end.as_nanos() - 1));
    assert!(!holding(&driver, 1).raised);
    assert_eq!(due(&driver, 1), end);
    at(&mut driver, end);
    let raised = holding(&driver, 1).clone();
    assert_eq!((raised.raised, raised.due, &raised.state), (true, None, &forge::HoldingState::Delivered));
    let old_news = signals(&driver, run.task)[0].clone();
    at(&mut driver, plus(end, PACE));
    assert_eq!(holding(&driver, 1), &raised);
    assert_eq!(signals(&driver, run.task), [&old_news]);
    assert!(old_news.at < end, "nothing was signalled at the raise");

    driver.hello(LATER);
    driver.settle();
    let next = driver.last_assignment();
    assert_eq!(next.task, run.task);
    assert!(next.attempt > run.attempt);
    let text = holdings_section(&next);
    assert_eq!(text, b"What you hold, oldest first:\nfinding 1/1: qa, high, no area: Broken test\n");
    driver.send(protocol::turn(
        LATER,
        next.task,
        next.attempt,
        1,
        0,
        next.messages.last().map(|word| word.number),
        b"Heard it",
    ));
    driver.settle();
    assert!(matches!(holding(&driver, 1).state, forge::HoldingState::Heard { .. }));
    assert!(!holding(&driver, 1).raised);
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
fn backstop_signals_take_no_subscription_room_the_holder_lacks() {
    let (mut driver, run) = four_person_fixture(true);
    watch_four_person_tasks(&mut driver, &run);
    let kind = tasks::SubscriptionKind::Timer { at: Wall::from_nanos(u64::MAX), period: None };
    tool_call(&mut driver, &run, 206, engine::Tool::Subscribe { kind });
    assert!(matches!(driver.answered(206), Some(engine::CallAnswer::Subscribed { .. })));
    settings(&mut driver, None, Some(s::AreaOwner::Task(run.task)));
    disconnect(&mut driver, &run);
    file_at(&mut driver, None, 1);
    let first = due(&driver, 1);
    at(&mut driver, first);
    assert_eq!(due(&driver, 1), plus(first, PACE));
    assert_eq!(holding(&driver, 1).state, forge::HoldingState::Delivered);
    assert_eq!(news(&driver, run.task), [] as [&tasks::Word; 0]);
    assert!(findings_subscriber(&driver, run.task).is_none());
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

#[test]
fn one_restored_backstop_pages_findings_and_documents_together() {
    let mut limits = limits();
    limits.forge.tasks = 40;
    limits.forge.findings_per_project = 40;
    limits.tasks.inbox_messages = 40;
    let (mut driver, run) = configured_driver(&limits, configuration(), 0, 1);
    super::super::home::adopt(&mut driver, super::super::home::TESTS);
    disconnect(&mut driver, &run);
    settings(&mut driver, None, Some(s::AreaOwner::Task(run.task)));
    file_at(&mut driver, None, 1);
    let first = due(&driver, 1);
    let finding = row(&driver, 1).clone();
    let mut rows = vec![];
    for number in 2..=20 {
        rows.push(Record::Forge {
            row: Box::new(forge::Stored::Finding(forge::Finding { number, ..finding.clone() })),
        });
    }
    // Twelve copies are earlier than the findings; eight are later. A
    // separate alarm for copies could not keep these two mixed pages.
    for number in 0..20 {
        let work = 100 + number;
        let mut holding = forge::FindingHolding::started(1, work, driver.env.wall);
        // Fixture document owners are not live agents: retry the refused
        // offer rather than manufacturing a subscription for a dead worker.
        holding.state = forge::HoldingState::Blocked;
        holding.due = Some(if number < 12 { Wall::from_nanos(first.as_nanos() - 1) } else { first });
        rows.push(Record::Forge {
            row: Box::new(forge::Stored::Documents(forge::Documents {
                work,
                repository: skein_forge::api::Repository { forge: 1, repository: 2 },
                reference: format!("refs/temper/test/{work}/d{work}").into_bytes().into_boxed_slice(),
                head: None,
                saved: None,
                source: None,
                unsaved_holding: Some(forge::CopyHolding {
                    holding,
                    line: b"Documents were not saved".as_slice().into(),
                }),
                ending: None,
            })),
        });
    }
    driver.store.seed(rows.into_boxed_slice(), Box::new([]));
    driver.reopen(driver.restart_configuration());
    driver.settle();
    let before = driver.transactions.len();
    at(&mut driver, first);
    let mut pages = vec![];
    for writes in &driver.transactions[before..] {
        let mut findings = Vec::new();
        let mut documents = Vec::new();
        for write in writes {
            if let Write::Save(Record::Forge { row }) = write {
                match row.as_ref() {
                    forge::Stored::Finding(row) => findings.push(row.number),
                    forge::Stored::Documents(row) => documents.push(row.work),
                    _ => {}
                }
            }
        }
        if !(findings.is_empty() && documents.is_empty()) {
            pages.push((findings, documents));
        }
    }
    assert_eq!(pages, [((1..=20).collect(), (100..112).collect()), (vec![], (112..120).collect())]);
}
