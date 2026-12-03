//! Dashboard's reads and counts (temper/docs/design/client/pages/home.md, 1.1, Its tiles and Its budget).
use super::Status;
use crate::owner::Owner;
use crate::pages::{Request, Root, attention};
use alloc::boxed::Box;
use core::cmp::Reverse;
use jig_client::{Client, Handle, Latest, State, Told, Watchable, contract as c};
use skein_lib::{List, Map, Queue, Set, Wall};
use temper_client_protocol_wire::v1::ProjectStatus;

#[derive(Debug)]
pub(super) struct Reads {
    working: Option<Handle>,
    held: Option<Handle>,
    waiting: Option<Handle>,
}

impl Reads {
    pub(super) fn open(project: u32, next: &mut u64, window: u32, out: &mut Queue<Request>) -> Self {
        Self {
            working: Some(watch(project, c::PhaseClass::Working, next, window, out)),
            held: Some(watch(project, c::PhaseClass::Held, next, window, out)),
            waiting: Some(watch(project, c::PhaseClass::Waiting, next, window, out)),
        }
    }

    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        for handle in [self.working, self.held, self.waiting].into_iter().flatten() {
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
        for held in [&mut self.working, &mut self.held, &mut self.waiting] {
            if *held == Some(handle) {
                if ended {
                    *held = None;
                    out.push(Request::Client(jig_client::Event::Unwatch { handle }));
                }
                return true;
            }
        }
        false
    }
}

fn watch(project: u32, phase: c::PhaseClass, next: &mut u64, window: u32, out: &mut Queue<Request>) -> Handle {
    let handle = Handle { asker: Owner::Pages.asker(), number: *next };
    *next = next.checked_add(1).expect("page handles fit");
    let query = c::TaskQuery {
        project: Some(project),
        requester: None,
        root: None,
        parent: None,
        label: None,
        phase: Some(phase),
        executor: None,
        tracked: None,
        order: c::QueryOrder::Changed,
        parts: List::with_capacity(0),
    };
    out.push(Request::Client(jig_client::Event::Watch {
        handle,
        subject: Watchable::Jig(c::Subject::Tasks { query, window }),
    }));
    handle
}

fn refusal(client: &Client, handle: Option<Handle>) -> Option<jig_client::TooLarge> {
    client.document(handle?)?.too_large
}

fn tasks(client: &Client, handle: Option<Handle>) -> Option<&c::Tasks> {
    let document = client.document(handle?)?;
    if document.state != State::Ended
        && let Some(Latest::Jig(c::Delivery::Tasks(tasks))) = document.latest
    {
        return Some(tasks);
    }
    None
}

