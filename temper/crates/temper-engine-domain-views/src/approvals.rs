//! Each watcher's changes waiting on a person's approval (domain/forge/change/questions.md, 2).
use alloc::boxed::Box;
use jig_domain_core::Core;
use jig_domain_people::{self as people, Role};
use skein_lib::{List, Wall, bytes};
use temper_engine_domain_forge::{self as forge, settings};
use temper_engine_domain_translate::forge_people;

mod rows;
pub use rows::{ApprovalPerson, ApprovalRow, ApprovalSet, ApprovalSize, Approvals, FollowNeed, YourReview};

/// The watcher's approvals (domain/forge/change/questions.md, 2).
#[must_use]
pub fn document(
    core: &Core,
    forge: &forge::Domain,
    limits: &forge::Limits,
    wall: Wall,
    party: u64,
    delivery_bytes: u32,
) -> Approvals {
    let mut rows = List::uncapped();
    for wait in forge.approval_waits(wall, limits) {
        if let Some(row) = row(core, forge, &wait, party) {
            rows.push(row).expect("approval waits are bounded by live changes");
        }
    }
    cut(rows.into_boxed(), approval_rows(limits.name_bytes, delivery_bytes))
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

/// One wait as `party` sees it, or none (domain/forge/change/questions.md, 2).
fn row(core: &Core, forge: &forge::Domain, wait: &forge::ApprovalWait, party: u64) -> Option<ApprovalRow> {
    let role = core.people.role(party, wait.project)?;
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
    let eligible = forge_people::eligible_members(&core.people, forge, wait.project, wait.forge, approval.role);
    let mut signed = List::with_capacity(8);
    for review in approval.counted.iter().take(8) {
        signed.push(person(&core.people, review.person)).expect("eight signed people");
    }
    let mut can_sign = List::with_capacity(8);
    let mut can_sign_more = 0_u32;
    if eligible.as_slice().contains(&party) {
        can_sign.push(person(&core.people, party)).expect("watcher first");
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
            can_sign.push(person(&core.people, member)).expect("eight eligible people");
        } else {
            can_sign_more = can_sign_more.saturating_add(1);
        }
    }
    let yours = if eligible.len() < approval.required {
        YourReview::TooFew
    } else if !forge_people::forge_human(&core.people, forge, wait.project, wait.forge, party) {
        YourReview::NoAccount
    } else if approval.role != role.number() {
        YourReview::OtherRole
    } else {
        YourReview::Counts
    };
    let mut sets = List::with_capacity(6);
    let classes = forge.project_classes(wait.project);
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
        goal: crate::task_lineage::public_goal(core, wait.task),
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
        size: narrow(wait.size),
        bound: None,
    })
}

fn person(people: &people::Domain, person: u64) -> ApprovalPerson {
    let name = match people.identity(person) {
        Some(identity) => {
            let name = if identity.name.is_empty() { &identity.login } else { &identity.name };
            Box::from(bytes::utf8_prefix(name, 64))
        }
        None => Box::default(),
    };
    ApprovalPerson { person, name }
}

fn narrow(size: Option<skein_forge::api::Size>) -> Option<ApprovalSize> {
    let size = size?;
    Some(ApprovalSize {
        files: u32::try_from(size.files).unwrap_or(u32::MAX),
        additions: u32::try_from(size.additions).unwrap_or(u32::MAX),
        deletions: u32::try_from(size.deletions).unwrap_or(u32::MAX),
        cut: size.files > u64::from(u32::MAX)
            || size.additions > u64::from(u32::MAX)
            || size.deletions > u64::from(u32::MAX),
    })
}

/// Whether a proposal sets an enforcing approval covering an owned forge's writable repository
/// (domain/forge/change/questions.md, 2), judged as approval eligibility is (8.9).
#[must_use]
pub fn owned_approval(core: &Core, forge: &forge::Domain, items: &[(settings::SettingKey, settings::Edit)]) -> bool {
    for (key, edit) in items {
        if key.kind != 1 && key.kind != 2 {
            continue;
        }
        let settings::Edit::Set(value) = edit else { continue };
        let settings::Value::Rule(rule) = &value.value else { continue };
        if !rule.enforce || rule.approvals.is_empty() {
            continue;
        }
        for &project in &core.projects {
            if key.scope != 0 && key.scope != project {
                continue;
            }
            for repository in forge.writable_repositories(project) {
                let Some(forge) = forge.configured(repository.provider.forge) else { continue };
                if forge.mode == forge::Mode::Owned && forge_people::covers_repository(rule, repository) {
                    return true;
                }
            }
        }
    }
    false
}

/// Approvals fit the wire and one whole delivery at the largest row (domain/forge/change/questions.md, 2).
fn approval_rows(name_bytes: u32, delivery_bytes: u32) -> u32 {
    let row = u32::try_from(size_of::<ApprovalRow>())
        .expect("approval row size fits u32")
        .saturating_add(name_bytes.saturating_mul(2))
        .saturating_add(u32::try_from(forge::LOGGED_TITLE_BYTES).expect("bounded title"))
        .saturating_add(
            u32::try_from(size_of::<ApprovalSet>())
                .expect("approval set size fits u32")
                .saturating_add(40)
                .saturating_mul(6),
        )
        .saturating_add(
            u32::try_from(size_of::<ApprovalPerson>())
                .expect("approval person size fits u32")
                .saturating_add(64)
                .saturating_mul(16),
        );
    delivery_bytes.checked_div(row).expect("an approval row has fields").min(32)
}

#[cfg(test)]
pub(crate) mod tests;
