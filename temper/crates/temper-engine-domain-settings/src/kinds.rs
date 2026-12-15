//! Judgements of landing rules and work settings from their proposed and kept values.
use alloc::boxed::Box;
use jig_domain_contract::lifecycle;
use jig_domain_contract::settings::{self as application, Facts, Member};
use jig_domain_core_vocabulary::people;
use skein_lib::{Decimal, List};
use temper_engine_domain_boundary::HeldAreas;
use temper_engine_domain_forge::{self as forge, settings};
use temper_engine_domain_limits::Limits;

#[must_use]
pub fn approval_rule(asked: &settings::Asked) -> Option<&settings::LandingRule> {
    if asked.kind != 1 {
        return None;
    }
    let value = match &asked.edit {
        settings::Edit::Set(value) => &value.value,
        settings::Edit::Remove | settings::Edit::Reset => return None,
    };
    let rule = match value {
        settings::Value::Rule(rule) => rule,
        settings::Value::Dependency(_)
        | settings::Value::Follow(_)
        | settings::Value::Charter(_)
        | settings::Value::Questions
        | settings::Value::Classes(_)
        | settings::Value::Goal(_)
        | settings::Value::CharterWords(_)
        | settings::Value::ProjectAreas(_)
        | settings::Value::AgentFigures(_)
        | settings::Value::Landing
        | settings::Value::Gates
        | settings::Value::Limits(_)
        | settings::Value::RunConfinement(_)
        | settings::Value::StatusAgent(_)
        | settings::Value::Welcome(_)
        | settings::Value::ProjectTriager(_)
        | settings::Value::ProjectWords
        | settings::Value::Ways => return None,
    };
    if rule.enforce && !rule.approvals.is_empty() { Some(rule) } else { None }
}

#[must_use]
pub fn approval_for_project(
    connector: &forge::Domain,
    scope: u32,
    project: u32,
    members: &[Member],
    rule: &settings::LandingRule,
) -> Option<Box<[u8]>> {
    if scope != 0 && scope != project {
        return None;
    }
    let repositories = connector.writable_repositories(project);
    let capacity = u32::try_from(repositories.len()).expect("bounded repositories");
    let mut seen = skein_lib::Set::with_capacity(capacity);
    for repository in repositories {
        let forge = repository.provider.forge;
        if !covers_repository(rule, repository) || !seen.insert(forge).expect("one entry per covered forge") {
            continue;
        }
        if !rule.pull_request {
            for approval in &rule.approvals {
                let mut count = 0_u32;
                for member in members {
                    if member.kind == application::PartyKind::Person && member.role.number() == approval.role {
                        count = count.checked_add(1).expect("bounded scope roster");
                    }
                }
                if count < approval.people {
                    let project = Decimal::of(u64::from(project));
                    let role_number = Decimal::of(u64::from(approval.role));
                    let required = Decimal::of(u64::from(approval.people));
                    let count = Decimal::of(u64::from(count));
                    return Some(skein_lib::bytes::concat(&[
                        b"project ", project.as_bytes(), b" role ", role_number.as_bytes(), b" requires ", required.as_bytes(),
                        b" distinct people in temper; currently ", count.as_bytes(),
                        b" eligible. Add people with that role, then propose afresh, or remove the approval requirement.",
                    ]));
                }
            }
            return None;
        }
        if fake_forge(connector, forge) {
            return Some(fake_approval_words(project));
        }
        for approval in &rule.approvals {
            let count = eligible_roster(connector, members, forge, approval.role);
            if count < approval.people {
                return Some(approval_words(project, &repository.host, approval.role, approval.people, count));
            }
        }
    }
    None
}

#[must_use]
pub fn eligible_roster(connector: &forge::Domain, members: &[Member], forge: u16, role: u32) -> u32 {
    let mut count = 0_u32;
    for member in members {
        if member.role.number() == role && forge_human(connector, forge, member.number, &member.identity) {
            count = count.checked_add(1).expect("bounded scope roster");
        }
    }
    count
}

