//! Task, inbox and conversation documents supplied by client test harnesses.
use jig_client::{self as client, contract as c};
use skein_lib::{List, Token, Wall};

/// Enough words for every published call, including repeated checks and moves.
pub const WORDS: u32 = 128;
/// Distinct from the other party in recovery tests.
pub const PARTY: u64 = 73;
/// The first goal read throughout this session.
pub const TASK: u64 = 41;
/// A second task makes call correlation observable out of order.
pub const OTHER_TASK: u64 = TASK + 1;
/// One project suffices to resolve its supplied name.
pub const PROJECT: u32 = 1;
/// One project is required to resolve its supplied name.
const PROJECTS: u32 = 1;
/// Empty projections have no entries to exercise; growing this adds unrelated data.
pub const EMPTY: u32 = 0;
/// Two offers establish preserved document order.
const OFFERS: u32 = 2;
/// The archive and run share the committed attempt number.
pub const ATTEMPT: u64 = 3;
/// One template and one charter suffice to authorize a chat.
const CHAT_ENTRIES: u32 = 1;
/// The ordinary bound is exercised exactly and one unit above it.
pub const CHAT_BUDGET: u64 = 100;
/// The hard ceiling remains above the ordinary bound so a proposal fits between.
pub const CHAT_CEILING: u64 = 500;
/// A nonzero span must survive both clock changes unchanged.
pub const CHAT_SPAN: skein_lib::Duration = skein_lib::Duration::from_secs(60);
/// A fixed winner's wall prints 14:02 in UTC.
pub const DECIDED_AT: Wall = Wall::from_nanos(50_520_000_000_000);
/// The proposed recipient differs from both signed-in fixture parties.
pub const RECIPIENT: u64 = 91;
/// One proposal number is shared by both typed proposer fixtures.
pub const PROPOSAL: u64 = 17;
pub fn me(party: u64, long_words: u32) -> c::Me {
    let mut projects = List::with_capacity(PROJECTS);
    projects
        .push(c::MeProject {
            left_out: 0,
            members: 0,
            defaults: List::with_capacity(0),
            public: None,
            project: PROJECT,
            name: document_text(b"shop", long_words),
            role: c::HeldRole::Owner,
            pool: None,
            templates: List::with_capacity(EMPTY),
            creating: None,
            models: List::with_capacity(EMPTY),
        })
        .expect("one project");
    c::Me {
        charters: List::with_capacity(0),
        providers: List::with_capacity(0),
        providers_cut: false,
        key_bytes: 256,
        redirect_bytes: 256,
        words_bytes: 8192,
        sign_in_expires: Wall::from_nanos(1_800_000_000_000_000_000),
        budgets: jig_client::contract::Budgets::On,
        party: c::MeParty {
            number: party,
            kind: c::PartyKind::Service,
            login: document_text(b"pat", long_words),
            name: document_text(b"Pat", long_words),
        },
        projects,
        needs: c::Needs { questions: 1, proposals: 0, escalations: 0, person_tasks: 0, words: 0 },
        needs_total: 1,
        updates: c::Count { value: 0, limited: false },
        results_seen: 0,
        cut: false,
        retention: skein_lib::Duration::from_secs(1000),
        deployment_role: None,
    }
}
pub fn document_text(bytes: &[u8], long_words: u32) -> c::DocumentText {
    c::DocumentText::complete(c::Text::new(Box::from(bytes), long_words).expect("fixture text fits"))
}
pub fn waiting_on_me() -> c::WaitsOn {
    c::WaitsOn::Party { whom: c::Whom::Person(PARTY), entries: 1, task: OTHER_TASK, kind: c::WaitedFor::Question }
}
pub fn goal(mut task: c::Task, number: u64, waits_on: c::WaitsOn, long_words: u32) -> c::Task {
    task.chip.task = number;
    task.goal = Some(number);
    task.flags.conversation = false;
    task.chip.phase = c::Phase::Running;
    task.priority = Some(2);
    task.project = PROJECT;
    task.chip.details.details.project = PROJECT;
    task.requester = c::Requester::Person(PARTY);
    task.spec.specification.words = document_text(b"Add a /health endpoint that reports the store's state", long_words);
    task.budget.numbers.spent = 120;
    task.budget.numbers.budget = 500;
    task.budget.deadline = None;
    task.waits_on = waits_on;
    task.context = None;
    task.acts = List::with_capacity(OFFERS);
    for act in [c::ActKind::Stop, c::ActKind::Cancel] {
        task.acts.push(c::Offered { act, admission: c::Admission::Allowed, effect: None }).expect("two ordered offers");
    }
    task
}
pub fn task_result(task: c::Task) -> c::ReadResult {
    c::ReadResult::Value(c::ReadValue::Task(Box::new(task)))
}
pub fn ended_task_result(task: c::Task, ending: c::Ending, long_words: u32) -> c::ReadResult {
    let result = c::Result {
        raised: c::Text::empty(),
        task: task.chip.clone(),
        ending,
        value: Some(c::ResultValue::Report(document_text(b"Final task report", long_words))),
        at: None,
        details: None,
        acts: List::with_capacity(EMPTY),
    };
    c::ReadResult::Value(c::ReadValue::Ended(Box::new(c::Ended {
        key: c::ObjectKey::Task(task.chip.task),
        value: c::EndedValue::Task { document: Box::new(task), result: Box::new(result) },
        at: None,
        by: None,
    })))
}
/// A nonzero delegation depth makes that authority field observable.
const AUTHORITY_DEPTH: u32 = 1;
/// One entry exercises each independently bounded authority collection.
const AUTHORITY_ENTRIES: u32 = 1;
pub fn bounded_offer(beyond: c::Beyond) -> c::Admission {
    let authority = c::AuthorityDocument::complete(c::Authority {
        models: None,
        tools: 5,
        grants: List::with_capacity(EMPTY),
        delegation: c::Delegation { kinds: List::with_capacity(EMPTY), tasks: 3, depth: AUTHORITY_DEPTH },
        spend: 17,
        deadline: None,
        notes: 2,
        note_resources: List::with_capacity(EMPTY),
    });
    let mut grants = List::with_capacity(AUTHORITY_ENTRIES);
    grants
        .push(c::Grant {
            connector: 4,
            kind: 2,
            pattern: c::Pattern {
                segments: List::with_capacity(EMPTY),
                last: c::PatternEnd::Open(Box::from(b"src".as_slice())),
            },
        })
        .expect("one held grant");
    c::Admission::Bounded {
        within: c::Bounds::Amend {
            budget_left: 19,
            grants,
            implications: List::with_capacity(EMPTY),
            authority: Box::new(authority.clone()),
            ceiling: Box::new(authority),
        },
        beyond,
    }
}

