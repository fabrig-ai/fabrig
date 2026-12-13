//! A copy's two refs share a base and an idle bound (temper/docs/design/domain/copies/README.md, 2 and 5).
use super::{Domain, Env, Key, Limits, Name, Request, Stored, emit, goal_branch};
use crate::items::{Item, Start, branch_bytes};
use crate::workspace::CopyCheckout;
use crate::{
    COPY_EXIT_LIMIT, COPY_OFFER_HISTORY, CopyChangeView, CopyDue, CopyExitOffer, CopyLanding, CopyOffer,
    CopyOfferState, CopyOfferView, CopyPush, CopyPushFailure, CopyPushReason, CopyRecord, CopyRepair, CopySave,
    CopyState, CopyTurn, CopyView, CopyWork, CopyWrite, OfferExit, OlderOffer, Sender, What, Writer,
};
use alloc::boxed::Box;
use jig_domain_contract::{Up, requests, resources};
use skein_forge::api::{Commit, Repository};
use skein_lib::{Duration, List, Map, Queue, Wall, bytes};

pub(super) fn is_copy(d: &Domain, name: &Name) -> bool {
    identity(d, name).is_some()
}

fn identity(d: &Domain, name: &Name) -> Option<(u64, u64)> {
    Some(project_identity(d, name)?.1)
}

fn project_identity(d: &Domain, name: &Name) -> Option<(u32, (u64, u64))> {
    let repository = d.repository(Repository { forge: name.forge, repository: name.repository })?;
    Some((repository.project, crate::items::copy_branch(name, &repository.prefix)?))
}

/// Copy write holdings are the two named refs owned by the same chat.
pub(super) fn idle_project(d: &Domain, name: &Name, task: u64) -> Option<u32> {
    let (project, (_, owner)) = project_identity(d, name)?;
    if task != owner {
        return None;
    }
    Some(project)
}

pub(super) fn set_idle_bound(d: &Domain, project: u32, task: u64, resource: resources::Name, out: &mut Queue<Request>) {
    emit(
        out,
        Request::Up(Up::Resources(resources::Up::IdleBound {
            task,
            resource,
            bound: Some(d.copy_idle_bound(project)),
        })),
    );
}

impl Domain {
    /// The bound to name with each of a copy's write holdings.
    #[must_use]
    pub fn copy_idle_bound(&self, project: u32) -> resources::IdleBound {
        resources::IdleBound {
            span: Duration::from_secs(u64::from(self.copy_idle_ask_seconds(project))),
            words: bytes::copy_of(b"release it to keep it, or cancel it to close it."),
        }
    }

    /// Use jig's standing-hold notices, not the phase or a forge copy row.
    pub(crate) fn refresh_copy_idle_bounds(
        &self,
        limits: &Limits,
        before: Option<&Map<u32, u32>>,
        out: &mut Queue<Request>,
    ) {
        for (resource, &task) in &self.task_facts.holders {
            let Some(name) = crate::routing::forge_name(resource.connector, resource, limits.name_bytes) else {
                continue;
            };
            let Some(project) = idle_project(self, &name, task) else { continue };
            if let Some(before) = before {
                let Some(&seconds) = before.get(&project) else { continue };
                if self.copy_idle_ask_seconds(project) == seconds {
                    continue;
                }
            }
            set_idle_bound(self, project, task, resource.clone(), out);
        }
    }

    /// The holder's base, kept from the first landing tip read until release.
    #[must_use]
    pub fn copy(&self, task: u64) -> Option<&CopyRecord> {
        self.copies.get(&task)
    }

    /// The chat whose own landing change this is (domain/copies/README.md, 6).
    #[must_use]
    pub fn linked_copy(&self, task: u64) -> Option<u64> {
        let holder = super::handed_holder(self, self.change(task)?)?;
        let link = self.copy(holder)?.change?;
        (link.task == task).then_some(holder)
    }

    /// Retained copies in task order, for the root to join to live requesters.
    #[must_use]
    pub fn copy_tasks(&self) -> Box<[u64]> {
        let mut tasks = List::with_capacity(self.copies.len());
        for (task, _) in &self.copies {
            tasks.push(*task).expect("retained copy count");
        }
        tasks.into_boxed()
    }

    /// The base a delivery checked against, including a rewind awaiting readback.
    #[must_use]
    pub fn copy_offer_base(&self, task: u64, attempt: u64) -> Option<Commit> {
        let row = self.copy(task)?;
        Some(checked_base(self, row, Sender::Attempt { task, attempt }))
    }

    /// Whether this destination is a copy's offer ref, rather than its saved tree.
    #[must_use]
    pub fn is_copy_offer(&self, name: &Name) -> bool {
        offer_ref(name) && is_copy(self, name)
    }

