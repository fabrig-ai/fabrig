use crate::*;
use alloc::boxed::Box;
use skein_lib::{Duration, Env, List, Queue, Time, Token, Wall};
pub(crate) const ME: Handle = Handle { asker: Asker::JIG, number: 1 };
pub(crate) const TASK: Handle = Handle { asker: Asker::JIG, number: 2 };
pub(crate) const RUN: Handle = Handle { asker: Asker::JIG, number: 4 };
pub(crate) const RUN_ATTEMPT: u64 = 1;
pub(crate) const FIRST_TURN: u32 = 1;
pub(crate) const NEXT_TURN: u32 = 2;
pub(crate) const FIRST_RETRY: u32 = 0;
pub(crate) const NEXT_RETRY: u32 = 1;
pub(crate) const PAGE: Handle = Handle { asker: Asker::JIG, number: 3 };
pub(crate) const PROJECT: u32 = 1;
pub(crate) const OTHER: Handle = Handle { asker: Asker::JIG, number: 5 };
pub(crate) const SUBJECT_TASK: u64 = 9;
pub(crate) const OTHER_SUBJECT: u64 = 10;
pub(crate) const INITIAL_TASK_WATCH: Token = Token::new(2);
// The receiving fixture has four request places; a full engine reports this count and expiry.
pub(crate) const FULL_HELD: u32 = 4;
pub(crate) const FULL_ROOM: Wall = Wall::from_nanos(120_000_000_000);
pub(crate) fn limits() -> Limits {
    Limits {
        owners: &[
            Spoken { family: 19, version: 1, layout: [1; 32] },
            Spoken { family: 1, version: 1, layout: [1; 32] },
        ],
        // tests/client/src/test.rs:70-77, the concrete world's table profile.
        requests: skein_lib::RequestLimits {
            requests: 4,
            bytes: 65536,
            out: 16,
            first: Duration::from_millis(10),
            most: Duration::from_millis(80),
            margin: Duration::from_secs(1),
        },
        ask_bytes: 16384,
        rows: 2,
        segments: 4,
        text: 32,
        long_text: 32,
        turn_text: 32,
        projects: 2,
        fields: 4,
        delegates: 2,
        records: 2,
        kept: 4,
        parts: 8,
        authority: 8,
        accounts: AccountCounts { accounts: 8, sources: 8, sign_ins: 8 },
        heartbeat: Duration::from_millis(100),
        handles: 8,
        turn_bytes: 32,        // tests/client/src/test.rs:42
        reads: 8,              // tests/client/src/test.rs:32
        watches: 8,            // tests/client/src/test.rs:23
        document_bytes: 65536, // tests/client/src/test.rs:38
        backoff: Backoff {
            // tests/client/src/test.rs:51-54
            first: Duration::from_millis(10),
            most: Duration::from_millis(80),
        },
    }
}
pub(crate) fn task(task: u64) -> Watchable {
    Watchable::Jig(contract::Subject::Task { task })
}
pub(crate) fn delivery(task: u64) -> Up {
    Up::Watched { watch: INITIAL_TASK_WATCH, event: contract::WatchEvent::Delivered(task_document(task)) }
}
pub(crate) fn task_document(task: u64) -> contract::Delivery {
    contract::Delivery::Task(Box::new(document(task)))
}
#[derive(Debug)]
pub(crate) struct Client {
    pub domain: Domain,
    pub env: Env<Limits>,
    pub out: Queue<Request>,
    pub downs: Queue<Down>,
    pub told: Queue<Told>,
}
impl Client {
    pub(crate) fn new(limits: Limits) -> Self {
        let mut client = Self::unsigned(limits);
        client.step(Event::Up { up: Up::SignedIn });
        client.told();
        client.downs();
        client
    }
    pub(crate) fn unsigned(limits: Limits) -> Self {
        Self {
            domain: Domain::new(&limits, 7),
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            out: Queue::uncapped(),
            downs: Queue::uncapped(),
            told: Queue::uncapped(),
        }
    }
    pub(crate) fn started() -> Self {
        let mut client = Self::new(limits());
        client.step(Event::Start { kept: List::with_capacity(0) });
        client.downs();
        client
    }
    pub(crate) fn step(&mut self, event: Event) {
        step(&mut self.domain, &self.env, event, &mut self.out);
        self.drain();
        reclaim(&mut self.domain);
    }
    pub(crate) fn at(&mut self, time: Time) {
        self.env.now = time;
        fire(&mut self.domain, &self.env, &mut self.out);
        self.drain();
        reclaim(&mut self.domain);
    }
    fn drain(&mut self) {
        while let Some(request) = self.out.pop() {
            match request {
                Request::Down { down } => self.downs.push(down),
                Request::Told { told } => self.told.push(told),
            }
        }
    }
    pub(crate) fn downs(&mut self) -> Box<[Down]> {
        let mut downs = List::with_capacity(self.downs.len());
        while let Some(down) = self.downs.pop() {
            downs.push(down).unwrap();
        }
        downs.into_boxed()
    }
    pub(crate) fn told(&mut self) -> Box<[Told]> {
        let mut told = List::with_capacity(self.told.len());
        while let Some(event) = self.told.pop() {
            told.push(event).unwrap();
        }
        told.into_boxed()
    }
    pub(crate) fn name(&self, subject: Watchable) -> Token {
        for (_, w) in &self.domain.watches {
            if w.subject == subject && !w.closing {
                return w.name.unwrap();
            }
        }
        unreachable!("fixture watch exists")
    }
    pub(crate) fn watched(&mut self, watch: Token, event: contract::WatchEvent) {
        self.step(Event::Up { up: Up::Watched { watch, event } });
    }
    pub(crate) fn deliver(&mut self, task: u64) {
        let watch = self.name(self::task(task));
        self.watched(watch, contract::WatchEvent::Delivered(task_document(task)));
    }
    pub(crate) fn end(&mut self, watch: Token, end: contract::WatchEnd) {
        self.step(Event::Up { up: Up::WatchEnded { watch, end } });
    }
}

