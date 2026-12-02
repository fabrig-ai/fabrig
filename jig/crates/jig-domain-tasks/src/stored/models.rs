//! Effective authorities follow configured names (jig/docs/design/protocol/store/records.md, 1).
//! Choices follow them in the returning decision (jig/docs/design/domain/engine/settings-catalogue.md, 1).

use alloc::boxed::Box;
use jig_domain_contract::ModelMoves;

#[expect(clippy::large_enum_variant, reason = "the stored bit table stays on the stack, once per decoded row")]
pub(crate) enum Mapping {
    Stored([u64; 64]),
    Returning(Box<ModelMoves>),
}

impl Mapping {
    fn authority(&self, value: &mut crate::Authority) -> bool {
        let before = value.models;
        value.models = match self {
            Self::Stored(moved) => before.remap(moved),
            Self::Returning(moved) => moved.models(before),
        };
        value.models != before
    }

    fn llm(&self, choice: &mut Option<crate::LlmChoice>) -> bool {
        match self {
            Self::Stored(_) => false, // The store reads choices by number, as written.
            Self::Returning(moved) => match choice {
                Some(choice) if names_move(choice, moved) => {
                    moved.llm(choice);
                    true
                }
                Some(_) | None => false,
            },
        }
    }

    fn member(&self, member: &mut crate::New) -> bool {
        self.authority(&mut member.authority) | self.llm(&mut member.llm)
    }

    fn members(&self, batch: &mut [crate::New]) -> bool {
        let mut changed = false;
        for member in batch {
            changed |= self.member(member);
            if let Some(recurring) = &mut member.recurring {
                for nested in &mut recurring.batch {
                    changed |= self.member(nested);
                }
            }
        }
        changed
    }

    fn amendment(&self, value: &mut crate::Amendment) -> bool {
        let mut changed = self.llm(&mut value.llm);
        if let Some(value) = &mut value.authority {
            changed |= self.authority(value);
        }
        changed
    }

    fn proposal(&self, value: &mut crate::Proposal) -> bool {
        match &mut value.action {
            crate::ProposalAction::Batch(batch) => self.members(batch),
            crate::ProposalAction::Amend { amendment, .. } => self.amendment(amendment),
            crate::ProposalAction::Widen { authority, .. }
            | crate::ProposalAction::Effect { authority, .. }
            | crate::ProposalAction::ProcedureEffect { authority, .. } => self.authority(authority),
            crate::ProposalAction::Settings { .. }
            | crate::ProposalAction::ReleasePlaced { .. }
            | crate::ProposalAction::Release { .. } => false,
        }
    }

    fn person(&self, value: &mut crate::PersonProposal) -> bool {
        match &mut value.action {
            crate::PersonAction::Settings { .. } => false,
            crate::PersonAction::Batch(batch) => self.members(batch),
            crate::PersonAction::Amend { amendment, .. } => self.amendment(amendment),
        }
    }

    fn recurring(&self, row: &mut crate::TaskRecord) -> bool {
        if let Some(part) = row.procedure_mut()
            && let Some(value) = &mut part.recurring
        {
            return self.members(&mut value.template.batch);
        }
        false
    }

    pub(crate) fn returning_task(&self, row: &mut crate::TaskRecord) -> bool {
        let mut changed = self.authority(&mut row.authority);
        if let Some(agent) = row.agent_mut() {
            changed |= self.llm(&mut agent.llm);
        }
        if let Some(proposal) = &mut row.proposal {
            match proposal.state {
                crate::ProposalState::Pending { .. } => changed |= self.proposal(proposal),
                crate::ProposalState::Accepted { .. }
                | crate::ProposalState::Rejected { .. }
                | crate::ProposalState::Withdrawn => {}
            }
        }
        changed | self.recurring(row)
    }

    pub(crate) fn returning_person(&self, row: &mut crate::PersonProposal) -> bool {
        row.state.pending_since().is_some() && self.person(row)
    }
}

fn names_move(choice: &crate::LlmChoice, moved: &ModelMoves) -> bool {
    for movement in &moved.moves {
        if names(choice.main, &choice.subagents, movement.from) {
            return true;
        }
        if let Some(later) = &choice.later
            && names(later.main, &later.subagents, movement.from)
        {
            return true;
        }
    }
    false
}

fn names(main: crate::ModelEffort, subagents: &[crate::ModelEffort], model: u8) -> bool {
    if main.model == model {
        return true;
    }
    for choice in subagents {
        if choice.model == model {
            return true;
        }
    }
    false
}

impl crate::Stored {
    /// Remap every retained effective authority (jig/docs/design/protocol/store/records.md, 1).
    pub fn remap_models(&mut self, moved: &[u64; 64]) {
        let mapping = Mapping::Stored(*moved);
        match self {
            crate::Stored::Live(row) | crate::Stored::Ended(row) => {
                mapping.authority(&mut row.authority);
                if let Some(value) = &mut row.proposal {
                    mapping.proposal(value);
                }
                mapping.recurring(row);
            }
            crate::Stored::LiveCold { authority, .. } => {
                mapping.authority(authority);
            }
            crate::Stored::PersonProposal(row) | crate::Stored::DecidedProposal(row) => {
                mapping.person(row);
            }
            crate::Stored::History(row) => {
                if let Some(value) = &mut row.proposal {
                    mapping.proposal(value);
                }
                if let Some(value) = &mut row.amendment {
                    mapping.authority(&mut value.before.authority);
                    mapping.authority(&mut value.after.authority);
                }
            }
            crate::Stored::Work(_)
            | crate::Stored::Summary(_)
            | crate::Stored::Retention(_)
            | crate::Stored::Update(_)
            | crate::Stored::Result(_)
            | crate::Stored::EndedByParty(_)
            | crate::Stored::EndedByProject(_)
            | crate::Stored::EndedDelegate(_)
            | crate::Stored::Delegate(_)
            | crate::Stored::Activity(_)
            | crate::Stored::Attempt(_)
            | crate::Stored::Hold(_)
            | crate::Stored::ClosedLedger(_)
            | crate::Stored::PlacedHold(_)
            | crate::Stored::Stub(_)
            | crate::Stored::Ledger(_)
            | crate::Stored::Writer(_)
            | crate::Stored::Pool(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::Models;

    #[test]
    fn remap_preserves_all_and_translates_named_bits() {
        let mut moved = [0; 64];
        moved[0] = 2;
        moved[1] = 2;
        moved[63] = 4;
        for (before, after) in [
            (Models::All, Models::All),
            (Models::Named(3), Models::Named(2)),
            (Models::Named(4), Models::Named(0)),
            (Models::Named(1 << 63), Models::Named(4)),
            (Models::Named(0), Models::Named(0)),
        ] {
            assert_eq!(before.remap(&moved), after);
        }
    }
}
