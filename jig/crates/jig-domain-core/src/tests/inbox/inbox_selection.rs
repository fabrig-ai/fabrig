//! Inbox selection contexts preserve the source's membership and original rows.
use crate::engine::store as engine_store;
use crate::engine::{Peer, Request};
use crate::tests::*;
use tasks::{Newest, Update, UpdateObject};

fn fixture() -> (Core, Limits) {
    let (mut core, mut limits) = watch_core();
    let template = core.tasks.task(1).unwrap().clone();
    limits.tasks.tasks = 16;
    limits.tasks.project_tasks = 16;
    limits.tasks.tree_tasks = 16;
    limits.tasks.depth = 4;
    limits.tasks.inbox_messages = 16;
    limits.people.inbox_tasks = 32;
    limits.people.requests = 4;
    limits.people.inbox_entries = 16;
    limits.documents.rows = 16;
    let mut funding = List::with_capacity(core.tasks.funding_records().len());
    for (_, ledger) in core.tasks.funding_records() {
        funding.push(*ledger).expect("fixture funding");
    }
    core.tasks = fixtures::fresh_tasks(&core, &limits);
    for ledger in &funding {
        send_task(&mut core, &limits, tasks::Event::Restore { record: tasks::Stored::Ledger(*ledger) });
    }
    for (number, requester) in [
        (1, tasks::Party::Person(1)),
        (2, tasks::Party::Task(1)),
        (3, tasks::Party::Task(2)),
        (4, tasks::Party::Deployment { project: 1 }),
        (5, tasks::Party::Task(99)),
        (99, tasks::Party::Person(2)),
    ] {
        let mut row = template.clone();
        row.number = number;
        row.requester = requester;
        send_task(&mut core, &limits, tasks::Event::Restore { record: tasks::Stored::Live(Box::new(row)) });
        assert!(core.tasks.task(number).is_some());
    }
    send_task(&mut core, &limits, tasks::Event::Check);
    send_task(&mut core, &limits, tasks::Event::Restored);
    let identity = core.people.identity(1).unwrap().clone();
    core.people =
        people::Domain::new(&limits.people, Box::new([]), core.settings.configured().deployment_provider, Box::new([]));
    core.people.start_restore(Wall::EPOCH);
    let mut out = Queue::uncapped();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people };
    for record in [
        people::Stored::Person { number: 1, identity },
        people::Stored::Roles {
            project: 1,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
        },
        people::Stored::SignIn { number: 10, person: 1, expires: Wall::from_nanos(Duration::from_secs(60).as_nanos()) },
    ] {
        people::step(&mut core.people, &env, people::Event::Restore { record }, &mut out);
        while out.pop().is_some() {}
    }
    finish_people(&mut core.people, &env);
    assert!(core.people.identity(1).is_some());
    assert_eq!(core.people.person(10, Time::ZERO, Wall::EPOCH), Some(1));
    (core, limits)
}

fn waiting(core: &mut Core, limits: &Limits, task: u64, kinds: &[people::EntryKind]) {
    let mut entries = List::with_capacity(u32::try_from(kinds.len()).unwrap());
    for (index, kind) in kinds.iter().enumerate() {
        entries
            .push(people::Entry {
                task,
                project: 1,
                whom: people::Whom::Person(1),
                kind: *kind,
                at: Wall::from_nanos(u64::try_from(index).unwrap().checked_add(10).unwrap()),
            })
            .unwrap();
    }
    let mut out = Queue::uncapped();
    people::step(
        &mut core.people,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people },
        people::Event::Waiting {
            first_questions: 0,
            source: people::NeedSource::Task(task),
            entries: entries.into_boxed(),
        },
        &mut out,
    );
}

fn inbox(core: &Core, limits: &Limits, rows: u32) -> Inbox {
    let Document::Inbox(value) = make(
        core,
        limits,
        1,
        &Subject::Inbox { party: 1, project: None, parts: List::with_capacity(0) },
        &Window { rows, after: None },
        Wall::EPOCH,
    )
    .unwrap() else {
        panic!("whole inbox document")
    };
    value
}

fn save_inbox_source(core: &mut Core, limits: &Limits, record: tasks::Stored) {
    let mut child = Queue::uncapped();
    child.push(tasks::Request::Save { record });
    drop(crate::routing::task::tag_task_outputs(
        core,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits },
        child,
    ));
}

fn amendment_proposal(task: u64, number: u64) -> tasks::PersonProposal {
    tasks::PersonProposal {
        number,
        proposer: 1,
        project: 1,
        action: tasks::PersonAction::Amend {
            task,
            revision: 0,
            amendment: Box::new(fixtures::unchanged(b"review the task")),
        },
        reason: Box::from(b"please approve".as_slice()),
        state: tasks::PersonProposalState::Pending { since: Wall::from_nanos(10) },
    }
}

fn assert_source_needs(core: &mut Core, limits: &Limits, expected: &[InboxObject]) {
    let mut whole_limits = *limits;
    whole_limits.documents.rows = 16;
    let whole = inbox(core, &whole_limits, 16);
    let count = u32::try_from(expected.len()).unwrap();
    let mut objects = List::with_capacity(count);
    for entry in &whole.needs {
        objects.push(entry.object).unwrap();
    }
    assert_eq!(objects.as_slice(), expected);
    assert_eq!(whole.cached_needs, count);
    let Document::Frame(me) = make(core, limits, 1, &Subject::Frame { party: 1 }, &window(), Wall::EPOCH).unwrap()
    else {
        panic!("me counts")
    };
    assert_eq!(me.needs, count);
    assert_eq!(core.people.cached_waiting(&limits.people, 1).unwrap().len(), expected.len());
    let mut after = None;
    for (index, object) in expected.iter().enumerate() {
        let Document::Inbox(page) = make(
            core,
            limits,
            1,
            &Subject::Inbox { party: 1, project: None, parts: List::with_capacity(0) },
            &Window { rows: 1, after },
            Wall::EPOCH,
        )
        .unwrap() else {
            panic!("one need per page")
        };
        assert_eq!(page.needs.len(), 1);
        let entry = page.needs.get(0).unwrap();
        assert_eq!(entry.object, *object);
        assert_eq!(entry.project, Some(1));
        let TaskLink::Live(chip) = &entry.task else { panic!("live task link") };
        assert_eq!(chip.number, 1);
        assert!(page.updates.is_empty());
        assert_eq!(page.next, (index.checked_add(1).unwrap() < expected.len()).then_some(entry.cursor));
        after = page.next;
    }
    // The read API pages the same live census, without falling back to stored rows.
    let mut from = None;
    let mut found = List::with_capacity(count);
    for _ in 0..=expected.len() {
        core.reclaim();
        let Peer::Party(crate::engine::party::Out::Read { answer: crate::reads::Answer::Page(page), .. }) = read_start(
            core,
            limits,
            10,
            crate::reads::Read::Inbox {
                group: crate::reads::Group::Needs,
                filter: crate::reads::Filter { project: Some(1), goal: None },
                from,
            },
        ) else {
            panic!("needs are live pages")
        };
        for row in &page.rows {
            let crate::reads::PageRow::Inbox(entry) = row else { panic!("need row") };
            found.push(entry.object).unwrap();
        }
        from = page.next;
        if from.is_none() {
            break;
        }
    }
    assert_eq!(found.as_slice(), expected);
    assert_eq!(from, None);
}