/// Two path segments are needed to exercise joining without cutting either.
const PATH_SEGMENTS: u32 = 2;
/// One resource suffices to route an owner part through the application's words.
pub const RESOURCES: u32 = 1;
pub fn long_resource(task: &mut c::Task, long_words: u32) {
    let path = long_path(long_words);
    task.resources = List::with_capacity(RESOURCES);
    task.resources
        .push(c::ResourceLine {
            part: c::Part { connector: 4, kind: c::PartKind::Resource, key: c::PartKey::Path(path) },
            kind: 2,
            taken: false,
            holder: None,
            writer: None,
            writer_lost: false,
        })
        .expect("one owner resource");
}

pub fn long_path(long_words: u32) -> List<Box<[u8]>> {
    let mut words = skein_lib::Writer::new(usize::try_from(long_words).expect("fixture size"));
    for _ in 0..long_words {
        words.put(b"x").expect("fixture length");
    }
    let mut path = List::with_capacity(PATH_SEGMENTS);
    path.push(Box::from(b"src".as_slice())).expect("first segment");
    path.push(words.finish()).expect("long segment");
    path
}

/// Its turn number differs from the attempt number.
const TURN: u32 = 7;
/// One message exercises a cut; zero would leave the renderer without text.
const TURN_MESSAGES: u32 = 1;
/// One block exercises a part bound; zero would never reach that bound.
pub const TURN_BLOCKS: u32 = 1;
/// Two distinct kept turns make losing either conversation entry observable.
pub const KEPT_TURNS: &[&[u8]] = &[b"First kept turn", b"Second kept turn"];
/// The known question fragment, fixture answer and proposal, and recorded acceptance.
pub const CONVERSATION_WORDS: &[&[u8]] = &[
    b"that is the other person if",
    b"Use the project's default.",
    b"Proposal 2 is ready for review.",
    b"Proposal 2 was accepted and made revision 2.",
];
/// Three runs surround a question, a person's answer, a proposal and its acceptance.
pub fn settings_conversation(payloads: bool, part_bytes: u32) -> c::ReadResult {
    let mut rows = List::with_capacity(10);
    for (attempt, number, start, position, end, words) in [
        (1, 1, 1, 2, 3, CONVERSATION_WORDS[0]),
        (2, 9, 25, 26, 27, CONVERSATION_WORDS[2]),
        (3, 1, 28, 29, 30, CONVERSATION_WORDS[3]),
    ] {
        if attempt == 2 {
            rows.push(super::client_documents::line(
                24,
                Wall::EPOCH,
                c::Activity::Words {
                    message: 24,
                    by: c::Requester::Person(PARTY),
                    kind: c::MessageKind::Answer { question: 1 },
                    words: turn_words(CONVERSATION_WORDS[1]),
                },
            ))
            .expect("one person's answer");
        }
        rows.push(super::client_documents::line(
            start,
            Wall::EPOCH,
            c::Activity::RunBegan { attempt, why: c::RunWhy::Ready, resumed: false, fresh: None },
        ))
        .expect("run start");
        rows.push(super::client_documents::turn(
            position,
            Wall::EPOCH,
            c::TurnName { attempt, number },
            settings_reply(words, payloads, part_bytes),
        ))
        .expect("conversation turn");
        rows.push(super::client_documents::line(
            end,
            Wall::EPOCH,
            c::Activity::RunEnded {
                attempt,
                end: c::RunEnd::Parked,
                spent: 0,
                bound: None,
                cut: List::with_capacity(0),
            },
        ))
        .expect("run end");
    }
    c::ReadResult::Value(c::ReadValue::Activity(Box::new(c::ActivityPage {
        cut: false,
        rows,
        before: None,
        after: None,
    })))
}
fn settings_reply(words: &[u8], payloads: bool, part_bytes: u32) -> c::TurnRead {
    let mut blocks = List::with_capacity(3);
    if payloads {
        blocks
            .push(c::Block::Call(c::Call {
                number: 1,
                tool: turn_words(b"settings_read"),
                input: text(part_bytes),
                outcome: Some(text(part_bytes - 16)),
                failed: false,
                answer: None,
                objects: List::with_capacity(EMPTY),
                parts: List::with_capacity(EMPTY),
            }))
            .expect("settings read call");
        blocks
            .push(c::Block::Result { call: 1, summary: turn_words(b"read"), failed: false })
            .expect("settings read result");
    }
    blocks.push(c::Block::Text(turn_words(words))).expect("reply after tool payloads");
    let c::ReadResult::Value(c::ReadValue::Turn(turn)) = turn_blocks(blocks) else {
        unreachable!("decoded turn fixture")
    };
    turn.turn
}
pub fn kept_conversation() -> c::ReadResult {
    let mut rows = List::with_capacity(u32::try_from(KEPT_TURNS.len()).expect("two turns"));
    for (index, words) in KEPT_TURNS.iter().enumerate() {
        let mut blocks = List::with_capacity(TURN_BLOCKS);
        blocks.push(c::Block::Text(turn_words(words))).expect("one text block");
        let c::ReadResult::Value(c::ReadValue::Turn(turn)) = turn_blocks(blocks) else {
            panic!("decoded turn fixture")
        };
        rows.push(super::client_documents::turn(
            u64::try_from(index).expect("two positions").checked_add(1).expect("nonzero position"),
            Wall::EPOCH,
            c::TurnName {
                attempt: ATTEMPT,
                number: TURN.checked_add(u32::try_from(index).expect("two turns")).expect("next turn"),
            },
            turn.turn,
        ))
        .expect("two kept turns");
    }
    c::ReadResult::Value(c::ReadValue::Activity(Box::new(c::ActivityPage {
        cut: false,
        rows,
        before: None,
        after: None,
    })))
}
/// One row exercises the printed identity and the continuation that follows it.
pub const PAGE_ROWS: u32 = 1;
pub fn cursor() -> c::Cursor {
    c::Cursor::new(Box::from([0x11, 0x22]), WORDS).expect("opaque cursor")
}
pub fn task_line(task: c::Task, long_words: u32) -> c::TaskLine {
    c::TaskLine {
        parts: List::with_capacity(0),
        summary_only: false,
        work: task.work,
        recipe: task.recipe,
        recipes: task.recipes,
        chip: {
            let mut chip = task.chip;
            chip.title = document_text(b"goal", long_words);
            chip
        },
        project: PROJECT,
        requester: task.requester,
        tracked: None,
        label: task.label,
        flags: task.flags,
        changed: Wall::EPOCH,
        last_activity: Wall::EPOCH,
        ended_at: None,
        budget: task.budget,
        waits_on: task.waits_on,
        wait: None,
        nearest: None,
        phases: c::PhaseCounts {
            waiting: 0,
            idle: 0,
            starting: 0,
            running: 0,
            backing_off: 0,
            closing: 0,
            held: 0,
            done: 0,
            failed: 0,
            cancelled: 0,
        },
        delegates_done: 0,
        delegates_total: 0,
        closer: false,
        ordinary_delegates: c::OrdinaryDelegates::ZERO,
        held_below: 0,
        conversation: None,
    }
}
pub fn task_page_with_cursor(mut line: c::TaskLine, task: c::Task) -> c::ReadResult {
    let mut rows = List::with_capacity(PAGE_ROWS);
    line.waits_on = task.waits_on;
    line.wait = task.wait;
    line.nearest = task.nearest;
    rows.push(line).expect("one task row");
    c::ReadResult::Value(c::ReadValue::Tasks(Box::new(c::TaskPage {
        ended_mark: 0,
        live: rows,
        live_after: Some(cursor()),
        ended: c::EndedGroup::None,
    })))
}
pub fn text(size: u32) -> c::Text {
    let mut out = skein_lib::Writer::new(usize::try_from(size).expect("fixture length"));
    for _ in 0..size {
        out.put(b"x").expect("fixture text");
    }
    c::Text::new(out.finish(), size).expect("fixture bound")
}
fn archive(turn: c::TurnRead) -> c::ArchivedTurn {
    c::ArchivedTurn {
        task: TASK,
        name: c::TurnName { attempt: ATTEMPT, number: TURN },
        cumulative: 0,
        read: None,
        at: Wall::EPOCH,
        turn,
    }
}
pub fn turn_text(size: u32) -> c::ReadResult {
    let mut blocks = List::with_capacity(TURN_BLOCKS);
    blocks.push(c::Block::Text(text(size))).expect("one block");
    turn_blocks(blocks)
}
pub fn turn_blocks(blocks: List<c::Block>) -> c::ReadResult {
    let mut messages = List::with_capacity(TURN_MESSAGES);
    messages.push(c::Message { speaker: c::Speaker::Assistant, blocks }).expect("one message");
    c::ReadResult::Value(c::ReadValue::Turn(Box::new(archive(c::TurnRead::Decoded(c::Turn {
        context_reference: None,
        messages,
        kind: c::TurnKind::Ordinary,
        used: c::Usage { input: 0, output: 0, cached: 0, cache_written: 0 },
        spent: 0,
        read_through: None,
        llm: None,
        cut: false,
    })))))
}
pub fn turn_too_large(bytes: u64) -> c::ReadResult {
    c::ReadResult::None(c::ReadNone::TooLarge { bytes })
}
pub fn activity_too_large(bytes: u64) -> c::ReadResult {
    let mut rows = List::with_capacity(PAGE_ROWS);
    rows.push(super::client_documents::turn(
        1,
        Wall::EPOCH,
        c::TurnName { attempt: ATTEMPT, number: TURN },
        c::TurnRead::Undecodable { why: c::TurnProblem::TooLarge { bytes } },
    ))
    .expect("one turn row");
    c::ReadResult::Value(c::ReadValue::Activity(Box::new(c::ActivityPage {
        cut: false,
        rows,
        before: None,
        after: None,
    })))
}
pub fn no_provisional() -> c::Delivery {
    c::Delivery::RunState(Box::new(c::RunState {
        task: TASK,
        attempt: Some(ATTEMPT),
        committed_turn: TURN,
        background: List::with_capacity(0),
        writing: None,
        call: None,
    }))
}
/// Two blocks retain the call input, its outcome, and a distinct result summary.
pub const CALL_RESULT_BLOCKS: u32 = 2;
/// One connector reference is enough to exceed the free-text window with a path.
const TURN_REFERENCES: u32 = 1;
pub fn inbox_page(more: bool) -> c::ReadResult {
    inbox_rows(c::InboxReadGroup::Needs, PAGE_ROWS, more)
}
pub fn inbox_rows(group: c::InboxReadGroup, count: u32, more: bool) -> c::ReadResult {
    let mut rows = List::with_capacity(count);
    for index in 0..count {
        let task = TASK.checked_add(u64::from(index)).expect("fixture task number");
        let (object, _kind) = match group {
            c::InboxReadGroup::Needs => (c::ObjectKey::Question { task, message: 2 }, c::InboxGroup::Questions),
            c::InboxReadGroup::Updates => {
                (c::ObjectKey::Result(task.checked_add(1).expect("different updated task")), c::InboxGroup::Results)
            }
        };
        rows.push(super::client_documents::entry(object, PROJECT, u64::from(index), Wall::EPOCH, None))
            .expect("bounded inbox rows");
    }
    c::ReadResult::Value(c::ReadValue::Inbox(Box::new(jig_client::contract::InboxPage {
        cut: false,
        rows,
        before: None,
        after: if more { Some(cursor()) } else { None },
        selection: None,
    })))
}
/// Two rows make a one-row activity limit omit the older supplied row.
const LIMITED_ROWS: u32 = 2;
pub fn activity_words(long_words: u32) -> c::ReadResult {
    let mut rows = List::with_capacity(LIMITED_ROWS);
    for index in 0..LIMITED_ROWS {
        rows.push(super::client_documents::line(
            u64::from(index).checked_add(1).expect("fixture position"),
            Wall::EPOCH,
            jig_client::contract::Activity::Words {
                message: u64::from(index),
                by: jig_client::contract::Requester::Person(activity_party(long_words).number),
                kind: jig_client::contract::MessageKind::Words,
                words: turn_words(b"words"),
            },
        ))
        .expect("two supplied activity rows");
    }
    c::ReadResult::Value(c::ReadValue::Activity(Box::new(c::ActivityPage {
        cut: false,
        rows,
        before: Some(cursor()),
        after: None,
    })))
}
pub fn turn_call(path: Option<List<Box<[u8]>>>) -> c::ReadResult {
    let mut parts = List::with_capacity(TURN_REFERENCES);
    if let Some(path) = path {
        parts.push(c::ApplicationPart::Resource { connector: 4, path }).expect("one reference");
    }
    let mut blocks = List::with_capacity(CALL_RESULT_BLOCKS);
    blocks
        .push(c::Block::Call(c::Call {
            number: 2,
            tool: turn_words(b"read"),
            input: turn_words(b"request"),
            outcome: Some(turn_words(b"reply")),
            failed: false,
            answer: Some(b"delegated"),
            objects: List::with_capacity(EMPTY),
            parts,
        }))
        .expect("one call");
    blocks.push(c::Block::Result { call: 2, summary: turn_words(b"summary"), failed: true }).expect("one result");
    turn_blocks(blocks)
}

