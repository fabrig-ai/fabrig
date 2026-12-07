use super::fixtures::LIMITS;
use crate::{Decoded, Problem as ParseProblem, Why};
use jig_domain_core_vocabulary::CallPart;
use jig_domain_people::operations::Op;
use jig_domain_tasks::{
    Capacity, CapacityAction, CapacityCause, DeferUntil, DeferralRefusal, Party, Problem, QuestionAnswerer, Refusal,
};
use skein_lib::Wall;

fn args(form: &str, until: &str) -> Box<[u8]> {
    skein_lib::bytes::concat(&[
        br#"{"target":3,"form":""#,
        form.as_bytes(),
        br#"","words":"waiting","question":4,"until":"#,
        until.as_bytes(),
        b"}",
    ])
}

#[test]
fn message_decodes_each_deferral_condition() {
    for (until, expected) in
        [(r#"{"answer":8}"#, DeferUntil::Answer { question: 8 }), (r#"{"task":9}"#, DeferUntil::Task { task: 9 })]
    {
        let input = args("defer", until);
        let decoded = crate::decode(b"message", &input, &LIMITS);
        let Decoded::Act(op) = decoded else { panic!("defer operation: {decoded:?}") };
        assert_eq!(op, Op::Defer { task: 3, question: 4, until: expected, words: b"waiting".as_slice().into() });
    }
}

#[test]
fn until_is_malformed_unless_it_names_one_condition_in_the_defer_form() {
    for (form, until) in [
        ("defer", "{}"),
        ("defer", r#"{"at":120}"#),
        ("defer", r#"{"at":120,"task":9}"#),
        ("defer", r#"{"task":9,"unknown":1}"#),
        ("defer", r#"{"unknown":1}"#),
        ("words", r#"{"at":120}"#),
        ("question", r#"{"at":120}"#),
        ("answer", r#"{"at":120}"#),
    ] {
        let input = args(form, until);
        let decoded = crate::decode(b"message", &input, &LIMITS);
        let Decoded::Problem(problem) = decoded else { panic!("{form} with {until}: {decoded:?}") };
        assert_eq!(problem, ParseProblem { field: b"until", why: Why::Malformed }, "{form} with {until}");
    }
}

#[test]
fn a_deferral_refusal_names_the_failed_check() {
    for (deferral, why, expected) in [
        (None, Refusal::QuestionAnswered { question: 4, by: QuestionAnswerer::Task(3) },
            b"Refused: question 4 was answered by task 3".as_slice()),
        (Some(DeferralRefusal::NotOpen { question: 4 }), Refusal::State,
            b"Refused: question 4 is not open"),
        (Some(DeferralRefusal::NotHeld { question: 4 }), Refusal::State,
            b"Refused: question 4 is not held by this task; only its current holder defers it"),
        (Some(DeferralRefusal::NoBound { question: 4 }), Refusal::State,
            b"Refused: question 4 has no bound to fall back on; answer it, or ask your requester"),
        (Some(DeferralRefusal::Words), Refusal::State,
            b"Refused: a deferral's words are 1 to 200 bytes on one line"),
        (Some(DeferralRefusal::Answer { question: 8 }), Refusal::State,
            b"Refused: until answer 8: 8 is no open question of this task's"),
        (Some(DeferralRefusal::Task { task: 9 }), Refusal::Reference,
            b"Refused: until task 9: the target must be a task this one references or a live task of its project its tree's requester reads"),
        (Some(DeferralRefusal::TaskNotWork { task: 9 }), Refusal::State,
            b"Refused: until task 9: 9 is not part of this task's work"),
        (Some(DeferralRefusal::AtNotAllowed), Refusal::State,
            b"Refused: until at: a deferral waits for an answer or a task's end, never a time"),
        (Some(DeferralRefusal::AtPast), Refusal::State,
            b"Refused: until at: the time is not after now"),
        (Some(DeferralRefusal::AtBound { question: 4, bound: Wall::from_nanos(120) }), Refusal::State,
            b"Refused: until at: the time is not before question 4's bound, 120"),
        (Some(DeferralRefusal::AtHorizon { horizon: 21_600_000_000_120 }), Refusal::State,
            b"Refused: until at: the time is more than six hours ahead, past 21600000000120"),
        (Some(DeferralRefusal::Circle { question: 4 }), Refusal::Circle { cut: false },
            b"Refused: deferring question 4 so would close a circle of deferrals"),
    ] {
        let mut problem = Problem::new(Some(3), why);
        problem.set_deferral(deferral, None);
        let rendered = crate::render(&CallPart::MessageRefused(problem));
        assert!(rendered.error);
        assert_eq!(&*rendered.text, expected, "{deferral:?}");
    }
    let mut room = Problem::capacity(
        Some(3),
        Refusal::Busy,
        Capacity {
            project: Some(1),
            by: Party::Task(3),
            action: CapacityAction::Subscription { number: 10 },
            cause: CapacityCause::Subscriptions { limit: 5 },
        },
    );
    let ordinary = crate::render(&CallPart::SubscriptionRefused(room.clone()));
    let timer = crate::render(&CallPart::MessageRefused(room.clone()));
    assert_eq!(timer.text, ordinary.text, "an at timer's room refusal is unchanged");
    assert!(timer.error);
    room.set_deferral(Some(DeferralRefusal::Task { task: 9 }), None);
    let watch = crate::render(&CallPart::MessageRefused(room));
    let detail = ordinary.text.strip_prefix(b"Refused: ").expect("ordinary refusal prefix");
    assert_eq!(watch.text, skein_lib::bytes::concat(&[b"Refused: until task 9: ", detail]));
    assert!(watch.error);
}

#[test]
fn a_defer_takes_either_a_holding_or_the_question_and_asker() {
    let input = br#"{"form":"defer","holding":"finding 2/174","words":"waiting","until":{"task":9}}"#;
    let decoded = crate::decode(b"message", input, &LIMITS);
    let Decoded::Act(op) = decoded else { panic!("a subject deferral: {decoded:?}") };
    assert_eq!(
        op,
        Op::DeferHolding {
            subject: b"finding 2/174".as_slice().into(),
            until: DeferUntil::Task { task: 9 },
            words: b"waiting".as_slice().into(),
        }
    );
    for (input, field, why) in [
        (
            br#"{"form":"defer","holding":"finding 2/174","question":4,"words":"waiting","until":{"task":9}}"#
                .as_slice(),
            b"holding".as_slice(),
            Why::Malformed,
        ),
        (
            br#"{"form":"defer","holding":"finding 2/174","target":4,"words":"waiting","until":{"task":9}}"#,
            b"holding",
            Why::Malformed,
        ),
        (br#"{"form":"defer","holding":"finding 2/174","words":"waiting"}"#, b"until", Why::Missing),
    ] {
        let decoded = crate::decode(b"message", input, &LIMITS);
        let Decoded::Problem(problem) = decoded else { panic!("rejected subject form: {decoded:?}") };
        assert_eq!(problem, ParseProblem { field, why });
    }
}