#[test]
fn both_save_orders_keep_a_task_need_and_its_party_amendment_until_withdrawn() {
    for proposal_first in [false, true] {
        let (mut core, mut limits) = fixture();
        limits.documents.rows = 1;
        let mut task = core.tasks.task(1).unwrap().clone();
        task.phase =
            tasks::Phase::Held { was: tasks::Was::Active(tasks::Active::Due), why: tasks::Hold::Budget, source: None };
        task.revisions.hold = 1;
        task.escalation = tasks::Escalation::Waiting {
            revision: 1,
            holder: tasks::EscalationHolder::Person(1),
            entry: 1,
            since: Wall::EPOCH,
            holding: None,
        };
        let mut proposal = amendment_proposal(task.number, 7);
        let task_row = tasks::Stored::Live(Box::new(task));
        let proposal_row = tasks::Stored::PersonProposal(Box::new(proposal.clone()));
        let rows = if proposal_first { [proposal_row, task_row] } else { [task_row, proposal_row] };
        for row in rows {
            save_inbox_source(&mut core, &limits, row);
        }
        let escalation = InboxObject::Escalation { revision: 1 };
        assert_source_needs(
            &mut core,
            &limits,
            &[escalation, InboxObject::Proposal { proposer: Proposer::Party(1), number: 7 }],
        );
        proposal.state = tasks::PersonProposalState::Withdrawn { at: Wall::from_nanos(20) };
        save_inbox_source(&mut core, &limits, tasks::Stored::DecidedProposal(Box::new(proposal)));
        assert_source_needs(&mut core, &limits, &[escalation]);
    }
}

#[test]
fn task_and_party_proposals_of_the_same_number_keep_distinct_needs() {
    let (mut core, mut limits) = fixture();
    limits.documents.rows = 1;
    let mut task = core.tasks.task(1).unwrap().clone();
    task.proposal = Some(Box::new(tasks::Proposal {
        number: 7,
        proposer: task.number,
        project: 1,
        action: tasks::ProposalAction::Amend {
            task: task.number,
            revision: 0,
            amendment: fixtures::unchanged(b"review"),
        },
        reason: Box::new([]),
        as_holder: false,
        state: tasks::ProposalState::Pending {
            holder: tasks::ProposalHolder::Person(1),
            since: Wall::EPOCH,
            holding: None,
        },
    }));
    save_inbox_source(&mut core, &limits, tasks::Stored::Live(Box::new(task)));
    let proposal = amendment_proposal(1, 7);
    save_inbox_source(&mut core, &limits, tasks::Stored::PersonProposal(Box::new(proposal)));
    assert_source_needs(
        &mut core,
        &limits,
        &[
            InboxObject::Proposal { proposer: Proposer::Task(1), number: 7 },
            InboxObject::Proposal { proposer: Proposer::Party(1), number: 7 },
        ],
    );
}

fn stored_page(
    core: &mut Core,
    limits: &Limits,
    group: crate::reads::Group,
    goal: Option<u64>,
    rows: Box<[crate::reads::Row]>,
) -> crate::reads::Answer {
    core.reclaim();
    let filter = crate::reads::Filter { project: Some(1), goal };
    let Peer::Store(engine_store::Out::Load { load, .. }) = read_start(
        core,
        limits,
        10,
        crate::reads::Read::Inbox {
            group,
            filter,
            from: Some(crate::reads::Cursor::Store {
                scope: crate::reads::Scope::Inbox { group, filter },
                after: None,
            }),
        },
    ) else {
        panic!("original scoped Inbox load")
    };
    loaded_answer(core, limits, load, engine_store::Answer::Rows(engine_store::Rows::Read { rows, next: None }))
        .unwrap()
}

fn ended_row(core: &Core, number: u64, ancestors: &[u64]) -> crate::reads::Row {
    let mut owner = core.tasks.task(1).unwrap().clone();
    owner.number = number;
    owner.requester = tasks::Party::Person(1);
    owner.phase = tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report {
        raised: Box::new([]),
        words: Box::new([]),
    }));
    owner.result_position = u64::MAX;
    owner.ended_at = None;
    let object = InboxObject::Result { position: u64::MAX };
    let update = Update { party: 1, at: Wall::EPOCH, task: number, object: UpdateObject::Result };
    let mut row = stored_row(Record::Tasks(tasks::Stored::Update(update)), Some(owner));
    row.ancestors = ancestors.into();
    row.inbox = Some(Cursor::Inbox { task: number, object, at: None });
    row
}

fn context_for(contexts: &List<InboxSelection>, cursor: Cursor) -> &InboxSelection {
    let mut found = None;
    for context in contexts {
        if context.cursor == cursor {
            assert!(found.is_none(), "one complete context for each original cursor");
            found = Some(context);
        }
    }
    found.unwrap()
}

const CHAT: u64 = 1;
const CHAT_PARTY: u64 = 1;
const CHAT_SIGN_IN: u64 = 10;
const ORDINARY_REPLY: u64 = 1;
const FINAL_REPLY: u64 = 2;
const ORDINARY_TURN: u32 = 1;
const FINAL_TURN: u32 = 2;
const RUN_ALLOWANCE: u64 = 10; // The existing claim fixture's allowance; both turns cost zero.
const CHAT_REPLIES: u32 = 2; // The ordinary turn and the final turn.
const CHAT_UPDATES: u32 = CHAT_REPLIES + 1; // Plus the independently positioned result.
const CHAT_RECORDS: u32 = CHAT_REPLIES * 2 + 4; // Activity/index pairs, owner, result/index and ended position.