    /// Project the forge facts of a copy, with scope and the task tree supplied by the root.
    #[must_use]
    pub fn copy_view(&self, row: &CopyRecord, project: u32, root: u64, name_bytes: u32) -> Option<CopyView> {
        let repository = self.repository_tag(project, row.repository)?;
        let branch = crate::routing::tree_branch(&repository, root, b'p', row.task, None, name_bytes)?;
        let applying_repair = super::copy_repair::applying(self, row);
        let mut offers = List::with_capacity(COPY_EXIT_LIMIT);
        for entry in &row.offers {
            if let Some(offer) = offer_view(&entry.offer, entry.saves_after, applying_repair) {
                offers.push(offer).expect("bounded exits");
            }
        }
        Some(CopyView {
            branch,
            head: row.copy_head,
            base: row.base,
            saved: match &row.saved {
                Some(save) => Some(save.view()),
                None => None,
            },
            conflicts: row.conflicts.clone(),
            offer: match &row.offer {
                Some(offer) => offer_view(offer, row.saves_after, applying_repair),
                None => None,
            },
            offers: offers.into_boxed(),
            change: match row.change {
                Some(change) => Some(CopyChangeView {
                    task: change.task,
                    state: if change.landed { b"landed".as_slice() } else { b"landing" }.into(),
                    applying_repair,
                }),
                None => None,
            },
            asks: Box::new([]),
            state: CopyState::Paused,
            exits: Box::default(),
            started: Box::default(),
            attended: false,
            sent_files: super::sent_files::view(self, row),
            handed_files: super::handed_files::lines(self, row.task),
            repair_holding: match &row.repair_holding {
                Some(holding) => holding.view(),
                None => None,
            },
        })
    }

    /// Neither a partly made pair nor a pair still being taken can start a run.
    #[must_use]
    pub fn copy_waiting(&self, task: u64) -> bool {
        let mut confirmed = 0_u32;
        for (name, hold) in &self.holds {
            if hold.task != task || !is_copy(self, name) {
                continue;
            }
            if !known_head(self, name, task) || goal_branch::waiting(self, name) || hold.writer.is_some() {
                // The last turn's fresh branch reads settle its heads before the next lease is issued.
                return true;
            }
            confirmed = confirmed.saturating_add(1);
        }
        confirmed == 1
    }
}

pub(super) fn offer_title(offer: &CopyOffer) -> Box<[u8]> {
    let title = bytes::utf8_replaced(&offer.title);
    let mut end = title.len();
    let mut characters = 0_u8;
    // UTF-8 continuation bytes do not begin a character.
    for (offset, &byte) in title.iter().enumerate() {
        if byte & 0xc0 == 0x80 {
            continue;
        }
        if characters == 60 {
            end = offset;
            break;
        }
        characters = characters.saturating_add(1);
    }
    bytes::copy_of(title.get(..end).expect("title's character boundary"))
}

fn offer_view(offer: &CopyOffer, saves_after: u32, applying: Option<u32>) -> Option<CopyOfferView> {
    if applying == Some(offer.number) || offer.state != CopyOfferState::Standing {
        return None;
    }
    let way = offer.way.as_ref()?;
    Some(CopyOfferView {
        goals: offer.goals.clone(),
        number: offer.number,
        commit: offer.commit,
        documents: offer.documents,
        title: offer_title(offer),
        saves_after,
        prompt: if offer.prompt.is_empty() { None } else { Some(offer.prompt.clone()) },
        way: Some(way.clone()),
    })
}

pub(super) fn known_head(d: &Domain, name: &Name, task: u64) -> bool {
    let Some(row) = d.copy(task) else { return false };
    let Some(writes) = d.writes.get(name) else { return false };
    row.repository == crate::tag(name.forge, name.repository) && writes.head == Some(head(row, name))
}

// Serialize the takings, not just their writes: only one can go looking for the base.
pub(super) fn can_start(d: &Domain, name: &Name, task: u64) -> bool {
    let Some((root, owner)) = identity(d, name) else { return false };
    if owner != task || d.releases.contains_key(&task) || known_head(d, name, task) {
        return false;
    }
    for (other, hold) in &d.holds {
        if other != name
            && hold.task == task
            && identity(d, other) == Some((root, owner))
            && goal_branch::waiting(d, other)
        {
            return false;
        }
    }
    true
}

pub(super) fn keep_base(
    d: &mut Domain,
    task: u64,
    repository: Repository,
    base: Commit,
    out: &mut Queue<Request>,
) -> bool {
    if d.copy(task).is_some() {
        return true;
    }
    let row = CopyRecord::new(task, crate::tag(repository.forge, repository.repository), base);
    if d.copies.insert(task, row.clone()).is_err() {
        return false;
    }
    emit(out, Request::Save { release: None, read_afresh: None, record: Stored::Copy(Box::new(row)) });
    marked(task, out);
    true
}

pub(super) fn advance(d: &mut Domain, env: &Env<Limits>, task: u64, out: &mut Queue<Request>) {
    if d.copy(task).is_none() {
        return;
    }
    for (name, hold) in &d.holds {
        if hold.task == task && can_start(d, name, task) {
            goal_branch::start(d, env, name.clone(), None, out);
            return;
        }
    }
}

pub(super) fn end_reads(d: &mut Domain, task: u64) {
    let mut owners = List::with_capacity(d.makings.len());
    for (owner, making) in &d.makings {
        if making.task == task && is_copy(d, &making.name) {
            owners.push(*owner).expect("one owner per making");
        }
    }
    if owners.is_empty() {
        return;
    }
    for owner in owners.into_boxed() {
        goal_branch::drop_making(d, owner);
        super::outage::forget_read(d, owner);
    }
    d.read_line.wake();
}

pub(super) fn released(d: &mut Domain, env: &Env<Limits>, task: u64, out: &mut Queue<Request>) {
    super::handed_files::closed(d, task, out);
    super::copy_holdings::closing_chat(d, task, out);
    super::sent_files::close(d, task, out);
    if let Some(copy) = d.copies.remove(&task) {
        for start in &copy.milestones {
            assert_eq!(
                d.milestone_keys.remove(&(start.person, start.key)),
                Some((task, start.offer)),
                "a departing copy owned this accept key"
            );
            free_milestone_key(start, out);
        }
        if let Some(linked) = copy.change
            && !linked.landed
        {
            super::copy_repair::surrender(d, env, linked.task, task, out);
        }
        let was_leased = d.attendance.forget(task);
        if was_leased || copy_has_standing(&copy) {
            mark_offers(out);
        }
        emit(out, Request::Erase { key: Key::Copy(task) });
        marked(task, out);
    }
}

