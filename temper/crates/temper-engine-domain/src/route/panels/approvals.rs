//! The watcher's rule approvals and follows waiting on that person (domain/forge/waits.md, 4 and 12).
use crate::{Approvals, Domain, FollowNeed, Limits};
use alloc::boxed::Box;
use skein_lib::{Decimal, Env, List, Wall, bytes};
use temper_engine_domain_forge::{self as forge, settings};

pub(super) fn document(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut crate::Decision,
    party: u64,
    rosters: &[jig_domain_contract::settings::Roster],
    signers: &[jig_domain_contract::parts::Signer],
) -> Approvals {
    use temper_engine_domain_views::approvals;
    let (follows, bytes) = follow_needs(domain, env, party);
    let delivery_bytes = env.limits.journal.result_bytes.max(env.limits.journal.transcript_bytes);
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
                if member.kind == jig_domain_contract::settings::PartyKind::Person
                    && super::super::forge_route::forge_human(domain, wait.forge, member.number, &member.identity)
                {
                    humans.insert(member.number).expect("subset of the roster");
                }
            }
            if let Some(mut row) =
                approvals::row(&domain.forge, &wait, party, facts.members.as_slice(), &humans, signers)
            {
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
    let mut document = approvals::cut(
        rows.into_boxed(),
        approvals::approval_rows(
            env.limits.forge.name_bytes,
            delivery_bytes.saturating_sub(u32::try_from(bytes).unwrap_or(u32::MAX)),
        ),
    );
    document.follows = follows;
    document
}

fn sign_off_bound(domain: &Domain, task: u64) -> Option<Wall> {
    domain.forge.sign_off_bound(task)
}

const FOLLOW_NEEDS: u32 = 8;

fn follow_needs(domain: &Domain, env: &Env<Limits>, party: u64) -> (Box<[FollowNeed]>, usize) {
    let mut rows = List::with_capacity(FOLLOW_NEEDS);
    let room = skein_lib::usize_of(env.limits.journal.result_bytes.max(env.limits.journal.transcript_bytes));
    let mut bytes = 0_usize;
    for (_, row) in domain.forge.follow_rows() {
        let Some(task) = row.task else { continue };
        let Some(setting) = domain.forge.follow(row.project, row.follow) else { continue };
        if row.stopped.is_some()
            || setting.owner != settings::FollowOwner::Person(party)
            || !temper_engine_domain_procedures::follow::live(&domain.forge, task)
        {
            continue;
        }
        let Some(need) = follow_need(domain, env, row, setting) else { continue };
        let size = bytes.saturating_add(need.owned_bytes());
        if size > room {
            break;
        }
        bytes = size;
        rows.push(need).expect("bounded follow owner asks");
        if rows.room() == 0 {
            break;
        }
    }
    (rows.into_boxed(), bytes)
}

fn follow_need(
    domain: &Domain,
    env: &Env<Limits>,
    row: &forge::FollowRow,
    setting: &settings::Follow,
) -> Option<FollowNeed> {
    let (entry, since, others) = domain.forge.follow_owner_wait(row)?;
    let forge::FollowState::Ended(words) = &entry.state else { return None };
    let source = domain.forge.repository(setting.source.repository)?;
    let target = domain.forge.repository(setting.target.repository)?;
    let title = bytes::concat(&[
        b"follow ",
        Decimal::of(u64::from(row.follow)).as_bytes(),
        b": ",
        &source.owner,
        b"/",
        &source.name,
        b" ",
        branch(&setting.source.branch, &source.landing),
        " → ".as_bytes(),
        &target.owner,
        b"/",
        &target.name,
        b" ",
        branch(&setting.target.branch, &target.landing),
    ]);
    Some(FollowNeed {
        project: row.project,
        follow: row.follow,
        task: row.task,
        title: forge::text::fit(&title, 256, "…".as_bytes()),
        after: entry.after,
        change: entry.change,
        words: forge::text::fit(words, 512, "…".as_bytes()),
        others,
        since,
        bound: Wall::from_nanos(since.as_nanos().saturating_add(env.limits.waits.sign_off.as_nanos())),
    })
}

fn branch<'a>(named: &'a [u8], landing: &'a [u8]) -> &'a [u8] {
    if named.is_empty() { landing } else { named }
}

#[cfg(test)]
mod tests;
