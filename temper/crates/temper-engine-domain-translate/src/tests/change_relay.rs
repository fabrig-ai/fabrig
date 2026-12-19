//! Which word of a change's inbox answers its open question, and in what words.
use crate::change_relay::answer_word;
use jig_domain_tasks as tasks;
use skein_lib::Wall;
use temper_engine_domain_forge_change as change;

const REQUESTER: u64 = 1;
const PERSON_TASK: u64 = 40;
const QUESTION: u64 = 7;

fn word(from: tasks::Party, kind: tasks::MessageKind, words: &'static [u8]) -> tasks::Word {
    tasks::Word {
        number: 9,
        from,
        kind,
        forced: false,
        words: words.into(),
        at: Wall::EPOCH,
        hits: 0,
        eligible: false,
        each: false,
        passed: None,
    }
}

/// One word of a change's inbox against its open question: what the question stands as, the person task it was
/// passed to, who spoke and how, and the question credited with the words that answer it.
struct Row {
    stands: change::Stands,
    person: Option<u64>,
    from: tasks::Party,
    kind: tasks::MessageKind,
    answers: Option<(u64, &'static [u8])>,
}

fn row(
    stands: change::Stands,
    person: Option<u64>,
    from: tasks::Party,
    kind: tasks::MessageKind,
    answers: Option<(u64, &'static [u8])>,
) -> Row {
    Row { stands, person, from, kind, answers }
}

fn open(stands: change::Stands, person: Option<u64>) -> change::Open {
    change::Open {
        asker: 3,
        number: QUESTION,
        line: b"Which?".as_slice().into(),
        words: b"Which?".as_slice().into(),
        stands,
        person,
    }
}

#[test]
fn a_changes_open_question_is_answered_by_its_requester_or_by_the_result_of_its_person_task() {
    let chat = tasks::Party::Task(REQUESTER);
    let card = tasks::Party::Task(PERSON_TASK);
    let answer = tasks::MessageKind::Answer { question: QUESTION };
    let report = tasks::MessageKind::Result(tasks::ResultKind::Report { raised: Box::new([]) });
    let verdict =
        tasks::MessageKind::Result(tasks::ResultKind::Verdict { code: 2, fields: Box::new([]), raised: Box::new([]) });
    let cancelled = tasks::MessageKind::Result(tasks::ResultKind::Cancelled);
    let failed = tasks::MessageKind::Result(tasks::ResultKind::Failed);
    let held = change::Stands::Held { answer: b"Small".as_slice().into(), question: QUESTION, blocked: None };
    let rows = [
        // Asked of the requester: its answer, naming the question, is the answer.
        row(change::Stands::Asked, None, chat, answer.clone(), Some((QUESTION, b"Keep it".as_slice()))),
        row(change::Stands::Asked, None, chat, tasks::MessageKind::Words, None),
        row(change::Stands::Asked, None, card, answer.clone(), None),
        row(change::Stands::Asked, None, tasks::Party::Person(1), answer.clone(), None),
        // A question still waiting its turn, or already answered, takes no word.
        row(change::Stands::Taken, None, chat, answer.clone(), None),
        row(held, None, chat, answer.clone(), None),
        // Passed to the person as a task: its report is the answer, with no question credit to name.
        row(change::Stands::Asked, Some(PERSON_TASK), card, report, Some((0, b"Keep it".as_slice()))),
        // Anything else the person's task ends with answers that no answer was given.
        row(
            change::Stands::Asked,
            Some(PERSON_TASK),
            card,
            cancelled,
            Some((0, b"The change's person gave no answer.".as_slice())),
        ),
        row(
            change::Stands::Asked,
            Some(PERSON_TASK),
            card,
            failed,
            Some((0, b"The change's person gave no answer.".as_slice())),
        ),
        row(
            change::Stands::Asked,
            Some(PERSON_TASK),
            card,
            verdict,
            Some((0, b"The change's person gave no answer.".as_slice())),
        ),
        // Only that task speaks for the person, and only by a result.
        row(change::Stands::Asked, Some(PERSON_TASK), chat, answer.clone(), None),
        row(change::Stands::Asked, Some(PERSON_TASK), card, answer, None),
    ];
    for Row { stands, person, from, kind, answers } in rows {
        let spoken = word(from, kind.clone(), b"Keep it");
        let mut found = None;
        if let Some(heard) = answer_word(&open(stands.clone(), person), chat, &spoken) {
            found = Some((heard.question, heard.words));
        }
        assert_eq!(found, answers, "{stands:?}, person task {person:?}, from {from:?}: {kind:?}");
    }
}
