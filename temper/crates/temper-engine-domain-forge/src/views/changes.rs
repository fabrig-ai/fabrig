//! A project's whole queues and retained titles (temper/docs/design/domain/forge/queues.md;
//! temper/docs/design/client/forge/records.md; temper/docs/design/client/forge/README.md, 3).
//! Landing targets use the adoption (temper/docs/design/domain/forge/adoption.md, 12).
use crate::landing_log::{RECENT_LANDINGS, recent_at};
use crate::parts::{self, ChangeFact};
use crate::{ChangeRow, Domain, LandingRed, Limits, SignOff, status::HomeQueue};
use alloc::boxed::Box;
use core::cmp::Reverse;
use skein_forge::api::{Commit, Repository};
use skein_lib::{List, Map, Set, Wall};
use temper_client_protocol_wire::v1::GoalClosing;
use temper_engine_domain_forge_change::{Ready, Way};
pub use temper_engine_domain_forge_vocabulary::views::changes::*;

const QUEUES: u32 = 32;
const BATCH_ROWS: u32 = 32;

type Branch = (Box<[u8]>, Box<[u8]>, Repository);
type Branches = Map<Branch, u64>;
type HistoryKey = ((Reverse<Wall>, Repository, Commit), u64);

// Keep only the best rows while counting all eligible rows, regardless of repository order.
struct RecentChanges {
    rows: Map<HistoryKey, ChangesLanded>,
    more: u32,
}

impl RecentChanges {
    fn new(bound: u32) -> Self {
        Self { rows: Map::with_capacity(bound), more: 0 }
    }

    fn add(
        &mut self,
        key: HistoryKey,
        title: &[u8],
        signs: &[SignOff],
        default_branch: bool,
        work: Option<&WorkLanding>,
    ) -> Option<()> {
        if self.rows.len() == self.rows.capacity() {
            self.more = self.more.checked_add(1)?;
            let Some((last, _)) = self.rows.last() else { return Some(()) };
            if key >= *last {
                return Some(());
            }
            let last = *last;
            self.rows.remove(&last);
        }
        let ((Reverse(at), _, commit), task) = key;
        self.rows
            .insert(
                key,
                ChangesLanded {
                    work: work.cloned(),
                    goal: None,
                    chat: None,
                    milestone: None,
                    signed: signed(signs),
                    task,
                    title: title.into(),
                    at,
                    commit,
                    default_branch,
                },
            )
            .ok()?;
        Some(())
    }

    fn into_rows(mut self) -> Option<Box<[ChangesLanded]>> {
        let mut rows = List::with_capacity(self.rows.len());
        for _ in 0..self.rows.len() {
            let (key, _) = self.rows.first()?;
            let key = *key;
            rows.push(self.rows.remove(&key)?).ok()?;
        }
        Some(rows.into_boxed())
    }
}

/// Mutually exclusive lists: a ready owner and a ready repair occupy one row each.
struct Members {
    repair: Option<u64>,
    owners: List<(Wall, u64)>,
    ready: List<Ready>,
}

impl Members {
    fn count(&self) -> Option<u32> {
        self.ready.len().checked_add(self.owners.len())?.checked_add(u32::from(self.repair.is_some()))
    }

    fn include_in(&self, home: &mut HomeQueue) {
        if let Some(task) = self.repair {
            home.insert(task, GoalClosing::Landing).expect("queue members fit");
        }
        for &(_, task) in &self.owners {
            home.insert(task, GoalClosing::Landing).expect("queue members fit");
        }
        for candidate in &self.ready {
            home.insert(candidate.task, GoalClosing::Landing).expect("queue members fit");
        }
    }

    fn ordered(self, now: Wall, limits: &Limits) -> Option<List<u64>> {
        let mut ordered = List::with_capacity(self.count()?);
        if let Some(repair) = self.repair {
            ordered.push(repair).ok()?;
        }
        let mut owners = Map::with_capacity(self.owners.len());
        for (since, task) in self.owners.into_boxed() {
            owners.insert((since, task), task).ok()?;
        }
        for (_, task) in &owners {
            ordered.push(*task).ok()?;
        }
        for candidate in &crate::public::order_ready(self.ready, self.repair, limits, now)? {
            ordered.push(candidate.task).ok()?;
        }
        Some(ordered)
    }
}