fn turn_words(bytes: &[u8]) -> c::Text {
    c::Text::new(bytes.into(), WORDS).expect("bounded turn words")
}

fn activity_party(long_words: u32) -> c::Party {
    let party = me(PARTY, long_words).party;
    c::Party { number: party.number, kind: party.kind, name: turn_words(party.name.bytes()) }
}

pub fn provisional() -> c::Delivery {
    let c::Delivery::RunState(mut run) = no_provisional() else { unreachable!("run state fixture") };
    run.writing = Some(c::RunText {
        writing: None,
        attempt: ATTEMPT,
        began: None,
        turn: c::ProvisionalTurnName { attempt: ATTEMPT, number: TURN.checked_add(1).expect("next turn"), retry: 0 },
        from: 0,
        through: 5,
        text: turn_words(b"draft"),
        cut: false,
        call: None,
    });
    c::Delivery::RunState(run)
}
pub fn ended_page(line: c::TaskLine) -> c::ReadResult {
    let mut rows = List::with_capacity(PAGE_ROWS);
    rows.push(line).expect("ended task");
    c::ReadResult::Value(c::ReadValue::Tasks(Box::new(c::TaskPage {
        ended_mark: 0,
        live: List::with_capacity(EMPTY),
        live_after: None,
        ended: c::EndedGroup::Rows { rows, after: Some(cursor()), cut: false },
    })))
}

