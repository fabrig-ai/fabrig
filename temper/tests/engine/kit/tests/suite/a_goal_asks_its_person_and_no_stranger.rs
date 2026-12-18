//! A goal may ask its own person; asking a person with no role in the project, or a role the project has not, is
//! refused and makes no task.
//!
//! A port of the client world's `person_task_tools::a_person_started_goal_asks_its_person_and_no_stranger`. The
//! port keeps the three questions and what each made; the refusal's words are the engine smith's (step tests
//! of `temper-engine-smith`, `missing executor permission`), and the answer's ctl call is a step test.
use temper_engine_kit::{Act, Ask, CallAnswer, GOAL, Wanted, Who, Whom, deploy};

#[test]
fn a_goal_asks_its_person_and_no_stranger() {
    let mut d = deploy();
    let stranger = d.sign_in_person("stranger");
    let wanted = Wanted::Words(4_096);
    let calls = vec![
        d.ask_call(Whom::Person(stranger), "Which colour?", wanted),
        d.ask_call(Whom::Role(9), "Which colour?", wanted),
        d.ask_call(Whom::Owner, "Which colour?", wanted),
    ];
    d.next(Who::Charter("goal"), Act::Call(calls));
    let goal = d.work(&GOAL, Ask::words("Ask me a colour"));
    d.run_until_quiet();
    let answers: Vec<_> = d.called().iter().map(|called| &called.answer).collect();
    let [stranger, role, owner] = answers.as_slice() else { panic!("three answers: {answers:?}") };
    assert!(!matches!(stranger, CallAnswer::Delegated(_)), "a stranger is not asked: {stranger:?}");
    assert!(!matches!(role, CallAnswer::Delegated(_)), "a role the project has not is not asked: {role:?}");
    let CallAnswer::Delegated(asked) = owner else { panic!("the goal's own person is asked: {owner:?}") };
    assert_eq!(d.delegates_of(goal), [asked[0].task], "only the person's question was made");
    d.answer_words(asked[0].task, b"Use blue").expect("the person answers");
    let heard = d.results_heard(goal);
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].words.as_ref(), b"Use blue");
    d.close();
}
