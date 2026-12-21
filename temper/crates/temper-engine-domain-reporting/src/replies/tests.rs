use super::{change_notices, person_refusal};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::authority::{Executor, ExecutorFinding, Source};
use jig_domain_core_vocabulary::runs::conversation::{SettledAnswer, SettledCall};
use temper_engine_step_kit::start::limits;

fn refused(words: &[u8]) -> SettledAnswer {
    SettledAnswer::Host { error: true, body: words.into() }
}

fn finding(member: u32, executor: Executor) -> ExecutorFinding {
    ExecutorFinding { member, executor, source: Source::Task }
}

#[test]
fn change_notices_follow_the_successful_answer_but_not_a_refusal() {
    const TASKS: &[u8] = b"Started: 24, 25";
    const QUESTIONS: &[u8] = b"Ignored questions: questions always go up.";
    const MODEL: &[u8] = b"Ignored producer llm: model 1 is not offered by its charter or authority.";
    let limits = limits();
    let ignored = [QUESTIONS.into(), MODEL.into()];
    for (error, rendered, expected) in [
        (
            false,
            TASKS,
            b"Started: 24, 25\nIgnored questions: questions always go up.\nIgnored producer llm: model 1 is not offered by its charter or authority.".as_slice(),
        ),
        (true, b"Refused", b"Refused"),
    ] {
        let mut call = SettledCall {
            serial: 1,
            tool: b"start".as_slice().into(),
            answer: SettledAnswer::Host { error, body: rendered.into() },
        };
        change_notices(&limits, &ignored, &mut call, Some(0));
        assert_eq!(call.answer, SettledAnswer::Host { error, body: expected.into() });
    }
}

#[test]
fn a_refused_person_role_is_named_in_the_settings_form_before_the_refusal() {
    const DENIED: &[u8] = b"Authority refused: missing executor permission (task authority.delegation.kinds)";
    let limits = limits();
    let rows: [(&str, &[ExecutorFinding], SettledAnswer, SettledAnswer); 6] = [
        ("no finding", &[], refused(DENIED), refused(DENIED)),
        (
            "a charter is no person role",
            &[finding(0, Executor::Charter(2))],
            refused(DENIED),
            refused(DENIED),
        ),
        (
            "a person role",
            &[finding(0, Executor::Role(0))],
            refused(DENIED),
            refused(
                b"Person role 0 requires {\"role\":0} in delegation.kinds; Authority refused: missing executor permission (task authority.delegation.kinds)",
            ),
        ),
        (
            "one role named once however many members ask it",
            &[finding(1, Executor::Role(12)), finding(1, Executor::Role(12)), finding(2, Executor::Charter(3))],
            refused(DENIED),
            refused(
                b"Person role 12 requires {\"role\":12} in delegation.kinds; Authority refused: missing executor permission (task authority.delegation.kinds)",
            ),
        ),
        (
            "each member's role in order",
            &[finding(0, Executor::Role(1)), finding(1, Executor::Role(2))],
            refused(b"no"),
            refused(
                b"Person role 1 requires {\"role\":1} in delegation.kinds; Person role 2 requires {\"role\":2} in delegation.kinds; no",
            ),
        ),
        (
            "an answer that is no error is kept",
            &[finding(0, Executor::Role(0))],
            SettledAnswer::Host { error: false, body: b"made".as_slice().into() },
            SettledAnswer::Host { error: false, body: b"made".as_slice().into() },
        ),
    ];
    for (case, executors, answer, expected) in rows {
        assert_eq!(person_refusal(&limits, executors, answer), expected, "{case}");
    }
    let mut small = limits;
    small.call_answer_bytes = 40;
    assert_eq!(
        person_refusal(&small, &[finding(0, Executor::Role(0))], refused(DENIED)),
        SettledAnswer::Host { error: true, body: Box::from(b"busy".as_slice()) },
        "words past the call answer's bound are told busy"
    );
}
