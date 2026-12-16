//! The flat wire columns are the byte oracle, independent of how the domain places them.
use super::{ABSENT_OFFERED, domain, fixtures, tasks, tasks_limits, wire};
use crate::codec::tasks::record;
use skein_codec::Record as _;
use skein_lib::{Duration, List};
use wire::paths::*;

const AGENT: domain::Executor = domain::Executor::Agent { charter: 11 };
const JOB: domain::Executor = domain::Executor::Job { kind: 7 };
const PERSON: domain::Executor = domain::Executor::Person(domain::PersonAddress::Role(7));
const PROCEDURE: domain::Executor = domain::Executor::Procedure { connector: 1, code: 6 };

#[derive(Clone)]
struct FlatTask {
    ended: wire::TaskRecord,
    parked_result: Option<wire::TaskResult>,
}

fn blank(executor: domain::Executor, limits: &wire::Limits) -> FlatTask {
    let mut row = fixtures::task_record_with_part(domain::ExecutorPart::new(executor));
    row.part = domain::ExecutorPart::new(executor);
    // Keep the focus on the executor columns, not on model-number translation.
    row.proposal = None;
    row.authority.models = domain::Models::NONE;
    FlatTask { ended: record::task_record(&row, limits, None).expect("common columns fit"), parked_result: None }
}

fn row(value: wire::Value, limits: &wire::Limits) -> Box<[u8]> {
    wire::Row { value, models: List::uncapped() }.encode(limits).expect("flat wire row fits")
}

fn done(words: &[u8]) -> wire::TaskResult {
    wire::TaskResult::Report(wire::ReportResult { words: words.into(), raised: Box::new([]) })
}

impl FlatTask {
    fn ended(&self, limits: &wire::Limits) -> Box<[u8]> {
        let mut ended = self.ended.clone();
        ended.record.outcome.phase =
            wire::Phase::Ended(wire::Final { ending: wire::Ending::Done(wire::Done { result: done(b"ended") }) });
        row(wire::Value::EndedTalk(ended), limits)
    }

    fn live(&self, limits: &wire::Limits) -> (Box<[u8]>, Box<[u8]>) {
        let wire::TaskRecord {
            record,
            talk,
            concluded,
            work,
            application_delegate,
            connector_holdings,
            card,
            wake_mark,
        } = self.ended.clone();
        let wire::BeforeTalk {
            activation_open,
            session,
            cadence,
            closer,
            generated_closer,
            ordinary_endings,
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
        let (history, instructions) = split_history(history);
        let wire::TaskDefinition {
            label,
            flags,
            root,
            depth,
            executor,
            llm,
            effort_names,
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
            name,
        } = definition;
        let definition = wire::HotDefinition {
            label,
            flags,
            root,
            depth,
            executor,
            llm,
            effort_names,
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
            name,
        };
        let hot = wire::LiveHot {
            wake_mark,
            activation_open,
            session,
            cadence,
            closer,
            generated_closer,
            ordinary_endings,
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
            card,
        };
        let cold = wire::LiveCold { spec, contract, authority, instructions };
        (row(wire::Value::LiveHot(hot), limits), row(wire::Value::LiveCold(cold), limits))
    }
}

fn split_history(history: wire::TaskHistory) -> (wire::HotHistory, Option<Box<[u8]>>) {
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
        timeline,
    } = history;
    let hot = wire::HotHistory {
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
        timeline,
    };
    (hot, instructions)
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

#[test]
fn malformed_effort_vocabularies_are_refused_in_both_task_definitions() {
    let limits = tasks_limits();
    let main = wire::ModelEffort { model: 1, effort: Some(0), speed: None };
    let subagent = wire::ModelEffort { model: 2, effort: Some(0), speed: None };
    let unset = wire::ModelEffort { model: 3, effort: None, speed: None };
    let a = wire::SavedEffort {
        model: main.model,
        position: main.effort,
        name: Some(Box::from(b"medium".as_slice())),
        held_default: false,
    };
    let b = wire::SavedEffort { model: subagent.model, ..a.clone() };
    let fallback = wire::SavedEffort { model: unset.model, position: None, name: None, held_default: true };
    let choice = wire::LlmChoice {
        main: Some(main.clone()),
        subagents: Some(list([subagent, unset])),
        later: Some(wire::LlmLater { main: Some(main), subagents: Some(list([])) }),
        account: None,
    };
    let missing_name = wire::SavedEffort { name: None, ..a.clone() };
    let unmarked = wire::SavedEffort { held_default: false, ..fallback.clone() };
    let extra = wire::SavedEffort { model: 4, ..a.clone() };
    for (llm, names) in [
        (None, list([])),
        (Some(choice.clone()), list([a.clone()])),
        (Some(choice.clone()), list([a.clone(), b.clone(), extra])),
        (Some(choice.clone()), list([b.clone(), a.clone()])),
        (Some(choice.clone()), list([a.clone(), b.clone(), a.clone()])),
        (Some(choice.clone()), list([missing_name, b.clone()])),
        (Some(choice), list([a, b, unmarked])),
    ] {
        let mut fixture = blank(AGENT, &limits);
        fixture.ended.record.definition.llm = llm;
        fixture.ended.record.definition.effort_names = Some(names);
        let (hot, cold) = fixture.live(&limits);
        assert_eq!(
            tasks::decode_live(&hot, &cold, &limits, &[]),
            Err(HOT_DEFINITION_EFFORT_NAMES.problem(skein_codec::Reason::Malformed))
        );
        assert_eq!(
            tasks::decode(&fixture.ended(&limits), &limits, &[]),
            Err(TASK_DEFINITION_EFFORT_NAMES.problem(skein_codec::Reason::Malformed))
        );
    }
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
        holding: None,
    }
}

