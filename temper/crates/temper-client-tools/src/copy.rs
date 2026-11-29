//! The joined copy section of `task show` (temper/docs/design/domain/copies/README.md, 6).
use crate::jig::render::Text;
use jig_client::{Readable, Readout, contract as c};
use skein_lib::{Wall, bytes};
use temper_client_protocol_wire::{self as wire, v1 as w};

pub(super) fn read(project: u32, task: u64) -> Readable {
    let bytes = wire::reading(&w::Reading { read: w::Read::Copy(w::CopyRead { task }) });
    Readable::Family {
        scope: c::Scope::Project(project),
        window: c::Window { rows: 1, after: None },
        record: jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
    }
}

fn record(page: &Readout) -> Option<w::CopyAnswer> {
    let Readout::Family { family: wire::FORGE, record: Some(record) } = page else { return None };
    wire::decode_copy_answer(record, &w::CEILINGS)
}

pub(super) fn text(page: &Readout, out: &mut Text) {
    let Some(copy) = record(page) else { return };
    out.put(b"copy: ");
    out.put(&copy.branch);
    out.put(b" at ");
    short(&copy.head, out);
    out.put(b" on ");
    short(&copy.base, out);
    if let Some(saved) = copy.saved {
        let at = Wall::from_nanos(saved.at).utc_second();
        let minute = at.get(11..16).expect("UTC time to the minute");
        match saved.outcome {
            w::CopySaveOutcome::Landed | w::CopySaveOutcome::Unchanged => {
                out.put(b", saved ");
                out.put(minute);
            }
            w::CopySaveOutcome::Conflicted
            | w::CopySaveOutcome::Explained
            | w::CopySaveOutcome::Moved
            | w::CopySaveOutcome::Failed
            | w::CopySaveOutcome::Refused => {
                out.put(b", edits since ");
                out.put(minute);
                out.put(b" are on the worker alone");
            }
        }
    }
    out.put(b"\n");
    offer_text(copy.offer.as_ref(), out);
    if let Some(change) = &copy.change {
        out.put(b"change: task ");
        out.number(change.task);
        out.put(b", ");
        out.put(&change.state);
        out.put(b"\n");
    }
    for ask in &copy.asks {
        out.put(b"asks: task ");
        out.number(ask.task);
        out.put(b" hold ");
        out.number(ask.revision);
        out.put(b": ");
        line(&ask.words, out);
        out.put(b"\n");
    }
    if !copy.conflicts.is_empty() {
        let mut separator = b"conflicts: ".as_slice();
        for path in &copy.conflicts {
            out.put(separator);
            line(&bytes::utf8_replaced(path), out);
            separator = b", ";
        }
        out.put(b"\n");
    }
    out.put(b"state: ");
    out.put(state(copy.state));
    out.put(b"\n");
}

fn offer_text(offer: Option<&w::StandingOffer>, out: &mut Text) {
    let Some(offer) = offer else { return };
    out.put(b"offer ");
    out.number(u64::from(offer.number));
    out.put(b": ");
    short(&offer.commit, out);
    out.put(b" \"");
    line(&offer.title, out);
    out.put(b"\", ");
    out.number(u64::from(offer.saves_after));
    out.put(if offer.saves_after == 1 { b" save after it, " } else { b" saves after it, " });
    out.put(offer.waits.as_deref().unwrap_or(b"landing requirements unavailable"));
    out.put(b"\n");
}

fn line(words: &[u8], out: &mut Text) {
    let mut from = 0;
    for (at, byte) in words.iter().enumerate() {
        if byte.is_ascii_control() {
            out.words(words.get(from..at).expect("position in words"));
            out.words(b" ");
            from = at.checked_add(1).expect("one control byte");
        }
    }
    out.words(words.get(from..).expect("position in words"));
}

fn short(commit: &[u8; 32], out: &mut Text) {
    let digits = crate::landing::hex(commit);
    out.put(digits.get(..7).expect("seven digits of a commit"));
}

fn state(state: w::CopyState) -> &'static [u8] {
    match state {
        w::CopyState::Pairing => b"pairing",
        w::CopyState::Paused => b"paused",
        w::CopyState::AsksYou => b"asks you",
        w::CopyState::Landing => b"landing",
        w::CopyState::Landed => b"landed",
        w::CopyState::Closed => b"closed",
    }
}
