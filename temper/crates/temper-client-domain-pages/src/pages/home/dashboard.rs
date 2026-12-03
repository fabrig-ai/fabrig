//! Dashboard's reads and counts (temper/docs/design/client/pages/home.md, 1.1, Its tiles and Its budget).
use super::Status;
use crate::owner::Owner;
use crate::pages::{Request, Root, attention, changes, task};
use jig_client::{Handle, Latest, State, Told, Watchable, contract as c};
use skein_lib::{List, Queue, Set, Wall};
use temper_client_protocol_wire::v1::{ChangesPanel, LandingStep, ProjectStatus, Way};

#[derive(Debug)]
pub(super) struct Reads {
    summary: Option<Handle>,
}

impl Reads {
    pub(super) fn open(project: u32, next: &mut u64, out: &mut Queue<Request>) -> Self {
        let handle = Handle { asker: Owner::Pages.asker(), number: *next };
        *next = next.checked_add(1).expect("page handles fit");
        out.push(Request::Client(jig_client::Event::Watch {
            handle,
            subject: Watchable::Jig(c::Subject::Summary { project }),
        }));
        Self { summary: Some(handle) }
    }

    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        if let Some(handle) = self.summary {
            out.push(Request::Client(jig_client::Event::Unwatch { handle }));
        }
    }

    pub(super) fn told(&mut self, told: &Told, out: &mut Queue<Request>) -> bool {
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
        }
        true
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
    pub names: List<c::SummaryName>,
    pub other: u64,
    pub queued: u32,
    pub idle: u32,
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
    let running = match summary {
        Some(summary) => Some(running(summary)),
        None => None,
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

fn running(summary: &c::ProjectSummary) -> Running {
    let take = if summary.names.len() > 5 { 4 } else { summary.names.len() };
    let mut names = List::with_capacity(take);
    let mut count = 0_u64;
    let mut other = 0_u64;
    for name in &summary.names {
        let n = u64::from(name.count);
        count = count.checked_add(n).expect("summary names' counts fit u64");
        if names.len() < take {
            names.push(name.clone()).expect("only the first names");
        } else {
            other = other.checked_add(n).expect("summary names' counts fit u64");
        }
    }
    Running { count, names, other, queued: summary.queued, idle: summary.idle }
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
    use jig_client::{Event, Told, Why};
    use skein_lib::Queue;

    #[test]
    fn an_ended_summary_releases_its_handle_once() {
        let mut out = Queue::uncapped();
        let mut reads = Reads::open(1, &mut 0, &mut out);
        let Some(Request::Client(Event::Watch { handle, .. })) = out.pop() else {
            panic!("the dashboard opened a summary");
        };
        assert!(reads.told(&Told::Ended { handle, why: Why::SubjectEnded }, &mut out));
        assert_eq!(out.pop(), Some(Request::Client(Event::Unwatch { handle })));
        reads.leave(&mut out);
        assert!(out.is_empty(), "leaving does not unwatch it again");
    }
}
