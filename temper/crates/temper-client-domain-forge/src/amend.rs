//! A task's controls as read, and whole replacements for its edits (client/root.md, 1.7).
use jig_client::contract as c;
use skein_lib::{List, Wall};

#[derive(Debug)]
pub struct Draft {
    revision: c::Revision,
    tracked: c::Tracking,
    spec: c::SpecificationDocument,
    authority: Option<c::Authority>,
    instructions: Option<c::DocumentText>,
    dependencies: List<u64>,
    llm: Option<c::LlmChoice>,
    change: c::Amendment,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    Authority,
    Spec,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drafted {
    pub revision: Option<c::Revision>,
    pub change: c::Amendment,
}
#[must_use]
pub fn address(task: &c::Task, address: c::PersonAddress) -> Option<c::AddressChange> {
    Some(c::AddressChange { revision: task.person_revision?, address })
}

impl Draft {
    #[must_use]
    pub fn of(task: &c::Task) -> Self {
        let tracked = match task.priority {
            Some(priority) => c::Tracking::Tracked { priority },
            None => c::Tracking::Untracked,
        };
        let mut dependencies = List::with_capacity(task.dependencies.len());
        for link in &task.dependencies {
            dependencies.push(link.number()).expect("same supplied dependency length");
        }
        Self {
            revision: task.spec_revision,
            tracked,
            spec: task.spec.clone(),
            authority: task.authority.whole(),
            instructions: task.instructions.clone(),
            dependencies,
            llm: task.llm.clone(),
            change: c::Amendment {
                cadence: None,
                name: None,
                addressed: None,
                spec: None,
                wake: None,
                dependencies: None,
                authority: None,
                instructions: None,
                tracked: None,
                llm: None,
            },
        }
    }
    #[must_use]
    pub fn revision(&self) -> c::Revision {
        self.revision
    }
    #[must_use]
    pub fn moved(&self, task: &c::Task) -> bool {
        task.spec_revision != self.revision
    }
    pub fn address(&mut self, change: c::AddressChange) {
        self.change.addressed = Some(change);
    }
    /// Set a new cadence from the decision; the task document has no base cadence.
    pub fn cadence(&mut self, cadence: c::Cadence) {
        self.change.cadence = Some(cadence);
    }
    pub fn name(&mut self, name: c::Text) {
        self.change.name = Some(name);
    }
    pub fn track(&mut self, tracking: c::Tracking) {
        self.change.tracked = if tracking == self.tracked { None } else { Some(tracking) };
    }
    pub fn deadline(&mut self, deadline: Option<Wall>) -> Result<(), Cut> {
        let mut authority = self.authority_edit()?;
        authority.deadline = deadline;
        self.keep_authority(authority);
        Ok(())
    }
    /// Replace the lifetime task allowance, preserving every other authority control.
    pub fn tasks(&mut self, tasks: u32) -> Result<(), Cut> {
        let mut authority = self.authority_edit()?;
        authority.delegation.tasks = tasks;
        self.keep_authority(authority);
        Ok(())
    }
    /// Replace the spend allowance, preserving every other authority control.
    pub fn spend(&mut self, spend: u64) -> Result<(), Cut> {
        let mut authority = self.authority_edit()?;
        authority.spend = spend;
        self.keep_authority(authority);
        Ok(())
    }
    fn authority_edit(&self) -> Result<c::Authority, Cut> {
        match &self.change.authority {
            Some(authority) => Ok(authority.clone()),
            None => self.authority.clone().ok_or(Cut::Authority),
        }
    }
    fn keep_authority(&mut self, authority: c::Authority) {
        self.change.authority = if self.authority.as_ref() == Some(&authority) { None } else { Some(authority) };
    }
    pub fn instructions(&mut self, text: c::Text) {
        let same = match &self.instructions {
            Some(base) => !base.cut && base.bytes == text,
            None => text.bytes().is_empty(),
        };
        self.change.instructions = if same { None } else { Some(text) };
    }
    pub fn words(&mut self, words: c::Text) -> Result<(), Cut> {
        // Old words may be cut: they are replaced whole at the shown revision.
        // Preserve parameters and inputs only when those were supplied whole.
        let mut replacement = self.spec.clone();
        replacement.specification.words = c::DocumentText::complete(words.clone());
        let replacement = replacement.whole().ok_or(Cut::Spec)?;
        self.change.spec = if !self.spec.specification.words.cut && words == self.spec.specification.words.bytes {
            None
        } else {
            Some(replacement)
        };
        Ok(())
    }
    pub fn dependencies(&mut self, numbers: List<u64>) {
        self.change.dependencies = if numbers == self.dependencies { None } else { Some(numbers) };
    }
    pub fn llm(&mut self, choice: c::LlmChoice) {
        self.change.llm = if Some(&choice) == self.llm.as_ref() { None } else { Some(choice) };
    }
    #[must_use]
    pub fn amendment(&self) -> Option<Drafted> {
        if self.change.name.is_none() && self.change.tracked.is_none() && !spec_fields(&self.change) {
            return None;
        }
        Some(Drafted { revision: self.revision_for(&self.change), change: self.change.clone() })
    }

    /// A name or an existing priority, alone or together, needs no spec revision.
    #[must_use]
    pub fn revision_for(&self, change: &c::Amendment) -> Option<c::Revision> {
        let only_name_or_priority = match change.tracked {
            Some(c::Tracking::Tracked { .. }) => match self.tracked {
                c::Tracking::Tracked { .. } => true,
                c::Tracking::Untracked => false,
            },
            Some(c::Tracking::Untracked) => false,
            None => change.name.is_some(),
        };
        if only_name_or_priority && !spec_fields(change) { None } else { Some(self.revision) }
    }
}

fn spec_fields(change: &c::Amendment) -> bool {
    change.cadence.is_some()
        || change.addressed.is_some()
        || change.spec.is_some()
        || change.wake.is_some()
        || change.authority.is_some()
        || change.instructions.is_some()
        || change.dependencies.is_some()
        || change.llm.is_some()
}
