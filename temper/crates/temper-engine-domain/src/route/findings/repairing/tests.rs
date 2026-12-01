use super::*;

#[test]
fn the_repair_make_returns_jigs_llm_refusal_without_writing_a_goal() {
    let choice = tasks::LlmChoice {
        account: None,
        main: tasks::ModelEffort { model: u8::MAX, effort: None, speed: None },
        subagents: Box::new([]),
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
    let make_goal = procedures::Up::Make {
        reply: None,
        reads_project: true,
        maker: None,
        places: Box::new([]),
        creator: tasks::Party::Deployment { project: 1 },
        batch: Box::new([task]),
    };
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    assert_eq!(make(&mut domain, &env, &mut decision, make_goal, goal), Err(FindingRefusal::Words(words.into())));
    assert!(jig_domain_core::test_access::core(&domain.engine).tasks.task(goal).is_none());
}