/// Keep the real task child's turns and closing writes, without a store or host harness.
fn cancelled_chat() -> (Core, Limits, Box<[Record]>) {
    let (mut core, limits) = fixture();
    // The membership fixture restores disconnected rows for selection only.
    // Its existing make_task helper supplies a funded, kept conversation instead.
    core.tasks = fixtures::fresh_tasks(&core, &limits);
    drop(core.runs.take_proof(CHAT));
    let task = fresh(&mut core.counters, Family::Task).unwrap();
    let attempt = fresh(&mut core.counters, Family::Run).unwrap();
    make_task(&mut core, &limits, task);
    send_task(&mut core, &limits, tasks::Event::Prepare { reply_to: ReplyTo::new(Token::new(task)), task });
    send_task(
        &mut core,
        &limits,
        tasks::Event::Claim {
            sources: None,
            fresh: None,
            session_end: None,
            offered: jig_domain_tasks::Reasons::ALL,
            reasons: jig_domain_tasks::Reasons::FIRST,
            reply_to: ReplyTo::new(Token::new(task)),
            task,
            attempt,
            resumed: false,
            budget: RUN_ALLOWANCE,
            account: None,
            writes: Box::new([]),
        },
    );
    let mut kept = List::with_capacity(CHAT_RECORDS);
    for event in [
        tasks::Event::Turn {
            reply_to: ReplyTo::new(Token::new(task)),
            task,
            attempt,
            turn: ORDINARY_TURN,
            read: None,
            refused: Box::new([]),
            offered: None,
            outstanding: Box::new([]),
            holding_offers: Box::new([]),
            cumulative: 0,
        },
        tasks::Event::Turn {
            reply_to: ReplyTo::new(Token::new(task)),
            task,
            attempt,
            turn: FINAL_TURN,
            read: None,
            refused: Box::new([]),
            offered: None,
            outstanding: Box::new([]),
            holding_offers: Box::new([]),
            cumulative: 0,
        },
        // Both replies are kept when a cancel closes the chat.
        tasks::Event::Cancel {
            reply_to: ReplyTo::new(Token::new(task)),
            by: tasks::Party::Person(CHAT_PARTY),
            operation: tasks::Cancel { task, reason: Box::new(*b"close the chat"), grace: None, message: None },
        },
        tasks::Event::Activation {
            reads_project: false,
            reply_to: ReplyTo::new(Token::new(task)),
            task,
            attempt,
            end: tasks::End::Finished {
                result: tasks::TaskResult::Report { raised: Box::new([]), words: Box::new(*b"final report") },
                cancel_delegates: false,
            },
            saved: None,
            cause: tasks::Cause::Priced { cumulative: 0 },
            stopped: jig_domain_tasks::RunStop::empty(),
        },
        tasks::Event::EffectsSettled { task },
        tasks::Event::Settled { task },
    ] {
        for output in watch_outputs(&mut core, &limits, CoreEvent::Tasks(event)) {
            if let Output::Port(Request::Write(Write::Save(record))) = output
                && let Record::Tasks(
                    tasks::Stored::Activity(tasks::ActivityLine { line: tasks::Line::Turn { .. }, .. })
                    | tasks::Stored::Update(_)
                    | tasks::Stored::Ended(_)
                    | tasks::Stored::Result(_),
                )
                | Record::People(people::Stored::EndedRead { .. }) = &record
            {
                kept.push(record).unwrap();
            }
        }
    }
    core.reclaim();
    (core, limits, kept.into_boxed())
}

fn chat_owner(records: &[Record]) -> &tasks::TaskRecord {
    for record in records {
        if let Record::Tasks(tasks::Stored::Ended(owner)) = record {
            return owner;
        }
    }
    panic!("the real closing decision saved its ended owner")
}

fn chat_rows(records: &[Record], through: u64, replies: bool) -> Box<[crate::reads::Row]> {
    let owner = chat_owner(records);
    let mut rows = List::with_capacity(CHAT_UPDATES);
    for record in records.iter().rev() {
        let Record::Tasks(tasks::Stored::Update(update)) = record else { continue };
        let (object, related) = match update.object {
            UpdateObject::Reply { message, activity } if replies => {
                let mut found = None;
                for record in records {
                    if let Record::Tasks(tasks::Stored::Activity(line)) = record
                        && line.position == activity.value()
                    {
                        found = Some(record);
                        break;
                    }
                }
                let line = found.expect("the reply index names its emitted activity");
                (InboxObject::Reply { message: message.value() }, Some(line.clone()))
            }
            UpdateObject::Result if !replies => (InboxObject::Result { position: owner.result_position }, None),
            UpdateObject::Result | UpdateObject::Reply { .. } | UpdateObject::Proposal { .. } => continue,
        };
        let mut row = stored_row(record.clone(), Some(owner.clone()));
        row.related = related;
        row.ended_read = Some(through);
        row.inbox = Some(Cursor::Inbox { task: owner.number, object, at: Some(update.at) });
        rows.push(row).unwrap();
    }
    rows.into_boxed()
}

fn chat_entry(entries: &[InboxEntry], object: InboxObject) -> &InboxEntry {
    for entry in entries {
        if entry.object == object {
            return entry;
        }
    }
    panic!("chat inbox object")
}

fn assert_chat_replies(entries: &[InboxEntry], records: &[Record]) {
    let owner = chat_owner(records);
    let mut replies = 0_u32;
    for entry in entries {
        if let InboxObject::Reply { .. } = entry.object {
            replies = replies.checked_add(1).expect("bounded chat reply count");
        }
    }
    assert_eq!(replies, CHAT_REPLIES);
    for message in [ORDINARY_REPLY, FINAL_REPLY] {
        let entry = chat_entry(entries, InboxObject::Reply { message });
        let mut activity = None;
        for record in records {
            if let Record::Tasks(tasks::Stored::Activity(line)) = record
                && let tasks::Line::Turn { reply, .. } = line.line
                && reply == message
            {
                activity = Some(line);
                break;
            }
        }
        let activity = activity.expect("the reply has an emitted turn activity");
        assert_eq!((entry.activity, entry.at, entry.unread), (Some(activity.position), Some(activity.at), Some(true)));
        assert_eq!(entry.bound, None, "a reply is an update, not a wait");
        assert_eq!(
            entry.cursor,
            Cursor::Inbox { task: CHAT, object: InboxObject::Reply { message }, at: Some(activity.at) }
        );
        let TaskLink::Retained { chip, .. } = &entry.task else { panic!("retained chat chip") };
        assert_eq!((chip.number, &chip.phase), (CHAT, &PhaseLine::Ended));
        let line = entry.reply.as_ref().expect("conversation line on a Reply");
        assert_eq!(
            (line.chip.number, &line.chip.phase, line.project, line.requester),
            (CHAT, &PhaseLine::Ended, 1, tasks::Party::Person(CHAT_PARTY))
        );
        assert_eq!(line.flags.retention, tasks::Retention::Kept);
        assert_eq!(line.conversation, Some(ConversationRead { seen: 0, unread: Count::Known(CHAT_REPLIES) }));
    }
    assert_eq!(owner.last_reply(), FINAL_REPLY);
}

