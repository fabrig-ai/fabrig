//! Conversation activity and its public reads and watches.
use super as f;
use crate::tests::printed as p;
use jig_client::{Down, UnlinkedRequest, contract as c};
use skein_lib::{Env, List, Queue, Time, Wall};
use temper_client_domain::pages::chat::Shown;
use temper_client_domain::{self as d, Address, Domain, Event};
use temper_client_protocol_wire::{self as wire, v1 as w};

pub(in crate::tests) const TASK: u64 = 2;
pub(in crate::tests) const DELEGATE: u64 = 7;
pub(in crate::tests) const ATTEMPT: u64 = 44;
const SIX_SECONDS: Wall = Wall::from_nanos(6_000_000_000);
pub(in crate::tests) const REQUEST: &[u8] = b"What landed overnight?";

pub(in crate::tests) fn text(bytes: &[u8]) -> c::Text {
    c::Text::new(bytes.into(), chat_limits().client.domain.long_text).unwrap()
}
pub(in crate::tests) fn line(position: u64, activity: c::Activity) -> c::DecodedActivityLine {
    c::DecodedActivityLine {
        source: Box::new(c::ActivityLine { task: TASK, position, at: Wall::EPOCH, line: activity }),
        decoded: None,
    }
}
pub(in crate::tests) fn words(by: c::Requester, bytes: &[u8]) -> c::DecodedActivityLine {
    line(1, c::Activity::Words { message: 1, by, kind: c::MessageKind::Words, words: text(bytes) })
}
pub(in crate::tests) fn heard(position: u64, from: u64, bytes: &[u8]) -> c::DecodedActivityLine {
    line(
        position,
        c::Activity::Heard(c::Word {
            number: position,
            from: c::Requester::Task(from),
            kind: c::MessageKind::Result(c::WordResult::Report),
            words: text(bytes),
            at: Wall::EPOCH,
            hits: 0,
            eligible: false,
        }),
    )
}
pub(in crate::tests) fn call(number: u64, tool: &[u8], input: &[u8], failed: bool) -> c::Block {
    c::Block::Call(c::Call {
        number,
        tool: text(tool),
        input: text(input),
        outcome: Some(text(b"denied\nprivate details")),
        failed,
        answer: None,
        objects: List::with_capacity(0),
        parts: List::with_capacity(0),
    })
}
pub(in crate::tests) fn turn(blocks: &[c::Block]) -> c::DecodedActivityLine {
    let mut turn = jig_client_protocol_link::translate::pages::activity_page(
        jig_client_test_records::decoded_activity_record(),
        link(),
    )
    .unwrap()
    .rows
    .swap_remove(0)
    .unwrap()
    .decoded
    .unwrap();
    let c::TurnRead::Decoded(ref mut value) = turn.turn else { unreachable!() };
    // These are ordinary conversation turns, not the wire fixture's ceiling case.
    value.used = c::Usage { input: 7_200, cached: 1_000, cache_written: 0, output: 20 };
    value.messages = List::from_boxed(Box::new([c::Message {
        speaker: c::Speaker::Assistant,
        blocks: List::from_boxed(blocks.into()),
    }]));
    turn.task = TASK;
    turn.name = c::TurnName { attempt: ATTEMPT, number: 1 };
    turn.at = SIX_SECONDS;
    let mut row = line(1, c::Activity::Turn { reply: 1, attempt: ATTEMPT, turn: 1, read: None });
    row.source.at = SIX_SECONDS;
    row.decoded = Some(turn);
    row
}
pub(in crate::tests) fn transcript(
    entries: Box<[crate::view::chat::Entry]>,
) -> Box<[crate::view::chat::TranscriptEntry]> {
    let mut keyed = List::uncapped();
    for (index, entry) in entries.into_iter().enumerate() {
        let key = skein_ui::Key { owner: crate::look::OWNER, kind: 0, a: u64::try_from(index).unwrap(), b: 0 };
        keyed.push(crate::view::chat::TranscriptEntry { key, entry, handed: Box::default() }).unwrap();
    }
    keyed.into_boxed()
}

pub(in crate::tests) fn chat_limits() -> d::Limits {
    let mut limits = f::limits();
    // The run watch carries the task address in its bounded raw input.
    limits.client.domain.text = 64;
    limits.client.domain.long_text = 2048;
    limits.client.domain.turn_text = 2048;
    limits
}
pub(in crate::tests) fn chat_event(root: &mut Domain, event: Event) -> Queue<d::Request> {
    chat_event_under(root, event, &chat_limits())
}

