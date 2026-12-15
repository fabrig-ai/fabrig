//! Checkout items (jig's domain/connectors.md, section 10). The connector
//! selects starts and write destinations from its adopted and procedure facts.
//! Items are returned whole with their byte size; no copy is retained here.
//! Landing targets use the adoption (temper/docs/design/domain/forge/adoption.md, 12).
use crate::{Domain, Role};
use alloc::boxed::Box;
use skein_forge::api;
use skein_lib::List;
use temper_engine_domain_forge_change as change;
pub use temper_engine_domain_forge_vocabulary::items::*;

/// A checkout's start, push branch, holder, landing comparison and delivery fact.
type CheckoutSelection = (Start, Option<Box<[u8]>>, Option<u64>, Option<Box<[u8]>>, bool);

impl Domain {
    /// One pinned checkout for a create-only job, with no ordinary delivery destinations.
    #[must_use]
    pub fn publication_item(&self, repository: &crate::Repository, base: api::Commit) -> Option<Item> {
        let bytes = u64::try_from(size_of::<Item>())
            .ok()?
            .checked_add(skein_lib::len_u64(repository.host.len()))?
            .checked_add(skein_lib::len_u64(repository.owner.len()))?
            .checked_add(skein_lib::len_u64(repository.name.len()))?;
        Some(Item {
            copy: None,
            delivers: false,
            provider: repository.provider,
            name: repository.name.clone(),
            host: repository.host.clone(),
            owner: repository.owner.clone(),
            start: Start::Commit(base),
            push: None,
            landing: None,
            pin: None,
            delivered: None,
            holder: None,
            credential: self.git_identity(repository.provider.forge),
            bytes,
        })
    }

    fn git_identity(&self, forge: u16) -> Option<u32> {
        match self.records.get(&forge) {
            Some(record) => Some(u32::from(record.number)),
            None => self.identities.get(&forge).copied(),
        }
    }

    /// Workspace selection waits for the restart's forge facts (domain/forge/catching-up.md, 4).
    #[must_use]
    pub fn workspace_reads_waiting(&self) -> bool {
        !crate::domain::fresh_reads_in(self)
    }

    /// A producer whose selection was deferred can retry once its goal branch facts are in.
    #[must_use]
    pub fn producer_workspace_waiting(&self, task: u64, parent: u64) -> bool {
        let Some(row) = self.change(parent) else { return false };
        row.delegate == Some((task, change::Delegate::Produce))
            && (self.goal_branch_read_waiting(row.repository, &row.branch)
                || self.goal_branch_read_waiting(row.repository, &row.base))
    }

    /// Give a selected documents snapshot the project's home identity.
    #[must_use]
    pub fn documents_item(
        &self,
        home: &crate::Repository,
        name: Box<[u8]>,
        reference: Box<[u8]>,
        start: Option<api::Commit>,
        writable: bool,
        destination: Option<Box<[u8]>>,
    ) -> Option<crate::workspace::DocumentsItem> {
        let provider = home.provider;
        let identity = match self.records.get(&provider.forge) {
            Some(record) => u32::from(record.number),
            None => *self.identities.get(&provider.forge)?,
        };
        Some(crate::workspace::DocumentsItem {
            tag: crate::tag(provider.forge, provider.repository),
            name,
            provider,
            owner: home.owner.clone(),
            repository: home.name.clone(),
            identity,
            reference,
            start,
            writable,
            destination,
        })
    }