fn chat_mark(seen: people::Seen, key: u8) -> CoreEvent {
    CoreEvent::Act {
        act: Box::new(ops::Act::one(
            ops::Actor::Party { reply: ReplyTo::new(Token::new(91)), sign_in: CHAT_SIGN_IN, key: [key; 16] },
            jig_domain_contract::requests::ApplicationScope::Own,
            ops::Op::Seen { seen },
        )),
        carrying: None,
        models: Box::new([]),
    }
}

fn start_chat_mark(core: &mut Core, limits: &Limits, seen: people::Seen, key: u8) -> Box<[Output]> {
    core.reclaim();
    watch_outputs(core, limits, chat_mark(seen, key))
}

#[test]
fn a_failed_ended_conversation_header_answers_busy_once_without_loading_its_position() {
    use crate::engine::{self, Engine, Event, Peer, Request};
    let (core, limits, _) = cancelled_chat();
    let mut engine = Engine::from_core(core);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = Queue::uncapped();
    step_core_for_test(
        &mut engine,
        &env,
        chat_mark(people::Seen::Conversation { task: CHAT, through: FINAL_REPLY }, 1),
        &mut out,
    );
    let Some(Request::Held(Peer::Store(engine_store::Out::Load { load, range }))) = out.pop() else {
        panic!("held ended header load")
    };
    assert_eq!(range, engine_store::Range::Record(Key::Tasks(tasks::Key::Ended(CHAT))));
    assert!(out.is_empty());
    engine::step(&mut engine, &env, Event::Store(point_answer(load, None, true)), &mut out);
    let Some(Request::Held(Peer::Party(engine::party::Out::Reply { reply, .. }))) = out.pop() else {
        panic!("busy party terminal")
    };
    assert_eq!(reply, people::Reply::Again(people::Again::Busy));
    assert!(out.is_empty(), "a failed header does not load the position");
    engine::step(&mut engine, &env, Event::Store(point_answer(load, None, true)), &mut out);
    assert!(out.is_empty(), "a duplicate terminal changes nothing");
}

fn mark_chat_seen(core: &mut Core, limits: &Limits, records: &[Record], seen: people::Seen) -> Box<[Output]> {
    let outputs = start_chat_mark(core, limits, seen, 1);
    let mut request = None;
    for output in &outputs {
        if let Output::Port(Request::Held(held)) = output
            && let Peer::Store(engine_store::Out::Load {
                load: wanted,
                range: engine_store::Range::Record(Key::Tasks(tasks::Key::Ended(CHAT))),
            }) = held
        {
            request = Some(*wanted);
            break;
        }
    }
    let Some(request) = request else { return outputs };
    let loaded =
        watch_store_outputs(core, limits, ended_answer(request, Some(Box::new(chat_owner(records).clone())), false));
    let mut joined = None;
    for output in &loaded {
        if let Output::Port(Request::Held(held)) = output
            && let Peer::Store(engine_store::Out::Load {
                load: wanted,
                range:
                    engine_store::Range::Record(Key::People(people::Key::EndedRead { task: CHAT, party: CHAT_PARTY })),
            }) = held
        {
            joined = Some(*wanted);
            break;
        }
    }
    let request = joined.expect("the owner join requests the matching ended position");
    watch_store_outputs(core, limits, point_answer(request, None, false))
}

fn repeated_chat_mark() -> (Core, Limits, tasks::TaskRecord, Token) {
    let (mut core, limits, records) = cancelled_chat();
    let seen = people::Seen::Conversation { task: CHAT, through: FINAL_REPLY };
    let _marked = mark_chat_seen(&mut core, &limits, &records, seen);
    let outputs = start_chat_mark(&mut core, &limits, seen, 1);
    let mut request = None;
    for output in &outputs {
        if let Output::Port(Request::Held(held)) = output
            && let Peer::Store(engine_store::Out::Load {
                load: wanted,
                range: engine_store::Range::Record(Key::Tasks(tasks::Key::Ended(CHAT))),
            }) = held
        {
            request = Some(*wanted);
            break;
        }
    }
    let request = request.expect("the completed key reprocesses through a fresh header load");
    (core, limits, chat_owner(&records).clone(), request)
}

fn assert_refused_chat_mark(
    core: &mut Core,
    limits: &Limits,
    row: tasks::TaskRecord,
    request: Token,
    held: Option<people::Role>,
) {
    let outputs = watch_store_outputs(core, limits, ended_answer(request, Some(Box::new(row)), false));
    assert_mark_without_writes(
        &outputs,
        people::Reply::Outcome(people::Outcome::refused(people::Refusal::Role { held })),
    );
}

fn assert_mark_without_writes(outputs: &[Output], expected: people::Reply) {
    let mut wrote = false;
    let mut replies = List::with_capacity(1);
    for output in outputs {
        if let Output::Port(Request::Write(_)) = output {
            wrote = true;
        }
        if let Output::Port(Request::Held(held)) = output
            && let Peer::Party(crate::engine::party::Out::Reply { reply, .. }) = held
        {
            replies.push(reply.clone()).unwrap();
        }
    }
    assert!(!wrote, "a refused repeat writes neither an answer nor a position");
    assert_eq!(replies.as_slice(), [expected]);
}

#[test]
fn a_repeated_seen_rechecks_role_after_its_header_load() {
    let (mut core, limits, row, request) = repeated_chat_mark();
    let _roles = watch_outputs(
        &mut core,
        &limits,
        CoreEvent::People(people::Event::Roles { project: row.project, holdings: Box::new([]) }),
    );
    assert_refused_chat_mark(&mut core, &limits, row, request, None);
}

#[test]
fn a_repeated_seen_rechecks_the_loaded_conversations_requester() {
    let (mut core, limits, mut row, request) = repeated_chat_mark();
    row.requester = tasks::Party::Person(2);
    assert_refused_chat_mark(&mut core, &limits, row, request, Some(people::Role::Owner));
}

#[test]
fn overlapping_seen_stays_busy_during_header_and_position_loads() {
    let (mut core, limits, row, request) = repeated_chat_mark();
    let seen = people::Seen::Conversation { task: CHAT, through: FINAL_REPLY };
    let outputs = start_chat_mark(&mut core, &limits, seen, 2);
    assert_mark_without_writes(&outputs, people::Reply::Again(people::Again::Busy));
    let outputs = watch_store_outputs(&mut core, &limits, ended_answer(request, Some(Box::new(row)), false));
    let mut loading = None;
    for output in &outputs {
        if let Output::Port(Request::Held(held)) = output
            && let Peer::Store(engine_store::Out::Load {
                load: wanted,
                range:
                    engine_store::Range::Record(Key::People(people::Key::EndedRead { task: CHAT, party: CHAT_PARTY })),
            }) = held
        {
            assert_ne!(*wanted, request);
            loading = Some(*wanted);
        }
    }
    let request = loading.expect("ended position load");
    let outputs = start_chat_mark(&mut core, &limits, seen, 2);
    assert_mark_without_writes(&outputs, people::Reply::Again(people::Again::Busy));
    let outputs = watch_store_outputs(&mut core, &limits, point_answer(request, None, true));
    assert_mark_without_writes(&outputs, people::Reply::Again(people::Again::Busy));
}

