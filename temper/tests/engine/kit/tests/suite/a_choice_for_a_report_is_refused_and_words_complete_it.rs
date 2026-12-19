//! A question that takes words is not answered by a choice: the choice is refused and the question stays
//! asked, and its words end it.
//!
//! A port of the client world's `person_task_tools::a_choice_for_a_report_names_words_and_leaves_the_task_live`.
//! The port keeps the refusal and the answer in words; the refusal's words as the person reads them are a step
//! test of `temper-client-tools` (`acts::a_person_answer_past_its_contract_names_the_bound`).
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CallAnswer, GOAL, Wanted, Who, Whom, deploy};

#[test]
fn a_choice_for_a_report_is_refused_and_words_complete_it() {
    let mut d = deploy();
    let call = d.ask_call(Whom::Owner, "Choose a colour: blue", Wanted::Words(4_096));
    d.next(Who::Charter("goal"), Act::Call(vec![call]));
    let goal = d.work(&GOAL, Ask::words("Ask me a colour"));
    d.run_until_quiet();
    let CallAnswer::Delegated(children) = &d.called()[0].answer else { panic!("the question was not asked") };
    let question = children[0].task;
    assert!(d.answer_choice(question, 1, b"blue").is_err(), "a choice is refused where words are asked");
    assert!(!matches!(d.task(question).phase, PhaseLine::Ended), "the question stays asked");
    d.answer_words(question, b"blue").expect("words answer it");
    assert_eq!(d.ended_with(question), Some((None, b"blue".as_slice().into())));
    assert!(matches!(d.task(question).phase, PhaseLine::Ended), "the question ended");
    let heard = d.results_heard(goal);
    assert_eq!(heard.len(), 1, "the goal was told the result once: {heard:?}");
    assert_eq!((heard[0].from, heard[0].code, heard[0].words.as_ref()), (question, None, b"blue".as_slice()));
    d.close();
}