    /// One landing job's repository and new writable branch (temper/docs/design/domain/worker/jobs.md).
    #[must_use]
    pub fn prepare_item(
        &self,
        provider: api::Repository,
        branch: Box<[u8]>,
        base: api::Commit,
        holder: u64,
    ) -> Option<Item> {
        let repository = self.repository(provider)?;
        let credential = match self.records.get(&provider.forge) {
            Some(record) => Some(u32::from(record.number)),
            None => self.identities.get(&provider.forge).copied(),
        };
        let bytes = u64::try_from(size_of::<Item>())
            .ok()?
            .checked_add(skein_lib::len_u64(repository.name.len()))?
            .checked_add(skein_lib::len_u64(repository.host.len()))?
            .checked_add(skein_lib::len_u64(repository.owner.len()))?
            .checked_add(skein_lib::len_u64(branch.len()))?;
        Some(Item {
            copy: None,
            delivers: false,
            provider,
            name: repository.name.clone(),
            host: repository.host.clone(),
            owner: repository.owner.clone(),
            start: Start::Commit(base),
            push: Some(branch),
            landing: None,
            pin: None,
            delivered: None,
            holder: Some(holder),
            credential,
            bytes,
        })
    }

    /// A finish check sees exactly one repository at the accepted offer, with no writer.
    #[must_use]
    pub fn finish_item(&self, task: u64, child: u64) -> Option<Item> {
        let row = self.change(task)?;
        if row.delegate != Some((child, change::Delegate::Finish)) {
            return None;
        }
        if let Some(update) = &row.copy_update {
            let mut item = self.prepare_item(row.repository, row.branch.clone(), update.commit, task)?;
            item.pin = Some(update.base);
            return Some(item);
        }
        let mut item = self.prepare_item(row.repository, row.branch.clone(), row.kept?, task)?;
        item.pin = Some(row.opened_source.as_ref()?.finish?);
        item.holder = None;
        Some(item)
    }

    /// The project's context repositories are added to every checkout read-only.
    #[must_use]
    pub fn context_repositories(&self, project: u32, limit: u32) -> Option<Box<[api::Repository]>> {
        let mut selected = List::with_capacity(limit);
        for (_, repository) in &self.repositories {
            if repository.role_for(project) == Some(Role::Context) && !self.forge_ended(repository.provider.forge) {
                selected.push(repository.provider).ok()?;
            }
        }
        Some(selected.into_boxed())
    }
    /// A modifying goal waits for its held branch's taking and owned head
    /// (temper/docs/design/domain/forge/branches.md, 3).
    #[must_use]
    pub fn design_workspace_waiting(&self, task: u64) -> bool {
        self.goal_workspace_waiting(task, true)
    }

    /// A goal's checkout waits for its making, even when it does not write design
    /// (temper/docs/design/domain/forge/branches.md, 1).
    #[must_use]
    pub fn goal_workspace_waiting(&self, task: u64, modify: bool) -> bool {
        for (name, hold) in &self.holds {
            if hold.task != task {
                continue;
            }
            let provider = api::Repository { forge: name.forge, repository: name.repository };
            let Some(repository) = self.repository(provider) else { continue };
            if repository.role == Role::Context {
                continue;
            }
            if let Some((_, goal)) = goal_branch(name, &repository.prefix)
                && goal == task
                && self.goal_checkout_waiting(name, modify)
            {
                return true;
            }
        }
        false
    }

    fn goal_checkout_waiting(&self, name: &crate::Name, modify: bool) -> bool {
        if !self.repository_fresh(api::Repository { forge: name.forge, repository: name.repository })
            || self.goal_branch_waiting(name)
        {
            return true;
        }
        if !modify {
            return false;
        }
        let undrifted = match self.holds.get(name) {
            Some(hold) => hold.drift.is_none(),
            None => false,
        };
        let owned = match self.heads.get(name) {
            Some(head) => head.owned,
            None => false,
        };
        !undrifted || !owned
    }

