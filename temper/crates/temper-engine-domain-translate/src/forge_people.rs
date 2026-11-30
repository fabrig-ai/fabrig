//! Join the core's people with the forge's identities for approvals and sign-off
//! (temper/docs/design/domain/forge/change/gates.md, 3).
use alloc::boxed::Box;
use jig_domain_core::Core;
use jig_domain_people as people;
use skein_lib::{Decimal, List};
use temper_engine_domain_forge::{self as forge, Signers, settings};

/// Who a forge's user is in a project: the one lookup, by forge and user
/// (domain/forge/adoption.md). The link's person first, else the party whose key names
/// that pair, with their role there, else unknown.
#[must_use]
pub fn forge_person(
    people: &people::Domain,
    connector: &forge::Domain,
    project: u32,
    forge: u16,
    user: u64,
) -> Option<(u64, people::Role)> {
    if let Some(link) = connector.link(forge)
        && link.user == user
    {
        let role = people.role(link.person, project)?;
        return Some((link.person, role));
    }
    people.role_for_identity(forge::user_key(forge, user), project)
}

/// The user a party is on a forge: the one `forge_person` answers them for, else unknown.
#[must_use]
pub fn person_forge_user(
    people: &people::Domain,
    connector: &forge::Domain,
    project: u32,
    forge: u16,
    person: u64,
) -> Option<u64> {
    let user = match connector.link(forge) {
        Some(link) if link.person == person => link.user,
        Some(_) | None => {
            let identity = people.identity(person)?;
            let (identity_forge, user) = forge::key_user(&identity.key)?;
            if identity_forge != forge {
                return None;
            }
            user
        }
    };
    let (known, _) = forge_person(people, connector, project, forge, user)?;
    if known != person {
        return None;
    }
    Some(user)
}

/// Whether a party counts as a person for approvals on a forge of a project: known
/// there, as a user who isn't its retained writer (domain/forge/adoption.md and domain/forge/change/gates.md, 3).
#[must_use]
pub fn forge_human(people: &people::Domain, connector: &forge::Domain, project: u32, forge: u16, person: u64) -> bool {
    match person_forge_user(people, connector, project, forge, person) {
        Some(user) => !connector.is_writer(forge, user),
        None => false,
    }
}

/// Refuse an enforcing approval that a covered project and forge cannot meet.
#[must_use]
pub fn approval_for_projects(
    core: &Core,
    connector: &forge::Domain,
    asked: &settings::Asked,
    projects: &[u32],
) -> Option<Box<[u8]>> {
    let value = match &asked.edit {
        settings::Edit::Set(value) => &value.value,
        settings::Edit::Remove | settings::Edit::Reset => return None,
    };
    let rule = match value {
        settings::Value::Rule(rule) => rule,
        settings::Value::Dependency(_)
        | settings::Value::Follow(_)
        | settings::Value::Charter(_)
        | settings::Value::Questions(_)
        | settings::Value::Classes(_)
        | settings::Value::Goal(_)
        | settings::Value::CharterWords(_)
        | settings::Value::ProjectAreas(_)
        | settings::Value::AgentFigures(_)
        | settings::Value::Landing(_)
        | settings::Value::Gates(_)
        | settings::Value::Limits(_)
        | settings::Value::Welcome(_)
        | settings::Value::ProjectTriager(_)
        | settings::Value::ProjectWords(_)
        | settings::Value::Ways(_) => return None,
    };
    if !rule.enforce || rule.approvals.is_empty() {
        return None;
    }
    for &project in projects {
        if asked.scope != 0 && asked.scope != project {
            continue;
        }
        let repositories = connector.writable_repositories(project);
        let capacity = u32::try_from(repositories.len()).expect("bounded repositories");
        let mut seen = skein_lib::Set::with_capacity(capacity);
        for repository in repositories {
            let forge = repository.provider.forge;
            if !covers_repository(rule, repository) || !seen.insert(forge).expect("one entry per covered forge") {
                continue;
            }
            if fake_forge(connector, forge) {
                return Some(fake_approval_words(project));
            }
            for approval in &rule.approvals {
                let count = eligible_people(&core.people, connector, project, forge, approval.role);
                if count < approval.people {
                    return Some(approval_words(project, &repository.host, approval.role, approval.people, count));
                }
            }
        }
    }
    None
}

/// Ways can land in any writable repository, so every such forge must have signers.
#[must_use]
pub fn work_signers(
    people: &people::Domain,
    connector: &forge::Domain,
    project: u32,
    approvals: &[temper_protocol_temper_dir::Approval],
) -> Option<Box<[u8]>> {
    if approvals.is_empty() {
        return None;
    }
    let repositories = connector.writable_repositories(project);
    let mut seen = skein_lib::Set::with_capacity(u32::try_from(repositories.len()).expect("bounded repositories"));
    for repository in repositories {
        let forge = repository.provider.forge;
        if !seen.insert(forge).expect("one entry per forge") {
            continue;
        }
        if fake_forge(connector, forge) {
            return Some(fake_approval_words(project));
        }
        for approval in approvals {
            let count = eligible_people(people, connector, project, forge, approval.role);
            if count < approval.people {
                return Some(approval_words(project, &repository.host, approval.role, approval.people, count));
            }
        }
    }
    None
}

