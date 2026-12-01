//! Note load continuations (temper/docs/design/client/forge/parts.md, 4).
use super::{
    Box, CoreRange, Flight, Full, MadePart, Memory, Next, NoteLoad, PartFailure, Phase, Range, core, drive, forge,
    notes, push,
};
use temper_engine_domain_store::{Key, Record, loads};

pub fn failed(
    memory: &mut Memory,
    forge: &forge::Domain,
    forge_connector: u16,
    mut flight: Box<Flight>,
    why: PartFailure,
) -> Next {
    flight.phase = Phase::Making;
    flight.refused.loads |= why == PartFailure::Busy;
    push(&mut flight, MadePart::Failed(why));
    drive(memory, forge, forge_connector, Full::NONE, flight)
}

#[expect(clippy::too_many_arguments, reason = "an ordinary page supplies its rows, cursor and cut status")]
pub fn loaded(
    memory: &mut Memory,
    forge: &forge::Domain,
    forge_connector: u16,
    note_limits: &notes::Limits,
    mut flight: Box<Flight>,
    rows: Box<[Record]>,
    next: Option<Key>,
    cut: Option<loads::Cut>,
) -> Next {
    let phase = ::core::mem::replace(&mut flight.phase, Phase::Making);
    let result = if cut.is_some() { unread() } else { ordinary(memory, note_limits, phase, rows, next) };
    match result {
        Ok(Some((phase, range))) => {
            flight.phase = phase;
            return Next::Load { flight, range };
        }
        Ok(None) => {}
        Err(part) => push(&mut flight, part),
    }
    drive(memory, forge, forge_connector, Full::NONE, flight)
}

fn unread() -> Result<Option<(Phase, Range)>, MadePart> {
    Err(MadePart::Failed(PartFailure::Unreadable))
}

fn ordinary(
    memory: &mut Memory,
    note_limits: &notes::Limits,
    phase: Phase,
    rows: Box<[Record]>,
    next: Option<Key>,
) -> Result<Option<(Phase, Range)>, MadePart> {
    match phase {
        Phase::Index(mut read) => {
            let mut last = read.after;
            for row in rows {
                let Record::Core(core::Record::Notes(notes::Record::Line(line))) = row else {
                    return unread();
                };
                if line.scope != (notes::Scope::Goal { project: read.project, goal: read.task })
                    || Some(line.name) <= last
                    || !notes::valid_line(&line, note_limits)
                {
                    return unread();
                }
                last = Some(line.name);
                if read.kept.document.is_none() && !line.description.starts_with(b"work:") {
                    read.kept.document = Some(line.description.clone());
                }
                if line.description.starts_with(b"report: ") {
                    read.names.push(line.name);
                }
            }
            if next.is_some() && last == read.after {
                return unread();
            }
            read.after = last;
            read.next = next.is_some();
            Ok(notes_next(memory, read))
        }
        Phase::Note(mut read, name) => {
            if next.is_some() || rows.len() != 1 {
                return unread();
            }
            let Some(Record::Core(core::Record::Notes(notes::Record::Entry(entry)))) = rows.into_iter().next() else {
                return unread();
            };
            if entry.name != name
                || entry.scope != (notes::Scope::Goal { project: read.project, goal: read.task })
                || !notes::valid_entry(&entry, note_limits)
            {
                return unread();
            }
            if let Some(headline) = entry.description.strip_prefix(b"report: ") {
                let key = (entry.changed, entry.name);
                if read.best.is_none() || Some(key) > read.best {
                    let end = skein_lib::bytes::find(headline, b"\n").unwrap_or(headline.len());
                    let headline = headline.get(..end).expect("headline first line");
                    let headline = headline.strip_suffix(b"\r").unwrap_or(headline);
                    read.kept.report = Some((headline.into(), entry.changed));
                    read.best = Some(key);
                }
            }
            Ok(notes_next(memory, read))
        }
        Phase::Making => unread(),
    }
}
fn notes_next(memory: &mut Memory, mut read: NoteLoad) -> Option<(Phase, Range)> {
    if read.epoch != memory.epoch {
        return None;
    }
    if let Some(name) = read.names.pop() {
        return Some((Phase::Note(read, name), Range::Core(CoreRange::ApplicationNotes(notes::Range::Entry { name }))));
    }
    if read.next {
        let range = Range::Core(CoreRange::ApplicationNotes(notes::Range::Lines {
            scope: notes::Scope::Goal { project: read.project, goal: read.task },
            after: read.after,
        }));
        return Some((Phase::Index(read), range));
    }
    memory.entry(read.project, read.task).notes = Some(read.kept);
    None
}
