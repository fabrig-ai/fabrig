//! Holdings through both directions of registered store open (jig/docs/design/domain/tasks/holdings.md, 9).
use super::{layouts::*, *};
use skein_lib::Wall;

const ASKER: u64 = 7;
const HOLDER: u64 = 8;
const COVER: u64 = 9;
const QUESTION: u64 = 41;
const SINCE: Wall = Wall::from_nanos(20);
const HOLDING: &str = " droppable holding: option QuestionHolding = none";
const CONTEXT: &str = " droppable context: option QuestionDeferral = none";
const DEFERRAL: &str = " droppable deferral: option DeferralRefusal = none";
const RECEIPT: &str = " droppable heard: option Heard = none droppable mark: option u64 = none";
const HORIZON: &str = " droppable deferral_horizon: option u64 = none";
const AT_REFUSAL: &str = " droppable deferral_at_not_allowed: bool = false";
const WORK_REFUSAL: &str = " droppable deferral_task_not_work: option u64 = none";
const CONNECTOR_HOLDINGS: &str = " droppable connector_holdings: list 128 ConnectorHolding = []";
const WAKES: &str = " wakes: bool = true";
const SUBJECT_ANSWER: &str = " droppable subject: option bytes 64 = none";
const SUBJECT_REFUSAL: &str = " droppable deferral_subject: option bytes 64 = none";
const HEARD: tasks::Heard = tasks::Heard { attempt: 1, at: Wall::from_nanos(10) };

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    Questions,
    Deferrals,
    Receipts,
    ConnectorHoldings,
    BeforeSubjects,
    BeforeOwnWork,
    BeforeRunNames,
}

