//! Drive the detail through a Jig client with a scripted transport.
use super::{RowClock, State, TaskDetail};
use crate::{
    pages::{Request, task::ReadEnd},
    tests::fixtures::{self, PROJECT, SEED, chat as f},
};
use jig_client::{Client, Down, Event, Readable, Readout, Told, UnlinkedRequest, Up, Watchable, contract as c};
use skein_lib::{Duration, List, Queue, Time, Token, Wall};

const TASK: u64 = f::TASK;
const JOB_KIND: u32 = 8;
// The longest fixture text is "worker failed".
const SHORT_TEXT_BYTES: u32 = 13;
const OTHER_PROJECT: u32 = 26;
const OTHER_TASK: u64 = 27;
const EARLIER: u64 = 2;
const TAIL: u64 = 3;
const NEW_TAIL: u64 = 4;
const FIRST_HANDLE: u64 = 100;

struct World {
    client: Client,
    detail: Option<TaskDetail>,
    effects: Queue<Request>,
    transport: Queue<Down>,
    now: Time,
    next: u64,
}

impl World {
    fn open() -> (Self, Token) {
        let mut client = Client::unlinked(&fixtures::limits().client, SEED).expect("client limits");
        let mut startup = Queue::uncapped();
        for event in [
            Event::StartUnlinked { kept: List::with_capacity(0) },
            Event::SignIn { with: jig_client::With::Transport },
            Event::Up { up: Up::Served { served: true } },
        ] {
            client.step_unlinked(Time::ZERO, Wall::EPOCH, event, &mut startup);
        }
        let mut world = Self {
            client,
            detail: None,
            effects: Queue::uncapped(),
            transport: Queue::uncapped(),
            now: Time::ZERO,
            next: FIRST_HANDLE,
        };
        let watch = world.select();
        (world, watch)
    }

    fn reading_agent() -> (Self, Token, Token) {
        let (mut world, watch) = Self::open();
        world.deliver(watch, agent(TAIL));
        let read = world.read(tail());
        (world, watch, read)
    }

    fn reading_job_ending() -> (Self, Token, c::Task) {
        let (mut world, watch) = Self::open();
        let live = job();
        world.deliver(watch, live.clone());
        let list = world.read(processes());
        world.end(watch, c::WatchEnd::SubjectEnded);
        let read = world.read(c::Read::Task { task: TASK });
        world.answer(list, empty_processes());
        let list = world.read(processes());
        world.answer(list, empty_processes());
        (world, read, live)
    }

    fn select(&mut self) -> Token {
        self.detail = Some(TaskDetail::open(PROJECT, TASK, &mut self.next, &fixtures::limits(), &mut self.effects));
        self.drive();
        let Some(Down::Open { watch, subject, holds }) = self.transport.pop() else { panic!("expected a task watch") };
        assert_eq!(subject, Watchable::Jig(c::Subject::Task { task: TASK }));
        assert_eq!(holds, None);
        self.quiet();
        watch
    }

    fn leave(&mut self) {
        self.detail.take().expect("selected detail").leave(&mut self.effects);
        self.drive();
    }

    fn detail(&self) -> &TaskDetail {
        self.detail.as_ref().expect("selected detail")
    }

    fn earlier(&mut self) {
        self.detail.as_mut().expect("selected detail").earlier(&mut self.effects);
        self.drive();
    }

    fn fire(&mut self, now: Time) {
        self.now = now;
        self.detail.as_mut().expect("selected detail").fire(now, &mut self.effects);
        self.drive();
    }

    fn tell(&mut self, told: Told) -> bool {
        let handled = self.detail.as_mut().expect("selected detail").told(
            RowClock::new(Wall::EPOCH, self.now),
            self.now,
            &self.client,
            told,
            &mut self.next,
            &mut self.effects,
        );
        self.drive();
        handled
    }

    fn drive(&mut self) {
        while let Some(effect) = self.effects.pop() {
            let Request::Client(event) = effect else { panic!("detail owns client effects only") };
            if let Some(told) = self.step(event) {
                assert!(self.detail.as_mut().expect("selected detail").told(
                    RowClock::new(Wall::EPOCH, self.now),
                    self.now,
                    &self.client,
                    told,
                    &mut self.next,
                    &mut self.effects
                ));
            }
        }
    }