pub fn composite_tree(task: c::Task) -> c::Tree {
    c::Tree {
        root: task.chip,
        rows: List::with_capacity(EMPTY),
        folded: List::with_capacity(EMPTY),
        held_below: 0,
        next: None,
    }
}

/// NUL is valid UTF-8 and takes six bytes as a JSON Unicode escape.
pub fn maximally_escaped_json_text(size: u32) -> Box<[u8]> {
    skein_lib::bytes::zeroed(usize::try_from(size).expect("fixture length"))
}

/// The owner read's exact hold facts, including its independent revision.
pub fn held_task(mut task: c::Task, reason: c::HoldCategory) -> c::Task {
    task.chip.phase = c::Phase::Held;
    task.hold = Some(Box::new(c::ChipHold {
        placed: None,
        words: None,
        circle: None,
        account: None,
        source: None,
        reason,
        revision: 9,
        before: c::PriorPhase::Waiting,
        escalation: None,
        tries: c::FailureTries { transient: 0, permanent: 0, run: 0, agent: 0, lost: 0, invalid: 0, infrastructure: 0 },
        hold_wait_since: None,
    }));
    task
}

pub fn answered_question(words: c::Text) -> c::ReadResult {
    let mut rows = List::with_capacity(1);
    rows.push(c::DecodedActivityLine {
        source: Box::new(c::ActivityLine {
            task: TASK,
            position: 10,
            at: Wall::EPOCH,
            line: c::Activity::Heard(c::Word {
                number: 3,
                from: c::Requester::Task(TASK),
                kind: c::MessageKind::QuestionAnswered { question: 2 },
                words,
                at: Wall::EPOCH,
                hits: 1,
                eligible: true,
            }),
        }),
        decoded: None,
    })
    .expect("one answer notice");
    c::ReadResult::Value(c::ReadValue::Activity(Box::new(c::ActivityPage {
        rows,
        before: None,
        after: None,
        cut: false,
    })))
}
/// One counted need distinguishes an empty inbox from a waiting one.
pub const ONE_NEED: u32 = 1;
/// A policy role must differ from the four built-in roles.
pub const POLICY_ROLE: u32 = 7;
/// A role in another project must not match the task's project.
pub const OTHER_PROJECT: u32 = PROJECT + 1;
/// The settled chat need not share the task's opaque label.
const CHAT_LABEL: u32 = 97;
pub const LIVE_PHASES: &[c::Phase] = &[
    c::Phase::Waiting,
    c::Phase::Idle,
    c::Phase::Due,
    c::Phase::Preparing,
    c::Phase::Claimed,
    c::Phase::Running,
    c::Phase::BackingOff,
    c::Phase::Active,
    c::Phase::Closing,
    c::Phase::Held,
];
pub const ENDED_PHASES: &[c::Phase] = &[c::Phase::Ended, c::Phase::Done, c::Phase::Failed, c::Phase::Cancelled];
pub fn chat_at(mut task: c::Task, stage: c::RunStage, work: Option<c::ChipWork>) -> client::Latest {
    task.label = CHAT_LABEL;
    task.flags.conversation = true;
    task.chip.phase = c::ChipPhase::Active(stage).compact();
    task.chip.details = Box::new(c::ChipPhaseFacts {
        phase: c::ChipPhase::Active(stage),
        details: Box::new(c::ChipDetails {
            dependencies: List::with_capacity(EMPTY),
            project: task.project,
            executor: c::Executor::Agent { charter: PROJECT },
            phase_since: Wall::EPOCH,
            run_since: None,
            attempt: Some(ATTEMPT),
            retry: Some(c::RetryNotice::Refused { count: ONE_NEED, reason: None }),
            wake: task.wake,
            person_wait: None,
            hold: None,
            budget: task.budget.clone(),
            activity: 0,
            resources: List::with_capacity(EMPTY),
            resources_cut: false,
            resources_observed: true,
            procedure: None,
            live_delegates: 0,
            closing_connectors: None,
            ending: None,
            ended_at: None,
            observation: None,
        }),
    });
    let c::ChipPhaseFacts { details, .. } = task.chip.details.as_mut();
    details.observation = None;
    if let Some(work) = work {
        details.observation = Some(c::ChipObservation {
            channel: Token::new(1),
            work,
            since: Wall::EPOCH,
            reported_at: Wall::EPOCH,
            started: None,
        });
    }
    client::Latest::Jig(c::Delivery::Task(Box::new(task)))
}
pub fn task_in(latest: &mut client::Latest) -> &mut c::Task {
    let client::Latest::Jig(c::Delivery::Task(task)) = latest else { panic!("task fixture") };
    task
}
pub fn ended_chat(mut latest: client::Latest, phase: c::Phase) -> client::Latest {
    let task = task_in(&mut latest);
    task.chip.phase = phase;
    let c::ChipPhaseFacts { phase, details } = task.chip.details.as_mut();
    *phase = c::ChipPhase::Ended;
    details.ended_at = Some(DECIDED_AT);
    latest
}
pub fn party_wait(whom: c::Whom, kind: c::WaitedFor) -> c::WaitsOn {
    c::WaitsOn::Party { whom, task: OTHER_TASK, kind, entries: ONE_NEED }
}
/// The descendant's question in client/ctl/results.md, 1.
pub const QUESTION_TASK: u64 = 44;
pub const QUESTION_SINCE: Wall = Wall::from_nanos(1_792_854_120_000_000_000);
const QUESTION_BOUND: Wall = Wall::from_nanos(1_792_882_920_000_000_000);
fn descendant_question() -> c::Wait {
    c::Wait {
        task: QUESTION_TASK,
        kind: c::WaitKind::Party,
        object: c::WaitObject::Entry {
            kind: c::WaitedFor::Question,
            number: 3,
            at: c::EscalationHolder::Person(PARTY),
        },
        since: QUESTION_SINCE,
        bound: c::waits::Bound::At { at: QUESTION_BOUND, then: c::AtBound::PassUp },
        hears: Some(c::EscalationHolder::Person(PARTY)),
        deferral: None,
    }
}
// The change's holder defers the task-show question in ctl/results.md, 1.
pub const OWN_QUESTION: u64 = 228_316;
pub const QUESTION_ANSWERER: u64 = 34;
const OWN_QUESTION_SINCE: Wall = Wall::from_nanos(1_795_500_420_000_000_000);
pub const OWN_QUESTION_BOUND: Wall = Wall::from_nanos(1_795_507_620_000_000_000);
pub const BUDGET_QUESTION: u64 = 248_962;
const DEFERRED_SINCE: Wall = Wall::from_nanos(1_795_501_140_000_000_000);
const DEFERRED_WORDS: &[u8] = b"the user rules on the budget";
pub const ANSWER_DEFERRAL_JSON: &[u8] =
    br#""deferral":{"until":{"answer":248962},"words":"the user rules on the budget","since":1795501140000000000}"#;

