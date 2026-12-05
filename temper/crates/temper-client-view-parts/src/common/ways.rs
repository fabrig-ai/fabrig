//! A project's path, drawn on Ask temper's page and How work runs
//! (temper/docs/design/client/pages/README.md and temper/docs/design/client/pages/settings.md, 2 and temper/docs/design/client/pages/chat/conversation.md, 3).
use crate::{
    bindings::Bindings,
    look, paths,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_lib::{
    List,
    bytes::{concat, copy_of},
};
use skein_ui::{Builder, Role, Run, phrases::Hole};
use temper_client_domain::{Address, pages::Act};
use temper_client_protocol_wire::v1 as wire;

/// The project’s own way line (temper/docs/design/client/pages/ask-temper.md, 1).
pub fn head(b: &mut Builder, project_name: &[u8], w: &Words) {
    let line = w.say(Word::WayOwn, &[Hole::Name(copy_of(project_name))]);
    b.open(Role::Slot);
    b.style(look::WAY_HEAD);
    b.open(Role::Paragraph);
    b.style(look::WAY_LINE);
    b.text(Run::Plain, &line);
    b.close();
    b.close();
}

/// The path and its stop acts, with the open stop marked.
pub fn drawing(
    b: &mut Builder,
    path: &wire::BranchPath,
    open: Option<u32>,
    w: &Words,
    bindings: &mut Bindings,
    project: u32,
) {
    let mut stops = List::with_capacity(paths::STOPS);
    let mut acts = List::with_capacity(paths::STOPS);
    for (index, stop) in path.stops.iter().enumerate() {
        let index = u32::try_from(index).expect("wire bounds stops");
        let (mark, act) = match &stop.actor {
            wire::Actor::Person => (paths::Mark::Person, Some(bindings.insert(Act::WayStop { project, stop: index }))),
            wire::Actor::Agent => (paths::Mark::Agent, Some(bindings.insert(Act::WayStop { project, stop: index }))),
            wire::Actor::Code => (paths::Mark::Code, Some(bindings.insert(Act::WayStop { project, stop: index }))),
            wire::Actor::Bar => (paths::Mark::Bar, None),
        };
        stops
            .push(paths::Stop { mark, words: &stop.words, needed: stop.needed, over: &stop.over })
            .expect("wire bounds stops");
        acts.push(act).expect("one act per stop");
    }
    let pressed =
        paths::Pressed { drawing: bindings.insert(Act::WayStop { project, stop: 0 }), stops: acts.as_slice(), open };
    paths::path(b, &w.say(Word::WaysPath, &[]), stops.as_slice(), Some(&pressed)).expect("wire bounds path");
}

/// Who acts and the dotted line's authority boundary.
pub fn legend(b: &mut Builder, w: &Words) {
    b.open(Role::Paragraph);
    b.name(&w.say(Word::WaysLegend, &[]));
    b.style(look::WAYS_LEGEND);
    for (word, style) in [
        (Word::WaysAgent, look::WAYS_KIND_AGENT),
        (Word::WaysMaybe, look::WAYS_KIND_MAYBE),
        (Word::WaysPerson, look::WAYS_KIND_PERSON),
        (Word::WaysCode, look::WAYS_KIND_CODE),
        (Word::WaysLine, look::WAYS_KIND_LINE),
    ] {
        b.open(Role::Text);
        b.style(style);
        b.text(Run::Plain, &w.say(word, &[]));
        b.close();
    }
    b.close();
}

/// The open stop's card: heading, `who`, "Open NAME ›" where the stop opens a
/// charter, a gate or a rule, and its facts.
pub fn card(b: &mut Builder, stop: &wire::Stop, w: &Words, bindings: &mut Bindings, project: u32) {
    let heading = stop_heading(stop);
    let card = &stop.card;
    b.open(Role::Region);
    b.name(&heading);
    b.style(look::WAYS_ZOOM);
    b.open(Role::Slot);
    b.style(look::WAYS_ZOOM_HEAD);
    text(b, Role::Heading { level: 3 }, &heading, None);
    b.text(Run::Plain, &card.who);
    let address = match &stop.opens {
        wire::Opens::Charter(c) => Some(Address::Role { project, charter: c.charter }),
        wire::Opens::Gate(g) => Some(Address::Role { project, charter: g.charter }),
        wire::Opens::Rule(r) => Some(Address::Rule { project, kind: r.kind, number: r.number }),
        wire::Opens::Nothing | wire::Opens::Tier(_) | wire::Opens::Queue | wire::Opens::Turn => None,
    };
    if let Some(address) = address {
        let label = w.say(Word::WaysOpen, &[Hole::Name(copy_of(&card.name))]);
        crate::bindings::link(b, &label, bindings.insert(Act::Go { address }));
        b.text(Run::Plain, &label);
        b.close();
    }
    b.close();
    facts(b, card, None);
    b.close();
}

fn stop_heading(stop: &wire::Stop) -> Box<[u8]> {
    let mut heading = copy_of(&stop.words);
    if let Some(first) = heading.first_mut() {
        first.make_ascii_uppercase();
    }
    heading
}

fn facts(b: &mut Builder, card: &wire::Card, style: Option<skein_ui::Style>) {
    b.open(Role::Group);
    if let Some(style) = style {
        b.style(style);
    }
    for fact in &card.facts {
        b.open(Role::Slot);
        text(b, Role::Term, &fact.label, None);
        text(b, Role::Description, &fact.value, None);
        b.close();
    }
    b.close();
}

fn text(b: &mut Builder, role: Role, words: &[u8], style: Option<skein_ui::Style>) {
    b.open(role);
    if let Some(style) = style {
        b.style(style);
    }
    b.name(words);
    b.text(Run::Plain, words);
    b.close();
}

/// The selected way in Settings: one scene, an ordinary stop list with its
/// cards, and a key. Other paths only reserve a shared axis-label position.
pub fn rail(b: &mut Builder, path: &wire::BranchPath, all_paths: &[&wire::BranchPath], w: &Words) {
    use temper_client_view_words::rail::{DATA, KIND, data};

    let label = w.say(Word::WaysPath, &[]);
    b.open(Role::Group);
    b.style(look::WAY_RAIL);
    if let Some(data) = data(path, all_paths, w) {
        b.drawing(KIND, &label, &data, DATA);
    } else {
        b.open(Role::Figure);
        b.name(&label);
    }
    b.style(look::WAY_RAIL_FIGURE);
    rail_stops(b, path, &label, w);
    b.close();
    rail_key(b, path, w);
    b.close();
}

fn rail_stops(b: &mut Builder, path: &wire::BranchPath, label: &[u8], w: &Words) {
    b.open(Role::List);
    b.name(label);
    b.style(look::WAY_RAIL_STOPS);
    for stop in &path.stops {
        b.open(Role::Item);
        if stop.actor == wire::Actor::Bar {
            b.text(Run::Plain, &stop.words);
        } else {
            let needed = w.say(Word::WaysMaybe, &[]);
            let when: &[u8] = if stop.needed { &needed } else { b"" };
            let summary = match (stop.over.is_empty(), when.is_empty()) {
                (true, true) => copy_of(&stop.words),
                (true, false) => concat(&[&stop.words, b" (", when, b")"]),
                (false, true) => concat(&[&stop.words, b" (", &stop.over, b")"]),
                (false, false) => concat(&[&stop.words, b" (", &stop.over, b", ", when, b")"]),
            };
            b.open(Role::Disclosure);
            b.name(&summary);
            b.style(look::WAY_RAIL_DISCLOSURE);
            rail_card(b, stop);
            b.close();
        }
        b.close();
    }
    b.close();
}

fn rail_card(b: &mut Builder, stop: &wire::Stop) {
    let heading = stop_heading(stop);
    b.open(Role::Group);
    b.style(look::WAY_RAIL_CARD);
    text(b, Role::Heading { level: 3 }, &heading, None);
    text(b, Role::Paragraph, &stop.card.who, Some(look::WAY_RAIL_WHO));
    if let Some(line) = &stop.card.line {
        text(b, Role::Paragraph, line, Some(look::WAY_RAIL_LINE));
    }
    if !stop.card.facts.is_empty() {
        facts(b, &stop.card, Some(look::WAY_RAIL_FACTS));
    }
    b.close();
}

fn rail_key(b: &mut Builder, path: &wire::BranchPath, w: &Words) {
    b.open(Role::Paragraph);
    b.style(look::WAY_RAIL_KEY);
    let mut has_stop = false;
    for (actor, word, style) in [
        (wire::Actor::Agent, Word::WayRailModel, look::WAY_RAIL_KEY_MODEL),
        (wire::Actor::Person, Word::WayRailPerson, look::WAY_RAIL_KEY_PERSON),
        (wire::Actor::Code, Word::WayRailCode, look::WAY_RAIL_KEY_CODE),
    ] {
        if rail_has(path, &actor) {
            has_stop = true;
            text(b, Role::Text, &w.say(word, &[]), Some(style));
        }
    }
    if has_stop {
        text(b, Role::Text, &w.say(Word::WayRailHint, &[]), Some(look::WAY_RAIL_HINT));
    }
    b.close();
}

fn rail_has(path: &wire::BranchPath, actor: &wire::Actor) -> bool {
    for stop in &path.stops {
        if &stop.actor == actor {
            return true;
        }
    }
    false
}
