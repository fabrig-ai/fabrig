//! A standing role file's in-flight act and refusal (temper/docs/design/domain/forge/role-files.md, 4–9).
use alloc::boxed::Box;
use jig_domain_core::engine::application::StandingTask;
use skein_forge::api::Commit;
use skein_lib::{List, Map, Set, Token, Wall};
use temper_engine_domain_forge as forge;
use temper_engine_domain_translate::roles::{Change, Desired, MAX_ROLES, entry};
use temper_engine_domain_views::approvals::RoleAct;

const ROLE_LABEL: u32 = 3;

type RoleKey = (u32, Box<[u8]>);

#[derive(Debug, Hash)]
pub struct State {
    pending: Map<Token, Pending>,
    refused: Map<RoleKey, RoleRefusal>,
}

impl Default for State {
    fn default() -> Self {
        Self { pending: Map::uncapped(), refused: Map::uncapped() }
    }
}

impl State {
    #[must_use]
    pub fn idle(&self) -> bool {
        self.pending.is_empty()
    }

    #[must_use]
    pub fn awaiting(&self, reply: Token) -> bool {
        self.pending.contains_key(&reply)
    }

    pub fn forget(&mut self, project: u32) {
        let mut names = List::uncapped();
        for refusal in &self.refusals(project) {
            names.push(refusal.name.clone()).expect("bounded by saved entries and files");
        }
        for name in names.into_boxed() {
            self.clear_refusal(project, name);
        }
        // Outstanding replies still have to be consumed. An absent row ignores them.
    }
}

#[derive(Debug, Hash)]
pub struct RoleRefusal {
    pub name: Box<[u8]>,
    pub act: RoleAct,
    pub commit: Commit,
    pub words: Box<[u8]>,
    pub revision: u64,
    pub since: Wall,
}

#[must_use]
pub const fn act(change: Change) -> RoleAct {
    match change {
        Change::Start { .. } => RoleAct::Start,
        Change::Amend { .. } | Change::TakeOver { .. } => RoleAct::Change,
        Change::Close { .. } => RoleAct::End,
    }
}

#[derive(Clone, Copy, Debug, Hash)]
pub struct Revision {
    pub project: u32,
    pub number: u64,
    pub commit: Commit,
}

#[derive(Debug, Hash)]
pub struct Pending {
    pub revision: Revision,
    pub name: Box<[u8]>,
    pub change: Change,
}

impl State {
    /// A named act owns the role until its answer; only explicit retries repeat a refusal.
    #[must_use]
    pub fn allowed(&self, revision: Revision, name: &[u8], retry: bool) -> bool {
        for (_, pending) in &self.pending {
            if pending.revision.project == revision.project && pending.name.as_ref() == name {
                return false;
            }
        }
        if !retry
            && let Some(failure) = self.refused.get(&(revision.project, Box::from(name)))
            && failure.revision == revision.number
        {
            return false;
        }
        true
    }

    /// In-flight acts reserve both a new entry and, for a takeover, a preexisting task.
    #[must_use]
    pub fn reservations(&self, project: u32) -> (Set<u64>, u32) {
        let mut tasks = Set::with_capacity(MAX_ROLES);
        let mut slots = 0_u32;
        for (_, wait) in &self.pending {
            if wait.revision.project != project {
                continue;
            }
            match wait.change {
                Change::TakeOver { task, .. } => {
                    tasks.insert(task).expect("one reservation per role file");
                }
                Change::Start { replacing: None, .. } => {}
                Change::Start { replacing: Some(_), .. } | Change::Amend { .. } | Change::Close { .. } => continue,
            }
            slots = slots.checked_add(1).expect("bounded reservations");
        }
        (tasks, slots)
    }

    pub fn ask(&mut self, token: Token, act: Pending) {
        self.pending.insert(token, act).expect("one act per role");
    }

    #[must_use]
    pub fn answered(&mut self, reply: Token) -> Pending {
        self.pending.remove(&reply).expect("pending role act")
    }

    #[must_use]
    pub fn refusals(&self, project: u32) -> List<&RoleRefusal> {
        let mut refused = List::uncapped();
        for ((number, _), failure) in self.refused.range((project, Box::default())..) {
            if *number != project {
                break;
            }
            refused.push(failure).expect("bounded by saved entries and files");
        }
        refused
    }

    #[must_use]
    pub fn departed(
        &self,
        project: u32,
        desired: &Map<Box<[u8]>, Desired>,
        entries: &[forge::DotTemperRole],
    ) -> Box<[Box<[u8]>]> {
        let mut removed = List::uncapped();
        for failure in &self.refusals(project) {
            let holds = desired.contains_key(&failure.name);
            let keep = match failure.act {
                RoleAct::Start | RoleAct::Change => holds,
                RoleAct::End => !holds && entry(entries, &failure.name).is_some(),
            };
            if !keep {
                removed.push(failure.name.clone()).expect("bounded refusals");
            }
        }
        removed.into_boxed()
    }

    pub fn refuse(&mut self, revision: Revision, name: Box<[u8]>, act: RoleAct, words: Box<[u8]>, now: Wall) -> bool {
        let key = (revision.project, name.clone());
        let since = match self.refused.get(&key) {
            Some(held) if held.act == act => {
                if held.revision == revision.number && held.commit == revision.commit && held.words == words {
                    return false;
                }
                held.since
            }
            Some(_) | None => now,
        };
        let failed = RoleRefusal { name, act, commit: revision.commit, words, revision: revision.number, since };
        self.refused.insert(key, failed).expect("bounded by role entries and files");
        true
    }

    pub fn clear_refusal(&mut self, project: u32, name: Box<[u8]>) -> bool {
        self.refused.remove(&(project, name)).is_some()
    }
}

#[must_use]
pub fn takeover(
    entries: &[forge::DotTemperRole],
    live: &[StandingTask],
    reserved: &Set<u64>,
    charter: &[u8],
) -> Option<u64> {
    if entries.is_empty() {
        for task in live {
            if task.label == ROLE_LABEL && task.charter.as_deref() == Some(charter) && !reserved.contains(&task.task) {
                return Some(task.task);
            }
        }
    }
    None
}

/// The answer writes precisely the named entry, or removes it for Close.
#[must_use]
pub fn after_act(
    entries: &[forge::DotTemperRole],
    name: &[u8],
    applied: Option<forge::DotTemperRole>,
) -> Box<[forge::DotTemperRole]> {
    let mut kept = List::with_capacity(MAX_ROLES);
    for entry in entries {
        if entry.name.as_ref() != name {
            kept.push(entry.clone()).expect("bounded old entries");
        }
    }
    if let Some(entry) = applied {
        kept.push(entry).expect("an act reserved room for its entry");
    }
    kept.into_boxed()
}
