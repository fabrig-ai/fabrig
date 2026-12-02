//! Home's cold-open budget (temper/docs/design/client/pages/home.md, 1.1).
use super::*;
use jig_client::{Event as ClientEvent, Message, Request as WireRequest, Streamed};
use temper_client_protocol_wire::{self as wire, v1 as f};
use temper_client_view_kit::engine::owned;

pub(super) fn address() -> Address {
    Address::Home { project: PROJECT }
}

pub(super) fn project(bounded: bool) -> Project {
    let mut project = Project::new(bounded);
    let window = fixture::limits().client.domain.rows;
    let rows = if bounded { window } else { 4 };
    project.needs = (1..=u64::from(rows)).map(|n| (n, 100)).collect();
    project.extra_needs = if bounded { 3 } else { 0 };
    project.decisions = if bounded { 7 } else { 2 };
    project
}

fn delivery(event: &ClientEvent) -> Option<w::Delivery> {
    let ClientEvent::Streamed { message: Streamed::Record(bytes) } = event else { return None };
    let w::StreamEvent::Delivery(delivery) = w::StreamEvent::decode(&w::CEILINGS, &mut Reader::new(bytes)).unwrap()
    else {
        return None;
    };
    Some(delivery)
}

fn looked(sent: &[WireRequest]) -> (Vec<ClientEvent>, Vec<[u8; 16]>) {
    let mut answers = Vec::new();
    let mut kept = Vec::new();
    for request in sent {
        let WireRequest::Exchange { exchange, message: Message::Request(bytes), .. } = request else { continue };
        let request = w::Keyed::decode(&w::CEILINGS, &mut Reader::new(bytes)).unwrap();
        match request.owner {
            w::Owner::Jig => kept.push(request.key),
            w::Owner::Family(family) => {
                assert_eq!(family.number, wire::FORGE);
                let envelope = w::FamilyRequest::decode(&w::CEILINGS, &mut Reader::new(&request.request)).unwrap();
                let asking = wire::decode_requesting(&envelope.record, &f::CEILINGS).unwrap();
                assert_eq!(asking.request, f::Request::Looked(f::Looked { project: PROJECT, act: f::LookAct::Look }));
                let answer = owned(wire::answer(&f::Answer { outcome: f::Outcome::Looked }), Some(wire::FORGE));
                let message = w::KeyedAnswer::FinalAnswer(answer).encode(&w::CEILINGS).unwrap();
                answers.push(ClientEvent::Reply { exchange: *exchange, message });
            }
        }
    }
    (answers, kept)
}