pub(in crate::tests) fn chat_event_under(root: &mut Domain, event: Event, limits: &d::Limits) -> Queue<d::Request> {
    let mut out = Queue::uncapped();
    d::step(root, &Env { now: Time::ZERO, wall: f::NOW, limits: *limits }, event, &mut out);
    out
}
fn link() -> &'static jig_client_protocol_link::Limits {
    static LINK: std::sync::OnceLock<jig_client_protocol_link::Limits> = std::sync::OnceLock::new();
    LINK.get_or_init(|| jig_client_protocol_link::Limits::new(chat_limits().client.domain, 8).unwrap())
}
pub(in crate::tests) fn task() -> c::Task {
    let mut task =
        jig_client_protocol_link::translate::documents::task(jig_client_test_records::task_record(), link()).unwrap();
    task.project = 1;
    task.chip.task = TASK;
    task.chip.title = c::DocumentText::complete(text(REQUEST));
    task.chip.executor = c::ChipExecutor::Agent { charter: 1, scope: None, kind: None };
    task.chip.details.phase = c::ChipPhase::Active(c::RunStage::Running { attempt: ATTEMPT });
    task.chip.phase = c::Phase::Active;
    task.chip.details.details.live_delegates = 0;
    task.requester = c::Requester::Person(73);
    task.result = None;
    task.run_wait = None;
    task.waits_on = c::WaitsOn::Nothing;
    task.delegates.clear();
    task.proposals.clear();
    task.flags.conversation = true;
    task.activity = 1;
    task.spec.specification.words = c::DocumentText::complete(text(REQUEST));
    task
}
pub(in crate::tests) fn delegate(number: u64, title: &[u8]) -> c::Task {
    let mut task = task();
    task.chip.task = number;
    task.chip.title = c::DocumentText::complete(text(title));
    task.requester = c::Requester::Task(TASK);
    task
}

pub(in crate::tests) fn goal_delegate(number: u64, title: &[u8], made: Wall) -> c::Task {
    let mut delegate = delegate(number, title);
    delegate.chip.phase = c::Phase::Running;
    delegate.chip.details.details.ending = None;
    delegate.chip.details.details.retry = None;
    delegate.hold = None;
    delegate.made = made;
    delegate.recipes = Some(c::WorkRecipes {
        name: b"goal".as_slice().into(),
        source: b"goal".as_slice().into(),
        revision: 1,
        shown: Box::default(),
    });
    delegate
}

pub(in crate::tests) fn cancelled_task() -> c::Task {
    let mut task = task();
    task.chip.details.phase = c::ChipPhase::Ended;
    task.chip.phase = c::Phase::Cancelled;
    task.result = Some(c::TaskResult::Ending(Box::new(c::ChipEnding::Cancelled {
        reason: c::DocumentText::complete(text(b"closed")),
        result: None,
        by: c::Requester::Person(73),
        at: Wall::EPOCH,
    })));
    task
}
pub(in crate::tests) enum CopyRead {
    Waiting,
    None,
    Held(Box<w::CopyAnswer>),
}

pub(in crate::tests) struct CopyFixture {
    pub read: CopyRead,
    pub home: Option<(&'static [u8], Option<&'static [u8]>)>,
    pub base: Option<Box<w::CopyChangesShown>>,
    pub turn: Option<Box<w::CopyChangesShown>>,
}

impl CopyFixture {
    pub fn new(read: CopyRead, home: Option<(&'static [u8], Option<&'static [u8]>)>) -> Self {
        Self { read, home, base: None, turn: None }
    }

    pub fn span(&self, since: w::CopySince) -> Option<&w::CopyChangesShown> {
        match since {
            w::CopySince::Base => self.base.as_deref(),
            w::CopySince::Turn => self.turn.as_deref(),
        }
    }
}

pub(in crate::tests) fn copy_changes_up(
    read: skein_lib::Token,
    request: &w::CopyChangesRead,
    shown: &w::CopyChangesShown,
) -> jig_client::Up {
    let mut result = shown.clone();
    if !request.diff
        && let w::CopyChangesShown::Changes(changes) = &mut result
    {
        changes.diff = Box::default();
        changes.diff_cut = None;
    }
    let record = w::Record::encode(&w::CopyChangesAnswer { result }, &w::CEILINGS).unwrap();
    jig_client::Up::ReadDone { read, result: jig_client::Readout::Family { family: wire::FORGE, record: Some(record) } }
}

