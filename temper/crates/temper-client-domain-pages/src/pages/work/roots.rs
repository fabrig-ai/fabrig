//! The complete live way-root list and its folded rows (temper/docs/design/client/pages/work.md, 1).
use super::{
    Progress,
    history::{self, History},
    is_change, is_piece,
    row::{self, Doing},
    state::WorkState,
};
use crate::pages::{Limits, Request, Root, attention, changes, handle, live_tasks::LiveList, project_ways, unwatch};
use alloc::boxed::Box;
use core::cmp::Reverse;
use jig_client::{Client, Event, Handle, State, Told, TooLarge, Watchable, contract as c};
use skein_lib::{List, Map, Queue, bytes::copy_of};
use temper_client_domain_forge::parts;
use temper_client_protocol_wire::{CHANGE_PART, WORK_PART, v1 as w};

#[derive(Debug)]
pub(in crate::pages) struct Roots {
    project: u32,
    handle: Handle,
    pub(in crate::pages) list: LiveList,
    parts: Map<u64, RootParts>,
    ended: Option<history::Read>,
}

#[derive(Debug)]
struct RootParts {
    work: Option<w::WorkPart>,
    change: Option<w::ChangePart>,
}

/// The same project work-roots group on the live watch and ended read.
pub(super) fn query(project: u32) -> c::TaskQuery {
    c::TaskQuery {
        project: Some(project),
        requester: None,
        root: None,
        parent: None,
        label: None,
        phase: None,
        executor: None,
        tracked: None,
        work_roots: true,
        order: c::QueryOrder::Number,
        parts: List::uncapped(),
    }
}

impl Roots {
    pub(in crate::pages) fn open(project: u32, limits: &Limits, next: &mut u64, out: &mut Queue<Request>) -> Self {
        let handle = handle(next);
        let query = c::TaskQuery {
            parts: List::from_boxed(Box::new([parts::asks(WORK_PART), parts::asks(CHANGE_PART)])),
            ..query(project)
        };
        out.push(Request::Client(Event::Watch {
            handle,
            subject: Watchable::Jig(c::Subject::Tasks { query: query.clone(), window: limits.client.domain.rows }),
        }));
        Self { project, handle, list: LiveList::new(Some(query)), parts: Map::uncapped(), ended: None }
    }

    pub(in crate::pages) fn leave(mut self, out: &mut Queue<Request>) {
        self.close_history(out);
        self.list.leave(out);
        unwatch(self.handle, out);
    }

    pub(in crate::pages) fn open_history(&mut self, client: &Client, next: &mut u64, out: &mut Queue<Request>) {
        if self.ended.is_none() {
            let mut read = history::Read::open(self.project, next, out);
            read.changed(client, self.handle, out);
            self.ended = Some(read);
        }
    }

    pub(in crate::pages) fn close_history(&mut self, out: &mut Queue<Request>) {
        if let Some(read) = self.ended.take() {
            read.leave(out);
        }
    }

    pub(in crate::pages) fn more_ended(&mut self, project: u32, out: &mut Queue<Request>) {
        if self.project == project
            && let Some(read) = &mut self.ended
        {
            read.more(out);
        }
    }

    pub(in crate::pages) fn history(&self, client: &Client, ways: &project_ways::ProjectWays) -> Option<History> {
        history::project_history(self.ended.as_ref()?, client, self, ways)
    }

    pub(in crate::pages) fn told(&mut self, client: &Client, told: &Told, out: &mut Queue<Request>) -> bool {
        if let Some(read) = &mut self.ended
            && read.told(told, out)
        {
            return true;
        }
        match *told {
            Told::Changed { handle } if handle == self.handle => {
                self.list.changed(client, handle, out);
                if let Some(read) = &mut self.ended {
                    read.changed(client, handle, out);
                }
            }
            Told::Ended { handle, .. } if handle == self.handle => self.list.end(out),
            Told::Changed { .. }
            | Told::Ended { .. }
            | Told::Page { .. }
            | Told::Link { .. }
            | Told::Pending { .. }
            | Told::Answered { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. }
            | Told::Text { .. } => return false,
        }
        true
    }

