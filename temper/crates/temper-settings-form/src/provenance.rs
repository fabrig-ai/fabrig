//! Snapshot details on settings reads (temper/docs/design/client/ctl/tools-reads.md, 1).
use crate::Text;
use skein_lib::Reader;
use temper_client_protocol_wire::v1::{self as w, Record};

pub fn stock_text(name: &[u8], refusal: &w::FileRefusal, out: &mut Text) {
    out.put(name);
    out.put(b"'s .temper/ at ");
    out.put(refusal_commit(refusal));
    out.put(b" isn't read: ");
    out.put(&refusal.words);
    out.put(b"; ");
    out.put(name);
    out.put(b" runs by temper's stock until a landing fixes it.\n");
}

pub fn details_text(kind: u32, answer: &w::SettingAnswer, out: &mut Text) {
    if kind == 24 && !answer.inactive.is_empty() {
        out.put(b"inactive projects: ");
        for (at, number) in answer.inactive.iter().enumerate() {
            if at != 0 {
                out.put(b", ");
            }
            out.number(u64::from(*number));
        }
        out.put(b"\n");
    }
    if kind == 14
        && let Some(held) = &answer.areas_from
    {
        areas_text(held, answer.value.as_deref(), out);
    }
}

fn areas_text(held: &w::HeldAreas, stored: Option<&[u8]>, out: &mut Text) {
    out.put(b"areas from ");
    out.put(&held.home);
    out.put(b"'s .temper/areas.toml at ");
    revision_text(&held.revision, out);
    out.put(b": ");
    for (at, name) in held.names.iter().enumerate() {
        if at != 0 {
            out.put(b", ");
        }
        out.put(name);
    }
    out.put(b"; names and words here are ignored, and each entry sets the owner of the file's area of its name\n");
    if let Some(bytes) = stored {
        let mut reader = Reader::new(bytes);
        if let Ok(value) = w::ProjectAreas::decode(&w::CEILINGS, &mut reader)
            && reader.is_empty()
        {
            for row in &value.areas {
                if !held.names.as_slice().contains(&row.name) {
                    out.put(b"area ");
                    out.put(&row.name);
                    out.put(b" is not in .temper/areas.toml: its owner owns nothing\n");
                }
            }
        }
    }
}

#[must_use]
pub fn short_commit(commit: &[u8]) -> &[u8] {
    commit.get(..commit.len().min(12)).expect("bounded commit prefix")
}

fn refusal_commit(refusal: &w::FileRefusal) -> &[u8] {
    match &refusal.commit {
        Some(commit) => short_commit(commit),
        None => b"an unknown commit",
    }
}

fn revision_text(revision: &w::FileRevision, out: &mut Text) {
    out.put(short_commit(&revision.commit));
    out.put(b", revision ");
    out.number(revision.number);
}

pub fn details_json(kind: u32, answer: &w::SettingAnswer, out: &mut skein_json::writer::Encoder) {
    if kind == 24 {
        out.key(b"inactive");
        crate::kinds::project_numbers_json(answer.inactive.as_slice(), out);
    }
    if let Some(stock) = &answer.stock {
        out.key(b"stock");
        refusal_json(stock, out);
    }
    if kind == 14
        && let Some(held) = &answer.areas_from
    {
        areas_json(held, out);
    }
}

fn refusal_json(refusal: &w::FileRefusal, out: &mut skein_json::writer::Encoder) {
    out.object_start();
    out.key(b"commit");
    match &refusal.commit {
        Some(commit) => out.string(commit),
        None => out.null(),
    }
    out.key(b"words");
    out.string(&refusal.words);
    out.object_end();
}

fn areas_json(held: &w::HeldAreas, out: &mut skein_json::writer::Encoder) {
    out.key(b"areas_from");
    out.object_start();
    out.key(b"home");
    out.string(&held.home);
    out.key(b"revision");
    out.object_start();
    revision_json(&held.revision, out);
    out.object_end();
    out.key(b"names");
    out.array_start();
    for name in &held.names {
        out.string(name);
    }
    out.array_end();
    out.object_end();
}

pub fn revision_json(revision: &w::FileRevision, out: &mut skein_json::writer::Encoder) {
    out.key(b"number");
    out.unsigned(revision.number);
    out.key(b"commit");
    out.string(&revision.commit);
}
