//! The relay's policy alone (temper/docs/design/domain/forge/change/questions.md, 1).
use crate::{
    ANSWERS_KEPT, Answered, Asked, Blocked, Open, QUESTION_LINE, QUESTIONS_OPEN, Questions, RelayAct, RelayAnswer,
    RelayHeard, Route, Stands, relay,
};
use alloc::boxed::Box;
use skein_lib::{List, Wall, Writer, bytes};

const ASKER: u64 = 10;
const NEXT_ASKER: u64 = 11;
const NUMBER: u64 = 20;
const RELAY_NUMBER: u64 = 23;
const DEPENDENCY: u64 = 30;
const SINCE: Wall = Wall::from_nanos(2_000_000_000);
const LATER: Wall = Wall::from_nanos(3_000_000_000);
const FIXTURE_ANSWER: &[u8] = b"Use the fixture.";
const NEXT_NUMBER: u64 = 21;
// One question has already been taken in the head fixture.
const TAKEN: u32 = 1;
const ONE_MORE: u32 = 2;
// An answer down and the next question up can share this batch.
const ROOM: usize = 2;

fn heard() -> RelayHeard<'static> {
    RelayHeard {
        revision: 0,
        amended: &[],
        message_bytes: 4096,
        asked: &[],
        answer: None,
        can_ask: true,
        ended: &[],
        released: false,
        dependency: None,
        now: SINCE,
    }
}

fn open(asker: u64, number: u64, stands: Stands) -> Open {
    Open {
        asker,
        number,
        line: Box::from(b"Which path?".as_slice()),
        words: Box::from(b"Which path?\nOptions follow.".as_slice()),
        person: None,
        stands,
    }
}

fn head(stands: Stands) -> Questions {
    Questions { route: Route::Up, taken: TAKEN, open: Box::new([open(ASKER, NUMBER, stands)]), ..Questions::default() }
}

fn answered(words: &[u8]) -> Box<[Answered]> {
    Box::new([Answered {
        revision: 0,
        asker: ASKER,
        number: NUMBER,
        line: b"Which path?".as_slice().into(),
        answer: words.into(),
    }])
}

fn requester_answer(words: &[u8]) -> RelayAnswer<'_> {
    RelayAnswer { question: RELAY_NUMBER, words }
}

fn held_words(words: &[u8], dependency: Option<u64>) -> Stands {
    Stands::Held { answer: words.into(), question: RELAY_NUMBER, blocked: Some(Blocked { dependency, since: SINCE }) }
}

fn answered_head(words: &[u8], dependency: Option<u64>) -> Questions {
    Questions { answered: answered(words), ..head(held_words(words, dependency)) }
}

fn held(dependency: Option<u64>) -> RelayAct {
    RelayAct::Held { question: RELAY_NUMBER, blocked: Blocked { dependency, since: SINCE } }
}

fn delivered(since: Wall) -> RelayAct {
    RelayAct::Delivered { question: RELAY_NUMBER, since, asker: ASKER }
}

fn asked() -> Asked<'static> {
    Asked { asker: NEXT_ASKER, number: NEXT_NUMBER, words: b"Which path?\nOptions follow." }
}

fn answer(words: &[u8]) -> RelayAct {
    RelayAct::Answer { asker: ASKER, number: NUMBER, words: bytes::copy_of(words) }
}

fn ask(reasons: &[u8]) -> RelayAct {
    RelayAct::Ask { asker: ASKER, number: NUMBER, reasons: bytes::copy_of(reasons) }
}