fn fake_forge(connector: &forge::Domain, forge: u16) -> bool {
    match connector.configured(forge) {
        Some(configured) => configured.mode == forge::Mode::Fake,
        None => false,
    }
}

/// Whether a repository can have a branch covered by the rule.
#[must_use]
pub fn covers_repository(rule: &settings::LandingRule, repository: &forge::Repository) -> bool {
    use forge::GateLast;
    use jig_domain_authority::{Last, Pattern, pattern_at_most};
    if let Some(first) = rule.pattern.segments.first()
        && first.as_ref() == b"branch"
    {
        return true;
    }
    let pattern = Pattern {
        segments: rule.pattern.segments.clone(),
        last: match &rule.pattern.last {
            GateLast::Exact(last) => Last::Exact(last.clone()),
            GateLast::Open(last) => Last::Open(last.clone()),
        },
    };
    let branches = Pattern {
        segments: Box::new([
            Box::from(b"forge".as_slice()),
            repository.host.clone(),
            repository.owner.clone(),
            repository.name.clone(),
            Box::from(b"branch".as_slice()),
        ]),
        last: Last::Open(Box::new([])),
    };
    pattern_at_most(&pattern, &branches) || pattern_at_most(&branches, &pattern)
}

/// The project's members with `role` who count as people on `forge` (domain/forge/change/gates.md, 3).
fn eligible_people(people: &people::Domain, connector: &forge::Domain, project: u32, forge: u16, role: u32) -> u32 {
    eligible_members(people, connector, project, forge, role).len()
}

/// Eligible members in the people domain's order (domain/forge/change/questions.md, 2).
#[must_use]
pub fn eligible_members(
    people: &people::Domain,
    connector: &forge::Domain,
    project: u32,
    forge: u16,
    role: u32,
) -> List<u64> {
    let mut eligible = List::uncapped();
    let Some(members) = people.project_members(project) else { return eligible };
    for member in members {
        if member.role.number() == role && forge_human(people, connector, project, forge, member.person) {
            eligible.push(member.person).expect("project members bound eligible people");
        }
    }
    eligible
}

fn approval_words(project: u32, host: &[u8], role: u32, required: u32, count: u32) -> Box<[u8]> {
    let project = Decimal::of(u64::from(project));
    let role = Decimal::of(u64::from(role));
    let required = Decimal::of(u64::from(required));
    let count = Decimal::of(u64::from(count));
    let mut words = List::uncapped();
    for part in [
        b"project ".as_slice(), project.as_bytes(), b" role ", role.as_bytes(), b" on forge ", host, b" requires ",
        required.as_bytes(), b" distinct known forge people; currently ", count.as_bytes(),
        b" eligible. Before accepting, add the person as a collaborator on the forge, give that role the permission in this project's policy if needed and adopt the repository again; ",
        b"then propose afresh against the newest revision, or remove the approval requirement.",
    ] {
        for &byte in part {
            words.push(byte).expect("measured approval refusal");
        }
    }
    words.into_boxed()
}

fn fake_approval_words(project: u32) -> Box<[u8]> {
    let project = Decimal::of(u64::from(project));
    let mut words = List::uncapped();
    for part in [
        b"project ".as_slice(), project.as_bytes(),
        b": the playground's forge has no accounts, so no one can approve there. Name a branch pattern or a project that leaves its repository out, or remove the approval requirement.",
    ] {
        for &byte in part {
            words.push(byte).expect("measured fake forge approval refusal");
        }
    }
    words.into_boxed()
}

/// Why a writable forge cannot supply a project owner for sign-off, if any.
#[must_use]
pub fn unavailable_signers(
    people: &people::Domain,
    connector: &forge::Domain,
    project: u32,
    forge: u16,
    host: &[u8],
) -> Option<Signers> {
    if fake_forge(connector, forge) {
        Some(Signers::Playground)
    } else if eligible_people(people, connector, project, forge, jig_domain_people::Role::Owner.number()) == 0 {
        Some(Signers::NoOwner(host.into()))
    } else {
        None
    }
}

/// Refuse sign-off when a writable forge has no eligible project owner.
#[must_use]
pub fn sign_off_refusal(core: &Core, connector: &forge::Domain, project: u32) -> Option<Box<[u8]>> {
    for (forge, host) in connector.writable_forges(project) {
        match unavailable_signers(&core.people, connector, project, forge, host) {
            Some(Signers::Playground) => {
                return Some(b"temper_dir_sign_off: the playground's forge has no accounts".as_slice().into());
            }
            Some(Signers::NoOwner(host)) => {
                return Some(skein_lib::bytes::concat(&[
                    b"temper_dir_sign_off: no eligible project owner on forge ",
                    &host,
                ]));
            }
            Some(Signers::Owners) | None => {}
        }
    }
    None
}
