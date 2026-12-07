//! The browser's copy watch, offers and accept answers (client/pages/chat/README.md, 1).
use super::fixtures as f;
use jig_client::{Answered, Down, Family, UnlinkedRequest, Up, Watchable, contract as c};
use skein_lib::{Env, List, Queue, RequestEnvelope, Time, Token};
use skein_ui::{Act as Press, Role, State};
use temper_client_domain::{self as d, Address, Domain, pages::Act};
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record as _},
};

const LAND: &[u8] = b"Land";
const TITLE: &[u8] = b"Retry a short write";
const PROMPT: &[u8] = b"It may spend up to 40.";
const ACCEPTED: &[u8] = b"You accepted Change: T16, Retry a short write, is this chat's work.";
const REFUSED: &[u8] = b"Not accepted: a newer offer replaced it.";

fn step(root: &mut Domain, event: d::Event) -> Queue<d::Request> {
    let mut out = Queue::uncapped();
    let env = Env { now: Time::ZERO, wall: f::NOW, limits: f::domain_limits() };
    d::step(root, &env, event, &mut out);
    out
}

fn up(root: &mut Domain, up: Up) {
    step(root, d::Event::Client { event: jig_client::Event::Up { up } });
}

fn family(bytes: Box<[u8]>) -> Family {
    Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes }
}

fn chat() -> (Domain, Token) {
    let (root, watch, _) = chat_with_forges();
    (root, watch)
}

fn chat_with_forges() -> (Domain, Token, Token) {
    let (mut root, me_watch, _, _, _, forges) =
        f::root_at_with_forges(Address::NewChat, &f::domain_limits(), b"Shop", None, None, None);
    let me = f::chat::messaging_me(root.pages().me(root.client()).unwrap().clone());
    f::deliver_me(&mut root, me_watch, me);
    up(&mut root, Up::FamilyServed { family: wire::FORGE, served: true });
    let task = f::chat::TASK;
    let requested = step(&mut root, d::Event::Went { place: d::Place::Address(Address::Chat { task }) });
    let mut copy = None;
    let mut task_watch = None;
    for request in &requested {
        if let d::Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } } } =
            request
        {
            if let Watchable::Jig(c::Subject::Task { task: watched }) = subject {
                assert_eq!(*watched, task);
                task_watch = Some(*watch);
            }
            if let Watchable::Family { record, .. } = subject
                && let Some(w::Watching { watch: w::Watch::Copy(subject) }) =
                    wire::decode_watching(&record.bytes, &w::CEILINGS)
            {
                assert_eq!(subject.task, task);
                assert!(copy.replace(*watch).is_none());
            }
        }
    }
    f::chat_helpers::deliver_chat(
        &mut root,
        task_watch.expect("task watch"),
        c::Delivery::Task(Box::new(f::chat::messaging_task(true))),
    );
    (root, copy.expect("copy watch without a launchpad"), forges.expect("Forges watch"))
}

fn deliver(root: &mut Domain, watch: Token, copy: Option<&w::CopyAnswer>) {
    let bytes = match copy {
        Some(copy) => copy.encode(&w::CEILINGS).unwrap(),
        None => Box::default(),
    };
    up(root, Up::FamilyDelivered { watch, record: family(bytes), digest: [0; 32] });
}

fn copy() -> w::CopyAnswer {
    let exit = |name: &[u8], headline: &[u8], kind| w::ChatExit {
        name: name.into(),
        headline: headline.into(),
        kind,
        line: None,
        takes: List::with_capacity(0),
    };
    let offer = |number, way: Option<Box<[u8]>>, title: &[u8], prompt: Option<Box<[u8]>>| w::StandingOffer {
        number,
        way,
        title: title.into(),
        prompt,
        commit: [1; 32],
        saves_after: 0,
        documents: None,
        goals: List::with_capacity(0),
    };
    w::CopyAnswer {
        branch: b"copy".as_slice().into(),
        head: [1; 32],
        base: [0; 32],
        saved: None,
        conflicts: List::with_capacity(0),
        offer: Some(offer(1, Some(b"land".as_slice().into()), b"Ship it", None)),
        change: None,
        asks: List::with_capacity(0),
        state: w::CopyState::Pairing,
        exits: List::from_boxed(Box::new([
            exit(b"change", b"Change", w::ExitKind::Delegate),
            exit(b"land", LAND, w::ExitKind::Landing),
            exit(b"another-landing", b"Another headline", w::ExitKind::Landing),
        ])),
        offers: List::from_boxed(Box::new([offer(2, Some(b"change".as_slice().into()), TITLE, Some(PROMPT.into()))])),
        started: List::with_capacity(0),
        attended: false,
        repair_holding: None,
        sent_files: List::with_capacity(0),
        handed_files: List::with_capacity(0),
    }
}