/// questions.md, 1, Its answers, kept for later work: relayed, held and ended are all taken once.
#[test]
fn answers_are_kept_at_the_step_that_takes_them_once() {
    let question = Open {
        asker: 7,
        number: 3,
        line: b"Question: keep both lines?".as_slice().into(),
        words: b"Question: keep both lines?\nOptions".as_slice().into(),
        person: None,
        stands: Stands::Asked,
    };
    let q = Questions { open: Box::new([question.clone()]), route: Route::Up, ..Questions::default() };
    let expected = Box::new([Answered {
        revision: 2,
        asker: 7,
        number: 3,
        line: question.line.clone(),
        answer: b"keep both lines".as_slice().into(),
    }]);
    for (room, dependency, ended) in
        [(4, None, false), (0, None, false), (4, Some(DEPENDENCY), false), (4, None, true), (0, None, true)]
    {
        let ended_askers: &[u64] = if ended { &[7] } else { &[] };
        let result = relay(
            &q,
            &RelayHeard {
                revision: 2,
                answer: Some(requester_answer(b"keep both lines")),
                dependency,
                ended: ended_askers,
                ..heard()
            },
            &super::LIMITS,
            room,
        );
        assert_eq!(
            result.questions.answered.as_ref(),
            expected.as_ref(),
            "room {room}, dependency {dependency:?}, ended {ended}"
        );
        let acts: Box<[RelayAct]> = if room == 0 || dependency.is_some() {
            Box::new([held(dependency)])
        } else if ended {
            Box::new([RelayAct::Left { asker: 7, number: 3, line: question.line.clone(), answered: true }])
        } else {
            Box::new([RelayAct::Answer { asker: 7, number: 3, words: b"keep both lines".as_slice().into() }])
        };
        assert_eq!(result.acts, acts);
        let next = relay(&result.questions, &RelayHeard { ended: ended_askers, ..heard() }, &super::LIMITS, 4);
        assert_eq!(next.questions.answered, result.questions.answered, "replaying a held answer records nothing");
        assert!(next.questions.open.is_empty());
    }
}

#[test]
fn only_the_sixteen_newest_answers_are_kept_oldest_first() {
    let mut q = Questions { route: Route::Up, ..Questions::default() };
    for number in 1..=u64::try_from(ANSWERS_KEPT + 1).unwrap() {
        q.open = Box::new([open(ASKER, number, Stands::Asked)]);
        q = relay(&q, &RelayHeard { answer: Some(requester_answer(b"Keep it")), ..heard() }, &super::LIMITS, ROOM)
            .questions;
    }
    assert_eq!(q.answered.len(), ANSWERS_KEPT);
    for (index, answer) in q.answered.iter().enumerate() {
        assert_eq!(answer.number, u64::try_from(index).unwrap() + 2);
    }
}

#[test]
fn a_new_question_waits_its_turn_behind_the_head() {
    let q = head(Stands::Asked);
    let result = relay(&q, &RelayHeard { asked: &[asked()], ..heard() }, &super::LIMITS, ROOM);
    assert_eq!(
        result.questions.open.as_ref(),
        &[open(ASKER, NUMBER, Stands::Asked), open(NEXT_ASKER, NEXT_NUMBER, Stands::Taken),]
    );
    assert_eq!(result.questions.taken, TAKEN);
    assert!(result.acts.is_empty());
    assert!(!result.more);
}

#[test]
fn the_head_goes_up_under_up() {
    let q = Questions { route: Route::Up, ..head(Stands::Taken) };
    let result = relay(&q, &heard(), &super::LIMITS, ROOM);
    assert_eq!(result.acts.as_ref(), &[ask(b"")]);
    assert_eq!(result.questions, Questions { route: Route::Up, taken: ONE_MORE, ..head(Stands::Asked) });
    let waiting = relay(&result.questions, &heard(), &super::LIMITS, ROOM);
    assert_eq!(waiting.questions, result.questions);
    assert!(waiting.acts.is_empty());
}

#[test]
fn the_requesters_answer_comes_down() {
    let result = relay(
        &head(Stands::Asked),
        &RelayHeard { answer: Some(requester_answer(b"Use the path.\nKeep the rest.")), ..heard() },
        &super::LIMITS,
        ROOM,
    );
    assert_eq!(result.acts.as_ref(), &[answer(b"Use the path.\nKeep the rest.")]);
    assert!(result.questions.open.is_empty());
    assert_eq!(result.questions.taken, TAKEN);
}

#[test]
fn an_answer_to_the_head_is_relayed_at_the_step_that_takes_it() {
    let result = relay(
        &head(Stands::Asked),
        &RelayHeard { answer: Some(requester_answer(b"Use the fixture.")), ..heard() },
        &super::LIMITS,
        1,
    );
    assert_eq!(result.acts.as_ref(), &[answer(b"Use the fixture.")]);
    assert!(result.questions.open.is_empty());
    assert!(!result.more);
}

