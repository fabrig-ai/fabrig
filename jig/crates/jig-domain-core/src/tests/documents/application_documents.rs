//! Application subjects use core admission and the existing pacing entry points.
use crate::engine::{Peer, Request};
use crate::tests::*;
use jig_domain_contract as contract;
use jig_domain_people::ApplicationScope;

fn application_subject(scope: ApplicationScope) -> Watched {
    Watched::Application { scope, connector: 1, subject: Token::new(500) }
}
fn document_asks(out: &[Output]) -> usize {
    let mut count = 0_usize;
    for request in out {
        if let Output::Port(Request::Ask(_, contract::Ask::Parts(contract::parts::Ask::Document { .. }))) = request {
            count = count.checked_add(1).unwrap();
        }
    }
    count
}
fn mark(core: &mut Core, limits: &Limits, connector: u16) {
    let mut subjects = List::with_capacity(2);
    subjects.push(Token::new(500)).unwrap();
    subjects.push(Token::new(500)).unwrap();
    let out = watch_connector_outputs(
        core,
        limits,
        connector,
        contract::Up::Requests(contract::requests::Up::Marked { subjects }),
    );
    assert_eq!(document_asks(&out), 0);
    let mut out = finish_decision(core, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits });
    while let Some(request) = out.pop() {
        if let Output::Port(Request::Ask(_, contract::Ask::Parts(contract::parts::Ask::Document { .. }))) = request {
            panic!("a mark waits for the delivery acknowledgement");
        }
    }
}

#[test]
fn application_watch_and_read_admission_checks_the_scope_before_any_document_handoff() {
    for scope in [ApplicationScope::Project(1), ApplicationScope::Deployment] {
        let (mut core, limits) = watch_core();
        let out = watch_outputs(
            &mut core,
            &limits,
            CoreEvent::Party(crate::engine::party::In::Watch {
                watcher: Token::new(30),
                sign_in: 10,
                subject: application_subject(scope),
                window: window(),
            }),
        );
        assert_eq!(document_asks(&out), 1);
        let out = watch_outputs(
            &mut core,
            &limits,
            CoreEvent::Read {
                reader: crate::reads::Reader::Party { reply: ReplyTo::new(Token::new(31)), sign_in: 10 },
                read: crate::reads::Read::Application { scope, connector: 1, read: Token::new(501), window: window() },
            },
        );
        let Output::Port(Request::Ask(
            contract::Connector(1),
            contract::Ask::Parts(contract::parts::Ask::Read { party: 1, .. }),
        )) = &out[0]
        else {
            panic!("admitted application read reaches its owner");
        };
    }
    let (mut core, limits) = watch_core();
    let scope = ApplicationScope::Project(2);
    let out = watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Party(crate::engine::party::In::Watch {
            watcher: Token::new(30),
            sign_in: 10,
            subject: application_subject(scope),
            window: window(),
        }),
    );
    assert_eq!(document_asks(&out), 0);
    let Output::Port(Request::Ask(_, contract::Ask::Parts(contract::parts::Ask::DropDocument { subject }))) = &out[0]
    else {
        panic!("refusal drops the prepared name")
    };
    assert_eq!(*subject, Token::new(500));
    let Output::Port(Request::Now(value)) = &out[1] else { panic!("watch refused before a document handoff") };
    let Peer::Party(crate::engine::party::Out::WatchRefused { why, .. }) = value else { panic!("watch refusal") };
    assert_eq!(*why, WatchRefusal::NotAllowed);
    let out = watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Read {
            reader: crate::reads::Reader::Party { reply: ReplyTo::new(Token::new(31)), sign_in: 10 },
            read: crate::reads::Read::Application { scope, connector: 1, read: Token::new(501), window: window() },
        },
    );
    let Output::Port(Request::Ask(_, contract::Ask::Parts(contract::parts::Ask::DropDocument { .. }))) = &out[0] else {
        panic!("read refusal drops its prepared name")
    };
    let Output::Port(Request::Held(value)) = &out[1] else { panic!("read refusal is held") };
    let Peer::Party(crate::engine::party::Out::Read { answer, .. }) = value else { panic!("one read terminal") };
    assert_eq!(*answer, crate::reads::Answer::None(crate::reads::Why::Unknown));
}