#[expect(clippy::struct_excessive_bools, reason = "fixture flags independently supply chat, prompt and document facts")]
pub(in crate::tests) struct Input {
    pub(in crate::tests) proposal: bool,
    pub(in crate::tests) talk: bool,
    pub(in crate::tests) now: bool,
    pub(in crate::tests) weekly: bool,
    pub(in crate::tests) budgets: c::Budgets,
    pub(in crate::tests) task: Option<Box<c::Task>>,
    /// Documents to deliver for named delegates, in preference to the default fixture replies.
    pub(in crate::tests) delegates: Box<[c::Task]>,
    pub(in crate::tests) rows: Box<[c::DecodedActivityLine]>,
    /// An older page's rows, read after `rows` and reaching the history's start.
    pub(in crate::tests) earlier: Box<[c::DecodedActivityLine]>,
    pub(in crate::tests) writing: Option<&'static [u8]>,
    pub(in crate::tests) writing_call: Option<jig_client_protocol_wire::WritingCall>,
    pub(in crate::tests) current: Option<jig_client_protocol_wire::CurrentCall>,
    pub(in crate::tests) background: List<jig_client_protocol_wire::Background>,
    /// A current call delivered on the run text after the run state.
    pub(in crate::tests) streamed: Option<jig_client_protocol_wire::CurrentCall>,
    pub(in crate::tests) working: bool,
    pub(in crate::tests) older: bool,
    pub(in crate::tests) hold_activity: bool,
    pub(in crate::tests) shown: Option<Shown>,
    pub(in crate::tests) view_address: &'static [u8],
    pub(in crate::tests) question: bool,
    pub(in crate::tests) count_question: bool,
    pub(in crate::tests) session: bool,
    pub(in crate::tests) asking: bool,
    pub(in crate::tests) draft: bool,
    pub(in crate::tests) body: Option<&'static [u8]>,
    pub(in crate::tests) draft_title: Option<&'static [u8]>,
    pub(in crate::tests) goal: Option<bool>,
    pub(in crate::tests) home: Option<bool>,
    pub(in crate::tests) copy: Option<CopyFixture>,
    pub(in crate::tests) waiting: bool,
    /// Leave this delegate's watch unanswered.
    pub(in crate::tests) delegate_pending: Option<u64>,
}
impl Input {
    pub(in crate::tests) fn empty() -> Self {
        Self {
            proposal: false,
            talk: false,
            now: false,
            weekly: true,
            budgets: c::Budgets::On,
            task: None,
            delegates: Box::default(),
            rows: Box::default(),
            earlier: Box::default(),
            writing: None,
            writing_call: None,
            current: None,
            background: List::with_capacity(0),
            streamed: None,
            working: false,
            older: false,
            hold_activity: false,
            shown: None,
            view_address: p::ADDRESS,
            question: false,
            count_question: false,
            session: false,
            asking: false,
            draft: false,
            body: None,
            draft_title: None,
            goal: None,
            home: None,
            copy: None,
            waiting: false,
            delegate_pending: None,
        }
    }
}
pub(in crate::tests) fn current_call(
    tool: &[u8],
    input: &[u8],
    began: Option<Wall>,
) -> jig_client_protocol_wire::CurrentCall {
    let mut call = jig_client_test_records::current_call_record();
    call.tool = tool.into();
    call.input = input.into();
    if let Some(began) = began {
        call.began = Some(began.as_nanos());
    }
    call
}
fn question_entry() -> c::InboxEntry {
    c::InboxEntry {
        parts: List::with_capacity(0),
        card: None,
        reply: None,
        task: c::TaskLink::Stored { number: TASK, status: None },
        project: Some(1),
        object: c::InboxObject::Question { message: 1 },
        activity: Some(1),
        at: Some(f::NOW),
        bound: None,
        unread: None,
        cursor: c::InboxCursor::Inbox { task: TASK, object: c::InboxObject::Question { message: 1 }, at: Some(f::NOW) },
        projects: List::with_capacity(0),
    }
}
fn activity_page(input: &Input, before: Option<c::Cursor>, answered: &mut bool) -> c::ActivityPage {
    let earlier = !input.earlier.is_empty();
    // The older fixture names the same cursor again; an earlier page reaches the start.
    let more = input.older || (earlier && before.is_none());
    let rows = if before.is_some() {
        assert!((input.older || earlier) && *answered, "only an older fixture continues its first page");
        List::from_boxed(input.earlier.clone())
    } else {
        assert!(!*answered, "fixture requested its latest activity page twice");
        *answered = true;
        List::from_boxed(input.rows.clone())
    };
    c::ActivityPage {
        rows,
        cut: false,
        before: if more { Some(c::Cursor::new(b"older".as_slice().into(), 32).unwrap()) } else { None },
        after: None,
    }
}
fn activity_answer(read: skein_lib::Token, page: c::ActivityPage) -> jig_client::Up {
    jig_client::Up::ReadDone {
        read,
        result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(Box::new(page)))),
    }
}

