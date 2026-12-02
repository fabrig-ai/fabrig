//! Each watcher's changes waiting on a person's approval (domain/forge/change/questions.md, 2).
use alloc::boxed::Box;
use jig_domain_core::{documents::Member, people::Role};
use skein_lib::{Decimal, List, Wall, bytes};
use temper_engine_domain_forge::{self as forge, settings};

mod rows;
pub use rows::{ApprovalPerson, ApprovalRow, ApprovalSet, ApprovalSize, Approvals, FollowNeed, YourReview};

#[must_use]
pub fn cut(rows: Box<[ApprovalRow]>, bound: u32) -> Approvals {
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

/// Fit approval rows in the space left by the follow questions.
#[must_use]
pub fn with_follows(
    rows: Box<[ApprovalRow]>,
    follows: Box<[FollowNeed]>,
    follow_bytes: usize,
    name_bytes: u32,
    delivery_bytes: u32,
) -> Approvals {
    let room = delivery_bytes.saturating_sub(u32::try_from(follow_bytes).unwrap_or(u32::MAX));
    let mut document = cut(rows, approval_rows(name_bytes, room));
    document.follows = follows;
    document
}

/// Draw a person's standing Follow question from the observed owner wait.
#[must_use]
pub fn follow_need(
    forge: &forge::Domain,
    sign_off: skein_lib::Duration,
    row: &forge::FollowRow,
    setting: &settings::Follow,
) -> Option<FollowNeed> {
    let (entry, since, others) = forge.follow_owner_wait(row)?;
    let forge::FollowState::Ended(words) = &entry.state else { return None };
    let source = forge.repository(setting.source.repository)?;
    let target = forge.repository(setting.target.repository)?;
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
        bound: Wall::from_nanos(since.as_nanos().saturating_add(sign_off.as_nanos())),
    })
}

fn branch<'a>(named: &'a [u8], landing: &'a [u8]) -> &'a [u8] {
    if named.is_empty() { landing } else { named }
}

/// One wait as `party` sees it, or none (domain/forge/change/questions.md, 2).
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "the approval row names its eligibility, counted signatures and path sets together"
)]
pub fn row(
    forge: &forge::Domain,
    wait: &forge::ApprovalWait,
    party: u64,
    members: &[Member],
    humans: &skein_lib::Set<u64>,
    signers: &[jig_domain_contract::parts::Signer],
) -> Option<ApprovalRow> {
    let mut role = None;
    for member in members {
        if member.party == party {
            role = Some(member.role);
            break;
        }
    }
    let role = role?;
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
    let mut eligible = List::with_capacity(u32::try_from(members.len()).expect("bounded roster"));
    for member in members {
        if member.role.number() == approval.role && humans.contains(&member.party) {
            eligible.push(member.party).expect("subset of the project roster");
        }
    }
    let mut signed = List::with_capacity(8);
    for review in approval.counted.iter().take(8) {
        signed.push(signer(members, signers, wait.project, review.person)).expect("eight signed people");
    }
    let mut can_sign = List::with_capacity(8);
    let mut can_sign_more = 0_u32;
    if eligible.as_slice().contains(&party) {
        can_sign.push(person(members, party)).expect("watcher first");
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
            can_sign.push(person(members, member)).expect("eight eligible people");
        } else {
            can_sign_more = can_sign_more.saturating_add(1);
        }
    }
    let yours = if eligible.len() < approval.required {
        YourReview::TooFew
    } else if !humans.contains(&party) {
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
        goal: None,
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

fn signer(
    members: &[Member],
    signers: &[jig_domain_contract::parts::Signer],
    project: u32,
    person_number: u64,
) -> ApprovalPerson {
    for signer in signers {
        if signer.project == project && signer.person == person_number {
            let name = if signer.name.is_empty() { &signer.login } else { &signer.name };
            return ApprovalPerson { person: person_number, name: Box::from(bytes::utf8_prefix(name, 64)) };
        }
    }
    person(members, person_number)
}

fn person(members: &[Member], person: u64) -> ApprovalPerson {
    for member in members {
        if member.party == person {
            let name = if member.name.bytes.is_empty() { &member.login.bytes } else { &member.name.bytes };
            return ApprovalPerson { person, name: Box::from(bytes::utf8_prefix(name, 64)) };
        }
    }
    ApprovalPerson { person, name: Box::default() }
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

/// Approvals fit the wire and one whole delivery at the largest row (domain/forge/change/questions.md, 2).
#[must_use]
pub fn approval_rows(name_bytes: u32, delivery_bytes: u32) -> u32 {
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