#[derive(Debug, PartialEq, Eq)]
pub struct Tiles {
    pub flight: Option<Flight>,
    pub flight_too_large: Option<jig_client::TooLarge>,
    pub blocked_too_large: Option<jig_client::TooLarge>,
    pub blocked: Option<Blocked>,
    pub today: Option<Today>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Flight {
    pub count: u32,
    pub more: bool,
    pub names: List<(Box<[u8]>, u32)>,
    pub other: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Blocked {
    pub count: u32,
    pub more: bool,
    pub on_you: Option<Group>,
    pub held: Option<Group>,
    pub on_others: Option<Group>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Group {
    pub count: u32,
    pub oldest: Wall,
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
    let (flight_too_large, blocked_tasks) = match reads {
        Some(reads) => (refusal(client, reads.working), refusal(client, reads.held).or(refusal(client, reads.waiting))),
        None => (None, None),
    };
    let blocked_too_large = root.pages().needs().project_too_large(client, project).or(blocked_tasks);
    let (working, held, waiting) = match reads {
        Some(reads) => {
            (tasks(root.client(), reads.working), tasks(root.client(), reads.held), tasks(root.client(), reads.waiting))
        }
        None => (None, None, None),
    };
    let flight = match working {
        Some(rows) if flight_too_large.is_none() => Some(flight(rows, root.pages().me(root.client()))),
        Some(_) | None => None,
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
    let blocked = if blocked_too_large.is_none()
        && (inbox.is_some() || !needs.is_empty() || held.is_some() || waiting.is_some() || needs_cut)
    {
        Some(blocked(&needs, held, waiting, needs_cut))
    } else {
        None
    };
    let today = match status {
        Status::Shown(status) => Some(today(status, now, root.zone_minutes())),
        Status::Unknown | Status::TooLarge(_) => None,
    };
    Tiles { flight, flight_too_large, blocked_too_large, blocked, today }
}

fn flight(tasks: &c::Tasks, me: Option<&c::Me>) -> Flight {
    let mut counts: Map<&[u8], u32> = Map::with_capacity(tasks.rows.len());
    let mut count = 0_u32;
    for row in &tasks.rows {
        let name = match &row.chip.executor {
            c::ChipExecutor::Agent { charter, scope } => match scope {
                Some(name) => name.as_ref(),
                None => charter_name(me, *charter),
            },
            c::ChipExecutor::Job { .. } => b"job",
            c::ChipExecutor::Procedure { .. } | c::ChipExecutor::Party { .. } | c::ChipExecutor::Role { .. } => {
                continue;
            }
        };
        count = count.checked_add(1).expect("working rows fit");
        if let Some(n) = counts.get_mut(name) {
            *n = n.checked_add(1).expect("working rows fit");
        } else {
            counts.insert(name, 1).expect("at most one name per row");
        }
    }
    let mut ranked = Set::with_capacity(counts.len());
    for (name, count) in &counts {
        ranked.insert((Reverse(*count), *name)).expect("one rank per name");
    }
    let take = if ranked.len() > 4 { 3 } else { ranked.len() };
    let mut names = List::with_capacity(take);
    let mut other = 0_u32;
    for (Reverse(count), name) in &ranked {
        if names.len() < take {
            names.push((Box::from(*name), *count)).expect("only the first names");
        } else {
            other = other.checked_add(*count).expect("working rows fit");
        }
    }
    Flight { count, more: tasks.more, names, other }
}

fn charter_name(me: Option<&c::Me>, charter: u32) -> &[u8] {
    if let Some(me) = me {
        for named in &me.charters {
            if named.number == charter && !named.name.is_empty() {
                return &named.name;
            }
        }
    }
    b"agent"
}

fn blocked(
    needs: &List<attention::Need>,
    held: Option<&c::Tasks>,
    waiting: Option<&c::Tasks>,
    needs_cut: bool,
) -> Blocked {
    let mut seen = Set::with_capacity(u32::MAX);
    let mut on_you = None;
    let mut held_group = None;
    let mut on_others = None;
    let mut more = needs_cut;
    for need in needs {
        for task in &need.tasks {
            include(&mut on_you, need.at, seen.insert(*task).expect("tasks fit"));
        }
    }
    if let Some(held) = held {
        more |= held.more;
        for row in &held.rows {
            if seen.insert(row.chip.task).expect("tasks fit") {
                include(&mut held_group, row.changed, true);
            }
        }
    }
    if let Some(waiting) = waiting {
        more |= waiting.more;
        for row in &waiting.rows {
            if let Some(wait) = &row.wait
                && let c::WaitKind::Party | c::WaitKind::Question | c::WaitKind::SignOff = wait.kind
                && seen.insert(row.chip.task).expect("tasks fit")
            {
                include(&mut on_others, wait.since, true);
            }
        }
    }
    Blocked { count: seen.len(), more, on_you, held: held_group, on_others }
}

fn include(group: &mut Option<Group>, at: Wall, new: bool) {
    let group = group.get_or_insert(Group { count: 0, oldest: at });
    if new {
        group.count = group.count.checked_add(1).expect("tasks fit");
    }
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
