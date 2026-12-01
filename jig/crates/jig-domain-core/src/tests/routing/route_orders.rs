//! Carried ownership precedes the whole admission output (skein's programming-model.md, 7.2).
use crate::engine::{Peer, Request};
use crate::tests::*;
use jig_domain_contract as contract;

const REPLY: Token = Token::new(9705);
const VALUE: u64 = 1_u64 << 63;
const OWNER: Token = Token::new(9706);
const KEY: [u8; 16] = [75; 16];
const CONNECTOR: u16 = 1;
const UNASSIGNED_PROJECT: u32 = 2;
// An unused application admission can erase an expired answer, save its
// replacement, answer, and drop the owner's input.
const OUTPUTS: u32 = 5;

/// A carried value the core leaves unused is handed back before every
/// other output of its route, the answer included, however many outputs
/// the route makes.
#[test]
fn an_unused_carried_value_leaves_before_the_rest_of_a_wide_route() {
    let (mut core, mut limits) = core();
    core.projects.clear_fixture_numbers();
    core.projects.add_fixture_number(UNASSIGNED_PROJECT).expect("fixture project capacity");
    // Keep the sign-in alive beyond the retained answer's expiry.
    limits.people.sign_in_lifetime = Duration::from_secs(600);
    let mut env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let _project = step(
        &mut core,
        &env,
        CoreEvent::People(people::Event::Roles { project: UNASSIGNED_PROJECT, holdings: Box::new([]) }),
    );
    let identity = core.people.identity(1).expect("fixture owner").clone();
    let mut signed = step(
        &mut core,
        &env,
        CoreEvent::Party(crate::engine::party::In::SignIn {
            until: None,
            reply_to: ReplyTo::new(REPLY),
            identity,
            held: None,
        }),
    );
    let mut sign_in = None;
    while let Some(request) = signed.pop() {
        if let Output::Port(Request::Held(held)) = request
            && let Peer::Party(crate::engine::party::Out::Reply {
                reply: people::Reply::SignedIn { sign_in: number, .. },
                ..
            }) = held
        {
            sign_in = Some(number);
        }
    }
    let sign_in = sign_in.expect("signed-in owner");
    let _expired = step(&mut core, &env, application(sign_in, None));
    let after_retention = Duration::from_secs(121);
    env.now = Time::ZERO.checked_add(after_retention).expect("story time");
    env.wall = Wall::from_nanos(after_retention.as_nanos());
    let mut out = step(&mut core, &env, application(sign_in, Some(Carried { number: VALUE, digest: [7; 32] })));
    let mut outputs = List::with_capacity(out.len());
    for _ in 0..out.len() {
        outputs.push(out.pop().expect("route output count")).expect("one place per output");
    }
    assert_eq!(outputs.len(), OUTPUTS);
    let [
        Output::Port(Request::Held(unused)),
        Output::Port(Request::Write(Write::Erase(Key::People(people::Key::Answer(erased))))),
        Output::Port(Request::Write(Write::Save(Record::People(people::Stored::Answer { key, outcome, .. })))),
        Output::Port(Request::Held(answer)),
        Output::Port(Request::Ask(
            contract::Connector(CONNECTOR),
            contract::Ask::Requests(contract::requests::Ask::Drop { owner: OWNER }),
        )),
    ] = outputs.as_slice()
    else {
        panic!("unused, erase, save, answer, owner drop: {outputs:?}")
    };
    let Peer::Party(crate::engine::party::Out::CarriedUnused { number: VALUE }) = unused else {
        panic!("unused carried value is first")
    };
    assert_eq!(*erased, people::RequestKey { person: 1, key: KEY });
    assert_eq!(key, erased);
    let Peer::Party(crate::engine::party::Out::Reply { to, reply: people::Reply::Outcome(reply) }) = answer else {
        panic!("one keyed answer")
    };
    assert_eq!(*to, ReplyTo::new(REPLY));
    assert_eq!(reply, outcome);
    assert_eq!(*outcome, people::Outcome::refused(people::Refusal::Role { held: None }));
}

fn application(sign_in: u64, carried: Option<Carried>) -> CoreEvent {
    CoreEvent::Act {
        act: Box::new(ops::Act::one(
            ops::Actor::Party { reply: ReplyTo::new(REPLY), sign_in, key: KEY },
            people::ApplicationScope::Project(UNASSIGNED_PROJECT),
            ops::Op::Application { connector: CONNECTOR, digest: [7; 32] },
        )),
        carrying: Some(Carrying::Application { owner: OWNER, carried, named_tasks: Box::new([]) }),
        models: Box::new([]),
    }
}