pub(super) fn offer_ref(name: &Name) -> bool {
    match &name.what {
        What::Branch(parts) => match parts.last() {
            Some(part) => part.starts_with(b"o"),
            None => false,
        },
        What::Repository | What::Pull(_) | What::Issue(_) => false,
    }
}

fn head(copy: &CopyRecord, name: &Name) -> Commit {
    if offer_ref(name) { copy.offer_head } else { copy.copy_head }
}

impl Domain {
    pub(crate) fn copy_item(&self, task: u64, home: &crate::Repository, copy: &CopyRecord) -> Option<Item> {
        if self.copy_waiting(task) || !home.kinds.push {
            return None;
        }
        let mut push = None;
        let mut offer = None;
        for (name, hold) in &self.holds {
            if hold.task != task || crate::tag(name.forge, name.repository) != copy.repository || !is_copy(self, name) {
                continue;
            }
            if hold.drift.is_some() {
                return None;
            }
            if offer_ref(name) {
                offer = branch_bytes(name);
            } else {
                push = branch_bytes(name);
            }
        }
        let (push, offer) = (push?, offer?);
        let start = match copy.due {
            Some(CopyDue::Replay { from, onto }) => Start::Replay { branch: push.clone(), from, onto },
            Some(CopyDue::Repair { head, .. }) => Start::Merge { branch: push.clone(), base: head },
            None => Start::Commit(copy.copy_head),
        };
        let mut item = self.prepare_item(home.provider, push, copy.copy_head, task)?;
        item.bytes = item
            .bytes
            .checked_add(u64::try_from(size_of::<CopyCheckout>()).ok()?)?
            .checked_add(skein_lib::len_u64(offer.len()))?;
        if let Start::Replay { branch, .. } | Start::Merge { branch, .. } = &start {
            item.bytes = item.bytes.checked_add(skein_lib::len_u64(branch.len()))?;
        }
        item.start = start;
        item.delivers = true;
        item.copy = Some(Box::new(CopyCheckout {
            copy_head: copy.copy_head,
            offer,
            offer_head: copy.offer_head,
            due: copy.due,
        }));
        item.pin = Some(copy.base);
        Some(item)
    }
}

impl Domain {
    /// Number a line even if jig has no room to hold it. The count is not a copy view change.
    pub fn number_work_line(&mut self, task: u64, out: &mut Queue<Request>) -> Option<u64> {
        let row = self.copies.get_mut(&task)?;
        let number = row.work_lines.checked_add(1)?;
        row.work_lines = number;
        emit(out, Request::Save { release: None, read_afresh: None, record: Stored::Copy(Box::new(row.clone())) });
        Some(number)
    }
}

pub(super) fn save(row: &CopyRecord, out: &mut Queue<Request>) {
    emit(out, Request::Save { release: None, read_afresh: None, record: Stored::Copy(Box::new(row.clone())) });
    marked(row.task, out);
}

pub(super) fn marked(task: u64, out: &mut Queue<Request>) {
    emit(out, Request::Marked { tasks: Box::new([crate::copy_subject(task)]) });
}

fn mark_offers(out: &mut Queue<Request>) {
    emit(out, Request::Marked { tasks: Box::new([crate::OFFERS_SUBJECT]) });
}

fn copy_has_standing(row: &CopyRecord) -> bool {
    if let Some(offer) = &row.offer
        && offer.state == CopyOfferState::Standing
        && offer.way.is_some()
    {
        return true;
    }
    for entry in &row.offers {
        if entry.offer.state == CopyOfferState::Standing && entry.offer.way.is_some() {
            return true;
        }
    }
    false
}

/// Reuse the checked offer without writing its ref or counting another save.
pub(crate) fn reoffer(
    d: &mut Domain,
    task: u64,
    previous: u32,
    exit: OfferExit,
    wall: Wall,
    out: &mut Queue<Request>,
) -> Option<u32> {
    let row = d.copies.get_mut(&task)?;
    let mut offer = row.offer(previous)?.clone();
    let way = offer.way.as_deref()?;
    let target = exit.way.as_ref();
    let renamed = offer.renamed_delegate() == Some(target) && exit.recipe_digest.is_some();
    if offer.state != CopyOfferState::Standing || (way != target && !renamed) {
        return None;
    }
    let mut saves_after = row.saves_after;
    for entry in &row.offers {
        if entry.offer.number == previous {
            saves_after = entry.saves_after;
            break;
        }
    }
    let number = row.next_offer;
    offer.number = number;
    offer.kept_at = wall;
    offer.way = Some(exit.way);
    offer.revision = exit.revision;
    offer.recipe = exit.recipe;
    offer.recipe_digest = exit.recipe_digest;
    offer.spend = exit.spend;
    offer.landing = exit.landing;
    offer.prompt = exit.prompt;
    keep_offer(row, offer, saves_after, Some(previous), &exit.offered_ways)?;
    save(row, out);
    mark_offers(out);
    Some(number)
}