#[expect(clippy::manual_map, reason = "the fixture uses the same explicit cursor choice as the page model")]
pub(in crate::tests) fn reply_activity(
    root: &mut Domain,
    read: skein_lib::Token,
    rows: Box<[c::DecodedActivityLine]>,
    before: Option<&[u8]>,
) -> Queue<d::Request> {
    let page = c::ActivityPage {
        rows: List::from_boxed(rows),
        cut: false,
        before: match before {
            Some(bytes) => Some(c::Cursor::new(bytes.into(), 32).unwrap()),
            None => None,
        },
        after: None,
    };
    chat_event(root, Event::Client { event: jig_client::Event::Up { up: activity_answer(read, page) } })
}

pub(in crate::tests) fn activity_read(mut out: Queue<d::Request>, cursor: &[u8]) -> skein_lib::Token {
    loop {
        if let d::Request::Unlinked {
            request:
                UnlinkedRequest::Down {
                    down: Down::Read { read, what: jig_client::Readable::Jig(c::Read::Activity { before, .. }) },
                },
        } = out.pop().expect("an older activity read")
        {
            assert_eq!(before.unwrap().value.bytes(), cursor);
            return read;
        }
    }
}

pub(in crate::tests) fn root(input: &Input) -> Domain {
    root_under(input, &chat_limits())
}

pub(in crate::tests) fn root_under(input: &Input, limits: &d::Limits) -> Domain {
    let (mut root, _) = root_watching(input, limits);
    if limits.opening == d::limits::Opening::Tail && !input.hold_activity && !input.earlier.is_empty() {
        let out = chat_event(&mut root, Event::Act { action: d::Action::Pages(d::pages::Act::Older) });
        reply_activity(&mut root, activity_read(out, b"older"), input.earlier.clone(), None);
    }
    root
}

pub(in crate::tests) struct Watches {
    pub activity: Option<skein_lib::Token>,
    pub delegate: Option<skein_lib::Token>,
    pub task: Option<skein_lib::Token>,
    pub run: Option<skein_lib::Token>,
    pub goal: Option<skein_lib::Token>,
    pub copy: Option<skein_lib::Token>,
    pub ended: Option<skein_lib::Token>,
    pub ways: Option<skein_lib::Token>,
}

