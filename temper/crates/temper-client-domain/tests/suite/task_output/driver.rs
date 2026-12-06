use super::domain::{
    Limits,
    pages::{Request, task::Task, task_output::Output},
};
use jig_client::{Client, Down, Event, Handle, Readable, Readout, Told, UnlinkedRequest, Watchable, contract as c};
use skein_lib::{Env, List, Queue, Time, Token, Wall};

pub const TASK: u64 = 9;
pub const JOB: c::ChipExecutor = c::ChipExecutor::Job { kind: 3 };
pub const ATTEMPT: u64 = 2;
pub const PROCESS: u32 = 1;
const FIRST_HANDLE: u64 = 1;
const SEED: u64 = 11;

pub struct Page {
    pub task: Task,
    pub env: Env<Limits>,
    pub client: Client,
    pub watch: Token,
    pub out: Queue<Request>,
}

impl Page {
    pub fn open(limits: &Limits, task: c::Task) -> Self {
        let mut client = Client::unlinked(&limits.client, SEED).expect("client");
        let mut emitted = Queue::uncapped();
        for event in [
            Event::StartUnlinked { kept: List::with_capacity(0) },
            Event::SignIn { with: jig_client::With::Transport },
            Event::Up { up: jig_client::Up::Served { served: true } },
        ] {
            client.step_unlinked(Time::ZERO, Wall::EPOCH, event, &mut emitted);
        }
        let page = Task::new(TASK, FIRST_HANDLE, limits, &mut Queue::uncapped());
        client.step_unlinked(
            Time::ZERO,
            Wall::EPOCH,
            Event::Watch { handle: page.document, subject: Watchable::Jig(c::Subject::Task { task: TASK }) },
            &mut emitted,
        );
        let watch = task_watch(&emitted).expect("task watch");
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits };
        let mut this = Self { task: page, env, client, watch, out: Queue::uncapped() };
        this.changed(task);
        this
    }

    pub fn changed(&mut self, task: c::Task) {
        self.client.step_unlinked(
            self.env.now,
            Wall::EPOCH,
            Event::Up {
                up: jig_client::Up::Watched {
                    watch: self.watch,
                    event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(task))),
                },
            },
            &mut Queue::uncapped(),
        );
        self.told(Told::Changed { handle: self.task.document });
    }

    pub fn answer(&mut self, handle: Handle, page: Readout) {
        self.told(Told::Page { handle, page });
    }

    fn told(&mut self, told: Told) {
        let _owned = self.task.told(self.env.now, &self.client, told, &mut self.out);
    }

    pub fn state(&self) -> &Output {
        self.task.output.as_deref().expect("job output")
    }

    pub fn reads(&mut self) -> Box<[(Handle, c::Read)]> {
        let mut reads = List::with_capacity(self.out.len());
        while let Some(request) = self.out.pop() {
            if let Request::Client(Event::Read { handle, read: Readable::Jig(read) }) = request
                && let c::Read::Processes { .. } | c::Read::Output { .. } = read
            {
                reads.push((handle, read)).expect("reads fit");
            }
        }
        reads.into_boxed()
    }

    pub fn one_read(&mut self) -> (Handle, c::Read) {
        let mut reads = self.reads().into_iter();
        let read = reads.next().expect("one output read");
        assert!(reads.next().is_none(), "one output read at a time");
        read
    }
}

fn task_watch(emitted: &Queue<UnlinkedRequest>) -> Option<Token> {
    for request in emitted {
        if let UnlinkedRequest::Down {
            down: Down::Open { watch, subject: Watchable::Jig(c::Subject::Task { .. }), .. },
        } = request
        {
            return Some(*watch);
        }
    }
    None
}

pub fn document(
    limits: &Limits,
    executor: c::ChipExecutor,
    frontier: Option<c::OutputFrontier>,
    ended: bool,
) -> c::Task {
    let mut record = jig_client_test_records::task_record();
    record.chip = jig_client_test_records::owner_waiting_chip_record();
    let link =
        jig_client_protocol_link::Limits::new(limits.client.domain, limits.client.exchanges).expect("link limits");
    let mut task = jig_client_protocol_link::translate::documents::task(record, &link).expect("task document");
    task.chip.task = TASK;
    task.chip.executor = executor;
    let phase =
        if ended { c::ChipPhase::Ended } else { c::ChipPhase::Active(c::RunStage::Running { attempt: ATTEMPT }) };
    task.chip.phase = phase.compact();
    let c::ChipPhaseFacts { phase: facts, .. } = task.chip.details.as_mut();
    *facts = phase;
    task.output = frontier;
    task
}

pub fn frontier(process: u32, length: u64, ended: bool) -> c::OutputFrontier {
    c::OutputFrontier { attempt: ATTEMPT, process, length, ended }
}

pub fn place(attempt: u64, process: u32, length: u64, end: Option<c::OutputEnd>) -> c::OutputProcess {
    let limit = 16;
    let label = c::Text::new(Box::from(b"process".as_slice()), limit).expect("label fits");
    c::OutputProcess { attempt, process, label, started: Wall::EPOCH, length, gaps: 0, end }
}

pub fn cursor(position: u64) -> c::Cursor {
    let name = position.to_be_bytes();
    c::Cursor::new(Box::from(name), u32::try_from(name.len()).expect("cursor bytes fit")).expect("cursor")
}

fn named(value: Option<u64>) -> Option<c::Cursor> {
    let position = value?;
    Some(cursor(position))
}

pub fn list_read(after: Option<u64>) -> c::Read {
    c::Read::Processes { task: TASK, after: named(after) }
}

pub fn output_read(process: u32, from: c::OutputFrom) -> c::Read {
    c::Read::Output { task: TASK, attempt: ATTEMPT, process, from }
}

pub fn list_page(places: &[c::OutputProcess], after: Option<u64>, gone: bool) -> Readout {
    value(c::ReadValue::Processes(Box::new(c::ProcessPage { processes: list(places), after: named(after), gone })))
}

pub fn records_page(place: c::OutputProcess, records: &[c::OutputRecord], before: Option<u64>, after: u64) -> Readout {
    value(c::ReadValue::Output(Box::new(c::OutputPage {
        process: place,
        records: list(records),
        before: named(before),
        after: cursor(after),
    })))
}

fn value(value: c::ReadValue) -> Readout {
    Readout::Jig(c::ReadResult::Value(value))
}

pub fn list<T: Clone + core::fmt::Debug>(items: &[T]) -> List<T> {
    let mut list = List::with_capacity(u32::try_from(items.len()).expect("fixture size fits"));
    for item in items {
        list.push(item.clone()).expect("fixture fits");
    }
    list
}

pub fn chunk(at: u64, bytes: Box<[u8]>, runs: &[c::OutputRun]) -> c::OutputRecord {
    c::OutputRecord { at, part: c::OutputPart::Chunk(c::OutputChunk { bytes, runs: list(runs) }) }
}

pub fn gap(at: u64, bytes: u64) -> c::OutputRecord {
    c::OutputRecord { at, part: c::OutputPart::Gap(c::OutputGap { bytes }) }
}