pub fn question_to_task(task: u64) -> c::Wait {
    c::Wait {
        task,
        kind: c::WaitKind::Question,
        object: c::WaitObject::Question { number: OWN_QUESTION, answerer: QUESTION_ANSWERER },
        since: OWN_QUESTION_SINCE,
        bound: c::waits::Bound::At { at: OWN_QUESTION_BOUND, then: c::AtBound::PassUp },
        hears: Some(c::EscalationHolder::Task(QUESTION_ANSWERER)),
        deferral: None,
    }
}

pub fn budget_deferral(until: c::DeferUntil) -> c::WaitDeferral {
    c::WaitDeferral {
        until,
        words: c::Text::new(DEFERRED_WORDS.into(), u32::try_from(DEFERRED_WORDS.len()).expect("deferral length"))
            .expect("bounded deferral words"),
        since: DEFERRED_SINCE,
    }
}

fn descendant_bound() -> c::Nearest {
    c::Nearest { at: QUESTION_BOUND, then: c::AtBound::PassUp, kind: c::WaitKind::Party }
}
pub fn descendant_waits_on() -> c::WaitsOn {
    c::WaitsOn::Party {
        whom: c::Whom::Person(PARTY),
        task: QUESTION_TASK,
        kind: c::WaitedFor::Question,
        entries: ONE_NEED,
    }
}
pub fn waiting_goal(mut task: c::Task) -> c::Task {
    task.wait = Some(descendant_question());
    task.nearest = Some(descendant_bound());
    task
}
pub fn inbox_counts(needs: u32, updates: u32) -> client::Latest {
    client::Latest::Jig(c::Delivery::Inbox(Box::new({
        let counts = c::Needs { questions: needs, proposals: 0, escalations: 0, person_tasks: 0, words: 0 };
        super::client_documents::inbox(
            List::with_capacity(EMPTY),
            counts
                .questions
                .saturating_add(counts.proposals)
                .saturating_add(counts.escalations)
                .saturating_add(counts.person_tasks),
            c::Count { value: updates, limited: false },
            0,
            false,
        )
    })))
}
pub fn owner_inbox_counts(needs: u32, updates: u32) -> client::Latest {
    client::Latest::Jig(c::Delivery::Inbox(Box::new(c::Inbox {
        party: PARTY,
        needs: List::with_capacity(EMPTY),
        updates: List::with_capacity(EMPTY),
        next: None,
        cached_needs: needs,
        cached_updates: c::Count { value: updates, limited: false },
        results_seen: 0,
        updates_time_complete: true,
        selection: None,
    })))
}
pub fn tree_at(chip: c::Chip) -> client::Latest {
    owner_tree_at(chip)
}

