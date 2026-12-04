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

/// Send the overturn to the work that asked, rather than the chat that answered.
#[must_use]
pub fn overturn_target(row: &w::Decision) -> u64 {
    match &row.answered {
        Some(answered) => answered.asker,
        None => row.task,
    }
}

#[must_use]
pub fn overturn_words(question: &[u8], took: &[u8], goal: Option<u64>) -> Box<[u8]> {
    // The smallest deployed composer admits 512 bytes (client/view.md, 4).
    // Keep the choice and instruction whole, cutting the question at a character boundary.
    let lead = b"I overturn your decision. ";
    let between = b" You took ";
    let goal_end;
    let end: &[u8] = match goal {
        Some(goal) => {
            let number = skein_lib::Decimal::of(goal);
            goal_end = skein_lib::bytes::concat(&[
                b". Cancel task ",
                number.as_bytes(),
                b" if it is still live; its findings come back to you, and their next repair asks me.",
            ]);
            &goal_end
        }
        None => b". Ask me again with message, as a question, and wait for my answer.",
    };
    let fixed = lead
        .len()
        .checked_add(between.len())
        .expect("fixed words fit")
        .checked_add(took.len())
        .expect("bounded choice fits")
        .checked_add(end.len())
        .expect("instruction fits");
    let question = skein_lib::bytes::utf8_prefix(question, 512_usize.saturating_sub(fixed));
    skein_lib::bytes::concat(&[lead, question, between, took, end])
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
    fn the_decided_document_keeps_the_chats_work_as_the_overturn_target() {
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
        let suggestion = w::Suggestion {
            options: List::from_boxed(Box::new([b"Small".as_slice().into(), b"Large".as_slice().into()])),
            took: 0,
            why: b"It fits".as_slice().into(),
        };
        let asked =
            w::Asked { number: 3, task: 17, at: 0, reach, answered: Some(answered), suggestion: Some(suggestion) };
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
        assert_eq!(overturn_target(&kept.rows.as_slice()[1]), 34);
    }
}