#[test]
fn a_dependency_holds_an_answer_until_it_clears() {
    let result = relay(
        &head(Stands::Asked),
        &RelayHeard { answer: Some(requester_answer(b"Use the fixture.")), dependency: Some(DEPENDENCY), ..heard() },
        &super::LIMITS,
        ROOM,
    );
    assert_eq!(result.questions, answered_head(FIXTURE_ANSWER, Some(DEPENDENCY)));
    assert_eq!(result.acts.as_ref(), &[held(Some(DEPENDENCY))]);
    assert!(!result.more);
    for room in [0, ROOM] {
        let waiting = relay(
            &result.questions,
            &RelayHeard { dependency: Some(DEPENDENCY), now: LATER, ..heard() },
            &super::LIMITS,
            room,
        );
        assert_eq!(waiting.questions, result.questions);
        assert!(waiting.acts.is_empty());
        assert!(!waiting.more);
    }
    let result = relay(&result.questions, &RelayHeard { now: LATER, ..heard() }, &super::LIMITS, ROOM);
    assert_eq!(result.acts.as_ref(), &[answer(FIXTURE_ANSWER), delivered(SINCE)]);
    assert!(result.questions.open.is_empty());
    assert!(!result.more);
}

#[test]
fn another_dependency_updates_the_blocker_without_telling_the_sender_again() {
    let initial = answered_head(FIXTURE_ANSWER, Some(DEPENDENCY));
    let another = Some(31);
    let relayed = relay(&initial, &RelayHeard { dependency: another, now: LATER, ..heard() }, &super::LIMITS, ROOM);
    assert!(relayed.acts.is_empty());
    assert!(!relayed.more);
    assert_eq!(
        relayed.questions.open[0].stands,
        Stands::Held {
            answer: FIXTURE_ANSWER.into(),
            question: RELAY_NUMBER,
            blocked: Some(Blocked { dependency: another, since: LATER }),
        }
    );
    let relayed = relay(&relayed.questions, &heard(), &super::LIMITS, ROOM);
    assert_eq!(relayed.acts.as_ref(), &[answer(FIXTURE_ANSWER), delivered(LATER)]);
}

#[test]
fn a_legacy_hold_learns_its_blocker_without_either_notice() {
    let legacy = head(Stands::Held { answer: FIXTURE_ANSWER.into(), question: 0, blocked: None });
    let waiting =
        relay(&legacy, &RelayHeard { dependency: Some(DEPENDENCY), now: LATER, ..heard() }, &super::LIMITS, ROOM);
    assert!(waiting.acts.is_empty());
    assert_eq!(
        waiting.questions.open[0].stands,
        Stands::Held {
            answer: FIXTURE_ANSWER.into(),
            question: 0,
            blocked: Some(Blocked { dependency: Some(DEPENDENCY), since: LATER }),
        }
    );
    let relayed = relay(&waiting.questions, &heard(), &super::LIMITS, 1);
    assert_eq!(relayed.acts.as_ref(), &[answer(FIXTURE_ANSWER)]);
    assert!(relayed.questions.open.is_empty());
}

#[test]
fn a_dependency_hold_keeps_the_retry_for_an_ended_question_without_room() {
    let q = Questions {
        open: Box::new([open(ASKER, NUMBER, Stands::Asked), open(NEXT_ASKER, NEXT_NUMBER, Stands::Taken)]),
        ..head(Stands::Asked)
    };
    let result = relay(
        &q,
        &RelayHeard {
            answer: Some(requester_answer(b"Use the fixture.")),
            dependency: Some(DEPENDENCY),
            ended: &[NEXT_ASKER],
            ..heard()
        },
        &super::LIMITS,
        0,
    );
    assert!(result.more, "the ended question still needs message room");
    assert_eq!(result.acts.as_ref(), &[held(Some(DEPENDENCY))]);
    let next = relay(
        &result.questions,
        &RelayHeard { dependency: Some(DEPENDENCY), ended: &[NEXT_ASKER], ..heard() },
        &super::LIMITS,
        1,
    );
    assert_eq!(
        next.acts.as_ref(),
        &[RelayAct::Left {
            asker: NEXT_ASKER,
            number: NEXT_NUMBER,
            line: b"Which path?".as_slice().into(),
            answered: false,
        }]
    );
    assert_eq!(next.questions, answered_head(FIXTURE_ANSWER, Some(DEPENDENCY)));
    assert!(!next.more);
}

