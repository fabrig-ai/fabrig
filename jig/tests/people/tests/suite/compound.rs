use jig_domain_people::{Outcome, PartyIntent, Refusal, Reply};
use jig_people_world::{
    Settings, World,
    fixtures::{PROJECT, SIGN_IN, member},
};
use skein_lib::List;

fn compound() -> PartyIntent {
    let mut operations = List::with_capacity(2);
    operations
        .push(jig_domain_contract::ops::Op::Stop { task: 1, reason: Box::from(b"Parking the task".as_slice()) })
        .expect("first operation");
    operations
        .push(jig_domain_contract::ops::Op::Stop { task: 2, reason: Box::from(b"Parking the task".as_slice()) })
        .expect("second operation");
    jig_domain_people::PartyIntent {
        scope: jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
        ops: operations,
        compound: true,
    }
}
#[test]
fn a_compound_answered_before_a_restart_is_answered_once_after_it() {
    let mut world = World::new(Settings::calm(1105));
    member(&mut world);
    world.hold_replies(true);
    let first = world.request(SIGN_IN, [1; 16], compound());
    world.commit_all();
    assert_eq!(world.reply(first), None);
    let routes = world.stats().routes;
    let replies = world.stats().replies;
    world.restart();
    world.hold_replies(false);
    let replay = world.request(SIGN_IN, [1; 16], compound());
    world.commit_all();
    assert_eq!(
        world.reply(replay),
        Some(Reply::Outcome(Outcome::Compound { project: PROJECT, operations: 2, first_message: 1 }))
    );
    assert_eq!(world.stats().routes, routes);
    assert_eq!(world.stats().replies, replies + 1);
    world.assert_settled();
}
#[test]
fn a_compound_refused_keeps_its_refusal_under_its_key_across_a_restart() {
    let mut world = World::new(Settings { authority_refuses: true, ..Settings::calm(1106) });
    member(&mut world);
    let first = world.request(SIGN_IN, [1; 16], compound());
    world.commit_all();
    let answer = Some(Reply::Outcome(Outcome::CompoundRefused { at: 1, why: Refusal::Unknown }));
    assert_eq!(world.reply(first), answer);
    world.restart();
    let routes = world.stats().routes;
    let replay = world.request(SIGN_IN, [1; 16], compound());
    world.commit_all();
    assert_eq!(world.reply(replay), answer);
    assert_eq!(world.stats().routes, routes);
    world.assert_settled();
}
