//! Connector offers in the tasks world (jig/docs/design/domain/tasks/holdings.md, 2–5).
use jig_domain_contract::topics::HoldingNews;
use jig_domain_core::test_access::start_messages;
use jig_domain_tasks as tasks;
use jig_tasks_world::{LIMITS, PERSON_PARTY, Reply, World, task};
use skein_lib::{Duration, ReplyTo, Wall};

mod deferrals;
mod subjects;

type Receipt = (u16, u64, Box<[u8]>, u64, HoldingNews);
const HOLDER: u64 = 1;
const CONNECTOR: u16 = 3;
const OTHER_OWNER: u16 = 4;
const ATTEMPT: u64 = 2;
const SUBJECT: &[u8] = b"review";
const LINE: &[u8] = b"Read the report";
const FENCE: Wall = Wall::from_nanos(5_000_000_000);
const LATER_FENCE: Wall = Wall::from_nanos(6_000_000_000);

fn hold(holder: u64, connector: u16, subject: &[u8], generation: u64, line: &[u8]) -> tasks::Event {
    tasks::Event::Hold { connector, task: holder, subject: subject.into(), generation, line: line.into(), wakes: true }
}

fn assign(subject: &[u8], generation: u64) -> tasks::Event {
    hold(HOLDER, CONNECTOR, subject, generation, LINE)
}

fn settle(generation: u64) -> tasks::Event {
    tasks::Event::Settle { connector: CONNECTOR, task: HOLDER, subject: SUBJECT.into(), generation }
}

fn news(world: &World) -> Vec<Receipt> {
    world
        .staged_requests()
        .iter()
        .filter_map(|request| {
            if let tasks::Request::HoldingNews { connector, holder, subject, generation, news } = request {
                Some((*connector, *holder, subject.clone(), *generation, news.clone()))
            } else {
                None
            }
        })
        .collect()
}

fn heard(subject: &[u8], generation: u64, at: Wall) -> Receipt {
    (CONNECTOR, HOLDER, subject.into(), generation, HoldingNews::Heard { attempt: 2, at })
}

fn commit(world: &mut World) {
    world.durable();
    world.deliver();
}

fn agent(limits: &tasks::Limits, ended_by: tasks::EndedBy) -> World {
    agent_with(limits, ended_by, tasks::WakePolicy::DEFAULT.results)
}

fn agent_with(limits: &tasks::Limits, ended_by: tasks::EndedBy, results: tasks::ResultsWake) -> World {
    let mut world = World::new(7051, *limits);
    let mut agent = task(HOLDER, &[]);
    agent.flags.ended_by = ended_by;
    agent.flags.conversation = ended_by == tasks::EndedBy::Requester;
    agent.wake.news = tasks::WakeRule::Never;
    agent.wake.results = results;
    assert_eq!(world.make(PERSON_PARTY, vec![agent]), Reply::Made(vec![HOLDER]));
    world
}

fn page(world: &World, parts: tasks::Reasons) -> Box<[tasks::Word]> {
    start_messages(world.run_context(HOLDER).inbox, world.env.limits.run_inbox, parts)
}

fn numbers(page: &[tasks::Word]) -> Vec<u64> {
    page.iter().map(|word| word.number).collect()
}

fn stage_turn(world: &mut World, number: u32, at: Wall, outstanding: &[u64], refused: &[u64]) {
    world.env.wall = at;
    let last = outstanding.last().copied();
    let reply_to = world.to();
    world.stage(tasks::Event::Turn {
        reply_to,
        task: HOLDER,
        attempt: ATTEMPT,
        turn: number,
        read: last,
        offered: last,
        refused: refused.into(),
        outstanding: outstanding.into(),
        holding_offers: Box::new([]),
        cumulative: 0,
    });
    assert!(
        world
            .staged_requests()
            .iter()
            .any(|request| matches!(request, tasks::Request::TurnAcknowledged { accepted: tasks::Accepted::New, .. }))
    );
}

fn stage_end(world: &mut World, end: tasks::End) {
    let reply_to = world.to();
    let attempt = world.runs[&HOLDER];
    world.stage(tasks::Event::Activation {
        reads_project: false,
        reply_to,
        task: HOLDER,
        attempt,
        end,
        saved: None,
        cause: tasks::Cause::Unpriced,
        stopped: tasks::RunStop::empty(),
    });
}