fn text() -> contract::Text {
    contract::Text::new(Box::from([]), 0).unwrap()
}
#[expect(clippy::too_many_lines, reason = "one complete Task literal exercises the client domain")]
fn document(number: u64) -> contract::Task {
    contract::Task {
        work: 0,
        recipe: None,
        recipes: None,
        tasks_left: 0,
        concluded: None,
        talk: None,
        session: None,
        dependency_facts: List::with_capacity(0),
        unread: List::with_capacity(0),
        kept_account: None,
        charter_gave: None,
        run_wait: None,
        settings: Some(contract::TaskSettings { task: 1, run: None, newest: 1 }),
        label: 0,
        flags: contract::TaskFlags {
            ended_by: contract::EndedBy::Result,
            conversation: false,
            listed: true,
            retention: contract::Retention::Kept,
        },
        last_activity: Wall::from_nanos(0),
        made: Wall::from_nanos(0),
        waits_on: contract::WaitsOn::Nothing,
        wait: None,
        nearest: None,
        waits: List::with_capacity(0),
        wait_count: 0,
        received: List::with_capacity(0),
        received_count: 0,
        output: None,
        chip: document_chip(number),
        goal: None,
        priority: None,
        lineage_chips: List::with_capacity(0),
        inputs: List::with_capacity(0),
        project: 7,
        requester: contract::Requester::Task(number),
        lineage: List::with_capacity(0),
        spec: contract::SpecificationDocument {
            specification: contract::DocumentSpecification {
                asks: false,
                words: contract::DocumentText { bytes: text(), cut: false },
                parameters: List::with_capacity(0),
                inputs: List::with_capacity(0),
            },
            cut: false,
        },
        spec_revision: contract::Revision { value: 7 },
        person_revision: None,
        taken_by: None,
        instructions: None,
        wake: contract::WakePolicy {
            words: contract::WakeRule::Never,
            notices: contract::WakeRule::Never,
            news: contract::WakeRule::Never,
            results: contract::ResultsWake::Never,
            questions: false,
            answers: false,
            timers: false,
        },
        subscriptions: contract::Subscriptions { entries: List::with_capacity(0) },
        result_contract: contract::TaskContractDocument::Approval {
            state: Box::from([]),
            part: contract::Part {
                connector: 7,
                kind: contract::PartKind::Resource,
                key: contract::PartKey::Path(List::with_capacity(0)),
            },
        },
        dependencies: List::with_capacity(0),
        references: List::with_capacity(0),
        cut: false,
        resources: List::with_capacity(0),
        budget: contract::Budget {
            numbers: contract::Numbers { budget: 7, spent: 7, spent_below: 7, reserved: 7 },
            left: 7,
            funder: contract::Funder::Task(number),
            deadline: None,
        },
        authority: contract::AuthorityDocument {
            authority: contract::Authority {
                models: None,
                tools: 7,
                grants: List::with_capacity(0),
                delegation: contract::Delegation { kinds: List::with_capacity(0), tasks: 7, depth: 7 },
                spend: 7,
                deadline: None,
                notes: 7,
                note_resources: List::with_capacity(0),
            },
            cut: false,
        },
        hold: None,
        proposals: List::with_capacity(0),
        activity: 7,
        changed: Wall::from_nanos(7),
        acts: List::with_capacity(0),
        result: None,
        delegates: List::with_capacity(0),
        context: None,
        llm: None,
    }
}

