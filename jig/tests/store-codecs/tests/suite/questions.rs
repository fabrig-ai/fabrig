//! Person answer additions keep their question numbers across storage.
use jig_domain_tasks as tasks;
use jig_protocol_store::{codec, tasks_v13 as wire};
use skein_lib::Reader;
use wire::Record;

#[test]
fn person_answer_notice_and_refusal_round_trip_with_their_question_numbers() {
    for question in [0, 1, u64::MAX] {
        let value = tasks::MessageKind::QuestionAnswered { question };
        let encoded = codec::tasks::activity::message_kind(&value, &wire::CEILINGS).expect("notice");
        let bytes = encoded.encode(&wire::CEILINGS).expect("bounded value");
        assert_eq!(bytes.len(), 9);
        let decoded = wire::MessageKind::decode(&wire::CEILINGS, &mut Reader::new(&bytes)).expect("notice");
        assert_eq!(codec::tasks::activity::read_message_kind(decoded, &wire::CEILINGS), Ok(value));
        let problem = tasks::Problem::new(None, tasks::Refusal::PersonAnswers { question });
        let bytes = codec::tasks::carried::problem(&problem, &wire::CEILINGS).expect("refusal");
        assert_eq!(codec::tasks::carried::read_problem(&bytes, &wire::CEILINGS), Ok(problem));
    }
}

#[test]
fn holding_entry_kinds_round_trip_the_question_number() {
    const QUESTION: u64 = 41;
    for value in [
        tasks::MessageKind::DeferralMet { question: QUESTION },
        tasks::MessageKind::QuestionReminder { question: QUESTION },
    ] {
        let record = codec::tasks::activity::message_kind(&value, &wire::CEILINGS).expect("holding entry kind");
        let bytes = record.encode(&wire::CEILINGS).expect("bounded kind");
        let record = wire::MessageKind::decode(&wire::CEILINGS, &mut Reader::new(&bytes)).expect("record kind");
        assert_eq!(codec::tasks::activity::read_message_kind(record, &wire::CEILINGS), Ok(value));
    }
}

#[test]
fn a_deferral_refusal_round_trips_its_bound_alongside_the_refusal() {
    const TASK: u64 = 21;
    let mut problem = tasks::Problem::new(Some(TASK), tasks::Refusal::State);
    problem.set_deferral(
        Some(tasks::DeferralRefusal::AtBound { question: 19, bound: skein_lib::Wall::from_nanos(22) }),
        None,
    );
    let bytes = codec::tasks::carried::problem(&problem, &wire::CEILINGS).expect("deferral refusal");
    assert_eq!(codec::tasks::carried::read_problem(&bytes, &wire::CEILINGS), Ok(problem));
}

#[test]
fn a_previous_question_line_loses_its_hold_but_keeps_its_person_credit() {
    const INSTANT: u64 = 70_000_000_000;
    const QUESTION: u64 = 41;
    const PERSON: u64 = 7;
    const AT_LINE: u64 = 8;
    const FIELD: &str = "held_until: option u64 = none";
    let current_text = super::values::TASKS;
    let (before, after) = current_text.split_once(" dropped held_until: option u64 = none").expect("hold tombstone");
    let previous_text = format!("{before} droppable {FIELD}{after}");
    let previous = skein_codec::schema::parse(previous_text.as_bytes()).expect("previous tasks schema");
    let current = skein_codec::schema::parse(current_text.as_bytes()).expect("current tasks schema");
    let line = wire::QuestionLine { message: QUESTION, line: AT_LINE, answer: None, resolution: None, holding: None };
    // The previous writer encoded the hold as its last field: a present option and its wall instant.
    let mut previous_bytes = line.encode(&wire::CEILINGS).expect("bounded question line").into_vec();
    previous_bytes.push(1);
    previous_bytes.extend_from_slice(&INSTANT.to_be_bytes());
    let bytes = upgrade_question_record(&previous, &current, b"QuestionLine", &previous_bytes);
    assert_eq!(wire::QuestionLine::decode(&wire::CEILINGS, &mut Reader::new(&bytes)), Ok(line));
    assert_eq!(bytes.len() + 9, previous_bytes.len(), "only the held instant's option is gone");

    // The held question was already credited to its person on the asker's row.
    let credit = wire::QuestionCredit {
        number: QUESTION,
        asked: wire::Party::Task(wire::Number { value: 21 }),
        answerer: wire::Party::Person(wire::Person { person: PERSON }),
        line: AT_LINE,
        offer: None,
        passed: None,
    };
    let previous_bytes = credit.encode(&wire::CEILINGS).expect("unchanged credit encoding");
    let bytes = upgrade_question_record(&previous, &current, b"QuestionCredit", &previous_bytes);
    assert_eq!(wire::QuestionCredit::decode(&wire::CEILINGS, &mut Reader::new(&bytes)), Ok(credit));
}