    /// Select one checkout item from the task's saved and procedure state.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one workspace item selects its start, destination and byte size together"
    )]
    pub fn workspace_item(&self, seed: Seed) -> Option<Item> {
        let row = self.repository(seed.repository)?.for_project(seed.project)?;
        let repository = &row;
        if let Some(copy) = self.copy(seed.task)
            && copy.repository == crate::tag(seed.repository.forge, seed.repository.repository)
        {
            return self.copy_item(seed.task, repository, copy);
        }
        let inherited = match seed.parent {
            Some(parent) => match self.change(parent) {
                Some(row) if row.repository == seed.repository => match &row.delegate {
                    Some((child, kind)) if *child == seed.task => Some((row, kind)),
                    Some(_) | None => None,
                },
                Some(_) | None => None,
            },
            None => None,
        };
        let (mut start, mut push, holder, selected_landing, delivers) = match inherited {
            Some((row, kind)) => match kind {
                change::Delegate::Produce => {
                    if seed.saved_branch.is_none()
                        && (!self.repository_fresh(seed.repository)
                            || self.goal_branch_read_waiting(seed.repository, &row.branch))
                    {
                        return None;
                    }
                    // A saved start replaces this selection below and needs no branch observation.
                    let existing =
                        seed.saved_branch.is_some() || branch_head(self, seed.repository, &row.branch).is_some();
                    let start = if existing {
                        Start::Branch(row.branch.clone())
                    } else if let change::Early::Started(heads) = &row.change.early {
                        if heads.is_empty() {
                            Start::Base(row.base.clone())
                        } else {
                            let mut commits = List::with_capacity(u32::try_from(heads.len()).ok()?);
                            for head in heads {
                                commits.push(head.head).ok()?;
                            }
                            Start::Merged { branch: row.base.clone(), heads: commits.into_boxed() }
                        }
                    } else {
                        Start::Base(row.base.clone())
                    };
                    (start, Some(row.branch.clone()), Some(row.task), None, false)
                }

                change::Delegate::Finish => return self.finish_item(row.task, seed.task),
                change::Delegate::Land { .. } => return None,
                change::Delegate::Close => {
                    let start = match row.close_at {
                        Some(at) => Start::Commit(at.branch),
                        None => Start::Branch(row.base.clone()),
                    };
                    (start, Some(row.branch.clone()), Some(row.task), None, false)
                }
                change::Delegate::Head { before } => {
                    (Start::Commit(*before), Some(row.branch.clone()), Some(row.task), None, false)
                }
                change::Delegate::Repair(_) => (
                    repair_start(row, kind)?,
                    Some(row.writing_branch().into()),
                    Some(self.change_branch_holder(row)),
                    None,
                    false,
                ),
                change::Delegate::Resolve { base } => (
                    Start::Merge {
                        branch: if row.change.last_head.is_some() {
                            row.writing_branch().into()
                        } else {
                            row.base.clone()
                        },
                        base: *base,
                    },
                    Some(row.writing_branch().into()),
                    Some(self.change_branch_holder(row)),
                    None,
                    false,
                ),
                change::Delegate::Merge { base, from } => (
                    Start::Merge {
                        branch: if from.is_some() { row.writing_branch().into() } else { row.base.clone() },
                        base: *base,
                    },
                    Some(row.writing_branch().into()),
                    Some(self.change_branch_holder(row)),
                    None,
                    false,
                ),
                change::Delegate::Gate { .. } => {
                    let branch = if let change::State::Judging { target, .. } = &row.change.state {
                        target.branch.clone()
                    } else {
                        row.branch.clone()
                    };
                    (Start::Branch(branch), None, None, None, false)
                }
            },
            None => self.task_workspace_item(&seed, repository)?,
        };
        if let Some(saved) = seed.saved_branch
            && !head_job(inherited)
        {
            start = Start::Saved(saved);
        }
        if let Some((row, change::Delegate::Produce)) = inherited {
            let merge_landing = match &row.change.early {
                change::Early::Started(_) | change::Early::Spent(_) => true,
                change::Early::None => !self.change_requires(row, repository, self.touched_at(row)).up_to_date,
            };
            if merge_landing {
                match &start {
                    Start::Branch(branch) | Start::Saved(branch) => {
                        if !self.repository_fresh(seed.repository)
                            || self.goal_branch_read_waiting(seed.repository, &row.base)
                        {
                            return None;
                        }
                        start = Start::Merge {
                            branch: branch.clone(),
                            base: branch_head(self, seed.repository, &row.base)?,
                        };
                    }
                    Start::Commit(_)
                    | Start::Base(_)
                    | Start::Merge { .. }
                    | Start::Merged { .. }
                    | Start::Replay { .. } => {}
                }
            }
        }
        if repository.role == Role::Context || !repository.kinds.push {
            push = None;
        }
        let delivered = match inherited {
            Some((row, _)) if push.is_some() && row.change.last_checked_by == Some(seed.task) => {
                row.change.last_checked
            }
            Some(_) | None => None,
        };
        let landing = match inherited {
            Some((row, change::Delegate::Produce)) => match &push {
                Some(_) => Some(row.base.clone()),
                None => None,
            },
            Some((
                _,
                change::Delegate::Close
                | change::Delegate::Land { .. }
                | change::Delegate::Finish
                | change::Delegate::Repair(_)
                | change::Delegate::Resolve { .. }
                | change::Delegate::Merge { .. }
                | change::Delegate::Head { .. }
                | change::Delegate::Gate { .. },
            )) => None,
            None if delivers && push.is_some() => selected_landing,
            None => match &start {
                Start::Merge { .. } if push.is_some() => selected_landing,
                Start::Commit(_)
                | Start::Base(_)
                | Start::Branch(_)
                | Start::Saved(_)
                | Start::Merge { .. }
                | Start::Merged { .. }
                | Start::Replay { .. } => None,
            },
        };
        let pin = match inherited {
            Some((row, change::Delegate::Repair(why))) if push.is_some() => match self.landing_failure(row.task, why) {
                Some(failure) => failure.base,
                None => None,
            },
            Some(_) | None => None,
        };
        let name = repository.name.clone();
        let mut bytes = u64::try_from(size_of::<Item>())
            .ok()?
            .checked_add(skein_lib::len_u64(name.len()))?
            .checked_add(skein_lib::len_u64(repository.host.len()))?
            .checked_add(skein_lib::len_u64(repository.owner.len()))?;
        let branch: &[u8] = match &start {
            Start::Commit(_) => b"",
            Start::Base(branch)
            | Start::Branch(branch)
            | Start::Saved(branch)
            | Start::Merge { branch, .. }
            | Start::Merged { branch, .. }
            | Start::Replay { branch, .. } => branch,
        };
        bytes = bytes.checked_add(skein_lib::len_u64(branch.len()))?;
        if let Start::Merged { heads, .. } = &start {
            bytes = bytes.checked_add(
                skein_lib::len_u64(heads.len()).checked_mul(u64::try_from(size_of::<api::Commit>()).ok()?)?,
            )?;
        }
        if let Some(push) = &push {
            bytes = bytes.checked_add(skein_lib::len_u64(push.len()))?;
        }
        if let Some(landing) = &landing {
            bytes = bytes.checked_add(skein_lib::len_u64(landing.len()))?;
        }
        Some(Item {
            copy: None,
            delivers: delivers && push.is_some(),
            provider: repository.provider,
            name,
            host: repository.host.clone(),
            owner: repository.owner.clone(),
            start,
            push,
            landing,
            pin,
            delivered,
            holder,
            credential: self.git_identity(repository.provider.forge),
            bytes,
        })
    }

    /// A modifying goal delivers design straight to its confirmed goal branch;
    /// other tasks start at the repository's base
    /// (temper/docs/design/domain/forge/branches.md, 1).
    fn task_workspace_item(&self, seed: &Seed, repository: &crate::Repository) -> Option<CheckoutSelection> {
        if seed.modify && repository.role != Role::Context && !self.repository_fresh(seed.repository) {
            return None;
        }
        if repository.role != Role::Context {
            for (name, hold) in &self.holds {
                if name.forge != seed.repository.forge
                    || name.repository != seed.repository.repository
                    || hold.task != seed.task
                {
                    continue;
                }
                let goal = match goal_branch(name, &repository.prefix) {
                    Some((_, task)) => task == seed.task,
                    None => false,
                };
                if goal && self.goal_checkout_waiting(name, seed.modify) {
                    return None;
                }
                if hold.drift.is_some() {
                    continue;
                }
                if goal
                    && let Some(head) = self.heads.get(name)
                    && head.owned
                {
                    let branch = branch_bytes(name)?;
                    if seed.modify {
                        let start = match branch_head(self, seed.repository, &seed.run_branch) {
                            Some(base) => Start::Merge { branch: branch.clone(), base },
                            None => Start::Base(branch.clone()),
                        };
                        return Some((start, Some(branch.clone()), None, Some(branch), true));
                    }
                    return Some((Start::Branch(branch), None, None, None, false));
                }
            }
        }
        Some((Start::Base(repository.landing.clone()), Some(seed.run_branch.clone()), None, None, false))
    }

    /// Repairs and resolutions write under the branch's hold (temper/docs/design/domain/forge/change/README.md, 1).
    fn change_branch_holder(&self, row: &crate::ChangeRow) -> u64 {
        match crate::domain::branch_hold(self, row.repository, row.writing_branch()) {
            Some((holder, _)) => holder,
            None => row.task,
        }
    }
}