/// Ways can land in any writable repository, so every such forge must have signers.
#[must_use]
pub fn work_signers(
    connector: &forge::Domain,
    project: u32,
    roster: Option<&jig_domain_contract::settings::Roster>,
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
            let count = match roster {
                Some(roster) => eligible_roster(connector, &roster.members, forge, approval.role),
                None => 0,
            };
            if count < approval.people {
                return Some(approval_words(project, &repository.host, approval.role, approval.people, count));
            }
        }
    }
    None
}

#[must_use]
pub fn fake_forge(connector: &forge::Domain, forge: u16) -> bool {
    if let Some(record) = connector.record(forge) {
        return record.mode == forge::Mode::Fake;
    }
    match connector.configured(forge) {
        Some(configured) => configured.mode == temper_engine_domain_forge::Mode::Fake,
        None => false,
    }
}

#[must_use]
pub fn covers_repository(rule: &settings::LandingRule, repository: &temper_engine_domain_forge::Repository) -> bool {
    use jig_domain_core_vocabulary::authority::{Last, Pattern, pattern_at_most};
    use temper_engine_domain_forge::GateLast;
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

/// Whether a proposal requires approval for a writable repository on an owned Forgejo.
#[must_use]
pub fn owned_approval(forge: &forge::Domain, items: &[(settings::SettingKey, settings::Edit)]) -> bool {
    for (key, edit) in items {
        if key.kind != 1 && key.kind != 2 {
            continue;
        }
        let settings::Edit::Set(value) = edit else { continue };
        let settings::Value::Rule(rule) = &value.value else { continue };
        if !rule.enforce || rule.approvals.is_empty() {
            continue;
        }
        for repository in forge.writable_adoptions() {
            if key.scope != 0 && key.scope != repository.project {
                continue;
            }
            let Some(configured) = forge.configured(repository.provider.forge) else { continue };
            if configured.mode == forge::Mode::Owned && covers_repository(rule, repository) {
                return true;
            }
        }
    }
    false
}

/// Eligible members in roster order (domain/forge/change/questions.md, 2).
#[must_use]
pub fn eligible_members(connector: &forge::Domain, roster: &application::Roster, forge: u16, role: u32) -> List<u64> {
    let mut people = List::with_capacity(u32::try_from(roster.members.len()).expect("bounded project roster"));
    for member in &roster.members {
        if member.role.number() == role && forge_human(connector, forge, member.number, &member.identity) {
            people.push(member.number).expect("bounded project roster");
        }
    }
    people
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

#[must_use]
pub fn bounds(limits: &Limits) -> settings::Bounds {
    settings::Bounds::from_forge(&forge::Limits {
        authority_segments: limits.authority.segments,
        authority_segment_bytes: limits.authority.segment_bytes,
        rerun_processes: limits.rerun_processes,
        ..limits.forge
    })
}

#[must_use]
pub fn held_areas(forge: &forge::Domain, project: u32) -> Option<Box<HeldAreas>> {
    let areas = forge.project_areas(project);
    let source = areas.source?;
    let home = forge.repository(source.home).expect("the project's home supplied the areas");
    let mut names = List::with_capacity(u32::try_from(areas.areas.len()).expect("judged area count"));
    for area in areas.areas {
        names.push(area.name).expect("one name per area");
    }
    Some(Box::new(HeldAreas {
        home: temper_engine_domain_translate::project_ways::repository_file_name(home),
        revision: source.revision,
        names: names.into_boxed(),
    }))
}

/// The link's person first, else the project member whose identity names the forge user.
#[must_use]
pub fn forge_person(
    connector: &forge::Domain,
    roster: &jig_domain_contract::settings::Roster,
    forge: u16,
    user: u64,
) -> Option<(u64, people::Role)> {
    if let Some(person) = connector.linked_person(forge, user) {
        for member in &roster.members {
            if member.number == person {
                return Some((member.number, member.role));
            }
        }
        return None;
    }
    let identity = forge::user_key(forge, user);
    for member in &roster.members {
        if member.identity == identity {
            return Some((member.number, member.role));
        }
    }
    None
}

fn person_forge_user(
    connector: &forge::Domain,
    forge: u16,
    person: u64,
    identity: &lifecycle::IdentityKey,
) -> Option<u64> {
    if let Some(user) = connector.linked_user(forge, person) {
        return Some(user);
    }
    let (identity_forge, user) = forge::key_user(identity)?;
    if identity_forge != forge {
        return None;
    }
    if connector.linked_person(forge, user).is_some() {
        return None;
    }
    Some(user)
}

/// Whether a party counts as a person for approvals on a forge of a project: known
/// there, as a user who isn't its retained writer (domain/forge/adoption.md and domain/forge/change/gates.md, 3).
fn forge_human(connector: &forge::Domain, forge: u16, person: u64, identity: &lifecycle::IdentityKey) -> bool {
    match person_forge_user(connector, forge, person, identity) {
        Some(user) => !connector.is_writer(forge, user),
        None => false,
    }
}

use jig_domain_core::settings::{Revision, application::SizedEdit};
use skein_lib::Queue;
use temper_engine_domain_boundary::{ForgeReadAnswer, KindValue};
use temper_engine_domain_translate::project_settings::{self, dependency_words, follow_words, owner_refusal_words};

pub fn restore(
    connector: &mut forge::Domain,
    bounds: &settings::Bounds,
    owner_roles: u32,
    facts: &Facts,
    proposal: u64,
    items: &[application::Restored],
    out: &mut Queue<temper_engine_domain_forge::Request>,
) -> Box<[application::Judged]> {
    let answers = connector.restore_settings(bounds, proposal, items, out);
    let kept = connector.proposal_settings(proposal);
    let mut judged = List::uncapped();
    let mut accepted = List::uncapped();
    let mut refused = false;
    for (item, answer) in items.iter().zip(answers.iter()) {
        let mut answer = match answer.clone() {
            settings::Judged::Refuse(settings::Refusal::Retired) => application::Judged::Refuse {
                why: settings::retired_words(settings::SettingKey {
                    kind: item.kind,
                    scope: item.scope,
                    number: item.number,
                    slot: settings::SettingSlot::Change,
                }),
            },
            settings::Judged::Refuse(why) if item.kind == 13 => {
                application::Judged::Refuse { why: dependency_words(item.number, &[&why.words()]) }
            }
            settings::Judged::Refuse(why) if item.kind == 12 => {
                application::Judged::Refuse { why: follow_words(item.number, &[&why.words()]) }
            }
            settings::Judged::Accept { .. } | settings::Judged::Same | settings::Judged::Refuse(_) => {
                judgement(answer.clone())
            }
        };
        for (key, edit) in &kept {
            if (item.kind, item.scope, item.number) != (key.kind, key.scope, key.number) {
                continue;
            }
            let asked = settings::Asked { kind: key.kind, scope: key.scope, number: key.number, edit: edit.clone() };
            let why = restored_confinement_refusal(connector, facts, &asked)
                .or(project_refusal(connector, facts, &asked))
                .or(owner_refusal_words(
                    facts,
                    connector,
                    &settings::Bounds { roles: owner_roles, ..*bounds },
                    &asked,
                    false,
                ));
            if let Some(why) = why {
                answer = application::Judged::Refuse { why };
                refused = true;
            } else {
                accepted.push(asked).expect("one retained edit per accepted restore");
            }
            break;
        }
        judged.push(answer).expect("one judgement per restored item");
    }
    if refused {
        connector.drop_proposal_settings(proposal, out);
        connector.keep_proposal_settings(proposal, &accepted.into_boxed(), out);
    }
    judged.into_boxed()
}

fn judgement(answer: settings::Judged) -> application::Judged {
    match answer {
        settings::Judged::Accept { size, charter } => application::Judged::Accept {
            size,
            charters: match charter {
                Some(charter) => Box::new([charter]),
                None => Box::default(),
            },
        },
        settings::Judged::Same => application::Judged::Same,
        settings::Judged::Refuse(why) => application::Judged::Refuse { why: why.words() },
    }
}

#[must_use]
pub fn judge(
    connector: &forge::Domain,
    kinds: &[KindValue],
    bounds: &settings::Bounds,
    owner_roles: u32,
    facts: &Facts,
    proposal: Option<u64>,
    item: &application::Item,
) -> application::Judged {
    if let application::Edit::Set(_) = item.edit
        && let Some(why) = settings::retired_refusal(item.kind)
    {
        return application::Judged::Refuse { why: why.words() };
    }
    let Some(asked) = typed(connector, kinds, proposal, item) else {
        return application::Judged::Refuse {
            why: match item.kind {
                14 => b"areas: value does not decode".as_slice().into(),
                15 => b"triager: value does not decode".as_slice().into(),
                21 => b"agents: value does not decode".as_slice().into(),
                _ => settings::Refusal::Value.words(),
            },
        };
    };
    let answers = connector.judge_settings(bounds, core::slice::from_ref(&asked));
    let answer = answers.first().expect("one forge judgement per item").clone();
    match answer {
        settings::Judged::Refuse(why) if asked.kind == 13 => {
            application::Judged::Refuse { why: dependency_words(asked.number, &[&why.words()]) }
        }
        settings::Judged::Refuse(why) if asked.kind == 12 => {
            application::Judged::Refuse { why: follow_words(asked.number, &[&why.words()]) }
        }
        settings::Judged::Refuse(_) => judgement(answer),
        settings::Judged::Same if asked.kind == settings::Kind::RunConfinement.number() => judgement(answer),
        settings::Judged::Accept { .. } | settings::Judged::Same => {
            match confinement_refusal(facts, &asked)
                .or(project_refusal(connector, facts, &asked))
                .or(approval_refusal(connector, facts, &asked))
                .or(owner_refusal_words(
                    facts,
                    connector,
                    &settings::Bounds { roles: owner_roles, ..*bounds },
                    &asked,
                    true,
                )) {
                Some(why) => application::Judged::Refuse { why },
                None => judgement(answer),
            }
        }
    }
}

/// A restore retains an equal historical edit for review. Only a different list
/// needs live projects, but acceptance will judge it again with fresh facts.
fn restored_confinement_refusal(
    connector: &forge::Domain,
    facts: &Facts,
    asked: &settings::Asked,
) -> Option<Box<[u8]>> {
    let projects = confinement_projects(asked)?;
    // The connector has already checked the shape and kept this list in number order.
    if projects == connector.run_confinement() { None } else { inactive_refusal(facts, projects) }
}

fn confinement_projects(asked: &settings::Asked) -> Option<&[u32]> {
    let settings::Edit::Set(settings::SizedValue { value: settings::Value::RunConfinement(projects), .. }) =
        &asked.edit
    else {
        return None;
    };
    Some(projects)
}

fn confinement_refusal(facts: &Facts, asked: &settings::Asked) -> Option<Box<[u8]>> {
    inactive_refusal(facts, confinement_projects(asked)?)
}

fn inactive_refusal(facts: &Facts, projects: &[u32]) -> Option<Box<[u8]>> {
    for &number in projects {
        let mut open = false;
        for project in &facts.projects {
            if project.number == number {
                open = project.open;
                break;
            }
        }
        if !open {
            let number = Decimal::of(u64::from(number));
            let mut words = List::uncapped();
            for part in [b"run-confinement: project ".as_slice(), number.as_bytes(), b" is unknown or closed"] {
                for &byte in part {
                    words.push(byte).expect("bounded project refusal");
                }
            }
            return Some(words.into_boxed());
        }
    }
    None
}

fn project_refusal(connector: &forge::Domain, facts: &Facts, asked: &settings::Asked) -> Option<Box<[u8]>> {
    let settings::Edit::Set(value) = &asked.edit else { return None };
    let standing_owner = if let settings::Value::Follow(follow) = &value.value
        && let settings::FollowOwner::Task(owner) = follow.owner
        && let Some(row) = project_settings::task(facts, asked.scope, owner)
    {
        row.label == 3 && project_settings::standing(&row.phase)
    } else {
        false
    };
    project_settings::refusal(facts, connector, asked, standing_owner)
}

fn approval_refusal(connector: &forge::Domain, facts: &Facts, asked: &settings::Asked) -> Option<Box<[u8]>> {
    let rule = approval_rule(asked)?;
    for project in &facts.projects {
        if let Some(why) = approval_for_project(
            connector,
            asked.scope,
            project.number,
            project_settings::members(facts, project.number),
            rule,
        ) {
            return Some(why);
        }
    }
    None
}

/// Acceptance's approval refusal, judged for one project at the call
/// (temper/docs/design/domain/agent/ask-temper.md, 2; domain/forge/change/gates.md, 3).
#[must_use]
pub fn call_approval_refusal(
    connector: &forge::Domain,
    roster: &application::Roster,
    kinds: &[KindValue],
) -> Option<Box<[u8]>> {
    for value in kinds {
        let asked = settings::Asked {
            kind: value.kind,
            scope: value.scope,
            number: value.number,
            edit: settings::Edit::Set(value.value.clone()),
        };
        if let Some(rule) = approval_rule(&asked)
            && let Some(why) = approval_for_project(connector, asked.scope, roster.scope, &roster.members, rule)
        {
            return Some(why);
        }
    }
    None
}

fn typed(
    connector: &forge::Domain,
    kinds: &[KindValue],
    proposal: Option<u64>,
    item: &application::Item,
) -> Option<settings::Asked> {
    let mut edit = match &item.edit {
        application::Edit::Set(_) => {
            let mut kept = None;
            if let Some(proposal) = proposal {
                for (key, edit) in connector.proposal_settings(proposal) {
                    if (key.kind, key.scope, key.number) == (item.kind, item.scope, item.number) {
                        kept = Some(edit.clone());
                        break;
                    }
                }
            }
            match kept {
                Some(edit) => edit,
                None => {
                    let mut supplied = None;
                    for value in kinds {
                        if (value.kind, value.scope, value.number) == (item.kind, item.scope, item.number) {
                            supplied = Some(&value.value);
                            break;
                        }
                    }
                    settings::Edit::Set(supplied?.clone())
                }
            }
        }
        application::Edit::Remove => settings::Edit::Remove,
        application::Edit::Reset => settings::Edit::Reset,
    };
    project_settings::follow_defaults(connector, &mut edit);
    Some(settings::Asked { kind: item.kind, scope: item.scope, number: item.number, edit })
}

#[must_use]
pub fn typed_items(
    connector: &forge::Domain,
    kinds: &[KindValue],
    proposal: Option<u64>,
    items: &[application::Item],
) -> Box<[settings::Asked]> {
    let mut asked = List::uncapped();
    for item in items {
        asked
            .push(typed(connector, kinds, proposal, item).expect("kept items have their judged typed values"))
            .expect("one typed value per kept item");
    }
    asked.into_boxed()
}

/// A current setting and the files in force that belong beside it.
#[expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
#[must_use]
pub fn current_value(
    forge: &forge::Domain,
    kind: u32,
    setting_scope: u32,
    number: u32,
    revision: Option<u32>,
    inactive: Box<[u32]>,
) -> ForgeReadAnswer {
    ForgeReadAnswer::Setting {
        value: match forge.setting(kind, setting_scope, number) {
            Some(value) => Some(Box::new(value.clone())),
            None => None,
        },
        revision,
        inactive,
        stock: if kind == 14 && setting_scope != 0 {
            match temper_engine_domain_translate::project_ways::stock_refusal(forge, setting_scope) {
                Some(stock) => Some(Box::new(stock)),
                None => None,
            }
        } else {
            None
        },
        areas_from: if kind == 14 && number == 1 { held_areas(forge, setting_scope) } else { None },
        combine_from: None,
        files: Box::new([]),
    }
}

#[must_use]
pub fn revision_value(
    connector: &forge::Domain,
    record: &Revision,
    selector: (u32, u32, u32),
    revision: u32,
    oldest: u32,
) -> ForgeReadAnswer {
    if record.head.number != revision || revision < oldest {
        return ForgeReadAnswer::Setting {
            value: None,
            revision: None,
            files: Box::default(),
            areas_from: None,
            combine_from: None,
            stock: None,
            inactive: Box::default(),
        };
    }
    let mut value = None;
    for item in &record.applications {
        if (item.kind, item.scope, item.number) == selector
            && let SizedEdit::Set { .. } = item.edit
        {
            if let Some(kept) = connector.revision_setting(item.kind, item.scope, item.number, revision) {
                value = Some(Box::new(kept.clone()));
            }
            break;
        }
    }
    ForgeReadAnswer::Setting {
        value,
        revision: Some(record.head.number),
        files: Box::default(),
        areas_from: None,
        combine_from: None,
        stock: None,
        inactive: Box::default(),
    }
}
