//! Dashboard's reads and counts (temper/docs/design/client/pages/home.md, 1.1, Its tiles and Its budget).
use super::Status;
use crate::owner::Owner;
use crate::pages::{Request, Root, attention, changes, task};
use alloc::boxed::Box;
use jig_client::{Client, Handle, Latest, State, Told, Watchable, contract as c};
use skein_lib::{Duration, List, Map, Queue, Set, Time, Wall, bytes::copy_of, earliest};
use temper_client_protocol_wire::v1::{ChangesPanel, LandingStep, ProjectStatus, Way};

const LINGER: Duration = Duration::from_secs(60);
const WIDE_ROWS: u32 = 5;
const NARROW_ROWS: u32 = 3;

#[derive(Debug)]
pub(super) struct Reads {
    summary: Option<Handle>,
    // Last usable summary's live names, plus names still lingering, in display order.
    names: Map<(bool, Box<[u8]>), Remembered>,
    expiry: Option<Time>,
}

#[derive(Clone, Copy, Debug)]
struct Remembered {
    mark: u8,
    until: Option<Time>,
}

impl Reads {
    pub(super) fn open(project: u32, next: &mut u64, out: &mut Queue<Request>) -> Self {
        let handle = Handle { asker: Owner::Pages.asker(), number: *next };
        *next = next.checked_add(1).expect("page handles fit");
        out.push(Request::Client(jig_client::Event::Watch {
            handle,
            subject: Watchable::Jig(c::Subject::Summary { project }),
        }));
        Self { summary: Some(handle), names: Map::uncapped(), expiry: None }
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
        } else if let Some(summary) = summary(client.document(handle)) {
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
    }

    pub(super) const fn next_deadline(&self) -> Option<Time> {
        self.expiry
    }

    pub(super) fn fire(&mut self, now: Time) -> bool {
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
    pub running: Option<Running>,
    pub running_too_large: Option<jig_client::TooLarge>,
    pub blocked_too_large: Option<jig_client::TooLarge>,
    pub blocked: Option<Blocked>,
    pub landing_queue: Option<LandingQueue>,
    pub landing_queue_too_large: Option<jig_client::TooLarge>,
    pub today: Option<Today>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Running {
    pub count: u64,
    pub names: List<NameRow>,
    pub wide_other: u64,
    pub narrow_other: u64,
    pub queued: u32,
    pub idle: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct NameRow {
    pub name: c::SummaryName,
    pub wide_only: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Blocked {
    pub count: u64,
    pub more: bool,
    pub on_you: Option<Group>,
    pub held: Option<Group>,
    pub on_others: Option<Group>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Group {
    pub count: u64,
    pub oldest: Wall,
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
pub struct Today {
    pub count: u32,
    pub hours: [u32; 24],
    /// Local hour of the read and count of landings strictly after it.
    pub read: Option<Read>,
    pub midnight: Option<Wall>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Read {
    pub hour: usize,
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
    let blocked_too_large = root.pages().needs().project_too_large(client, project).or(running_too_large);
    let summary = summary(document);
    let running = if let Some(summary) = summary
        && let Some(reads) = reads
    {
        Some(running(summary, reads))
    } else {
        None
    };
    let inbox = match &root.pages().needs().project {
        Some(watch) if watch.number == project && !watch.ended => watch.latest(root.client()),
        Some(_) | None => None,
    };
    let needs = attention::needs(root, project);
    let inbox_cut = match inbox {
        Some(inbox) => inbox.cached_needs > inbox.needs.len(),
        None => false,
    };
    let needs_cut = inbox_cut || root.forge().approvals().more() > 0;
    let blocked =
        if blocked_too_large.is_none() && (inbox.is_some() || !needs.is_empty() || summary.is_some() || needs_cut) {
            Some(blocked(root, project, &needs, summary, needs_cut))
        } else {
            None
        };
    let today = match status {
        Status::Shown(status) => Some(today(status, now, root.zone_minutes())),
        Status::Unknown | Status::TooLarge(_) => None,
    };
    let (landing_queue, landing_queue_too_large) = read_landing_queue(root, project);
    Tiles { running, running_too_large, blocked_too_large, blocked, landing_queue, landing_queue_too_large, today }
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
    Running { count, names, wide_other, narrow_other, queued: summary.queued, idle: summary.idle }
}

fn name_slots(live: u32, rows: u32) -> u32 {
    if live > rows { rows.checked_sub(1).expect("room for overflow") } else { rows }
}

fn blocked(
    root: &dyn Root,
    project: u32,
    needs: &List<attention::Need>,
    summary: Option<&c::ProjectSummary>,
    more: bool,
) -> Blocked {
    let mut seen = Set::with_capacity(u32::MAX);
    let mut on_you = None;
    let mut held = None;
    let mut on_others = None;
    for need in needs {
        for task in &need.tasks {
            let new = seen.insert(*task).expect("tasks fit");
            include(&mut on_you, need.at, u64::from(new));
        }
    }
    if let Some(summary) = summary {
        let me = root.pages().me(root.client());
        let mut approvals = 0_u32;
        for row in root.forge().approvals().rows() {
            if row.project == project {
                approvals = approvals.checked_add(1).expect("approval rows fit");
            }
        }
        for group in &summary.groups {
            let count = match group.on {
                c::SummaryOn::Whom(whom) => {
                    if let Some(me) = me
                        && task::reader(whom, project, me)
                    {
                        continue;
                    }
                    group.count
                }
                c::SummaryOn::SignOff => group.count.saturating_sub(approvals),
                c::SummaryOn::Other => group.count,
            };
            if count > 0 {
                let line = if group.held { &mut held } else { &mut on_others };
                include(line, group.oldest, u64::from(count));
            }
        }
    }
    let mut count = 0_u64;
    for group in [&on_you, &held, &on_others].into_iter().flatten() {
        count = count.checked_add(group.count).expect("blocked counts fit u64");
    }
    Blocked { count, more, on_you, held, on_others }
}

fn include(group: &mut Option<Group>, at: Wall, count: u64) {
    let group = group.get_or_insert(Group { count: 0, oldest: at });
    group.count = group.count.checked_add(count).expect("blocked counts fit u64");
    group.oldest = group.oldest.min(at);
}

const MINUTE: i128 = 60_000_000_000;
const HOUR: i128 = 3_600_000_000_000;
const DAY: i128 = 86_400_000_000_000;

fn today(status: &ProjectStatus, now: Wall, zone_minutes: i32) -> Today {
    let now = i128::from(now.as_nanos());
    let offset = i128::from(zone_minutes).checked_mul(MINUTE).expect("zone fits i128");
    let local = now.checked_add(offset).expect("local wall fits i128");
    let start = now.checked_sub(local.rem_euclid(DAY)).expect("midnight fits i128");
    let read = if let Some(at) = status.read
        && let Some(hour) = hour(at, start)
    {
        Some(Read { hour, since: 0 })
    } else {
        None
    };
    let midnight = match u64::try_from(start.checked_add(DAY).expect("next midnight fits i128")) {
        Ok(at) => Some(Wall::from_nanos(at)),
        Err(_) => None,
    };
    let mut result = Today { count: 0, hours: [0; 24], read, midnight };
    for at in &status.recent_main {
        let Some(hour) = hour(*at, start) else { continue };
        let bar = result.hours.get_mut(hour).expect("hour is in the day");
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
    let since = i128::from(at).checked_sub(start).expect("day difference fits i128");
    if (0..DAY).contains(&since) {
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
