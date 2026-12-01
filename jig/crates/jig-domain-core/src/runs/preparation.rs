//! The state of a task's run preparation and its next activation.

use crate::routing::run::briefs::{Planning, Sections, Workspace};
use alloc::boxed::Box;
use jig_domain_tasks::{RunContext, Word};
use skein_lib::{List, Map};

/// Live preparations and due tasks (`jig/docs/design/domain/engine/state.md`, section 2).
#[derive(Hash, Debug)]
pub(crate) struct Preparation {
    contexts: Map<u64, Box<RunContext>>,
    sections: Map<u64, Sections>,
    credentials: Map<u64, Box<[u32]>>,
    attempts: Map<u64, u64>,
    workspaces: Map<u64, Workspace>,
    note_waits: Map<u64, NoteBrief>,
    preferences: Map<u64, Box<[u8]>>,
    now: Map<u64, Box<[u8]>>,
    due: Map<u64, bool>,
}

/// One task's wait for notes (`jig/docs/design/domain/engine/briefs.md`, section 2.2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum NoteBrief {
    Operation,
    /// The tasks child's next Activate returns to the owner's due queue.
    Activation,
}

#[derive(Clone, Copy)]
pub(crate) enum TextKind {
    Preferences,
    Now,
}

pub(crate) enum TextRoom {
    Retained,
    Full,
    Available,
}

impl Preparation {
    pub(crate) fn new(tasks: u32, briefs: u32) -> Self {
        Self {
            contexts: Map::with_capacity(tasks),
            sections: Map::with_capacity(tasks),
            credentials: Map::with_capacity(tasks),
            attempts: Map::with_capacity(tasks),
            workspaces: Map::with_capacity(tasks),
            note_waits: Map::with_capacity(tasks),
            preferences: Map::with_capacity(briefs),
            now: Map::with_capacity(briefs),
            due: Map::with_capacity(tasks),
        }
    }

    /// Retained text does not keep the engine busy once its preparation is gone.
    pub(crate) fn quiescent(&self) -> bool {
        self.contexts.is_empty()
            && self.sections.is_empty()
            && self.credentials.is_empty()
            && self.attempts.is_empty()
            && self.workspaces.is_empty()
            && self.note_waits.is_empty()
            && self.due.is_empty()
    }

    pub(crate) fn context(&self, task: u64) -> Option<&RunContext> {
        Some(self.contexts.get(&task)?)
    }

    pub(crate) fn copy_context(&self, task: u64) -> Option<Box<RunContext>> {
        self.contexts.get(&task).cloned()
    }

    pub(crate) fn keep_context(&mut self, task: u64, context: Box<RunContext>) {
        assert!(self.contexts.insert(task, context).is_ok(), "bounded activation context");
    }

    pub(crate) fn discard_context(&mut self, task: u64) {
        drop(self.contexts.remove(&task));
    }

    pub(crate) fn append_offered_word(&mut self, task: u64, word: &Word, inbox_messages: u32, tasks: u32) {
        if let Some(context) = self.contexts.get_mut(&task) {
            let capacity = inbox_messages
                .checked_add(tasks.checked_mul(2).expect("two decision kinds per task"))
                .expect("validated virtual proposal room");
            let mut inbox = List::with_capacity(capacity);
            for old in &context.inbox {
                inbox.push(old.clone()).expect("accepted inbox count");
            }
            inbox.push(word.clone()).expect("accepted inbox count");
            context.inbox = inbox.into_boxed();
            context.last_message = word.number;
        }
    }

    pub(crate) fn attempt(&self, task: u64) -> Option<u64> {
        self.attempts.get(&task).copied()
    }

    pub(crate) fn begin_attempt(&mut self, task: u64, attempt: u64) {
        assert!(
            self.attempts.insert(task, attempt).expect("one entry per live task").is_none(),
            "one attempt per preparation"
        );
    }

    pub(crate) fn discard_attempt(&mut self, task: u64) {
        let _attempt = self.attempts.remove(&task);
    }

    pub(crate) fn keep_sections(&mut self, task: u64, sections: Sections) {
        assert!(
            self.sections.insert(task, sections).expect("one entry per live task").is_none(),
            "one plan or completed brief per preparation"
        );
    }

    pub(crate) fn planning_mut(&mut self, task: u64) -> Option<&mut Planning> {
        match self.sections.get_mut(&task)? {
            Sections::Planning(plan) => Some(plan),
            Sections::Complete { .. } => None,
        }
    }

    pub(crate) fn holding_offers(&self, task: u64) -> &[u64] {
        match self.sections.get(&task) {
            Some(Sections::Complete { holding_offers, .. }) => holding_offers,
            Some(Sections::Planning(_)) | None => &[],
        }
    }

    pub(crate) fn take_sections(&mut self, task: u64) -> Option<Sections> {
        self.sections.remove(&task)
    }

    pub(crate) fn workspace(&self, task: u64) -> Option<&Workspace> {
        self.workspaces.get(&task)
    }