/// Keep whole offers by way, and keep only the number and way of the replaced ones.
fn keep_offer(
    row: &mut CopyRecord,
    offer: CopyOffer,
    saves_after: u32,
    reoffered: Option<u32>,
    offered_ways: &[Box<[u8]>],
) -> Option<()> {
    let name = offer.way.as_deref()?;
    let next = row.next_offer.max(offer.number.checked_add(1)?);
    let keep_from = next.saturating_sub(COPY_OFFER_HISTORY);
    let mut older = List::with_capacity(COPY_OFFER_HISTORY);
    for entry in core::mem::replace(&mut row.older_offers, Box::new([])) {
        if entry.number >= keep_from {
            older.push(entry).expect("history is bounded by the offer numbers");
        }
    }
    track_from(row, offer.number);
    // A reoffer can be kept while an earlier push still waits for readback.
    if let Some(newest) = row.newest_for_way(name)
        && newest.number > offer.number
    {
        remember(&mut older, offer, keep_from);
        row.older_offers = older.into_boxed();
        return Some(());
    }
    let landing = offer.recipe_digest.is_none();
    let mut extra = List::with_capacity(COPY_EXIT_LIMIT.saturating_add(1));
    for entry in core::mem::replace(&mut row.offers, Box::new([])) {
        if entry.offer.way == offer.way || Some(entry.offer.number) == reoffered {
            remember(&mut older, entry.offer, keep_from);
        } else {
            extra.push(entry).expect("one slot beyond the previous offers");
        }
    }
    if let Some(old) = row.offer.take() {
        if old.way == offer.way || Some(old.number) == reoffered {
            remember(&mut older, old, keep_from);
        } else if landing {
            extra
                .push(CopyExitOffer { offer: old, saves_after: row.saves_after })
                .expect("a slot for the landing offer");
        } else {
            row.offer = Some(old);
        }
    }
    if landing {
        row.offer = Some(offer);
        row.saves_after = saves_after;
    } else {
        extra.push(CopyExitOffer { offer, saves_after }).expect("a slot for the new exit");
    }
    if extra.len() > COPY_EXIT_LIMIT {
        // The catalogue holds at most 16 ways. Only displace one that it no longer offers.
        for index in 0..extra.len() {
            let entry = extra.get(index).expect("an extra offer");
            if let Some(way) = &entry.offer.way
                && !offered_ways.contains(way)
            {
                let dropped = extra.swap_remove(index).expect("obsolete exit");
                remember(&mut older, dropped.offer, keep_from);
                break;
            }
        }
    }
    row.offers = extra.into_boxed();
    row.older_offers = older.into_boxed();
    row.next_offer = next;
    Some(())
}

fn remember(older: &mut List<OlderOffer>, offer: CopyOffer, keep_from: u32) {
    if offer.number >= keep_from {
        older
            .push(OlderOffer {
                number: offer.number,
                way: offer.way,
                landing: offer.recipe_digest.is_none(),
                started: offer.state.started(),
            })
            .expect("history is bounded by the offer numbers");
    }
}

impl Domain {
    /// Keep a committed landing, gathering or goal with the next act in the same decision.
    pub fn save_milestone_start(&mut self, holder: u64, start: crate::MilestoneStart, out: &mut Queue<Request>) {
        let row = self.copies.get_mut(&holder).expect("the accepting chat keeps its copy");
        if let Some(offer) = row.mutable_offer(start.offer) {
            if start.landing.is_some() && offer.state == CopyOfferState::Standing {
                mark_offers(out);
            }
            offer.state = CopyOfferState::Starting { task: start.starting_task() };
        }
        for kept in &mut row.milestones {
            if kept.offer == start.offer {
                *kept = start;
                save(row, out);
                return;
            }
        }
        let mut starts = List::with_capacity(crate::COPY_MILESTONE_LIMIT);
        for kept in core::mem::replace(&mut row.milestones, Box::new([])) {
            starts.push(kept).expect("bounded starting milestones");
        }
        assert_eq!(
            self.milestone_keys.insert((start.person, start.key), (holder, start.offer)),
            Ok(None),
            "one indexed accept"
        );
        emit(out, Request::Up(milestone_key(&start)));
        starts.push(start).expect("checked before making the gathering");
        row.milestones = starts.into_boxed();
        save(row, out);
    }

    pub fn finish_milestone_start(&mut self, holder: u64, number: u32, task: Option<u64>, out: &mut Queue<Request>) {
        let Some(row) = self.copies.get_mut(&holder) else { return };
        let mut starts = List::with_capacity(crate::COPY_MILESTONE_LIMIT);
        for kept in core::mem::replace(&mut row.milestones, Box::new([])) {
            if kept.offer != number {
                starts.push(kept).expect("bounded starting milestones");
                continue;
            }
            assert_eq!(
                self.milestone_keys.remove(&(kept.person, kept.key)),
                Some((holder, number)),
                "the terminal releases this accept key"
            );
            free_milestone_key(&kept, out);
            let base = if kept.landing.is_some() {
                if let Some(CopyDue::Replay { onto, .. }) = row.due { onto } else { row.base }
            } else {
                row.base
            };
            if let Some(offer) = row.mutable_offer(number) {
                offer.state = if let Some(task) = task {
                    CopyOfferState::Started { task }
                } else if offer.base == base {
                    if kept.landing.is_some() {
                        mark_offers(out);
                    }
                    CopyOfferState::Standing
                } else {
                    CopyOfferState::Retired
                };
            } else if let Some(task) = task {
                for old in &mut row.older_offers {
                    if old.number == number {
                        old.started = Some(task);
                        break;
                    }
                }
            }
        }
        row.milestones = starts.into_boxed();
        save(row, out);
    }

    /// Tell jig the unfinished keys again after loading the copy rows.
    pub fn restore_milestone_keys(&self, out: &mut Queue<Up>) {
        for (&(person, key), _) in &self.milestone_keys {
            let (_, start) = self.milestone_accept(person, key).expect("indexed accept");
            out.push(milestone_key(start));
        }
    }