fn previous_sets(layout: Layout) -> OwnerSets {
    let families = crate::STORE_FAMILIES.map(|family| {
        let text = match family.name {
            "jig-store-settings" if layout == Layout::BeforeRunNames => {
                let charter = family.current.lines().find(|line| line.starts_with("record ProjectCharter {")).unwrap();
                family.current.replace(charter, "record ProjectCharter { name: bytes 32 settings: bytes 32 instructions: bytes 65536 parts: list 8 CharterPart }")
                    .replace("record RunNames { first: bytes 32 later: bytes 32 }\n", "")
            }
            _ if layout == Layout::BeforeRunNames => return family,
            "jig-store-tasks" if layout == Layout::BeforeOwnWork => {
                family.current.replace(AT_REFUSAL, "").replace(WORK_REFUSAL, "")
            }
            "jig-store-tasks" => {
                family
                    .current
                    .lines()
                    .filter(|line| layout == Layout::BeforeSubjects || !line.starts_with("record ConnectorHolding {"))
                    .filter(|line| {
                        layout != Layout::ConnectorHoldings
                            || !line.trim_start().starts_with("droppable unrecorded_results:")
                    })
                    .filter(|line| {
                        layout == Layout::Receipts
                            || layout == Layout::ConnectorHoldings
                            || layout == Layout::BeforeSubjects
                            || !line.starts_with("record Heard {")
                    })
                    .map(|line| {
                        let line = line.replace(SUBJECT_REFUSAL, "").replace(AT_REFUSAL, "").replace(WORK_REFUSAL, "");
                        if layout == Layout::BeforeSubjects {
                            return line.replace(WAKES, "");
                        }
                        let line = line.replace(CONNECTOR_HOLDINGS, "");
                        if layout == Layout::ConnectorHoldings {
                            // This layout has question holdings but not kept-message or decision holdings.
                            if ["record Word {", "record PendingProposal {", "record WaitingEscalation {"]
                                .iter()
                                .any(|prefix| line.starts_with(prefix))
                            {
                                return line.replace(" droppable holding: option HoldingState = none", "");
                            }
                            return line.replace(" droppable deferral_stall: option u64 = none", "");
                        }
                        let line = line.replace(HORIZON, "");
                        if layout == Layout::Receipts {
                            return line;
                        }
                        line.replace("HoldingState was QuestionHolding", "QuestionHolding")
                            .replace("Deferral was QuestionDeferral", "QuestionDeferral")
                            .replace("option HoldingState", "option QuestionHolding")
                            .replace("option Deferral ", "option QuestionDeferral ")
                            .replace("credit: boxed QuestionCredit", "credit: QuestionCredit")
                            .replace(RECEIPT, "")
                    })
                    .filter(|line| {
                        layout != Layout::Questions
                            || !["record Defer", "enum Defer", "record QuestionHolding", "record QuestionDeferral"]
                                .iter()
                                .any(|prefix| line.starts_with(prefix))
                    })
                    .map(|line| {
                        if layout == Layout::Questions {
                            line.replace(HOLDING, "")
                                .replace(CONTEXT, "")
                                .replace(DEFERRAL, "")
                                .replace(", deferral_met: AnswerMessage, question_reminder: AnswerMessage", "")
                        } else {
                            line
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
                    + "\n"
            }
            "jig-store-core" if layout == Layout::Questions || layout == Layout::BeforeSubjects => {
                family
                    .current
                    .lines()
                    .map(|line| {
                        if layout == Layout::Questions && line.starts_with("record CallPartSent {") {
                            String::from("record CallPartSent { message: u64 }")
                        } else {
                            line.replace(SUBJECT_ANSWER, "")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
                    + "\n"
            }
            _ => return family,
        };
        crate::KeptFamily { current: Box::leak(text.into_boxed_str()), ..family }
    });
    OwnerSets {
        sets: Box::leak(Box::new([
            crate::SKEIN_SET,
            crate::SMITH_SET,
            crate::OwnerSet { families: Box::leak(Box::new(families)), ..crate::JIG_STORE_SET },
        ])),
    }
}

fn holding(until: tasks::DeferUntil, condition: u64, met: Option<u64>) -> tasks::HoldingState {
    tasks::HoldingState {
        heard: Some(HEARD),
        mark: Some(HEARD.at),
        reminder: Some(51),
        reminded: false,
        deferral: Some(tasks::Deferral {
            until,
            words: b"I need the result".as_slice().into(),
            since: SINCE,
            attempt: 2,
            condition: Some(condition),
            met,
        }),
        ..tasks::HoldingState::EMPTY
    }
}

fn rows(marked: bool) -> [Record; 6] {
    let Record::Tasks(tasks::Stored::Live(mut holder)) = fixtures::live_task(HOLDER) else { panic!("holder") };
    let mut held = holding(tasks::DeferUntil::Task { task: COVER }, 2, Some(52));
    holder.question_lines = Box::new([tasks::QuestionLine {
        message: QUESTION,
        line: 7,
        answer: None,
        resolution: None,
        holding: marked.then(|| held.clone()),
    }]);
    holder.questions = Box::new([]);
    let Record::Tasks(tasks::Stored::Live(mut asker)) = fixtures::live_task(ASKER) else { panic!("asker") };
    let mut context = held.deferral.take().expect("first holder's deferral");
    context.condition = None;
    context.met = None;
    let mut offered = holding(tasks::DeferUntil::At { at: Wall::from_nanos(30) }, 3, None);
    offered.reminder = None;
    asker.question_lines = Box::new([]);
    asker.questions = Box::new([tasks::QuestionCredit {
        number: QUESTION,
        answerer: tasks::Party::Task(HOLDER),
        asked: tasks::Party::Task(HOLDER),
        line: 11,
        passed: None,
        offer: Some(tasks::QuestionOffer {
            holder: tasks::EscalationHolder::Task(COVER),
            since: SINCE,
            relay: Some(tasks::QuestionRelay { entry: 53, words: b"Please answer".as_slice().into() }),
            holding: marked.then_some(offered),
            context: marked.then_some(context),
        }),
    }]);
    let Record::Core(core::CoreRecord::Call(mut sent)) = fixtures::call(HOLDER, 1) else { panic!("sent") };
    sent.part = core::CallPart::Sent { message: QUESTION, deferred: marked, passed: None, subject: None };
    let Record::Core(core::CoreRecord::Call(mut refused)) = fixtures::call(COVER, 2) else { panic!("refused") };
    let mut problem = tasks::Problem::new(Some(ASKER), tasks::Refusal::State);
    problem.set_deferral(
        marked.then_some(tasks::DeferralRefusal::AtBound { question: 19, bound: Wall::from_nanos(25) }),
        None,
    );
    refused.part = core::CallPart::MessageRefused(problem);
    [
        fixtures::cold_task(&holder),
        Record::Tasks(tasks::Stored::Live(holder)),
        fixtures::cold_task(&asker),
        Record::Tasks(tasks::Stored::Live(asker)),
        Record::Core(core::CoreRecord::Call(sent)),
        Record::Core(core::CoreRecord::Call(refused)),
    ]
}

#[test]
fn previous_question_rows_open_with_default_holding_and_defer_members() {
    let previous = previous_sets(Layout::Questions);
    let mut disk = Disk::new(&[]);
    let mut writer = store(&disk, previous);
    opened(&disk.open(&mut writer), false);
    commit(&mut disk, &mut writer, 1, Box::new([fixtures::header(1)]));
    let expected = rows(false);
    let mut older_rows: Vec<_> =
        expected.iter().map(|row| (key(row), previous_bytes(&writer, previous, row))).collect();
    let header = fixtures::header_record(2);
    older_rows.push((key(&header), previous_bytes(&writer, previous, &header)));
    let ops = older_rows
        .into_iter()
        .map(|(key, mut value)| {
            writer.registry.write(&key, &mut value).expect("stamp the older binary's layout id");
            skein_kv::Op::Put { key, value }
        })
        .collect();
    raw(&mut disk, &mut writer, ops);
    let mut disk = Disk::new(&disk.items());
    let mut reader = store(&disk, CURRENT);
    opened(&disk.open(&mut reader), true);
    let live = restore(&mut disk, &mut reader, Restore::Jig(Box::new(RestoreRange::LIVE)));
    for row in &expected {
        if let Record::Tasks(tasks::Stored::LiveCold { .. }) = row {
            continue;
        }
        assert!(live.contains(row), "older row opens with defaults: {row:?}; read: {live:?}");
    }
}

#[test]
fn going_back_drops_the_holdings_context_and_defer_call_members() {
    let previous = previous_sets(Layout::Questions);
    let mut disk = Disk::new(&[]);
    let older = opaque_sets(previous);
    let mut old = opaque_store(&disk, older);
    let events = disk.open(&mut old);
    let [Event::Opened { last: 0, .. }, Event::Census { .. }] = events.as_ref() else {
        panic!("first open of the earlier layouts: {events:?}");
    };
    let [_, old_holder, _, old_asker, old_sent, old_refused] = rows(false);
    // Keep a row at each earlier layout while committing the later layouts.
    let mut writes = vec![fixtures::header(1)];
    for (name, row) in [(b"t/0", &old_holder), (b"c/0", &old_sent)] {
        let value = previous_bytes(&old, previous, row);
        writes.push(crate::Write::Put { key: name.as_slice().into(), value });
    }
    commit(&mut disk, &mut old, 1, writes.into_boxed_slice());
    let mut disk = Disk::new(&disk.items());
    let mut current = opaque_store(&disk, opaque_sets(CURRENT));
    let upgraded = opened(&disk.open(&mut current), true);
    let switched = disk.request(&mut current, Request::Switch { owner: OWNER });
    let [Event::Switched { .. }] = switched.as_ref() else { panic!("switch: {switched:?}") };
    let [_, holder, _, asker, sent, refused] = rows(true);
    let values = [
        (b"t/1", holder, old_holder),
        (b"t/2", asker, old_asker),
        (b"c/1", sent, old_sent),
        (b"c/2", refused, old_refused),
    ];
    let mut number = upgraded;
    for pair in values.chunks(2) {
        number = number.checked_add(1).expect("next fixture commit");
        let mut writes = vec![fixtures::header(number)];
        for (name, row, _) in pair {
            let bytes = codec::encode(row, &current.codec_limits, &current.names).expect("current row fits");
            writes.push(crate::Write::Put { key: name.as_slice().into(), value: bytes });
        }
        commit(&mut disk, &mut current, number, writes.into_boxed_slice());
    }
    let mut disk = Disk::new(&disk.items());
    let mut old = opaque_store(&disk, older);
    assert_eq!(opened(&disk.open(&mut old), false), number);
    for (name, _, row) in values {
        let events =
            disk.request(&mut old, Request::Get { owner: OWNER, key: Get::Application(name.as_slice().into()) });
        let [Event::Got { row: Some(Row::Application { value, .. }), .. }] = events.as_ref() else {
            panic!("older registry read: {events:?}")
        };
        let expected = previous_bytes(&old, previous, &row);
        assert!(value == &expected, "older read leaves every other member unchanged for {name:?}");
    }
}

fn kept_bytes(disk: &mut Disk, store: &mut Store, key: &[u8]) -> Box<[u8]> {
    let events = disk.request(store, Request::Get { owner: OWNER, key: Get::Application(key.into()) });
    let [Event::Got { row: Some(Row::Application { value, .. }), .. }] = events.as_ref() else {
        panic!("registry read: {events:?}");
    };
    value.clone()
}

fn upgraded_opaque_row(
    layout: Layout,
    name: &[u8],
    row: &Record,
    also: &[(&[u8], &Record)],
) -> (Disk, Store, OwnerSets, u64, Box<[u8]>) {
    let previous = previous_sets(layout);
    let opaque = |sets| opaque_selected_sets(sets, layout == Layout::BeforeRunNames);
    let older = opaque(previous);
    let mut disk = Disk::new(&[]);
    let mut old = opaque_store(&disk, older);
    opened(&disk.open(&mut old), false);
    let previous_value = previous_bytes(&old, previous, row);
    let mut writes = vec![fixtures::header(1), crate::Write::Put { key: name.into(), value: previous_value.clone() }];
    for &(name, row) in also {
        let value = previous_bytes(&old, previous, row);
        writes.push(crate::Write::Put { key: name.into(), value });
    }
    commit(&mut disk, &mut old, 1, writes.into_boxed_slice());
    let mut disk = Disk::new(&disk.items());
    let mut current = opaque_store(&disk, opaque(CURRENT));
    let upgraded = opened(&disk.open(&mut current), true);
    let switched = disk.request(&mut current, Request::Switch { owner: OWNER });
    let [Event::Switched { .. }] = switched.as_ref() else { panic!("switch: {switched:?}") };
    (disk, current, older, upgraded, previous_value)
}

#[test]
fn receipts_default_on_upgrade_and_drop_on_downgrade_without_losing_seen() {
    use jig_protocol_store_tasks::tasks_v13 as wire;

    const PREVIOUS: &[u8] = b"t/0";
    const CURRENT_ROW: &[u8] = b"t/1";
    const PREVIOUS_CALL: &[u8] = b"c/0";
    let [_, row, .., refused] = rows(true);
    // The call also carries a task-family problem; keep its earlier layout registered.
    let (mut disk, mut current, older, upgraded, previous_value) =
        upgraded_opaque_row(Layout::Deferrals, PREVIOUS, &row, &[(PREVIOUS_CALL, &refused)]);
    let bytes = kept_bytes(&mut disk, &mut current, PREVIOUS);
    let wire::Value::LiveHot(row_at_current_layout) =
        wire::Row::decode(&wire::CEILINGS, &mut Reader::new(&bytes)).expect("converted tasks row").value
    else {
        panic!("live holder")
    };
    let [line] = row_at_current_layout.history.question_lines.as_slice() else { panic!("one question") };
    let holding = line.holding.as_ref().expect("old holding");
    assert!(holding.seen, "the seen fact still reads as stored");
    assert_eq!(holding.heard, None);
    assert_eq!(holding.mark, None);

    let bytes = codec::encode(&row, &current.codec_limits, &current.names).expect("current row fits");
    assert_ne!(bytes, previous_value, "the new row carries the receipt and mark");
    let number = upgraded.checked_add(1).expect("next fixture commit");
    commit(
        &mut disk,
        &mut current,
        number,
        Box::new([fixtures::header(number), crate::Write::Put { key: CURRENT_ROW.into(), value: bytes }]),
    );
    let mut disk = Disk::new(&disk.items());
    let mut old = opaque_store(&disk, older);
    assert_eq!(opened(&disk.open(&mut old), false), number);
    assert_eq!(kept_bytes(&mut disk, &mut old, CURRENT_ROW), previous_value);
}

#[test]
fn the_previous_build_drops_the_horizon_refusal_detail() {
    check_droppable_refusal(Layout::Receipts, tasks::DeferralRefusal::AtHorizon { horizon: 21_600_000_000_020 });
}

#[test]
fn project_charter_run_names_default_on_upgrade_and_drop_on_downgrade() {
    use jig_domain_core_vocabulary::settings as s;
    const PREVIOUS: &[u8] = b"s/0";
    const CURRENT_ROW: &[u8] = b"s/1";
    let mut set = core::ProjectCharters {
        project: 1,
        revision: 3,
        source: b"previous source".as_slice().into(),
        charters: Box::new([core::ProjectCharter {
            name: b"builder".as_slice().into(),
            settings: b"implementer".as_slice().into(),
            instructions: b"Build.".as_slice().into(),
            parts: Box::new([]),
            runs: None,
        }]),
        composed: Box::new([]),
    };
    let stored = |set| Record::Core(core::CoreRecord::Settings(s::Record::ProjectCharters(set)));
    let previous = stored(set.clone());
    let (mut disk, mut current, older, upgraded, previous_value) =
        upgraded_opaque_row(Layout::BeforeRunNames, PREVIOUS, &previous, &[]);
    let read = |bytes: &[u8], store: &Store| {
        codec::decode(&previous.key(), bytes, &store.codec_limits, &store.names).expect("charter set decodes")
    };
    assert_eq!(read(&kept_bytes(&mut disk, &mut current, PREVIOUS), &current), previous);
    set.charters[0].runs =
        Some(s::RunNames { first: b"designer".as_slice().into(), later: b"coordinator".as_slice().into() });
    let row = stored(set);
    let value = codec::encode(&row, &current.codec_limits, &current.names).expect("run names fit");
    let number = upgraded.checked_add(1).expect("next fixture commit");
    commit(
        &mut disk,
        &mut current,
        number,
        Box::new([fixtures::header(number), crate::Write::Put { key: CURRENT_ROW.into(), value }]),
    );
    assert_eq!(read(&kept_bytes(&mut disk, &mut current, CURRENT_ROW), &current), row);
    let mut disk = Disk::new(&disk.items());
    let mut old = opaque_store(&disk, older);
    assert_eq!(opened(&disk.open(&mut old), false), number);
    assert_eq!(kept_bytes(&mut disk, &mut old, CURRENT_ROW), previous_value);
}

#[test]
fn new_admission_refusal_details_round_trip_and_drop_on_downgrade() {
    for why in [tasks::DeferralRefusal::AtNotAllowed, tasks::DeferralRefusal::TaskNotWork { task: 123 }] {
        check_droppable_refusal(Layout::BeforeOwnWork, why);
    }
}

fn check_droppable_refusal(layout: Layout, why: tasks::DeferralRefusal) {
    const PREVIOUS: &[u8] = b"c/0";
    const CURRENT_ROW: &[u8] = b"c/1";
    let [_, holder, .., previous] = rows(false);
    // Register the earlier task-row layout as well as the call's problem layout.
    let (mut disk, mut current, older, upgraded, previous_value) =
        upgraded_opaque_row(layout, PREVIOUS, &previous, &[(b"t/0", &holder)]);
    let Record::Core(core::CoreRecord::Call(mut row)) = previous.clone() else { panic!("refused call") };
    let core::CallPart::MessageRefused(problem) = &mut row.part else { panic!("refusal") };
    problem.set_deferral(Some(why), None);
    let key = core::Key::Core(core::CoreKey::Call(row.key));
    let row = Record::Core(core::CoreRecord::Call(row));
    let read = |bytes: &[u8], store: &Store| {
        codec::decode(&key, bytes, &store.codec_limits, &store.names).expect("message refusal decodes")
    };
    let old = kept_bytes(&mut disk, &mut current, PREVIOUS);
    assert_eq!(read(&old, &current), previous, "an older row keeps the bare refusal");
    let value = codec::encode(&row, &current.codec_limits, &current.names).expect("detailed refusal fits");
    let number = upgraded.checked_add(1).expect("next fixture commit");
    commit(
        &mut disk,
        &mut current,
        number,
        Box::new([fixtures::header(number), crate::Write::Put { key: CURRENT_ROW.into(), value }]),
    );
    let value = kept_bytes(&mut disk, &mut current, CURRENT_ROW);
    assert_eq!(read(&value, &current), row);
    let mut disk = Disk::new(&disk.items());
    let mut old = opaque_store(&disk, older);
    assert_eq!(opened(&disk.open(&mut old), false), number);
    assert_eq!(kept_bytes(&mut disk, &mut old, CURRENT_ROW), previous_value);
}

#[test]
fn connector_holdings_read_empty_on_upgrade_and_drop_on_downgrade() {
    use jig_protocol_store_tasks::tasks_v13 as wire;

    const PREVIOUS: &[u8] = b"t/0";
    const CURRENT_ROW: &[u8] = b"t/1";
    const PREVIOUS_CALL: &[u8] = b"c/0";
    let row = fixtures::live_task(HOLDER);
    let call = fixtures::call(HOLDER, 1);
    // The core call layout references the tasks family's problem record. Keep it registered on rollback.
    let (mut disk, mut current, older, upgraded, previous_value) =
        upgraded_opaque_row(Layout::ConnectorHoldings, PREVIOUS, &row, &[(PREVIOUS_CALL, &call)]);
    let read = |bytes: &[u8]| {
        let wire::Value::LiveHot(row) =
            wire::Row::decode(&wire::CEILINGS, &mut Reader::new(bytes)).expect("converted tasks row").value
        else {
            panic!("live holder")
        };
        row.connector_holdings.into_boxed()
    };
    assert!(read(&kept_bytes(&mut disk, &mut current, PREVIOUS)).is_empty());

    let Record::Tasks(tasks::Stored::Live(mut row)) = row else { panic!("live fixture") };
    row.agent_mut().expect("agent task").connector_holdings = Box::new([
        tasks::ConnectorHolding {
            connector: 1,
            subject: b"review".as_slice().into(),
            generation: 3,
            started: Wall::EPOCH,
            line: b"Review the report".as_slice().into(),
            wakes: true,
            entry: None,
            state: tasks::HoldingState { heard: Some(HEARD), mark: Some(HEARD.at), ..tasks::HoldingState::EMPTY },
        },
        tasks::ConnectorHolding {
            connector: 1,
            subject: b"proof".as_slice().into(),
            generation: 1,
            started: Wall::EPOCH,
            line: b"Proofread the report".as_slice().into(),
            wakes: true,
            entry: Some(70),
            state: tasks::HoldingState::EMPTY,
        },
    ]);
    let row = Record::Tasks(tasks::Stored::Live(row));
    let bytes = codec::encode(&row, &current.codec_limits, &current.names).expect("new row fits");
    let holdings = read(&bytes);
    let [heard, unread] = holdings.as_ref() else { panic!("the two holdings are stored") };
    assert_eq!(
        heard.state.heard.as_ref().map(|heard| (heard.attempt, heard.at)),
        Some((HEARD.attempt, HEARD.at.as_nanos()))
    );
    assert_eq!(heard.state.mark, Some(HEARD.at.as_nanos()));
    assert_eq!(unread.entry, Some(70));
    let number = upgraded.checked_add(1).expect("next fixture commit");
    commit(
        &mut disk,
        &mut current,
        number,
        Box::new([fixtures::header(number), crate::Write::Put { key: CURRENT_ROW.into(), value: bytes }]),
    );
    let mut disk = Disk::new(&disk.items());
    let mut old = opaque_store(&disk, older);
    assert_eq!(opened(&disk.open(&mut old), false), number);
    assert_eq!(kept_bytes(&mut disk, &mut old, CURRENT_ROW), previous_value);
}

#[test]
fn a_pre_quiet_holding_reads_waking_and_a_quiet_row_round_trips() {
    const OLD: &[u8] = b"t/0";
    const QUIET: &[u8] = b"t/1";
    let Record::Tasks(tasks::Stored::Live(mut row)) = fixtures::live_task(HOLDER) else { panic!("live holder") };
    row.agent_mut().expect("agent holder").connector_holdings = Box::new([tasks::ConnectorHolding {
        connector: 1,
        subject: b"review".as_slice().into(),
        generation: 1,
        started: SINCE,
        line: b"Review the report".as_slice().into(),
        wakes: true,
        entry: Some(QUESTION),
        state: tasks::HoldingState::EMPTY,
    }]);
    let waking = Record::Tasks(tasks::Stored::Live(row.clone()));
    let (mut disk, mut current, _, upgraded, _) = upgraded_opaque_row(Layout::BeforeSubjects, OLD, &waking, &[]);
    let read = |bytes: &[u8]| {
        use jig_protocol_store_tasks::tasks_v13 as wire;
        let wire::Value::LiveHot(row) =
            wire::Row::decode(&wire::CEILINGS, &mut Reader::new(bytes)).expect("converted tasks row").value
        else {
            panic!("live holder")
        };
        let holdings = row.connector_holdings.into_boxed();
        let [holding] = holdings.as_ref() else { panic!("one kept holding") };
        (holding.wakes, holding.entry)
    };
    assert_eq!(read(&kept_bytes(&mut disk, &mut current, OLD)), (true, Some(QUESTION)));
    row.agent_mut().expect("agent holder").connector_holdings[0].wakes = false;
    let quiet = Record::Tasks(tasks::Stored::Live(row));
    let value = codec::encode(&quiet, &current.codec_limits, &current.names).expect("quiet holder fits");
    let number = upgraded + 1;
    commit(
        &mut disk,
        &mut current,
        number,
        Box::new([fixtures::header(number), crate::Write::Put { key: QUIET.into(), value }]),
    );
    let mut disk = Disk::new(&disk.items());
    let mut reopened = opaque_store(&disk, opaque_sets(CURRENT));
    assert_eq!(opened(&disk.open(&mut reopened), false), number);
    assert_eq!(read(&kept_bytes(&mut disk, &mut reopened, QUIET)), (false, Some(QUESTION)));
}

#[test]
fn a_subject_deferrals_call_detail_survives_restart_and_drops_on_rollback() {
    const OLD_SENT: &[u8] = b"c/0";
    const NEW_SENT: &[u8] = b"c/1";
    const OLD_REFUSED: &[u8] = b"c/2";
    const NEW_REFUSED: &[u8] = b"c/3";
    const SUBJECT: &[u8] = b"finding 2/174";
    let [_, holder, _, _, sent, refused] = rows(false);
    let previous = previous_sets(Layout::BeforeSubjects);
    let (mut disk, mut current, older, upgraded, old_sent) =
        upgraded_opaque_row(Layout::BeforeSubjects, OLD_SENT, &sent, &[(b"t/0", &holder), (OLD_REFUSED, &refused)]);
    let old_refused = previous_bytes(&current, previous, &refused);
    let Record::Core(core::CoreRecord::Call(mut sent)) = sent else { panic!("sent fixture") };
    let core::CallPart::Sent { subject, .. } = &mut sent.part else { panic!("sent answer") };
    *subject = Some(SUBJECT.into());
    let Record::Core(core::CoreRecord::Call(mut refused)) = refused else { panic!("refused fixture") };
    let core::CallPart::MessageRefused(problem) = &mut refused.part else { panic!("refused answer") };
    problem.set_deferral(Some(tasks::DeferralRefusal::HoldingNotHeld), Some(SUBJECT.into()));
    let rows = [
        (NEW_SENT, Record::Core(core::CoreRecord::Call(sent)), old_sent),
        (NEW_REFUSED, Record::Core(core::CoreRecord::Call(refused)), old_refused),
    ];
    let number = upgraded + 1;
    let mut writes = vec![fixtures::header(number)];
    for (name, row, _) in &rows {
        let value = codec::encode(row, &current.codec_limits, &current.names).expect("call detail fits");
        writes.push(crate::Write::Put { key: (*name).into(), value });
    }
    commit(&mut disk, &mut current, number, writes.into_boxed_slice());
    let mut disk = Disk::new(&disk.items());
    let mut reopened = opaque_store(&disk, opaque_sets(CURRENT));
    assert_eq!(opened(&disk.open(&mut reopened), false), number);
    for (name, row, _) in &rows {
        let stored = kept_bytes(&mut disk, &mut reopened, name);
        assert_eq!(codec::decode(&row.key(), &stored, &reopened.codec_limits, &reopened.names), Some(row.clone()));
    }
    let mut disk = Disk::new(&disk.items());
    let mut old = opaque_store(&disk, older);
    assert_eq!(opened(&disk.open(&mut old), false), number);
    for (name, _, fallback) in rows {
        assert_eq!(kept_bytes(&mut disk, &mut old, name), fallback);
    }
}