fn finished() -> tasks::End {
    tasks::End::Finished {
        result: tasks::TaskResult::Report { raised: Box::new([]), words: b"done".as_slice().into() },
        cancel_delegates: false,
    }
}

#[test]
fn a_holding_past_the_start_page_is_heard_only_after_relay_and_fence() {
    const ROOM: u32 = 2;
    const SUBJECTS: [&[u8]; 3] = [b"first", b"second", b"last"];
    let mut world = agent(&tasks::Limits { run_inbox: ROOM, ..LIMITS }, tasks::EndedBy::Requester);
    world.claim(HOLDER, 1);
    world.terminal(HOLDER, tasks::End::Parked);
    let activations = world.activations(HOLDER);
    world.stage_holdings(HOLDER, SUBJECTS.map(|subject| assign(subject, 1)));
    assert!(world.staged_requests().iter().any(|request| matches!(request,
        tasks::Request::HoldingEntriesDue { entries, .. } if entries.len() == SUBJECTS.len())));
    commit(&mut world);
    assert_eq!(world.activations(HOLDER), activations + 1);
    assert!(world.record(HOLDER).inbox.is_empty());
    let entries: Vec<_> =
        world.record(HOLDER).connector_holdings().iter().map(|h| h.entry.expect("numbered together")).collect();
    let start = page(&world, tasks::Reasons::EMPTY);
    assert_eq!(numbers(&start), entries[..ROOM as usize]);
    world.claim(HOLDER, ATTEMPT);

    stage_turn(&mut world, 1, FENCE, &numbers(&start), &[]);
    assert_eq!(news(&world), [heard(SUBJECTS[0], 1, FENCE), heard(SUBJECTS[1], 1, FENCE)]);
    commit(&mut world);
    assert_eq!(world.record(HOLDER).connector_holdings()[2].state.heard, None);
    let relay = world.next_waiting(HOLDER, Some(entries[1])).expect("refill from waiting offers");
    assert_eq!(relay.number, entries[2]);
    assert_eq!(world.record(HOLDER).connector_holdings()[2].entry, Some(relay.number));
    assert_eq!(world.record(HOLDER).connector_holdings()[2].state.heard, None, "relay itself is not a fence");
    stage_turn(&mut world, 2, LATER_FENCE, &[relay.number], &[]);
    assert_eq!(news(&world), [heard(SUBJECTS[2], 1, LATER_FENCE)]);
    commit(&mut world);
    let last = &world.record(HOLDER).connector_holdings()[2];
    assert_eq!(last.state.heard, Some(tasks::Heard { attempt: 2, at: LATER_FENCE }));
    assert_eq!(last.state.mark, Some(LATER_FENCE));
    assert_eq!(last.entry, None);
    assert!(world.next_waiting(HOLDER, None).is_none());
}

#[test]
fn a_fence_does_not_take_a_holding_below_it_but_outside_the_offer() {
    let mut world = agent(&tasks::Limits { run_inbox: 1, ..LIMITS }, tasks::EndedBy::Requester);
    world.send(assign(SUBJECT, 1));
    let offer = &page(&world, tasks::Reasons::EMPTY)[0];
    // The parent can carry a newer priority entry while skipping an older holding.
    let reminder = tasks::Word {
        number: offer.number + 1,
        kind: tasks::MessageKind::QuestionReminder { question: 1 },
        ..offer.clone()
    };
    let start = start_messages(Box::new([offer.clone(), reminder.clone()]), 1, tasks::Reasons::EMPTY);
    assert_eq!(numbers(&start), [reminder.number]);
    world.claim(HOLDER, ATTEMPT);
    stage_turn(&mut world, 1, FENCE, &numbers(&start), &[]);
    assert_eq!(news(&world), []);
    commit(&mut world);
    let holding = &world.record(HOLDER).connector_holdings()[0];
    assert_eq!((holding.entry, holding.state.heard), (Some(offer.number), None));
}

