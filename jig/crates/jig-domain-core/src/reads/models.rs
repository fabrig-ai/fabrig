//! Page the live run's alternatives, retaining no named-call record (domain/hosts/charters.md, 3).
use super::{Answer, RunReadKind, model_read, run_answer};
use crate::runs::llm::Beyond;
use crate::{CallKey, Core};
use alloc::boxed::Box;
use skein_lib::{List, Queue, ReplyTo, Writer};

pub(super) fn run(core: &Core, to: ReplyTo, key: CallKey, from: u32, room: u32) -> Queue<crate::Output> {
    let beyond = core.beyond(key.task);
    let mut rows = List::with_capacity(beyond.len());
    let mut room = skein_lib::usize_of(room);
    // Keep one eligible model ahead, so the last fitting line can use the
    // whole room when no continuation is needed.
    let mut pending = None;
    for candidate in beyond.into_boxed() {
        if candidate.withdrawn || candidate.number < from {
            continue;
        }
        if let Some(previous) = pending
            && let Some(next) = take(&mut rows, &mut room, previous, Some(candidate.number))
        {
            return answer(to, key, rows, Some(next));
        }
        pending = Some(candidate);
    }
    let next = match pending {
        Some(last) => take(&mut rows, &mut room, last, None),
        None => None,
    };
    answer(to, key, rows, next)
}

fn take(rows: &mut List<model_read::Row>, room: &mut usize, row: Beyond, after: Option<u32>) -> Option<u32> {
    let mut measured = Writer::measure(*room);
    if model_read::line(&mut measured, &row.model).is_err() {
        return Some(row.number);
    }
    let line_bytes = measured.written();
    if let Some(number) = after
        && model_read::continuation(&mut measured, number).is_err()
    {
        return Some(row.number);
    }
    *room = room.checked_sub(line_bytes).expect("the whole line fits");
    rows.push(model_read::Row { number: row.number, model: row.model }).expect("at most one line per model");
    None
}

fn answer(to: ReplyTo, key: CallKey, rows: List<model_read::Row>, next: Option<u32>) -> Queue<crate::Output> {
    let page = model_read::Page { rows: rows.into_boxed(), next };
    run_answer(to, key, RunReadKind::Models, Answer::Models(Box::new(page)))
}
