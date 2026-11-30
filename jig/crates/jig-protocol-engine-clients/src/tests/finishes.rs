//! A pasted address is held, bounded and erased once (protocol/store/secrets.md).
use super::fixtures::{self as f, Exchange};
use crate::{Event, Message, Request, SecretOwner, SecretsAnswer, SecretsRequest};
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use jig_domain_core_vocabulary as core;
use jig_domain_people as p;
use skein_lib::{Secret, Token, Writer};
const SOURCE: u32 = 29;
// Matches this world's configured driver redirect bound.
const REDIRECT_BYTES: usize = 4096;
const HELD_NUMBER: u64 = (1 << 63) + (1 << 62);
// Room for a message carrying an address at its bound.
fn roomy() -> Exchange {
    let mut env = f::env();
    env.limits.message_bytes = 8192;
    Exchange::with_env(env)
}
fn finish(exchange: &mut Exchange, bytes: &[u8]) -> Token {
    let change = w::AccountChange::FinishSignIn(w::AccountChangeFinishSignIn {
        source: SOURCE,
        digest: skein_lib::sha256::digest(bytes),
    });
    let ask = w::Ask::AccountChange(w::AskAccountChange { holder: w::AskAccountHolder::Own, change });
    let keyed = w::Keyed {
        key: [5; 16],
        owner: w::Owner::Jig,
        version: jig_client_protocol_wire::VERSION,
        request: f::encode_ask(&ask),
        value: Some(Secret::new(Box::from(bytes))),
    };
    let mut writer = Writer::new(
        usize::try_from(keyed.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    keyed.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
    let owner = exchange.send(Message::Request(writer.finish()));
    exchange.authenticate();
    owner
}
#[test]
fn a_finish_at_its_address_bound_is_held() {
    let mut exchange = roomy();
    let bytes = skein_lib::bytes::zeroed(REDIRECT_BYTES);
    finish(&mut exchange, &bytes);
    let Some(Request::Secrets(SecretsRequest::Hold { value, .. })) = exchange.out.pop() else { panic!("hold address") };
    assert_eq!(value.expose(), &*bytes);
    assert!(exchange.out.is_empty());
}
#[test]
fn a_finish_past_its_address_bound_holds_nothing() {
    let mut exchange = roomy();
    let bytes = skein_lib::bytes::zeroed(REDIRECT_BYTES + 1);
    let owner = finish(&mut exchange, &bytes);
    let w::Final::Refused(row) = exchange.final_answer(owner) else { panic!("limit") };
    let w::Refusal::Limit(_) = &row.refusal else { panic!("limit refusal") };
    assert!(exchange.out.is_empty());
}
#[test]
fn an_unused_finish_erases_its_held_address_once() {
    let mut exchange = roomy();
    let address = b"http://127.0.0.1:1455/auth/callback?code=c&state=s";
    let owner = finish(&mut exchange, address);
    let Some(Request::Secrets(SecretsRequest::Hold { exchange: token, .. })) = exchange.out.pop() else {
        panic!("hold")
    };
    exchange.component.down(
        &exchange.env,
        Event::Secrets(SecretsAnswer::Carried { exchange: token, number: Some(HELD_NUMBER) }),
        &mut exchange.out,
    );
    let Some(Request::Party(event)) = exchange.out.pop() else { panic!("core input") };
    let jig_domain_core_vocabulary::engine::party::In::Act {
        act, carrying: Some(core::Carrying::Key(carried)), ..
    } = *event
    else {
        panic!("carried input")
    };
    let jig_domain_people::operations::Actor::Party { reply: reply_to, .. } = act.by else { panic!("carried input") };
    let ask = jig_domain_people::PartyIntent { scope: act.scope, ops: act.ops, compound: act.compound };
    assert_eq!(
        ask,
        jig_domain_people::PartyIntent::one(
            jig_domain_people::ApplicationScope::Own,
            jig_domain_people::operations::Op::AccountChange {
                holder: p::AccountHolder::Own,
                change: p::AccountChange::FinishSignIn { source: SOURCE, digest: skein_lib::sha256::digest(address) }
            }
        )
    );
    assert_eq!(carried.number, HELD_NUMBER);
    for _ in 0_u8..2 {
        exchange.component.down(
            &exchange.env,
            Event::Application(crate::FromApplication::Unused { number: HELD_NUMBER }),
            &mut exchange.out,
        );
    }
    let Some(Request::Secrets(SecretsRequest::Erase { owner: SecretOwner::Carried(HELD_NUMBER) })) = exchange.out.pop()
    else {
        panic!("erase once")
    };
    assert!(exchange.out.is_empty());
    exchange.reply(reply_to, p::Reply::Refused(p::Refusal::SignInRedirect { why: p::SignInRedirectWhy::NotWaiting }));
    let w::Final::Refused(row) = exchange.final_answer(owner) else { panic!("refused") };
    let w::Refusal::SignInRedirect(row) = &row.refusal else { panic!("redirect refusal") };
    assert_eq!((&row.why), &w::SignInRedirectWhy::NotWaiting);
    assert!(exchange.out.is_empty());
}
