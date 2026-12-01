//! The flat wire columns are the byte oracle, independent of how the domain places them.
use super::{domain, fixtures, tasks, tasks_limits, wire};
use crate::codec::tasks::record;
use skein_codec::Record as _;
use skein_lib::{Duration, List};
use wire::paths::*;

const AGENT: domain::Executor = domain::Executor::Agent { charter: 11 };
const JOB: domain::Executor = domain::Executor::Job { kind: 7 };
const PERSON: domain::Executor = domain::Executor::Person(domain::PersonAddress::Role(7));
const PROCEDURE: domain::Executor = domain::Executor::Procedure { connector: 1, code: 6 };
const EXECUTORS: [domain::Executor; 4] = [AGENT, JOB, PERSON, PROCEDURE];

#[derive(Clone)]
struct FlatTask {
    ended: wire::TaskRecord,
    parked_result: Option<wire::TaskResult>,
}

fn blank(executor: domain::Executor, limits: &wire::Limits) -> FlatTask {
    let mut row = fixtures::task_record_with_part(domain::ExecutorPart::new(executor));
    row.part = domain::ExecutorPart::new(executor);
    // Keep the focus on the executor columns, not on model-number translation.
    row.llm = None;
    row.proposal = None;
    row.authority.models = domain::Models::NONE;
    FlatTask { ended: record::task_record(&row, limits, None).expect("common columns fit"), parked_result: None }
}

fn row(value: wire::Value, limits: &wire::Limits) -> Box<[u8]> {
    wire::Row { value, models: List::uncapped() }.encode(limits).expect("flat wire row fits")
}

fn done(words: &[u8]) -> wire::TaskResult {
    wire::TaskResult::Report(wire::ReportResult { words: words.into() })
}

impl FlatTask {
    fn ended(&self, limits: &wire::Limits) -> Box<[u8]> {
        let mut ended = self.ended.clone();
        ended.record.outcome.phase =
            wire::Phase::Ended(wire::Final { ending: wire::Ending::Done(wire::Done { result: done(b"ended") }) });
        row(wire::Value::EndedTalk(ended), limits)
    }

