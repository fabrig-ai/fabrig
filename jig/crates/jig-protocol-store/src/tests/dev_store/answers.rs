//! Kept answers across registered layouts (jig/docs/design/protocol/store/records.md, 1).
use super::{layouts::*, *};
use jig_protocol_store_kit::task_word;

const TASK: u64 = 17;
const ANSWER_MEMBER: &str = "    droppable unrecorded_answers: list 130 Word = []\n";
const RESULT_MEMBER: &str = "    droppable unrecorded_results: list 130 Word = []\n";
const HOLDING_MEMBER: &str = " droppable holding: option HoldingState = none }\nenum InvalidResult";
const EARLIER_KEY: &[u8] = b"t/0";
const LATER_KEY: &[u8] = b"t/1";

fn previous_sets() -> OwnerSets {
    let families = crate::STORE_FAMILIES.map(|family| {
        if family.name != "jig-store-tasks" {
            return family;
        }
        let text = family
            .current
            .replace(ANSWER_MEMBER, "")
            .replace(RESULT_MEMBER, "")
            .replace(HOLDING_MEMBER, " }\nenum InvalidResult");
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

fn task(after_upgrade: bool) -> Box<tasks::TaskRecord> {
    let Record::Tasks(tasks::Stored::Live(mut task)) = fixtures::live_task(TASK) else { panic!("task fixture") };
    let mut words = vec![task_word(7)];
    if after_upgrade {
        words.push(tasks::Word {
            from: tasks::Party::Task(2),
            kind: tasks::MessageKind::Answer { question: 5 },
            words: b"The answer".as_slice().into(),
            ..task_word(9)
        });
        words.push(tasks::Word {
            from: tasks::Party::Task(8),
            kind: tasks::MessageKind::Result(tasks::ResultKind::Failed),
            words: b"A failure".as_slice().into(),
            ..task_word(10)
        });
    }
    words.push(task_word(12));
    task.inbox = Box::new([]);
    task.questions = Box::new([]); // The four kept messages use all four slots.
    task.agent_mut().expect("agent task").unrecorded = words
        .into_iter()
        .map(|word| {
            if after_upgrade {
                tasks::KeptMessage::new(word, tasks::Heard { attempt: 1, at: skein_lib::Wall::from_nanos(70) })
            } else {
                tasks::KeptMessage { word, state: tasks::HoldingState::EMPTY }
            }
        })
        .collect();
    task.last_message = 12;
    task.agent_mut().expect("agent task").words_woken = 9;
    task
}

#[test]
fn previous_task_rows_open_with_words_and_no_kept_answers() {
    let previous = previous_sets();
    let mut disk = Disk::new(&[]);
    let mut writer = store(&disk, previous);
    opened(&disk.open(&mut writer), false);
    commit(&mut disk, &mut writer, 1, Box::new([fixtures::header(1)]));
    let task = task(false);
    let cold = fixtures::cold_task(&task);
    let expected = Record::Tasks(tasks::Stored::Live(task));
    let ops = [&cold, &expected, &fixtures::header_record(2)]
        .into_iter()
        .map(|row| {
            let key = key(row);
            let mut value = previous_bytes(&writer, previous, row);
            writer.registry.write(&key, &mut value).expect("stamp the earlier layout id");
            skein_kv::Op::Put { key, value }
        })
        .collect();
    raw(&mut disk, &mut writer, ops);
    let mut disk = Disk::new(&disk.items());
    let mut reader = store(&disk, CURRENT);
    opened(&disk.open(&mut reader), true);
    let live = restore(&mut disk, &mut reader, Restore::Jig(Box::new(RestoreRange::LIVE)));
    assert!(live.contains(&expected), "earlier task opens with its words and watermark: {live:?}");
}

#[test]
fn going_back_drops_kept_answers_results_and_receipts_only() {
    let previous = previous_sets();
    let older = opaque_sets(previous);
    let mut disk = Disk::new(&[]);
    let mut old = opaque_store(&disk, older);
    assert_eq!(opened(&disk.open(&mut old), false), 0);
    let expected = Record::Tasks(tasks::Stored::Live(task(false)));
    let earlier_bytes = previous_bytes(&old, previous, &expected);
    let earlier = crate::Write::Put { key: EARLIER_KEY.into(), value: earlier_bytes.clone() };
    commit(&mut disk, &mut old, 1, Box::new([fixtures::header(1), earlier]));

    let mut disk = Disk::new(&disk.items());
    let mut current = opaque_store(&disk, opaque_sets(CURRENT));
    let upgraded = opened(&disk.open(&mut current), true);
    let switched = disk.request(&mut current, Request::Switch { owner: OWNER });
    let [Event::Switched { .. }] = switched.as_ref() else { panic!("switch: {switched:?}") };
    let number = upgraded.checked_add(1).expect("next fixture commit");
    let with_holdings = Record::Tasks(tasks::Stored::Live(task(true)));
    let value = codec::encode(&with_holdings, &current.codec_limits, &current.names).expect("later task fits");
    let later = crate::Write::Put { key: LATER_KEY.into(), value };
    commit(&mut disk, &mut current, number, Box::new([fixtures::header(number), later]));

    let mut disk = Disk::new(&disk.items());
    let mut old = opaque_store(&disk, older);
    assert_eq!(opened(&disk.open(&mut old), false), number);
    let events = disk.request(&mut old, Request::Get { owner: OWNER, key: Get::Application(LATER_KEY.into()) });
    let [Event::Got { row: Some(Row::Application { value, .. }), .. }] = events.as_ref() else {
        panic!("earlier registry reads the later task: {events:?}");
    };
    assert!(
        value == &earlier_bytes,
        "earlier read drops answers, results and receipts but leaves the directing words and their watermark"
    );
}
