//! Task names in final refusals are not window rows
//! (jig/docs/design/client/domain/client/README.md, 11).
use jig_client::contract as c;
use jig_client_protocol_link::{self as link, translate::answers};
use jig_client_protocol_wire::{self as w, Record as _};
use jig_domain_people as people;
use jig_engine_clients_kit::{Peer, fixtures as peer};
use skein_lib::{List, Reader};

mod joint;

#[test]
fn a_stock_circle_refusal_keeps_all_names_at_each_shell() {
    let (wire, names) = stock();
    let answer = encoded_refusal(people::Refusal::Circle { tasks: names.clone(), cut: true }, &wire);
    each_shell(&answer, &c::Refusal::Circle { tasks: task_list(&names), cut: true }, "RefusalCircle.tasks", |limits| {
        limits.refusal_circle_tasks
    });
}

#[test]
fn a_stock_full_refusal_keeps_all_names_at_each_shell() {
    const REVISION: u32 = 7;
    const MORE: u32 = 5;
    let (wire, names) = stock();
    let answer = encoded_refusal(people::Refusal::Full { revision: REVISION, tasks: names.clone(), more: MORE }, &wire);
    each_shell(
        &answer,
        &c::Refusal::Full(c::RefusalFull { revision: REVISION, tasks: task_list(&names), more: MORE }),
        "RefusalFull.tasks",
        |limits| limits.refusal_full_tasks,
    );
}

fn stock() -> (w::Limits, Box<[u64]>) {
    let limits = jig_protocol_config::stock();
    let names = (1..=u64::from(limits.core.tasks.circle)).rev().collect();
    (limits.clients.wire, names)
}

fn encoded_refusal(why: people::Refusal, wire: &w::Limits) -> Box<[u8]> {
    let limits = jig_protocol_engine_clients::Limits { wire: *wire, ..peer::limits() };
    let mut engine = Peer::signed_in_with_bounds(&peer::settings(), peer::FIRST_SIGN_IN, limits, peer::http_limits());
    // The core is scripted here. Send a keyed ask to give the engine's client component an exchange to answer.
    let ask = w::Ask::Message(w::Message { project: 1, task: 1, words: Box::from(&b"One keyed exchange"[..]) });
    let keyed = w::Keyed {
        key: [1; 16],
        owner: w::Owner::Jig,
        version: w::VERSION,
        request: ask.encode(wire).expect("ask fits engine wire"),
        value: None,
    };
    let exchange = engine.post_signed(b"/jig/v1/request", keyed.encode(wire).expect("keyed ask fits engine wire"));
    let Some(jig_domain_core::engine::party::In::Act { act, .. }) = engine.take_party() else {
        panic!("the keyed ask reaches the core");
    };
    let jig_domain_contract::ops::Actor::Party { reply, .. } = act.by else { panic!("a person's keyed ask") };
    engine.answer_request(reply, people::Reply::Outcome(people::Outcome::refused(why)));
    engine.answered(exchange).expect("engine encoded the refusal").into()
}

fn each_shell(bytes: &[u8], refusal: &c::Refusal, field: &str, bound: fn(&w::Limits) -> u32) {
    let ceiling = bound(&w::CEILINGS);
    for (shell, limits) in [
        ("terminal", temper_client_shell_terminal::limits::native().client),
        ("web", temper_client_shell_web::limits::client_for(false)),
        ("web small window", temper_client_shell_web::limits::client_for(true)),
        ("tools", temper_client_tools::limits::client()),
    ] {
        let limits = link::Limits::new(limits.client.domain, limits.client.exchanges).expect("shipped shell limits");
        let record = w::KeyedAnswer::decode(limits.wire(), &mut Reader::new(bytes)).expect("keyed answer envelope");
        assert_eq!(
            answers::answer(record, &limits),
            Ok(c::Answer::Refused { at: None, refusal: refusal.clone() }),
            "{shell} must read {field} at the engine's bound"
        );
        assert_eq!(bound(limits.wire()), ceiling, "{shell} wire {field}");
        assert_eq!(bound(limits.receiving()), ceiling, "{shell} receiving {field}");
    }
}

fn task_list(names: &[u64]) -> List<u64> {
    let mut list = List::with_capacity(u32::try_from(names.len()).expect("bounded task names"));
    for &name in names {
        list.push(name).expect("room for each name");
    }
    list
}