    fn step(&mut self, event: Event) -> Option<Told> {
        let mut requests = Queue::uncapped();
        self.client.step_unlinked(self.now, Wall::EPOCH, event, &mut requests);
        let mut notification = None;
        while let Some(request) = requests.pop() {
            match request {
                UnlinkedRequest::Down { down } => self.transport.push(down),
                UnlinkedRequest::Told { told } => assert!(notification.replace(told).is_none()),
                UnlinkedRequest::ApprovalAct(_)
                | UnlinkedRequest::Authorized(_)
                | UnlinkedRequest::Approval(_)
                | UnlinkedRequest::AskedLink(_)
                | UnlinkedRequest::SignOut => panic!("unexpected client output: {request:?}"),
            }
        }
        notification
    }

    fn deliver(&mut self, watch: Token, task: c::Task) {
        let event = c::WatchEvent::Document { value: c::Delivery::Task(Box::new(task)), digest: [0; 32] };
        self.up(Up::Watched { watch, event });
    }

    fn end(&mut self, watch: Token, end: c::WatchEnd) {
        self.up(Up::WatchEnded { watch, end });
    }

    fn answer(&mut self, read: Token, result: Readout) {
        self.up(Up::ReadDone { read, result });
    }

    fn up(&mut self, up: Up) {
        let told = self.step(Event::Up { up }).expect("one notification from the client");
        assert!(self.tell(told));
    }

    fn read(&mut self, expected: c::Read) -> Token {
        let Some(Down::Read { read, what }) = self.transport.pop() else { panic!("expected {expected:?} read") };
        assert_eq!(what, Readable::Jig(expected));
        self.quiet();
        read
    }

    fn quiet(&mut self) {
        let unexpected = self.transport.pop();
        assert_eq!(unexpected, None, "no other watch, read or close");
    }
}

fn agent(activity: u64) -> c::Task {
    let mut task = f::task();
    task.activity = activity;
    task
}

fn job() -> c::Task {
    let mut task = agent(TAIL);
    task.chip.executor = c::ChipExecutor::Job { kind: JOB_KIND };
    task.chip.details.details.executor = c::Executor::Job { kind: JOB_KIND };
    task.result_contract = c::TaskContractDocument::Job { bytes: 0 };
    task
}

fn person(address: c::PersonAddress) -> c::Task {
    let mut task = agent(TAIL);
    task.chip.executor = match address {
        c::PersonAddress::Party(party) => c::ChipExecutor::Party { party },
        c::PersonAddress::Role(role) => c::ChipExecutor::Role { project: PROJECT, role },
    };
    task.chip.details.details.executor = c::Executor::Person(address);
    task.result_contract = c::TaskContractDocument::Report { words: SHORT_TEXT_BYTES };
    task.spec.specification.words = f::document_text(b"Tell me why");
    task.result = None;
    task
}

fn text_read(field: c::TaskTextField, from: u64) -> c::Read {
    c::Read::TaskText { task: TASK, field, from }
}

fn text_page(field: c::TaskTextField, from: u64, total: u64, next: Option<u64>, bytes: &[u8]) -> Readout {
    value(c::ReadValue::TaskText(Box::new(c::TaskText { task: TASK, field, from, total, next, text: text(bytes) })))
}

fn value(value: c::ReadValue) -> Readout {
    Readout::Jig(c::ReadResult::Value(value))
}

fn no_value(why: c::ReadNone) -> Readout {
    Readout::Jig(c::ReadResult::None(why))
}

fn older_cursor() -> c::Cursor {
    c::Cursor::new(Box::from(b"older".as_slice()), 5).expect("five bytes of opaque cursor")
}

fn tail() -> c::Read {
    c::Read::Activity { task: TASK, before: None, thinking: true }
}

fn processes() -> c::Read {
    c::Read::Processes { task: TASK, after: None }
}

fn empty_processes() -> Readout {
    value(c::ReadValue::Processes(Box::new(c::ProcessPage {
        processes: List::with_capacity(0),
        after: None,
        gone: false,
    })))
}