#[test]
fn ending_a_kept_chat_preserves_cached_and_stored_replies() {
    let (mut core, limits, records) = cancelled_chat();
    assert!(records.contains(&Record::People(people::Stored::EndedRead { task: CHAT, party: CHAT_PARTY, through: 0 })));
    let cached = inbox(&core, &limits, limits.documents.rows);
    assert_eq!((cached.results_seen, cached.updates.len()), (0, CHAT_UPDATES));
    assert_chat_replies(cached.updates.as_slice(), &records);
    let result =
        chat_entry(cached.updates.as_slice(), InboxObject::Result { position: chat_owner(&records).result_position });
    assert_eq!((result.reply.as_ref(), result.activity, result.unread), (None, None, Some(true)));
    assert_eq!(result.bound, None);
    let crate::reads::Answer::Page(page) =
        stored_page(&mut core, &limits, crate::reads::Group::Replies, Some(CHAT), chat_rows(&records, 0, true))
    else {
        panic!("stored replies")
    };
    let mut entries = List::with_capacity(CHAT_REPLIES);
    for row in &page.rows {
        let crate::reads::PageRow::Inbox(entry) = row else { panic!("Reply row") };
        entries.push(entry.clone()).unwrap();
    }
    assert_chat_replies(entries.as_slice(), &records);
}

#[test]
fn reading_results_leaves_ended_chat_turns_unread() {
    let (mut core, limits, records) = cancelled_chat();
    let through = chat_owner(&records).result_position;
    let _marked = mark_chat_seen(&mut core, &limits, &records, people::Seen::Results { through });
    let cached = inbox(&core, &limits, limits.documents.rows);
    assert_eq!((cached.results_seen, cached.updates.len()), (through, CHAT_REPLIES));
    assert_chat_replies(cached.updates.as_slice(), &records);
    let crate::reads::Answer::Page(page) =
        stored_page(&mut core, &limits, crate::reads::Group::Results, Some(CHAT), chat_rows(&records, 0, false))
    else {
        panic!("stored result selection")
    };
    assert!(page.rows.is_empty());
}

#[test]
fn reading_the_last_turn_preserves_kept_result_and_history() {
    let (mut core, limits, records) = cancelled_chat();
    let marked =
        mark_chat_seen(&mut core, &limits, &records, people::Seen::Conversation { task: CHAT, through: FINAL_REPLY });
    let mut saved = false;
    for output in &marked {
        if let Output::Port(Request::Write(Write::Save(Record::People(people::Stored::EndedRead {
            task: CHAT,
            party: CHAT_PARTY,
            through: FINAL_REPLY,
        })))) = output
        {
            saved = true;
            break;
        }
    }
    assert!(saved);
    let cached = inbox(&core, &limits, limits.documents.rows);
    assert_eq!((cached.results_seen, cached.updates.len()), (0, 1));
    assert_eq!(
        cached.updates.get(0).unwrap().object,
        InboxObject::Result { position: chat_owner(&records).result_position }
    );
    let crate::reads::Answer::Page(page) = stored_page(
        &mut core,
        &limits,
        crate::reads::Group::Replies,
        Some(CHAT),
        chat_rows(&records, FINAL_REPLY, true),
    ) else {
        panic!("stored reply boundary")
    };
    assert!(page.rows.is_empty());
    core.reclaim();
    let Peer::Store(engine_store::Out::Load { load, .. }) =
        read_start(&mut core, &limits, CHAT_SIGN_IN, crate::reads::Read::Task { task: CHAT })
    else {
        panic!("kept task load")
    };
    let row = stored_row(Record::Tasks(tasks::Stored::Ended(Box::new(chat_owner(&records).clone()))), None);
    let Some(crate::reads::Answer::Ended(history)) = loaded_answer(
        &mut core,
        &limits,
        load,
        engine_store::Answer::Rows(engine_store::Rows::Read { rows: Box::new([row]), next: None }),
    ) else {
        panic!("kept task history")
    };
    let crate::reads::EndedValue::Task { document, result } = &history.value else { panic!("whole kept task") };
    assert_eq!(
        (document.chip.number, document.flags.retention, result.task.number),
        (CHAT, tasks::Retention::Kept, CHAT)
    );
    let Ending::Cancelled { reason, result: Some(ResultValue::Report(report)), .. } = &result.ending else {
        panic!("cancellation with its racing partial report")
    };
    assert_eq!(reason.bytes.as_ref(), b"close the chat");
    assert_eq!(report.bytes.as_ref(), b"final report");
    core.reclaim();
    let Peer::Store(engine_store::Out::Load { load, .. }) =
        read_start(&mut core, &limits, CHAT_SIGN_IN, crate::reads::Read::Activity { task: CHAT, before: None })
    else {
        panic!("kept activity load")
    };
    let mut rows = List::with_capacity(CHAT_REPLIES);
    for record in records.iter().rev() {
        if let Record::Tasks(tasks::Stored::Activity(_)) = record {
            rows.push(stored_row(record.clone(), Some(chat_owner(&records).clone()))).unwrap();
        }
    }
    let Some(crate::reads::Answer::Page(page)) = loaded_answer(
        &mut core,
        &limits,
        load,
        engine_store::Answer::Rows(engine_store::Rows::Read { rows: rows.into_boxed(), next: None }),
    ) else {
        panic!("kept turn history")
    };
    assert_eq!(page.rows.len(), CHAT_REPLIES);
    for (row, expected) in page.rows.iter().zip([FINAL_REPLY, ORDINARY_REPLY]) {
        let crate::reads::PageRow::Activity { line, .. } = row else { panic!("kept turn activity") };
        let tasks::Line::Turn { reply, .. } = line.line else { panic!("committed turn") };
        assert_eq!(reply, expected);
    }
}

