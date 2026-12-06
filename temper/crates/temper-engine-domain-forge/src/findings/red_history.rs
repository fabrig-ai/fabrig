//! Bounded projection of a piece's red findings (temper/docs/design/domain/red-findings.md, 10.1).
use super::{Domain, FindingKind, FindingsFilter, RedCursor, RedEvent, RedEventKind, RedHistory, RedHistoryRefusal};
use core::cmp::Reverse;
use skein_lib::{List, Reader, Wall, Writer};

const PAGE: u32 = 32;
type Key = (Reverse<Wall>, u32, u8);
fn key(event: RedEvent) -> Key {
    let kind = match event.kind {
        RedEventKind::Filed { .. } => 0,
        RedEventKind::Cleared => 1,
    };
    (Reverse(event.at), event.finding, kind)
}

impl Domain {
    /// A mark is retained only for subjects with a continuation. A finding write revokes
    /// affected subjects' marks, including where it removes the last attributable finding.
    pub fn red_history(
        &mut self,
        project: u32,
        task: u64,
        cursor: Option<RedCursor>,
        wall: Wall,
    ) -> Result<RedHistory, RedHistoryRefusal> {
        let filter = FindingsFilter::Piece(task);
        super::findings_subject(project, filter).ok_or(RedHistoryRefusal::Refused)?;
        let scope = (project, task);
        let after = match cursor {
            Some(cursor) => Some(continuation(scope, &cursor, self.red_history_marks.get(&scope).copied())?),
            None => None,
        };
        let mut events = self.red_events(project, filter, after);
        let next = if events.len() > PAGE {
            events.truncate(PAGE);
            let last = *events.last().expect("full red page");
            let mark = match self.red_history_marks.get(&scope) {
                Some(mark) => *mark,
                None => {
                    self.red_history_serial = self.red_history_serial.checked_add(1).expect("red history mark room");
                    let issued = [self.red_history_serial, wall.as_nanos()];
                    self.red_history_marks.insert(scope, issued).expect("bounded by retained finding members");
                    issued
                }
            };
            Some(cursor_at(scope, mark, key(last)))
        } else {
            None
        };
        Ok(RedHistory { events: events.into_boxed(), next })
    }

    fn red_events(&self, project: u32, filter: FindingsFilter, after: Option<Key>) -> List<RedEvent> {
        let mut events = List::with_capacity(PAGE + 1);
        for (_, row) in self.findings(project) {
            if row.kind != FindingKind::Red || !row.blamed_on(filter) {
                continue;
            }
            keep(
                &mut events,
                after,
                RedEvent { finding: row.number, at: row.at, kind: RedEventKind::Filed { tests: row.filed_tests } },
            );
            if let Some(cleared) = row.cleared {
                keep(&mut events, after, RedEvent { finding: row.number, at: cleared.at, kind: RedEventKind::Cleared });
            }
        }
        events
    }
}

fn keep(events: &mut List<RedEvent>, after: Option<Key>, mut event: RedEvent) {
    if let Some(after) = after
        && key(event) <= after
    {
        return;
    }
    // Insertion into just the first page plus one lookahead; no finding or test list is copied.
    if events.room() == 0 {
        let last = *events.last().expect("full window");
        if key(event) >= key(last) {
            return;
        }
        events.truncate(PAGE);
    }
    for previous in events.iter_mut() {
        if key(event) < key(*previous) {
            core::mem::swap(previous, &mut event);
        }
    }
    events.push(event).expect("red event room");
}

fn continuation(
    (project, task): (u32, u64),
    cursor: &RedCursor,
    current: Option<[u64; 2]>,
) -> Result<Key, RedHistoryRefusal> {
    let mut at = Reader::new(cursor);
    let refused = RedHistoryRefusal::Refused;
    if at.u32() != Some(project) || at.u64() != Some(task) {
        return Err(refused);
    }
    let mark = [at.u64().ok_or(refused)?, at.u64().ok_or(refused)?];
    let wall = Wall::from_nanos(at.u64().ok_or(refused)?);
    let finding = at.u32().ok_or(refused)?;
    let kind = at.u8().ok_or(refused)?;
    if finding == 0 || kind > 1 {
        return Err(refused);
    }
    if current != Some(mark) {
        return Err(RedHistoryRefusal::Stale);
    }
    Ok((Reverse(wall), finding, kind))
}

fn cursor_at((project, task): (u32, u64), [serial, clock]: [u64; 2], (Reverse(wall), finding, kind): Key) -> RedCursor {
    let mut out = Writer::new(size_of::<RedCursor>());
    for bytes in [
        project.to_be_bytes().as_slice(),
        &task.to_be_bytes(),
        &serial.to_be_bytes(),
        &clock.to_be_bytes(),
        &wall.as_nanos().to_be_bytes(),
        &finding.to_be_bytes(),
        &[kind],
    ] {
        out.put(bytes).expect("red cursor width");
    }
    out.finish().as_ref().try_into().expect("red cursor width")
}
