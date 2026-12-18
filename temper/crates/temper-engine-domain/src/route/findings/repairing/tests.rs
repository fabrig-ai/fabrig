use super::*;
use temper_protocol_reaches::{Class, Dial, Kind, Reach, Reason};

#[test]
fn the_repair_make_returns_jigs_llm_refusal_without_writing_a_goal() {
    let choice = tasks::LlmChoice {
        account: None,
        main: Some(tasks::ModelEffort { model: u8::MAX, effort: None, speed: None }),
        subagents: Some(Box::new([])),
        later: None,
    };
    refused_make(1, Some(choice), b"Refused: model not configured");
}

#[test]
fn the_repair_make_returns_jigs_unoffered_charter_refusal_without_writing_a_goal() {
    refused_make(u32::MAX, None, b"Refused: executor");
}

fn refused_make(charter: u32, llm: Option<tasks::LlmChoice>, words: &[u8]) {
    let (mut domain, env) = crate::tests::resume_fixture::root();
    let goal = 100;
    let mut task = crate::tests::funded_task(
        goal,
        1,
        tasks::Executor::Agent { charter },
        temper_engine_step_kit::assignment::held_assignment().run.authority,
    );
    task.llm = llm;
    let make_goal = procedures::Up::MakeSameDecision {
        reply: None,
        creator: tasks::Party::Deployment { project: 1 },
        batch: Box::new([task]),
    };
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    assert_eq!(make(&mut domain, &env, &mut decision, make_goal, goal), Err(FindingRefusal::Words(words.into())));
    assert!(jig_domain_core::test_access::core(&domain.engine).tasks.task(goal).is_none());
}

fn judged() -> class::Judgement {
    let reach = Reach {
        kind: Kind::Findings,
        class: Class::Decide,
        reason: Reason::Kind,
        under: 0,
        sets: 0,
        matched: 0,
        dial: Dial::AsSet,
        words: None,
    };
    class::Judgement { party: 1, reach, room: true }
}

fn act(words: &[u8]) -> forge::RepairAct {
    forge::RepairAct { more: Box::new([5]), words: words.into(), way: None, answered: None }
}

#[test]
#[expect(clippy::disallowed_macros, clippy::disallowed_methods, reason = "test words are built and compared as text")]
fn repair_decisions_use_the_title_as_the_question() {
    const TITLE: &str = "Repair 10 tests that broke when handed-work tracking landed";
    const SORT: &str = "Fix both from their common cause.";
    const FALLBACK: &str = "Start a repair for findings 2/4, 2/5?";
    const PAST_BOUND: usize = 61; // one character past the title bound
    const BEFORE_MULTIBYTE: usize = 399; // the 400-byte why bound cuts before the two-byte é
    let too_long = "x".repeat(PAST_BOUND);
    let prefix = "f".repeat(BEFORE_MULTIBYTE);
    for (words, question, why) in [
        (format!("{TITLE}\n\n{SORT}\nMore detail."), format!("{TITLE}?"), SORT),
        (format!("{too_long}\n\n{SORT}"), FALLBACK.to_owned(), too_long.as_str()),
        (format!("{TITLE}\n\n"), format!("{TITLE}?"), ""),
        (format!("Title\r\n\r\n{SORT}\r\nMore detail."), "Title?".to_owned(), SORT),
        (format!("Title\n\n{prefix}é\nMore detail."), "Title?".to_owned(), prefix.as_str()),
        (format!("{prefix}é\nMore detail."), FALLBACK.to_owned(), prefix.as_str()),
    ] {
        let row = decided(judged(), skein_lib::Wall::EPOCH, 2, 7, 4, &act(words.as_bytes()));
        assert_eq!(row.question.as_ref(), question.as_bytes(), "{words:?}");
        assert_eq!(row.why.as_ref(), why.as_bytes(), "{words:?}");
        assert_eq!(row.took, Some(0));
        assert_eq!(row.options.as_ref(), [Box::from(b"Start the repair".as_slice()), Box::from(b"Ask you".as_slice())]);
    }
}

#[test]
fn class_refusals_name_the_judgement_the_act_and_every_finding() {
    for (decides, expected) in [
        (true, "routine repairs decide in project 2: repair findings 2/4, 2/5"),
        (false, "routine repairs ask in project 2: escalate findings 2/4, 2/5"),
    ] {
        assert_eq!(class::refusal(2, 4, &[5], decides), FindingRefusal::Words(expected.as_bytes().into()));
    }
}