#[test]
fn inbox_membership_matches_the_original_read_predicate_at_every_requester_boundary() {
    let (mut core, mut limits) = fixture();
    for task in [1, 2, 3, 4, 5] {
        waiting(&mut core, &limits, task, &[people::EntryKind::Question { message: task }]);
    }
    for depth in [0, 1, 2, 4] {
        limits.tasks.depth = depth;
        let supplied = inbox(&core, &limits, 16);
        for goal in [1, 2, 3, 4, 5, 99, u64::MAX] {
            let contexts = supplied.selection.as_ref().unwrap();
            let mut expected = List::with_capacity(16);
            for entry in &supplied.needs {
                if context_for(contexts, entry.cursor).goals.as_slice().contains(&goal) {
                    expected.push(entry.clone()).unwrap();
                }
            }
            let Peer::Party(crate::engine::party::Out::Read { answer: crate::reads::Answer::Page(page), .. }) =
                read_start(
                    &mut core,
                    &limits,
                    10,
                    crate::reads::Read::Inbox {
                        group: crate::reads::Group::Questions,
                        filter: crate::reads::Filter { project: Some(1), goal: Some(goal) },
                        from: None,
                    },
                )
            else {
                panic!("live Inbox read")
            };
            let mut actual = List::with_capacity(16);
            for row in &page.rows {
                let crate::reads::PageRow::Inbox(entry) = row else { panic!("whole selected entry") };
                actual.push(entry.clone()).unwrap();
            }
            assert_eq!(actual, expected, "goal {goal}, depth {depth}");
            assert_eq!(page.inbox_selection.as_ref().unwrap().len(), page.rows.len());
        }
        let mut selected = None;
        for entry in &supplied.needs {
            let number = match &entry.task {
                TaskLink::Live(chip) | TaskLink::Retained { chip, .. } => chip.number,
                TaskLink::Stored { number, .. } => *number,
            };
            if number == 3 {
                selected = Some(entry.cursor);
            }
        }
        let context = context_for(supplied.selection.as_ref().unwrap(), selected.unwrap());
        let expected: &[u64] = match depth {
            0 => &[3],
            1 => &[3, 2],
            _ => &[3, 2, 1],
        };
        assert_eq!(context.goals.as_slice(), expected);
    }
}

#[test]
fn inbox_context_keeps_all_six_raw_objects_groups_counts_and_full_width_identities() {
    let (mut core, limits) = fixture();
    let kinds = [
        people::EntryKind::Question { message: u64::MAX },
        people::EntryKind::Proposal { proposer: Proposer::Task(3), number: u64::MAX },
        people::EntryKind::Escalation { revision: u64::MAX },
        people::EntryKind::PersonTask,
        people::EntryKind::Reply { message: u64::MAX },
    ];
    waiting(&mut core, &limits, 3, &kinds);
    core.people.remember_result(
        &limits.people,
        1,
        people::ResultRef {
            task: u64::MAX,
            project: 1,
            at: Wall::from_nanos(u64::MAX),
            position: u64::MAX,
            forgettable: None,
        },
    );
    let value = inbox(&core, &limits, 16);
    assert_eq!(
        (
            value.party,
            value.needs.len(),
            value.updates.len(),
            value.cached_needs,
            value.cached_updates,
            value.results_seen,
            value.updates_time_complete
        ),
        (1, 4, 2, 4, Count::Known(2), 0, true)
    );
    let contexts = value.selection.as_ref().unwrap();
    assert_eq!(contexts.len(), 6);
    for entry in value.needs.iter().chain(value.updates.iter()) {
        let context = context_for(contexts, entry.cursor);
        let expected: &[u64] = match entry.object {
            InboxObject::Result { position } => {
                assert_eq!(position, u64::MAX);
                &[u64::MAX]
            }
            InboxObject::Words { .. }
            | InboxObject::Question { .. }
            | InboxObject::Proposal { .. }
            | InboxObject::Escalation { .. }
            | InboxObject::PersonTask
            | InboxObject::Reply { .. } => &[3, 2, 1],
        };
        assert_eq!(context.goals.as_slice(), expected);
        assert_eq!(entry.project, Some(1));
        let Cursor::Inbox { object, task, at } = entry.cursor else { panic!("original raw cursor") };
        assert_eq!(object, entry.object);
        assert_eq!(at, entry.at);
        assert_eq!(task, *context.goals.get(0).unwrap());
        assert_eq!(context.goals.capacity(), limits.tasks.depth + 1);
    }
    assert_eq!(value.updates.get(0).unwrap().at, Some(Wall::from_nanos(u64::MAX)));
    assert_eq!(value.updates.get(0).unwrap().task, TaskLink::Stored { number: u64::MAX, status: None });
}

#[test]
fn retained_inbox_context_keeps_original_ancestors_and_missing_clocks_without_current_joins() {
    let (mut core, limits) = fixture();
    for goal in [3, 1, u64::MAX, 2] {
        let row = ended_row(&core, 3, &[u64::MAX]);
        let crate::reads::Answer::Page(page) =
            stored_page(&mut core, &limits, crate::reads::Group::Results, Some(goal), Box::new([row]))
        else {
            panic!("whole retained page")
        };
        assert_eq!(page.rows.len(), u32::from(goal == 3 || goal == u64::MAX));
        if let Some(crate::reads::PageRow::Inbox(entry)) = page.rows.get(0) {
            assert_eq!(entry.at, None);
            assert_eq!(entry.unread, Some(true));
            assert_eq!(entry.activity, None);
            let TaskLink::Retained { chip, at } = &entry.task else { panic!("retained owner link") };
            assert_eq!((chip.number, *at), (3, None));
            let context = page.inbox_selection.as_ref().unwrap().get(0).unwrap();
            assert_eq!(context.cursor, entry.cursor);
            assert_eq!(context.goals.as_slice(), &[3, u64::MAX]);
            assert!(!context.goals.as_slice().contains(&1));
        }
    }
}

