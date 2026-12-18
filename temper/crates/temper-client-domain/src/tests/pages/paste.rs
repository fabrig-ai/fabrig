#![allow(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "typed request and secret-redaction assertions"
)]
use super::{
    accounts::{deliver, document, event, opened, sends, started},
    fixtures,
};
use crate::{
    Action, Address, Event,
    pages::{
        self,
        accounts::{Operation, PasteState as S, Row, Way, request::Request},
        connect_model::Act,
    },
};
use jig_client::{Told, contract as c};
use skein_lib::{Queue, Secret};
const NAME: [u8; 16] = [98; 16];
const WAY: Way = Way::SignIn { provider: 17, plan: true };
fn secret(bytes: &[u8]) -> Secret {
    Secret::new(Box::from(bytes))
}
fn out() -> Queue<pages::Request> {
    Queue::with_capacity(4)
}
fn started_answer() -> jig_client::Outcome {
    finishing_answer(c::DocumentOutcome::AccountSignInStarted {
        source: 43,
        address: b"https://issuer.test/start".as_slice().into(),
    })
}
fn form(root: &crate::Domain) -> Request {
    let mut request = Request::default();
    request.send(NAME, c::Ask::SignIn { holder: c::AskAccountHolder::Own, provider: 17 }, false, &mut 0, &mut out());
    let key = request.pending.as_ref().unwrap().key;
    request.told(root.client(), &Told::Answered { key, outcome: started_answer() });
    request
}
fn finishing_answer(outcome: c::DocumentOutcome) -> jig_client::Outcome {
    jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(c::Outcome::Document(outcome))))
}
fn refusal(why: c::SignInRedirectWhy) -> jig_client::Outcome {
    jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Refused {
        refusal: c::Refusal::SignInRedirect { why },
        at: None,
    }))
}
fn finish(request: &mut Request, root: &crate::Domain) -> Queue<pages::Request> {
    let mut result = out();
    request.finish(root.client(), NAME, &mut 10, &mut result);
    result
}
fn answer(request: &mut Request, root: &crate::Domain, outcome: jig_client::Outcome) {
    let key = request.paste.pending.as_ref().unwrap().key;
    assert!(request.told(root.client(), &Told::Answered { key, outcome }));
}
fn end(root: &mut crate::Domain, watch: skein_lib::Token) {
    let c::WatchEvent::Delivered(c::Delivery::Accounts(mut doc)) = document(false) else { unreachable!() };
    doc.last_end = Some(c::AccountLastEnd { source: 43, end: c::AccountEnd::Made { account: 29, declined: false } });
    deliver(root, watch, c::WatchEvent::Delivered(c::Delivery::Accounts(doc)));
}
#[test]
fn the_paste_waits_under_a_started_sign_in_and_is_closed_without_one() {
    let (root, _, _) = opened(c::HeldRole::Member);
    assert_eq!(Request::default().paste_state(root.client()), S::Closed);
    assert_eq!(form(&root).paste_state(root.client()), S::Waiting { ready: false });
}
#[test]
fn a_paste_is_trimmed_around_and_held_until_sent() {
    let (root, _, _) = opened(c::HeldRole::Member);
    let mut request = form(&root);
    request.paste_value(secret(b" \t\r\nfixture address\n\r\t "), 256);
    assert_eq!(request.paste_state(root.client()), S::Waiting { ready: true });
    let pages::Request::Client(jig_client::Event::Carry { request: ask, value, .. }) =
        finish(&mut request, &root).pop().unwrap()
    else {
        panic!("carry")
    };
    assert!(value.unwrap().expose() == b"fixture address");
    assert_eq!(
        ask,
        jig_client::Ask::Jig(Box::new(c::Ask::AccountChange {
            holder: c::AskAccountHolder::Own,
            change: c::AccountChange::FinishSignIn {
                source: 43,
                digest: skein_lib::sha256::digest(b"fixture address")
            }
        }))
    );
}
#[test]
fn a_paste_at_the_bound_is_held_and_one_past_it_is_too_long() {
    let (root, _, _) = opened(c::HeldRole::Member);
    let mut request = form(&root);
    for (bytes, state) in [
        (b"abcd".as_slice(), S::Waiting { ready: true }),
        (b"abcde", S::TooLong),
        (b" \t\r\n", S::Waiting { ready: false }),
    ] {
        request.paste_value(secret(bytes), 4);
        assert_eq!(request.paste_state(root.client()), state);
    }
}
#[test]
fn finish_sends_one_carried_finish_for_the_sign_ins_source_and_drops_the_value() {
    let (root, _, _) = opened(c::HeldRole::Member);
    let mut request = form(&root);
    request.paste_value(secret(b"fixture"), 256);
    let written = request.paste.written();
    let original = request.pending.as_ref().unwrap().key;
    assert_eq!(finish(&mut request, &root).len(), 1);
    assert!(finish(&mut request, &root).is_empty());
    assert_eq!(request.paste.written(), written + 1);
    assert_eq!(request.pending.as_ref().unwrap().key, original);
    answer(&mut request, &root, jig_client::Outcome::Lost);
    assert!(finish(&mut request, &root).is_empty());
}
#[test]
fn a_finish_out_is_sending_and_the_page_is_busy() {
    let (root, _, _) = opened(c::HeldRole::Member);
    let mut request = form(&root);
    request.paste_value(secret(b"fixture"), 256);
    finish(&mut request, &root);
    request.paste_value(secret(b"another"), 256);
    assert_eq!(request.paste_state(root.client()), S::Sending);
    assert!(request.busy(root.client()));
    let key = request.paste.pending.as_ref().unwrap().key;
    assert!(request.told(root.client(), &Told::Pending { key }));
    answer(&mut request, &root, jig_client::Outcome::Unsent);
    assert!(finish(&mut request, &root).is_empty());
}
#[test]
fn answered_finishing_reads_finishing_until_the_watch_shows_the_end() {
    let (mut root, _, watch) = opened(c::HeldRole::Member);
    let mut request = form(&root);
    request.paste_value(secret(b"fixture"), 256);
    finish(&mut request, &root);
    answer(&mut request, &root, finishing_answer(c::DocumentOutcome::AccountFinishing { source: 43 }));
    assert_eq!(request.paste_state(root.client()), S::Finishing);
    end(&mut root, watch);
    request.refresh(root.client());
    assert_eq!(request.paste_state(root.client()), S::Closed);
}
#[test]
fn refused_address_state_and_too_many_keep_the_sign_in_waiting_and_take_another_paste() {
    for why in [c::SignInRedirectWhy::Address, c::SignInRedirectWhy::State, c::SignInRedirectWhy::TooMany] {
        let (root, _, _) = opened(c::HeldRole::Member);
        let mut request = form(&root);
        request.paste_value(secret(b"fixture"), 256);
        finish(&mut request, &root);
        answer(&mut request, &root, refusal(why));
        assert_eq!(request.paste_state(root.client()), S::Refused { why });
        assert!(finish(&mut request, &root).is_empty());
        request.paste_value(secret(b"next fixture"), 256);
        assert_eq!(request.paste_state(root.client()), S::Waiting { ready: true });
        assert_eq!(finish(&mut request, &root).len(), 1);
    }
}
#[test]
fn refused_not_waiting_follows_the_watch_end_or_reads_ended() {
    let (mut root, _, watch) = opened(c::HeldRole::Member);
    let mut request = form(&root);
    request.paste_value(secret(b"fixture"), 256);
    finish(&mut request, &root);
    answer(&mut request, &root, refusal(c::SignInRedirectWhy::NotWaiting));
    assert_eq!(request.paste_state(root.client()), S::Ended);
    end(&mut root, watch);
    request.refresh(root.client());
    assert_eq!(request.paste_state(root.client()), S::Closed);
}
#[test]
fn a_sign_in_gone_without_an_end_reads_ended() {
    let (mut root, _, watch) = opened(c::HeldRole::Member);
    let mut request = form(&root);
    deliver(&mut root, watch, document(true));
    request.refresh(root.client());
    deliver(&mut root, watch, document(false));
    request.refresh(root.client());
    assert_eq!(request.paste_state(root.client()), S::Ended);
}
#[test]
fn lost_and_unsent_ask_for_the_paste_again_and_send_nothing() {
    for outcome in [jig_client::Outcome::Lost, jig_client::Outcome::Unsent] {
        let (root, _, _) = opened(c::HeldRole::Member);
        let mut request = form(&root);
        request.paste_value(secret(b"fixture"), 256);
        finish(&mut request, &root);
        answer(&mut request, &root, outcome);
        assert_eq!(request.paste_state(root.client()), S::Again);
        assert!(finish(&mut request, &root).is_empty());
    }
}
#[test]
fn leaving_the_page_or_a_new_sign_in_drops_the_paste() {
    let (root, _, _) = opened(c::HeldRole::Member);
    for new_sign_in in [false, true] {
        let mut request = form(&root);
        request.paste_value(secret(b"fixture"), 256);
        if new_sign_in {
            request.send(
                NAME,
                c::Ask::SignIn { holder: c::AskAccountHolder::Own, provider: 17 },
                false,
                &mut 2,
                &mut out(),
            );
        } else {
            request.clear_key();
        }
        assert!(finish(&mut request, &root).is_empty());
    }
}
fn model(root: &mut crate::Domain, act: Act) -> Queue<crate::Request> {
    event(root, Event::Act { action: Action::Pages(pages::Act::ConnectModel(act)) })
}
fn flow(root: &mut crate::Domain) {
    event(
        root,
        Event::Went {
            place: crate::Place::Address(Address::ConnectModel { way: Some(pages::connect_model::model_way(WAY)) }),
        },
    );
}
#[test]
fn an_accounts_rows_paste_finishes_that_rows_sign_in() {
    let (mut root, _, watch) = opened(c::HeldRole::Member);
    let c::WatchEvent::Delivered(c::Delivery::Accounts(mut doc)) = document(false) else { unreachable!() };
    doc.accounts = skein_lib::List::with_capacity(1);
    doc.accounts
        .push(c::AccountLine {
            list: None,
            facts: skein_lib::List::with_capacity(0),
            number: 29,
            place: 0,
            uses: None,
            plan: true,
            provider: Some(17),
            provider_name: None,
            manage_usage: None,
            display: c::DocumentText::complete(c::Text::new(Box::from(b"fixture".as_slice()), 32).unwrap()),
            holder: c::AccountHolder::Party(fixtures::PARTY),
            sources: skein_lib::List::with_capacity(0),
            cut: false,
        })
        .unwrap();
    deliver(&mut root, watch, c::WatchEvent::Delivered(c::Delivery::Accounts(doc)));
    let row = Row { holder: c::AskAccountHolder::Own, account: 29 };
    event(
        &mut root,
        Event::Act {
            action: Action::Pages(pages::Act::Accounts(pages::accounts::Act::Submit {
                name: NAME,
                row,
                operation: Operation::SignIn { provider: 17 },
            })),
        },
    );
    let key = root.pages().accounts().unwrap().request.pending.as_ref().unwrap().key;
    started(&mut root, key);
    event(&mut root, Event::SignInAddress { value: secret(b"fixture") });
    let sent = sends(event(
        &mut root,
        Event::Act { action: Action::Pages(pages::Act::Accounts(pages::accounts::Act::Finish { name: [99; 16] })) },
    ))
    .pop()
    .unwrap();
    assert_eq!(
        sent.2,
        jig_client::Ask::Jig(Box::new(c::Ask::AccountChange {
            holder: c::AskAccountHolder::Own,
            change: c::AccountChange::FinishSignIn { source: 43, digest: skein_lib::sha256::digest(b"fixture") }
        }))
    );
    assert_eq!(root.pages().accounts().unwrap().request_row, Some(row));
}
#[test]
fn a_flows_paste_stays_local_sends_once_and_is_gone_on_leaving() {
    let (mut root, _, _) = opened(c::HeldRole::Member);
    flow(&mut root);
    model(&mut root, Act::SignIn { name: NAME, way: WAY });
    let key = root.pages().connect_model().unwrap().request.pending.as_ref().unwrap().key;
    started(&mut root, key);
    let state = |root: &crate::Domain| root.pages().connect_model().unwrap().request.paste_state(root.client());
    let marker = b"http://127.0.0.1:1455/auth/callback?code=fixture-private-marker";
    // Nothing usable sends nothing.
    for (bytes, expected) in [(b" \t\r\n ".as_slice(), S::Waiting { ready: false }), (&[b'x'; 4097], S::TooLong)] {
        event(&mut root, Event::SignInAddress { value: secret(bytes) });
        assert_eq!(state(&root), expected);
        assert!(sends(model(&mut root, Act::Finish { name: [91; 16] })).is_empty());
    }
    // A later paste of the right size can go, and no address holds it.
    event(&mut root, Event::SignInAddress { value: secret(marker) });
    assert_eq!(state(&root), S::Waiting { ready: true });
    let printed = crate::address::print(root.pages().address(), None).unwrap();
    assert!(!printed.windows(marker.len()).any(|part| part == marker));
    // A second press, under another name, joins the one request.
    assert_eq!(sends(model(&mut root, Act::Finish { name: [93; 16] })).len(), 1);
    assert!(sends(model(&mut root, Act::Finish { name: [94; 16] })).is_empty());
    assert_eq!(state(&root), S::Sending);
    // Leaving the flow drops it; coming back asks for a fresh paste.
    event(&mut root, Event::Went { place: crate::Place::Address(Address::Accounts) });
    assert!(root.pages().connect_model().is_none());
    flow(&mut root);
    assert_eq!(state(&root), S::Closed);
}
#[test]
fn signing_in_points_its_tab_only_once() {
    let (mut root, _, _) = opened(c::HeldRole::Member);
    flow(&mut root);
    let sent = sends(model(&mut root, Act::SignIn { name: NAME, way: WAY })).pop().unwrap();
    assert_eq!(
        sent.2,
        jig_client::Ask::Jig(Box::new(c::Ask::SignIn { holder: c::AskAccountHolder::Own, provider: 17 }))
    );
    let key = root.pages().connect_model().unwrap().request.pending.as_ref().unwrap().key;
    let mut result = Queue::uncapped();
    let told = Told::Answered { key, outcome: started_answer() };
    crate::route::told(&mut root, &fixtures::env(&fixtures::limits()), told.clone(), &mut result);
    assert_eq!(
        result.pop(),
        Some(crate::Request::Tab { tab: crate::Tab::Point { to: b"https://issuer.test/start".as_slice().into() } })
    );
    assert_eq!(
        result.pop(),
        Some(crate::Request::KeepSignIn {
            source: 43,
            address: b"https://issuer.test/start".as_slice().into(),
            refused: false
        })
    );
    assert_eq!(
        result.pop(),
        Some(crate::Request::Show {
            address: Address::ConnectModel {
                way: Some(crate::ModelWay { provider: 17, kind: crate::WayKind::SignIn, source: Some(43) })
            },
            replace: true,
        })
    );
    assert!(result.is_empty(), "the sign-in asks no departure");
    let mut repeated = Queue::uncapped();
    crate::route::told(&mut root, &fixtures::env(&fixtures::limits()), told, &mut repeated);
    assert!(repeated.is_empty(), "the same answer never points twice: {repeated:?}");
    let page = root.pages().connect_model().unwrap();
    assert_eq!(page.request.paste_state(root.client()), S::Waiting { ready: false });
    assert_eq!(root.pages().address(), &Address::ConnectModel { way: Some(pages::connect_model::model_way(WAY)) });
}
fn tabs(out: &Queue<crate::Request>) -> Vec<crate::Tab> {
    out.iter()
        .filter_map(|request| if let crate::Request::Tab { tab } = request { Some(tab.clone()) } else { None })
        .collect()
}
fn only_tabs(out: &Queue<crate::Request>) -> bool {
    u32::try_from(tabs(out).len()).is_ok_and(|tabs| tabs == out.len())
}
fn pressed() -> (crate::Domain, jig_client::Key) {
    let (mut root, _, _) = opened(c::HeldRole::Member);
    flow(&mut root);
    let out = model(&mut root, Act::SignIn { name: NAME, way: WAY });
    assert_eq!(tabs(&out), [crate::Tab::Open { opening: crate::Opening::SignIn { provider: 17 } }]);
    let key = root.pages().connect_model().unwrap().request.pending.as_ref().unwrap().key;
    (root, key)
}
fn answered_with(
    root: &mut crate::Domain,
    key: jig_client::Key,
    outcome: jig_client::Outcome,
) -> Queue<crate::Request> {
    let mut out = Queue::uncapped();
    crate::route::told(root, &fixtures::env(&fixtures::limits()), Told::Answered { key, outcome }, &mut out);
    out
}
#[test]
fn an_answer_after_leaving_closes_the_tab_and_keeps_the_page_left_for() {
    let (mut root, key) = pressed();
    event(&mut root, Event::Went { place: crate::Place::Address(Address::Accounts) });
    let out = answered_with(&mut root, key, started_answer());
    assert_eq!(tabs(&out), [crate::Tab::Close]);
    assert!(only_tabs(&out), "nothing but the tab: {out:?}");
    assert_eq!(root.pages().address(), &Address::Accounts);
}
#[test]
fn a_refused_or_lost_sign_in_answer_closes_the_tab_and_keeps_its_ending() {
    for outcome in [
        jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Refused {
            refusal: c::Refusal::NotOffered,
            at: None,
        })),
        jig_client::Outcome::Lost,
    ] {
        let (mut root, key) = pressed();
        let out = answered_with(&mut root, key, outcome.clone());
        assert_eq!(tabs(&out), [crate::Tab::Close], "{outcome:?}");
        assert!(only_tabs(&out), "nothing but the tab: {out:?}");
        let page = root.pages().connect_model().unwrap();
        assert_eq!(page.request.pending.as_ref().unwrap().outcome, Some(outcome));
        assert_eq!(page.request.sign_in_address(root.client()), None);
    }
}
#[test]
fn a_refused_tab_redraws_and_keeps_the_address_without_pointing() {
    let (mut root, key) = pressed();
    let shown = crate::shown(&root);
    event(&mut root, Event::TabRefused);
    assert!(crate::shown(&root) > shown, "the refusal redraws the page");
    assert!(root.pages().connect_model().unwrap().tab_refused());
    let out = answered_with(&mut root, key, started_answer());
    assert_eq!(tabs(&out), []);
    assert!(
        out.iter().any(|request| *request
            == crate::Request::KeepSignIn {
                source: 43,
                address: b"https://issuer.test/start".as_slice().into(),
                refused: true
            }),
        "{out:?}"
    );
    assert_eq!(
        root.pages().connect_model().unwrap().request.sign_in_address(root.client()),
        Some(b"https://issuer.test/start".as_slice())
    );
}
#[test]
fn a_welcome_model_answer_names_its_source_and_holds_once() {
    let (mut root, _, _) = opened(c::HeldRole::Member);
    let step = |source| Address::Welcome {
        step: crate::Step::Model { way: Some(crate::ModelWay { provider: 17, kind: crate::WayKind::SignIn, source }) },
    };
    event(&mut root, Event::Went { place: crate::Place::Address(step(None)) });
    let out = model(&mut root, Act::SignIn { name: NAME, way: WAY });
    assert_eq!(tabs(&out), [crate::Tab::Open { opening: crate::Opening::SignIn { provider: 17 } }]);
    let key = root.pages().connect_model().unwrap().request.pending.as_ref().unwrap().key;
    let out = answered_with(&mut root, key, started_answer());
    assert_eq!(tabs(&out), [crate::Tab::Point { to: b"https://issuer.test/start".as_slice().into() }]);
    assert!(out.iter().any(|request| *request == crate::Request::Show { address: step(Some(43)), replace: true }));
    assert!(answered_with(&mut root, key, started_answer()).is_empty(), "the same answer never points twice");
}
#[test]
fn an_answer_at_welcome_ready_points_without_an_address_move() {
    let (mut root, _, _) = opened(c::HeldRole::Member);
    event(&mut root, Event::Went { place: crate::Place::Address(Address::Welcome { step: crate::Step::Ready }) });
    model(&mut root, Act::SignIn { name: NAME, way: WAY });
    let key = root.pages().connect_model().unwrap().request.pending.as_ref().unwrap().key;
    let mut result = Queue::uncapped();
    crate::route::told(
        &mut root,
        &fixtures::env(&fixtures::limits()),
        Told::Answered { key, outcome: started_answer() },
        &mut result,
    );
    assert_eq!(
        result.pop(),
        Some(crate::Request::Tab { tab: crate::Tab::Point { to: b"https://issuer.test/start".as_slice().into() } })
    );
    assert_eq!(
        result.pop(),
        Some(crate::Request::KeepSignIn {
            source: 43,
            address: b"https://issuer.test/start".as_slice().into(),
            refused: false
        })
    );
    assert!(result.is_empty(), "an answer at Ready asks no address change");
    assert_eq!(root.pages().address(), &Address::Welcome { step: crate::Step::Ready });
}
#[test]
fn no_debug_of_the_page_or_the_event_holds_the_address() {
    let (root, _, _) = opened(c::HeldRole::Member);
    let mut request = form(&root);
    let bytes = b"fixture-private-paste-marker";
    request.paste_value(secret(bytes), 256);
    for debug in [
        format!("{request:?}"),
        format!("{:?}", request.paste),
        format!("{:?}", Event::SignInAddress { value: secret(bytes) }),
    ] {
        assert!(!debug.as_bytes().windows(bytes.len()).any(|part| part == bytes));
    }
}
#[test]
fn a_kept_finish_restores_only_the_pastes_request_without_a_name() {
    let (root, _, _) = opened(c::HeldRole::Member);
    let mut request = form(&root);
    let original = request.pending.as_ref().unwrap().key;
    let key = jig_client::Key { asker: original.asker, number: 99 };
    assert!(request.told(
        root.client(),
        &Told::Kept {
            key,
            request: jig_client::Ask::Jig(Box::new(c::Ask::AccountChange {
                holder: c::AskAccountHolder::Own,
                change: c::AccountChange::FinishSignIn { source: 43, digest: [0; 32] }
            }))
        }
    ));
    assert_eq!(request.pending.as_ref().unwrap().key, original);
    assert_eq!(request.paste.pending.as_ref().unwrap().key, key);
    assert!(request.paste.pending.as_ref().unwrap().name.is_none());
}
fn returned_to(source: u32) -> Address {
    Address::ConnectModel {
        way: Some(crate::ModelWay { provider: 17, kind: crate::WayKind::SignIn, source: Some(source) }),
    }
}
#[test]
fn a_returned_source_a_later_ending_replaced_reverts_the_address_to_the_way() {
    let (mut root, _, watch) = opened(c::HeldRole::Member);
    event(&mut root, Event::Went { place: crate::Place::Address(returned_to(43)) });
    let c::WatchEvent::Delivered(c::Delivery::Accounts(mut doc)) = document(false) else { unreachable!() };
    doc.last_end = Some(c::AccountLastEnd { source: 44, end: c::AccountEnd::Made { account: 29, declined: false } });
    let out = deliver(&mut root, watch, c::WatchEvent::Delivered(c::Delivery::Accounts(doc)));
    let mut way = returned_to(43);
    if let Address::ConnectModel { way: Some(way) } = &mut way {
        way.source = None;
    }
    assert_eq!(root.pages().address(), &way);
    assert!(
        out.iter().any(|request| *request == crate::Request::Show { address: way.clone(), replace: true }),
        "the address is replaced, not pushed: {out:?}"
    );
}
#[test]
fn a_returned_source_the_watch_still_holds_keeps_its_address() {
    let (mut root, _, watch) = opened(c::HeldRole::Member);
    event(&mut root, Event::Went { place: crate::Place::Address(returned_to(43)) });
    let out = deliver(&mut root, watch, document(true));
    assert_eq!(root.pages().address(), &returned_to(43));
    for request in &out {
        if let crate::Request::Show { address, .. } = request {
            panic!("no address is shown, yet {address:?} was: {out:?}");
        }
    }
    let shown = out.iter().any(|request| {
        let crate::Request::Show { .. } = request else { return false };
        true
    });
    assert!(!shown, "{out:?}");
}
#[test]
fn a_second_providers_sign_in_opens_and_points_its_own_tab_and_names_its_source() {
    let second = Way::SignIn { provider: 18, plan: true };
    let (mut root, me, _) = opened(c::HeldRole::Member);
    let c::WatchEvent::Delivered(c::Delivery::Me(mut offered)) =
        super::accounts::frame(c::HeldRole::Member, fixtures::PARTY)
    else {
        unreachable!()
    };
    let mut other = offered.providers.get(0).unwrap().clone();
    other.provider = 18;
    offered.providers = skein_lib::List::with_capacity(2);
    offered.providers.push(other).unwrap();
    deliver(&mut root, me, c::WatchEvent::Delivered(c::Delivery::Me(offered)));
    event(
        &mut root,
        Event::Went {
            place: crate::Place::Address(Address::ConnectModel { way: Some(pages::connect_model::model_way(second)) }),
        },
    );
    let opened = model(&mut root, Act::SignIn { name: NAME, way: second });
    assert!(
        opened.iter().any(|request| *request
            == crate::Request::Tab { tab: crate::Tab::Open { opening: crate::Opening::SignIn { provider: 18 } } }),
        "{opened:?}"
    );
    let key = root.pages().connect_model().unwrap().request.pending.as_ref().unwrap().key;
    let mut result = Queue::uncapped();
    let answer = finishing_answer(c::DocumentOutcome::AccountSignInStarted {
        source: 44,
        address: b"https://issuer.test/second".as_slice().into(),
    });
    crate::route::told(
        &mut root,
        &fixtures::env(&fixtures::limits()),
        Told::Answered { key, outcome: answer },
        &mut result,
    );
    assert_eq!(
        result.pop(),
        Some(crate::Request::Tab { tab: crate::Tab::Point { to: b"https://issuer.test/second".as_slice().into() } })
    );
    result.pop();
    assert_eq!(
        result.pop(),
        Some(crate::Request::Show {
            address: Address::ConnectModel {
                way: Some(crate::ModelWay { provider: 18, kind: crate::WayKind::SignIn, source: Some(44) })
            },
            replace: true,
        })
    );
}