fn repair_start(row: &crate::ChangeRow, kind: &change::Delegate) -> Option<Start> {
    if let change::Delegate::Repair(change::Repair::Gate(number)) = kind
        && row.final_review_head(*number).is_some()
    {
        return Some(Start::Commit(row.delegate_head?));
    }
    match row.source {
        Some(_) => Some(Start::Commit(row.source_head?)),
        None => Some(Start::Branch(row.branch.clone())),
    }
}

fn head_job(inherited: Option<(&crate::ChangeRow, &change::Delegate)>) -> bool {
    match inherited {
        Some((_, change::Delegate::Head { .. })) => true,
        Some((
            _,
            change::Delegate::Produce
            | change::Delegate::Close
            | change::Delegate::Land { .. }
            | change::Delegate::Finish
            | change::Delegate::Repair(_)
            | change::Delegate::Resolve { .. }
            | change::Delegate::Merge { .. }
            | change::Delegate::Gate { .. },
        ))
        | None => false,
    }
}

fn branch_head(domain: &Domain, repository: api::Repository, branch: &[u8]) -> Option<api::Commit> {
    for (name, head) in &domain.heads {
        if name.forge == repository.forge && name.repository == repository.repository && branch_matches(name, branch) {
            return Some(head.commit);
        }
    }
    None
}