#[test]
fn no_room_saves_the_answer_then_retries_it() {
    let result = relay(
        &head(Stands::Asked),
        &RelayHeard { answer: Some(requester_answer(b"Use the fixture.")), ..heard() },
        &super::LIMITS,
        0,
    );
    assert_eq!(result.questions, answered_head(FIXTURE_ANSWER, None));
    assert_eq!(result.acts.as_ref(), &[held(None)]);
    assert!(result.more);
    for room in [0, 1] {
        let waiting = relay(&result.questions, &RelayHeard { now: LATER, ..heard() }, &super::LIMITS, room);
        assert_eq!(waiting.questions, result.questions);
        assert!(waiting.acts.is_empty(), "neither message goes alone");
        assert!(waiting.more);
    }
    let result = relay(&result.questions, &RelayHeard { now: LATER, ..heard() }, &super::LIMITS, ROOM);
    assert_eq!(result.acts.as_ref(), &[answer(FIXTURE_ANSWER), delivered(SINCE)]);
    assert!(result.questions.open.is_empty());
    assert!(!result.more);
}

#[test]
fn past_the_bound_the_head_holds_once() {
    let q = Questions {
        taken: super::LIMITS.questions,
        open: Box::new([open(ASKER, NUMBER, Stands::Taken), open(NEXT_ASKER, NEXT_NUMBER, Stands::Taken)]),
        ..head(Stands::Taken)
    };
    let result = relay(&q, &heard(), &super::LIMITS, 0);
    assert_eq!(result.acts.as_ref(), &[RelayAct::Hold]);
    assert_eq!(result.questions, q);
    assert!(!result.more);
}

#[test]
fn released_past_the_bound_it_goes_up() {
    let q = Questions { taken: super::LIMITS.questions, ..head(Stands::Taken) };
    let result = relay(&q, &RelayHeard { released: true, ..heard() }, &super::LIMITS, ROOM);
    assert_eq!(result.acts.as_ref(), &[ask(b"")]);
    assert_eq!(result.questions, head(Stands::Asked));
}

fn left(answered: bool) -> RelayAct {
    RelayAct::Left { asker: ASKER, number: NUMBER, line: Box::from(b"Which path?".as_slice()), answered }
}

#[test]
fn an_ended_asker_reports_each_question() {
    for (stands, answered) in [(Stands::Taken, false), (held_words(b"Unused", None), true)] {
        let result = relay(&head(stands), &RelayHeard { ended: &[ASKER], ..heard() }, &super::LIMITS, 1);
        let expected = vec![left(answered)];
        assert_eq!(result.acts.as_ref(), expected);
        assert!(result.questions.open.is_empty());
        assert!(!result.more);
        let next = relay(&result.questions, &RelayHeard { ended: &[ASKER], ..heard() }, &super::LIMITS, ROOM);
        assert!(next.acts.is_empty(), "the ended question is reported once");
    }
}

#[test]
fn an_asked_question_of_an_ended_asker_reports_at_its_answer() {
    let q = head(Stands::Asked);
    let waiting = relay(&q, &RelayHeard { ended: &[ASKER], ..heard() }, &super::LIMITS, ROOM);
    assert_eq!(waiting.questions, q);
    assert!(waiting.acts.is_empty());
    let result = relay(
        &waiting.questions,
        &RelayHeard { ended: &[ASKER], answer: Some(requester_answer(b"Unused")), ..heard() },
        &super::LIMITS,
        1,
    );
    assert_eq!(result.acts.as_ref(), &[left(true)]);
    assert!(result.questions.open.is_empty());
    assert!(!result.more);
}

#[test]
fn no_room_keeps_an_ended_question_until_it_can_be_reported_once() {
    for stands in [Stands::Taken, Stands::Asked, held_words(b"Unused", None)] {
        let q = head(stands.clone());
        let result = relay(
            &q,
            &RelayHeard { ended: &[ASKER], answer: Some(requester_answer(b"Unused")), ..heard() },
            &super::LIMITS,
            0,
        );
        let (expected, answered, acts): (Questions, bool, &[RelayAct]) = match stands {
            Stands::Asked => (answered_head(b"Unused", None), true, &[held(None)]),
            Stands::Held { .. } => (head(held_words(b"Unused", None)), true, &[]),
            Stands::Taken => (q, false, &[]),
        };
        assert_eq!(result.questions, expected);
        assert_eq!(result.acts.as_ref(), acts);
        assert!(result.more);
        let next = relay(&result.questions, &RelayHeard { ended: &[ASKER], ..heard() }, &super::LIMITS, 1);
        assert_eq!(next.acts.as_ref(), &[left(answered)]);
        assert!(next.questions.open.is_empty());
        assert!(!next.more);
        let again = relay(&next.questions, &RelayHeard { ended: &[ASKER], ..heard() }, &super::LIMITS, ROOM);
        assert!(again.acts.is_empty());
    }
}