#[test]
fn connector_marks_twice_in_flight_make_one_more_whole_document() {
    let (mut core, limits) = watch_core();
    let watcher = Token::new(30);
    let out = watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Party(crate::engine::party::In::Watch {
            watcher,
            sign_in: 10,
            subject: application_subject(ApplicationScope::Project(1)),
            window: window(),
        }),
    );
    assert_eq!(document_asks(&out), 1);
    let internal = core.flights.watch_flight_id(watcher).unwrap();
    let out = watch_connector_outputs(
        &mut core,
        &limits,
        1,
        contract::Up::Parts(contract::parts::Up::Made { watcher: internal, outcome: views::Made::Ready }),
    );
    let Output::Port(Request::Held(value)) = &out[0] else { panic!("delivery is held") };
    let Peer::Party(crate::engine::party::Out::ApplicationDelivery { subject, .. }) = value else {
        panic!("connector construction")
    };
    assert_eq!(*subject, Token::new(500));
    mark(&mut core, &limits, 1);
    mark(&mut core, &limits, 1);
    mark(&mut core, &limits, 2);
    let out = watch_outputs(&mut core, &limits, CoreEvent::Party(crate::engine::party::In::Delivered { watcher }));
    assert_eq!(document_asks(&out), 1);
    let internal = core.flights.watch_flight_id(watcher).unwrap();
    let out = watch_connector_outputs(
        &mut core,
        &limits,
        1,
        contract::Up::Parts(contract::parts::Up::Made { watcher: internal, outcome: views::Made::Ready }),
    );
    let Output::Port(Request::Held(value)) = &out[0] else { panic!("replacement delivery is held") };
    let Peer::Party(crate::engine::party::Out::ApplicationDelivery { .. }) = value else {
        panic!("one replacement whole document")
    };
    let out = watch_outputs(&mut core, &limits, CoreEvent::Party(crate::engine::party::In::Delivered { watcher }));
    assert_eq!(document_asks(&out), 0);
}

#[test]
fn a_connector_refusal_ends_its_watch_and_drops_the_owner_binding() {
    let (mut core, limits) = watch_core();
    let watcher = Token::new(30);
    watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Party(crate::engine::party::In::Watch {
            watcher,
            sign_in: 10,
            subject: application_subject(ApplicationScope::Project(1)),
            window: window(),
        }),
    );
    let internal = core.flights.watch_flight_id(watcher).unwrap();
    let out = watch_connector_outputs(
        &mut core,
        &limits,
        1,
        contract::Up::Parts(contract::parts::Up::Made {
            watcher: internal,
            outcome: views::Made::Gone { why: views::End::NotAllowed },
        }),
    );
    let Output::Port(Request::Held(value)) = &out[0] else { panic!("refused construction ends its watch") };
    let Peer::Party(crate::engine::party::Out::ApplicationWatchEnded { watcher: ended, connector, subject, why }) =
        value
    else {
        panic!("owner binding accompanies the ending")
    };
    assert_eq!((*ended, *connector, *subject, *why), (watcher, 1, Token::new(500), views::End::NotAllowed));
}

#[test]
fn a_connector_delivery_waits_for_the_last_commit_the_root_made() {
    use skein_lib::{Journal, Released};
    let (mut core, limits) = watch_core();
    let watcher = Token::new(30);
    watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Party(crate::engine::party::In::Watch {
            watcher,
            sign_in: 10,
            subject: application_subject(ApplicationScope::Project(1)),
            window: window(),
        }),
    );
    let internal = core.flights.watch_flight_id(watcher).unwrap();
    let out = watch_connector_outputs(
        &mut core,
        &limits,
        1,
        contract::Up::Parts(contract::parts::Up::Made { watcher: internal, outcome: views::Made::Ready }),
    );
    let mut delivery = None;
    for request in out {
        match request {
            Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
            Output::Port(Request::Held(held)) => {
                assert!(delivery.is_none());
                delivery = Some(held);
            }
            Output::Port(Request::Write(_) | Request::Ask(..) | Request::AskDecided(..) | Request::Now(_))
            | Output::Host(_) => {}
        }
    }
    let delivery = delivery.unwrap();
    let mut journal = Journal::<u64, Peer>::uncapped(4, 0);
    let mut prior = journal.decide();
    prior.push_write(123);
    journal.accept(prior);
    let commit = journal.commit().unwrap().number;
    let mut decision = journal.decide();
    decision.push_held(delivery);
    journal.accept(decision);
    assert!(journal.commit().is_none(), "construction makes no commit");
    let mut released = Queue::with_capacity(4);
    assert_eq!(journal.release(&mut released), Released::None);
    assert!(released.is_empty());
    journal.committed(commit);
    assert_eq!(journal.release(&mut released), Released::Some);
    let Some(Peer::Party(crate::engine::party::Out::ApplicationDelivery { watcher: due, .. })) = released.pop() else {
        panic!("durable connector delivery")
    };
    assert_eq!(due, watcher);
    assert!(released.is_empty());
}
