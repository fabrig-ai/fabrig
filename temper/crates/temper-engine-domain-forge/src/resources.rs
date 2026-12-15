//! Resource roles and hold admission (jig's domain/connectors.md, section 3).
//! Forge repositories expose no counted pool resources. Landing branches and
//! participating objects are shared; private task branches have one holder.
use crate::{Access, Domain, Name, Role, What};
pub use temper_engine_domain_forge_vocabulary::resources::*;

impl Domain {
    /// The landing borrows this existing train branch to push, never to delete it.
    pub(crate) fn landing_holds_train(&self, task: u64, name: &Name) -> bool {
        let Some(row) = self.landing(task) else { return false };
        let Some(member) = row.landing.members.first() else { return false };
        row.direct
            && member.repository.forge == name.forge
            && member.repository.repository == name.repository
            && crate::items::branch_bytes(name).as_deref() == Some(row.landing.branch.as_ref())
    }

    /// Report each named resource from adopted repository facts.
    #[must_use]
    pub fn resource_facts(&self, name: &Name) -> Option<(Access, HoldKind)> {
        let repository =
            self.repository(skein_forge::api::Repository { forge: name.forge, repository: name.repository })?;
        if !repository.kinds.read {
            return Some((Access::Unavailable, HoldKind::Shared));
        }
        if repository.role == Role::Context {
            return Some((Access::Context, HoldKind::Shared));
        }
        match &name.what {
            What::Branch(_) => {
                let own = crate::items::branch_starts_with(name, &repository.prefix);
                Some(
                    if let Some(hold) = self.hold(name)
                        && self.landing_holds_train(hold.task, name)
                    {
                        (if own { Access::Owned } else { Access::Participant }, BRANCH_HOLD)
                    } else if crate::items::goal_branch(name, &repository.prefix).is_some() {
                        (Access::Owned, GOAL_BRANCH_HOLD)
                    } else if own {
                        (Access::Owned, BRANCH_HOLD)
                    } else {
                        (Access::Participant, HoldKind::Shared)
                    },
                )
            }
            What::Repository => Some((
                match repository.role {
                    Role::Owned => Access::Owned,
                    Role::Adopted | Role::Fork => Access::Participant,
                    Role::Context => Access::Context,
                },
                HoldKind::Shared,
            )),
            What::Pull(number) => {
                let mut own = false;
                for (_, row) in &self.changes {
                    if row.repository == repository.provider && row.pull == Some(*number) {
                        own = true;
                    }
                }
                Some((if own { Access::Owned } else { Access::Participant }, HoldKind::Shared))
            }
            What::Issue(number) => {
                let mut own = false;
                for (_, row) in &self.issues {
                    if row.repository == repository.provider && row.number == Some(*number) {
                        own = true;
                    }
                }
                Some((if own { Access::Owned } else { Access::Participant }, HoldKind::Shared))
            }
        }
    }
}