// Start with the visible groups, reserving their last slot for home when cut.
fn queue_order<'a>(branches: &'a Branches, home_branch: Option<(Repository, &[u8])>) -> List<(&'a Branch, u64)> {
    const RESERVED: u32 = QUEUES - 1;
    let mut home = None;
    if branches.len() > QUEUES && home_branch.is_some() {
        for (key @ (_, branch, repository), &task) in branches {
            if home_branch == Some((*repository, branch.as_ref())) {
                home = Some((key, task));
                break;
            }
        }
    }
    let mut ordered = List::with_capacity(branches.len());
    for (key, &task) in branches {
        if let Some(home @ (_, reserved)) = home {
            if task == reserved {
                continue;
            }
            if ordered.len() == RESERVED {
                ordered.push(home).expect("one slot per branch");
            }
        }
        ordered.push((key, task)).expect("one slot per branch");
    }
    ordered
}

impl Domain {
    pub(crate) fn changes_view(&self, project: u32, now: Wall, limits: &Limits) -> Option<ChangesView> {
        let branches = self.queue_branches(project, limits)?;
        let home_branch = self.changes_home(project);
        let ordered = queue_order(&branches, home_branch);
        let mut queues = List::with_capacity(branches.len().min(QUEUES));
        let mut left = limits.changes_rows;
        let mut more = 0_u32;
        for ((repository, branch, provider), task) in &ordered {
            let row = self.changes.get(task)?;
            if queues.len() == QUEUES {
                more = more.checked_add(self.branch_members(row, limits)?.count()?)?;
                continue;
            }
            let ordered = self.changes_order(row, now, limits)?;
            let waiting = ordered.len();
            let mut changes = List::with_capacity(left);
            for task in &ordered {
                if left == 0 {
                    break;
                }
                let row = self.changes.get(task)?;
                let checks_since =
                    if row.change.way == Way::Queue && changes.is_empty() { Some(row.change.since) } else { None };
                changes.push(queued_row(row, checks_since)).ok()?;
                left = left.checked_sub(1)?;
            }
            more = more.checked_add(waiting.checked_sub(changes.len())?)?;
            let (in_flight, batch) = match self.train_landing(row) {
                Some((landing, batch)) => (Some(landing), batch),
                None => (None, Box::default()),
            };
            queues
                .push(ChangesQueue {
                    waiting,
                    home: home_branch == Some((*provider, branch.as_ref())),
                    repository: repository.clone(),
                    branch: branch.clone(),
                    red: self.branch_red(row.repository, &row.base),
                    changes: changes.into_boxed(),
                    way: row.change.way,
                    in_flight,
                    batch,
                })
                .ok()?;
        }
        let mut view = ChangesView {
            catching_up: self.project_catching_up(project),
            project,
            landing: Box::default(),
            queues: queues.into_boxed(),
            more,
            landed: Box::new([]),
            landed_more: 0,
            landed_default: Box::new([]),
            landed_default_more: 0,
            landed_signoffs: None,
            attending: self.changes_attending(project, limits)?,
            attending_more: 0,
        };
        self.changes_history(&mut view, now, limits)?;
        Some(view)
    }

    fn changes_attending(&self, project: u32, limits: &Limits) -> Option<Box<[ChangesAttending]>> {
        let mut ordered = Map::with_capacity(limits.changes);
        for (task, row) in &self.changes {
            if self.repositories.get(&row.repository)?.project != project {
                continue;
            }
            let Some(fact) = crate::change_attention(row) else { continue };
            ordered.insert((fact.since(), *task), (row, fact)).ok()?;
        }
        let mut rows = List::with_capacity(ordered.len());
        for ((since, task), (row, fact)) in &ordered {
            let attention = match fact {
                ChangeFact::Held { since, cause } => parts::forge_held(*since, *cause),
                ChangeFact::Repairing { why, .. } => parts::repairing(why),
            };
            rows.push(ChangesAttending {
                task: *task,
                title: crate::text::fit(&row.title, crate::LOGGED_TITLE_BYTES, "…".as_bytes()),
                since: *since,
                attention,
            })
            .ok()?;
        }
        Some(rows.into_boxed())
    }

