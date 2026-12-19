//! A standing role owns a follow, and the question its change's producer asks reaches the role, not a person:
//! the role's answer reaches the producer.
//! A port of `follow_changes/role.rs`'s `a_follow_links_its_changes_question_to_its_question_for_the_role`.
//!
//! The port drops the relay's links between the change's question, the follow's and the role's (the step tests
//! keep them) and the role's restart, and keeps what the producer and the role were told.
use temper_engine_kit::{Act, FOLLOWING, FollowOwner, FollowStart, Who, deploy_following};

#[test]
fn a_standing_role_answers_its_follows_question() {
    let mut d = deploy_following();
    let role = d.seat_standing_role(FOLLOWING, "Watch the source and answer its ports");
    d.offer_follow(FollowOwner::Task(role), FollowStart::Code, None);
    d.next(Who::Charter("implementer"), Act::Ask("Port `vsr_tick` as a loop or recursion?"));
    d.next(Who::Task(role), Act::Answer("A loop, as C does."));
    // A landing nobody's change made: the follow's change is the only one the implementer works.
    d.push(b"main", "src/vsr_tick.c", "int x;\n");
    d.run_until_quiet();
    let heard = d.told(Who::Task(role));
    let asked = |words: &[u8]| String::from_utf8_lossy(words).contains("Port `vsr_tick` as a loop or recursion?");
    assert!(heard.iter().any(|words| asked(words)), "the role was asked the producer's question");
    assert!(d.follow_needs().is_empty() && d.needs().is_empty(), "no person was asked");
    let told = d.told(Who::Charter("implementer"));
    assert!(
        told.iter().any(|words| String::from_utf8_lossy(words).contains("A loop, as C does.")),
        "the producer heard the role's answer"
    );
    d.close();
}