fn activity(positions: &[u64], before: Option<c::Cursor>) -> Readout {
    let mut rows = List::with_capacity(u32::try_from(positions.len()).expect("fixture row count"));
    for &position in positions {
        let number = u32::try_from(position).expect("fixture turn number");
        rows.push(c::DecodedActivityLine {
            source: Box::new(c::ActivityLine {
                task: TASK,
                position,
                at: fixtures::NOW,
                line: c::Activity::Turn { reply: position, attempt: f::ATTEMPT, turn: number, read: None },
            }),
            decoded: Some(c::ArchivedTurn {
                task: TASK,
                name: c::TurnName { attempt: f::ATTEMPT, number },
                cumulative: 0,
                read: None,
                at: fixtures::NOW,
                turn: c::TurnRead::Decoded(c::Turn {
                    context_reference: None,
                    messages: List::from_boxed(Box::new([c::Message {
                        speaker: c::Speaker::Assistant,
                        blocks: List::from_boxed(Box::new([c::Block::Call(c::Call {
                            number: position,
                            tool: text(b"read"),
                            input: text(b"design.md"),
                            outcome: Some(text(b"missing")),
                            failed: true,
                            answer: None,
                            objects: List::with_capacity(0),
                            parts: List::with_capacity(0),
                        })])),
                    }])),
                    kind: c::TurnKind::Ordinary,
                    used: c::Usage { input: 0, output: 0, cached: 0, cache_written: 0 },
                    spent: 0,
                    read_through: None,
                    cut: false,
                    llm: None,
                }),
            }),
        })
        .expect("fixture page rows");
    }
    value(c::ReadValue::Activity(Box::new(c::ActivityPage { cut: false, rows, before, after: None })))
}

fn text(bytes: &[u8]) -> c::Text {
    c::Text::new(bytes.into(), SHORT_TEXT_BYTES).expect("short fixture text")
}

fn call_numbers(detail: &TaskDetail) -> Box<[u64]> {
    let thread = detail.thread().expect("agent thread");
    let mut calls = List::uncapped();
    for row in &thread.lines.rows {
        let turn = row.decoded.as_ref().expect("committed turn").turn.decoded().expect("decoded turn");
        for message in &turn.messages {
            for block in &message.blocks {
                let c::Block::Call(call) = block else { panic!("fixture call") };
                calls.push(call.number).expect("one per turn");
            }
        }
    }
    calls.into_boxed()
}

#[test]
fn agent_reads_tail_then_earlier_committed_calls_even_after_retry() {
    let (mut world, _, read) = World::reading_agent();
    let read = retry_activity(&mut world, read, tail());
    world.answer(read, activity(&[TAIL], Some(older_cursor())));
    world.earlier();
    let earlier = c::Read::Activity { task: TASK, before: Some(older_cursor()), thinking: true };
    let read = world.read(earlier.clone());
    let read = retry_activity(&mut world, read, earlier);
    let continuation = c::Cursor::new(Box::from(b"next".as_slice()), 4).expect("continued cursor");
    world.answer(read, activity(&[], Some(continuation.clone())));
    let read = world.read(c::Read::Activity { task: TASK, before: Some(continuation), thinking: true });
    world.answer(read, activity(&[EARLIER], None));
    assert_eq!(&*call_numbers(world.detail()), &[TAIL, EARLIER]);
    assert!(world.detail().thread().unwrap().live.is_empty());
    world.quiet();
}

fn retry_activity(world: &mut World, read: Token, expected: c::Read) -> Token {
    world.answer(read, no_value(c::ReadNone::Busy));
    let at = world.now.saturating_add(Duration::from_secs(1));
    assert_eq!(world.detail().next_deadline(), Some(at));
    world.quiet();
    world.fire(at);
    world.read(expected)
}

#[test]
fn opening_chat_or_the_full_task_does_not_select_thinking() {
    let limits = fixtures::limits();
    let mut out = Queue::uncapped();
    super::super::chat::Chat::new(TASK, FIRST_HANDLE, &limits, &mut out);
    assert_ordinary_activity(&mut out);
    super::super::task::Task::new(TASK, FIRST_HANDLE, &limits, &mut out);
    assert_ordinary_activity(&mut out);
}

fn assert_ordinary_activity(out: &mut Queue<Request>) {
    let mut seen = false;
    while let Some(request) = out.pop() {
        if let Request::Client(Event::Read { read, .. }) = request {
            assert!(!seen, "only the opening read");
            assert_eq!(read, Readable::Jig(c::Read::Activity { task: TASK, before: None, thinking: false }));
            seen = true;
        }
    }
    assert!(seen, "opens activity");
}

#[test]
fn document_activity_advances_the_held_tail() {
    let (mut world, watch, read) = World::reading_agent();
    world.answer(read, activity(&[TAIL], None));
    world.deliver(watch, agent(NEW_TAIL));
    let read = world.read(tail());
    world.answer(read, activity(&[NEW_TAIL, TAIL], None));
    assert_eq!(&*call_numbers(world.detail()), &[NEW_TAIL, TAIL]);
    world.quiet();
}

