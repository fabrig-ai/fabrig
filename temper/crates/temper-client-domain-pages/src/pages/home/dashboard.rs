//! Dashboard's reads and counts (temper/docs/design/client/pages/home.md, 1.1, Its tiles and Its budget).
mod work;
pub use crate::pages::work::WorkState;
pub use work::{RedsRow, WorkRow, WorkTile};

use super::Status;
use crate::owner::Owner;
use crate::pages::{Request, Root, changes};
use alloc::boxed::Box;
use jig_client::{Client, Handle, Latest, State, Told, Watchable, contract as c};
use skein_lib::{Duration, List, Map, Queue, Time, Wall, bytes::copy_of, earliest};
use temper_client_protocol_wire::v1::{ChangesPanel, LandingStep, ProjectStatus, Way};

const LINGER: Duration = Duration::from_secs(60);
const WIDE_ROWS: u32 = 4;
const NARROW_ROWS: u32 = 3;
const PHASES: usize = 6;

#[derive(Debug)]
pub(super) struct Reads {
    summary: Option<Handle>,
    // Last usable summary's live names, plus names still lingering, in display order.
    names: Map<(bool, Box<[u8]>), Remembered>,
    expiry: Option<Time>,
    phases: [PhaseMemory; PHASES],
    work: work::Kept,
}

#[derive(Clone, Copy, Debug)]
struct Remembered {
    mark: u8,
    until: Option<Time>,
}

#[derive(Clone, Copy, Debug)]
enum PhaseMemory {
    Absent,
    Live,
    Fading { until: Time },
}

impl PhaseMemory {
    fn accept(self, count: u32, now: Time) -> Self {
        if count > 0 {
            return Self::Live;
        }
        match self {
            Self::Live => Self::Fading { until: now.saturating_add(LINGER) },
            Self::Absent | Self::Fading { .. } => self,
        }
    }

    const fn deadline(self) -> Option<Time> {
        match self {
            Self::Fading { until } => Some(until),
            Self::Absent | Self::Live => None,
        }
    }
}

impl Reads {
    pub(super) fn open(project: u32, next: &mut u64, out: &mut Queue<Request>) -> Self {
        let handle = Handle { asker: Owner::Pages.asker(), number: *next };
        *next = next.checked_add(1).expect("page handles fit");
        out.push(Request::Client(jig_client::Event::Watch {
            handle,
            subject: Watchable::Jig(c::Subject::Summary { project }),
        }));
        Self {
            summary: Some(handle),
            names: Map::uncapped(),
            expiry: None,
            phases: [PhaseMemory::Absent; PHASES],
            work: work::Kept::new(),
        }
    }

    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        if let Some(handle) = self.summary {
            out.push(Request::Client(jig_client::Event::Unwatch { handle }));
        }
    }

    pub(super) fn told(&mut self, told: &Told, client: &Client, now: Time, out: &mut Queue<Request>) -> bool {
        let (handle, ended) = match told {
            Told::Changed { handle } => (*handle, false),
            Told::Ended { handle, .. } => (*handle, true),
            Told::Link { .. }
            | Told::Pending { .. }
            | Told::Answered { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. }
            | Told::Page { .. }
            | Told::Text { .. } => return false,
        };
        if self.summary != Some(handle) {
            return false;
        }
        if ended {
            self.leave(out);
            self.summary = None;
            self.names = Map::uncapped();
            self.expiry = None;
            self.phases = [PhaseMemory::Absent; PHASES];
        } else if let Some(document) = client.document(handle)
            && document.state == State::Live
            && let Some(summary) = summary(Some(document))
        {
            self.accept(summary, now);
        }
        true
    }

    fn accept(&mut self, summary: &c::ProjectSummary, now: Time) {
        let mut next = Map::uncapped();
        for name in &summary.names {
            if name.count > 0 {
                let key = (name.name.as_ref() == b"job", name.name.clone());
                next.insert(key, Remembered { mark: name.mark, until: None }).expect("live names fit");
            }
        }
        self.expiry = None;
        for (key, previous) in &self.names {
            if !next.contains_key(key) {
                let until = previous.until.unwrap_or(now.saturating_add(LINGER));
                if until > now {
                    next.insert(key.clone(), Remembered { mark: previous.mark, until: Some(until) })
                        .expect("remembered names fit");
                    self.expiry = earliest(self.expiry, Some(until));
                }
            }
        }
        self.names = next;
        for (phase, count) in self.phases.iter_mut().zip(phase_counts(summary)) {
            *phase = phase.accept(count, now);
        }
    }

    pub(super) fn next_deadline(&self) -> Option<Time> {
        let mut next = earliest(self.expiry, self.work.next_deadline());
        for phase in self.phases {
            next = earliest(next, phase.deadline());
        }
        next
    }

    pub(super) fn fire(&mut self, now: Time) -> bool {
        let work = self.work.fire(now);
        let phases = self.expire_phases(now);
        self.expire_names(now) || work || phases
    }

    fn expire_phases(&mut self, now: Time) -> bool {
        let mut expired = false;
        for phase in &mut self.phases {
            if let Some(at) = phase.deadline()
                && at <= now
            {
                *phase = PhaseMemory::Absent;
                expired = true;
            }
        }
        expired
    }

    fn expire_names(&mut self, now: Time) -> bool {
        let Some(at) = self.expiry else { return false };
        if at > now {
            return false;
        }
        self.expiry = None;
        let mut expired = List::uncapped();
        for (key, name) in &self.names {
            if let Some(until) = name.until {
                if until <= now {
                    expired.push(key.clone()).expect("remembered names fit");
                } else {
                    self.expiry = earliest(self.expiry, Some(until));
                }
            }
        }
        for key in &expired {
            self.names.remove(key);
        }
        !expired.is_empty()
    }
}

