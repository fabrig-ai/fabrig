//! A person's hand on what a change may spend and delegate: the tasks, depth and spend its authority allows.
use crate::D;
use crate::agents::live;
use jig_domain_contract::ops::{Amending, Op};
use jig_domain_people as people;

/// What a person changes of a task's authority; what is left `None` stays as it is.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Allow {
    /// The tasks it may make over its life.
    pub tasks: Option<u32>,
    /// How deep its delegation may go.
    pub depth: Option<u32>,
    /// What it may spend.
    pub spend: Option<u64>,
}

impl D {
    /// The person amends the task's authority, as its page's amendment does: the allowance `allow` names, the
    /// rest as it was. A change held past a bound goes on only once released with more room.
    pub fn allow(&mut self, task: u64, allow: Allow) {
        let row = live(&self.world, task);
        let revision = row.revisions.spec;
        let mut authority = jig_domain_core::authority_to_people(&jig_domain_core::tasks_authority(&row.authority))
            .expect("the task's authority is in a person's words");
        if let Some(tasks) = allow.tasks {
            authority.delegation.tasks = tasks;
        }
        if let Some(depth) = allow.depth {
            authority.delegation.depth = depth;
        }
        if let Some(spend) = allow.spend {
            authority.spend = spend;
        }
        let amendment = people::Amendment {
            tracked: None,
            addressed: None,
            instructions: None,
            spec: None,
            wake: None,
            dependencies: None,
            authority: Some(authority),
            llm: None,
            reason: b"More room for the change".as_slice().into(),
            cadence: None,
            name: None,
        };
        let change = Amending::People { amendment: Box::new(amendment), release: None };
        self.act_on(task, Op::Amend { task, revision, change });
    }
}