    // Match the repository and landing branch selected by `status`.
    fn changes_home(&self, project: u32) -> Option<(Repository, &[u8])> {
        for (_, adopted) in &self.repositories {
            if adopted.project == project && adopted.home {
                return Some((adopted.provider, &adopted.landing));
            }
        }
        None
    }

    fn queue_branches(&self, project: u32, limits: &Limits) -> Option<Branches> {
        let mut waiting = Set::with_capacity(limits.changes);
        for (_, row) in &self.changes {
            if self.repositories.get(&row.repository)?.project == project && crate::landing::waiting(self, row) {
                waiting.insert((row.repository, row.base.as_ref())).ok()?;
            }
        }
        let mut branches = Map::with_capacity(limits.changes);
        for (_, row) in &self.changes {
            let adopted = self.repositories.get(&row.repository)?;
            if adopted.project != project {
                continue;
            }
            if crate::panel::ready(row).is_some()
                || crate::domain::owns_turn(row)
                || (row.change.way == Way::Turn && waiting.contains(&(row.repository, row.base.as_ref())))
                || self.branch_red(row.repository, &row.base)
                || self.train_member(row).is_some()
            {
                let repository = match row.change.way {
                    Way::Turn => skein_lib::bytes::concat(&[&adopted.owner, b"/", &adopted.name]),
                    Way::Queue => self.repository_address(row)?,
                };
                branches.insert((repository, row.base.clone(), row.repository), row.task).ok()?;
            }
        }
        Some(branches)
    }

    /// Count all waiting rows; also retain the exact, uncut membership of the queue Home counts.
    pub(crate) fn queue_facts(&self, project: u32, limits: &Limits) -> Option<(u32, HomeQueue)> {
        let branches = self.queue_branches(project, limits)?;
        let home_branch = self.changes_home(project);
        let mut count = 0_u32;
        let mut home = HomeQueue::uncapped();
        let mut home_seen = false;
        for ((_, branch, repository), task) in &queue_order(&branches, home_branch) {
            let row = self.changes.get(task)?;
            let members = self.branch_members(row, limits)?;
            count = count.checked_add(members.count()?)?;
            if home_seen || home_branch != Some((*repository, branch.as_ref())) {
                continue;
            }
            home_seen = true;
            members.include_in(&mut home);
            if let Some((landing, _)) = self.train_member(row) {
                for member in &landing.landing.members {
                    if member.left.is_none() {
                        home.insert(member.change, GoalClosing::Landing).ok()?;
                    }
                }
            }
        }
        if let Some((repository, base)) = home_branch {
            // An update can also conflict before the change has ever become ready.
            for (task, row) in &self.changes {
                if row.repository == repository
                    && row.base.as_ref() == base
                    && row.change.ready_since.is_some()
                    && !row.frozen()
                    && let temper_engine_domain_forge_change::State::Resolving { .. } = row.change.state
                    && !home.contains_key(task)
                {
                    home.insert(*task, GoalClosing::Resolving).ok()?;
                }
            }
        }
        Some((count, home))
    }

    fn project_catching_up(&self, project: u32) -> Option<crate::CatchingUp> {
        let mut forge = None;
        for (repository, adopted) in &self.repositories {
            if adopted.project == project && (forge.is_none() || adopted.home) {
                forge = Some(repository.forge);
                if adopted.home {
                    break;
                }
            }
        }
        self.catching_up(forge?)
    }

    fn train_landing(&self, change: &ChangeRow) -> Option<(TrainLanding, Box<[ChangesQueued]>)> {
        let (row, first) = self.train_member(change)?;
        let mut members = 0_u16;
        let mut batch = List::with_capacity(BATCH_ROWS);
        for member in &row.landing.members {
            if member.left.is_some() {
                continue;
            }
            members = members.checked_add(1)?;
            if member.change != first.task
                && batch.len() < BATCH_ROWS
                && let Some(change) = self.changes.get(&member.change)
            {
                batch.push(queued_row(change, None)).ok()?;
            }
        }
        let landing = TrainLanding {
            members,
            since: row.step_since.unwrap_or(Wall::EPOCH),
            goal: None,
            chat: None,
            milestone: None,
            task: row.landing.task,
            member: first.task,
            round: row.landing.preparation,
            step: super::landing_step(self, &row.landing),
            probe: super::landing_probe(self, &row.landing),
            title: crate::text::fit(&first.title, crate::LOGGED_TITLE_BYTES, "…".as_bytes()),
            ready_since: ready_since(first),
        };
        Some((landing, batch.into_boxed()))
    }

