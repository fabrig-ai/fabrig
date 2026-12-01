use super::{Class, Event, Resume, application, class, host, party, store};
use crate::{PublicRead, SettledAnswer};
use alloc::boxed::Box;
use jig_domain_contract::{ops, requests::ApplicationScope};
use skein_lib::{Duration, ReplyTo, Token};

const TOKEN: Token = Token::new(1);

#[test]
fn store_events_are_always_taken() {
    assert_eq!(class(&Event::Store(store::In::Opened { pending: false })), Class::Taken);
}

#[test]
fn each_input_has_one_admission_class() {
    let reply = ReplyTo::new(TOKEN);
    let act = party::In::Act {
        act: Box::new(ops::Act::one(
            ops::Actor::Party { sign_in: 1, key: [1; 16], reply: ReplyTo::new(TOKEN) },
            ApplicationScope::Own,
            ops::Op::Conclude { task: 1 },
        )),
        carrying: None,
        models: Box::new([]),
    };
    let call = host::In::Call(Box::new(host::Call {
        run: TOKEN,
        attempt: TOKEN,
        name: Box::from(&b"call"[..]),
        tool: Box::from(&b"read"[..]),
        input: Box::new([]),
        writes: false,
        deadline: Duration::from_secs(1),
        decoded: host::Decoded::Answered(SettledAnswer::Host { error: false, body: Box::new([]) }),
    }));
    let read = PublicRead { owner: 0, kind: 1, version: 1, project: None, task: None };
    for (input, expected) in [
        (Event::Resume(Resume(TOKEN)), Class::Taken),
        (Event::Party(act), Class::New),
        (Event::Host(host::Channel(TOKEN), call), Class::New),
        (Event::Party(party::In::PublicRead { reply, read }), Class::Public),
    ] {
        assert_eq!(class(&input), expected, "{input:?}");
    }
}

#[test]
fn ports_agree_with_the_wrapped_input() {
    let party = party::In::WatchRun { watcher: TOKEN, sign_in: 1, task: 1, turn: None, offset: 0 };
    let application = application::In::Stopping;
    let host = host::In::Lost;
    let hosting = host::Hosting::Subscribe {
        to: ReplyTo::new(TOKEN),
        key: crate::CallKey { task: 1, attempt: 1, completion: 1, position: 0 },
        connector: 1,
        topic: 1,
        resources: Box::new([]),
    };
    for (expected, input) in [
        (party.class(), Event::Party(party)),
        (application.class(), Event::Application(application)),
        (host.class(), Event::Host(host::Channel(TOKEN), host)),
        (hosting.class(), Event::Hosting(hosting)),
    ] {
        assert_eq!(class(&input), expected, "{input:?}");
    }
}