pub(super) fn cold(project: &Project, kept: List<jig_client::Record>, look_first: bool) -> (Budget, Page) {
    let reload = !kept.is_empty();
    let mut page = Page::open(address(), kept, project.me());
    let sent = page.take();
    assert_eq!(page_requests(&sent), 1);
    let [WireRequest::OpenStream { .. }] = sent.as_slice() else { panic!("only the stream before hello: {sent:?}") };
    page.wave(&sent, project);
    let sent = page.take();
    let count = page_requests(&sent);
    assert_eq!(count, 1, "one batch after the hello: {sent:?}");
    let events = page.engine.wave(&sent, |subject, watch| project.answer(subject, watch));
    let status = owned(wire::project_status(&fixture::status()), Some(wire::FORGE));
    let (held, rest): (Vec<_>, _) =
        events.into_iter().partition(|event| delivery(event).is_some_and(|delivery| delivery.document == status));
    assert_eq!(held.len(), 1, "the first batch holds status");
    page.receive(rest);
    let mut sent = page.take();
    let (look, late_kept) = looked(&sent);
    assert!(late_kept.is_empty(), "kept requests go beside the initial page batch");
    let resent = page.engine.keyed.iter().map(|request| request.key).collect::<Vec<_>>();
    assert_eq!(resent, if reload { vec![[11; 16], [12; 16]] } else { vec![] });
    assert_eq!(page.engine.replaces, [if reload { Some([7; 16]) } else { None }]);
    assert_eq!(
        look.len(),
        usize::from(!project.beginning),
        "one look when To begin is gone; facts: {:?}; outgoing: {sent:?}",
        domain::pages::home::facts(&page.root, PROJECT, NOW)
    );
    let after_status = if look_first {
        page.receive(look);
        Vec::new()
    } else {
        look
    };
    page.draw();
    assert!(!has(&kit::main_text(page.view.tree()), "Landing: "), "foot awaits status");
    page.receive(held);
    page.draw();
    if !project.beginning {
        intro(&kit::main_text(page.view.tree()), project);
    }
    if !after_status.is_empty() {
        page.receive(after_status);
        page.draw();
        intro(&kit::main_text(page.view.tree()), project);
    }
    assert!(page.take().is_empty(), "neither status nor its look answer starts a read");
    // The look is keyed, not a page exchange. The only possible remaining page
    // exchange reads the two cards that the first delivery left off its rows.
    sent.retain(|request| {
        if let WireRequest::Exchange { message: Message::Request(_), .. } = request {
            return false;
        }
        true
    });
    let followups = page_requests(&sent);
    let cost = Budget {
        waves: if followups == 0 { 2 } else { 3 },
        requests: count.checked_add(followups).and_then(|n| n.checked_add(1)).expect("request count fits"),
    };
    if project.left_off.is_empty() {
        assert_eq!(cost, BUDGET, "Home opens in two waves; follow-up requests: {sent:?}");
    } else {
        card_batch(&sent, &project.left_off);
        page.wave(&sent, project);
        page.draw();
    }
    assert!(page.take().is_empty(), "nothing more after Home's budget");
    assert_lists(&page.engine.batches[0]);
    drawn(page.view.tree(), project);
    (cost, page)
}

fn assert_lists(batch: &w::Batch) {
    assert_eq!(
        page_members(batch),
        ["watch 8", "read 8", "needs", "watch 9", "read 9", "watch 7", "read 7", "changes"]
    );
}

fn card_batch(sent: &[WireRequest], expected: &[u64]) {
    let [WireRequest::Exchange { message: Message::Batch(bytes), .. }] = sent else {
        panic!("left-off cards go in one batch: {sent:?}");
    };
    let batch = w::Batch::decode(&w::CEILINGS, &mut Reader::new(bytes)).unwrap();
    let cards = batch
        .members
        .as_slice()
        .iter()
        .map(|member| {
            let w::Member::Read(read) = member else { panic!("only card reads: {member:?}") };
            assert_eq!(read.owner, w::Owner::Jig);
            let w::Read::Question(read) = w::Read::decode(&w::CEILINGS, &mut Reader::new(&read.record)).unwrap() else {
                panic!("only left-off question cards");
            };
            read.message
        })
        .collect::<Vec<_>>();
    assert_eq!(cards, expected);
}

fn has(text: &[u8], needle: &str) -> bool {
    skein_lib::bytes::find(text, needle.as_bytes()).is_some()
}

fn intro(main: &[u8], project: &Project) {
    contains(main, "The fixtures landed.");
    contains(main, "The shop is ready.");
    if project.away {
        contains(main, "While you were away");
        contains(main, "5 pieces of work landed.");
    } else {
        contains(main, "you last looked");
    }
    contains(main, "Landing: ");
    contains(main, "3 queued");
}