fn upgrade_question_record(
    previous: &skein_codec::schema::Schema,
    current: &skein_codec::schema::Schema,
    name: &[u8],
    bytes: &[u8],
) -> Box<[u8]> {
    let old = previous.root(name, None).expect("previous record");
    let new = current.root(name, None).expect("current record");
    let plan =
        skein_codec::layout::Plan::between(skein_codec::layout::Mode::Keep, previous, old, &[], current, new, &[])
            .expect("upgrade is derived");
    assert!(!plan.refuses(), "the previous record can be read without loss of its question");
    let mut work = skein_codec::layout::Workspace::new();
    let mut out = skein_lib::Buffer::with_capacity(u32::try_from(bytes.len()).expect("bounded record"));
    assert!(work.fit(&plan));
    plan.convert(bytes, &mut out, &mut work).expect("previous record converts");
    out.as_slice().into()
}

#[test]
fn a_holding_keeps_its_link_and_recount_with_defaults_for_old_rows() {
    use skein_codec::{layout, schema};
    use skein_lib::{Buffer, Wall};

    const LINK: &str = " droppable escalated: option AskedAbove = none droppable recount: option u64 = none";
    const RECOUNTED: Wall = Wall::from_nanos(70_000_000_000);
    const ABOVE: u64 = 41;
    let current_text = super::values::TASKS;
    let (before, after) = current_text.split_once(LINK).expect("defaulted escalation fields");
    let older = schema::parse(format!("{before}{after}").as_bytes()).expect("previous holding layout");
    let current = schema::parse(current_text.as_bytes()).expect("current holding layout");
    let old = older.root(b"HoldingState", None).expect("previous holding");
    let new = current.root(b"HoldingState", None).expect("current holding");
    let upgrade = layout::Plan::derive(&older, old, &[], &current, new, &[]).expect("add the two defaults");
    let downgrade =
        layout::Plan::between(layout::Mode::Keep, &current, new, &[], &older, old, &[]).expect("drop the two fields");
    assert!(!downgrade.refuses());

    for escalated in [tasks::AskedAbove::Question(ABOVE), tasks::AskedAbove::Task(ABOVE)] {
        let holding =
            tasks::HoldingState { escalated: Some(escalated), recount: Some(RECOUNTED), ..tasks::HoldingState::EMPTY };
        let record = codec::tasks::holding_state_to_record(&holding);
        let bytes = record.encode(&wire::CEILINGS).expect("holding with link and recount");
        let decode = |bytes: &[u8]| {
            let record = wire::HoldingState::decode(&wire::CEILINGS, &mut Reader::new(bytes)).expect("holding");
            codec::tasks::holding_state_to_domain(record)
        };
        assert_eq!(decode(&bytes), holding);

        let limit = u32::try_from(bytes.len()).expect("small holding");
        let mut work = layout::Workspace::new();
        let mut previous = Buffer::with_capacity(limit);
        assert!(work.fit(&downgrade));
        downgrade.convert(&bytes, &mut previous, &mut work).expect("write previous layout");
        let mut upgraded = Buffer::with_capacity(limit);
        assert!(work.fit(&upgrade));
        upgrade.convert(previous.as_slice(), &mut upgraded, &mut work).expect("read previous layout");
        assert_eq!(decode(upgraded.as_slice()), tasks::HoldingState::EMPTY);
    }
}

#[test]
fn a_credit_without_an_offer_reads_at_its_original_holder() {
    const ASKED: u64 = 21;
    const QUESTION: u64 = 41;
    const AT_LINE: u64 = 8;
    // The offer and passed defaults each encode one absent option tag.
    const ABSENT_OPTION_BYTES: usize = 2;
    let text = super::values::TASKS;
    let (before, after) = text
        .split_once(" offer: option QuestionOffer = none droppable passed: option Passed = none }")
        .expect("credit's defaulted fields");
    let older_text = format!("{before} }}{after}");
    let older = skein_codec::schema::parse(older_text.as_bytes()).expect("previous tasks schema");
    let current = skein_codec::schema::parse(text.as_bytes()).expect("current tasks schema");
    let plan = skein_codec::layout::Plan::derive(
        &older,
        older.root(b"QuestionCredit", None).expect("previous credit"),
        &[],
        &current,
        current.root(b"QuestionCredit", None).expect("current credit"),
        &[],
    )
    .expect("placement defaults to the original holder");
    let holder = wire::Party::Task(wire::Number { value: ASKED });
    let holder_bytes = holder.encode(&wire::CEILINGS).expect("unchanged party encoding");
    let previous = [&QUESTION.to_be_bytes()[..], &holder_bytes, &holder_bytes, &AT_LINE.to_be_bytes()].concat();
    let size = u32::try_from(previous.len() + ABSENT_OPTION_BYTES).expect("credit with both defaults");
    let mut output = skein_lib::Buffer::with_capacity(size);
    let mut work = skein_codec::layout::Workspace::new();
    assert!(work.fit(&plan));
    plan.convert(&previous, &mut output, &mut work).expect("convert old credit");
    let credit = wire::QuestionCredit::decode(&wire::CEILINGS, &mut Reader::new(output.as_slice())).expect("credit");
    assert_eq!(
        credit,
        wire::QuestionCredit {
            number: QUESTION,
            answerer: holder.clone(),
            asked: holder,
            line: AT_LINE,
            offer: None,
            passed: None
        }
    );
}