#[expect(clippy::wildcard_enum_match_arm, reason = "the fixture answers its task, activity and run documents alone")]
#[expect(clippy::too_many_lines, reason = "the fixture answers chat and view reads through the root's events")]
#[expect(clippy::manual_map, reason = "the read answer uses an explicit match rather than a closure")]
#[expect(clippy::disallowed_methods, reason = "the fixture locates the chip for a delegate watch")]
pub(in crate::tests) fn root_watching(input: &Input, limits: &d::Limits) -> (Domain, Watches) {
    let env = Env { now: Time::ZERO, wall: f::NOW, limits: *limits };
    let mut root = d::unlinked(limits, f::SEED);
    root.enable_chat_thinking();
    let step = |root: &mut Domain, event| {
        let mut out = Queue::uncapped();
        d::step(root, &env, event, &mut out);
        out
    };
    step(&mut root, Event::Client { event: jig_client::Event::StartUnlinked { kept: List::with_capacity(0) } });
    step(
        &mut root,
        Event::LookKept { look: d::pages::terminal::Look { terminal: true, ..d::pages::terminal::Look::default() } },
    );
    if input.copy.is_some() || input.waiting {
        step(&mut root, Event::Launchpad);
    }
    let mut opened = step(
        &mut root,
        Event::Start {
            address: if input.talk { Address::Talk { project: 1, task: TASK } } else { Address::Chat { task: TASK } },
            kept: List::with_capacity(0),
            with: Some(jig_client::With::Transport),
        },
    );
    step(&mut root, Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Served { served: true } } });
    let mut out = Queue::uncapped();
    let project_name = match &input.copy {
        Some(copy) => match copy.home {
            Some((name, _branch)) => name,
            None => b"hello",
        },
        None => b"Hello",
    };
    let mut me = f::me(&[project_name]);
    me.budgets = input.budgets;
    if input.session || input.asking || input.draft {
        let mut template = crate::tests::foot::template(if input.session { 6 } else { 5 });
        template.executor = c::TemplateExecutor::Charter(if input.session { 12 } else { 1 });
        me.projects.get_mut(0).unwrap().templates = List::from_boxed(Box::new([template]));
    }
    let mut replies = step(
        &mut root,
        Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch: skein_lib::Token::new(0),
                    event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me))),
                },
            },
        },
    );
    while let Some(reply) = replies.pop() {
        out.push(reply);
    }
    while let Some(request) = opened.pop() {
        out.push(request);
    }
    let mut task = match &input.task {
        Some(task) => task.as_ref().clone(),
        None => task(),
    };
    task.activity = match input.rows.last() {
        Some(row) => row.source.position,
        None => 0,
    };
    if !input.working && task.result.is_none() && task.run_wait.is_none() {
        task.chip.details.phase = c::ChipPhase::Active(c::RunStage::Idle);
        if task.wait.is_none() {
            task.waits_on = c::WaitsOn::News;
        }
    }
    if input.session {
        task.chip.executor = c::ChipExecutor::Agent { charter: 12, scope: None, kind: None };
    }
    if input.question {
        task.waits_on =
            c::WaitsOn::Party { whom: c::Whom::Person(73), entries: 1, task: TASK, kind: c::WaitedFor::Question };
    }
    let mut run = jig_client_test_records::run_state_record();
    run.task = TASK;
    run.attempt = Some(ATTEMPT);
    run.committed_turn = 0;
    if input.writing.is_some() || input.writing_call.is_some() {
        let bytes = input.writing.unwrap_or_default();
        let mut writing = run_text(2);
        writing.through = u32::try_from(bytes.len()).unwrap();
        writing.text = bytes.into();
        writing.writing.clone_from(&input.writing_call);
        run.writing = Some(writing);
    }
    run.call.clone_from(&input.current);
    run.background.clone_from(&input.background);
    let run = jig_client_protocol_link::translate::live::run_state(run, link()).unwrap();
    let mut activity_answered = false;
    let mut watches = Watches {
        activity: None,
        delegate: None,
        task: None,
        run: None,
        goal: None,
        copy: None,
        ended: None,
        ways: None,
    };
    while let Some(request) = out.pop() {
        let up = match request {
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Read { read, what: jig_client::Readable::Jig(c::Read::Proposal { .. }) },
                    },
            } if input.proposal => {
                let mut proposal = jig_client_protocol_link::translate::objects::proposal(
                    jig_client_test_records::pending_proposal_record(),
                    link(),
                )
                .unwrap();
                proposal.project = 1;
                proposal.reason = c::DocumentText::complete(text(b"Use plain conditions"));
                proposal.acts = List::from_boxed(Box::new([c::Offered {
                    act: c::ActKind::Accept,
                    admission: c::Admission::Allowed,
                    effect: None,
                }]));
                Some(jig_client::Up::ReadDone {
                    read,
                    result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Proposal(Box::new(proposal)))),
                })
            }
            d::Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Open { watch, ref subject, .. } } }
                if input.waiting
                    && Some(subject) == d::pages::project_ways::watch(task.project, &limits.forge).as_ref() =>
            {
                watches.ways = Some(watch);
                None
            }
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down:
                            Down::Open {
                                watch,
                                subject: jig_client::Watchable::Jig(c::Subject::Tasks { ref query, .. }),
                                ..
                            },
                    },
            } if input.waiting
                && query.requester == Some(c::Requester::Task(TASK))
                && query.phase == Some(c::PhaseClass::Ended) =>
            {
                watches.ended = Some(watch);
                None
            }
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Open { watch, subject: jig_client::Watchable::Family { record, .. }, .. },
                    },
            } if input.talk => {
                let watching = wire::decode_watching(&record.bytes, &w::CEILINGS).unwrap();
                if let w::Watch::Findings(_) = &watching.watch {
                    let holder = w::Holder::Task(w::HolderTask { number: TASK });
                    let owner = w::AreaOwner::Task(w::AreaTask { number: TASK });
                    let areas = List::from_boxed(Box::new([w::AreaRow {
                        name: b"vsr-rs".as_slice().into(),
                        words: b"The port".as_slice().into(),
                        owner: Some(owner.clone()),
                        holder: Some(holder.clone()),
                    }]));
                    let value = w::Findings {
                        reds_owed: 0,
                        project: 1,
                        rows: List::with_capacity(0),
                        areas,
                        triager: if input.weekly { None } else { Some(owner) },
                        holder,
                        cut: false,
                        areas_from: None,
                        roles_from: None,
                    };
                    Some(jig_client::Up::FamilyDelivered {
                        watch,
                        record: jig_client::Family {
                            family: wire::FORGE,
                            version: wire::CLIENT_VERSION,
                            bytes: wire::findings(&value),
                        },
                        digest: [0; 32],
                    })
                } else {
                    None
                }
            }
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Read { read, what: jig_client::Readable::Jig(c::Read::Project { .. }) },
                    },
            } if input.talk => {
                let mut project = crate::tests::launchpad::team::project();
                if input.weekly {
                    project.current_period = Some(c::PoolLedger {
                        source: c::Funder::Period { project: 1, period: 1 },
                        parent: None,
                        numbers: c::Numbers { budget: 100, spent: 0, spent_below: 0, reserved: 0 },
                        left: 100,
                        began: Some(Wall::EPOCH),
                        next: Some(Wall::from_nanos(604_800_000_000_000)),
                        closed: false,
                    });
                }
                Some(jig_client::Up::ReadDone {
                    read,
                    result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Project(Box::new(project)))),
                })
            }
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Read { read, what: jig_client::Readable::Jig(c::Read::Notes { scope, .. }) },
                    },
            } if input.talk && (input.now || input.hold_activity) => {
                let mut page = crate::tests::launchpad::team::now(scope);
                if input.now {
                    let note = page.rows.get_mut(0).unwrap();
                    note.body = c::DocumentText::complete(text(
                        b"two landings behind; porting the witness catch-up check, waiting on the handoff fix",
                    ));
                    note.changed = Some(Wall::from_nanos(418 * 60_000_000_000));
                } else {
                    page.rows.clear();
                }
                Some(jig_client::Up::ReadDone {
                    read,
                    result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Notes(Box::new(page)))),
                })
            }
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Read { read, what: jig_client::Readable::Jig(c::Read::Notes { scope, .. }) },
                    },
            } if input.draft => Some(jig_client::Up::ReadDone {
                read,
                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Notes(Box::new(c::NotePage {
                    rows: List::from_boxed(Box::new([c::Note {
                        number: 1,
                        revision: c::Revision { value: 1 },
                        scope,
                        description: c::DocumentText::complete(text(input.draft_title.unwrap_or(b"Migration"))),
                        body: c::DocumentText::complete(text(input.body.unwrap_or(b"# Migration\nMove the cluster."))),
                        writer: c::NoteAuthor::Task { task: TASK, attempt: ATTEMPT },
                        tasks: List::with_capacity(0),
                        changed: None,
                        acts: List::with_capacity(0),
                        cut: false,
                    }])),
                    before: None,
                    after: None,
                    cut: false,
                })))),
            }),
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Open { watch, subject: jig_client::Watchable::Jig(c::Subject::Inbox { .. }), .. },
                    },
            } if input.question || input.count_question => Some(jig_client::Up::Watched {
                watch,
                event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(c::Inbox {
                    party: 73,
                    needs: if input.count_question {
                        List::from_boxed(Box::new([question_entry()]))
                    } else {
                        List::with_capacity(0)
                    },
                    updates: List::with_capacity(0),
                    next: None,
                    cached_needs: u32::from(input.count_question),
                    cached_updates: c::Count { value: 0, limited: false },
                    results_seen: 0,
                    updates_time_complete: true,
                    selection: None,
                }))),
            }),
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down:
                            Down::Open {
                                watch, subject: jig_client::Watchable::Jig(c::Subject::Task { task: TASK }), ..
                            },
                    },
            } => {
                watches.task = Some(watch);
                Some(jig_client::Up::Watched {
                    watch,
                    event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(task.clone()))),
                })
            }
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down:
                            Down::Open {
                                watch, subject: jig_client::Watchable::Jig(c::Subject::Task { task: child }), ..
                            },
                    },
            } if child != TASK => {
                if child == DELEGATE {
                    watches.delegate = Some(watch);
                }
                if input.delegate_pending == Some(child) {
                    continue;
                }
                let mut delegate = task.clone();
                if let Some(document) = input.delegates.iter().find(|task| task.chip.task == child) {
                    delegate = document.clone();
                } else if child == DELEGATE {
                    delegate.chip.task = DELEGATE;
                    delegate.chip.title = c::DocumentText::complete(text(b"Check the records"));
                } else if let Some(chip) = task.delegates.iter().find(|delegate| delegate.chip.task == child) {
                    delegate.chip = chip.chip.clone();
                } else {
                    continue;
                }
                delegate.delegates.clear();
                delegate.requester = c::Requester::Task(TASK);
                Some(jig_client::Up::Watched {
                    watch,
                    event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(delegate))),
                })
            }
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down:
                            Down::Open {
                                watch,
                                subject: jig_client::Watchable::Jig(c::Subject::Run { task: TASK, .. }),
                                ..
                            },
                    },
            } => {
                watches.run = Some(watch);
                Some(jig_client::Up::Watched {
                    watch,
                    event: c::WatchEvent::Delivered(c::Delivery::RunState(Box::new(run.clone()))),
                })
            }
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Read { read, what: jig_client::Readable::Jig(c::Read::Activity { before, .. }) },
                    },
            } => {
                if input.hold_activity {
                    assert!(watches.activity.replace(read).is_none());
                    None
                } else {
                    Some(activity_answer(read, activity_page(input, before, &mut activity_answered)))
                }
            }
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Read { read, what: jig_client::Readable::Jig(c::Read::Inbox { .. }) },
                    },
            } if input.question => Some(jig_client::Up::ReadDone {
                read,
                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Inbox(Box::new(c::InboxPage {
                    rows: List::from_boxed(Box::new([question_entry()])),
                    cut: false,
                    before: None,
                    after: None,
                    selection: None,
                })))),
            }),
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down:
                            Down::Read { read, what: jig_client::Readable::Jig(c::Read::Question { task: _, message }) },
                    },
            } if input.question => Some(jig_client::Up::ReadDone {
                read,
                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Question(Box::new(c::Question {
                    task: task.chip.clone(),
                    from: None,
                    message,
                    words: c::DocumentText::complete(text(
                        b"Which separator?\nChoice: Comma (recommended)\nChoice: Semicolon",
                    )),
                    since: f::NOW,
                    acts: List::from_boxed(Box::new([c::Offered {
                        act: c::ActKind::Answer,
                        admission: c::Admission::Allowed,
                        effect: None,
                    }])),
                    ending: None,
                })))),
            }),
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Open { watch, subject: jig_client::Watchable::Family { record, .. }, .. },
                    },
            } => {
                let bytes = match &wire::decode_watching(&record.bytes, &w::CEILINGS).unwrap().watch {
                    w::Watch::Forges if input.goal.is_some() || input.copy.is_some() || input.home.is_some() => {
                        wire::forges(&w::Forges {
                            playground_revision: 0,
                            forges: match &input.copy {
                                Some(copy) => copy_forges(copy),
                                None => f::goal_forges(input.home.unwrap_or(true)),
                            },
                            full: List::with_capacity(0),
                            linked: false,
                        })
                    }
                    w::Watch::Copy(subject) => {
                        assert_eq!(subject.task, TASK);
                        watches.copy = Some(watch);
                        let Some(copy) = &input.copy else { continue };
                        match &copy.read {
                            CopyRead::Waiting => continue,
                            CopyRead::None => Box::default(),
                            CopyRead::Held(copy) => w::Record::encode(copy.as_ref(), &w::CEILINGS).unwrap(),
                        }
                    }
                    w::Watch::Dismissed if input.goal.is_some() => {
                        let mut dismissed = List::with_capacity(wire::DISMISSED);
                        if input.goal == Some(true) {
                            dismissed
                                .push(w::PersonFact::GoalFrom(w::GoalFrom { project: 1, chat: TASK, goal: 25, at: 1 }))
                                .unwrap();
                        }
                        wire::dismissals(&w::Dismissals { dismissed })
                    }
                    _ => continue,
                };
                Some(jig_client::Up::FamilyDelivered {
                    watch,
                    record: jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
                    digest: [0; 32],
                })
            }
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Open { watch, subject: jig_client::Watchable::Jig(c::Subject::Chips { .. }), .. },
                    },
            } if input.goal == Some(true) => {
                watches.goal = Some(watch);
                Some(jig_client::Up::Watched {
                    watch,
                    event: c::WatchEvent::Delivered(c::Delivery::Chips(List::from_boxed(Box::new([f::goal_chip(
                        task.chip.clone(),
                    )])))),
                })
            }
            d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down { down: Down::Read { read, what: jig_client::Readable::Family { record, .. } } },
            } => {
                let reading = wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap();
                if let w::Read::View(view) = &reading.read {
                    assert_eq!(view.address.as_ref(), input.view_address);
                    let result = match &input.shown {
                        None | Some(Shown::Asking) => None,
                        Some(Shown::Failed) => {
                            Some(jig_client::Readout::Jig(c::ReadResult::None(c::ReadNone::Refused)))
                        }
                        Some(Shown::Drawn(view)) => {
                            let answer = w::ViewAnswer { view: *view.clone() };
                            Some(jig_client::Readout::Family {
                                family: wire::FORGE,
                                record: Some(wire::view_answer(&answer)),
                            })
                        }
                    };
                    match result {
                        Some(result) => Some(jig_client::Up::ReadDone { read, result }),
                        None => None,
                    }
                } else if let w::Read::CopyChanges(request) = &reading.read {
                    let Some(copy) = &input.copy else { continue };
                    let Some(shown) = copy.span(request.since.clone()) else { continue };
                    Some(copy_changes_up(read, request, shown))
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some(up) = up {
            let mut replies = step(&mut root, Event::Client { event: jig_client::Event::Up { up } });
            while let Some(reply) = replies.pop() {
                out.push(reply);
            }
        }
    }
    if let Some(call) = &input.streamed {
        let number = if input.writing.is_some() || input.writing_call.is_some() { 2 } else { 1 };
        let mut writing = run_text(number);
        let through = input.writing.map_or(0, |bytes| u32::try_from(bytes.len()).unwrap());
        writing.from = through;
        writing.through = through;
        writing.call = Some(jig_client_protocol_wire::LiveCall::Raw(jig_client_protocol_wire::LiveCallRaw {
            value: call.clone(),
        }));
        step(&mut root, streamed_text(watches.run.expect("run watch opened"), writing));
    }
    (root, watches)
}