fn recurring(limit: &wire::Limits, target: &mut FlatTask) {
    let mut fixture = fixtures::recurring_task_record();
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

#[test]
fn pre_cadence_offered_placeholder_decodes_for_non_hosted_tasks() {
    let limits = tasks_limits();
    for executor in [PERSON, PROCEDURE] {
        let mut old = blank(executor, &limits);
        old.ended.record.run.offered = ABSENT_OFFERED;

        let ended = old.ended(&limits);
        let record = tasks::decode(&ended, &limits, &[]).expect("old ended row");
        assert_eq!(tasks::encode(&record, &limits, &[]), Ok(ended));

        let (hot, cold) = old.live(&limits);
        let record = tasks::decode_live(&hot, &cold, &limits, &[]).expect("old live row");
        assert_eq!(tasks::encode(&record, &limits, &[]), Ok(hot));
    }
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
                started: 12,
                line: b"look".as_slice().into(),
                entry: Some(7),
                wakes: true,
                state: wire::HoldingState {
                    seen: false,
                    reminder: None,
                    reminded: false,
                    deferral: None,
                    heard: None,
                    mark: None,
                    escalated: None,
                    recount: None,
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

const SCOPES: [Field; 2] = [
    Field::new(Owner::Agent, TASK_HISTORY_SCOPE, HOT_HISTORY_SCOPE, |row| {
        row.ended.record.history.scope = Some(b"implementer".as_slice().into());
    }),
    Field::new(Owner::Agent, TASK_HISTORY_COMPOSED_SCOPE, HOT_HISTORY_COMPOSED_SCOPE, |row| {
        row.ended.record.history.composed_scope =
            Some(wire::CharterComposed { way: b"review".as_slice().into(), recipe: b"review-code".as_slice().into() });
    }),
];

fn agent_charter_and_budget() -> [Field; 6] {
    use Owner::Agent;
    [
        Field::new(Agent, TASK_HISTORY_INSTRUCTIONS, LIVE_COLD_INSTRUCTIONS, |row| {
            row.ended.record.history.instructions = Some(b"Use the evidence".as_slice().into());
        }),
        Field::new(Agent, TASK_DEFINITION_LLM, HOT_DEFINITION_LLM, |row| {
            row.ended.record.definition.llm = Some(wire::LlmChoice {
                main: Some(wire::ModelEffort { model: 1, effort: Some(2), speed: None }),
                subagents: Some(list([wire::ModelEffort { model: 2, effort: None, speed: None }])),
                later: Some(wire::LlmLater {
                    main: Some(wire::ModelEffort { model: 2, effort: None, speed: Some(b"fast".as_slice().into()) }),
                    subagents: Some(list([wire::ModelEffort { model: 1, effort: Some(2), speed: None }])),
                }),
                account: Some(31),
            });
        }),
        Field::new(Agent, TASK_DEFINITION_KEPT_ACCOUNT, HOT_DEFINITION_KEPT_ACCOUNT, |row| {
            row.ended.record.definition.kept_account = Some(41);
        }),
        Field::both(Agent, TASK_RUN_LLM_CHANGED, |row| row.ended.record.run.llm_changed = true),
        Field::both(Agent, TASK_RUN_RUN_SPENT, |row| row.ended.record.run.run_spent = 5),
        Field::both(Agent, TASK_RUN_RUN_RESERVED, |row| row.ended.record.run.run_reserved = 7),
    ]
}

fn fields() -> impl Iterator<Item = Field> {
    person_and_procedure().into_iter().chain(hosted()).chain(agent())
}

fn full(executor: domain::Executor, limits: &wire::Limits) -> FlatTask {
    let mut task = blank(executor, limits);
    for field in fields().chain(agent_charter_and_budget()) {
        if field.owner.keeps(executor) {
            (field.set)(&mut task);
        }
    }
    task
}

pub(super) fn round_trip() {
    let limits = tasks_limits();
    for (executor, scope) in
        [(AGENT, Some(&SCOPES[0])), (AGENT, Some(&SCOPES[1])), (JOB, None), (PERSON, None), (PROCEDURE, None)]
    {
        let mut row = full(executor, &limits);
        if let Some(scope) = scope {
            (scope.set)(&mut row);
        }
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
            instructions: match live_task.instructions() {
                Some(words) => Some(Box::from(words)),
                None => None,
            },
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
    for field in fields() {
        refuse(&limits, field.owner.other(), &field);
    }
    for field in SCOPES.into_iter().chain(agent_charter_and_budget()) {
        for executor in [JOB, PERSON, PROCEDURE] {
            refuse(&limits, executor, &field);
        }
    }
}

fn refuse(limits: &wire::Limits, executor: domain::Executor, field: &Field) {
    let mut row = full(executor, limits);
    (field.set)(&mut row);
    let problem = |path| Err(wire::Problem { path, reason: skein_codec::Reason::Malformed });
    let (hot_bytes, cold_bytes) = row.live(limits);
    assert_eq!(tasks::decode_live(&hot_bytes, &cold_bytes, limits, &[]), problem(field.hot), "{executor:?} live");
    if let Some(path) = field.ended {
        assert_eq!(tasks::decode(&row.ended(limits), limits, &[]), problem(path), "{executor:?} ended");
    }
}

#[test]
fn older_live_rows_default_marks_and_forcing_to_false() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::Buffer;
    const RESULT: u64 = 5;
    const ROOT: &[u8] = b"Row";
    let limits = tasks_limits();
    let mut fixture = blank(AGENT, &limits);
    let mut result = word(
        RESULT,
        wire::MessageKind::Result(wire::ResultMessage {
            kind: wire::ResultKind::Report,
            forced: false,
            raised: Box::new([]),
        }),
    );
    result.from = wire::Party::Task(wire::Number { value: 3 });
    fixture.ended.record.interests.inbox.push(wire::InboxItem::Word(result)).unwrap();
    let (hot, cold) = fixture.live(&limits);
    let schema = jig_protocol_store_tasks::SCHEMA;
    let previous = schema.replace(" wake_mark: bool = false", "").replace(" forced: bool = false", "");
    let old = schema::parse(previous.as_bytes()).unwrap();
    let current = schema::parse(schema.as_bytes()).unwrap();
    let old_root = old.root(ROOT, None).unwrap();
    let current_root = current.root(ROOT, None).unwrap();
    let older = Plan::between(Mode::Keep, &current, current_root, &[], &old, old_root, &[]).unwrap();
    let newer = Plan::between(Mode::Read, &old, old_root, &[], &current, current_root, &[]).unwrap();
    let mut work = Workspace::new();
    let size = u32::try_from(hot.len()).unwrap();
    let mut old_bytes = Buffer::with_capacity(size);
    let mut new_bytes = Buffer::with_capacity(size);
    assert!(work.fit(&older) && work.fit(&newer));
    older.convert(&hot, &mut old_bytes, &mut work).unwrap();
    newer.convert(old_bytes.as_slice(), &mut new_bytes, &mut work).unwrap();
    let row = tasks::decode_live(new_bytes.as_slice(), &cold, &limits, &[]).unwrap();
    let domain::Stored::Live(row) = row else { panic!("live record") };
    assert_eq!((row.wake_mark, row.inbox[0].forced), (false, false));
}

#[test]
fn older_live_rows_default_result_records_and_messages_to_no_raised_lines() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::Buffer;
    const ROOT: &[u8] = b"Row";
    const RESULT: u64 = 6;
    const WORDS: &[u8] = b"Done.";
    const FIELD: &str = " raised: text 524288";
    let limits = tasks_limits();
    let mut fixture = blank(AGENT, &limits);
    fixture.parked_result = Some(done(WORDS));
    let mut result = word(
        RESULT,
        wire::MessageKind::Result(wire::ResultMessage {
            kind: wire::ResultKind::Report,
            forced: false,
            raised: Box::new([]),
        }),
    );
    result.from = wire::Party::Task(wire::Number { value: 3 });
    result.words = WORDS.into();
    fixture.ended.record.interests.last_message = RESULT;
    fixture.ended.record.interests.inbox.push(wire::InboxItem::Word(result)).unwrap();
    let (hot, cold) = fixture.live(&limits);
    let schema = jig_protocol_store_tasks::SCHEMA;
    let previous = schema.replace(" raised: text 524288 = \"\"", "").replace(FIELD, "");
    let old = schema::parse(previous.as_bytes()).unwrap();
    let current = schema::parse(schema.as_bytes()).unwrap();
    let old_root = old.root(ROOT, None).unwrap();
    let current_root = current.root(ROOT, None).unwrap();
    let older = Plan::between(Mode::Keep, &current, current_root, &[], &old, old_root, &[]).unwrap();
    let newer = Plan::between(Mode::Read, &old, old_root, &[], &current, current_root, &[]).unwrap();
    let mut work = Workspace::new();
    let size = u32::try_from(hot.len()).unwrap();
    let mut old_bytes = Buffer::with_capacity(size);
    let mut new_bytes = Buffer::with_capacity(size);
    assert!(work.fit(&older) && work.fit(&newer));
    older.convert(&hot, &mut old_bytes, &mut work).unwrap();
    assert!(old_bytes.as_slice().len() < hot.len(), "the prior layout didn't store the fields");
    newer.convert(old_bytes.as_slice(), &mut new_bytes, &mut work).unwrap();
    let row = tasks::decode_live(new_bytes.as_slice(), &cold, &limits, &[]).unwrap();
    let domain::Stored::Live(row) = row else { panic!("live record") };
    assert_eq!(row.parked_result(), Some(&domain::TaskResult::Report { words: WORDS.into(), raised: Box::new([]) }));
    let mut message = None;
    for word in &row.inbox {
        if word.number == RESULT {
            message = Some(word);
        }
    }
    let message = message.expect("stored result message");
    assert_eq!(message.words.as_ref(), WORDS);
    assert!(message.kind.result().is_some());
    assert_eq!(message.raised(), []);
}