fn document_chip(number: u64) -> contract::Chip {
    contract::Chip {
        task: number,
        title: contract::DocumentText::complete(text()),
        executor: contract::ChipExecutor::Agent { charter: 1, scope: None, kind: None },
        phase: contract::Phase::Waiting,
        details: Box::new(chip_details(number)),
    }
}

pub(crate) const KEY: Key = Key { asker: Asker::JIG, number: 1 };
pub(crate) const OTHER_KEY: Key = Key { asker: Asker(1), number: 2 };
pub(crate) const PARTY: u64 = 1;
pub(crate) const OTHER_PARTY: u64 = 2;
pub(crate) const ENGINE_KEY: skein_lib::RequestKey = [1; 16];
pub(crate) const OTHER_ENGINE_KEY: skein_lib::RequestKey = [2; 16];
/// A given name distinct from the two drawn-key fixtures.
pub(crate) const NAME: skein_lib::RequestKey = [3; 16];
pub(crate) const ME_WATCH: Token = Token::new(0);
pub(crate) fn stop() -> Ask {
    Ask::Jig(Box::new(contract::Ask::Stop {
        project: 1,
        task: SUBJECT_TASK,
        reason: contract::Text::new(Box::from(b"Parking the task".as_slice()), u32::MAX).expect("fixture reason fits"),
    }))
}
pub(crate) fn seen() -> Ask {
    Ask::Jig(Box::new(contract::Ask::Seen {
        through: contract::SeenThrough::Conversation { task: SUBJECT_TASK, through: 1 },
    }))
}
pub(crate) fn me(party: u64, retention: Duration) -> Up {
    Up::Watched {
        watch: ME_WATCH,
        event: contract::WatchEvent::Delivered(contract::Delivery::Me(Box::new(contract::Me {
            charters: List::with_capacity(0),
            providers: List::with_capacity(0),
            providers_cut: false,
            key_bytes: 256,
            redirect_bytes: 4096,
            words_bytes: 8192,
            sign_in_expires: Wall::from_nanos(86_400_000_000_000),
            budgets: contract::Budgets::On,
            party: contract::MeParty {
                number: party,
                kind: contract::PartyKind::Person,
                login: contract::DocumentText::complete(text()),
                name: contract::DocumentText::complete(text()),
            },
            projects: List::with_capacity(0),
            needs: contract::Needs { questions: 0, proposals: 0, escalations: 0, person_tasks: 0, words: 0 },
            needs_total: 0,
            updates: contract::Count { value: 0, limited: false },
            results_seen: 0,
            cut: false,
            retention,
            deployment_role: None,
        }))),
    }
}
pub(crate) fn record(key: Key, engine: skein_lib::RequestKey, party: u64) -> skein_lib::RequestRecord<Held> {
    skein_lib::RequestRecord {
        key: engine,
        scope: party,
        first_sent: Some(Wall::EPOCH),
        request: Held { key, request: stop() },
    }
}
impl Client {
    pub(crate) fn live() -> Self {
        let mut c = Self::started();
        c.step(Event::Up { up: me(PARTY, Duration::from_secs(1)) });
        c.told();
        c
    }
    pub(crate) fn send(&mut self) -> Token {
        self.send_as(KEY, None)
    }
    pub(crate) fn send_as(&mut self, key: Key, name: Option<skein_lib::RequestKey>) -> Token {
        self.step(Event::Send { key, name, request: stop() });
        let mut attempt = None;
        for down in self.downs() {
            if let Down::Send { attempt: sent, .. } = down {
                attempt = Some(sent);
            }
        }
        self.told();
        attempt.unwrap()
    }
}