    /// An unfinished accept owns its key even when the flight is not live after a restart.
    #[must_use]
    pub fn milestone_accept(&self, person: u64, key: [u8; 16]) -> Option<(u64, &crate::MilestoneStart)> {
        let &(holder, offer) = self.milestone_keys.get(&(person, key))?;
        let copy = self.copies.get(&holder).expect("indexed copy");
        Some((holder, copy.milestone_start(offer).expect("indexed accept")))
    }
}

pub(crate) fn started(d: &mut Domain, holder: u64, number: u32, task: u64, out: &mut Queue<Request>) {
    let row = d.copies.get_mut(&holder).expect("an accept's live copy");
    let offer = row.mutable_offer(number).expect("an accept's selected offer");
    offer.state = CopyOfferState::Started { task };
    save(row, out);
    mark_offers(out);
}

pub(crate) fn link(d: &mut Domain, offer: &crate::HandedOffer, task: u64, wall: Wall, out: &mut Queue<Request>) {
    let Some(row) = d.copies.get_mut(&offer.holder) else { return };
    row.change = Some(crate::CopyChange {
        task,
        offer: offer.offer.number,
        landed: false,
        onto: None,
        commit: Some(offer.offer.commit),
        wake: offer.offer.wake.then_some(wall),
    });
    if offer.offer.landing.is_none()
        && let Some(current) = row.mutable_offer(offer.offer.number)
    {
        if current.state == CopyOfferState::Standing {
            mark_offers(out);
        }
        current.state = CopyOfferState::Landed;
    }
    save(row, out);
}

pub(super) fn finish_change(
    d: &mut Domain,
    holder: Option<u64>,
    task: u64,
    merge: Option<Commit>,
    out: &mut Queue<Request>,
) {
    let Some(holder) = holder else { return };
    super::copy_holdings::settle(d, holder, crate::CopyHoldingKind::Repair(task), out);
    let Some(row) = d.copies.get_mut(&holder) else { return };
    let Some(mut change) = row.change else { return };
    if change.task != task || change.landed {
        return;
    }
    if let Some(onto) = merge {
        if retire(row, None) {
            mark_offers(out);
        }
        change.landed = true;
        change.onto = Some(onto);
        row.change = Some(change);
        if let Some(from) = change.commit {
            row.due = Some(CopyDue::Replay { from, onto });
        }
    } else {
        row.change = None;
        row.due = None;
    }
    save(row, out);
    let label = skein_lib::Decimal::of(task);
    let words = if let Some(onto) = merge {
        bytes::concat(&[b"Change ", label.as_bytes(), b" landed at ", &crate::commit_text(&onto)])
    } else {
        bytes::concat(&[b"Change ", label.as_bytes(), b" ended"])
    };
    super::copy_repair::news(d, holder, crate::Class::Kept, &words, out);
}

pub(super) fn assigned(d: &mut Domain, task: u64, turn: CopyTurn, files: Option<Box<[u64]>>, out: &mut Queue<Request>) {
    let Some(row) = d.copies.get_mut(&task) else { return };
    if let Some(kept) = row.turn
        && kept.attempt >= turn.attempt
    {
        return;
    }
    // A turn can park without a save or replay report clearing its assignment.
    row.turn_from = Some(row.copy_head);
    row.turn = Some(turn);
    row.turn_files = files;
    save(row, out);
}

pub(super) fn answered(
    d: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    attempt: u64,
    work: CopyWork,
    out: &mut Queue<Request>,
) {
    let Some(row) = d.copies.get_mut(&task) else { return };
    let Some(turn) = row.turn else { return };
    if turn.attempt != attempt {
        return;
    }
    let mut saved_news = None;
    let mut replay_conflict = false;
    let mut home_reported = false;
    for saved in work.saved {
        if saved.tag != row.repository {
            continue;
        }
        saved_news = save_news(&saved.outcome);
        home_reported = true;
        row.saved = Some(CopySave { at: env.wall, outcome: saved.outcome });
        count_saved(row, row.copy_head);
        break;
    }
    if let Some(CopyDue::Replay { .. }) = turn.start
        && turn.start == row.due
    {
        for replayed in work.replayed {
            if replayed.tag == row.repository {
                let mut files = List::with_capacity(64);
                for file in replayed.conflicts {
                    if files.push(file).is_err() {
                        break;
                    }
                }
                home_reported = true;
                row.conflicts = files.into_boxed();
                row.due = None;
                replay_conflict = !row.conflicts.is_empty();
                break;
            }
        }
    }
    // A turn's answer retires its file snapshot, but only the home's own report settles the copy turn.
    let had_turn_files = row.turn_files.take().is_some();
    if home_reported {
        row.turn = None;
    }
    if home_reported || had_turn_files {
        save(row, out);
    }
    super::handed_files::news(d, &env.limits, task, work.unhanded, work.unhanded_more, out);
    if let Some(words) = saved_news {
        super::copy_repair::news(d, task, crate::Class::Kept, &words, out);
    }
    if replay_conflict {
        super::copy_repair::news(d, task, crate::Class::Kept, b"Copy replay conflicted", out);
    }
}