#[test]
fn job_keeps_facts_without_opening_a_thread() {
    let (mut world, watch) = World::open();
    let job = job();
    world.deliver(watch, job.clone());
    world.read(processes());
    world.earlier();
    assert_eq!(world.detail().state(), State::Live);
    assert_eq!(world.detail().task(), Some(&job));
    assert!(world.detail().thread().is_none());
    world.quiet();
}

#[test]
fn subject_end_keeps_facts_until_joined_result_arrives() {
    let (mut world, read, live) = World::reading_job_ending();
    assert_eq!(world.detail().state(), State::ReadingEnd);
    assert_eq!(world.detail().task(), Some(&live));

    let mut ended = live;
    f::phase(&mut ended, c::ChipPhase::Ended);
    let result = Box::new(c::Result {
        task: ended.chip.clone(),
        ending: c::Ending::Failed { reason: Some(text(b"worker failed")) },
        value: None,
        at: Some(fixtures::NOW),
        details: None,
        acts: List::with_capacity(0),
    });
    world.answer(
        read,
        value(c::ReadValue::Ended(Box::new(c::Ended {
            key: c::ObjectKey::Task(TASK),
            value: c::EndedValue::Task { document: Box::new(ended), result: result.clone() },
            at: Some(fixtures::NOW),
            by: None,
        }))),
    );
    assert_eq!(world.detail().state(), State::Ended);
    assert_eq!(world.detail().task().unwrap().result, Some(c::TaskResult::Document(result)));
    world.quiet();
}

#[test]
fn no_retained_job_result_is_not_an_outcome() {
    let (mut world, read, live) = World::reading_job_ending();
    world.answer(read, no_value(c::ReadNone::Gone));
    assert_eq!(world.detail().state(), State::EndUnavailable);
    assert_eq!(world.detail().task(), Some(&live));
    world.quiet();
}

#[test]
fn watch_refusal_clears_previously_authorized_facts_and_calls() {
    let (mut world, watch, _) = World::reading_agent();
    world.end(watch, c::WatchEnd::NotAllowed);
    assert_eq!(world.detail().state(), State::Unavailable(ReadEnd::NotAllowed));
    assert!(world.detail().task().is_none());
    assert!(world.detail().thread().is_none());
    world.quiet();
}

#[test]
fn watched_document_must_match_selection_and_census() {
    let mut wrong_project = person(c::PersonAddress::Party(fixtures::PARTY));
    wrong_project.project = OTHER_PROJECT;
    wrong_project.chip.details.details.project = OTHER_PROJECT;
    let mut wrong_task = agent(TAIL);
    wrong_task.chip.task = OTHER_TASK;
    let mut procedure = agent(TAIL);
    procedure.chip.executor = c::ChipExecutor::Procedure { connector: 1, kind: JOB_KIND };
    for rejected in [wrong_project, wrong_task, procedure] {
        let (mut world, watch) = World::open();
        world.deliver(watch, rejected);
        assert_eq!(world.detail().state(), State::Unavailable(ReadEnd::NotAllowed));
        assert!(world.detail().task().is_none());
        assert!(world.detail().thread().is_none());
        assert_eq!(world.transport.pop(), Some(Down::Close { watch }));
        world.quiet();
    }
}

#[test]
fn person_tasks_only_read_the_document_and_ending() {
    let party = c::PersonAddress::Party(fixtures::PARTY);
    let role = c::PersonAddress::Role(7);
    for (address, ending, answered) in [
        (party, c::ChipEnding::Done(c::ResultValue::Report(f::document_text(b"Then yes"))), true),
        (role, c::ChipEnding::Failed(f::document_text(b"closed")), false),
    ] {
        let (mut world, watch) = World::open();
        let mut task = person(address);
        world.deliver(watch, task.clone());
        assert_eq!(world.detail().state(), State::Live);
        assert!(world.detail().thread().is_none());
        assert!(world.detail().output().is_none());
        world.earlier();
        world.quiet();
        let minute = Time::ZERO.saturating_add(Duration::from_secs(60));
        assert_eq!(world.detail().next_deadline(), Some(minute));
        world.fire(minute);
        assert_eq!(world.detail().next_deadline(), Some(minute.saturating_add(Duration::from_secs(60))));
        world.quiet();
        world.end(watch, c::WatchEnd::SubjectEnded);
        let retained = world.read(c::Read::Task { task: TASK });
        assert_eq!(world.detail().state(), State::ReadingEnd);
        f::phase(&mut task, c::ChipPhase::Ended);
        task.chip.details.details.ending = Some(ending);
        world.answer(retained, value(c::ReadValue::Task(Box::new(task))));
        let result = world.read(c::Read::Result { task: TASK });
        world.answer(result, no_value(c::ReadNone::Gone));
        assert_eq!(world.detail().state(), State::Ended);
        assert_eq!(world.detail().person_answer().is_some(), answered);
        assert_eq!(world.detail().next_deadline(), None);
        world.quiet();
    }
}