    pub(crate) fn workspace_mut(&mut self, task: u64) -> Option<&mut Workspace> {
        self.workspaces.get_mut(&task)
    }

    pub(crate) fn keep_workspace(&mut self, task: u64, workspace: Workspace) {
        assert!(
            self.workspaces.insert(task, workspace).expect("one entry per live task").is_none(),
            "one joined workspace"
        );
    }

    pub(crate) fn take_workspace(&mut self, task: u64) -> Option<Workspace> {
        self.workspaces.remove(&task)
    }

    /// The current workspace comes first, then the credentials of a deferred preparation.
    pub(crate) fn credentials(&self, task: u64) -> Option<&[u32]> {
        if let Some(workspace) = self.workspace(task)
            && let Some(credentials) = &workspace.credentials
        {
            return Some(credentials);
        }
        Some(self.credentials.get(&task)?)
    }

    pub(crate) fn keep_credentials(&mut self, task: u64, credentials: Box<[u32]>) -> Option<Box<[u32]>> {
        self.credentials.insert(task, credentials).expect("live task credential room")
    }

    pub(crate) fn discard_credentials(&mut self, task: u64) {
        drop(self.credentials.remove(&task));
    }

    pub(crate) fn wait_for_notes(&mut self, task: u64, wait: NoteBrief) -> bool {
        self.note_waits.insert(task, wait).is_ok()
    }

    pub(crate) fn cancel_note_wait(&mut self, task: u64) {
        let _wait = self.note_waits.remove(&task);
    }

    /// Return the first waiter that kept its preparation while notes was busy.
    pub(crate) fn take_note_operation(&mut self) -> Option<u64> {
        let mut waiting = None;
        for (&task, state) in &self.note_waits {
            if *state == NoteBrief::Operation {
                waiting = Some(task);
                break;
            }
        }
        let task = waiting?;
        self.cancel_note_wait(task);
        Some(task)
    }

    /// A deferred activation needs load room. Settling discards either kind of wait.
    pub(crate) fn activate_note_wait(&mut self, task: u64, settling: bool) -> bool {
        let needs_load = self.note_waits.get(&task) == Some(&NoteBrief::Activation);
        if settling || needs_load {
            self.cancel_note_wait(task);
        }
        needs_load
    }

    /// A deferred cold notes read keeps its load requirement on subsequent notices.
    pub(crate) fn remember_due(&mut self, task: u64, needs_load: bool) {
        let needs_load = needs_load || self.due.get(&task) == Some(&true);
        assert!(self.due.insert(task, needs_load).is_ok(), "one due entry per live task");
    }

    pub(crate) fn due_tasks(&self) -> &Map<u64, bool> {
        &self.due
    }

    pub(crate) fn discard_due(&mut self, task: u64) {
        let _entry = self.due.remove(&task);
    }

    pub(crate) fn gather_room(&mut self, kind: TextKind, task: u64) -> TextRoom {
        let texts = match kind {
            TextKind::Preferences => &mut self.preferences,
            TextKind::Now => &mut self.now,
        };
        // A completed claim no longer has a preparation context.
        for _ in 0..texts.len() {
            let mut ended = None;
            for (&number, _) in &*texts {
                if !self.contexts.contains_key(&number) {
                    ended = Some(number);
                    break;
                }
            }
            let Some(ended) = ended else { break };
            drop(texts.remove(&ended));
        }
        if texts.contains_key(&task) {
            TextRoom::Retained
        } else if texts.len() == texts.capacity() {
            TextRoom::Full
        } else {
            TextRoom::Available
        }
    }

    pub(crate) fn retain_text(&mut self, kind: TextKind, task: u64, text: Box<[u8]>) -> bool {
        let texts = match kind {
            TextKind::Preferences => &mut self.preferences,
            TextKind::Now => &mut self.now,
        };
        texts.insert(task, text).is_ok()
    }

    pub(crate) fn clear_text(&mut self, kind: TextKind, task: u64) {
        let texts = match kind {
            TextKind::Preferences => &mut self.preferences,
            TextKind::Now => &mut self.now,
        };
        drop(texts.remove(&task));
    }

    pub(crate) fn text(&self, kind: TextKind, task: u64) -> Option<Box<[u8]>> {
        let texts = match kind {
            TextKind::Preferences => &self.preferences,
            TextKind::Now => &self.now,
        };
        texts.get(&task).cloned()
    }
}

#[cfg(test)]
impl Preparation {
    pub(crate) fn contexts(&self) -> &Map<u64, Box<RunContext>> {
        &self.contexts
    }

    pub(crate) fn context_mut(&mut self, task: u64) -> Option<&mut RunContext> {
        Some(self.contexts.get_mut(&task)?)
    }

    pub(crate) fn sections(&self) -> &Map<u64, Sections> {
        &self.sections
    }

    pub(crate) fn workspaces(&self) -> &Map<u64, Workspace> {
        &self.workspaces
    }

    pub(crate) fn note_waits(&self) -> &Map<u64, NoteBrief> {
        &self.note_waits
    }
}