fn save_news(outcome: &CopyLanding) -> Option<Box<[u8]>> {
    Some(match outcome {
        CopyLanding::Conflicted { .. } | CopyLanding::Refused => Box::from(b"Copy save refused".as_slice()),
        CopyLanding::Moved => Box::from(b"Copy save stale: its branch moved".as_slice()),
        CopyLanding::Failed => Box::from(b"Copy save failed".as_slice()),
        CopyLanding::Explained(failure) => {
            let words = push_words(failure);
            let first_line = match bytes::find(words, b"\n") {
                Some(end) => words.get(..end).expect("first newline is within the words"),
                None => words,
            };
            bytes::concat(&[b"Copy save failed: ", first_line])
        }
        CopyLanding::Landed { .. } | CopyLanding::Unchanged => return None,
    })
}

// temper/docs/design/client/forge/repositories.md, 4.
const WORKFLOWS_REFUSAL: &[u8] = b"GitHub refused the push: this change edits `.github/workflows/`, and temper's App on this installation lacks the Workflows permission. Grant it on the App's page on GitHub, or leave the workflow change out.";

pub(super) fn push_words(failure: &CopyPushFailure) -> &[u8] {
    if failure.reason != CopyPushReason::Workflows && !failure.diagnostic.output.is_empty() {
        return &failure.diagnostic.output;
    }
    match failure.reason {
        CopyPushReason::MissingRepository => b"the repository is missing",
        CopyPushReason::MissingBranch => b"the ref is missing",
        CopyPushReason::MissingCommit => b"the commit is missing",
        CopyPushReason::Refused => b"the push was refused",
        CopyPushReason::Unreachable => b"the forge is unreachable",
        CopyPushReason::Broken => b"the git operation failed",
        CopyPushReason::TimedOut => b"the push timed out",
        CopyPushReason::Cancelled => b"the push was cancelled",
        CopyPushReason::Unavailable => b"the forge is unavailable",
        CopyPushReason::Busy => b"the forge is busy",
        CopyPushReason::TooLarge => b"the push is too large",
        CopyPushReason::Nothing => b"there was nothing to push",
        CopyPushReason::Unknown => b"the push failed",
        CopyPushReason::Workflows => WORKFLOWS_REFUSAL,
    }
}

// A rewind can settle after an offer already checked at the new base.
fn retire(row: &mut CopyRecord, keep_base: Option<Commit>) -> bool {
    let mut retired = false;
    if let Some(offer) = &mut row.offer {
        retired |= retire_offer(offer, keep_base);
    }
    for entry in &mut row.offers {
        retired |= retire_offer(&mut entry.offer, keep_base);
    }
    retired
}

fn retire_offer(offer: &mut CopyOffer, keep_base: Option<Commit>) -> bool {
    if offer.state == CopyOfferState::Standing && Some(offer.base) != keep_base {
        offer.state = CopyOfferState::Retired;
        return true;
    }
    false
}

fn count_saved(row: &mut CopyRecord, head: Commit) {
    let Some(CopySave { outcome: CopyLanding::Landed { commit }, .. }) = &row.saved else { return };
    if *commit != head {
        return;
    }
    if let Some(offer) = &row.offer
        && offer.state == CopyOfferState::Standing
        && offer.commit != head
    {
        row.saves_after = row.saves_after.saturating_add(1);
    }
    for entry in &mut row.offers {
        if entry.offer.state == CopyOfferState::Standing && entry.offer.commit != head {
            entry.saves_after = entry.saves_after.saturating_add(1);
        }
    }
}

/// Admission facts captured before the worker can write, not taken from a later turn.
pub(super) fn admission(
    d: &Domain,
    name: &Name,
    expected: Option<Commit>,
    sender: Sender,
    push: CopyPush,
) -> Result<Option<Box<CopyWrite>>, &'static [u8]> {
    let Some((_, holder)) = identity(d, name) else {
        return if push.offer.is_none() && !push.rewind { Ok(None) } else { Err(b"not a copy destination") };
    };
    let Sender::Attempt { task, attempt } = sender else { return Err(b"a copy needs its holder's attempt") };
    let Some(hold) = d.hold(name) else { return Err(b"the copy ref is not held") };
    if holder != task || hold.task != task || hold.writer != Some(Writer::Run { task, attempt }) || hold.drift.is_some()
    {
        return Err(b"only the copy holder's live attempt may write this ref");
    }
    let Some(row) = d.copy(task) else { return Err(b"the copy isn't ready") };
    let Some(turn) = row.turn else { return Err(b"the attempt has no copy assignment") };
    if turn.attempt != attempt || row.repository != crate::tag(name.forge, name.repository) {
        return Err(b"this ref isn't assigned to the attempt");
    }
    if expected != Some(head(row, name)) && !leased(d, name, sender, expected) {
        return Err(b"the expected head is not the copy's lease");
    }
    if offer_ref(name) {
        let Some(facts) = push.offer else { return Err(b"the offer needs a checked delivery's facts") };
        if push.rewind {
            return Err(b"a rewind may write only the copy ref");
        }
        let Some(exit) = push.exit else { return Err(b"the offer needs a named exit") };
        if facts.way.as_deref() != Some(exit.way.as_ref()) {
            return Err(b"the delivery does not name its admitted exit");
        }
        let repairs = match turn.start {
            Some(CopyDue::Repair { change, head }) => Some(CopyRepair { change, head }),
            Some(CopyDue::Replay { .. }) | None => None,
        };
        Ok(Some(Box::new(CopyWrite::Offer {
            base: checked_base(d, row, sender),
            facts,
            repairs,
            exit: Some(exit),
            number: None,
        })))
    } else if push.offer.is_some() {
        Err(b"a checked delivery's offer facts belong to the offer ref")
    } else if push.rewind {
        let Some(CopyDue::Replay { from, onto }) = turn.start else {
            return Err(b"the attempt didn't start with a replay");
        };
        if turn.start != row.due {
            return Err(b"the replay is no longer due");
        }
        Ok(Some(Box::new(CopyWrite::Rewind { from, onto })))
    } else {
        Ok(None)
    }
}