#[test]
fn person_task_reads_cut_specification_to_its_end_and_joins_only_current_revision() {
    let (mut world, watch) = World::open();
    let mut task = person(c::PersonAddress::Party(fixtures::PARTY));
    task.spec.specification.words.cut = true;
    let field = c::TaskTextField::Specification;
    world.deliver(watch, task.clone());
    let old = world.read(text_read(field, 0));
    assert_eq!(world.detail().person_words(), None);
    let old =
        world.step(Event::Up { up: Up::ReadDone { read: old, result: text_page(field, 0, 3, None, b"old") } }).unwrap();
    task.spec_revision.value += 1;
    world.deliver(watch, task);
    let first = world.read(text_read(field, 0));
    assert!(!world.tell(old));
    world.answer(first, text_page(field, 0, 15, Some(11), b"Tell me why"));
    let rest = world.read(text_read(field, 11));
    assert_eq!(world.detail().person_words(), None);
    world.answer(rest, text_page(field, 11, 15, None, b" now"));
    assert_eq!(world.detail().person_words(), Some(b"Tell me why now".as_slice()));
    world.quiet();
}

#[test]
fn retained_read_cannot_authorize_another_project() {
    let (mut world, watch) = World::open();
    world.end(watch, c::WatchEnd::Unknown);
    let read = world.read(c::Read::Task { task: TASK });
    let mut other = job();
    other.project = OTHER_PROJECT;
    other.chip.details.details.project = OTHER_PROJECT;
    world.answer(read, value(c::ReadValue::Task(Box::new(other))));
    assert_eq!(world.detail().state(), State::Unavailable(ReadEnd::NotAllowed));
    assert!(world.detail().task().is_none());
    world.quiet();
}

#[test]
fn queued_page_for_retired_handle_cannot_fill_reopened_detail() {
    let (mut world, watch, read) = World::reading_agent();
    let queued = world.step(Event::Up { up: Up::ReadDone { read, result: activity(&[TAIL], None) } }).unwrap();
    world.leave();
    assert_eq!(world.transport.pop(), Some(Down::Close { watch }));
    let watch = world.select();
    world.deliver(watch, agent(TAIL));
    world.read(tail());
    assert!(!world.tell(queued));
    assert!(world.detail().thread().unwrap().lines.rows.is_empty());
    world.quiet();
}

#[test]
fn busy_end_read_retries_without_another_delivery() {
    let (mut world, first, _) = World::reading_job_ending();
    let request = c::Read::Task { task: TASK };
    world.answer(first, no_value(c::ReadNone::Busy));
    let at = Time::ZERO.saturating_add(Duration::from_secs(1));
    assert_eq!(world.detail().next_deadline(), Some(at));
    world.fire(at);
    let retry = world.read(request);
    world.answer(retry, no_value(c::ReadNone::Gone));
    assert_eq!(world.detail().next_deadline(), None);
}

#[test]
fn ended_watch_keeps_the_outcome_it_already_supplied() {
    let (mut world, watch) = World::open();
    let mut ended = job();
    f::phase(&mut ended, c::ChipPhase::Ended);
    ended.chip.details.details.ending = Some(c::ChipEnding::Failed(f::document_text(b"worker failed")));
    world.deliver(watch, ended.clone());
    world.read(processes());
    world.end(watch, c::WatchEnd::SubjectEnded);
    assert_eq!(world.detail().state(), State::Ended);
    assert_eq!(world.detail().task(), Some(&ended));
    world.quiet();
}

#[test]
fn leaving_cancels_both_end_and_activity_reads() {
    let (mut world, watch, activity_read) = World::reading_agent();
    world.end(watch, c::WatchEnd::SubjectEnded);
    let end_read = world.read(c::Read::Task { task: TASK });
    world.leave();
    for (read, result) in [(activity_read, activity(&[TAIL], None)), (end_read, no_value(c::ReadNone::Gone))] {
        assert_eq!(world.step(Event::Up { up: Up::ReadDone { read, result } }), None);
    }
    world.quiet();
}