    fn train_member(&self, change: &ChangeRow) -> Option<(&crate::LandingRow, &ChangeRow)> {
        if change.change.way != Way::Turn {
            return None;
        }
        for (_, row) in &self.landing.rows {
            if row.landing.round.branch.is_empty()
                || super::is_ended(&row.landing.phase)
                || row.landing.branch != change.base
            {
                continue;
            }
            for member in &row.landing.members {
                if member.left.is_none()
                    && member.repository.forge == change.repository.forge
                    && member.repository.repository == change.repository.repository
                    && let Some(first) = self.changes.get(&member.change)
                {
                    return Some((row, first));
                }
            }
        }
        None
    }
    fn changes_history(&self, view: &mut ChangesView, now: Wall, limits: &Limits) -> Option<()> {
        let mut landed = RecentChanges::new(limits.changes_landed);
        let mut main = RecentChanges::new(limits.changes_landed_default);
        // Team reads the verification log's main rows, independently of the recent capture and its age cut.
        let mut signoffs = Map::with_capacity(limits.changes_landed);
        let mut signoff_count = 0_u32;
        let mut newest = None;
        let mut landing: Box<[u8]> = Box::default();
        for (repository, log) in &self.landing_logs {
            let adopted = self.repositories.get(repository)?;
            if adopted.project != view.project {
                continue;
            }
            let mut captured = Set::with_capacity(RECENT_LANDINGS);
            if let Some(recent) = &log.recent_main
                && recent.branch == adopted.landing
            {
                for change in &recent.changes {
                    if captured.insert((change.commit, change.task)).ok()? && recent_at(change.at, now) {
                        main.add(
                            ((Reverse(change.at), *repository, change.commit), change.task),
                            &change.title,
                            &change.signed,
                            true,
                            change.work.as_ref(),
                        )?;
                    }
                }
            }
            for logged in &log.landings {
                let key = (Reverse(logged.at), *repository, logged.commit);
                let default_branch = logged.branch == adopted.landing;
                let first = match newest {
                    Some(previous) => key < previous,
                    None => true,
                };
                if default_branch && first {
                    newest = Some(key);
                    landing.clone_from(&logged.branch);
                }
                for change in &logged.changes {
                    landed.add(
                        (key, change.task),
                        &change.title,
                        &change.signed,
                        default_branch,
                        change.work.as_ref(),
                    )?;
                    if default_branch {
                        if recent_at(logged.at, now) && !captured.contains(&(logged.commit, change.task)) {
                            main.add((key, change.task), &change.title, &change.signed, true, change.work.as_ref())?;
                        }
                        signoff_count = signoff_count.checked_add(1)?;
                        let key = (key, change.task);
                        if signoffs.len() == signoffs.capacity() {
                            let Some((last, _)) = signoffs.last() else { continue };
                            if key >= *last {
                                continue;
                            }
                            let last = *last;
                            signoffs.remove(&last);
                        }
                        signoffs.insert(key, change.signed.as_ref()).ok()?;
                    }
                }
            }
        }
        if newest.is_none() {
            for (_, repository) in &self.repositories {
                if repository.project == view.project && (landing.is_empty() || repository.home) {
                    landing.clone_from(&repository.landing);
                    if repository.home {
                        break;
                    }
                }
            }
        }
        view.landing = landing;
        view.landed_more = landed.more;
        view.landed = landed.into_rows()?;
        view.landed_default_more = main.more;
        view.landed_default = main.into_rows()?;
        let mut rows = List::with_capacity(signoffs.len());
        for (((Reverse(at), _, _), task), signs) in &signoffs {
            let mut parties = List::with_capacity(u32::try_from(crate::SIGN_OFFS).ok()?);
            for sign in *signs {
                parties.push(sign.person).ok()?;
            }
            rows.push(ChangesSignOff { task: *task, at: *at, signed: parties.into_boxed() }).ok()?;
        }
        view.landed_signoffs =
            Some(ChangesSignOffHistory { more: signoff_count.checked_sub(rows.len())?, rows: rows.into_boxed() });
        Some(())
    }

