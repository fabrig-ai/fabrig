//! A copy's two refs share a base and an idle bound (temper/docs/design/domain/copies/README.md, 2 and 5).
use super::{Domain, Env, Key, Limits, Name, Request, Stored, emit, goal_branch};
use crate::items::{Item, Start, branch_bytes};
use crate::workspace::CopyCheckout;
use crate::{
    CopyChangeView, CopyDue, CopyLanding, CopyOffer, CopyOfferState, CopyOfferView, CopyPush, CopyRecord, CopyRepair,
    CopySave, CopyState, CopyTurn, CopyView, CopyWork, CopyWrite, Sender, What, Writer,
};
use alloc::boxed::Box;
use jig_domain_contract::{Up, resources};
use skein_forge::api::{Commit, Repository};
use skein_lib::{Duration, List, Map, Queue, bytes};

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
            span: Duration::from_secs(u64::from(self.copy_bounds(project).0)),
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
                if self.copy_bounds(project).0 == seconds {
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
                Some(offer) if offer.state == CopyOfferState::Standing => Some(offer_view(offer, row.saves_after)),
                Some(_) | None => None,
            },
            change: match row.change {
                Some(change) => Some(CopyChangeView {
                    task: change.task,
                    state: if change.landed { b"landed".as_slice() } else { b"landing" }.into(),
                }),
                None => None,
            },
            asks: Box::new([]),
            state: CopyState::Paused,
            exits: Box::default(),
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