#[test]
fn a_replaced_offer_and_stale_generation_credit_nothing() {
    let mut world = agent(&tasks::Limits { run_inbox: 1, ..LIMITS }, tasks::EndedBy::Requester);
    world.send(assign(SUBJECT, 1));
    let start = page(&world, tasks::Reasons::EMPTY);
    let [old] = start.as_ref() else { panic!("one start offer") };
    world.claim(HOLDER, ATTEMPT);
    world.send(assign(SUBJECT, 2));
    let current = world.record(HOLDER).connector_holdings()[0].clone();
    let number = current.entry.expect("new generation numbered");
    assert!(number > old.number);
    for event in [settle(1), assign(SUBJECT, 1)] {
        world.stage(event);
        assert!(world.staged_requests().is_empty(), "stale generation has no effects");
        commit(&mut world);
        assert_eq!(world.record(HOLDER).connector_holdings(), std::slice::from_ref(&current));
    }

    // The full page kept N, so M wasn't offered when the fence took N.
    stage_turn(&mut world, 1, FENCE, &[old.number], &[]);
    assert_eq!(news(&world), []);
    commit(&mut world);
    assert_eq!(world.record(HOLDER).connector_holdings(), &[current]);
    let relay = world.next_waiting(HOLDER, Some(old.number)).expect("fresh generation awaits relay");
    assert_eq!(relay.number, number);
    stage_turn(&mut world, 2, LATER_FENCE, &[number], &[]);
    assert_eq!(news(&world), [heard(SUBJECT, 2, LATER_FENCE)]);
    commit(&mut world);
}

#[test]
fn settling_an_offered_holding_leaves_its_slot_until_the_fence() {
    let mut world = agent(&tasks::Limits { run_inbox: 1, ..LIMITS }, tasks::EndedBy::Requester);
    world.send(assign(SUBJECT, 1));
    let outstanding = numbers(&page(&world, tasks::Reasons::EMPTY));
    assert_eq!(outstanding.len(), 1);
    world.claim(HOLDER, ATTEMPT);
    world.send(settle(1));
    assert_eq!(world.record(HOLDER).connector_holdings(), []);
    stage_turn(&mut world, 1, FENCE, &outstanding, &[]);
    assert_eq!(news(&world), []);
    commit(&mut world);
    assert_eq!(world.record(HOLDER).connector_holdings(), []);
    assert!(world.next_waiting(HOLDER, None).is_none());
}

#[test]
fn a_refused_offer_stays_unheard_and_is_offered_again() {
    const OTHER: &[u8] = b"proofread";
    let mut world = agent(&LIMITS, tasks::EndedBy::Requester);
    world.send(assign(SUBJECT, 1));
    world.send(assign(OTHER, 1));
    let outstanding = numbers(&page(&world, tasks::Reasons::EMPTY));
    let [refused, _] = outstanding.as_slice() else { panic!("two offers") };
    world.claim(HOLDER, ATTEMPT);
    stage_turn(&mut world, 1, FENCE, &outstanding, &[*refused]);
    assert_eq!(news(&world), [heard(OTHER, 1, FENCE)]);
    commit(&mut world);
    assert!(world.next_waiting(HOLDER, None).is_none(), "refused for this attempt");
    assert!(world.record(HOLDER).connector_holdings()[0].state.heard.is_none());
    world.terminal(HOLDER, tasks::End::Parked);
    let next = page(&world, tasks::Reasons::EMPTY);
    assert_eq!(next.len(), 2, "the next start carries the refused offer and the park reminder");
    assert!(next.iter().any(|word| word.kind == tasks::MessageKind::Holding && word.number == *refused));
    assert!(next.iter().any(|word| {
        word.kind == tasks::MessageKind::HoldingReminder
            && word.words.as_ref() == b"You heard proofread and left it: settle it or defer it."
    }));
}

fn refused(world: &mut World, holder: u64, subject: &[u8], line: &[u8]) {
    world.stage(hold(holder, CONNECTOR, subject, 1, line));
    assert_eq!(news(world), [(CONNECTOR, holder, subject.into(), 1, HoldingNews::Refused)]);
    assert!(!world.staged_requests().iter().any(|request| matches!(request, tasks::Request::HoldingEntriesDue { .. })));
    commit(world);
}

