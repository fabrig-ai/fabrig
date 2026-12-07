//! A project's decisions (temper/docs/design/client/forge/records.md).
use super::{Limits, wire_limits};
use alloc::boxed::Box;
use jig_client::{Ask, Family, Watchable, contract as c};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};

#[must_use]
pub fn watch(project: u32, limits: &Limits) -> Option<Watchable> {
    let bounds = wire_limits(limits)?;
    let subject = w::DecidedSubject { project };
    let watching = w::Watching { watch: w::Watch::Decided(subject) };
    Some(Watchable::Family {
        scope: c::Scope::Project(project),
        window: c::Window { rows: 0, after: None },
        record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: watching.encode(&bounds).ok()? },
    })
}

#[must_use]
pub fn document(record: &Family, limits: Limits) -> Option<w::Decisions> {
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return None;
    }
    wire::decode_decisions(&record.bytes, &wire_limits(&limits)?)
}

#[must_use]
pub fn overturn(project: u32, number: u32, limits: &Limits) -> Option<Ask> {
    let bounds = wire_limits(limits)?;
    let overturn = w::Overturn { project, number };
    let record = w::Requesting { request: w::Request::Overturn(overturn) };
    Some(Ask::Family {
        scope: c::Scope::Project(project),
        record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: record.encode(&bounds).ok()? },
    })
}

/// A live chat tells its work in its own words; otherwise tell the asker directly.
#[must_use]
pub fn overturn_target(row: &w::Decision) -> u64 {
    match &row.answered {
        Some(answered) if !chat_live(row) => answered.asker,
        Some(_) | None => row.task,
    }
}

fn chat_live(row: &w::Decision) -> bool {
    if let Some(facts) = &row.facts { facts.ended.is_none() } else { false }
}

#[must_use]
pub fn overturn_words(row: &w::Decision) -> Box<[u8]> {
    // The smallest deployed composer admits 512 bytes (client/view.md, 4).
    // Keep the choice and instruction whole, cutting the question at a character boundary.
    let lead = b"I overturn your decision. ";
    let between = b" You took ";
    let instruction;
    let end: &[u8] = match (&row.answered, row.goal) {
        (Some(answered), _) if chat_live(row) => {
            instruction = skein_lib::bytes::concat(&[
                b". Tell task ",
                skein_lib::Decimal::of(answered.asker).as_bytes(),
                b", which asked it as question ",
                skein_lib::Decimal::of(answered.question).as_bytes(),
                b", in your own words.",
            ]);
            &instruction
        }
        (None, Some(goal)) => {
            instruction = skein_lib::bytes::concat(&[
                b". Cancel task ",
                skein_lib::Decimal::of(goal).as_bytes(),
                b" if it is still live; its findings come back to you, and their next repair asks me.",
            ]);
            &instruction
        }
        (Some(_), _) | (None, None) => b". Ask me again with message, as a question, and wait for my answer.",
    };
    let fixed = lead
        .len()
        .checked_add(between.len())
        .expect("fixed words fit")
        .checked_add(row.took.len())
        .expect("bounded choice fits")
        .checked_add(end.len())
        .expect("instruction fits");
    let question = skein_lib::bytes::utf8_prefix(&row.question, 512_usize.saturating_sub(fixed));
    skein_lib::bytes::concat(&[lead, question, between, &row.took, end])
}

#[must_use]
pub fn overturned(outcome: &jig_client::Outcome, limits: Limits) -> bool {
    let record = match outcome {
        jig_client::Outcome::Answered(jig_client::Answered::Family(record)) => record,
        jig_client::Outcome::Answered(jig_client::Answered::Jig(_))
        | jig_client::Outcome::Unknown
        | jig_client::Outcome::NotKept
        | jig_client::Outcome::Limit
        | jig_client::Outcome::Unconfirmed
        | jig_client::Outcome::Held
        | jig_client::Outcome::Unsent
        | jig_client::Outcome::Full { .. }
        | jig_client::Outcome::Lost => return false,
    };
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return false;
    }
    let Some(bounds) = wire_limits(&limits) else { return false };
    let mut reader = skein_lib::Reader::new(&record.bytes);
    let Ok(answer) = w::Answer::decode(&bounds, &mut reader) else { return false };
    reader.is_empty() && answer.outcome == w::Outcome::Overturned
}

#[cfg(test)]
mod tests {
    use super::*;
    use skein_lib::List;

    #[test]
    fn chat_overturn_targets_the_live_chat_or_the_asker() {
        let reach = w::Reach {
            kind: w::ReachKind::Implementation,
            class: w::ReachClass::Decide,
            reason: w::ReachReason::Kind,
            under: 0,
            sets: 0,
            matched: 0,
            dial: w::ReachDial::AsSet,
            words: Box::default(),
        };
        let answered = w::Answered { asker: 34, question: 89, head: Some(Box::from([b'a'; 64])) };
        let ordinary = w::Decision {
            number: 1,
            task: 17,
            goal: None,
            goal_title: None,
            at: 0,
            question: b"Which?".as_slice().into(),
            took: b"Small".as_slice().into(),
            why: b"It fits".as_slice().into(),
            overturned: false,
            reach: reach.clone(),
            facts: None,
            answered: None,
        };
        let linked = w::Decision { number: 2, answered: Some(answered.clone()), ..ordinary.clone() };
        let asked = w::Asked { number: 3, task: 17, at: 0, reach, answered: Some(answered) };
        let decisions = w::Decisions {
            project: 1,
            rows: List::from_boxed(Box::new([ordinary, linked])),
            asked: List::from_boxed(Box::new([asked])),
            cut: false,
        };
        let family = Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: wire::decisions(&decisions) };
        let kept = document(&family, crate::tests::fixtures::limits().forge).expect("decided document");
        assert_eq!(kept, decisions);
        assert_eq!(overturn_target(&kept.rows.as_slice()[0]), 17);
        let mut linked = kept.rows.as_slice()[1].clone();
        let fallback = b"I overturn your decision. Which? You took Small. Ask me again with message, as a question, and wait for my answer.";
        assert_eq!(overturn_target(&linked), 34);
        assert_eq!(overturn_words(&linked).as_ref(), fallback);
        linked.facts = Some(w::DecidedTask { title: b"Chat".as_slice().into(), milestone: None, ended: None });
        assert_eq!(overturn_target(&linked), 17);
        assert_eq!(overturn_words(&linked).as_ref(), b"I overturn your decision. Which? You took Small. Tell task 34, which asked it as question 89, in your own words.");
        linked.facts.as_mut().unwrap().ended = Some(w::DecidedEnd { at: 1, done: true });
        assert_eq!(overturn_target(&linked), 34);
        assert_eq!(overturn_words(&linked).as_ref(), fallback);
    }
}