#[test]
fn stored_waiting_and_reply_entries_keep_separate_original_contexts_and_activity_identity() {
    let (mut core, limits) = fixture();
    let mut owner = core.tasks.task(1).unwrap().clone();
    owner.inbox = Box::new([tasks::Word {
        forced: false,
        number: u64::MAX,
        from: tasks::Party::Task(2),
        kind: tasks::MessageKind::Question,
        words: Box::new(*b"question"),
        at: Wall::EPOCH,
        hits: 0,
        eligible: true,
        each: false,
        passed: None,
    }]);
    owner.question_lines = Box::new([tasks::QuestionLine {
        message: u64::MAX,
        line: owner.activity,
        answer: None,
        resolution: None,
        holding: None,
    }]);
    core.inbox.seed_question(tasks::ActivityLine {
        task: owner.number,
        position: owner.activity,
        at: Wall::EPOCH,
        line: tasks::Line::Words {
            message: u64::MAX,
            by: tasks::Party::Task(2),
            kind: tasks::MessageKind::Question,
            words: Box::new(*b"question"),
        },
    });
    let object = InboxObject::Question { message: u64::MAX };
    let mut row = stored_row(Record::Tasks(tasks::Stored::Live(Box::new(owner.clone()))), None);
    row.inbox = Some(Cursor::Inbox { task: 1, object, at: Some(Wall::EPOCH) });
    row.ancestors = Box::new([u64::MAX]);
    let crate::reads::Answer::Page(needs) =
        stored_page(&mut core, &limits, crate::reads::Group::Questions, Some(u64::MAX), Box::new([row]))
    else {
        panic!("waiting owner page")
    };
    assert_eq!(needs.rows.len(), 1);
    assert_eq!(needs.inbox_selection.as_ref().unwrap().get(0).unwrap().goals.as_slice(), &[1, u64::MAX]);
    let word = tasks::Word {
        forced: false,
        number: u64::MAX - 1,
        from: tasks::Party::Task(2),
        kind: tasks::MessageKind::Words,
        words: Box::new(*b"reply"),
        at: Wall::from_nanos(9),
        hits: 0,
        eligible: true,
        each: false,
        passed: None,
    };
    let line = tasks::ActivityLine {
        task: 1,
        position: u64::MAX,
        at: word.at,
        line: tasks::Line::Notified { recipient: tasks::Party::Person(1), word: word.clone() },
    };
    let object = UpdateObject::Reply { message: Newest::of(word.number), activity: Newest::of(line.position) };
    let update = Update { party: 1, at: word.at, task: 1, object };
    let mut row = stored_row(Record::Tasks(tasks::Stored::Update(update)), Some(owner));
    row.related = Some(Record::Tasks(tasks::Stored::Activity(line)));
    row.inbox = Some(Cursor::Inbox { task: 1, object: InboxObject::Reply { message: word.number }, at: Some(word.at) });
    row.ancestors = Box::new([99]);
    let crate::reads::Answer::Page(updates) =
        stored_page(&mut core, &limits, crate::reads::Group::Replies, Some(99), Box::new([row]))
    else {
        panic!("reply owner page")
    };
    let crate::reads::PageRow::Inbox(entry) = updates.rows.get(0).unwrap() else { panic!("reply entry") };
    assert_eq!(
        (entry.object, entry.activity, entry.at),
        (InboxObject::Reply { message: u64::MAX - 1 }, Some(u64::MAX), Some(word.at))
    );
    assert_eq!(updates.inbox_selection.as_ref().unwrap().get(0).unwrap().goals.as_slice(), &[1, 99]);
}

#[test]
fn a_party_proposals_stored_goal_context_uses_only_its_supplied_original_goal() {
    let (mut core, limits) = fixture();
    let proposal = tasks::PersonProposal {
        number: u64::MAX,
        proposer: 1,
        project: 1,
        action: tasks::PersonAction::Batch(Box::new([new_row(
            &core,
            u64::MAX - 1,
            tasks::Funder::Pool { project: 1, person: 1, period: 1 },
            Some(4),
        )])),
        reason: Box::from(b"proposed batch".as_slice()),
        state: tasks::PersonProposalState::Pending { since: Wall::from_nanos(7) },
    };
    assert!(!core.person_proposal_entries(&proposal).is_empty());
    for goal in [None, Some(proposal.first()), Some(99)] {
        let mut row = stored_row(Record::Tasks(tasks::Stored::PersonProposal(Box::new(proposal.clone()))), None);
        row.ancestors = Box::new([99]);
        row.inbox = Some(Cursor::Inbox {
            task: proposal.first(),
            object: InboxObject::Proposal { proposer: Proposer::Party(1), number: proposal.number },
            at: Some(Wall::from_nanos(7)),
        });
        let crate::reads::Answer::Page(page) =
            stored_page(&mut core, &limits, crate::reads::Group::Proposals, goal, Box::new([row]))
        else {
            panic!("party-origin proposal page")
        };
        assert_eq!(page.rows.len(), u32::from(goal != Some(99)));
        if let Some(crate::reads::PageRow::Inbox(entry)) = page.rows.get(0) {
            assert_eq!(entry.task, TaskLink::Stored { number: proposal.first(), status: None });
            assert_eq!(entry.object, InboxObject::Proposal { proposer: Proposer::Party(1), number: u64::MAX });
            assert_eq!(page.inbox_selection.as_ref().unwrap().get(0).unwrap().goals.as_slice(), &[proposal.first()]);
        }
    }
}

#[test]
fn whole_inbox_context_distinguishes_unsupplied_from_empty_and_refuses_depth_overflow() {
    let (mut core, mut limits) = fixture();
    let value = inbox(&core, &limits, 16);
    assert!(value.selection.as_ref().unwrap().is_empty());
    assert_eq!(value.selection.as_ref().unwrap().capacity(), 16);
    let mut absent = value.clone();
    absent.selection = None;
    assert_ne!(absent, value);
    let crate::reads::Answer::Page(page) =
        stored_page(&mut core, &limits, crate::reads::Group::Needs, None, Box::new([]))
    else {
        panic!("complete empty page")
    };
    assert!(page.inbox_selection.as_ref().unwrap().is_empty());
    limits.tasks.depth = u32::MAX;
    assert_eq!(inbox_selection_bound(16, limits.tasks.depth), None);
    assert_eq!(document_with_context_bound(&limits, core.settings.kinds()), None);
    assert_eq!(
        make(
            &core,
            &limits,
            1,
            &Subject::Inbox { party: 1, project: None, parts: List::with_capacity(0) },
            &Window { rows: 16, after: None },
            Wall::EPOCH
        ),
        Err(Missing::TooLarge)
    );
}

#[test]
fn original_stored_ancestry_fits_at_depth_and_one_under_refuses_the_whole_page() {
    let (mut core, mut limits) = fixture();
    limits.tasks.depth = 2;
    let row = ended_row(&core, 100, &[99, u64::MAX]);
    let second = ended_row(&core, 100, &[99, u64::MAX]);
    let crate::reads::Answer::Page(page) =
        stored_page(&mut core, &limits, crate::reads::Group::Results, Some(99), Box::new([row]))
    else {
        panic!("whole depth boundary")
    };
    assert_eq!(page.inbox_selection.as_ref().unwrap().get(0).unwrap().goals.as_slice(), &[100, 99, u64::MAX]);
    assert_eq!(page.inbox_selection.as_ref().unwrap().get(0).unwrap().goals.capacity(), 3);
    limits.tasks.depth = 1;
    assert_eq!(
        stored_page(&mut core, &limits, crate::reads::Group::Results, Some(99), Box::new([second])),
        crate::reads::Answer::None(crate::reads::Why::Busy)
    );
    assert_eq!(core.tasks.task(1).unwrap().requester, tasks::Party::Person(1));
}

