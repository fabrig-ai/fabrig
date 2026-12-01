//! Each watcher's changes waiting on a person's approval (domain/forge/change/questions.md, 2).
use crate::{Domain, Limits};
use alloc::boxed::Box;
use jig_domain_core::{AtBound, Bound, WaitKind};
use jig_domain_people::Role;
use skein_lib::{Decimal, Env, List, Wall, bytes};
use temper_engine_domain_forge::{self as forge, settings};
use temper_engine_domain_translate::forge_people;

use crate::{ApprovalPerson, ApprovalRow, ApprovalSet, ApprovalSize, Approvals, FollowNeed, YourReview};

/// The watcher's approvals (domain/forge/change/questions.md, 2).
pub(super) fn document(domain: &Domain, env: &Env<Limits>, party: u64) -> Approvals {
    let mut rows = List::uncapped();
    for wait in domain.forge.approval_waits(env.wall, &env.limits.forge) {
        if let Some(row) = row(domain, &wait, party) {
            rows.push(row).expect("approval waits are bounded by live changes");
        }
    }
    let (follows, bytes) = follow_needs(domain, env, party);
    let mut document = cut(rows.into_boxed(), crate::room::approval_rows(&env.limits, bytes));
    document.follows = follows;
    document
}

fn cut(rows: Box<[ApprovalRow]>, bound: u32) -> Approvals {
    let mut kept = List::with_capacity(bound);
    let mut more = 0_u32;
    for row in rows {
        if kept.len() < bound {
            kept.push(row).expect("bounded approvals document");
        } else {
            more = more.saturating_add(1);
        }
    }
    Approvals { rows: kept.into_boxed(), more, follows: Box::new([]) }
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
            || !super::forge_route::follow_route::live(domain, task)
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

/// One wait as `party` sees it, or none (domain/forge/change/questions.md, 2).
#[expect(
    clippy::too_many_lines,
    reason = "the watcher-specific approval carries both signer eligibility and forge size"
)]
pub(super) fn row(domain: &Domain, wait: &forge::ApprovalWait, party: u64) -> Option<ApprovalRow> {
    let role = domain.engine.core().people.role(party, wait.project)?;
    let mut chosen = None;
    for approval in &wait.short {
        if approval.role == role.number() {
            chosen = Some(approval);
            break;
        }
    }
    let approval = match chosen {
        Some(approval) => approval,
        None => match role {
            Role::Owner => wait.short.first()?,
            Role::Maintainer | Role::Member | Role::Observer | Role::Policy { .. } => return None,
        },
    };
    for review in &approval.counted {
        if review.person == party {
            return None;
        }
    }
    let eligible =
        forge_people::eligible_members(&domain.core().people, &domain.forge, wait.project, wait.forge, approval.role);
    let mut signed = List::with_capacity(8);
    for review in approval.counted.iter().take(8) {
        signed.push(person(domain, review.person)).expect("eight signed people");
    }
    let mut can_sign = List::with_capacity(8);
    let mut can_sign_more = 0_u32;
    if eligible.as_slice().contains(&party) {
        can_sign.push(person(domain, party)).expect("watcher first");
    }
    for &member in &eligible {
        if member == party {
            continue;
        }
        let mut counted = false;
        for review in &approval.counted {
            if review.person == member {
                counted = true;
                break;
            }
        }
        if counted {
            continue;
        }
        if can_sign.len() < 8 {
            can_sign.push(person(domain, member)).expect("eight eligible people");
        } else {
            can_sign_more = can_sign_more.saturating_add(1);
        }
    }
    let yours = if eligible.len() < approval.required {
        YourReview::TooFew
    } else if !forge_people::forge_human(&domain.core().people, &domain.forge, wait.project, wait.forge, party) {
        YourReview::NoAccount
    } else if approval.role != role.number() {
        YourReview::OtherRole
    } else {
        YourReview::Counts
    };
    let mut sets = List::with_capacity(6);
    let classes = domain.forge.project_classes(wait.project);
    for number in 1_u8..=6 {
        let bit = 1_u8.checked_shl(u32::from(number.saturating_sub(1))).expect("six path sets");
        if approval.sets & bit == 0 {
            continue;
        }
        let mut name: Box<[u8]> = Box::default();
        for set in &classes.sets {
            if set.number == number {
                name.clone_from(&set.name);
                break;
            }
        }
        sets.push(ApprovalSet { number, name }).expect("six path sets");
    }
    Some(ApprovalRow {
        task: wait.task,
        project: wait.project,
        goal: super::public::public_goal(domain, wait.task),
        forge: wait.forge,
        owner: wait.owner.clone(),
        name: wait.name.clone(),
        pull: wait.pull,
        title: wait.title.clone(),
        since: wait.since,
        scope: approval.scope,
        rule: approval.rule,
        role: approval.role,
        required: approval.required,
        counted: u32::try_from(approval.counted.len()).expect("bounded counted people"),
        sets: sets.into_boxed(),
        whole: wait.whole,
        yours,
        signed: signed.into_boxed(),
        can_sign: can_sign.into_boxed(),
        can_sign_more,
        size: match wait.size {
            Some(size) => Some(narrow(size)),
            None => None,
        },
        bound: sign_off_bound(domain, wait.task),
    })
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

fn person(domain: &Domain, person: u64) -> ApprovalPerson {
    let name = match domain.engine.core().people.identity(person) {
        Some(identity) => {
            let name = if identity.name.is_empty() { &identity.login } else { &identity.name };
            Box::from(bytes::utf8_prefix(name, 64))
        }
        None => Box::default(),
    };
    ApprovalPerson { person, name }
}

fn narrow(size: skein_forge::api::Size) -> ApprovalSize {
    ApprovalSize {
        files: u32::try_from(size.files).unwrap_or(u32::MAX),
        additions: u32::try_from(size.additions).unwrap_or(u32::MAX),
        deletions: u32::try_from(size.deletions).unwrap_or(u32::MAX),
        cut: size.files > u64::from(u32::MAX)
            || size.additions > u64::from(u32::MAX)
            || size.deletions > u64::from(u32::MAX),
    }
}

/// Whether a proposal sets an enforcing approval covering an owned forge's writable repository
/// (domain/forge/change/questions.md, 2), judged as approval eligibility is (8.9).
pub(super) fn owned_approval(domain: &Domain, items: &[(settings::SettingKey, settings::Edit)]) -> bool {
    for (key, edit) in items {
        if key.kind != 1 && key.kind != 2 {
            continue;
        }
        let settings::Edit::Set(value) = edit else { continue };
        let settings::Value::Rule(rule) = &value.value else { continue };
        if !rule.enforce || rule.approvals.is_empty() {
            continue;
        }
        for &project in &domain.engine.core().projects {
            if key.scope != 0 && key.scope != project {
                continue;
            }
            for repository in domain.forge.writable_repositories(project) {
                let Some(forge) = domain.forge.configured(repository.provider.forge) else { continue };
                if forge.mode == forge::Mode::Owned && forge_people::covers_repository(rule, repository) {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
pub(crate) mod tests;