pub(crate) fn project(project: u32) -> Readable {
    Readable::Jig(contract::Read::Project { project })
}
impl Client {
    pub(crate) fn read(&mut self, handle: Handle, read: Readable) -> Token {
        self.step(Event::Read { handle, read });
        let downs = self.downs();
        let [Down::Read { read, .. }] = downs.as_ref() else {
            panic!("one read");
        };
        *read
    }
}

pub(crate) fn run(task: u64, turn: u32, retry: u32, from: u32, bytes: &[u8]) -> Up {
    assert_eq!(task, SUBJECT_TASK);
    Up::Watched {
        watch: INITIAL_TASK_WATCH,
        event: contract::WatchEvent::Delivered(contract::Delivery::Run(Box::new(contract::RunText {
            writing: None,
            attempt: RUN_ATTEMPT,
            began: Some(Wall::EPOCH),
            turn: contract::ProvisionalTurnName { attempt: RUN_ATTEMPT, number: turn, retry },
            from,
            through: from.checked_add(u32::try_from(bytes.len()).unwrap()).unwrap(),
            text: contract::Text::new(Box::from(bytes), u32::MAX).unwrap(),
            cut: false,
            call: None,
        }))),
    }
}

pub(crate) fn run_subject() -> Watchable {
    Watchable::Jig(contract::Subject::Run { task: SUBJECT_TASK, turn: None, offset: 0 })
}
impl Client {
    pub(crate) fn running() -> Self {
        let mut c = Self::started();
        c.step(Event::Watch { handle: RUN, subject: run_subject() });
        c.downs();
        c
    }
    pub(crate) fn run(&mut self, turn: u32, retry: u32, from: u32, bytes: &[u8]) {
        let mut up = run(SUBJECT_TASK, turn, retry, from, bytes);
        let Up::Watched { watch, .. } = &mut up else {
            unreachable!("fixture run delivery");
        };
        *watch = self.name(run_subject());
        self.step(Event::Up { up });
    }
}

fn chip_details(number: u64) -> contract::ChipPhaseFacts {
    contract::ChipPhaseFacts {
        phase: contract::ChipPhase::Waiting { dependencies: List::with_capacity(0), more: false, holds: false },
        details: Box::new(contract::ChipDetails {
            dependencies: List::with_capacity(0),
            project: 7,
            executor: contract::Executor::Agent { charter: 1 },
            phase_since: Wall::from_nanos(0),
            run_since: None,
            attempt: None,
            retry: None,
            wake: contract::WakePolicy {
                words: contract::WakeRule::Never,
                notices: contract::WakeRule::Never,
                news: contract::WakeRule::Never,
                results: contract::ResultsWake::Never,
                questions: false,
                answers: false,
                timers: false,
            },
            person_wait: None,
            hold: None,
            budget: contract::Budget {
                numbers: contract::Numbers { budget: 0, spent: 0, spent_below: 0, reserved: 0 },
                left: 0,
                funder: contract::Funder::Task(number),
                deadline: None,
            },
            activity: 0,
            resources: List::with_capacity(0),
            resources_cut: false,
            resources_observed: false,
            procedure: None,
            live_delegates: 0,
            closing_connectors: None,
            ending: None,
            ended_at: None,
            observation: None,
        }),
    }
}
