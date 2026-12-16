//! Complete durable tasks and all remaining row kinds (protocol/store/records.md, 1).
use super::{bound_problem, fixtures, saved_tasks, tasks_limits};
use crate::{codec::tasks, tasks_v13 as wire};
use jig_domain_contract::ops::{Batch, Op, Proposed};
use jig_domain_tasks as domain;
use skein_codec::Record as _;
use skein_lib::{Duration, Token, Wall};

const PROJECT_INDEX_TASK: u64 = 17;
const PROCEDURE: domain::Executor = domain::Executor::Procedure { connector: 1, code: 1 };
const PROPOSAL_UPDATED_AT: Wall = Wall::from_nanos(41);

fn activity(line: domain::Line) -> domain::Stored {
    domain::Stored::Activity(domain::ActivityLine { task: 17, position: 29, at: Wall::from_nanos(31), line })
}
fn live_record(record: domain::TaskRecord) -> domain::Stored {
    domain::Stored::Live(Box::new(record))
}
fn message_row(kind: domain::MessageKind) -> domain::Stored {
    let mut word = fixtures::task_word(5);
    word.kind = kind;
    activity(domain::Line::Heard(word))
}
fn current_record() -> domain::TaskRecord {
    let mut record = fixtures::task_record();
    record.proposal = None;
    record
}

#[test]
fn executor_parts_round_trip_in_live_and_ended_tasks() {
    const AGENT: domain::Executor = domain::Executor::Agent { charter: 11 };
    const JOB: domain::Executor = domain::Executor::Job { kind: 7 };
    const PERSON: domain::Executor = domain::Executor::Person(domain::PersonAddress::Role(7));
    const GATHERING: domain::Executor = domain::Executor::Procedure {
        connector: jig_domain_core_vocabulary::RECURRING,
        code: jig_domain_core_vocabulary::GATHERING,
    };
    const DEPENDENCY: u64 = PROJECT_INDEX_TASK;
    const CONCLUDER: u64 = 31;
    let mut recurring = fixtures::recurring_task_record();
    let procedure = recurring.procedure_mut().expect("recurring procedure");
    procedure.started_from = Box::new([DEPENDENCY]);
    procedure.room_wait = Some(domain::RoomWait { room: domain::LiveRoom::Deployment, order: 1 });
    let mut gathering = fixtures::task_record_with_part(domain::ExecutorPart::new(GATHERING));
    gathering.procedure_mut().expect("gathering procedure").concluded =
        Some(domain::Concluded { by: CONCLUDER, at: PROPOSAL_UPDATED_AT });
    for (mut task, executor) in [
        (fixtures::task_record(), AGENT),
        (fixtures::person_task_record(), PERSON),
        (recurring, PROCEDURE),
        (gathering, GATHERING),
        (fixtures::task_record_with_part(domain::ExecutorPart::new(JOB)), JOB),
    ] {
        let live = live_record(task.clone());
        task.phase = domain::Phase::Ended(domain::Ending::Done(domain::TaskResult::Report {
            raised: Box::new([]),
            words: b"closed".as_slice().into(),
        }));
        for original in [live, domain::Stored::Ended(Box::new(task))] {
            let restored = saved_tasks(&original).expect("record reads back");
            let (domain::Stored::Live(task) | domain::Stored::Ended(task)) = &restored else {
                panic!("expected a complete task");
            };
            assert_eq!(task.executor(), executor);
            assert_eq!(restored, original);
        }
    }
}

#[test]
fn hosted_runs_round_trip_in_live_and_ended_tasks() {
    const JOB_KIND: u32 = 7;
    let mut agent = fixtures::task_record();
    let run = agent.run_mut().expect("agent fixture has a hosted run");
    run.activation_open = true;
    run.reasons = domain::Reasons::WORDS;
    run.offered = domain::Reasons::NEWS;
    run.open_attempt = Some(domain::OpenAttempt {
        attempt: 3,
        claimed: Some(Wall::from_nanos(17)),
        started: Some(Wall::from_nanos(19)),
        from: 11,
        end: None,
        sources: None,
        guide_limit: 0,
    });
    run.suspension = Some(domain::Suspension { worker: 2, since: Wall::from_nanos(21), until: Wall::from_nanos(51) });
    run.suspended = 7;
    run.restarted = true;
    let job = fixtures::task_record_with_part(domain::ExecutorPart::Job(domain::JobPart {
        kind: JOB_KIND,
        run: run.clone(),
    }));
    for mut task in [agent, job] {
        let executor = task.executor();
        let live = live_record(task.clone());
        task.phase = domain::Phase::Ended(domain::Ending::Done(domain::TaskResult::Report {
            raised: Box::new([]),
            words: b"closed".as_slice().into(),
        }));
        for original in [live, domain::Stored::Ended(Box::new(task))] {
            assert_eq!(saved_tasks(&original), Ok(original), "{executor:?}");
        }
    }
}

const ABSENT_OFFERED: u32 = 0x3fff;
const NO_TRIES: wire::Tries =
    wire::Tries { transient: 0, permanent: 0, run: 0, agent: 0, lost: 0, invalid: 0, infrastructure: 0 };

#[test]
fn non_hosted_tasks_write_only_creation_values_for_runs() {
    let limits = tasks_limits();
    let names = fixtures::configured_model_names(&[b"first", b"second", b"third"]);
    for mut task in [fixtures::person_task_record(), fixtures::recurring_task_record()] {
        let live = live_record(task.clone());
        task.phase = domain::Phase::Ended(domain::Ending::Done(domain::TaskResult::Report {
            raised: Box::new([]),
            words: b"closed".as_slice().into(),
        }));
        for original in [live, domain::Stored::Ended(Box::new(task))] {
            let restored = saved_tasks(&original).expect("non-hosted task reads back");
            let (domain::Stored::Live(restored) | domain::Stored::Ended(restored)) = restored else {
                panic!("expected a task record");
            };
            assert!(restored.run().is_none());
            let encoded = tasks::encode(&original, &limits, &names).expect("non-hosted task fits");
            let row = wire::Row::decode(&limits, &mut skein_lib::Reader::new(&encoded)).expect("wire task row");
            let (activation_open, run_since, retry_notice, run, interests, outcome) =
                if let wire::Value::LiveHot(hot) = &row.value {
                    (
                        hot.activation_open,
                        hot.history.run_since,
                        &hot.history.retry_notice,
                        &hot.run,
                        &hot.interests,
                        &hot.outcome,
                    )
                } else if let wire::Value::EndedTalk(ended) = &row.value {
                    let fields = &ended.record;
                    (
                        fields.activation_open,
                        fields.history.run_since,
                        &fields.history.retry_notice,
                        &fields.run,
                        &fields.interests,
                        &fields.outcome,
                    )
                } else {
                    panic!("expected live hot or ended task");
                };
            assert_eq!((run.reasons, run.offered), (domain::Reasons::FIRST.0, ABSENT_OFFERED));
            assert_eq!((activation_open, run_since, retry_notice), (false, None, &None));
            assert!(!run.narrowing);
            assert!(run.open_attempt.is_none());
            assert!(run.suspension.is_none());
            assert_eq!((run.suspended, run.restarted), (0, false));
            assert!(interests.saved.is_empty());
            assert_eq!(outcome.last_answer, None);
            assert_eq!(outcome.tries, NO_TRIES);
            assert_eq!(outcome.invalid_result, None);
            assert_eq!(outcome.refusals, 0);
        }
    }
}

mod flat_rows;