pub fn owner_tree_at(chip: c::Chip) -> client::Latest {
    client::Latest::Jig(c::Delivery::Tree(Box::new(c::Tree {
        root: chip,
        rows: List::with_capacity(EMPTY),
        folded: List::with_capacity(EMPTY),
        held_below: 0,
        next: None,
    })))
}
pub fn chip_phase(latest: &mut client::Latest, phase: c::ChipPhase) {
    let task = task_in(latest);
    task.chip.phase = phase.compact();
    let c::ChipPhaseFacts { phase: current, .. } = task.chip.details.as_mut();
    *current = phase;
}

pub fn changed_delivery(mut delivery: c::Delivery, long_words: u32) -> c::Delivery {
    match &mut delivery {
        c::Delivery::Settings(_) => unreachable!("temper does not watch settings"),
        c::Delivery::Me(me) => me.needs_total = me.needs_total.checked_add(ONE_NEED).expect("new need"),
        c::Delivery::Inbox(inbox) => {
            inbox.needs = List::with_capacity(EMPTY);
            inbox.updates = List::with_capacity(EMPTY);
            inbox.next = None;
        }
        c::Delivery::Tasks(tasks) => {
            tasks.rows = List::with_capacity(EMPTY);
            tasks.more = false;
        }
        c::Delivery::Task(task) => task.chip.title = document_text(b"changed", long_words),
        c::Delivery::Tree(tree) => tree.held_below = ONE_NEED,
        c::Delivery::RunState(run) => run.committed_turn = TURN.checked_add(ONE_NEED).expect("next turn"),
        c::Delivery::Project(_)
        | c::Delivery::Proposal(_)
        | c::Delivery::Chips(_)
        | c::Delivery::Deployment(_)
        | c::Delivery::Run(_)
        | c::Delivery::Terminal(_)
        | c::Delivery::Summary(_)
        | c::Delivery::Accounts(_) => panic!("fixture subject"),
    }
    delivery
}

