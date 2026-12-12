//! The browser's copy watch, offers and accept answers (client/pages/chat/README.md, 1).
use super::fixtures as f;
use jig_client::{Answered, Down, Family, FullTable, Retry, TableFull, UnlinkedRequest, Up, Watchable, contract as c};
use skein_lib::{Env, List, Queue, RequestEnvelope, Time, Token, Wall};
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
const ACCEPTING: &[u8] = "Accepting offer 1…".as_bytes();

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
    accept_with(root, d::Action::Pages(Act::AcceptOffer { offer: 2 }))
}

fn accept_with(root: &mut Domain, action: d::Action) -> Token {
    let mut attempt = None;
    for event in [d::Event::Act { action }, d::Event::Client { event: jig_client::Event::Stored }] {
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
fn a_repair_accepted_on_another_device_is_status_not_an_accept_button() {
    const APPLYING: &[u8] = "Repair offer 1 accepted — applying repair".as_bytes();
    let (mut root, watch) = chat();
    let mut copy = copy();
    copy.offer = None;
    copy.change = Some(w::CopyChange { task: 16, state: b"landing".as_slice().into(), applying_repair: Some(1) });
    deliver(&mut root, watch, Some(&copy));
    let mut view = f::browser_page_view(&root);
    assert!(f::find(view.tree(), Role::Status, APPLYING).is_some());
    let accept = f::find(view.tree(), Role::Button, b"Accept").unwrap();
    assert_eq!(crate::act(&mut view, accept, Press::Press), Some(d::Action::Pages(Act::AcceptOffer { offer: 2 })));

    copy.offers = List::with_capacity(0);
    deliver(&mut root, watch, Some(&copy));
    let view = f::browser_page_view(&root);
    assert!(f::find(view.tree(), Role::Button, b"Accept").is_none());
    assert!(f::find(view.tree(), Role::Status, APPLYING).is_some());

    copy.change.as_mut().unwrap().applying_repair = None;
    deliver(&mut root, watch, Some(&copy));
    assert!(f::find(f::browser_page_view(&root).tree(), Role::Status, APPLYING).is_none());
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
        assert!(f::find(view.tree(), Role::Status, ACCEPTING).is_some());
        assert!(f::find(view.tree(), Role::Status, ACCEPTED).is_none(), "a new accept clears the old answer");
        answer(&mut root, attempt, outcome);
        let view = f::browser_page_view(&root);
        let tree = view.tree();
        assert!(f::find(tree, Role::Status, ACCEPTING).is_none());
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
fn the_busy_accept_status_ticks_below_the_offers() {
    const CHOICES: u32 = 2;
    const SECOND: u64 = 1_000_000_000;
    const BUSY: &[u8] = "Accepting offer 1… the server is busy, trying again".as_bytes();
    const TIMED: &[u8] = "Accepting offer 1… the server is busy, trying again · 12 s".as_bytes();
    let (mut root, watch) = chat();
    deliver(&mut root, watch, Some(&copy()));
    let attempt = accept(&mut root);
    up(
        &mut root,
        Up::Answer {
            attempt,
            envelope: RequestEnvelope::Again,
            why: Some(Retry::TableFull(TableFull { table: FullTable::SignInExchanges, figure: 2 })),
            answer: None,
        },
    );
    let mut view = f::view_of(f::browser_words());
    for (elapsed, line, next) in [(0, BUSY, 1), (12, TIMED, 13)] {
        let wall = Wall::from_nanos(f::NOW.as_nanos() + elapsed * SECOND);
        crate::build(&mut view, &root, wall, &mut Queue::uncapped());
        assert_eq!(view.next_change(), Some(Wall::from_nanos(f::NOW.as_nanos() + next * SECOND)));
        let tree = view.tree();
        let region = f::find(tree, Role::Region, b"Offers").unwrap();
        let status = f::find(tree, Role::Status, line).unwrap();
        let mut buttons = 0_u32;
        let mut past_offers = false;
        for node in tree.nodes() {
            if node.id == region {
                past_offers = true;
            }
            if node.role == Role::Button && node.name.as_deref() == Some(b"Accept") {
                assert!(node.states.as_slice().contains(&State::Disabled));
                buttons += 1;
            }
            if node.id == status {
                assert!(past_offers && buttons == CHOICES, "the status follows both choices");
            }
        }
    }
}

#[test]
fn already_accepted_offers_show_their_changes_state_as_alerts() {
    const CHANGE: u64 = 812;
    let (mut root, watch) = chat();
    deliver(&mut root, watch, Some(&copy()));
    for (reason, line) in [
        (
            w::LandRefusal::Landing(w::OfferWork { task: CHANGE }),
            b"Already accepted: change T812 is landing.".as_slice(),
        ),
        (w::LandRefusal::Landed, b"Not accepted: it has landed."),
        (w::LandRefusal::NotLanded, b"Not accepted: its change ended without landing."),
    ] {
        let attempt = accept(&mut root);
        answer(&mut root, attempt, w::Outcome::LandRefused(w::LandRefused { task: f::chat::TASK, offer: 2, reason }));
        assert!(f::find(f::browser_page_view(&root).tree(), Role::Alert, line).is_some(), "{line:?}");
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the assertion locates the refusal within the panel")]
fn a_tour_accept_uses_only_the_bound_standing_offer_and_keeps_its_refusal() {
    let (mut root, watch, forges) = chat_with_forges();
    deliver(&mut root, watch, Some(&copy()));
    let reached = w::TourReached {
        step: 2,
        revision: 2,
        focus: Some(w::TourFocus::Offer(w::TourOffer { chat: f::chat::TASK, offer: 2 })),
        since: None,
    };
    let mut facts = f::playground::answer(Some(reached), false);
    // The reached identity alone does not grant the act.
    f::playground::refresh(&mut root, &f::domain_limits(), forges, 1, &facts);
    let mut view = f::browser_page_view(&root);
    let close = f::find(view.tree(), Role::Button, b"Close playground guide").unwrap();
    let action = crate::act(&mut view, close, Press::Press).unwrap();
    step(&mut root, d::Event::Act { action });
    f::build(&mut view, &root);
    let panel_act = f::find(view.tree(), Role::Button, b"Accept the offer").unwrap();
    assert_eq!(crate::act(&mut view, panel_act, Press::Press), None);

    facts.tours.get_mut(0).unwrap().chat = Some(f::chat::TASK);
    f::playground::refresh(&mut root, &f::domain_limits(), forges, 2, &facts);
    f::build(&mut view, &root);
    assert!(f::find(view.tree(), Role::Dialog, b"This is the playground").is_none());
    let panel_act = f::find(view.tree(), Role::Button, b"Accept the offer").unwrap();
    let action = crate::act(&mut view, panel_act, Press::Press).unwrap();
    let attempt = accept_with(&mut root, action);
    f::build(&mut view, &root);
    let pending = f::find(view.tree(), Role::Button, b"Accept the offer").unwrap();
    assert!(view.tree().disabled(pending));
    assert_eq!(crate::act(&mut view, pending, Press::Press), None);
    let reason = b"The copy has no room for this offer.";
    answer(
        &mut root,
        attempt,
        w::Outcome::LandRefused(w::LandRefused {
            task: f::chat::TASK,
            offer: 2,
            reason: w::LandRefusal::Words(w::OfferRefusalWords { words: reason.as_slice().into() }),
        }),
    );
    f::build(&mut view, &root);
    assert!(
        super::how::styled(view.tree(), crate::look::PLAYGROUND_PANEL)
            .iter()
            .any(|node| { node.role == Role::Status && node.name.as_deref() == Some(reason) })
    );
}