#[test]
fn agent_charter_and_budget_round_trip_live_and_ended() {
    for scope in [
        domain::CharterRef::Project(b"implementer".as_slice().into()),
        domain::CharterRef::Composed { way: b"review".as_slice().into(), recipe: b"review-code".as_slice().into() },
    ] {
        let mut task = fixtures::task_record();
        let agent = task.agent_mut().expect("agent fixture");
        agent.scope = Some(scope);
        agent.instructions = Some(b"Use the evidence".as_slice().into());
        let model = domain::ModelEffort { model: 1, effort: Some(2), speed: None };
        agent.llm = Some(domain::LlmChoice {
            main: Some(model),
            subagents: Some(Box::new([])),
            later: Some(domain::LlmLater {
                main: Some(domain::ModelEffort { model: 2, ..model }),
                subagents: Some(Box::new([])),
            }),
            account: Some(31),
        });
        agent.effort_names = Some(Box::new([
            domain::SavedEffort {
                model: 1,
                position: Some(2),
                name: skein_lib::Name::from_checked(b"medium"),
                held_default: false,
            },
            domain::SavedEffort {
                model: 2,
                position: Some(2),
                name: skein_lib::Name::from_checked(b"high"),
                held_default: true,
            },
        ]));
        agent.kept_account = Some(41);
        agent.llm_changed = true;
        agent.run_spent = 5;
        agent.run_reserved = 7;
        let live = live_record(task.clone());
        assert_eq!(saved_tasks(&live), Ok(live));
        task.phase = domain::Phase::Ended(domain::Ending::Done(domain::TaskResult::Report {
            raised: Box::new([]),
            words: b"done".as_slice().into(),
        }));
        let ended = domain::Stored::Ended(Box::new(task));
        assert_eq!(saved_tasks(&ended), Ok(ended));
    }
}

#[test]
fn an_empty_bound_vocabulary_is_distinct_from_an_absent_vocabulary() {
    let mut row = current_record();
    let agent = row.agent_mut().unwrap();
    agent.llm = Some(domain::LlmChoice {
        main: Some(domain::ModelEffort { model: 1, effort: None, speed: None }),
        subagents: Some(Box::new([])),
        later: None,
        account: None,
    });
    for names in [None, Some(Box::from([]))] {
        row.agent_mut().unwrap().effort_names = names;
        let live = live_record(row.clone());
        assert_eq!(saved_tasks(&live).as_ref(), Ok(&live));
        let mut ended = row.clone();
        ended.phase = domain::Phase::Ended(domain::Ending::Failed { reason: Box::from(b"ended".as_slice()) });
        let ended = domain::Stored::Ended(Box::new(ended));
        assert_eq!(saved_tasks(&ended).as_ref(), Ok(&ended));
    }
}

#[test]
fn amendment_snapshots_keep_distinct_names_at_the_same_position() {
    let mut history = fixtures::task_history();
    let amendment = history.amendment.as_mut().unwrap();
    let main = domain::ModelEffort { model: 1, effort: Some(0), speed: None };
    let subagent = domain::ModelEffort { model: 2, effort: None, speed: None };
    let choice = domain::LlmChoice {
        main: Some(main),
        subagents: Some(Box::new([subagent])),
        later: Some(domain::LlmLater { main: Some(main), subagents: Some(Box::new([])) }),
        account: Some(41),
    };
    amendment.before.llm = Some(choice.clone());
    amendment.after.llm = Some(choice);
    let unbound_bytes = domain::stored_bytes(&domain::Stored::History(history.clone())).unwrap();
    let amendment = history.amendment.as_mut().unwrap();
    let before = domain::SavedEffort {
        model: main.model,
        position: main.effort,
        name: skein_lib::Name::from_checked(b"medium"),
        held_default: false,
    };
    let after = domain::SavedEffort { name: skein_lib::Name::from_checked(b"high"), held_default: true, ..before };
    let fallback = domain::SavedEffort { model: subagent.model, position: None, name: None, held_default: true };
    amendment.before.effort_names = Some(Box::new([before]));
    amendment.after.effort_names = Some(Box::new([after, fallback]));
    let row = domain::Stored::History(history);
    assert_eq!(saved_tasks(&row).as_ref(), Ok(&row));
    assert_eq!(
        domain::stored_bytes(&row).unwrap() - unbound_bytes,
        3 * u64::try_from(size_of::<domain::SavedEffort>()).unwrap()
    );
}

#[test]
fn flat_task_records_round_trip_byte_for_byte() {
    flat_rows::round_trip();
}

#[test]
fn stored_fields_outside_the_executor_part_are_refused() {
    flat_rows::refuse_foreign_fields();
}

#[test]
fn task_records_store_kept_answers_and_results_apart_in_number_order() {
    const SLOTS: u32 = 5; // a waiting word and four unrecorded messages
    let names = fixtures::configured_model_names(&[b"first", b"second", b"third"]);
    let limits = wire::Limits { task_interests_inbox: SLOTS, ..tasks_limits() };
    let words = |number| domain::Word { from: domain::Party::Person(3), ..fixtures::task_word(number) };
    let mut record = current_record();
    record.questions = Box::new([]);
    let receipt = domain::Heard { attempt: 2, at: Wall::from_nanos(64) };
    record.agent_mut().expect("agent task").unrecorded = Box::new(
        [
            words(7),
            domain::Word {
                from: domain::Party::Task(2),
                kind: domain::MessageKind::Answer { question: 5 },
                words: b"The answer".as_slice().into(),
                at: Wall::from_nanos(63),
                hits: 0,
                eligible: false,
                ..fixtures::task_word(9)
            },
            domain::Word {
                from: domain::Party::Task(8),
                kind: domain::MessageKind::Result(domain::ResultKind::Failed),
                ..fixtures::task_word(10)
            },
            words(12),
        ]
        .map(|word| domain::KeptMessage::new(word, receipt)),
    );
    record.last_message = 12;
    record.agent_mut().expect("agent task").words_woken = 9;
    let live = live_record(record.clone());
    record.phase = domain::Phase::Ended(domain::Ending::Done(domain::TaskResult::Report {
        raised: Box::new([]),
        words: b"closed".as_slice().into(),
    }));
    let ended = domain::Stored::Ended(Box::new(record));
    for stored in [live, ended] {
        let bytes = tasks::encode(&stored, &limits, &names).expect("task fits");
        let row = wire::Row::decode(&limits, &mut skein_lib::Reader::new(&bytes)).expect("task row");
        let interests = if let wire::Value::LiveHot(hot) = &row.value {
            &hot.interests
        } else if let wire::Value::EndedTalk(ended) = &row.value {
            &ended.record.interests
        } else {
            panic!("live or ended task record")
        };
        let [wire::InboxItem::Word(_), wire::InboxItem::Unrecorded(first), wire::InboxItem::Unrecorded(last)] =
            interests.inbox.as_slice()
        else {
            panic!("only words use InboxItem::Unrecorded: {:?}", interests.inbox);
        };
        assert_eq!([first.number, last.number], [7, 12]);
        let [answer] = interests.unrecorded_answers.as_slice() else { panic!("one kept answer") };
        assert_eq!(answer.number, 9);
        let [result] = interests.unrecorded_results.as_slice() else { panic!("one kept result") };
        assert_eq!(result.number, 10);
        if let wire::Value::EndedTalk(ended) = row.value {
            // The Ended tag holds BeforeTalk directly.
            let ended_row = wire::Row { value: wire::Value::Ended(ended.record), models: row.models };
            let bytes = ended_row.encode(&limits).expect("ended task without talk fits");
            assert_eq!(tasks::decode(&bytes, &limits, &names), Ok(stored.clone()));
        }
        let decoded = if let domain::Stored::Live(row) = &stored {
            let cold = crate::codec::encode(&fixtures::cold_task(row), &fixtures::codec_limits(), &names).unwrap();
            tasks::decode_live(&bytes, &cold, &limits, &names)
        } else {
            tasks::decode(&bytes, &limits, &names)
        };
        assert_eq!(decoded, Ok(stored));
    }
}