    pub(crate) fn changes_order(&self, row: &ChangeRow, now: Wall, limits: &Limits) -> Option<List<u64>> {
        self.branch_members(row, limits)?.ordered(now, limits)
    }

    fn branch_members(&self, row: &ChangeRow, limits: &Limits) -> Option<Members> {
        if row.change.way == Way::Turn {
            return Some(Members {
                repair: None,
                owners: List::with_capacity(0),
                ready: List::from_boxed(self.waiting_changes(row.repository, &row.base)),
            });
        }
        let (candidates, repair) = crate::domain::queue_ready(self, row, limits);
        let mut owners = List::with_capacity(limits.changes);
        for (_, other) in &self.changes {
            if other.repository == row.repository
                && other.base == row.base
                && Some(other.task) != repair
                && self.shown_owner(other, repair)
            {
                owners.push((ready_since(other), other.task)).ok()?;
            }
        }
        let mut ready = List::with_capacity(candidates.len());
        for candidate in candidates.into_boxed() {
            if Some(candidate.task) != repair && !self.shown_owner(self.changes.get(&candidate.task)?, repair) {
                ready.push(candidate).ok()?;
            }
        }
        Some(Members { repair, owners, ready })
    }

    fn shown_owner(&self, row: &ChangeRow, repair: Option<u64>) -> bool {
        crate::domain::owns_turn(row)
            && (crate::panel::ready(row).is_none() || repair.is_none())
            && (!crate::domain::in_queue(&row.change.state) || !self.approval_short(row))
    }

    pub(crate) fn branch_red(&self, repository: Repository, base: &[u8]) -> bool {
        for (_, change) in &self.changes {
            if change.repository == repository
                && change.base.as_ref() == base
                && change.base_repair
                && !change.terminal()
            {
                return true;
            }
        }
        for ((held, commit), verification) in &self.verifications {
            if *held != repository {
                continue;
            }
            for task in &verification.changes {
                if let Some(change) = self.changes.get(task)
                    && change.base.as_ref() == base
                    && self.landing_red(*held, commit, base) == LandingRed::Red
                {
                    return true;
                }
            }
        }
        false
    }
}
pub(crate) fn signed(signs: &[SignOff]) -> Box<[ChangesSigned]> {
    let mut rows = List::with_capacity(u32::try_from(signs.len()).expect("bounded sign-offs"));
    for sign in signs {
        rows.push(ChangesSigned { person: sign.person, head: sign.head, at: sign.at, name: None })
            .expect("one document sign-off per logged sign-off");
    }
    rows.into_boxed()
}

fn queued_row(row: &ChangeRow, checks_since: Option<Wall>) -> ChangesQueued {
    ChangesQueued {
        goal: None,
        chat: None,
        milestone: None,
        task: row.task,
        title: crate::text::fit(&row.title, crate::LOGGED_TITLE_BYTES, "…".as_bytes()),
        ready_since: match crate::panel::ready(row) {
            Some(ready) => ready.since,
            None => ready_since(row),
        },
        checks_since,
    }
}

fn ready_since(row: &ChangeRow) -> Wall {
    use temper_engine_domain_forge_change::State;
    match row.change.state {
        State::Queued { ready_since, .. }
        | State::First { ready_since, .. }
        | State::Updating { ready_since, .. }
        | State::Ready { ready_since, .. }
        | State::Preparing { ready_since, .. } => ready_since,
        State::Taking { .. }
        | State::Producing { .. }
        | State::Opening { .. }
        | State::Recreating { .. }
        | State::Reopening { .. }
        | State::Checking { .. }
        | State::Judging { .. }
        | State::Gating { .. }
        | State::CancellingGates { .. }
        | State::WaitingProducer { .. }
        | State::Resolving { .. }
        | State::WaitingCopy { .. }
        | State::Repairing { .. }
        | State::Landing { .. }
        | State::Landed { .. }
        | State::NoChange { .. }
        | State::Ended
        | State::Held { .. }
        | State::Red { .. }
        | State::Cleared { .. }
        | State::Uncleared { .. } => row.change.ready_since.unwrap_or(row.change.since),
    }
}
