//! Work and Home's shared landing window (temper/docs/design/client/pages/work.md, 1).
use super::super::{Root, changes};
use core::cmp::Reverse;
use jig_client::TooLarge;
use skein_lib::{List, Map, Set, Wall};
use temper_client_protocol_wire::v1::ChangesLanded;

const MINUTE: i128 = 60_000_000_000;
const HOUR: i128 = 60 * MINUTE;
pub const HOURS: usize = 24;

/// The viewer's current clock hour and the 23 before it, cut off at `now`.
#[derive(Debug)]
pub struct Clock {
    start: i128,
    now: Wall,
    first_hour: u8,
    next_hour: Option<Wall>,
}

impl Clock {
    #[must_use]
    pub fn new(now: Wall, zone_minutes: i32) -> Self {
        let nanos = i128::from(now.as_nanos());
        let offset = i128::from(zone_minutes).checked_mul(MINUTE).expect("clock offset fits i128");
        let local = nanos.checked_add(offset).expect("local wall fits i128");
        let current = nanos.checked_sub(local.rem_euclid(HOUR)).expect("clock hour fits i128");
        let next = current.checked_add(HOUR).expect("clock hour fits i128");
        let start = next.checked_sub(24 * HOUR).expect("clock hour fits i128");
        let first = start.checked_add(offset).expect("local wall fits i128").div_euclid(HOUR).rem_euclid(24);
        Self {
            start,
            now,
            first_hour: u8::try_from(first).expect("local hour fits"),
            next_hour: match u64::try_from(next) {
                Ok(next) => Some(Wall::from_nanos(next)),
                Err(_) => None,
            },
        }
    }

    #[must_use]
    pub const fn next_hour(&self) -> Option<Wall> {
        self.next_hour
    }

    #[must_use]
    pub fn hour(&self, at: Wall) -> Option<usize> {
        if at > self.now {
            return None;
        }
        let since = i128::from(at.as_nanos()).checked_sub(self.start).expect("wall difference fits i128");
        if since < 0 {
            return None;
        }
        usize::try_from(since.div_euclid(HOUR)).ok()
    }

    #[must_use]
    pub fn label(&self, bucket: u8) -> u8 {
        u8::try_from(u16::from(self.first_hour).checked_add(u16::from(bucket)).expect("two bytes fit").rem_euclid(24))
            .expect("local hour fits")
    }
}

/// One whole chosen row per piece or independent change, newest first.
#[derive(Debug)]
pub struct Landings<'a> {
    pub rows: List<&'a ChangesLanded>,
    pub hours: [u32; HOURS],
}

/// The address and title of a landed piece, or of the change itself.
#[must_use]
pub fn subject(row: &ChangesLanded) -> (u64, &[u8]) {
    match &row.work {
        Some(work) => (work.piece.task, &work.piece.title),
        None => (row.task, &row.title),
    }
}

#[must_use]
pub fn select<'a>(rows: &'a List<ChangesLanded>, clock: &Clock) -> Landings<'a> {
    let mut ordered = Map::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        if row.default_branch
            && let Some(hour) = clock.hour(Wall::from_nanos(row.at))
        {
            ordered.insert((Reverse(row.at), row.task, index), (row, hour)).expect("one key per landing");
        }
    }
    let mut seen = Set::with_capacity(rows.len());
    let mut result = Landings { rows: List::with_capacity(ordered.len()), hours: [0; HOURS] };
    for (_, (row, hour)) in &ordered {
        let (task, _) = subject(row);
        if seen.insert(task).expect("one key per piece") {
            result.rows.push(*row).expect("one row per piece");
            let bar = result.hours.get_mut(*hour).expect("hour is in the window");
            *bar = bar.checked_add(1).expect("bounded landing count");
        }
    }
    result
}

/// The Dashboard's landed tile and rows use one selection, including an answered empty window.
#[must_use]
pub fn dashboard_window<'a>(root: &'a dyn Root, project: u32, clock: &Clock) -> Option<Landings<'a>> {
    match input(root, project) {
        Input::Ready(Some(rows)) => Some(select(rows, clock)),
        Input::Ready(None) => Some(Landings { rows: List::with_capacity(0), hours: [0; HOURS] }),
        Input::Pending | Input::Refused(_) => None,
    }
}

/// A refused document must not be used, even if the watch kept its last contents.
/// Ended is answered and empty; pending does not claim an empty window.
#[derive(Debug)]
pub enum Input<'a> {
    Pending,
    Refused(TooLarge),
    Ready(Option<&'a List<ChangesLanded>>),
}

#[must_use]
pub fn input(root: &dyn Root, project: u32) -> Input<'_> {
    let Some(page) = root.pages().changes() else { return Input::Pending };
    if page.project != project {
        return Input::Pending;
    }
    if let Some(refused) = page.too_large(root.client()) {
        return Input::Refused(refused);
    }
    match page.state() {
        changes::State::Shown(panel) => Input::Ready(Some(&panel.landed_default)),
        changes::State::Ended => Input::Ready(None),
        changes::State::Loading => Input::Pending,
    }
}