// A stored template reserves its own record, name and shown text, not a task
// creation envelope. Reserve for the larger of the two contract payloads:
// verdict rows with their fields and names, or approval bytes and hold segments.
// The first and later model lists and the resource symbols are separate heaps.
#[expect(clippy::arithmetic_side_effects, reason = "the expectation sums small fixed fixture limits")]
fn template_list_bytes(limits: &Limits) -> u64 {
    let fields_per_verdict = tasks::VERDICT_FIELDS.min(limits.tasks.result_bytes);
    let verdicts = List::<tasks::Verdict>::price(limits.tasks.contract_choices).unwrap()
        + u64::from(limits.tasks.contract_choices)
            * (List::<tasks::FieldRule>::price(fields_per_verdict).unwrap() + u64::from(limits.tasks.result_bytes));
    let approval = u64::from(limits.tasks.result_bytes + limits.tasks.hold_bytes)
        + List::<Box<[u8]>>::price(limits.tasks.hold_segments).unwrap();
    let heap_per_template = verdicts.max(approval)
        + 2 * List::<tasks::ModelEffort>::price(tasks::MODELS).unwrap()
        + List::<people::Symbol>::price(limits.tasks.holdings).unwrap()
        + u64::from(people::settings::NAME_BYTES + limits.documents.text_bytes);
    List::<Template>::price(limits.templates).unwrap() + u64::from(limits.templates) * heap_per_template
}

#[expect(clippy::arithmetic_side_effects, reason = "the expectation sums small fixed fixture limits")]
fn settings_document_bytes(limits: &Limits, template_list: u64) -> u64 {
    // Each of the 64 catalogue rows holds two names, a description, effort
    // names with a default, and the largest route: four direct speeds and the
    // default speed name. A speed holds its prices, name and two aliases.
    const SPEED_BYTES: u64 = 72 + 32 + 2 * (16 + 32);
    const CATALOGUE_ROW_BYTES: u64 = 192 + 2 * 16 + 2 * 4096 + 512 + 16 * (32 + 16) + 32 + 4 * SPEED_BYTES + 32;

    // The inventory has 88 built-in lines: 64 catalogue rows plus one default
    // and one change for each of 12 other settings. It also reserves both
    // provider and worker ranges; the fixture has no application kinds.
    // Inventory names and shown text are separate from the review's values.
    let inventory_rows = 88 + 2 * (crate::settings::PROVIDERS + limits.fleet.configured_workers);
    let inventory = List::<SettingLine>::price(inventory_rows).unwrap()
        + 3 * 64 * 32
        + 2 * u64::from(limits.templates) * u64::from(limits.documents.text_bytes)
        + List::<HeldRevision>::price(5).unwrap()
        + List::<SettingsProposal>::price(4).unwrap()
        + u64::try_from(size_of::<crate::documents::Settings>()).unwrap();

    // Each review set holds one charter with two documents. A document keeps
    // a 256-byte path, an 80-byte heading and one 32-byte authority segment.
    let charter = List::<Charter>::price(1).unwrap()
        + u64::from(limits.run_bytes)
        + 2 * (List::<crate::settings::Document>::price(1).unwrap() + 256 + 80 + 16 + 32);
    let policies = 2 * (limits.policy_bytes + List::<ConfiguredPolicy>::price(1).unwrap());
    let overrides = List::<crate::settings::Override>::price(256).unwrap() + 256 * (64 + 120);
    // The rules' grant, note resource and requirement each hold a pattern
    // with one boxed 32-byte segment and a separately owned 32-byte last part.
    let rules = List::<authority::Rules>::price(1).unwrap()
        + List::<authority::Grant>::price(1).unwrap()
        + List::<authority::ResourceScope>::price(1).unwrap()
        + List::<authority::Requirement>::price(1).unwrap()
        + List::<authority::Executor>::price(2).unwrap()
        + 3 * (16 + 32 + 32);
    let workers = List::<crate::settings::WorkerSetting>::price(limits.fleet.configured_workers).unwrap()
        + u64::from(limits.fleet.configured_workers) * u64::from(limits.fleet.worker_name_bytes);
    let set = charter
        + policies
        + overrides
        + rules
        + 64 * CATALOGUE_ROW_BYTES
        + workers
        + template_list
        + crate::settings::providers::set_bound().unwrap();
    let review = 2 * set
        + List::<ReviewItem>::price(128).unwrap()
        + 128 * List::<u32>::price(255).unwrap()
        + List::<crate::reads::RevisionItemHead>::price(128).unwrap()
        + u64::try_from(size_of::<SettingsReview>()).unwrap();
    inventory + review
}

#[test]
fn inbox_context_memory_prices_every_reserved_container_and_complete_document_envelope() {
    let (mut core, limits) = fixture();
    waiting(
        &mut core,
        &limits,
        3,
        &[people::EntryKind::Question { message: 1 }, people::EntryKind::Question { message: 2 }],
    );
    let value = inbox(&core, &limits, 16);
    let contexts = value.selection.as_ref().unwrap();
    let reserved = List::<InboxSelection>::price(contexts.capacity()).unwrap();
    let roots = List::<u64>::price(limits.tasks.depth + 1).unwrap();
    let bound = inbox_selection_bound(16, limits.tasks.depth).unwrap();
    assert_eq!(bound, reserved + 16 * roots);
    let mut held = reserved;
    for context in contexts {
        assert_eq!(context.owned_bytes(), Some(roots));
        held += context.owned_bytes().unwrap();
    }
    assert!(held <= bound);
    assert!(roots > u64::try_from(size_of_val(contexts.get(0).unwrap().goals.as_slice())).unwrap());
    let delegates = List::<LiveDelegate>::price(limits.tasks.delegates).unwrap()
        + u64::from(limits.tasks.delegates) * chip_heap_bound(&limits.documents).unwrap();
    let offer = List::<Offered>::price(tasks::MODELS).unwrap()
        + u64::from(tasks::MODELS) * List::<u32>::price(limits.accounts.accounts).unwrap();
    let previews = List::<(u32, tasks::LlmChoice)>::price(limits.templates).unwrap()
        + u64::from(limits.templates) * List::<tasks::ModelEffort>::price(tasks::MODELS).unwrap();
    let template_list = template_list_bytes(&limits);
    assert_eq!(
        document_with_context_bound(&limits, core.settings.kinds()),
        Some(
            document_bound(&limits.documents).unwrap()
                + List::<UnreadWords>::price(limits.tasks.inbox_messages).unwrap()
                + u64::from(limits.tasks.inbox_messages) * u64::from(UNREAD_HEAD_BYTES)
                + delegates
                + bound
                + u64::from(limits.documents.lines) * (template_list + offer + previews)
                + settings_document_bytes(&limits, template_list)
                + List::<WorkerState>::price(limits.fleet.configured_workers).unwrap()
                + u64::from(limits.fleet.configured_workers) * u64::from(limits.fleet.worker_name_bytes)
                + u64::from(limits.people.words)
        )
    );
    assert!(
        crate::reads::answer_bound(&limits, core.settings.kinds()).unwrap()
            >= document_with_context_bound(&limits, core.settings.kinds()).unwrap()
    );
    assert!(valid(&limits));
}
