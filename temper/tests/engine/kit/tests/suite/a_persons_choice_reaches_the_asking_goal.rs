//! A goal asks its person to choose, and the code and reason they choose reach the goal when it is woken.
//!
//! A port of the client world's `person_task_tools::a_person_choice_code_reaches_the_asker_and_ctl` and of the
//! engine's half of `a_person_answers_a_delegated_choice_and_wakes_its_goal`. The port keeps the choice and the
//! wake; the ctl's reads of the question and of the result (`task show`, `task activity`), the claim and its
//! hand-back, and the keyed replay are step tests of `temper-client-tools`.
use temper_engine_kit::{Act, Ask, CallAnswer, GOAL, Wanted, Who, Whom, deploy};

#[test]
fn a_persons_choice_reaches_the_asking_goal() {
    let mut d = deploy();
    let wanted = Wanted::Choice { codes: &[2, 3], reason: 128 };
    let call = d.ask_call(Whom::Owner, "Choose a style", wanted);
    d.next(Who::Charter("goal"), Act::Call(vec![call]));
    let goal = d.work(&GOAL, Ask::words("Choose a style"));
    d.run_until_quiet();
    let [called] = d.called() else { panic!("the goal's one call: {:?}", d.called()) };
    let CallAnswer::Delegated(children) = &called.answer else { panic!("the question was not asked: {called:?}") };
    let [asked] = children.as_ref() else { panic!("one question") };
    let question = asked.task;
    assert_eq!(d.needs().iter().map(|need| need.task).collect::<Vec<_>>(), [question], "the person is asked");
    assert_eq!(d.runs(goal), 1, "the goal waits for the answer");
    d.answer_choice(question, 2, b"bold").expect("the choice fits its task");
    assert_eq!(
        d.ended_with(question),
        Some((Some(2), b"bold".as_slice().into())),
        "the question ended with the choice"
    );
    let heard = d.results_heard(goal);
    let [heard] = heard.as_slice() else { panic!("the goal was told one result: {heard:?}") };
    assert_eq!((heard.from, heard.code), (question, Some(2)));
    assert_eq!(heard.words.as_ref(), b"bold");
    assert!(d.needs().is_empty(), "nothing is left to ask");
    d.close();
}