    pub(in crate::pages) fn retain_parts(&mut self) {
        if !self.list.take_reprojection() || self.list.ended() {
            return;
        }
        let Some(rows) = self.list.held() else { return };
        let mut kept = Map::with_capacity(rows.len());
        for row in rows {
            if !self.is_root(row) {
                continue;
            }
            let task = row.chip.task;
            let previous = self.parts.remove(&task).unwrap_or(RootParts { work: None, change: None });
            let work = parts::work(row).or(previous.work);
            let change = parts::work_change(row).or(previous.change);
            if work.is_some() || change.is_some() {
                kept.insert(task, RootParts { work, change }).expect("one pair of parts per live piece");
            }
        }
        self.parts = kept;
    }

    pub(in crate::pages) fn lines(&self, client: &Client) -> &[c::TaskLine] {
        if self.list.ended() { &[] } else { self.list.lines(client, self.handle) }
    }

    pub(in crate::pages) const fn project(&self) -> u32 {
        self.project
    }

    pub(in crate::pages) fn usable(&self, client: &Client) -> bool {
        !self.list.ended() && self.list.rows(client, self.handle).is_some()
    }

    pub(in crate::pages) fn is_root(&self, row: &c::TaskLine) -> bool {
        row.project == self.project
            && !crate::pages::chats::ended(&row.chip)
            && is_piece(row.chip.task, row.work, row.recipes.is_some(), row.flags.conversation)
    }

    pub(in crate::pages) fn too_large(&self, client: &Client) -> Option<TooLarge> {
        client.document(self.handle)?.too_large
    }
}

/// The same live piece, whether it is a line on Work or counted on Home.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub task: u64,
    pub way: Box<[u8]>,
    /// One-based offer position; zero for a way no longer offered.
    pub place: u32,
    pub title: Box<[u8]>,
    pub source_chat: Option<Box<[u8]>>,
    pub state: WorkState,
    /// A step only replaces the moving word, not the Work tile's classification.
    pub doing: Option<Doing>,
    /// The way's word where it replaces the moving word or the change's step.
    pub word: Option<Box<[u8]>>,
    pub reds_owed: u32,
    pub is_change: bool,
    /// Whether the way tag can open its direct tasks, even without a bar.
    pub has_direct_tasks: bool,
    pub progress: Option<Progress>,
}

#[derive(Debug)]
pub struct Flight {
    pub pieces: List<Piece>,
    /// Refusals and failures answer the page, but don't establish zeros on Home.
    pub usable: bool,
}

/// The Work-specific list refusals, beside the page's changes refusal.
#[must_use]
pub fn flight_refusals(root: &dyn Root, project: u32) -> [Option<TooLarge>; 3] {
    let pages = root.pages();
    let client = root.client();
    [
        match &pages.work_roots {
            Some(roots) => roots.too_large(client),
            None => None,
        },
        match pages.project_ways() {
            Some(ways) => ways.too_large(client),
            None => None,
        },
        pages.needs().project_too_large(client, project),
    ]
}

/// Project the complete root list in attention order, without opening any rows.
#[must_use]
pub fn flight(root: &dyn Root, project: u32) -> Option<Flight> {
    let pages = root.pages();
    if pages.project() != Some(project) {
        return None;
    }
    project_flight(root, project, pages.work_roots.as_ref()?, pages.project_ways()?, pages.changes()?, None)
}

/// Place either Work's whole list or the reader's pieces on Brief, using the
/// same foreground project needs and each surface's own work reads.
pub(in crate::pages) fn project_flight(
    root: &dyn Root,
    project: u32,
    roots: &Roots,
    ways: &project_ways::ProjectWays,
    changes: &changes::Changes,
    person: Option<u64>,
) -> Option<Flight> {
    let client = root.client();
    let needs = root.pages().needs();
    let watch = needs.project.as_ref()?;
    if roots.project != project || changes.project != project || watch.number != project || !roots.list.settled() {
        return None;
    }
    let ways_refused = ways.too_large(client).is_some();
    let changes_refused = changes.too_large(client).is_some();
    let needs_refused = needs.project_too_large(client, project).is_some();
    let needs_usable = !watch.ended
        && !needs_refused
        && watch.latest(client).is_some()
        && match client.document(watch.handle) {
            Some(document) => document.state != State::Ended,
            None => false,
        };
    if (!needs_usable && !watch.ended && !needs_refused)
        || (ways.state() == &project_ways::State::Loading && !ways_refused)
        || !changes_answered(changes.state(), changes_refused)
    {
        return None;
    }
    let panel = match changes.state() {
        changes::State::Shown(panel) if !changes_refused => Some(panel.as_ref()),
        changes::State::Loading | changes::State::Shown(_) | changes::State::Ended => None,
    };
    let offered = if ways_refused { &[] } else { ways.offered() };
    let usable = roots.usable(client) && needs_usable && !ways_refused && matches_ways(ways.state()) && panel.is_some();
    Some(Flight { pieces: pieces(root, roots, project, offered, panel, person), usable })
}