fn accept(root: &mut Domain) -> Token {
    let mut attempt = None;
    for event in [
        d::Event::Act { action: d::Action::Pages(Act::AcceptOffer { offer: 2 }) },
        d::Event::Client { event: jig_client::Event::Stored },
    ] {
        for request in &step(root, event) {
            if let d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Send { attempt: sent, request: jig_client::Ask::Family { record, .. }, .. },
                    },
            } = request
            {
                let request = wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request;
                assert_eq!(
                    request,
                    w::Request::AcceptOffer(w::AcceptOffer {
                        project: f::PROJECT,
                        task: f::chat::TASK,
                        offer: 2,
                        budget: w::OpenBudget::AsAllowed,
                    })
                );
                assert!(attempt.replace(*sent).is_none());
            }
        }
    }
    attempt.expect("one accept request")
}

fn answer(root: &mut Domain, attempt: Token, outcome: w::Outcome) {
    up(
        root,
        Up::Answer {
            attempt,
            envelope: RequestEnvelope::Final,
            why: None,
            answer: Some(Answered::Family(family(wire::answer(&w::Answer { outcome })))),
        },
    );
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test checks named nodes within the ordered conversation tree")]
fn offers_follow_the_conversation_in_newest_first_order() {
    let (mut root, watch) = chat();
    deliver(&mut root, watch, Some(&copy()));
    let mut view = f::browser_page_view(&root);
    let tree = view.tree();
    assert_eq!(skein_ui::outline::check(tree), None);
    let region = f::find(tree, Role::Region, b"Offers").expect("Offers region");
    let nodes = tree.nodes();
    let start = nodes.iter().position(|node| node.id == region).unwrap();
    let log = nodes.iter().position(|node| node.role == Role::Log).expect("conversation log");
    let status = nodes.iter().position(|node| node.styles.as_slice().contains(&crate::look::STATUS_LINE)).unwrap();
    assert!(log < start && start < status);
    let mut text = 0;
    let mut buttons = List::with_capacity(2);
    let after_region = start.checked_add(usize::try_from(tree.find(region).unwrap().size).unwrap()).unwrap();
    let rows = ["Change · Retry a short write".as_bytes(), PROMPT, "Land · Ship it".as_bytes()];
    for node in nodes.get(start..after_region).unwrap() {
        for run in &node.text {
            assert_eq!(run.text.as_ref(), *rows.get(text).unwrap());
            text = text.checked_add(1).unwrap();
        }
        if node.role == Role::Button {
            assert_eq!(node.name.as_deref(), Some(b"Accept".as_slice()));
            buttons.push(node.id).unwrap();
        }
    }
    assert_eq!(text, 3);
    assert_eq!(buttons.len(), 2);
    for (id, offer) in buttons.iter().zip([2, 1]) {
        assert_eq!(crate::act(&mut view, *id, Press::Press), Some(d::Action::Pages(Act::AcceptOffer { offer })));
    }
}

#[test]
fn no_standing_offers_draw_no_region() {
    let (mut root, watch) = chat();
    let mut empty = copy();
    empty.offer = None;
    empty.offers = List::with_capacity(0);
    for state in [None, Some(None), Some(Some(&empty))] {
        if let Some(copy) = state {
            deliver(&mut root, watch, copy);
        }
        let view = f::browser_page_view(&root);
        assert!(f::find(view.tree(), Role::Region, b"Offers").is_none());
    }
}

#[test]
fn a_pending_accept_disables_every_button_then_the_answer_draws_below() {
    let (mut root, watch) = chat();
    deliver(&mut root, watch, Some(&copy()));
    for (outcome, role, line) in [
        (
            w::Outcome::OfferStarted(w::OfferStarted { task: 16, after: None, goals: List::with_capacity(0) }),
            Role::Status,
            ACCEPTED,
        ),
        (
            w::Outcome::LandRefused(w::LandRefused {
                task: f::chat::TASK,
                offer: 2,
                reason: w::LandRefusal::Superseded(w::SupersededOffer { newest: 3 }),
            }),
            Role::Alert,
            REFUSED,
        ),
    ] {
        let attempt = accept(&mut root);
        let mut view = f::browser_page_view(&root);
        let mut buttons = List::with_capacity(2);
        for node in view.tree().nodes() {
            if node.role == Role::Button && node.name.as_deref() == Some(b"Accept") {
                assert!(node.states.as_slice().contains(&State::Disabled));
                buttons.push(node.id).unwrap();
            }
        }
        assert_eq!(buttons.len(), 2);
        for id in &buttons {
            assert_eq!(crate::act(&mut view, *id, Press::Press), None);
        }
        assert!(f::find(view.tree(), Role::Status, ACCEPTED).is_none(), "a new accept clears the old answer");
        answer(&mut root, attempt, outcome);
        let view = f::browser_page_view(&root);
        let tree = view.tree();
        let offer_region = f::find(tree, Role::Region, b"Offers").unwrap();
        let feedback = f::find(tree, role, line).unwrap();
        let mut past_offers = false;
        for node in tree.nodes() {
            if node.id == offer_region {
                past_offers = true;
            }
            if node.id == feedback {
                assert!(past_offers, "feedback follows the list");
            }
            if node.role == Role::Button && node.name.as_deref() == Some(b"Accept") {
                assert!(!node.states.as_slice().contains(&State::Disabled));
            }
        }
    }
}

#[test]
fn the_pair_offer_rings_only_for_its_chat_when_the_guide_is_closed() {
    let (mut root, watch, forges) = chat_with_forges();
    deliver(&mut root, watch, Some(&copy()));
    let reached = w::TourReached {
        step: 2,
        revision: 2,
        focus: Some(w::TourFocus::Offer(w::TourOffer { chat: f::chat::TASK, offer: 2 })),
        since: None,
    };
    let initial = f::playground::answer(None, false);
    f::playground::refresh(&mut root, &f::domain_limits(), forges, 1, &initial);
    let mut view = f::browser_page_view(&root);
    let close = f::find(view.tree(), Role::Button, b"Close playground guide").unwrap();
    let action = crate::act(&mut view, close, Press::Press).unwrap();
    step(&mut root, d::Event::Act { action });
    f::build(&mut view, &root);
    assert_rings(&view, &[]);

    let answer = f::playground::answer(Some(reached.clone()), false);
    f::playground::refresh(&mut root, &f::domain_limits(), forges, 2, &answer);
    f::build(&mut view, &root);
    assert!(f::find(view.tree(), Role::Dialog, f::playground::PAIR_TITLE).is_none());
    assert_rings(&view, &[2]);

    let tag = f::find(view.tree(), Role::Button, "Playground · Pair on a change, 2 of 3".as_bytes()).unwrap();
    let action = crate::act(&mut view, tag, Press::Press).unwrap();
    assert_eq!(action, d::Action::Playground(d::PlaygroundAct::OpenGuide));
    step(&mut root, d::Event::Act { action });
    f::build(&mut view, &root);
    assert!(f::find(view.tree(), Role::Dialog, f::playground::PAIR_TITLE).is_some());
    assert!(f::find(view.tree(), Role::Paragraph, f::playground::OFFER_WORDS).is_some());
    assert!(f::find(view.tree(), Role::Button, "Playground · Pair on a change, 2 of 3".as_bytes()).is_some());
    assert_rings(&view, &[]);

    let got_it = f::find(view.tree(), Role::Button, b"Got it").expect("current step completion");
    let action = crate::act(&mut view, got_it, Press::Press).unwrap();
    assert_eq!(action, d::Action::Playground(d::PlaygroundAct::CloseGuide));
    step(&mut root, d::Event::Act { action });
    f::build(&mut view, &root);
    assert_rings(&view, &[2]);
    f::playground::refresh(&mut root, &f::domain_limits(), forges, 3, &answer);
    f::build(&mut view, &root);
    assert!(f::find(view.tree(), Role::Dialog, f::playground::PAIR_TITLE).is_none());
    assert_rings(&view, &[2]);

    let different_chat = w::TourReached {
        focus: Some(w::TourFocus::Offer(w::TourOffer { chat: f::chat::TASK + 1, offer: 2 })),
        ..reached
    };
    f::playground::refresh(
        &mut root,
        &f::domain_limits(),
        forges,
        4,
        &f::playground::answer(Some(different_chat), false),
    );
    f::build(&mut view, &root);
    assert_rings(&view, &[]);
}

fn assert_rings(view: &crate::View, numbers: &[u64]) {
    let mut rings = List::with_capacity(2);
    for node in view.tree().nodes() {
        if node.styles.as_slice().contains(&crate::look::PLAYGROUND_RING) {
            assert_eq!(node.role, Role::Item);
            assert!(node.styles.as_slice().contains(&crate::look::CARD));
            rings.push(node.key.unwrap().a).unwrap();
        }
    }
    assert_eq!(rings.as_slice(), numbers);
}
