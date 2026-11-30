use super::fixtures as f;
use jig_client::{Ask, contract::Scope};
use temper_client_protocol_wire::{self as wire, v1 as w};

const FORGE: u16 = 3;
pub(super) const KEEP: &[&str] = &["forge", "link-client", "3", "forgejo-client"];
const CLEAR: &[&str] = &["forge", "link-client", "3"];
pub(super) const START: &[&str] = &["forge", "link", "3"];
const FINISH: &[&str] = &["forge", "link", "3", "AAAAA-AAAAA"];
const ADDRESS: &[u8] = b"https://forge.example/login/oauth/authorize?state=fixture";

#[test]
fn the_link_tools_send_their_typed_requests_without_values() {
    for (words, expected_scope, expected) in [
        (
            KEEP,
            Scope::Deployment,
            w::Request::LinkClient(w::LinkClient { forge: FORGE, client: Some(b"forgejo-client".as_slice().into()) }),
        ),
        (CLEAR, Scope::Deployment, w::Request::LinkClient(w::LinkClient { forge: FORGE, client: None })),
        (START, Scope::Own, w::Request::LinkAccount(w::LinkAccount { forge: FORGE, code: None })),
        (
            FINISH,
            Scope::Own,
            w::Request::LinkAccount(w::LinkAccount { forge: FORGE, code: Some(b"AAAAA-AAAAA".as_slice().into()) }),
        ),
    ] {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit_value(words, None);
        let Ask::Family { scope, record } = &root.sends[&call].2 else { panic!("forge-family request") };
        assert_eq!(*scope, expected_scope);
        assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
        let request = wire::decode_requesting(&record.bytes, &w::CEILINGS).expect("complete request");
        assert_eq!(request.request, expected);
        assert!(root.carried.is_empty());
    }
}

fn printed(words: &[&str], answer: w::Outcome, json: bool) -> crate::jig::Printed {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit_prepared(f::call(words), json, None);
    root.adoption_answer(call, answer);
    root.answer(call).expect("link answer")
}

#[test]
fn the_link_tools_print_their_successes_in_text_and_json() {
    for (words, answer, text, json) in [
        (KEEP, w::Outcome::LinkClientKept,
         b"link client kept on forge 3; its redirect address: PUBLIC/forges/3/link\nPUBLIC is temper's public address, or its listener address if no public address is configured.\n".as_slice(),
         br#"{"kept":{"forge":3,"redirect":"PUBLIC/forges/3/link"}}"#.as_slice()),
        (CLEAR, w::Outcome::LinkClientKept, b"cleared\n", br#"{"cleared":{}}"#),
        (START, w::Outcome::Link(w::Link { address: ADDRESS.into() }),
         b"Open this address in a browser signed in to forge.example as yourself:\nhttps://forge.example/login/oauth/authorize?state=fixture\nforge link 3 CODE\n",
         br#"{"link":{"address":"https://forge.example/login/oauth/authorize?state=fixture"}}"#),
        (FINISH, w::Outcome::Linked(w::Linked { forge: FORGE, user: 7, login: b"ada".as_slice().into(), host: b"forge.example".as_slice().into(), was: Some(9), from: Some(21) }),
         b"linked: ada (user 7) on forge.example\nreplaced user 9\ntaken from party 21\n",
         br#"{"linked":{"forge":3,"user":7,"login":"ada","host":"forge.example","was":9,"from":21}}"#),
    ] {
        for (structured, expected) in [(false, text), (true, json)] {
            let result = printed(words, answer.clone(), structured);
            assert_eq!(result.status, 0);
            assert_eq!(result.stdout.as_ref(), expected);
            assert!(result.stderr.is_empty());
        }
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the test assembles expected text and JSON from table rows")]
fn the_link_tools_print_each_refusal_and_exit_two() {
    for (words, answer, name, reason) in [
        (
            KEEP,
            w::Outcome::ConnectRefused(w::ConnectRefused { why: w::ForgeRefusal::Role }),
            "role",
            "not the deployment's owner",
        ),
        (
            START,
            w::Outcome::ConnectRefused(w::ConnectRefused { why: w::ForgeRefusal::NoSuchForge }),
            "no_such_forge",
            "no such forge",
        ),
        (START, refused(w::LinkRefusal::NotAPerson), "not_a_person", "not a person"),
        (
            START,
            refused(w::LinkRefusal::NotOffered),
            "not_offered",
            "not offered on this forge yet: a person links their own account on a connected Forgejo",
        ),
        (
            KEEP,
            refused(w::LinkRefusal::InvalidClient),
            "invalid_client",
            "client ID must be 1 to 255 printable ASCII bytes without spaces",
        ),
        (
            START,
            refused(w::LinkRefusal::NoClient),
            "no_client",
            "no client ID: an owner sets it with forge link-client",
        ),
        (START, refused(w::LinkRefusal::NoWeb), "no_web", "no web address"),
        (START, refused(w::LinkRefusal::Busy), "busy", "busy"),
        (FINISH, refused(w::LinkRefusal::UnknownCode), "unknown_code", "unknown code"),
        (FINISH, refused(w::LinkRefusal::Writer), "writer", "temper's writer"),
        (FINISH, refused(w::LinkRefusal::Full), "full", "full"),
    ] {
        let json = format!("{{\"refused\":{{\"why\":\"{name}\",\"words\":\"{reason}\"}}}}");
        let text = format!("refused: {reason}\n");
        for (structured, expected) in [(false, text), (true, json)] {
            let result = printed(words, answer.clone(), structured);
            assert_eq!(result.status, 2);
            assert_eq!(result.stderr.as_ref(), expected.as_bytes());
            assert!(result.stdout.is_empty());
        }
    }
}
fn refused(why: w::LinkRefusal) -> w::Outcome {
    w::Outcome::LinkRefused(w::LinkRefused { why })
}
