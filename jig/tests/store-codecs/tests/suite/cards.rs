//! The application card's task and call rows (jig/docs/design/domain/people/cards.md, 6).
use jig_domain_core as core;
use jig_domain_tasks as tasks;
use jig_protocol_store::{codec, tasks_v13 as wire};
use skein_lib::{Buffer, Reader};
use wire::Record;

const LINK: tasks::CardLink = tasks::CardLink { asker: 21, question: 41 };
const CARD: u64 = 31;
const CONVERSATION: u64 = 17;

fn card() -> tasks::TaskRecord {
    let mut row = jig_protocol_store_kit::task_record_with_part(tasks::ExecutorPart::new(tasks::Executor::Person(
        tasks::PersonAddress::Person(7),
    )));
    row.number = CARD;
    row.requester = tasks::Party::Task(CONVERSATION);
    row.application_delegate = true;
    row.card = Some(LINK);
    row.contract = tasks::Contract::Report { words: 4096 };
    row.phase = tasks::Phase::Waiting;
    row
}

#[test]
fn a_card_link_round_trips_in_live_and_ended_tasks() {
    let mut row = card();
    let cold = codec::tasks::encode(&row.live_cold(), &wire::CEILINGS, &[]).expect("cold card");
    let live = tasks::Stored::Live(Box::new(row.clone()));
    let hot = codec::tasks::encode(&live, &wire::CEILINGS, &[]).expect("hot card");
    assert_eq!(codec::tasks::decode_live(&hot, &cold, &wire::CEILINGS, &[]), Ok(live));

    row.phase = tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report {
        raised: Box::new([]),
        words: b"yes".as_slice().into(),
    }));
    let ended = tasks::Stored::Ended(Box::new(row));
    let bytes = codec::tasks::encode(&ended, &wire::CEILINGS, &[]).expect("ended card");
    assert_eq!(codec::tasks::decode(&bytes, &wire::CEILINGS, &[]), Ok(ended));
}

#[test]
fn a_task_record_before_cards_upgrades_without_a_card_link() {
    use skein_codec::{layout, schema};
    let text = super::values::TASKS;
    let previous = text.replace(" droppable card: option CardLink = none", "");
    assert_ne!(previous, text);
    let current = schema::parse(text.as_bytes()).expect("current tasks schema");
    let previous = schema::parse(previous.as_bytes()).expect("previous tasks schema");
    let upgrade = layout::Plan::derive(
        &previous,
        previous.root(b"TaskRecord", None).expect("old task record"),
        &[],
        &current,
        current.root(b"TaskRecord", None).expect("current task record"),
        &[],
    )
    .expect("old task record gains the default");
    let mut prior = card();
    prior.card = None;
    let current_row = codec::tasks::record::task_record(&prior, &wire::CEILINGS, None).expect("plain task fits");
    let bytes = current_row.encode(&wire::CEILINGS).expect("bounded task");
    // The old layout ends before the new trailing option.
    let (tag, old_bytes) = bytes.split_last().expect("task has the new field");
    assert_eq!(*tag, 0);
    let mut upgraded = Buffer::with_capacity(u32::try_from(bytes.len()).expect("task size"));
    let mut workspace = layout::Workspace::new();
    assert!(workspace.fit(&upgrade));
    upgrade.convert(old_bytes, &mut upgraded, &mut workspace).expect("read prior task bytes");
    assert_eq!(wire::TaskRecord::decode(&wire::CEILINGS, &mut Reader::new(upgraded.as_slice())), Ok(current_row));
}

#[test]
fn a_call_row_keeps_the_card_and_its_named_refusals() {
    use core::{CallKey, CallPart, CallRecord, CardRefusal, CoreRecord};
    let profile = jig_protocol_config_fixtures::small();
    let limits = codec::limits(&profile.core).expect("configured store limits");
    let key = CallKey { task: CONVERSATION, attempt: 9, completion: 2, position: 0 };
    let mut parts = vec![CallPart::Carded { asker: LINK.asker, question: LINK.question, task: CARD }];
    for why in [
        CardRefusal::NoPerson,
        CardRefusal::Closing,
        CardRefusal::Held,
        CardRefusal::NotOpen,
        CardRefusal::NotHeld,
        CardRefusal::Linked { to: tasks::AskedAbove::Task(CARD) },
        CardRefusal::Linked { to: tasks::AskedAbove::Question(59) },
        CardRefusal::Room,
    ] {
        parts.push(CallPart::CardRefused { question: LINK.question, why });
    }
    for part in parts {
        let row = CoreRecord::Call(CallRecord { key, part, settled: None });
        let bytes = codec::core::encode(&row, &limits).expect("card call fits");
        assert_eq!(codec::core::decode(&bytes, &limits), Ok(row));
    }
}
