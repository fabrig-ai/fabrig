//! The part of a party's act compared under its key and kept with its answer (domain/operations.md, 1).
use crate::{ApplicationScope, Holding};
use jig_domain_contract::ops::Op;
use skein_lib::List;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PartyIntent {
    pub scope: ApplicationScope,
    pub ops: List<Op>,
    pub compound: bool,
}

impl PartyIntent {
    /// One operation, not an explicitly grouped request.
    #[must_use]
    pub fn one(scope: ApplicationScope, op: Op) -> Self {
        let mut ops = List::with_capacity(1);
        ops.push(op).expect("one operation");
        Self { scope, ops, compound: false }
    }

    /// An operation that was requested alone, not part of a compound.
    #[must_use]
    pub fn single(&self) -> Option<&Op> {
        if let [op] = self.ops.as_slice()
            && !self.compound
        {
            Some(op)
        } else {
            None
        }
    }

    /// The project named by this request, excluding deployment and own scope.
    #[must_use]
    pub fn named_project(&self) -> Option<u32> {
        match self.scope {
            ApplicationScope::Project(project) => Some(project),
            ApplicationScope::Deployment | ApplicationScope::Own => None,
        }
    }

    /// The project number used to consult roles and route a decision.
    #[must_use]
    pub fn project(&self) -> u32 {
        self.named_project().unwrap_or(crate::DEPLOYMENT)
    }

    /// A roster replacement borrows the members checked and linked by people.
    #[must_use]
    pub fn roster(&self) -> Option<(u32, &[Holding])> {
        if let Some(Op::SetRoles { holdings }) = self.single() { Some((self.named_project()?, holdings)) } else { None }
    }
}
