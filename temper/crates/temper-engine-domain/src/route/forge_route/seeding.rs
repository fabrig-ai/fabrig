//! The forge's continuations on the procedures port (jig/docs/design/domain/engine/peers.md, 5.1).
use super::{
    Box, Domain, Env, Limits, List, follow_route, forge, landing, landing_route, status_route, tier_route, way_catch_up,
};
use jig_domain_contract::procedures;
use skein_forge::api::Commit;

/// The local draft that waits for an engine reply. It never enters the engine or a commit.
pub(in crate::route) enum Draft {
    QueueRepair { owner: u64 },
    CatchUp { target: way_catch_up::Target, commit: Commit, context: procedures::DelegationContext },
    Landing { task: u64, members: List<landing::Member>, words: List<u8>, branch: Box<[u8]> },
    Tier(tier_route::Draft),
    Status { project: u32, party: u64, words: List<u8> },
    Follow { row: forge::FollowRow, owner: forge::settings::FollowOwner, words: List<u8> },
}

/// Whether the continuation queued a task. The queue repair and landing routes use this
/// result before choosing their next step; other routes send their refusals themselves.
pub(in crate::route) fn seeded(
    domain: &mut Domain,
    env: &Env<Limits>,
    draft: Draft,
    seed: Option<Box<procedures::RepairSeed>>,
    delegation: Option<&procedures::DelegationContext>,
) -> bool {
    match draft {
        Draft::QueueRepair { owner } => match seed {
            Some(seed) => super::queue_repair_seeded(domain, env, owner, *seed),
            None => false,
        },
        Draft::CatchUp { target, commit, context } => way_catch_up::seeded(domain, env, target, commit, &context, seed),
        Draft::Landing { task, members, words, branch } => match seed {
            Some(seed) => landing_route::seeded(domain, env, task, members, words, branch, *seed),
            None => false,
        },
        Draft::Tier(draft) => draft.seeded(domain, env, seed),
        Draft::Status { project, party, words } => {
            status_route::seeded(domain, env, project, party, words.as_slice(), seed)
        }
        Draft::Follow { row, owner, words } => match seed {
            Some(seed) => follow_route::seeded(domain, env, row, owner, words, *seed, delegation),
            None => false,
        },
    }
}

/// Procedure delegation takes its ceilings and accounting from its offered context.
pub(super) fn delegation(row: &jig_domain_contract::ops::RunContext) -> procedures::DelegationContext {
    procedures::DelegationContext {
        project: row.project,
        requester: row.requester,
        deciding: false,
        authority: row.authority.clone(),
        numbers: row.numbers,
        tasks_left: row.tasks_left,
    }
}