fn track_from(row: &mut CopyRecord, number: u32) {
    if row.tracked_from == 0 {
        row.tracked_from = match &row.offer {
            Some(old) => old.number,
            None => number,
        };
    }
}

pub(super) fn reserve(d: &mut Domain, task: u64, number: u32, out: &mut Queue<Request>) {
    let row = d.copies.get_mut(&task).expect("the admitted offer's copy");
    assert_eq!(row.next_offer, number, "write admission leaves the reserved offer number available");
    track_from(row, number);
    row.next_offer = number.checked_add(1).expect("admission checked the number");
    save(row, out);
}

// A replay can finish preparing and reach its check before the forge's
// readback. It can offer only after any rewind it asked for succeeded; a
// replay conflict, which never asks a rewind, still checks at the old base.
fn checked_base(d: &Domain, row: &CopyRecord, sender: Sender) -> Commit {
    let Some(CopyDue::Replay { from, onto }) = row.due else { return row.base };
    for (name, writes) in &d.writes {
        let Some((_, holder)) = identity(d, name) else { continue };
        if holder != row.task || crate::tag(name.forge, name.repository) != row.repository || offer_ref(name) {
            continue;
        }
        for entry in &writes.entries {
            if entry.sender == sender
                && entry.state.unsettled()
                && entry.copy.as_deref() == Some(&CopyWrite::Rewind { from, onto })
            {
                return onto;
            }
        }
    }
    row.base
}

fn leased(d: &Domain, name: &Name, sender: Sender, expected: Option<Commit>) -> bool {
    let Some(writes) = d.writes.get(name) else { return false };
    for entry in writes.entries.iter().rev() {
        if entry.sender != sender || !entry.state.unsettled() {
            continue;
        }
        if let crate::writes::Operation::Push { after, .. } = entry.operation {
            return expected == Some(after);
        }
    }
    false
}

/// Project only settled writes onto the copy record. A pending offer is consumed once.
pub(super) fn settled(
    d: &mut Domain,
    name: &Name,
    facts: Box<[(u64, Commit, CopyWrite)]>,
    wall: Wall,
    out: &mut Queue<Request>,
) {
    // Settle the side row even if the copy was released before readback.
    let mut settled = List::with_capacity(u32::try_from(facts.len()).expect("bounded writes"));
    for (order, commit, fact) in facts {
        let documents = if let CopyWrite::Offer { .. } = &fact {
            super::writes::take_offer_documents(d, name, order, out)
        } else {
            None
        };
        settled.push((commit, fact, documents)).expect("at most one payload per fact");
    }
    if d.copies.is_empty() {
        return;
    }
    let Some((_, holder)) = identity(d, name) else { return };
    let Some(tip) = super::writes::record_head(d, name) else { return };
    let Some(row) = d.copies.get_mut(&holder) else { return };
    if row.repository != crate::tag(name.forge, name.repository) {
        return;
    }
    let mut changed = head(row, name) != tip;
    let mut offers_changed = false;
    if offer_ref(name) {
        row.offer_head = tip;
    } else {
        row.copy_head = tip;
        if changed && settled.is_empty() {
            count_saved(row, tip);
        }
    }
    for (commit, fact, documents) in settled.into_boxed() {
        match fact {
            CopyWrite::Offer { base, facts, repairs, exit, number } => {
                // The old layout can still settle its lease, but cannot create an unnamed offer.
                let Some(exit) = exit else { continue };
                let OfferExit { goals, way, revision, recipe, recipe_digest, spend, landing, prompt, offered_ways } =
                    *exit;
                let offer = CopyOffer {
                    landing,
                    kept_at: wall,
                    goals,
                    documents,
                    number: number.unwrap_or(row.next_offer),
                    commit,
                    base,
                    finish: facts.finish,
                    wake: facts.wake,
                    title: facts.title,
                    body: facts.body,
                    repairs,
                    // A write checked on the old tree may be observed after the rewind.
                    state: if base == row.base || pending_base(row, base) {
                        CopyOfferState::Standing
                    } else {
                        CopyOfferState::Retired
                    },
                    way: Some(way),
                    revision,
                    recipe,
                    recipe_digest,
                    spend,
                    prompt,
                    hook: facts.hook,
                };
                offers_changed |= keep_offer(row, offer, 0, None, &offered_ways).is_some();
            }
            CopyWrite::Rewind { from, onto } => {
                if row.due == Some(CopyDue::Replay { from, onto }) {
                    offers_changed |= retire(row, Some(onto));
                    row.base = onto;
                    row.due = None;
                    row.conflicts = Box::new([]);
                    changed = true;
                }
            }
        }
    }
    if changed || offers_changed {
        save(row, out);
    }
    if offers_changed {
        mark_offers(out);
    }
}

fn pending_base(row: &CopyRecord, base: Commit) -> bool {
    if let Some(CopyDue::Replay { onto, .. }) = row.due { base == onto } else { false }
}

pub(super) fn repaired(d: &mut Domain, task: u64, update: &crate::CopyUpdate, wall: Wall, out: &mut Queue<Request>) {
    let Some(row) = d.copies.get_mut(&update.holder) else { return };
    let Some(change) = row.change.as_mut() else { return };
    if change.task != task || change.landed {
        return;
    }
    change.commit = Some(update.commit);
    change.offer = update.number;
    change.wake = update.wake.then_some(wall);
    row.due = None;
    if let Some(offer) = row.mutable_offer(update.number)
        && offer.landing.is_none()
    {
        if offer.state == CopyOfferState::Standing {
            mark_offers(out);
        }
        offer.state = CopyOfferState::Landed;
    }
    save(row, out);
}