#[test]
fn a_connector_holding_has_its_own_count_and_word_bounds() {
    const SUBJECT_MAX: [u8; 64] = [b's'; 64];
    const LINE_MAX: [u8; 256] = [b'l'; 256];
    let mut world = agent(&tasks::Limits { inbox_messages: 2, run_inbox: 2, ..LIMITS }, tasks::EndedBy::Requester);
    for (subject, line) in [
        (b"".as_slice(), LINE),
        (&[b's'; 65], LINE),
        (SUBJECT, b""),
        (SUBJECT, &[b'l'; 257]),
        (SUBJECT, b"one\ntwo"),
        (SUBJECT, b"one\rtwo"),
        (SUBJECT, b"invalid \xff"),
    ] {
        refused(&mut world, HOLDER, subject, line);
        assert_eq!(world.record(HOLDER).connector_holdings(), []);
    }
    world.send(hold(HOLDER, CONNECTOR, b"s", 1, b"l"));
    world.send(hold(HOLDER, CONNECTOR, &SUBJECT_MAX, 1, &LINE_MAX));
    let at_cap = world.record(HOLDER).connector_holdings().to_vec();
    assert_eq!(at_cap.len(), 2);
    refused(&mut world, HOLDER, SUBJECT, LINE);
    assert_eq!(world.record(HOLDER).connector_holdings(), at_cap);
    world.send(hold(HOLDER, CONNECTOR, b"s", 2, b"reopened"));
    let kept = &world.record(HOLDER).connector_holdings();
    assert_eq!(kept[0], at_cap[1]);
    assert_eq!((kept[1].subject.as_ref(), kept[1].generation), (b"s".as_slice(), 2));
}

#[test]
fn a_holding_to_an_ended_or_non_agent_holder_is_refused() {
    const PROCEDURE: u64 = 2;
    let mut world = agent(&LIMITS, tasks::EndedBy::Result);
    world.claim(HOLDER, ATTEMPT);
    world.terminal(HOLDER, finished());
    world.settle(HOLDER);
    assert!(world.results.contains_key(&HOLDER));
    refused(&mut world, HOLDER, SUBJECT, LINE);
    let mut procedure = task(PROCEDURE, &[]);
    procedure.executor = tasks::Executor::Procedure { connector: CONNECTOR, code: 1 };
    assert_eq!(world.make(PERSON_PARTY, vec![procedure]), Reply::Made(vec![PROCEDURE]));
    refused(&mut world, PROCEDURE, SUBJECT, LINE);
    assert_eq!(world.record(PROCEDURE).connector_holdings(), []);
}

#[test]
fn repeating_a_kept_generation_has_no_effect_even_with_a_different_line() {
    let mut world = agent(&LIMITS, tasks::EndedBy::Requester);
    world.send(assign(SUBJECT, 1));
    let start = page(&world, tasks::Reasons::EMPTY);
    world.claim(HOLDER, ATTEMPT);
    stage_turn(&mut world, 1, FENCE, &numbers(&start), &[]);
    commit(&mut world);
    world.terminal(HOLDER, tasks::End::Parked);
    let current = world.record(HOLDER).connector_holdings().to_vec();
    let activations = world.activations(HOLDER);
    world.stage(hold(HOLDER, CONNECTOR, SUBJECT, 1, b"new words"));
    assert_eq!(world.staged_requests().len(), 0, "{:?}", world.staged_requests());
    commit(&mut world);
    assert_eq!(world.activations(HOLDER), activations);
    assert_eq!(world.record(HOLDER).connector_holdings(), current);
}

#[test]
fn a_holder_ends_each_connector_holding_in_its_end_decision() {
    let mut world = agent(&LIMITS, tasks::EndedBy::Result);
    world.send(assign(SUBJECT, 7));
    world.send(hold(HOLDER, OTHER_OWNER, SUBJECT, 5, LINE));
    world.claim(HOLDER, ATTEMPT);
    world.terminal(HOLDER, finished());
    world.settle_effects(HOLDER);
    assert!(world.closing.remove(&HOLDER));
    world.observe(jig_tasks_world::referee::Seen::Settled { task: HOLDER });
    world.stage(tasks::Event::Settled { task: HOLDER });
    assert_eq!(
        news(&world),
        [
            (CONNECTOR, HOLDER, SUBJECT.into(), 7, HoldingNews::Ended),
            (OTHER_OWNER, HOLDER, SUBJECT.into(), 5, HoldingNews::Ended),
        ]
    );
    assert!(
        world.staged_requests().iter().any(|request| matches!(request, tasks::Request::Ended { task: HOLDER, .. }))
    );
    commit(&mut world);
    let Some(tasks::Stored::Ended(row)) = world.records.get(&tasks::Key::Ended(HOLDER)) else { panic!("ended holder") };
    assert_eq!(row.connector_holdings(), []);
}