fn summary(document: Option<jig_client::Document<'_>>) -> Option<&c::ProjectSummary> {
    let document = document?;
    if document.state != State::Ended
        && document.too_large.is_none()
        && let Some(Latest::Jig(c::Delivery::Summary(summary))) = document.latest
    {
        return Some(summary);
    }
    None
}

#[derive(Debug, PartialEq, Eq)]
pub struct Tiles {
    pub work: Result<Option<WorkTile>, jig_client::TooLarge>,
    pub running: Option<Running>,
    pub running_too_large: Option<jig_client::TooLarge>,
    pub landing_queue: Option<LandingQueue>,
    pub landing_queue_too_large: Option<jig_client::TooLarge>,
    pub landed: Option<Landed>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Running {
    pub count: u64,
    pub names: List<NameRow>,
    pub wide_other: u64,
    pub narrow_other: u64,
    // A visible phase is Some(count), with Some(0) held through its linger.
    pub queued: Option<u32>,
    pub idle: Option<u32>,
    pub waiting: Option<u32>,
    pub closing: Option<u32>,
    pub paused: Option<u32>,
    pub stuck: Option<u32>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct NameRow {
    pub name: c::SummaryName,
    pub wide_only: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct LandingQueue {
    /// All waiting changes, including the first in the queue way.
    pub waiting: u32,
    pub activity: Option<LandingActivity>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum LandingActivity {
    Batch { members: u16, step: LandingStep, since: Option<Wall> },
    First { checks_since: Option<Wall> },
}

impl LandingQueue {
    #[must_use]
    pub fn count(&self) -> u64 {
        let members = match self.activity {
            Some(LandingActivity::Batch { members, .. }) => u64::from(members),
            Some(LandingActivity::First { .. }) | None => 0,
        };
        u64::from(self.waiting).checked_add(members).expect("queue and batch counts fit u64")
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Landed {
    pub count: u32,
    /// The viewer's last 24 clock hours, oldest first.
    pub hours: [u32; 24],
    pub read: Option<Read>,
    pub next_hour: Option<Wall>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Read {
    /// Bar index in `Landed::hours`.
    pub hour: usize,
    /// Landings in the window strictly after the read.
    pub since: u32,
}

/// The dashboard shares Home's shown status, including a read made in this entry.
#[must_use]
pub fn facts(root: &dyn Root, project: u32, status: &Status, now: Wall) -> Tiles {
    let reads = match root.pages().home() {
        Some(home) if home.project == project => home.dashboard.as_ref(),
        Some(_) | None => None,
    };
    let client = root.client();
    let document = if let Some(reads) = reads
        && let Some(handle) = reads.summary
    {
        client.document(handle)
    } else {
        None
    };
    let running_too_large = match &document {
        Some(document) => document.too_large,
        None => None,
    };
    let summary = summary(document);
    let running = if let Some(summary) = summary
        && let Some(reads) = reads
    {
        Some(running(summary, reads))
    } else {
        None
    };
    let landed = match status {
        Status::Shown(status) => Some(landed(status, now, root.zone_minutes())),
        Status::Unknown | Status::TooLarge(_) => None,
    };
    let (landing_queue, landing_queue_too_large) = read_landing_queue(root, project);
    let work = if let Some(reads) = reads { reads.work.tile() } else { Ok(None) };
    Tiles { work, running, running_too_large, landing_queue, landing_queue_too_large, landed }
}

/// Record the counts after the root has routed changes to all of the shared inputs.
pub fn refresh(root: &mut dyn crate::pages::Routing, now: Time, wall: Wall) {
    let crate::Address::Home { project } = *root.pages().address() else { return };
    if let Some(home) = root.pages().home()
        && home.dashboard.is_some()
    {
        let counts = work::counts(root, project, wall);
        if let Some(home) = &mut root.pages_mut().home
            && let Some(reads) = &mut home.dashboard
        {
            reads.work.accept(counts, now);
        }
    }
}

fn read_landing_queue(root: &dyn Root, project: u32) -> (Option<LandingQueue>, Option<jig_client::TooLarge>) {
    let Some(changes) = root.pages().changes() else { return (None, None) };
    if changes.project != project {
        return (None, None);
    }
    if let Some(refused) = changes.too_large(root.client()) {
        return (None, Some(refused));
    }
    match changes.state() {
        changes::State::Shown(panel) => (Some(landing_queue(panel)), None),
        changes::State::Loading | changes::State::Ended => (None, None),
    }
}

fn landing_queue(panel: &ChangesPanel) -> LandingQueue {
    for queue in &panel.queues {
        if !queue.home {
            continue;
        }
        let activity = match &queue.way {
            Way::Turn => match &queue.in_flight {
                Some(batch) => Some(LandingActivity::Batch {
                    members: batch.members,
                    step: batch.step.clone(),
                    since: if batch.since == 0 { None } else { Some(Wall::from_nanos(batch.since)) },
                }),
                None => None,
            },
            Way::Queue if queue.waiting > 0 => {
                let checks_since = if let Some(first) = queue.changes.get(0)
                    && let Some(at) = first.checks_since
                {
                    Some(Wall::from_nanos(at))
                } else {
                    None
                };
                Some(LandingActivity::First { checks_since })
            }
            Way::Queue => None,
        };
        return LandingQueue { waiting: queue.waiting, activity };
    }
    LandingQueue { waiting: 0, activity: None }
}

fn running(summary: &c::ProjectSummary, reads: &Reads) -> Running {
    let mut live = 0_u32;
    for name in &summary.names {
        if name.count > 0 {
            live = live.checked_add(1).expect("live names fit");
        }
    }
    let wide = name_slots(live, WIDE_ROWS);
    let narrow = name_slots(live, NARROW_ROWS);
    let mut ordered = Map::with_capacity(WIDE_ROWS);
    let mut count = 0_u64;
    let mut wide_other = 0_u64;
    let mut narrow_other = 0_u64;
    // The wire already ranks live names by count, with byte-order ties.
    for name in &summary.names {
        if name.count == 0 {
            continue;
        }
        let n = u64::from(name.count);
        count = count.checked_add(n).expect("summary names' counts fit u64");
        let wide_only = ordered.len() >= narrow;
        if wide_only {
            narrow_other = narrow_other.checked_add(n).expect("summary names' counts fit u64");
        }
        if ordered.len() < wide {
            let key = (name.name.as_ref() == b"job", name.name.as_ref());
            ordered.insert(key, (name.count, name.mark, wide_only)).expect("wide name slots");
        } else {
            wide_other = wide_other.checked_add(n).expect("summary names' counts fit u64");
        }
    }
    // Both cuts give live names first claim on their slots, then take zeros in display order.
    for ((job, name), remembered) in &reads.names {
        if ordered.len() >= wide {
            break;
        }
        if remembered.until.is_some() {
            let wide_only = ordered.len() >= narrow;
            ordered.insert((*job, name.as_ref()), (0, remembered.mark, wide_only)).expect("spare wide name slots");
        }
    }
    let mut names = List::with_capacity(ordered.len());
    for ((_, name), (count, mark, wide_only)) in &ordered {
        names
            .push(NameRow {
                name: c::SummaryName { name: copy_of(name), count: *count, mark: *mark },
                wide_only: *wide_only,
            })
            .expect("ordered rows fit");
    }
    let [queued, idle, waiting, closing, paused, stuck] = visible_phases(summary, reads);
    Running { count, names, wide_other, narrow_other, queued, idle, waiting, closing, paused, stuck }
}

fn phase_counts(summary: &c::ProjectSummary) -> [u32; PHASES] {
    [summary.queued, summary.idle, summary.waiting, summary.closing, summary.paused, summary.stuck]
}

fn visible_phases(summary: &c::ProjectSummary, reads: &Reads) -> [Option<u32>; PHASES] {
    let mut visible = [None; PHASES];
    for ((slot, count), phase) in visible.iter_mut().zip(phase_counts(summary)).zip(reads.phases) {
        if count > 0 || phase.deadline().is_some() {
            *slot = Some(count);
        }
    }
    visible
}

fn name_slots(live: u32, rows: u32) -> u32 {
    if live > rows { rows.checked_sub(1).expect("room for overflow") } else { rows }
}

const MINUTE: i128 = 60_000_000_000;
const HOUR: i128 = 3_600_000_000_000;
const WINDOW: i128 = 24 * HOUR;

fn landed(status: &ProjectStatus, now: Wall, zone_minutes: i32) -> Landed {
    let now = i128::from(now.as_nanos());
    let offset = i128::from(zone_minutes).checked_mul(MINUTE).expect("zone fits i128");
    let local = now.checked_add(offset).expect("local wall fits i128");
    let current = now.checked_sub(local.rem_euclid(HOUR)).expect("hour start fits i128");
    let next = current.checked_add(HOUR).expect("next hour fits i128");
    let start = next.checked_sub(WINDOW).expect("window start fits i128");
    let read = if let Some(at) = status.read
        && let Some(hour) = hour(at, start)
    {
        Some(Read { hour, since: 0 })
    } else {
        None
    };
    let next_hour = match u64::try_from(next) {
        Ok(at) => Some(Wall::from_nanos(at)),
        Err(_) => None,
    };
    let mut result = Landed { count: 0, hours: [0; 24], read, next_hour };
    for at in &status.recent_main {
        let Some(hour) = hour(*at, start) else { continue };
        let bar = result.hours.get_mut(hour).expect("hour is in the window");
        *bar = bar.checked_add(1).expect("recent landings fit");
        result.count = result.count.checked_add(1).expect("recent landings fit");
        if let Some(read) = &mut result.read
            && Some(*at) > status.read
        {
            read.since = read.since.checked_add(1).expect("recent landings fit");
        }
    }
    result
}

fn hour(at: u64, start: i128) -> Option<usize> {
    let since = i128::from(at).checked_sub(start).expect("window difference fits i128");
    if (0..WINDOW).contains(&since) {
        return usize::try_from(since.checked_div(HOUR).expect("hour is nonzero")).ok();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{Reads, Request};
    use crate::tests::fixtures as f;
    use jig_client::{Client, Event, Told, Why};
    use skein_lib::{Queue, Time};

    #[test]
    fn an_ended_summary_releases_its_handle_once() {
        let mut out = Queue::uncapped();
        let mut reads = Reads::open(1, &mut 0, &mut out);
        let Some(Request::Client(Event::Watch { handle, .. })) = out.pop() else {
            panic!("the dashboard opened a summary");
        };
        let client = Client::unlinked(&f::limits().client, f::SEED).unwrap();
        assert!(reads.told(&Told::Ended { handle, why: Why::SubjectEnded }, &client, Time::ZERO, &mut out));
        assert_eq!(out.pop(), Some(Request::Client(Event::Unwatch { handle })));
        reads.leave(&mut out);
        assert!(out.is_empty(), "leaving does not unwatch it again");
    }
}
