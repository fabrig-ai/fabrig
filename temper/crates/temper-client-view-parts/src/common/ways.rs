//! The ways rail (temper/docs/design/client/pages/settings-workflow.md, 1,
//! and temper/docs/design/client/pages/chat/conversation.md, 3).
use crate::{
    look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_lib::bytes::{concat, copy_of};
use skein_ui::{Builder, Role, Run};
use temper_client_protocol_wire::v1 as wire;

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

/// The selected way in Settings: a scene if the words fit, an ordinary
/// stop list with its cards, and a key.
pub fn rail(b: &mut Builder, path: &wire::BranchPath, w: &Words) {
    use temper_client_view_words::rail::{DATA, KIND, data};

    let label = w.say(Word::WaysPath, &[]);
    b.open(Role::Group);
    b.style(look::WAY_RAIL);
    if let Some(data) = data(path, w) {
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