fn drawn(tree: &skein_ui::Tree, project: &Project) {
    let main = kit::main_text(tree);
    if project.beginning {
        contains(&main, "To begin");
        contains(&main, "Tell temper how you work");
        contains(&main, "In your own words:");
        assert!(!has(&main, "Landing: "));
        assert!(!has(&main, "Decided for you"));
        assert!(!has(&main, "Need question 1?"));
        return;
    }
    let cards: Vec<_> = tree
        .nodes()
        .iter()
        .enumerate()
        .filter(|(_, node)| node.styles.as_slice().contains(&temper_client_view::look::NEED_CARD))
        .collect();
    assert_eq!(cards.len(), usize::from(!project.needs.is_empty()));
    if let Some(((index, _), (number, _))) = cards.first().zip(project.needs.first()) {
        let card = kit::node_text(tree, *index);
        contains(&card, format!("Need question {number}?"));
        contains(&card, format!("Need origin {number} › Need source {number}"));
    }
    let lines = tree
        .nodes()
        .iter()
        .enumerate()
        .filter(|(_, node)| node.styles.as_slice().contains(&temper_client_view::look::HOME_LINE));
    assert_eq!(lines.clone().count(), project.needs.len().saturating_sub(1).min(5));
    for ((index, _), (number, _)) in lines.zip(project.needs.iter().skip(1)) {
        contains(&kit::node_text(tree, index), format!("Need question {number}?"));
    }
    let total = project.need_total();
    if total > 0 {
        let name = if project.away { "Still needs you" } else { "Needs you" };
        contains(&main, format!("{name} · {total}"));
        if total > 6 {
            let (index, _) = tree
                .nodes()
                .iter()
                .enumerate()
                .find(|(_, node)| node.styles.as_slice().contains(&temper_client_view::look::HOME_MORE))
                .expect("More line below the cards");
            contains(&kit::node_text(tree, index), " more");
        }
    }
    intro(&main, project);
    if total == 0 {
        contains(&main, "Nothing needs you.");
    }
    if project.decisions > 0 {
        contains(&main, "Decided for you");
        let lines = tree
            .nodes()
            .iter()
            .enumerate()
            .filter(|(_, node)| node.styles.as_slice().contains(&temper_client_view::look::HOME_DECIDED_LINE));
        assert_eq!(lines.clone().count(), usize::try_from(project.decisions.min(3)).unwrap());
        for ((index, _), number) in lines.zip(project.decisions.saturating_sub(3).saturating_add(1)..=project.decisions)
        {
            let line = kit::node_text(tree, index);
            contains(&line, "Keep it · Decision milestone");
            contains(&line, format!("Decision question {number}?"));
            contains(&line, "Its work landed");
        }
    }
    if project.goals.is_empty() && project.milestones.is_empty() {
        contains(&main, "Draft chat 0");
        contains(&main, "A chat suits one change.");
    } else {
        contains(&main, "Where things stand");
        contains(&main, "Live goal 0");
        if project.goals.len() < 16 {
            contains(&main, "Live milestone 0");
        } else {
            contains(&main, "more in Work");
        }
        assert!(!has(&main, "Headline live 0"), "headlines stay on Work");
    }
}

fn both(case: impl Fn(bool) -> Budget) {
    let small = case(false);
    let bounded = case(true);
    assert_eq!(small, bounded);
    assert_eq!(bounded, BUDGET);
}

fn both_look_orders(case: impl Fn(bool, bool) -> Budget) {
    for look_first in [true, false] {
        both(|bounded| case(bounded, look_first));
    }
}

#[test]
fn home_opens_whole_with_the_look_on_either_side_of_status() {
    both_look_orders(|bounded, look_first| cold(&project(bounded), List::with_capacity(0), look_first).0);
}

#[test]
fn home_opens_whole_with_to_begin_showing() {
    both(|bounded| {
        let mut project = project(bounded);
        project.beginning = true;
        cold(&project, List::with_capacity(0), false).0
    });
}

#[test]
fn home_opens_whole_on_a_project_with_chats_and_no_needs() {
    both_look_orders(|bounded, look_first| {
        let mut project = project(bounded);
        project.needs.clear();
        project.extra_needs = 0;
        project.goals.clear();
        project.ended.clear();
        project.milestones.clear();
        project.ended_milestones.clear();
        cold(&project, List::with_capacity(0), look_first).0
    });
}

#[test]
fn home_opens_whole_with_an_away_spell() {
    both_look_orders(|bounded, look_first| {
        let mut project = project(bounded);
        project.away = true;
        cold(&project, List::with_capacity(0), look_first).0
    });
}

#[test]
fn home_reloads_without_waiting_for_kept_routes() {
    both_look_orders(|bounded, look_first| cold(&project(bounded), kept(), look_first).0);
}

#[test]
fn home_reads_two_left_off_cards_in_one_extra_exchange() {
    for bounded in [false, true] {
        let mut project = project(bounded);
        project.left_off = vec![1, 2];
        assert_eq!(cold(&project, List::with_capacity(0), false).0, Budget { waves: 3, requests: 3 });
    }
}
