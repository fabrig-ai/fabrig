//! File provenance on settings reads (temper/docs/design/client/ctl/tools-reads.md, 1).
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
    if kind == 14 {
        if let Some(held) = &answer.areas_from {
            areas_text(held, answer.value.as_deref(), out);
        }
        return;
    }
    for row in &answer.files {
        out.put(b"repository ");
        out.put(&row.name);
        out.put(b": gates and tiers from ");
        if let Some(taken) = &row.taken {
            out.put(b".temper/ci.toml at ");
            revision_text(taken, out);
            out.put(b"; its entry here is ignored\n");
        } else {
            out.put(b"its settings\n");
        }
        if let Some(not_taken) = &row.not_taken {
            out.put(b"  .temper/ci.toml at ");
            out.put(refusal_commit(not_taken));
            out.put(b" isn't taken at this start: ");
            out.put(&not_taken.words);
            out.put(b"\n");
        } else {
            match &row.stored {
                w::FileState::Held(stored) if Some(stored) != row.taken.as_ref() => {
                    out.put(b"  .temper/ci.toml at ");
                    revision_text(stored, out);
                    out.put(b", waits for the next start\n");
                }
                w::FileState::Absent(stored) if row.taken.is_some() => {
                    out.put(b"  its file was removed at ");
                    revision_text(stored, out);
                    out.put(b"; its settings take over at the next start\n");
                }
                w::FileState::Unread | w::FileState::Held(_) | w::FileState::Absent(_) => {}
            }
        }
        if let Some(refused) = &row.refused {
            out.put(b"  a read at ");
            out.put(refusal_commit(refused));
            out.put(b" was refused: ");
            out.put(&refused.words);
            out.put(b"\n");
        }
        if kind == 4 && row.taken.is_some() {
            out.put(b"gate_retries, gate_timeout_ms and tier_retries: ");
            out.put(&row.name);
            out.put(b"'s .temper/ci.toml sets them for its own gates and tiers where it names them\n");
        }
    }
    if kind == 4
        && let Some(held) = &answer.combine_from
    {
        out.put(b"combine: ");
        out.put(&held.home);
        out.put(b"'s .temper/ways.toml at ");
        revision_text(&held.revision, out);
        out.put(b", sets it, main ");
        out.put(combine_word(&held.main));
        out.put(b" and other ");
        out.put(combine_word(&held.other));
        out.put(b"; its value here is ignored\n");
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

fn combine_word(method: &w::SettingsCombine) -> &'static [u8] {
    match method {
        w::SettingsCombine::Merge => b"merge",
        w::SettingsCombine::Squash => b"squash",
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
    if let Some(stock) = &answer.stock {
        out.key(b"stock");
        refusal_json(stock, out);
    }
    if kind == 14 {
        if let Some(held) = &answer.areas_from {
            areas_json(held, out);
        }
        return;
    }
    out.key(b"files");
    out.array_start();
    for row in &answer.files {
        out.object_start();
        out.key(b"forge");
        out.unsigned(u64::from(row.forge));
        out.key(b"repository");
        out.unsigned(u64::from(row.repository));
        out.key(b"name");
        out.string(&row.name);
        out.key(b"stored");
        out.object_start();
        out.key(b"state");
        match &row.stored {
            w::FileState::Unread => out.string(b"unread"),
            w::FileState::Absent(revision) => {
                out.string(b"absent");
                revision_json(revision, out);
            }
            w::FileState::Held(revision) => {
                out.string(b"held");
                revision_json(revision, out);
            }
        }
        out.object_end();
        out.key(b"taken");
        if let Some(taken) = &row.taken {
            out.object_start();
            revision_json(taken, out);
            out.object_end();
        } else {
            out.null();
        }
        out.key(b"refused");
        if let Some(refused) = &row.refused {
            refusal_json(refused, out);
        } else {
            out.null();
        }
        if let Some(not_taken) = &row.not_taken {
            out.key(b"not_taken");
            refusal_json(not_taken, out);
        }
        out.object_end();
    }
    out.array_end();
    if kind == 4
        && let Some(held) = &answer.combine_from
    {
        out.key(b"combine_from");
        out.object_start();
        out.key(b"home");
        out.string(&held.home);
        out.key(b"revision");
        out.object_start();
        revision_json(&held.revision, out);
        out.object_end();
        out.key(b"main");
        out.string(combine_word(&held.main));
        out.key(b"other");
        out.string(combine_word(&held.other));
        out.object_end();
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