#[test]
fn an_ended_question_shares_message_room_with_the_next_question() {
    let q = Questions {
        route: Route::Up,
        open: Box::new([open(ASKER, NUMBER, Stands::Taken), open(NEXT_ASKER, NEXT_NUMBER, Stands::Taken)]),
        ..head(Stands::Taken)
    };
    let result = relay(&q, &RelayHeard { ended: &[ASKER], ..heard() }, &super::LIMITS, 1);
    assert_eq!(result.acts.as_ref(), &[left(false)]);
    assert_eq!(result.questions.open.as_ref(), &[open(NEXT_ASKER, NEXT_NUMBER, Stands::Taken)]);
    assert!(result.more);
}

#[test]
fn a_live_askers_question_is_never_reported_as_ended() {
    for stands in [Stands::Taken, Stands::Asked, held_words(b"Use the path.", None)] {
        let result = relay(&head(stands), &RelayHeard { ended: &[NEXT_ASKER], ..heard() }, &super::LIMITS, ROOM);
        let mut reported = false;
        for act in &result.acts {
            match act {
                RelayAct::Left { .. } => reported = true,
                RelayAct::Answer { .. }
                | RelayAct::Ask { .. }
                | RelayAct::Hold
                | RelayAct::Held { .. }
                | RelayAct::Delivered { .. } => {}
            }
        }
        assert!(!reported);
    }
}

#[test]
fn no_room_leaves_more_for_the_next_step() {
    let q = Questions { route: Route::Up, ..head(Stands::Asked) };
    let result = relay(
        &q,
        &RelayHeard { answer: Some(requester_answer(b"Use the path.")), asked: &[asked()], ..heard() },
        &super::LIMITS,
        1,
    );
    assert_eq!(result.acts.as_ref(), &[answer(b"Use the path.")]);
    assert_eq!(result.questions.open.as_ref(), &[open(NEXT_ASKER, NEXT_NUMBER, Stands::Taken)]);
    assert_eq!(result.questions.taken, TAKEN);
    assert!(result.more);
    let next = relay(&result.questions, &heard(), &super::LIMITS, 1);
    assert_eq!(next.acts.as_ref(), &[RelayAct::Ask { asker: NEXT_ASKER, number: NEXT_NUMBER, reasons: Box::new([]) }]);
    assert_eq!(next.questions.open.as_ref(), &[open(NEXT_ASKER, NEXT_NUMBER, Stands::Asked)]);
    assert_eq!(next.questions.taken, ONE_MORE);
    assert!(!next.more);
}

#[test]
fn a_long_first_line_is_cut_and_marked() {
    // Two three-byte characters put the line one byte past the bound;
    // the first straddles the cut after the ellipsis is reserved.
    const PREFIX_BYTES: usize = QUESTION_LINE.saturating_sub(5);
    const LINE_BYTES: usize = QUESTION_LINE.saturating_add(1);
    let mut words = Writer::new(LINE_BYTES);
    for _ in 0..PREFIX_BYTES {
        words.put(b"a").unwrap();
    }
    words.put("€€".as_bytes()).unwrap();
    let words = words.finish();
    let expected = joined_test(words.get(..PREFIX_BYTES).unwrap(), "…".as_bytes());
    let result = relay(
        &head(Stands::Asked),
        &RelayHeard { asked: &[Asked { words: &words, ..asked() }], ..heard() },
        &super::LIMITS,
        ROOM,
    );
    assert_eq!(result.questions.open[1].line, expected);
    assert!(result.questions.open[1].line.len() <= QUESTION_LINE);
}

fn joined_test(prefix: &[u8], suffix: &[u8]) -> Box<[u8]> {
    let mut out = Writer::new(prefix.len().saturating_add(suffix.len()));
    out.put(prefix).unwrap();
    out.put(suffix).unwrap();
    out.finish()
}

