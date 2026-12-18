use super::{connect::opened, fixtures as f};
use crate::{Address, Choice, Event, Place, Request, forge};
use jig_client::{self as client, Down, Up};
use skein_lib::{List, Queue, Token};
use temper_client_protocol_wire::{self as wire, v1 as w};

const HERE: u16 = 3;

fn step(root: &mut crate::Domain, event: Event) -> Queue<Request> {
    let mut out = Queue::uncapped();
    crate::step(root, &f::env(&f::limits()), event, &mut out);
    out
}
fn deliver(root: &mut crate::Domain, watch: Token, connection: w::Connection) -> Queue<Request> {
    let mut rows = List::with_capacity(1);
    rows.push(w::ForgeRow {
        installation_revision: 0,
        catching_up: None,
        starts_with: w::StartsWith::Repository,
        makings: List::with_capacity(0),
        host: b"git.example:3000".as_slice().into(),
        number: HERE,
        kind: w::Kind::Forgejo,
        mode: w::Mode::Owned,
        connection,
        offer: w::Offer::Offered,
        first: None,
        installations: List::with_capacity(0),
        ended: None,
        app: None,
        web: None,
        repositories: List::with_capacity(0),
        owned: None,
        admin: false,
        read_only: false,
        ended_stop: None,
    })
    .unwrap();
    step(
        root,
        Event::Client {
            event: client::Event::Up {
                up: Up::FamilyDelivered {
                    watch,
                    record: client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: wire::forges(&w::Forges {
                            playground_revision: 0,
                            forges: rows,
                            full: List::with_capacity(0),
                            linked: false,
                        }),
                    },
                    digest: [0; 32],
                },
            },
        },
    )
}
fn sends(mut out: Queue<Request>) -> List<Token> {
    let mut sent = List::with_capacity(8);
    while let Some(request) = out.pop() {
        if let Request::Unlinked { request: client::UnlinkedRequest::Down { down: Down::Send { attempt, .. } } } =
            request
        {
            sent.push(attempt).unwrap();
        }
    }
    sent
}
fn press(root: &mut crate::Domain) -> List<Token> {
    sends(f::form_act(root, forge::Act::SetUp { forge: HERE }))
}
fn answer(root: &mut crate::Domain, attempt: Token, outcome: w::Outcome) {
    step(
        root,
        Event::Client {
            event: client::Event::Up {
                up: Up::Answer {
                    attempt,
                    envelope: skein_lib::RequestEnvelope::Final,
                    answer: Some(client::Answered::Family(client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: wire::answer(&w::Answer { outcome }),
                    })),
                    why: None,
                },
            },
        },
    );
}
fn setting_up(step: Option<w::SetUpStep>) -> w::Connection {
    w::Connection::SettingUp(w::SettingUp { step, fetched: None })
}
fn failed() -> w::Connection {
    w::Connection::SetUpFailed(w::SetUpFailed { why: b"preparing: fake disk full".as_slice().into(), at: None })
}

#[test]
fn a_running_or_failed_setup_is_not_sent_again_when_its_page_opens() {
    for connection in [
        setting_up(None),
        setting_up(Some(w::SetUpStep::Fetch)),
        setting_up(Some(w::SetUpStep::Prepare)),
        setting_up(Some(w::SetUpStep::Run)),
        w::Connection::Connecting,
        failed(),
    ] {
        for address in [Address::ConnectForge { forge: Some(Choice::Forge(HERE)) }, Address::Forges] {
            let (mut root, _, watch) = opened(true);
            let went = step(&mut root, Event::Went { place: Place::Address(address.clone()) });
            let delivered = deliver(&mut root, watch, connection.clone());
            assert!(sends(went).is_empty() && sends(delivered).is_empty(), "{connection:?} at {address:?}");
            assert!(root.forge().set_up().is_none(), "{connection:?} at {address:?}");
        }
    }
}

#[test]
fn a_press_sends_once_until_the_box_answers_and_each_refusal_frees_it() {
    for connection in [w::Connection::NotSetUp, failed()] {
        for refusal in [w::SetUpRefusal::NotOffered, w::SetUpRefusal::NotUnderTheBox, w::SetUpRefusal::Busy] {
            let (mut root, _, watch) = opened(true);
            deliver(&mut root, watch, connection.clone());
            let first = press(&mut root);
            assert_eq!(first.len(), 1, "{connection:?}");
            assert!(press(&mut root).is_empty(), "a second press before the answer sends nothing");
            assert!(root.forge().set_up().unwrap().progress.is_some());
            answer(
                &mut root,
                *first.get(0).unwrap(),
                w::Outcome::SetUpRefused(w::SetUpRefused { why: refusal.clone() }),
            );
            assert!(root.forge().set_up().unwrap().progress.is_none());
            assert_eq!(press(&mut root).len(), 1, "{refusal:?} frees the press");
        }
    }
}