fn milestone_key(start: &crate::MilestoneStart) -> Up {
    Up::Requests(requests::Up::KeyHeld { party: start.person, key: start.key, digest: start.digest })
}

fn free_milestone_key(start: &crate::MilestoneStart, out: &mut Queue<Request>) {
    emit(out, Request::Up(Up::Requests(requests::Up::KeyFreed { party: start.person, key: start.key })));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FinishHook, HandedOffer};

    const HOLDER: u64 = 11;
    const CHANGE: u64 = 12;
    const HEAD: Commit = [2; 32];
    const BASE: Commit = [1; 32];
    const ONTO: Commit = [3; 32];

    fn linked_with(landing: Option<crate::OfferLanding>, wake: bool, accepted: Wall) -> (Domain, Queue<Request>) {
        let (mut d, _) = crate::tests::fixtures::opening();
        let mut out = Queue::uncapped();
        let mut row = CopyRecord::new(HOLDER, 1, BASE);
        let offer = CopyOffer {
            wake,
            landing,
            kept_at: Wall::EPOCH,
            goals: Box::default(),
            documents: None,
            number: 1,
            commit: HEAD,
            base: BASE,
            finish: FinishHook::Other,
            title: b"Offer".as_slice().into(),
            body: Box::new([]),
            repairs: None,
            state: CopyOfferState::Standing,
            way: Some(b"land".as_slice().into()),
            revision: 0,
            recipe: Box::new([]),
            spend: None,
            prompt: Box::new([]),
            hook: None,
            recipe_digest: None,
        };
        row.next_offer = 2;
        row.offer = Some(offer.clone());
        d.copies.insert(HOLDER, row).unwrap();
        link(&mut d, &HandedOffer { holder: HOLDER, repository: 1, offer }, CHANGE, accepted, &mut out);
        (d, out)
    }

    fn linked() -> (Domain, Queue<Request>) {
        linked_with(None, false, Wall::EPOCH)
    }

    #[test]
    fn a_link_takes_the_accepted_offers_wake_at_the_decision_wall() {
        let accepted = Wall::from_nanos(42);
        let preliminary = crate::OfferLanding { way: b"land".as_slice().into(), recipe: Box::default(), spend: None };
        for (landing, wake) in
            [(None, true), (None, false), (Some(preliminary.clone()), true), (Some(preliminary), false)]
        {
            let (d, _) = linked_with(landing, wake, accepted);
            let change = d.copy(HOLDER).unwrap().change.unwrap();
            assert_eq!(change.wake, wake.then_some(accepted));
        }
    }

    #[test]
    fn landing_retires_a_later_offer_and_replays_from_the_accepted_commit() {
        let (mut d, mut out) = linked();
        let copy = d.copies.get_mut(&HOLDER).unwrap();
        let offer = copy.offer.as_mut().unwrap();
        offer.state = CopyOfferState::Standing;
        offer.number = 2;
        offer.commit = [4; 32];
        copy.next_offer = 3;
        finish_change(&mut d, Some(HOLDER), CHANGE, Some(ONTO), &mut out);
        let copy = d.copy(HOLDER).unwrap();
        assert_eq!(copy.offer.as_ref().unwrap().state, CopyOfferState::Retired);
        assert_eq!(
            copy.change,
            Some(crate::CopyChange {
                wake: None,
                task: CHANGE,
                offer: 1,
                commit: Some(HEAD),
                landed: true,
                onto: Some(ONTO)
            })
        );
        assert_eq!(copy.due, Some(CopyDue::Replay { from: HEAD, onto: ONTO }));
        assert_eq!(copy.base, BASE, "only the settled replay moves the base");
    }

    #[test]
    fn replacing_one_exits_offers_keeps_number_and_way_for_the_last_256_only() {
        let (d, _) = linked();
        let mut row = d.copy(HOLDER).unwrap().clone();
        let land = row.offer.clone().unwrap();
        let mut hand = land.clone();
        hand.way = Some(b"hand-it-over".as_slice().into());
        hand.recipe_digest = Some([4; 32]);
        hand.state = CopyOfferState::Standing;
        for number in 2..=COPY_OFFER_HISTORY + 3 {
            hand.number = number;
            keep_offer(&mut row, hand.clone(), 0, None, &[]).unwrap();
        }
        assert_eq!(row.offer.as_ref(), Some(&land), "the older landing slot was never replaced");
        let [standing] = row.offers.as_ref() else { panic!("one whole handover offer") };
        assert_eq!(standing.offer, hand);
        assert_eq!(row.older_offers.len(), 255);
        for (number, old) in (4..hand.number).zip(row.older_offers.iter()) {
            assert_eq!((old.number, &old.way, old.landing), (number, &hand.way, false));
        }
    }

    #[test]
    fn ending_without_landing_unlinks_without_reopening_the_accepted_offer() {
        let (mut d, mut out) = linked();
        assert_eq!(d.copy(HOLDER).unwrap().offer.as_ref().unwrap().state, CopyOfferState::Landed);
        finish_change(&mut d, Some(HOLDER), CHANGE, None, &mut out);
        let copy = d.copy(HOLDER).unwrap();
        assert_eq!(copy.offer.as_ref().unwrap().state, CopyOfferState::Landed);
        assert!(copy.change.is_none() && copy.due.is_none());
    }
}
