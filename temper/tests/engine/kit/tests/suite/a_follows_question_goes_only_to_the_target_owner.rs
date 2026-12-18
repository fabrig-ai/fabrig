//! A question a follow change's producer asks is not put to the source's project: it reaches the follow's owner
//! as a card in the target project's Needs you, and the owner's answer reaches the producer. Where the owner
//! cancels the card, the producer hears that the follow's owner gave no answer.
//! A port of `follow_changes.rs`'s `follow_questions_go_only_to_the_target_owner_and_answer_the_producer`.
//!
//! The port drops the person task's row (its words and project are what the card shows) and the restart before
//! the cancel, which the restart oracle of `close` plays at the end.
use temper_engine_kit::{Act, Ask, CHANGE, FollowStart, NeedKind, OwnerAct, Who, deploy_following};

#[test]
fn a_follows_question_goes_only_to_the_target_owner() {
    for (answer, heard) in [(Some("Yes, keep it."), "Yes, keep it."), (None, "The follow's owner gave no answer.")] {
        let mut d = deploy_following();
        let owner = d.owner();
        d.offer_follow(owner, FollowStart::Owner);
        d.work(&CHANGE, Ask::words("Fix handoff").file("src/handoff.c", "int x;\n"));
        d.run_until_quiet();
        let first = d.follow().queue[0].clone();
        let change = first.change.expect("the landing has its change");
        d.next(Who::Task(change), Act::Ask("Keep the source behavior?"));
        d.follow_act(owner, &OwnerAct::Start(first.after)).expect("the owner starts the change");
        let [card] = d.follow_needs().try_into().expect("one card for the follow's owner");
        assert_eq!(card.kind, NeedKind::Card);
        let words = String::from_utf8_lossy(&card.words).into_owned();
        assert!(words.starts_with(&format!("Follow 1's change {change} asks (question ")), "{words}");
        assert!(words.ends_with("): Keep the source behavior?"), "{words}");
        assert!(d.needs().is_empty(), "the source's project is asked nothing");
        match answer {
            Some(words) => d.answer(&card, words),
            None => d.cancel_card(&card, "No answer"),
        }
        d.run_until_quiet();
        let told = d.told(Who::Charter("implementer"));
        assert!(told.iter().any(|words| String::from_utf8_lossy(words).contains(heard)), "the producer heard {heard}");
        d.close();
    }
}