pub(crate) fn branch_matches(name: &crate::Name, branch: &[u8]) -> bool {
    let parts = match &name.what {
        crate::What::Branch(parts) => parts,
        crate::What::Repository | crate::What::Pull(_) | crate::What::Issue(_) => return false,
    };
    let mut at = 0_usize;
    for (index, part) in parts.iter().enumerate() {
        if index != 0 {
            if branch.get(at) != Some(&b'/') {
                return false;
            }
            let Some(next) = at.checked_add(1) else { return false };
            at = next;
        }
        let Some(end) = at.checked_add(part.len()) else { return false };
        if branch.get(at..end) != Some(part.as_ref()) {
            return false;
        }
        at = end;
    }
    at == branch.len()
}

/// Compare the prefix without allocating a joined branch name.
pub(crate) fn branch_starts_with(name: &crate::Name, prefix: &[u8]) -> bool {
    let parts = match &name.what {
        crate::What::Branch(parts) => parts,
        crate::What::Repository | crate::What::Pull(_) | crate::What::Issue(_) => return false,
    };
    let mut rest = prefix;
    for (index, part) in parts.iter().enumerate() {
        if index != 0 && !rest.is_empty() {
            let Some(suffix) = rest.strip_prefix(b"/") else { return false };
            rest = suffix;
        }
        if part.starts_with(rest) {
            return true;
        }
        let Some(suffix) = rest.strip_prefix(part.as_ref()) else { return false };
        rest = suffix;
    }
    rest.is_empty()
}