fn offer_view(offer: &CopyOffer, saves_after: u32) -> CopyOfferView {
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
    CopyOfferView {
        number: offer.number,
        commit: offer.commit,
        documents: offer.documents,
        title: bytes::copy_of(title.get(..end).expect("title's character boundary")),
        saves_after,
        prompt: if offer.prompt.is_empty() { None } else { Some(offer.prompt.clone()) },
        way: offer.way.clone(),
    }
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
    if let Some(copy) = d.copies.remove(&task) {
        if let Some(linked) = copy.change
            && !linked.landed
        {
            super::copy_repair::surrender(d, env, linked.task, task, out);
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

pub(super) fn save(row: &CopyRecord, out: &mut Queue<Request>) {
    emit(out, Request::Save { release: None, read_afresh: None, record: Stored::Copy(Box::new(row.clone())) });
    marked(row.task, out);
}

fn marked(task: u64, out: &mut Queue<Request>) {
    emit(out, Request::Marked { tasks: Box::new([crate::copy_subject(task)]) });
}

/// Reuse the checked offer without writing its ref or counting another save.
pub(crate) fn reoffer(d: &mut Domain, task: u64, exit: crate::OfferExit, out: &mut Queue<Request>) -> Option<u32> {
    let row = d.copies.get_mut(&task)?;
    let offer = row.offer.as_mut()?;
    let number = row.next_offer;
    row.next_offer = number.checked_add(1)?;
    offer.number = number;
    offer.way = Some(exit.way);
    offer.revision = exit.revision;
    offer.recipe = exit.recipe;
    offer.spend = exit.spend;
    offer.prompt = exit.prompt;
    save(row, out);
    Some(number)
}

pub(super) fn link(d: &mut Domain, offer: &crate::HandedOffer, task: u64, out: &mut Queue<Request>) {
    let Some(row) = d.copies.get_mut(&offer.holder) else { return };
    row.change = Some(crate::CopyChange {
        task,
        offer: offer.offer.number,
        landed: false,
        onto: None,
        commit: Some(offer.offer.commit),
    });
    if let Some(current) = row.offer.as_mut()
        && current.number == offer.offer.number
    {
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
    let Some(row) = d.copies.get_mut(&holder) else { return };
    let Some(mut change) = row.change else { return };
    if change.task != task || change.landed {
        return;
    }
    if let Some(onto) = merge {
        if let Some(offer) = row.offer.as_mut()
            && offer.state == CopyOfferState::Standing
        {
            offer.state = CopyOfferState::Retired;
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

pub(super) fn assigned(d: &mut Domain, task: u64, turn: CopyTurn, out: &mut Queue<Request>) {
    let Some(row) = d.copies.get_mut(&task) else { return };
    if let Some(kept) = row.turn
        && kept.attempt >= turn.attempt
    {
        return;
    }
    row.turn = Some(turn);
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
    let mut answered = false;
    let mut saved_news: Option<&[u8]> = None;
    let mut replay_conflict = false;
    for saved in work.saved {
        if saved.tag != row.repository {
            continue;
        }
        saved_news = match &saved.outcome {
            CopyLanding::Conflicted { .. } | CopyLanding::Refused => Some(b"Copy save refused"),
            CopyLanding::Moved => Some(b"Copy save stale: its branch moved"),
            CopyLanding::Failed => Some(b"Copy save failed"),
            CopyLanding::Explained(explanation) => Some(if explanation.reason == crate::CopyPushReason::Refused {
                b"Copy save refused"
            } else {
                b"Copy save failed"
            }),
            CopyLanding::Landed { .. } | CopyLanding::Unchanged => None,
        };
        row.saved = Some(CopySave { at: env.wall, outcome: saved.outcome });
        count_saved(row, row.copy_head);
        answered = true;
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
                row.conflicts = files.into_boxed();
                row.due = None;
                replay_conflict = !row.conflicts.is_empty();
                answered = true;
                break;
            }
        }
    }
    if !answered {
        return;
    }
    row.turn = None;
    save(row, out);
    if let Some(words) = saved_news {
        super::copy_repair::news(d, task, crate::Class::Kept, words, out);
    }
    if replay_conflict {
        super::copy_repair::news(d, task, crate::Class::Kept, b"Copy replay conflicted", out);
    }
}

fn count_saved(row: &mut CopyRecord, head: Commit) {
    if let Some(CopySave { outcome: CopyLanding::Landed { commit }, .. }) = &row.saved
        && *commit == head
        && let Some(offer) = &row.offer
        && offer.state == CopyOfferState::Standing
        && offer.commit != head
    {
        row.saves_after = row.saves_after.saturating_add(1);
    }
}

/// Admission facts captured before the worker can write, not taken from a later turn.
pub(super) fn admission(
    d: &Domain,
    name: &Name,
    expected: Option<Commit>,
    commit: Commit,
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
        if expected == Some(commit) {
            return Err(b"the delivery is already at the offer ref");
        }
        if row.next_offer == u32::MAX {
            return Err(b"the copy has no offer numbers left");
        }
        let repairs = match turn.start {
            Some(CopyDue::Repair { change, head }) => Some(CopyRepair { change, head }),
            Some(CopyDue::Replay { .. }) | None => None,
        };
        Ok(Some(Box::new(CopyWrite::Offer { base: checked_base(d, row, sender), facts, repairs, exit: push.exit })))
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
pub(super) fn settled(d: &mut Domain, name: &Name, facts: Box<[(u64, Commit, CopyWrite)]>, out: &mut Queue<Request>) {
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
            CopyWrite::Offer { base, facts, repairs, exit } => {
                // Only the latest offer is retained; replacing it supersedes its number.
                if let Some(offer) = &row.offer
                    && offer.commit == commit
                {
                    continue;
                }
                let Some(next) = row.next_offer.checked_add(1) else { continue };
                let (way, revision, recipe, spend, prompt, hook) = match exit {
                    Some(exit) => (Some(exit.way), exit.revision, exit.recipe, exit.spend, exit.prompt, facts.hook),
                    None => (None, 0, Box::default(), None, Box::default(), None),
                };
                row.offer = Some(CopyOffer {
                    documents,
                    number: row.next_offer,
                    commit,
                    base,
                    finish: facts.finish,
                    title: facts.title,
                    body: facts.body,
                    repairs,
                    state: CopyOfferState::Standing,
                    way,
                    revision,
                    recipe,
                    spend,
                    prompt,
                    hook,
                });
                row.next_offer = next;
                row.saves_after = 0;
                changed = true;
            }
            CopyWrite::Rewind { from, onto } => {
                if row.due == Some(CopyDue::Replay { from, onto }) {
                    row.base = onto;
                    row.due = None;
                    row.conflicts = Box::new([]);
                    changed = true;
                }
            }
        }
    }
    if changed {
        save(row, out);
    }
}

pub(super) fn repaired(d: &mut Domain, task: u64, update: &crate::CopyUpdate, out: &mut Queue<Request>) {
    let Some(row) = d.copies.get_mut(&update.holder) else { return };
    let Some(change) = row.change.as_mut() else { return };
    if change.task != task || change.landed {
        return;
    }
    change.commit = Some(update.commit);
    change.offer = update.number;
    row.due = None;
    if let Some(offer) = row.offer.as_mut()
        && offer.number == update.number
    {
        offer.state = CopyOfferState::Landed;
    }
    save(row, out);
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

    fn linked() -> (Domain, Queue<Request>) {
        let (mut d, _) = crate::tests::fixtures::opening();
        let mut out = Queue::uncapped();
        let mut row = CopyRecord::new(HOLDER, 1, BASE);
        let offer = CopyOffer {
            documents: None,
            number: 1,
            commit: HEAD,
            base: BASE,
            finish: FinishHook::Other,
            title: b"Offer".as_slice().into(),
            body: Box::new([]),
            repairs: None,
            state: CopyOfferState::Standing,
            way: None,
            revision: 0,
            recipe: Box::new([]),
            spend: None,
            prompt: Box::new([]),
            hook: None,
        };
        row.next_offer = 2;
        row.offer = Some(offer.clone());
        d.copies.insert(HOLDER, row).unwrap();
        link(&mut d, &HandedOffer { holder: HOLDER, repository: 1, offer }, CHANGE, &mut out);
        (d, out)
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
            Some(crate::CopyChange { task: CHANGE, offer: 1, commit: Some(HEAD), landed: true, onto: Some(ONTO) })
        );
        assert_eq!(copy.due, Some(CopyDue::Replay { from: HEAD, onto: ONTO }));
        assert_eq!(copy.base, BASE, "only the settled replay moves the base");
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