pub(in crate::tests) fn run_text(number: u32) -> jig_client_protocol_wire::RunText {
    let mut writing = jig_client_test_records::run_text_record();
    writing.attempt = ATTEMPT;
    writing.turn = jig_client_protocol_wire::ProvisionalTurnName { attempt: ATTEMPT, number, retry: 0 };
    writing.from = 0;
    writing.through = 0;
    writing
}

pub(in crate::tests) fn run_state_event(
    watch: skein_lib::Token,
    call: Option<jig_client_protocol_wire::CurrentCall>,
) -> Event {
    let mut run = jig_client_test_records::run_state_record();
    run.task = TASK;
    run.attempt = Some(ATTEMPT);
    run.committed_turn = 0;
    run.call = call;
    let run = jig_client_protocol_link::translate::live::run_state(run, link()).unwrap();
    Event::Client {
        event: jig_client::Event::Up {
            up: jig_client::Up::Watched {
                watch,
                event: c::WatchEvent::Delivered(c::Delivery::RunState(Box::new(run))),
            },
        },
    }
}

pub(in crate::tests) fn streamed_text(watch: skein_lib::Token, writing: jig_client_protocol_wire::RunText) -> Event {
    let text = jig_client_protocol_link::translate::live::run_text(writing, link()).unwrap();
    Event::Client {
        event: jig_client::Event::Up {
            up: jig_client::Up::Watched { watch, event: c::WatchEvent::Delivered(c::Delivery::Run(Box::new(text))) },
        },
    }
}

#[expect(clippy::manual_map, reason = "the fixture keeps the optional branch without a closure")]
fn copy_forges(copy: &CopyFixture) -> List<w::ForgeRow> {
    let mut rows = f::goal_forges(copy.home.is_some());
    if let Some((name, branch)) = copy.home {
        let home = rows.get_mut(0).unwrap().repositories.get_mut(0).unwrap();
        home.name = name.into();
        home.landing = match branch {
            Some(branch) => Some(branch.into()),
            None => None,
        };
    }
    rows
}