/// The goal's own branch (temper/docs/design/domain/forge/branches.md, 1).
pub(crate) fn goal_branch(name: &crate::Name, prefix: &[u8]) -> Option<(u64, u64)> {
    task_branch(name, prefix, b"g")
}

pub(crate) fn copy_branch(name: &crate::Name, prefix: &[u8]) -> Option<(u64, u64)> {
    let crate::What::Branch(parts) = &name.what else { return None };
    let [b'p' | b'o', ..] = parts.last()?.as_ref() else { return None };
    if let Some((root, leaf)) = branch_segments(parts, prefix) {
        let [b'p' | b'o', task @ ..] = leaf else { return None };
        return Some((crate::routing::task_number(root)?, crate::routing::task_number(task)?));
    }
    crate::routing::copy_ref(prefix, &joined_branch(parts, u32::MAX)?)
}

pub(crate) fn change_branch(name: &crate::Name, prefix: &[u8]) -> Option<(u64, u64)> {
    task_branch(name, prefix, b"c")
}

pub(crate) fn run_branch(name: &crate::Name, prefix: &[u8]) -> Option<(u64, u64)> {
    task_branch(name, prefix, b"r")
}

fn task_branch(name: &crate::Name, prefix: &[u8], letter: &[u8]) -> Option<(u64, u64)> {
    let crate::What::Branch(parts) = &name.what else { return None };
    if let Some((root, leaf)) = branch_segments(parts, prefix) {
        return Some((crate::routing::task_number(root)?, crate::routing::task_number(leaf.strip_prefix(letter)?)?));
    }
    if !branch_starts_with(name, prefix) {
        return None;
    }
    let branch = joined_branch(parts, u32::MAX)?;
    let own = branch.strip_prefix(prefix)?;
    let slash = skein_lib::bytes::find(own, b"/")?;
    let root = crate::routing::task_number(own.get(..slash)?)?;
    let task = own.get(slash.checked_add(1)?..)?.strip_prefix(letter)?;
    Some((root, crate::routing::task_number(task)?))
}

// The usual one-segment prefix leaves the two task numbers already split.
// Other prefix shapes still use the joined spelling.
fn branch_segments<'a>(parts: &'a [Box<[u8]>], prefix: &[u8]) -> Option<(&'a [u8], &'a [u8])> {
    let [head, root, leaf] = parts else { return None };
    if prefix.strip_suffix(b"/")? == head.as_ref() { Some((root, leaf)) } else { None }
}

pub(crate) fn branch_bytes(name: &crate::Name) -> Option<Box<[u8]>> {
    let parts = match &name.what {
        crate::What::Branch(parts) => parts,
        crate::What::Repository | crate::What::Pull(_) | crate::What::Issue(_) => return None,
    };
    joined_branch(parts, u32::MAX)
}

pub(crate) fn joined_branch(parts: &[Box<[u8]>], limit: u32) -> Option<Box<[u8]>> {
    let mut length = 0_u32;
    for (index, part) in parts.iter().enumerate() {
        if index != 0 {
            length = length.checked_add(1)?;
        }
        length = length.checked_add(u32::try_from(part.len()).ok()?)?;
    }
    if length > limit {
        return None;
    }
    let mut branch = skein_lib::Writer::new(skein_lib::usize_of(length));
    for (index, part) in parts.iter().enumerate() {
        if index != 0 {
            branch.put(b"/").ok()?;
        }
        branch.put(part).ok()?;
    }
    Some(branch.finish())
}