    fn live(&self, limits: &wire::Limits) -> (Box<[u8]>, Box<[u8]>) {
        let wire::TaskRecord { record, talk, concluded, work, application_delegate, connector_holdings } =
            self.ended.clone();
        let wire::BeforeTalk {
            activation_open,
            session,
            closer,
            history,
            run,
            definition,
            started_from,
            interests,
            outcome,
            asked_requester,
            words_woken,
            held_since,
        } = record;
        let wire::TaskHistory {
            last_activity,
            ended_below,
            ended_delegates,
            question_lines,
            hold,
            placed,
            proposal_rows,
            instructions,
            refused,
            grace,
            settings,
            charters,
            scope,
            composed_scope,
            revisions,
            created_at,
            changed,
            phase_since,
            run_since,
            retry_notice,
            ended_at,
            revision,
        } = history;
        let history = wire::HotHistory {
            last_activity,
            ended_below,
            ended_delegates,
            question_lines,
            hold,
            placed,
            proposal_rows,
            refused,
            grace,
            settings,
            charters,
            scope,
            composed_scope,
            revisions,
            created_at,
            changed,
            phase_since,
            run_since,
            retry_notice,
            ended_at,
            revision,
        };
        let wire::TaskDefinition {
            label,
            flags,
            root,
            depth,
            executor,
            llm,
            kept_account,
            taken_by,
            person_answer,
            person_wait,
            recurring,
            tracked,
            spec,
            contract,
            authority,
            numbers,
            funder,
            dependencies,
            waiting_on,
            added,
        } = definition;
        let definition = wire::HotDefinition {
            label,
            flags,
            root,
            depth,
            executor,
            llm,
            kept_account,
            taken_by,
            person_answer,
            person_wait,
            recurring,
            tracked,
            numbers,
            funder,
            dependencies,
            waiting_on,
            added,
        };
        let hot = wire::LiveHot {
            activation_open,
            session,
            closer,
            history,
            run,
            definition,
            started_from,
            interests,
            outcome,
            asked_requester,
            words_woken,
            held_since,
            talk,
            concluded,
            parked_result: self.parked_result.clone(),
            work,
            application_delegate,
            connector_holdings,
        };
        let cold = wire::LiveCold { spec, contract, authority, instructions };
        (row(wire::Value::LiveHot(hot), limits), row(wire::Value::LiveCold(cold), limits))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Owner {
    Agent,
    Person,
    Procedure,
    Hosted,
}

impl Owner {
    fn keeps(self, executor: domain::Executor) -> bool {
        match executor {
            domain::Executor::Agent { .. } => self == Self::Agent || self == Self::Hosted,
            domain::Executor::Job { .. } => self == Self::Hosted,
            domain::Executor::Person(_) => self == Self::Person,
            domain::Executor::Procedure { .. } => self == Self::Procedure,
        }
    }

    fn other(self) -> domain::Executor {
        match self {
            Self::Person | Self::Procedure => AGENT,
            Self::Hosted => PERSON,
            Self::Agent => JOB,
        }
    }
}

struct Field {
    owner: Owner,
    ended: Option<wire::Path>,
    hot: wire::Path,
    set: fn(&mut FlatTask),
}

impl Field {
    const fn new(owner: Owner, ended: wire::Path, hot: wire::Path, set: fn(&mut FlatTask)) -> Self {
        Self { owner, ended: Some(ended), hot, set }
    }

    const fn both(owner: Owner, path: wire::Path, set: fn(&mut FlatTask)) -> Self {
        Self::new(owner, path, path, set)
    }
}

fn list<T: core::fmt::Debug>(values: impl IntoIterator<Item = T>) -> List<T> {
    let mut list = List::uncapped();
    for value in values {
        list.push(value).expect("test list");
    }
    list
}

fn word(number: u64, kind: wire::MessageKind) -> wire::Word {
    wire::Word {
        number,
        kind,
        from: wire::Party::Person(wire::Person { person: 31 }),
        words: b"one word".as_slice().into(),
        at: 21,
        hits: 1,
        eligible: true,
        passed: None,
        each: false,
    }
}

fn recurring(limit: &wire::Limits, target: &mut FlatTask) {
    let mut fixture = fixtures::recurring_task_record();
    fixture.llm = None;
    fixture.authority.models = domain::Models::NONE;
    target.ended.record.definition.recurring =
        record::task_record(&fixture, limit, None).expect("recurring fixture fits").record.definition.recurring;
}

fn person_and_procedure() -> [Field; 7] {
    use Owner::{Person, Procedure};
    [
        Field::new(Person, TASK_DEFINITION_TAKEN_BY, HOT_DEFINITION_TAKEN_BY, |row| {
            row.ended.record.definition.taken_by = Some(7);
        }),
        Field::new(Person, TASK_DEFINITION_PERSON_ANSWER, HOT_DEFINITION_PERSON_ANSWER, |row| {
            row.ended.record.definition.person_answer = Some(wire::PersonAnswer { by: 7, at: 11 });
        }),
        Field::new(Person, TASK_DEFINITION_PERSON_WAIT, HOT_DEFINITION_PERSON_WAIT, |row| {
            row.ended.record.definition.person_wait = Some(wire::PersonWait {
                since: 9,
                stall: Duration::from_nanos(10),
                deadline: 19,
                notice: None,
                offer: None,
            });
        }),
        Field::new(Procedure, TASK_RECORD_CONCLUDED, LIVE_HOT_CONCLUDED, |row| {
            row.ended.concluded = Some(wire::Concluded { by: 7, at: 11 });
        }),
        Field::new(Procedure, TASK_DEFINITION_RECURRING, HOT_DEFINITION_RECURRING, |row| {
            recurring(&tasks_limits(), row);
        }),
        Field::new(Procedure, BEFORE_TALK_STARTED_FROM, LIVE_HOT_STARTED_FROM, |row| {
            row.ended.record.started_from = list([wire::Number { value: 4 }]);
        }),
        Field::both(Procedure, TASK_OUTCOME_ROOM_WAIT, |row| {
            row.ended.record.outcome.room_wait = Some(wire::RoomWait { room: wire::LiveRoom::Deployment, order: 2 });
        }),
    ]
}

fn hosted() -> [Field; 15] {
    use Owner::Hosted;
    [
        Field::new(Hosted, BEFORE_TALK_ACTIVATION_OPEN, LIVE_HOT_ACTIVATION_OPEN, |row| {
            row.ended.record.activation_open = true;
        }),
        Field::both(Hosted, TASK_RUN_REASONS, |row| row.ended.record.run.reasons = domain::Reasons::WORDS.0),
        Field::both(Hosted, TASK_RUN_OFFERED, |row| row.ended.record.run.offered = domain::Reasons::NEWS.0),
        Field::new(Hosted, TASK_HISTORY_RUN_SINCE, HOT_HISTORY_RUN_SINCE, |row| {
            row.ended.record.history.run_since = Some(10);
        }),
        Field::new(Hosted, TASK_HISTORY_RETRY_NOTICE, HOT_HISTORY_RETRY_NOTICE, |row| {
            row.ended.record.history.retry_notice = Some(wire::RetryNotice::Failed(wire::FailedRetry {
                class: wire::Class::Run,
                count: 2,
                allowance: 4,
                reason: None,
            }));
        }),
        Field::both(Hosted, TASK_RUN_NARROWING, |row| row.ended.record.run.narrowing = true),
        Field::both(Hosted, TASK_OUTCOME_LAST_ANSWER, |row| row.ended.record.outcome.last_answer = Some(2)),
        Field::both(Hosted, TASK_OUTCOME_TRIES, |row| row.ended.record.outcome.tries.transient = 2),
        Field::both(Hosted, TASK_OUTCOME_INVALID_RESULT, |row| {
            row.ended.record.outcome.invalid_result = Some(wire::InvalidResult::Followups);
        }),
        Field::both(Hosted, TASK_OUTCOME_REFUSALS, |row| row.ended.record.outcome.refusals = 2),
        Field::both(Hosted, TASK_INTERESTS_SAVED, |row| {
            // One four-byte AuthoritySegment, inside one framed piece.
            row.ended.record.interests.saved =
                list([wire::SavedResource { connector: 1, path: b"\0\0\0\x08\0\0\0\x04path".as_slice().into() }]);
        }),
        Field::both(Hosted, TASK_RUN_OPEN_ATTEMPT, |row| {
            row.ended.record.run.open_attempt = Some(wire::OpenAttempt {
                attempt: 3,
                claimed: Some(10),
                started: Some(15),
                from: 6,
                end: Some(wire::EndKind::Parked),
                sources: None,
                guide_limit: 0,
            });
        }),
        Field::both(Hosted, TASK_RUN_SUSPENSION, |row| {
            row.ended.record.run.suspension = Some(wire::Suspension { worker: 1, since: 12, until: 20 });
        }),
        Field::both(Hosted, TASK_RUN_SUSPENDED, |row| row.ended.record.run.suspended = 6),
        Field::both(Hosted, TASK_RUN_RESTARTED, |row| row.ended.record.run.restarted = true),
    ]
}

fn agent() -> [Field; 15] {
    use Owner::Agent;
    [
        Field::new(Agent, TASK_RECORD_TALK, LIVE_HOT_TALK, |row| {
            row.ended.talk = Some(wire::Talk { party: 31, opened: 9, last: 10 });
        }),
        Field::new(Agent, BEFORE_TALK_SESSION, LIVE_HOT_SESSION, |row| {
            row.ended.record.session = Some(wire::Session { first: 3, reasons: domain::Reasons::WORDS.0, last: 10 });
        }),
        Field {
            owner: Agent,
            ended: None,
            hot: LIVE_HOT_PARKED_RESULT,
            set: |row| {
                row.parked_result = Some(done(b"parked"));
            },
        },
        Field::new(Agent, TASK_HISTORY_REFUSED, HOT_HISTORY_REFUSED, |row| {
            row.ended.record.history.refused = list([wire::Number { value: 5 }]);
        }),
        Field::both(Agent, TASK_RUN_NEWS_WAIT, |row| {
            row.ended.record.run.news_wait = Some(wire::NewsWait { since: 11, quiet_wakes: 2 });
        }),
        Field::both(Agent, TASK_RUN_LAST_REPLY, |row| row.ended.record.run.last_reply = 3),
        Field::both(Agent, TASK_RUN_REPLIES, |row| {
            row.ended.record.run.replies =
                list([wire::ReplyHint { number: 3, activity: 25, attempt: 3, turn: 3, at: 12 }]);
        }),
        Field::both(Agent, TASK_RUN_RESULT_PROPOSAL, |row| row.ended.record.run.result_proposal = true),
        Field::both(Agent, TASK_INTERESTS_RESULT_FOLLOWUPS, |row| {
            row.ended.record.interests.result_followups = list([wire::Number { value: 19 }]);
        }),
        Field::new(Agent, TASK_RECORD_CONNECTOR_HOLDINGS, LIVE_HOT_CONNECTOR_HOLDINGS, |row| {
            row.ended.connector_holdings = list([wire::ConnectorHolding {
                connector: 1,
                subject: b"subject".as_slice().into(),
                generation: 1,
                line: b"look".as_slice().into(),
                entry: Some(7),
                state: wire::HoldingState {
                    seen: false,
                    reminder: None,
                    reminded: false,
                    deferral: None,
                    heard: None,
                    mark: None,
                },
            }]);
        }),
        Field::both(Agent, TASK_INTERESTS_TURN, |row| row.ended.record.interests.turn = 3),
        Field::both(Agent, TASK_INTERESTS_INBOX, |row| {
            row.ended
                .record
                .interests
                .inbox
                .push(wire::InboxItem::Unrecorded(word(3, wire::MessageKind::Words)))
                .expect("one unrecorded slot");
        }),
        Field::both(Agent, TASK_INTERESTS_UNRECORDED_ANSWERS, |row| {
            row.ended.record.interests.unrecorded_answers =
                list([word(4, wire::MessageKind::Answer(wire::AnswerMessage { question: 1 }))]);
        }),
        Field::both(Agent, TASK_INTERESTS_EVER_TURNED, |row| row.ended.record.interests.ever_turned.ever_turned = true),
        Field::new(Agent, BEFORE_TALK_WORDS_WOKEN, LIVE_HOT_WORDS_WOKEN, |row| row.ended.record.words_woken = 4),
    ]
}

fn fields() -> impl Iterator<Item = Field> {
    person_and_procedure().into_iter().chain(hosted()).chain(agent())
}

fn full(executor: domain::Executor, limits: &wire::Limits) -> FlatTask {
    let mut task = blank(executor, limits);
    for field in fields() {
        if field.owner.keeps(executor) {
            (field.set)(&mut task);
        }
    }
    task
}

pub(super) fn round_trip() {
    let limits = tasks_limits();
    for executor in EXECUTORS {
        let row = full(executor, &limits);
        let (hot, cold) = row.live(&limits);
        let live = tasks::decode_live(&hot, &cold, &limits, &[]).expect("read flat live record");
        let domain::Stored::Live(live_task) = &live else { panic!("expected a live task") };
        assert_eq!(live_task.executor(), executor);
        assert_eq!(live_task.agent().is_some(), executor == AGENT);
        assert_eq!(tasks::encode(&live, &limits, &[]), Ok(hot), "{executor:?} hot");
        let cold_record = domain::Stored::LiveCold {
            number: live_task.number,
            spec: Box::new(live_task.spec.clone()),
            contract: live_task.contract.clone(),
            authority: live_task.authority.clone(),
            instructions: live_task.instructions.clone(),
        };
        assert_eq!(tasks::encode(&cold_record, &limits, &[]), Ok(cold), "{executor:?} cold");
        let ended = row.ended(&limits);
        let stored = tasks::decode(&ended, &limits, &[]).expect("read flat ended record");
        let domain::Stored::Ended(ended_task) = &stored else { panic!("expected an ended task") };
        assert_eq!(ended_task.executor(), executor);
        assert_eq!(ended_task.parked_result(), None);
        assert_eq!(tasks::encode(&stored, &limits, &[]), Ok(ended), "{executor:?} ended");
    }
}

pub(super) fn refuse_foreign_fields() {
    let limits = tasks_limits();
    for Field { owner, ended, hot, set } in fields() {
        let executor = owner.other();
        let mut row = full(executor, &limits);
        set(&mut row);
        let problem = |path| Err(wire::Problem { path, reason: skein_codec::Reason::Malformed });
        let (hot_bytes, cold_bytes) = row.live(&limits);
        assert_eq!(tasks::decode_live(&hot_bytes, &cold_bytes, &limits, &[]), problem(hot), "{executor:?} hot");
        if let Some(path) = ended {
            assert_eq!(tasks::decode(&row.ended(&limits), &limits, &[]), problem(path), "{executor:?} ended");
        }
    }
}