#[test]
fn a_holding_wakes_without_a_try_and_is_offered_without_the_news_part() {
    let mut world = agent(&tasks::Limits { inbox_messages: 1, run_inbox: 1, ..LIMITS }, tasks::EndedBy::Requester);
    world.claim(HOLDER, 1);
    world.terminal(HOLDER, tasks::End::Parked);
    assert_eq!(world.record(HOLDER).phase, tasks::Phase::Active(tasks::Active::Idle));
    let tries = world.record(HOLDER).tries();
    let activations = world.activations(HOLDER);
    world.send(assign(SUBJECT, 1));
    assert_eq!(world.activations(HOLDER), activations + 1);
    assert_eq!(world.record(HOLDER).tries(), tries);
    assert!(world.contexts[&HOLDER].reasons.meets(tasks::Reasons::NEWS));
    let start = page(&world, tasks::Reasons::EMPTY);
    let [offer] = start.as_ref() else { panic!("always offered") };
    assert_eq!(offer.kind, tasks::MessageKind::Holding);
    assert_eq!(offer.from, tasks::Party::Task(HOLDER));
    assert_eq!(offer.words.as_ref(), b"You hold review: Read the report");
    assert!(world.record(HOLDER).inbox.is_empty());
    let reply_to = world.to();
    let call = reply_to.into_token();
    let reply_to = skein_lib::ReplyTo::new(call);
    world.send(tasks::Event::Message {
        project: 1,
        reply_to,
        operation: tasks::Message {
            task: HOLDER,
            word: tasks::Word {
                forced: false,
                number: offer.number + 1,
                from: PERSON_PARTY,
                kind: tasks::MessageKind::Words,
                words: b"a real inbox entry".as_slice().into(),
                at: world.env.wall,
                hits: 1,
                eligible: false,
                each: false,
                passed: None,
            },
        },
    });
    assert_eq!(world.replies[&call.raw()], Reply::Done);
    assert_eq!(world.record(HOLDER).inbox.len(), 1);
    assert_eq!(numbers(&page(&world, tasks::Reasons::ALL)), [offer.number], "oldest eligible entry takes the slot");
}

#[test]
fn a_heard_connector_holding_counts_as_something_to_await() {
    let mut world = agent(&LIMITS, tasks::EndedBy::Result);
    world.send(assign(SUBJECT, 1));
    let start = page(&world, tasks::Reasons::EMPTY);
    world.claim(HOLDER, ATTEMPT);
    stage_turn(&mut world, 1, FENCE, &numbers(&start), &[]);
    commit(&mut world);
    stage_end(&mut world, tasks::End::Parked);
    assert!(!world.staged_requests().iter().any(|request| matches!(request, tasks::Request::NothingAwaitedDue { .. })));
    commit(&mut world);
    assert_eq!(world.record(HOLDER).phase, tasks::Phase::Active(tasks::Active::Due));
}

#[test]
fn a_quiet_holding_does_not_activate_when_assigned_repeated_or_restored() {
    let mut world = agent(&LIMITS, tasks::EndedBy::Requester);
    world.claim(HOLDER, 1);
    world.terminal(HOLDER, tasks::End::Parked);
    let idle = tasks::Phase::Active(tasks::Active::Idle);
    assert_eq!(world.record(HOLDER).phase, idle);
    let activations = world.activations(HOLDER);
    world.send(tasks::Event::Hold {
        connector: CONNECTOR,
        task: HOLDER,
        subject: SUBJECT.into(),
        generation: 1,
        line: LINE.into(),
        wakes: false,
    });
    let offer = |world: &World| {
        let page = page(world, tasks::Reasons::EMPTY);
        let [entry] = page.as_ref() else { panic!("quiet holdings are still offered") };
        assert_eq!(entry.kind, tasks::MessageKind::Holding);
        assert_eq!(entry.words.as_ref(), b"You hold review: Read the report");
        entry.number
    };
    let number = offer(&world);
    assert_eq!(world.activations(HOLDER), activations);
    assert_eq!(world.record(HOLDER).phase, idle);
    world.send(assign(SUBJECT, 1)); // This repeat says wakes: true.
    assert_eq!(world.record(HOLDER).phase, idle);
    assert!(!world.record(HOLDER).connector_holdings()[0].wakes);
    assert_eq!(offer(&world), number);

    world.restart();
    assert_eq!(world.record(HOLDER).phase, idle);
    assert_eq!(world.activations(HOLDER), activations);
    assert!(!world.record(HOLDER).connector_holdings()[0].wakes);
    assert_eq!(offer(&world), number);
}