pub fn offered(mut task: c::Task, acts: &[c::ActKind]) -> c::Task {
    task.acts = List::with_capacity(u32::try_from(acts.len()).expect("fixture offers fit"));
    for act in acts {
        task.acts
            .push(c::Offered { act: *act, admission: c::Admission::Allowed, effect: None })
            .expect("fixture offers");
    }
    task
}
pub fn chat_me(budget: u64, mut authority: c::AuthorityDocument, long_words: u32, text: u32) -> c::Me {
    let mut me = me(PARTY, long_words);
    authority.cut = false;
    authority.authority.delegation.depth = CHAT_ENTRIES;
    let mut charters = List::with_capacity(CHAT_ENTRIES);
    charters.push(1).expect("one charter");
    let project = me.projects.get_mut(0).expect("one project");
    project.creating = Some(c::Creating {
        within: c::CreateBounds {
            authority: Box::new(authority),
            pool_left: CHAT_CEILING,
            charters,
            procedures: List::with_capacity(EMPTY),
            latest: None,
            budget: CHAT_BUDGET,
            maximum_budget: CHAT_CEILING,
            maximum_deadline: None,
        },
        beyond: c::Beyond::Proposed { to: c::Recipient::Party(RECIPIENT) },
    });
    project.templates = List::with_capacity(CHAT_ENTRIES);
    project
        .templates
        .push(c::Template {
            cadence: None,
            name: Some(b"chat".as_slice().into()),
            resources: List::with_capacity(0),
            number: jig_client::shapes::CHAT,
            shown: document_text(b"chat", long_words),
            executor: c::TemplateExecutor::Charter(1),
            contract: c::TaskContractDocument::Report { words: text },
            shallower: CHAT_ENTRIES,
            budget: c::TemplateBudget::Amount(budget),
            deadline: c::TemplateDeadline::Span(CHAT_SPAN),
            tracked: None,
            flags: c::TaskFlags {
                ended_by: jig_client::contract::EndedBy::Result,
                conversation: true,
                listed: false,
                retention: c::Retention::Kept,
            },
            label: jig_client::shapes::CHAT,
            grace: Some(CHAT_SPAN),
            llm: None,
        })
        .expect("one template");
    me
}
pub fn proposal(proposer: c::Proposer, acts: List<c::Offered>, long_words: u32) -> c::ReadValue {
    c::ReadValue::Proposal(Box::new(c::Proposal {
        projects: List::with_capacity(0),
        key: c::ProposalKey { proposer, number: PROPOSAL },
        project: PROJECT,
        reason: document_text(b"more time", long_words),
        action: c::ProposalAction::Batch(List::with_capacity(EMPTY)),
        as_holder: true,
        waiting: c::ProposalWaiting { holder: c::HistoryHolder::Person(PARTY), since: Wall::EPOCH },
        funding: List::with_capacity(EMPTY),
        acts,
    }))
}
