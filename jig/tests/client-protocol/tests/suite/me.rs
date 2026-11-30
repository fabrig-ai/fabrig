//! The signed-in party's document through the engine and native bytes (client/domain/contract/documents.md, 1).
use jig_client::{Answered, Ask, Asker, Handle, Key, Latest, Outcome, Watchable, contract};
use jig_client_protocol_world::{
    client::{Front, Story},
    fixtures,
};
use skein_lib::{Duration, List};

const ME: Handle = Handle { asker: Asker::JIG, number: 1 };
const CHANGE: Key = Key { asker: Asker::JIG, number: 2 };
const WAIT: Duration = Duration::from_secs(1);

#[test]
fn me_says_the_engines_words_bound() {
    // Distinct from the profile's people.words of 64.
    const WORDS_BYTES: u32 = 37;
    let mut limits = fixtures::owner_limits();
    limits.engine.people.words = WORDS_BYTES;
    let mut story = Story::reading_chat_with(fixtures::SEED, fixtures::turn_bytes(), fixtures::domain_limits(), limits);
    story.watch(ME, Watchable::Jig(contract::Subject::Me));
    let Some(Latest::Jig(contract::Delivery::Me(me))) = story.client.document(ME).expect("watched me").latest else {
        panic!("signed-in me")
    };
    assert_eq!(me.words_bytes, WORDS_BYTES);
}

#[test]
fn the_stream_brings_me_recovers_it_and_refuses_an_unserved_jig_version() {
    use jig_client::{Link, State};
    let mut story = Story::live(fixtures::SEED);
    story.watch(ME, Watchable::Jig(contract::Subject::Me));
    let party = story.client.link().party.expect("hello confirmed the party");
    let Some(Latest::Jig(contract::Delivery::Me(me))) = story.client.document(ME).expect("shared me").latest else {
        panic!("hello carried me");
    };
    assert_eq!(me.party.number, party);
    assert_eq!(story.client.document(ME).expect("shared me").state, State::Live);
    story.cut_stream();
    assert!(story.run_until(|s| s.client.link().state == Link::Offline, Duration::from_secs(1)));
    assert_eq!(story.client.document(ME).expect("held me").state, State::Behind);
    assert!(story.run_until(|s| s.client.link().state == Link::Live, Duration::from_secs(1)));
    assert_eq!(story.client.link().party, Some(party));
    assert_eq!(story.client.document(ME).expect("recovered me").state, State::Live);
    story.serve_jig(jig_client_protocol_wire::VERSION.checked_add(1).expect("next version"));
    assert!(story.run_until(|s| s.client.link().state == Link::OutOfDate, Duration::from_secs(1)));
    assert!(!story.client.link().unreadable);
    assert_eq!(story.client.document(ME).expect("ended me").state, State::Ended);
}

#[test]
fn a_new_member_moves_me_for_both_project_members() {
    let mut story = Story::live(fixtures::SEED);
    story.add_second_client_as(fixtures::identity(2));
    story.watch(ME, Watchable::Jig(contract::Subject::Me));
    story.watch_second(ME, Watchable::Jig(contract::Subject::Me));
    assert!(story.run_until(|s| s.changed(ME) > 0 && s.second().changed(ME) > 0, WAIT));
    assert_eq!(me(&story).party.number, fixtures::FIRST_OWNER);
    let member = me(story.second()).party.number;
    assert_ne!(member, fixtures::FIRST_OWNER);
    assert!(me(story.second()).projects.is_empty(), "the project has only its owner");
    let before = project(&story).members;
    let (owner_changes, member_changes) = (story.changed(ME), story.second().changed(ME));

    let holdings = List::from_boxed(Box::new([
        contract::Holding { party: fixtures::FIRST_OWNER, role: contract::HeldRole::Owner },
        contract::Holding { party: member, role: contract::HeldRole::Member },
    ]));
    change(
        &mut story,
        contract::Ask::SetRoles { project: fixtures::PROJECT, holdings },
        contract::DocumentOutcome::RolesSet { project: fixtures::PROJECT },
    );
    assert!(
        story.run_until(|s| s.changed(ME) > owner_changes && s.second().changed(ME) > member_changes, WAIT),
        "both parties receive their new me"
    );
    assert_ne!(project(&story).members, before);
    assert_eq!(project(story.second()).members, project(&story).members);
}

#[test]
fn renaming_a_project_keeps_its_members_mark() {
    const NAME: &[u8] = b"Renamed project";
    let mut story = Story::live(fixtures::SEED);
    story.watch(ME, Watchable::Jig(contract::Subject::Me));
    assert!(story.run_until(|s| s.changed(ME) > 0, WAIT));
    let before = project(&story).members;
    let changes = story.changed(ME);

    change(
        &mut story,
        contract::Ask::Rename { project: fixtures::PROJECT, name: contract::Text::new(NAME.into(), 32).expect("name") },
        contract::DocumentOutcome::Renamed { project: fixtures::PROJECT },
    );
    assert!(story.run_until(|s| s.changed(ME) > changes, WAIT));
    assert_eq!(project(&story).name.bytes(), NAME);
    assert_eq!(project(&story).members, before);
}

fn change(story: &mut Story, ask: contract::Ask, outcome: contract::DocumentOutcome) {
    story.send(CHANGE, Ask::Jig(Box::new(ask)));
    assert!(story.run_until(|s| !s.answered(CHANGE).is_empty(), WAIT));
    assert_eq!(
        story.answered(CHANGE),
        [Outcome::Answered(Answered::Jig(contract::Answer::Done(contract::Outcome::Document(outcome))))]
    );
}

fn me(front: &Front) -> &contract::Me {
    let Some(Latest::Jig(contract::Delivery::Me(me))) = front.client.document(ME).expect("me watch").latest else {
        panic!("signed-in me")
    };
    me
}

fn project(front: &Front) -> &contract::MeProject {
    me(front).projects.iter().find(|project| project.project == fixtures::PROJECT).expect("project in me")
}