#[test]
fn route_none_relays_nothing() {
    let q = Questions { route: Route::None, ..head(Stands::Asked) };
    let result = relay(
        &q,
        &RelayHeard {
            asked: &[asked()],
            answer: Some(requester_answer(b"Unused")),
            ended: &[ASKER],
            released: true,
            dependency: Some(DEPENDENCY),
            ..heard()
        },
        &super::LIMITS,
        ROOM,
    );
    assert_eq!(result.questions, q);
    assert!(result.acts.is_empty());
    assert!(!result.more);
}

#[test]
fn an_open_queue_takes_only_the_questions_that_fit() {
    let mut open_questions = List::with_capacity(u32::try_from(QUESTIONS_OPEN).unwrap());
    for _ in 0..QUESTIONS_OPEN.saturating_sub(1) {
        open_questions.push(open(ASKER, NUMBER, Stands::Taken)).unwrap();
    }
    let q = Questions { taken: super::LIMITS.questions, open: open_questions.into_boxed(), ..head(Stands::Taken) };
    let result = relay(
        &q,
        &RelayHeard { asked: &[asked(), Asked { number: NUMBER, ..asked() }], ..heard() },
        &super::LIMITS,
        ROOM,
    );
    assert_eq!(result.questions.open.len(), QUESTIONS_OPEN);
    assert_eq!(result.questions.open.last(), Some(&open(NEXT_ASKER, NEXT_NUMBER, Stands::Taken)));
    let full = relay(&result.questions, &RelayHeard { asked: &[asked()], ..heard() }, &super::LIMITS, ROOM);
    assert_eq!(full.questions, result.questions);
}

#[test]
fn no_room_preserves_each_message_before_it_is_sent() {
    for (q, h) in [
        (Questions { route: Route::Up, ..head(Stands::Taken) }, heard()),
        (head(held_words(b"Use the path.", None)), heard()),
    ] {
        let result = relay(&q, &h, &super::LIMITS, 0);
        assert_eq!(result.questions, q);
        assert!(result.acts.is_empty());
        assert!(result.more);
    }
}

#[test]
fn a_first_line_at_the_byte_bound_is_kept_whole() {
    let mut words = Writer::new(QUESTION_LINE);
    for _ in 0..QUESTION_LINE {
        words.put(b"a").unwrap();
    }
    let words = words.finish();
    let input = joined_test(&words, b"\nSecond line");
    let result = relay(
        &head(Stands::Asked),
        &RelayHeard { asked: &[Asked { words: &input, ..asked() }], ..heard() },
        &super::LIMITS,
        ROOM,
    );
    assert_eq!(result.questions.open[1].line, words);
}

/// questions.md, 1, Its amendments, kept for later work: bounded reasons survive either route.
#[test]
fn amendments_keep_the_sixteen_newest_reasons_and_the_steps_revision_under_either_route() {
    use crate::{AMENDMENTS_KEPT, Amended};
    for route in [Route::None, Route::Up] {
        let mut questions = Questions { route, ..Questions::default() };
        for revision in 1..=u64::try_from(AMENDMENTS_KEPT + 1).unwrap() {
            questions = relay(
                &questions,
                &RelayHeard { revision, amended: &["€€€€".as_bytes()], message_bytes: 10, ..heard() },
                &super::LIMITS,
                0,
            )
            .questions;
        }
        assert_eq!(questions.amended.len(), AMENDMENTS_KEPT);
        for (index, amendment) in questions.amended.iter().enumerate() {
            assert_eq!(
                *amendment,
                Amended { revision: u64::try_from(index).unwrap() + 2, reason: "€€…".as_bytes().into() }
            );
        }
        let before = questions.clone();
        assert_eq!(relay(&questions, &heard(), &super::LIMITS, 0).questions, before, "an idle step keeps the record");
        // A single step can take more than the retention limit, all at the revision it reads.
        let reasons = [b"latest".as_slice(); AMENDMENTS_KEPT + 1];
        let result = relay(&questions, &RelayHeard { revision: 30, amended: &reasons, ..heard() }, &super::LIMITS, 0);
        assert_eq!(result.questions.amended.len(), AMENDMENTS_KEPT);
        for amendment in &result.questions.amended {
            assert_eq!(amendment.revision, 30);
            assert_eq!(amendment.reason.as_ref(), b"latest");
        }
    }
}
