//! The watcher's rule approvals and owner notices (temper/docs/design/client/forge/records-stock.md, 1;
//! temper/docs/design/domain/forge/role-files.md, 9).
use crate::{Approvals, Domain, FollowNeed, Limits};
use alloc::boxed::Box;
use jig_domain_contract::settings::{PartyKind, Roster};
use skein_lib::{Env, List, Wall};
use temper_engine_domain_forge::settings;
use temper_engine_domain_views::approvals::{self, RoleNeed};

pub(super) fn document(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut crate::Decision,
    party: u64,
    rosters: &[Roster],
    signers: &[jig_domain_contract::parts::Signer],
) -> Approvals {
    let room = skein_lib::usize_of(env.limits.journal.result_bytes.max(env.limits.journal.transcript_bytes));
    let (stock, room) = approvals::stock_needs(&domain.forge, party, rosters, room);
    let (follows, room) = follow_needs(domain, env, party, room);
    let (role_files, room) = role_needs(domain, party, rosters, room);
    let mut rows = List::uncapped();
    let mut projects = skein_lib::Map::with_capacity(domain.limits.people.projects);
    for wait in domain.forge.approval_waits(env.wall, &env.limits.forge) {
        for roster in rosters {
            if roster.scope != wait.project {
                continue;
            }
            if !projects.contains_key(&wait.project) {
                let facts = super::super::page_reads::project(domain, env, decision, party, wait.project);
                projects.insert(wait.project, facts).expect("one facts answer per roster");
            }
            let Some(Some(facts)) = projects.get(&wait.project) else { break };
            let mut humans =
                skein_lib::Set::with_capacity(u32::try_from(roster.members.len()).expect("bounded roster"));
            for member in &roster.members {
                if member.kind == PartyKind::Person
                    && super::super::forge_route::forge_human(domain, wait.forge, member.number, &member.identity)
                {
                    humans.insert(member.number).expect("subset of the roster");
                }
            }
            if let Some(mut row) = approvals::row(&wait, party, facts.members.as_slice(), &humans, signers) {
                row.bound = sign_off_bound(domain, row.task);
                if let Some(context) = domain.forge.procedure_context(row.task)
                    && let Some(goal) = &context.goal
                {
                    row.goal = Some(goal.task);
                }
                rows.push(row).expect("bounded by live changes");
            }
            break;
        }
    }
    let bound = approvals::approval_rows(env.limits.forge.name_bytes, u32::try_from(room).expect("room from u32"));
    let mut document = approvals::cut(rows.into_boxed(), bound);
    document.follows = follows;
    document.stock = stock;
    document.role_files = role_files;
    document
}

fn sign_off_bound(domain: &Domain, task: u64) -> Option<Wall> {
    domain.forge.sign_off_bound(task)
}

const FOLLOW_NEEDS: u32 = 8;

fn follow_needs(domain: &Domain, env: &Env<Limits>, party: u64, mut room: usize) -> (Box<[FollowNeed]>, usize) {
    let mut rows = List::with_capacity(FOLLOW_NEEDS);
    for (_, row) in domain.forge.follow_rows() {
        let Some(task) = row.task else { continue };
        let Some(setting) = domain.forge.follow(row.project, row.follow) else { continue };
        if row.stopped.is_some()
            || setting.owner != settings::FollowOwner::Person(party)
            || !temper_engine_domain_procedures::follow::live(&domain.forge, task)
        {
            continue;
        }
        let Some(need) = approvals::follow_need(&domain.forge, env.limits.waits.sign_off, row, setting) else {
            continue;
        };
        let Some(left) = room.checked_sub(need.owned_bytes()) else { break };
        room = left;
        rows.push(need).expect("bounded follow owner asks");
        if rows.room() == 0 {
            break;
        }
    }
    (rows.into_boxed(), room)
}

/// One row per outstanding refusal, by project and file name, for person owners.
fn role_needs(domain: &Domain, party: u64, rosters: &[Roster], mut room: usize) -> (Box<[RoleNeed]>, usize) {
    use crate::route::forge_route::role_files;
    use temper_client_protocol_wire::v1::CEILINGS;
    use temper_engine_domain_forge::{InForce, text};

    let mut rows = List::with_capacity(CEILINGS.approvals_role_files);
    for roster in rosters {
        if !approvals::person_owner(roster, party) {
            continue;
        }
        let InForce::Revision(_) = domain.forge.temper_in_force(roster.scope) else { continue };
        for failure in &domain.role_refusals(roster.scope) {
            let words = skein_lib::bytes::utf8_replaced(&failure.words);
            let row = RoleNeed {
                project: roster.scope,
                path: role_files::path(&failure.name),
                act: failure.act,
                commit: failure.commit,
                words: text::fit(&words, skein_lib::usize_of(CEILINGS.role_file_need_words), "…".as_bytes()),
                since: failure.since,
            };
            let Some(left) = room.checked_sub(row.owned_bytes()) else { return (rows.into_boxed(), room) };
            room = left;
            rows.push(row).expect("bounded role notices");
            if rows.room() == 0 {
                return (rows.into_boxed(), room);
            }
        }
    }
    (rows.into_boxed(), room)
}

#[cfg(test)]
mod tests;