#[test]
fn a_live_task_round_trips_its_news_wait() {
    let mut record = current_record();
    record.phase = domain::Phase::Active(domain::Active::Idle);
    record.phase_since = Wall::from_nanos(80);
    record.agent_mut().expect("agent task").news_wait =
        Some(domain::NewsWait { since: Wall::from_nanos(41), quiet_wakes: 3 });
    let row = live_record(record);
    assert_eq!(saved_tasks(&row), Ok(row));
}

#[test]
fn a_task_inbox_round_trips_passed_and_ordinary_words() {
    let mut record = current_record();
    record.inbox = Box::new([
        domain::Word { passed: Some(domain::Passed { task: 7, requester: true }), ..fixtures::task_word(5) },
        domain::Word { passed: Some(domain::Passed { task: 9, requester: false }), ..fixtures::task_word(7) },
        fixtures::task_word(11),
    ]);
    let row = live_record(record);
    assert_eq!(saved_tasks(&row), Ok(row));
}

#[test]
fn question_positions_and_offers_round_trip_their_holdings_and_context() {
    const QUESTION: u64 = 41;
    const HOLDER: u64 = 19;
    const COVER: u64 = 23;
    const SINCE: Wall = Wall::from_nanos(20);
    for (until, condition) in [
        (domain::DeferUntil::Answer { question: 43 }, None),
        (domain::DeferUntil::Task { task: 29 }, Some(2)),
        (domain::DeferUntil::At { at: Wall::from_nanos(31) }, Some(3)),
    ] {
        let mut record = current_record();
        let deferral = domain::Deferral {
            until,
            words: Box::new([b'w'; 200]),
            since: SINCE,
            attempt: 3,
            condition,
            met: Some(52),
        };
        let holding = domain::HoldingState {
            heard: Some(domain::Heard { attempt: 2, at: Wall::from_nanos(10) }),
            reminder: None,
            reminded: true,
            deferral: Some(deferral.clone()),
            mark: Some(SINCE),
            ..domain::HoldingState::EMPTY
        };
        record.question_lines = Box::new([domain::QuestionLine {
            message: QUESTION,
            line: 7,
            answer: None,
            resolution: None,
            holding: Some(holding.clone()),
        }]);
        record.questions = Box::new([domain::QuestionCredit {
            number: QUESTION,
            answerer: domain::Party::Task(HOLDER),
            asked: domain::Party::Task(HOLDER),
            line: 11,
            passed: Some(domain::Passed { task: 6, requester: false }),
            offer: Some(domain::QuestionOffer {
                holder: domain::EscalationHolder::Task(COVER),
                since: SINCE,
                relay: Some(domain::QuestionRelay { entry: 51, words: b"Please answer".as_slice().into() }),
                holding: Some(holding),
                context: Some(domain::Deferral { condition: None, met: None, ..deferral }),
            }),
        }]);
        let row = live_record(record);
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}

#[test]
fn live_tasks_keep_their_cadence_and_turn_or_no_cadence() {
    const TURN: Wall = Wall::from_nanos(1_797_228_000_000_000_000);
    let cadence =
        domain::Cadence { anchor: Wall::from_nanos(1_796_623_200_000_000_000), period: Duration::from_secs(604_800) };
    for state in [Some(domain::CadenceState { cadence, last_turn: TURN }), None] {
        let mut record = current_record();
        record.flags.ended_by = domain::EndedBy::Standing;
        record.flags.conversation = false;
        record.tracked = None;
        record.agent_mut().expect("agent task").cadence = state;
        let row = live_record(record);
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}

#[test]
fn a_cadence_message_round_trips_its_turn() {
    const TURN: Wall = Wall::from_nanos(1_797_228_000_000_000_000);
    let mut word = fixtures::task_word(5);
    word.kind = domain::MessageKind::Cadence { turn: TURN };
    word.words = Box::new([]);
    word.from = domain::Party::Deployment { project: 3 };
    let row = activity(domain::Line::Heard(word));
    assert_eq!(saved_tasks(&row), Ok(row));
}

#[test]
fn a_live_task_round_trips_its_parked_result() {
    for parked in [
        domain::TaskResult::Report { raised: Box::new([]), words: b"delivered".as_slice().into() },
        domain::TaskResult::Failure { reason: b"stuck".as_slice().into() },
    ] {
        let mut record = current_record();
        record.flags.ended_by = domain::EndedBy::Closer(domain::Closer { connector: 1, code: 6 });
        record.agent_mut().expect("agent task").parked_result = Some(parked);
        let row = live_record(record);
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}

#[test]
fn live_and_ended_application_delegates_keep_their_origin() {
    let mut record = current_record();
    record.application_delegate = true;
    let live = live_record(record.clone());
    assert_eq!(saved_tasks(&live), Ok(live));
    record.phase = domain::Phase::Ended(domain::Ending::Done(domain::TaskResult::Report {
        raised: Box::new([]),
        words: b"closed".as_slice().into(),
    }));
    let ended = domain::Stored::Ended(Box::new(record));
    assert_eq!(saved_tasks(&ended), Ok(ended));
}

fn a_task_records_label_flags_and_last_activity_read_back() {
    for (ended_by, conversation) in [(domain::EndedBy::Result, false), (domain::EndedBy::Requester, true)] {
        let mut record = current_record();
        record.label = 0x0102_0304;
        record.flags =
            domain::Flags { ended_by, conversation, listed: true, retention: domain::Retention::ForgottenOnceRead };
        record.last_activity = Wall::from_nanos(9_000_000_000);
        let row = live_record(record);
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}
// TaskInterests.subscriptions in `jig/crates/jig-protocol-store-tasks/schema/tasks-v13.schema`.
const SUBSCRIPTIONS_CEILING: u32 = 64;

fn record_with_subscriptions(count: u32) -> domain::Stored {
    let mut record = current_record();
    let mut subscriptions = skein_lib::List::with_capacity(count);
    for number in 1..=u64::from(count) {
        subscriptions
            .push(domain::Subscription {
                number,
                kind: domain::SubscriptionKind::Topic { connector: 1, topic: number },
            })
            .expect("fixture interest");
    }
    record.subscriptions = subscriptions.into_boxed();
    live_record(record)
}

#[test]
fn task_subscriptions_at_the_schema_ceiling_read_back() {
    let row = record_with_subscriptions(SUBSCRIPTIONS_CEILING);
    assert_eq!(saved_tasks(&row), Ok(row));
}

#[test]
fn task_subscriptions_past_the_schema_ceiling_are_refused() {
    let row = record_with_subscriptions(SUBSCRIPTIONS_CEILING + 1);
    let names = fixtures::configured_model_names(&[b"first", b"second", b"third"]);
    assert_eq!(
        tasks::encode(&row, &tasks_limits(), &names),
        Err(bound_problem(wire::paths::TASK_INTERESTS_SUBSCRIPTIONS))
    );
}

fn a_live_task_record_reads_back_whole() {
    for (reasons, offered) in [
        (domain::Reasons::QUESTION.union(domain::Reasons::TIMER), domain::Reasons::WORDS),
        (domain::Reasons::EMPTY, domain::Reasons::EMPTY),
    ] {
        let mut record = fixtures::task_record();
        record.run_mut().expect("hosted fixture").reasons = reasons;
        record.run_mut().expect("hosted fixture").offered = offered;
        record.agent_mut().expect("agent fixture").llm.as_mut().expect("fixture choice").later =
            Some(domain::LlmLater {
                main: Some(domain::ModelEffort {
                    model: 7,
                    effort: Some(1),
                    speed: skein_lib::Name::from_checked(b"standard"),
                }),
                subagents: Some(Box::new([domain::ModelEffort {
                    model: 0,
                    effort: None,
                    speed: skein_lib::Name::from_checked(b"ultrafast"),
                }])),
            });
        let row = domain::Stored::Live(Box::new(record));
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}
/// Suspensions keep their cause, window and clock accounting in all task rows (executors.md, 6.2).
#[test]
fn suspended_ends_and_task_gaps_read_back() {
    for why in [domain::SuspendWhy::Stopped, domain::SuspendWhy::Restarted] {
        let end = domain::EndKind::Suspended { worker: 2, why };
        let mut record = current_record();
        record.run_mut().expect("hosted fixture").suspension =
            Some(domain::Suspension { worker: 2, since: Wall::from_nanos(100), until: Wall::from_nanos(130) });
        record.run_mut().expect("hosted fixture").suspended = 17;
        record.run_mut().expect("hosted fixture").restarted = why == domain::SuspendWhy::Restarted;
        record.run_mut().expect("hosted fixture").open_attempt = Some(domain::OpenAttempt {
            sources: None,
            guide_limit: 0,
            attempt: 3,
            claimed: Some(Wall::from_nanos(80)),
            started: Some(Wall::from_nanos(90)),
            from: 1,
            end: Some(end.clone()),
        });
        let row = live_record(record);
        assert_eq!(saved_tasks(&row), Ok(row));
        let row =
            activity(domain::Line::RunEnded { attempt: 3, end: end.clone(), spent: 7, bound: None, cut: Box::new([]) });
        assert_eq!(saved_tasks(&row), Ok(row));
        let row = domain::Stored::Attempt(domain::AttemptRow {
            sources: None,
            task: 17,
            attempt: 3,
            claimed: Some(Wall::from_nanos(80)),
            started: Some(Wall::from_nanos(90)),
            ended: Some(Wall::from_nanos(100)),
            end: Some(end),
            phases: Some(2),
        });
        assert_eq!(saved_tasks(&row), Ok(row));
        super::end_round_trip(domain::End::Suspended(domain::Suspended {
            worker: 2,
            why,
            window: Duration::from_secs(30),
        }));
    }
}

#[test]
fn a_task_record_with_started_from_dependencies_reads_back() {
    let mut record = fixtures::task_record_with_part(domain::ExecutorPart::new(PROCEDURE));
    record.proposal = None;
    record.dependencies = Box::new([19, 23]);
    record.waiting_on = Box::new([19]);
    record.procedure_mut().expect("procedure task fixture").started_from = Box::new([23, 19]);
    let row = live_record(record);
    assert_eq!(saved_tasks(&row), Ok(row));
}
fn an_ended_task_with_its_result_reads_back() {
    let mut record = fixtures::task_record();
    record.settings = domain::SettingsRevision { task: 5, run: None };
    record.phase = domain::Phase::Ended(domain::Ending::Done(domain::TaskResult::Report {
        raised: Box::new([]),
        words: Box::from(b"result".as_slice()),
    }));
    let row = domain::Stored::Ended(Box::new(record));
    assert_eq!(saved_tasks(&row), Ok(row));
}
fn an_activity_line_of_each_kind_reads_back() {
    for fresh in [
        None,
        Some(domain::Fresh::Moved),
        Some(domain::Fresh::Closed),
        Some(domain::Fresh::Cut),
        Some(domain::Fresh::Limit),
        Some(domain::Fresh::Session),
    ] {
        let row = activity(domain::Line::RunBegan { attempt: 3, why: domain::Why::Ready, resumed: false, fresh });
        assert_eq!(saved_tasks(&row), Ok(row));
    }
    for line in [
        domain::Line::Words {
            message: 5,
            by: domain::Party::Person(31),
            kind: domain::MessageKind::Question,
            words: Box::from(b"question".as_slice()),
        },
        domain::Line::Heard(fixtures::task_word(5)),
        domain::Line::Notified { recipient: domain::Party::Task(19), word: fixtures::task_word(5) },
        domain::Line::RunBegan {
            fresh: None,
            attempt: 3,
            why: domain::Why::Retry { tries: fixtures::task_record().tries() },
            resumed: true,
        },
        domain::Line::RunEnded {
            attempt: 3,
            end: domain::EndKind::Failed { class: domain::Class::Lost, invalid_result: None, unreadable: None },
            spent: 7,
            bound: None,
            cut: Box::new([]),
        },
        domain::Line::Turn { reply: 37, attempt: 3, turn: 5, read: Some(5) },
        domain::Line::Decided {
            revision: 3,
            proposal: Some(domain::DecidedProposal { number: 7, made: true }),
            llm: None,
        },
        domain::Line::Milestone { position: 13 },
    ] {
        let row = activity(line);
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}
#[test]
fn a_stored_decision_keeps_its_choice_when_present() {
    use skein_lib::Name;
    const REVISION: u64 = 3;
    const ACCOUNT: u32 = 17;
    let model = |name: &[u8]| domain::DecidedModel { model: name.into(), effort: None, speed: None };
    let choice = domain::DecidedLlm {
        account: Some(ACCOUNT),
        main: Some(domain::DecidedModel {
            effort: Name::from_checked(b"high"),
            speed: Name::from_checked(b"fast"),
            ..model(b"archived")
        }),
        subagents: Some(Box::new([model(b"helper")])),
        later: Some(domain::DecidedLlmLater {
            main: Some(model(b"later")),
            subagents: Some(Box::new([model(b"later-helper")])),
        }),
    };
    for llm in [None, Some(Box::new(choice))] {
        let row = activity(domain::Line::Decided { revision: REVISION, proposal: None, llm });
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}

#[test]
fn an_older_stored_decision_has_no_choice() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::{Buffer, Reader, Writer};
    const RECORD: &[u8] = b"DecidedLine";
    const PREVIOUS: &[u8] = b"family jig-store-tasks 13\n\
        record DecidedProposal { number: u64 made: bool }\n\
        record DecidedLine { revision: u64 proposal: option DecidedProposal }\n";
    const REVISION: u64 = 3;
    const PROPOSAL: u64 = 7;
    const OLD_BYTES: usize = 2 * size_of::<u64>() + 2 * size_of::<u8>();
    let old = schema::parse(PREVIOUS).unwrap();
    let new = schema::parse(jig_protocol_store_tasks::SCHEMA.as_bytes()).unwrap();
    let before = old.root(RECORD, None).unwrap();
    let after = new.root(RECORD, None).unwrap();
    let plan = Plan::between(Mode::Read, &old, before, &[], &new, after, &[]).expect("old decisions take the default");
    let mut previous = Writer::new(OLD_BYTES);
    previous.put(&REVISION.to_be_bytes()).unwrap();
    previous.put(&[1]).unwrap(); // Present proposal.
    previous.put(&PROPOSAL.to_be_bytes()).unwrap();
    previous.put(&[1]).unwrap(); // Making line.
    let limits = tasks_limits();
    let mut bytes = Buffer::with_capacity(u32::try_from(wire::DecidedLine::encoded_bound(&limits).unwrap()).unwrap());
    let mut work = Workspace::new();
    assert!(work.fit(&plan));
    plan.convert(&previous.finish(), &mut bytes, &mut work).unwrap();
    let mut reader = Reader::new(bytes.as_slice());
    assert_eq!(
        wire::DecidedLine::decode(&limits, &mut reader),
        Ok(wire::DecidedLine {
            revision: REVISION,
            proposal: Some(wire::DecidedProposal { number: PROPOSAL, made: true }),
            llm: None,
        })
    );
    assert_eq!(reader.remaining(), 0);
}

#[test]
fn older_stored_run_ends_default_to_no_bound_or_commands() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::{Buffer, Reader, Writer};
    const RECORD: &[u8] = b"EndedLine";
    // The old parked line, with no trailing metadata fields.
    const PREVIOUS: &[u8] = b"family jig-store-tasks 13\n\
        enum EndKind { parked }\n\
        record EndedLine { attempt: u64 end: EndKind spent: u64 }\n";
    const ATTEMPT: u64 = 3;
    const SPENT: u64 = 7;
    const PARKED_TAG: u8 = 0;
    // Two u64 fields with the parked tag between them.
    const OLD_BYTES: usize = 2 * size_of::<u64>() + size_of::<u8>();
    let old = schema::parse(PREVIOUS).expect("old line shape");
    let new = schema::parse(jig_protocol_store_tasks::SCHEMA.as_bytes()).expect("current task family");
    let before = old.root(RECORD, None).expect("old end line");
    let after = new.root(RECORD, None).expect("current end line");
    let plan = Plan::between(Mode::Read, &old, before, &[], &new, after, &[]).expect("added fields take defaults");
    let mut previous = Writer::new(OLD_BYTES);
    previous.put(&ATTEMPT.to_be_bytes()).expect("attempt");
    previous.put(&[PARKED_TAG]).expect("parked tag");
    previous.put(&SPENT.to_be_bytes()).expect("spend");
    let previous = previous.finish();
    let limits = tasks_limits();
    let mut bytes = Buffer::with_capacity(
        u32::try_from(wire::EndedLine::encoded_bound(&limits).expect("bounded line")).expect("line's bound fits"),
    );
    let mut work = Workspace::new();
    assert!(work.fit(&plan));
    plan.convert(&previous, &mut bytes, &mut work).expect("old end line converts");
    let mut reader = Reader::new(bytes.as_slice());
    assert_eq!(
        wire::EndedLine::decode(&limits, &mut reader),
        Ok(wire::EndedLine {
            attempt: ATTEMPT,
            end: wire::EndKind::Parked,
            spent: SPENT,
            bound: None,
            cut: skein_lib::List::with_capacity(0),
        })
    );
    assert_eq!(reader.remaining(), 0);
}

fn each_terminal_activity_kind_reads_back() {
    for end in
        [domain::EndKind::Parked, domain::EndKind::Finished, domain::EndKind::Cancelled, domain::EndKind::Refused]
    {
        let row = activity(domain::Line::RunEnded { attempt: 3, end, spent: 7, bound: None, cut: Box::new([]) });
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}
fn each_index_row_reads_back() {
    for row in [
        domain::Stored::Update(domain::Update {
            party: 31,
            at: Wall::from_nanos(41),
            task: 17,
            object: domain::UpdateObject::Result,
        }),
        domain::Stored::Update(domain::Update {
            party: 31,
            at: Wall::from_nanos(41),
            task: 17,
            object: domain::UpdateObject::Reply { message: domain::Newest::of(37), activity: domain::Newest::of(29) },
        }),
        domain::Stored::Update(domain::Update {
            party: 31,
            at: PROPOSAL_UPDATED_AT,
            task: 17,
            object: domain::UpdateObject::Proposal { proposal: domain::Newest::of(43) },
        }),
        domain::Stored::Result(domain::ResultRow { party: 31, position: 43, task: 17 }),
        domain::Stored::EndedDelegate(domain::Edge { requester: 17, task: 19 }),
        domain::Stored::Delegate(domain::Edge { requester: 17, task: 19 }),
        domain::Stored::EndedByParty(domain::EndedByParty {
            party: 31,
            label: 3,
            ended_at: Wall::from_nanos(41),
            task: 17,
        }),
        domain::Stored::EndedByProject(domain::EndedByProject {
            project: 31,
            label: 3,
            ended_at: Wall::from_nanos(41),
            task: PROJECT_INDEX_TASK,
        }),
        domain::Stored::EndedWorkByProject(domain::EndedWorkByProject {
            project: u32::MAX,
            ended_at: Wall::from_nanos(u64::MAX),
            task: PROJECT_INDEX_TASK,
        }),
        domain::Stored::EndedTrackedByProject(domain::EndedTrackedByProject {
            project: u32::MAX,
            ended_at: Wall::from_nanos(u64::MAX),
            task: PROJECT_INDEX_TASK,
        }),
    ] {
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}
fn each_stub_status_reads_back() {
    for phase in [domain::Status::Done, domain::Status::Failed, domain::Status::Cancelled] {
        let row = domain::Stored::Stub(domain::Stub { task: 17, phase, result: Token::new(19) });
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}
fn each_message_kind_reads_back() {
    for kind in [
        domain::MessageKind::Escalation { task: 17, revision: 3 },
        domain::MessageKind::Proposal { proposer: 17, proposal: 43, kind: domain::ProposalKind::Widen },
        domain::MessageKind::PersonStalled { task: 19 },
        domain::MessageKind::ProposalDecision { proposal: 43, accepted: false },
        domain::MessageKind::SettingsDecision {
            proposal: 43,
            outcome: domain::SettingsOutcome::Accepted { revision: 2 },
        },
        domain::MessageKind::SettingsDecision { proposal: 43, outcome: domain::SettingsOutcome::Rejected },
        domain::MessageKind::SettingsDecision { proposal: 43, outcome: domain::SettingsOutcome::Stale { newest: 3 } },
        domain::MessageKind::Words,
        domain::MessageKind::EffectNotMade { entry: 11 },
        domain::MessageKind::FinishRequested { revision: 1 },
        domain::MessageKind::Amendment { revision: 3 },
        domain::MessageKind::Question,
        domain::MessageKind::Answer { question: 5 },
        domain::MessageKind::Notice { subscription: 109, target: 19, state: domain::NoticeState::Held { revision: 1 } },
        domain::MessageKind::Timer { subscription: 109 },
        domain::MessageKind::News { subscription: 109, class: domain::NewsClass::Wakes },
        domain::MessageKind::Result(domain::ResultKind::Report { raised: Box::new([]) }),
    ] {
        let row = message_row(kind);
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}
fn each_result_message_kind_reads_back() {
    for kind in [
        domain::ResultKind::Approved { state: Box::from(b"state".as_slice()), words_present: true },
        domain::ResultKind::Report { raised: Box::new([]) },
        domain::ResultKind::Verdict {
            raised: Box::new([]),
            code: 7,
            fields: Box::new([domain::ResultField {
                name: Box::from(b"field".as_slice()),
                value: Box::from(b"value".as_slice()),
            }]),
        },
        domain::ResultKind::Change { raised: Box::new([]), connector: 2, kind: 3, resource: 11 },
        domain::ResultKind::Failed,
        domain::ResultKind::Cancelled,
    ] {
        let row = message_row(domain::MessageKind::Result(kind));
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}
fn each_notice_state_reads_back() {
    for state in [
        domain::NoticeState::Held { revision: 1 },
        domain::NoticeState::Done,
        domain::NoticeState::Failed,
        domain::NoticeState::Cancelled,
        domain::NoticeState::Unreadable,
    ] {
        let row = message_row(domain::MessageKind::Notice { subscription: 109, target: 19, state });
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}
fn each_news_class_reads_back() {
    for class in [domain::NewsClass::Wakes, domain::NewsClass::Kept, domain::NewsClass::Dropped] {
        let row = message_row(domain::MessageKind::News { subscription: 109, class });
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}
fn each_escalation_state_reads_back() {
    for escalation in [
        domain::Escalation::Unheld { revision: 3 },
        domain::Escalation::Routing { revision: 5 },
        domain::Escalation::Rejected {
            revision: 7,
            by: domain::EscalationDecider::Person(31),
            reason: Box::from(b"rejected".as_slice()),
        },
    ] {
        let mut record = current_record();
        record.escalation = escalation;
        let row = live_record(record);
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}
fn each_escalation_holder_reads_back() {
    for holder in [
        domain::EscalationHolder::Task(19),
        domain::EscalationHolder::Person(31),
        domain::EscalationHolder::Role { project: 3, role: 7 },
    ] {
        let mut record = current_record();
        record.escalation =
            domain::Escalation::Waiting { revision: 3, holder, entry: 43, since: Wall::from_nanos(47), holding: None };
        let row = live_record(record);
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}
fn each_invalid_result_reason_reads_back() {
    for reason in [
        domain::InvalidResult::Form,
        domain::InvalidResult::Verdict,
        domain::InvalidResult::Words,
        domain::InvalidResult::Change,
        domain::InvalidResult::Followups,
    ] {
        let mut record = current_record();
        record.run_mut().expect("hosted fixture").invalid_result = Some(reason);
        let row = live_record(record);
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}
#[test]
fn a_failed_end_reads_back_with_or_without_unreadable_words() {
    for unreadable in [Some(Box::from("résultat illisible".as_bytes())), None] {
        let row = activity(domain::Line::RunEnded {
            attempt: 3,
            end: domain::EndKind::Failed { class: domain::Class::Invalid, invalid_result: None, unreadable },
            spent: 7,
            bound: None,
            cut: Box::new([]),
        });
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}

fn each_subscription_kind_reads_back() {
    for kind in [
        domain::SubscriptionKind::Task { target: 19, held: true, result: false },
        domain::SubscriptionKind::Timer { at: Wall::from_nanos(59), period: Some(Duration::from_nanos(3)) },
        domain::SubscriptionKind::Timer { at: Wall::from_nanos(59), period: None },
        domain::SubscriptionKind::Topic { connector: 2, topic: 113 },
    ] {
        let mut record = current_record();
        record.subscriptions = Box::new([domain::Subscription { number: 109, kind }]);
        let row = live_record(record);
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}
fn a_task_record_without_optional_values_reads_back() {
    let mut record = fixtures::task_record();
    let agent = record.agent_mut().expect("agent fixture");
    agent.instructions = None;
    agent.llm = None;
    record.grace = None;
    record.run_mut().expect("hosted fixture").run_since = None;
    record.run_mut().expect("hosted fixture").retry_notice = None;
    record.ended_at = None;
    record.proposal = None;
    record.tracked = None;
    record.hold_wait_since = None;
    record.run_mut().expect("hosted fixture").last_answer = None;
    record.run_mut().expect("hosted fixture").invalid_result = None;
    record.question_lines =
        Box::new([domain::QuestionLine { message: 5, line: 7, answer: None, resolution: None, holding: None }]);
    let row = live_record(record);
    assert_eq!(saved_tasks(&row), Ok(row));
}
fn a_task_record_at_its_inbox_bound_reads_back() {
    let mut record = fixtures::task_record();
    let mut first = fixtures::task_word(5);
    first.words = skein_lib::bytes::zeroed(16);
    let mut second = fixtures::task_word(7);
    second.words = skein_lib::bytes::zeroed(16);
    record.inbox = Box::new([first, second]);
    let row = live_record(record);
    assert_eq!(saved_tasks(&row), Ok(row));
}
#[test]
fn kept_answers_still_share_the_inbox_count() {
    let limits = tasks_limits();
    let wider = wire::Limits { task_interests_inbox: 5, ..limits };
    let names = fixtures::configured_model_names(&[b"first", b"second", b"third"]);
    let mut record = current_record();
    record.inbox = Box::new([fixtures::task_word(5), fixtures::task_word(7), fixtures::task_word(11)]);
    // Three waiting words, the fixture's credit and one kept answer need five slots.
    record.agent_mut().expect("agent task").unrecorded = Box::new([domain::KeptMessage {
        word: domain::Word { kind: domain::MessageKind::Answer { question: 3 }, ..fixtures::task_word(9) },
        state: domain::HoldingState::EMPTY,
    }]);
    let row = domain::Stored::Ended(Box::new(record));
    let bound = bound_problem(wire::paths::TASK_INTERESTS_INBOX);
    let bytes = tasks::encode(&row, &wider, &names).expect("within wider count");
    assert_eq!(tasks::encode(&row, &limits, &names), Err(bound));
    assert_eq!(tasks::decode(&bytes, &limits, &names), Err(bound));
}

#[test]
fn a_task_record_past_its_inbox_count_is_refused() {
    let mut record = fixtures::task_record();
    record.inbox = Box::new([
        fixtures::task_word(5),
        fixtures::task_word(7),
        fixtures::task_word(11),
        fixtures::task_word(13),
        fixtures::task_word(17),
    ]);
    assert_eq!(
        tasks::encode(
            &live_record(record),
            &tasks_limits(),
            &fixtures::configured_model_names(&[b"first", b"second", b"third"])
        ),
        Err(bound_problem(wire::paths::TASK_INTERESTS_INBOX))
    );
}
#[test]
fn a_task_record_inbox_decoded_above_its_count_is_refused() {
    let limits = tasks_limits();
    let mut wider = limits;
    // Four words plus the fixture credit exceed the ordinary four-item bound.
    wider.task_interests_inbox = 5;
    let mut record = fixtures::task_record();
    record.inbox =
        Box::new([fixtures::task_word(5), fixtures::task_word(7), fixtures::task_word(11), fixtures::task_word(13)]);
    let bytes = tasks::encode(
        &live_record(record),
        &wider,
        &fixtures::configured_model_names(&[b"first", b"second", b"third"]),
    )
    .expect("within wider count");
    assert_eq!(
        tasks::decode(&bytes, &limits, &fixtures::configured_model_names(&[b"first", b"second", b"third"])),
        Err(bound_problem(wire::paths::TASK_INTERESTS_INBOX))
    );
}
#[test]
fn record_count_limits_past_the_schema_ceilings_are_refused() {
    for field in 0_u8..5 {
        let mut limits = fixtures::TASKS_LIMITS;
        match field {
            0 => limits.inbox_messages = u32::MAX,
            1 => limits.delegates = u32::MAX,
            2 => limits.references = u32::MAX,
            3 => limits.saved_resources = u32::MAX,
            _ => limits.authority_segments = u32::MAX,
        }
        assert_eq!(tasks::limits(&limits), None);
    }
}

#[test]
fn the_configured_subscription_bound_leaves_the_stored_ceiling() {
    for subscriptions in [0, u32::MAX] {
        let limits = domain::Limits { subscriptions, ..fixtures::TASKS_LIMITS };
        let stored = tasks::limits(&limits).expect("stored limits independent of subscription admission");
        assert_eq!(
            stored.task_interests_subscriptions,
            wire::CEILINGS.task_interests_subscriptions,
            "tasks.subscriptions = {subscriptions}"
        );
    }
}

fn a_result_word_uses_the_larger_shared_word_bound() {
    let mut record = fixtures::task_record();
    let mut word = fixtures::task_word(5);
    word.kind = domain::MessageKind::Result(domain::ResultKind::Report { raised: Box::new([]) });
    word.words = skein_lib::bytes::zeroed(32);
    record.inbox = Box::new([word]);
    let row = live_record(record);
    assert_eq!(saved_tasks(&row), Ok(row));
}
fn activity_words(bytes: usize) -> domain::Stored {
    let mut words = skein_lib::bytes::zeroed(bytes);
    words.fill(b'w');
    activity(domain::Line::Words { message: 5, by: domain::Party::Person(31), kind: domain::MessageKind::Words, words })
}

#[test]
fn an_activity_words_line_at_its_word_bound_reads_back_whole() {
    let bound = skein_lib::length::usize_of(fixtures::TASKS_LIMITS.spoken_words_bytes());
    let row = activity_words(bound);
    assert_eq!(saved_tasks(&row), Ok(row));
}

#[test]
fn an_activity_words_line_past_its_own_word_bound_is_refused() {
    let bound = skein_lib::length::usize_of(fixtures::TASKS_LIMITS.spoken_words_bytes());
    let row = activity_words(bound + 1);
    assert_eq!(
        tasks::encode(&row, &tasks_limits(), &fixtures::configured_model_names(&[b"first", b"second", b"third"])),
        Err(bound_problem(wire::paths::ACTIVITY_WORDS_WORDS))
    );
}
fn a_person_wait_without_a_stall_notice_reads_back() {
    let mut record = fixtures::person_task_record();
    record.person_mut().expect("person task fixture").person_wait.as_mut().expect("fixture wait").notice = None;
    let row = live_record(record);
    assert_eq!(saved_tasks(&row), Ok(row));
}

fn live_task_records_read_back_whole() {
    table([
        ("a_live_task_record_reads_back_whole", a_live_task_record_reads_back_whole),
        ("a_task_record_without_optional_values_reads_back", a_task_record_without_optional_values_reads_back),
        ("a_task_record_at_its_inbox_bound_reads_back", a_task_record_at_its_inbox_bound_reads_back),
    ]);
}

type Case = (&'static str, fn());

fn table<const N: usize>(cases: [Case; N]) {
    skein_rows::check(cases, |case| case());
}

#[test]
fn task_records_read_back_as_written() {
    table([
        ("run_reason_bits_refuse_unknown_kinds", run_reason_bits_refuse_unknown_kinds),
        (
            "a_task_records_label_flags_and_last_activity_read_back",
            a_task_records_label_flags_and_last_activity_read_back,
        ),
        ("an_ended_task_with_its_result_reads_back", an_ended_task_with_its_result_reads_back),
        ("an_activity_line_of_each_kind_reads_back", an_activity_line_of_each_kind_reads_back),
        ("each_terminal_activity_kind_reads_back", each_terminal_activity_kind_reads_back),
        ("each_index_row_reads_back", each_index_row_reads_back),
        ("each_stub_status_reads_back", each_stub_status_reads_back),
        ("each_message_kind_reads_back", each_message_kind_reads_back),
        ("each_result_message_kind_reads_back", each_result_message_kind_reads_back),
        ("each_notice_state_reads_back", each_notice_state_reads_back),
        ("each_news_class_reads_back", each_news_class_reads_back),
        ("each_escalation_state_reads_back", each_escalation_state_reads_back),
        ("each_escalation_holder_reads_back", each_escalation_holder_reads_back),
        ("each_invalid_result_reason_reads_back", each_invalid_result_reason_reads_back),
        ("each_subscription_kind_reads_back", each_subscription_kind_reads_back),
        ("a_person_wait_without_a_stall_notice_reads_back", a_person_wait_without_a_stall_notice_reads_back),
        ("live_task_records_read_back_whole", live_task_records_read_back_whole),
        ("a_result_word_uses_the_larger_shared_word_bound", a_result_word_uses_the_larger_shared_word_bound),
    ]);
}

#[test]
fn a_saved_named_deadline_keeps_its_optional_wall_in_both_batch_asks() {
    for (selector, wall) in [
        (jig_domain_people::Deadline::Named, None),
        (jig_domain_people::Deadline::Named, Some(fixtures::DEADLINE)),
        (jig_domain_people::Deadline::Span(Duration::from_secs(5)), Some(fixtures::DEADLINE)),
    ] {
        let mut member = fixtures::people_member();
        member.authority.deadline = wall;
        member.deadline = selector;
        for ask in [
            jig_domain_people::PartyIntent::one(
                jig_domain_people::ApplicationScope::Project(1),
                Op::Create { batch: Batch::People(Box::new([member.clone()])) },
            ),
            jig_domain_people::PartyIntent::one(
                jig_domain_people::ApplicationScope::Project(1),
                Op::Propose {
                    reason: Box::from(b"please".as_slice()),
                    proposed: Proposed::Batch(Batch::People(Box::new([member]))),
                    as_holder: false,
                },
            ),
        ] {
            super::ask_round_trip(ask);
        }
    }
}

#[test]
fn added_dependencies_circle_and_restarted_wait_bound_read_back() {
    let mut record = current_record();
    record.dependencies = Box::new([7, 9]);
    record.waiting_on = Box::new([9]);
    record.added = Box::new([
        domain::Added { task: 7, at: Wall::from_nanos(11), by: domain::Party::Person(13) },
        domain::Added { task: 9, at: Wall::from_nanos(17), by: domain::Party::Task(19) },
    ]);
    record.hold_wait_since = Some(Wall::from_nanos(23));
    record.hold_bound_since = Some(Wall::from_nanos(29));
    record.phase = domain::Phase::Held {
        was: domain::Was::Waiting,
        why: domain::Hold::Circle,
        source: Some(Box::new(domain::HoldSource::Circle(domain::Circle { tasks: Box::new([9, 7]), cut: true }))),
    };
    let row = live_record(record);
    assert_eq!(saved_tasks(&row), Ok(row));
}

#[test]
fn kept_lines_and_met_notices_read_back_and_pending_is_bounded() {
    let limits = tasks_limits();
    let pending = task_numbers(limits.kept_line_pending);
    let row = activity(domain::Line::Kept { attempt: 3, pending, question: None });
    assert_eq!(saved_tasks(&row), Ok(row));
    for removed in [false, true] {
        let row = message_row(domain::MessageKind::Met { dependency: 7, removed });
        assert_eq!(saved_tasks(&row), Ok(row));
    }
    let pending = task_numbers(limits.kept_line_pending + 1);
    let row = activity(domain::Line::Kept { attempt: 3, pending, question: None });
    assert_eq!(tasks::encode(&row, &limits, &[]), Err(bound_problem(wire::paths::KEPT_LINE_PENDING)));
    let mut wider = limits;
    wider.kept_line_pending += 1;
    let bytes = tasks::encode(&row, &wider, &[]).unwrap();
    assert_eq!(tasks::decode(&bytes, &limits, &[]), Err(bound_problem(wire::paths::KEPT_LINE_PENDING)));
}

#[test]
fn question_keeps_notices_and_refusals_read_back() {
    let row = activity(domain::Line::Kept { attempt: 3, pending: Box::new([]), question: Some(u64::MAX) });
    assert_eq!(saved_tasks(&row), Ok(row));
    let row = message_row(domain::MessageKind::QuestionEnded { question: u64::MAX });
    assert_eq!(saved_tasks(&row), Ok(row));
    let problem = domain::Problem::new(Some(3), domain::Refusal::KeptQuestion { question: u64::MAX });
    let bytes = tasks::carried::problem(&problem, &tasks_limits()).unwrap();
    assert_eq!(tasks::carried::read_problem(&bytes, &tasks_limits()), Ok(problem));
}

#[test]
fn circle_and_added_records_refuse_one_past_their_bounds() {
    let limits = tasks_limits();
    let mut record = current_record();
    let mut added = skein_lib::List::with_capacity(limits.task_definition_added + 1);
    for _ in 0..=limits.task_definition_added {
        added.push(domain::Added { task: 7, at: Wall::EPOCH, by: domain::Party::Task(9) }).unwrap();
    }
    record.added = added.into_boxed();
    let row = live_record(record);
    assert_eq!(tasks::encode(&row, &limits, &[]), Err(bound_problem(wire::paths::HOT_DEFINITION_ADDED)));
    let mut record = current_record();
    record.phase = domain::Phase::Held {
        was: domain::Was::Waiting,
        why: domain::Hold::Circle,
        source: Some(Box::new(domain::HoldSource::Circle(domain::Circle {
            tasks: task_numbers(limits.circle_tasks + 1),
            cut: true,
        }))),
    };
    let row = live_record(record);
    assert_eq!(tasks::encode(&row, &limits, &[]), Err(bound_problem(wire::paths::CIRCLE_TASKS)));
    let mut wider = limits;
    wider.circle_tasks += 1;
    let bytes = tasks::encode(&row, &wider, &[]).unwrap();
    assert_eq!(tasks::decode(&bytes, &limits, &[]), Err(bound_problem(wire::paths::CIRCLE_TASKS)));
}

fn task_numbers(count: u32) -> Box<[u64]> {
    let mut numbers = skein_lib::List::with_capacity(count);
    for _ in 0..count {
        numbers.push(7).unwrap();
    }
    numbers.into_boxed()
}

#[test]
fn a_task_outcome_with_or_without_a_room_wait_reads_back() {
    for room_wait in [
        None,
        Some(domain::RoomWait { room: domain::LiveRoom::Deployment, order: 1 }),
        Some(domain::RoomWait { room: domain::LiveRoom::Project(u32::MAX), order: u64::MAX }),
    ] {
        let mut record = current_record();
        record.part = domain::ExecutorPart::new(domain::Executor::Procedure { connector: 1, code: 1 });
        record.phase = domain::Phase::Active(domain::Active::Idle);
        record.procedure_mut().expect("procedure task fixture").room_wait = room_wait;
        let row = live_record(record);
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}

fn run_reason_bits_refuse_unknown_kinds() {
    // Bit 14 is the first bit outside the fourteen stored reasons.
    const UNKNOWN: domain::Reasons = domain::Reasons(1 << 15);
    for (reasons, offered, path) in [
        (UNKNOWN, domain::Reasons::ALL, wire::paths::TASK_RUN_REASONS),
        (domain::Reasons::FIRST, UNKNOWN, wire::paths::TASK_RUN_OFFERED),
    ] {
        let mut record = current_record();
        record.run_mut().expect("hosted fixture").reasons = reasons;
        record.run_mut().expect("hosted fixture").offered = offered;
        assert_eq!(saved_tasks(&live_record(record)), Err(bound_problem(path)));
    }
}

#[test]
fn invalid_run_ends_keep_their_contract_kind_in_store_bytes() {
    for reason in [
        domain::InvalidResult::Form,
        domain::InvalidResult::Verdict,
        domain::InvalidResult::Words,
        domain::InvalidResult::Change,
        domain::InvalidResult::Followups,
    ] {
        let row = activity(domain::Line::RunEnded {
            attempt: 3,
            end: domain::EndKind::Failed {
                class: domain::Class::Invalid,
                invalid_result: Some(reason),
                unreadable: None,
            },
            spent: 7,
            bound: None,
            cut: Box::new([]),
        });
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}

#[test]
fn a_closer_ended_task_record_round_trips() {
    for closer in [Some(41), None] {
        let mut record = current_record();
        record.flags.conversation = false;
        record.flags.ended_by = domain::EndedBy::Closer(domain::Closer { connector: 1, code: 6 });
        record.closer = closer;
        let row = live_record(record);
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}

#[test]
fn standing_sessions_and_activity_round_trip_at_the_words_bound() {
    for session in [
        None,
        Some(domain::Session {
            first: 3,
            reasons: domain::Reasons::FIRST.union(domain::Reasons::WORDS),
            last: Wall::from_nanos(7),
        }),
    ] {
        let mut record = current_record();
        record.flags.conversation = false;
        record.flags.ended_by = domain::EndedBy::Standing;
        record.tracked = None;
        record.agent_mut().expect("agent task").session = session;
        let row = live_record(record);
        assert_eq!(saved_tasks(&row), Ok(row));
    }
    let words = Box::from([b'w'; 512]);
    let row = activity(domain::Line::Stood { attempt: 3, words });
    assert_eq!(saved_tasks(&row), Ok(row));
    for end in [
        domain::SessionEnd::Quiet,
        domain::SessionEnd::Bound,
        domain::SessionEnd::Unoffered,
        domain::SessionEnd::Fresh,
        domain::SessionEnd::Closed,
        domain::SessionEnd::Rules,
    ] {
        let row = activity(domain::Line::SessionEnded { attempt: 3, end });
        assert_eq!(saved_tasks(&row), Ok(row));
    }
    let limits = tasks_limits();
    let words = Box::from([b'w'; 513]);
    let row = activity(domain::Line::Stood { attempt: 3, words });
    assert_eq!(tasks::encode(&row, &limits, &[]), Err(bound_problem(wire::paths::STOOD_LINE_WORDS)));
    let row = activity(domain::Line::Stood { attempt: 3, words: Box::from([b'w'; 512]) });
    let bytes = tasks::encode(&row, &limits, &[]).unwrap();
    let narrower = wire::Limits { stood_line_words: domain::STOOD_WORDS - 1, ..limits };
    assert_eq!(tasks::decode(&bytes, &narrower, &[]), Err(bound_problem(wire::paths::STOOD_LINE_WORDS)));
}

#[test]
fn now_written_round_trips_and_enforces_the_line_bound() {
    let row = activity(domain::Line::NowWritten { attempt: 7, line: Box::from([b'n'; 512]) });
    assert_eq!(saved_tasks(&row), Ok(row.clone()));
    let limits = tasks_limits();
    let bytes = tasks::encode(&row, &limits, &[]).unwrap();
    let narrower = wire::Limits { now_written_line_line: domain::NOW_LINE - 1, ..limits };
    assert_eq!(tasks::decode(&bytes, &narrower, &[]), Err(bound_problem(wire::paths::NOW_WRITTEN_LINE_LINE)));
    let row = activity(domain::Line::NowWritten { attempt: 7, line: Box::from([b'n'; 513]) });
    assert_eq!(tasks::encode(&row, &limits, &[]), Err(bound_problem(wire::paths::NOW_WRITTEN_LINE_LINE)));
}

#[test]
fn rejection_deciders_keep_their_stored_kind() {
    for (by, kind) in [
        (domain::EscalationDecider::Task(31), wire::DeciderKind::Task),
        (domain::EscalationDecider::Person(31), wire::DeciderKind::Person),
    ] {
        let rejection = domain::Escalation::Rejected { revision: 7, by, reason: Box::from(b"leave held".as_slice()) };
        let stored = tasks::state::escalation(&rejection);
        let wire::Escalation::Rejected(record) = &stored else {
            panic!("stored rejection");
        };
        assert_eq!(record.by, 31);
        assert_eq!(record.by_kind, kind);
        assert_eq!(tasks::state::read_escalation(stored), rejection.clone());
        let mut record = current_record();
        record.escalation = rejection;
        let row = live_record(record);
        assert_eq!(saved_tasks(&row), Ok(row));
    }
}

#[test]
fn live_task_rows_round_trip_marks_and_forced_results() {
    let mut record = current_record();
    record.wake_mark = true;
    record.inbox = Box::new([domain::Word {
        forced: true,
        kind: domain::MessageKind::Result(domain::ResultKind::Report { raised: Box::new([]) }),
        ..fixtures::task_word(5)
    }]);
    let row = live_record(record);
    assert_eq!(saved_tasks(&row), Ok(row));
}

#[test]
fn live_rows_round_trip_raised_results_and_messages() {
    const RAISED: &[u8] = b"a\nb";
    let mut record = current_record();
    record.flags.ended_by = domain::EndedBy::Closer(domain::Closer { connector: 1, code: 6 });
    record.agent_mut().expect("agent task").parked_result =
        Some(domain::TaskResult::Report { words: b"Done.".as_slice().into(), raised: RAISED.into() });
    record.inbox = Box::new([domain::Word {
        forced: false,
        kind: domain::MessageKind::Result(domain::ResultKind::Change {
            connector: 1,
            kind: 2,
            resource: 3,
            raised: RAISED.into(),
        }),
        ..fixtures::task_word(5)
    }]);
    let row = live_record(record);
    assert_eq!(saved_tasks(&row), Ok(row));
}

#[test]
fn a_live_task_and_its_decision_keep_left_members() {
    let mut live = fixtures::task_record();
    let choice = live.agent_mut().unwrap().llm.as_mut().unwrap();
    choice.later = Some(domain::LlmLater { main: choice.main, subagents: None });
    choice.main = None;
    choice.subagents = Some(Box::new([]));
    let task = domain::Stored::Live(Box::new(live));
    assert_eq!(saved_tasks(&task), Ok(task));

    let decision = activity(domain::Line::Decided {
        revision: 3,
        proposal: None,
        llm: Some(Box::new(domain::DecidedLlm {
            account: None,
            main: None,
            subagents: Some(Box::new([])),
            later: Some(domain::DecidedLlmLater {
                main: Some(domain::DecidedModel { model: Box::new(*b"later"), effort: None, speed: None }),
                subagents: None,
            }),
        })),
    });
    assert_eq!(saved_tasks(&decision), Ok(decision));
}
