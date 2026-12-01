//! The watcher's rule approvals and follows waiting on that person (domain/forge/waits.md, 4 and 12).
use crate::{Approvals, Domain, FollowNeed, Limits};
use alloc::boxed::Box;
use jig_domain_core::{AtBound, Bound, WaitKind};
use skein_lib::{Decimal, Env, List, Wall, bytes};
use temper_engine_domain_forge::{self as forge, settings};

pub(super) fn document(domain: &Domain, env: &Env<Limits>, party: u64) -> Approvals {
    let (follows, bytes) = follow_needs(domain, env, party);
    let delivery_bytes = env.limits.journal.result_bytes.max(env.limits.journal.transcript_bytes);
    let mut document = temper_engine_domain_views::approvals::document(
        domain.core(),
        &domain.forge,
        &env.limits.forge,
        env.wall,
        party,
        delivery_bytes.saturating_sub(u32::try_from(bytes).unwrap_or(u32::MAX)),
    );
    for row in &mut document.rows {
        row.bound = sign_off_bound(domain, row.task);
    }
    document.follows = follows;
    document
}

fn sign_off_bound(domain: &Domain, task: u64) -> Option<Wall> {
    for wait in domain.engine.task_wait_facts(task) {
        if wait.kind == WaitKind::SignOff
            && let Bound::At { at, then: AtBound::Overdue } = wait.bound
        {
            return Some(at);
        }
    }
    None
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
            || !super::super::forge_route::follow_route::live(domain, task)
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
