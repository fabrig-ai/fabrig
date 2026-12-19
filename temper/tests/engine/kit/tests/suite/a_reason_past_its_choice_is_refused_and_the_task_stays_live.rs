//! A choice whose reason is longer than its code allows is refused and the question stays asked; a reason of
//! exactly the bound is taken.
//!
//! A port of the client world's `person_task_tools::a_reason_past_its_choice_names_the_bound`. The port keeps
//! the refusal and the answer at the bound; the words of the refusal as the person reads them are a step test
//! of `temper-client-tools` (`acts::a_person_answer_past_its_contract_names_the_bound`).
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CallAnswer, GOAL, Wanted, Who, Whom, deploy};

const BOUND: usize = 128;

#[test]
fn a_reason_past_its_choice_is_refused_and_the_task_stays_live() {
    let mut d = deploy();
    let call = d.ask_call(Whom::Owner, "Choose a colour: blue", Wanted::Choice { codes: &[1], reason: 128 });
    d.next(Who::Charter("goal"), Act::Call(vec![call]));
    d.work(&GOAL, Ask::words("Ask me a colour"));
    d.run_until_quiet();
    let CallAnswer::Delegated(children) = &d.called()[0].answer else { panic!("the question was not asked") };
    let question = children[0].task;
    let reason = vec![b'x'; BOUND + 1];
    assert!(d.answer_choice(question, 1, &reason).is_err(), "a reason past the bound is refused");
    assert!(!matches!(d.task(question).phase, PhaseLine::Ended), "the question stays asked");
    assert_eq!(d.ended_with(question), None);
    d.answer_choice(question, 1, &reason[..BOUND]).expect("a reason of the bound is taken");
    assert_eq!(d.ended_with(question), Some((Some(1), reason[..BOUND].into())));
    d.close();
}