const fn matches_ways(state: &project_ways::State) -> bool {
    match state {
        project_ways::State::Shown(_) => true,
        project_ways::State::Loading | project_ways::State::Ended => false,
    }
}

const fn changes_answered(state: &changes::State, refused: bool) -> bool {
    match state {
        changes::State::Loading => refused,
        changes::State::Shown(_) | changes::State::Ended => true,
    }
}

fn pieces(
    root: &dyn Root,
    roots: &Roots,
    project: u32,
    offered: &[w::WayRow],
    panel: Option<&w::ChangesPanel>,
    person: Option<u64>,
) -> List<Piece> {
    let rows = roots.lines(root.client());
    let needs = attention::needs(root, project);
    let mut ranked = Map::with_capacity(u32::try_from(rows.len()).expect("live rows fit"));
    for line in rows {
        if !roots.is_root(line) {
            continue;
        }
        let Some(recipes) = &line.recipes else { continue };
        let task = line.chip.task;
        let (part, change) = match roots.parts.get(&task) {
            Some(parts) => (parts.work.as_ref(), parts.change.as_ref()),
            None => (None, None),
        };
        let source_chat = match part {
            Some(part) => part.source_chat.as_ref(),
            None => None,
        };
        if let Some(person) = person
            && line.requester != c::Requester::Person(person)
            && source_chat.is_none()
        {
            continue;
        }
        let (queued, attending) = queue(panel, task);
        let (state, rank) = super::state::piece(line, part, attention::waits(&needs, task), queued, attending);
        let (doing, word) = if state == WorkState::Moving {
            let doing = row::doing(&line.chip, change);
            let word = match row::word(doing, change) {
                Some(word) => Some(copy_of(word)),
                None => None,
            };
            (doing, word)
        } else {
            (None, None)
        };
        let reds_owed = match part {
            Some(part) => part.reds_owed,
            None => 0,
        };
        let is_change = is_change(&line.chip);
        let piece = Piece {
            task,
            way: recipes.name.clone(),
            place: project_ways::place(offered, &recipes.name),
            title: copy_of(line.chip.title.bytes()),
            source_chat: source_chat.cloned(),
            state,
            doing,
            word,
            reds_owed,
            is_change,
            has_direct_tasks: line.delegates_total > 0,
            progress: if is_change { None } else { progress(line.ordinary_delegates) },
        };
        ranked.insert((rank, Reverse(task)), piece).expect("one rank per piece");
    }
    let mut pieces = List::with_capacity(ranked.len());
    while let Some((&key, _)) = ranked.first() {
        pieces.push(ranked.remove(&key).expect("ranked piece is held")).expect("one line per piece");
    }
    pieces
}

fn queue(panel: Option<&w::ChangesPanel>, task: u64) -> (bool, Option<&w::Attention>) {
    let Some(panel) = panel else { return (false, None) };
    let mut queued = false;
    for queue in &panel.queues {
        if let Some(turn) = &queue.in_flight
            && turn.member == task
        {
            queued = true;
            break;
        }
        for row in &queue.changes {
            queued |= row.task == task;
        }
    }
    for row in &panel.attending {
        if row.task == task {
            return (queued, Some(&row.attention));
        }
    }
    (queued, None)
}

fn progress(tally: c::OrdinaryDelegates) -> Option<Progress> {
    let c::OrdinaryDelegates { total, done, running, waiting } = tally;
    if total == 0 {
        return None;
    }
    let done = done.min(total);
    let live = running.min(total.saturating_sub(done));
    let waiting = waiting.min(total.saturating_sub(done).saturating_sub(live));
    Some(Progress { total, done, live, waiting })
}
