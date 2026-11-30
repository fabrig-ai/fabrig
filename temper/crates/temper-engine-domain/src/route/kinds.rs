//! Typed settings handoffs within the root's decision
//! (temper/docs/design/domain/routing.md, 6;
//! temper/docs/design/protocol/configuration/settings-kinds.md, 1).
use alloc::boxed::Box;
use application::{Facts, Follows, Member};
use jig_domain_contract::{Up, settings as application};
use jig_domain_core::settings::application::SizedEdit;
use skein_lib::{Decimal, Env, List, Queue};
use temper_engine_domain_forge::{self as forge, settings};

use crate::{Decision, Domain, Limits, Work};
use temper_engine_domain_translate::project_settings::{self, dependency_words, follow_words, owner_refusal_words};

pub(super) fn ask(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, ask: application::Ask) {
    let mut out = Queue::uncapped();
    match ask {
        application::Ask::Judge { owner, revision: _, proposal, items, facts } => {
            let bounds = bounds(&env.limits);
            let mut judged = List::uncapped();
            for item in &items {
                let answer = judge(domain, &bounds, env.limits.authority.roles, &facts, proposal, item);
                judged.push(answer).expect("one judgement per asked item");
            }
            super::forge_up(domain, Up::Settings(application::Up::Judged { owner, judged: judged.into_boxed() }));
        }
        application::Ask::Keep { revision, proposal, items, facts } => {
            let asked = typed_items(domain, proposal, &items);
            let holders = super::findings::settings_holders(domain, &facts, &asked);
            domain.forge.keep_settings(&super::environment_forge(env), revision, proposal, &asked, &mut out);
            for item in &asked {
                if item.kind == 21 {
                    worker_figures(domain, env, decision, u32::try_from(revision).expect("settings revision is u32"));
                }
            }
            super::findings::settings_saved(domain, env, decision, &facts, holders.as_slice(), &mut out);
            for item in &asked {
                if item.kind == 14 || item.kind == 15 {
                    temper_engine_domain_forge::findings::mark_findings(item.scope, &mut out);
                }
            }
            for project in &facts.projects {
                let project = project.number;
                let mut affected = false;
                for item in &asked {
                    affected |= item.scope == 0 || item.scope == project;
                }
                if affected {
                    super::ways::mark(domain, project);
                }
            }
        }
        application::Ask::KeepProposal { proposal, items } => {
            let asked = typed_items(domain, None, &items);
            domain.forge.keep_proposal_settings(proposal, &asked, &mut out);
        }
        application::Ask::Restore { owner, proposal, items, facts } => {
            let judged =
                restore(domain, &bounds(&env.limits), env.limits.authority.roles, &facts, proposal, &items, &mut out);
            super::forge_up(domain, Up::Settings(application::Up::Restored { owner, judged }));
        }
        application::Ask::Revision { facts } => revision(domain, env, decision, &facts),
        application::Ask::ForgetReplaced { .. }
        | application::Ask::DropProposal { .. }
        | application::Ask::SaveDefaults { .. } => unreachable!("the forge owns these settings asks"),
    }
    if !out.is_empty() {
        domain.work.push(Work::ForgeSettings(out));
    }
}

/// Give the current setting whole, with its durable revision.
pub(super) fn worker_figures(domain: &Domain, env: &Env<Limits>, decision: &mut Decision, revision: u32) {
    if domain.forge.setting(21, 0, 1).is_some() {
        super::emit(
            decision,
            &env.limits,
            crate::Delivery::WorkerFigures { agents: Box::new(domain.forge.agent_figures().clone()), revision },
        );
    }
}

fn revision(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, facts: &Facts) {
    domain.give_deployment_charters(&facts.current.charters);
    domain.forge_charters.revision(facts);
    if !domain.opened {
        let mut revision = 1;
        for application in &facts.applications {
            if (application.kind, application.scope, application.number) == (21, 0, 1) {
                revision = match application.follows {
                    Follows::Default => 1,
                    Follows::Changed { revision } | Follows::Removed { revision } => revision,
                };
                break;
            }
        }
        worker_figures(domain, env, decision, revision);
        project_settings::restored_repairs(
            facts,
            &mut domain.forge,
            &crate::limits::core_limits(&domain.limits),
            env.limits.tasks.spec_bytes,
        );
    }
    super::limit_settings::committed(domain, env, decision, facts);
}

fn restore(
    domain: &mut Domain,
    bounds: &settings::Bounds,
    owner_roles: u32,
    facts: &Facts,
    proposal: u64,
    items: &[application::Restored],
    out: &mut Queue<temper_engine_domain_forge::Request>,
) -> Box<[application::Judged]> {
    let answers = domain.forge.restore_settings(bounds, proposal, items, out);
    let kept = domain.forge.proposal_settings(proposal);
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
            let why = match way_refusal(facts, false, &asked) {
                Some(_) => Some(settings::Refusal::Way.words()),
                None => project_refusal(domain, facts, &asked, false).or(owner_refusal_words(
                    facts,
                    &domain.forge,
                    &settings::Bounds { roles: owner_roles, ..*bounds },
                    &asked,
                    false,
                )),
            };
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
        domain.forge.drop_proposal_settings(proposal, out);
        domain.forge.keep_proposal_settings(proposal, &accepted.into_boxed(), out);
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

fn judge(
    domain: &Domain,
    bounds: &settings::Bounds,
    owner_roles: u32,
    facts: &Facts,
    proposal: Option<u64>,
    item: &application::Item,
) -> application::Judged {
    let Some(asked) = typed(domain, proposal, item) else {
        return application::Judged::Refuse {
            why: match item.kind {
                14 => b"areas: value does not decode".as_slice().into(),
                15 => b"triager: value does not decode".as_slice().into(),
                21 => b"agents: value does not decode".as_slice().into(),
                _ => settings::Refusal::Value.words(),
            },
        };
    };
    let answers = domain.forge.judge_settings(bounds, core::slice::from_ref(&asked));
    let answer = answers.first().expect("one forge judgement per item").clone();
    match answer {
        settings::Judged::Refuse(why) if asked.kind == 13 => {
            application::Judged::Refuse { why: dependency_words(asked.number, &[&why.words()]) }
        }
        settings::Judged::Refuse(why) if asked.kind == 12 => {
            application::Judged::Refuse { why: follow_words(asked.number, &[&why.words()]) }
        }
        settings::Judged::Refuse(_) => judgement(answer),
        settings::Judged::Accept { .. } | settings::Judged::Same => {
            match way_refusal(facts, true, &asked)
                .or(approval_refusal(domain, facts, &asked))
                .or(project_refusal(domain, facts, &asked, true))
                .or(owner_refusal_words(
                    facts,
                    &domain.forge,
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

fn project_refusal(domain: &Domain, facts: &Facts, asked: &settings::Asked, check_file: bool) -> Option<Box<[u8]>> {
    let settings::Edit::Set(value) = &asked.edit else { return None };
    let forge = &domain.forge;
    let standing_owner = if let settings::Value::Follow(follow) = &value.value
        && let settings::FollowOwner::Task(owner) = follow.owner
        && let Some(row) = project_settings::task(facts, asked.scope, owner)
    {
        row.label == 3 && project_settings::standing(&row.phase)
    } else {
        false
    };
    if let settings::Value::Landing(landing) = &value.value {
        if let Some(why) = project_settings::turn_refusal(
            landing,
            domain.config.prepare_kind.is_some(),
            domain.config.prepare_capacity,
            domain.config.turn_capacity,
        ) {
            return Some(why);
        }
        if landing.temper_dir_sign_off
            && let Some(why) = sign_off_refusal(domain, facts, asked.scope)
        {
            return Some(why);
        }
        if let Some(repairs) = &landing.repairs {
            return project_settings::repair_refusal(
                &facts.current,
                &crate::limits::core_limits(&domain.limits),
                repairs,
            );
        }
        return None;
    }
    project_settings::refusal(facts, forge, asked, standing_owner, check_file)
}

fn sign_off_refusal(domain: &Domain, facts: &Facts, project: u32) -> Option<Box<[u8]>> {
    let owner = jig_domain_core_vocabulary::people::Role::Owner.number();
    for (forge, host) in domain.forge.writable_forges(project) {
        if fake_forge(domain, forge) {
            return Some(b"temper_dir_sign_off: the playground's forge has no accounts".as_slice().into());
        }
        if eligible_roster(domain, project_settings::members(facts, project), forge, owner) == 0 {
            return Some(skein_lib::bytes::concat(&[
                b"temper_dir_sign_off: no eligible project owner on forge ",
                host,
            ]));
        }
    }
    None
}

impl Domain {
    /// Projected signer availability, not a setting (temper/docs/design/protocol/temper-dir.md, 8.2).
    pub(crate) fn give_signers(&mut self) {
        let pairs = self.forge.writable_forge_pairs();
        let mut signers = skein_lib::Map::with_capacity(pairs.len());
        for (&(project, forge), &host) in &pairs {
            let roster = self.engine.project_roster(project);
            let owner = jig_domain_core_vocabulary::people::Role::Owner.number();
            let gap = if fake_forge(self, forge) {
                Some(forge::Signers::Playground)
            } else if eligible_roster(self, &roster.members, forge, owner) == 0 {
                Some(forge::Signers::NoOwner(host.into()))
            } else {
                None
            };
            if let Some(gap) = gap {
                signers.insert((project, forge), gap).expect("one signer gap per forge and project");
            }
        }
        self.forge.give_signers(signers);
    }
}

fn way_refusal(facts: &Facts, staged: bool, asked: &settings::Asked) -> Option<Box<[u8]>> {
    let value = match &asked.edit {
        settings::Edit::Set(value) => &value.value,
        settings::Edit::Remove | settings::Edit::Reset => return None,
    };
    let ways = match value {
        settings::Value::Ways(ways) => ways,
        settings::Value::Dependency(_)
        | settings::Value::Follow(_)
        | settings::Value::Rule(_)
        | settings::Value::Charter(_)
        | settings::Value::Goal(_)
        | settings::Value::Questions(_)
        | settings::Value::CharterWords(_)
        | settings::Value::Classes(_)
        | settings::Value::ProjectAreas(_)
        | settings::Value::AgentFigures(_)
        | settings::Value::Landing(_)
        | settings::Value::Gates(_)
        | settings::Value::Limits(_)
        | settings::Value::Welcome(_)
        | settings::Value::ProjectTriager(_)
        | settings::Value::ProjectWords(_) => return None,
    };
    if ways.way == 0 {
        return None;
    }
    // Project overrides change a template's fields, never whether its number is offered.
    let values = if staged { facts.staged.as_deref().unwrap_or(&facts.current) } else { &facts.current };
    for template in &values.templates {
        if template.number == ways.way {
            return None;
        }
    }
    let number = Decimal::of(u64::from(ways.way));
    let mut words = List::uncapped();
    for part in [b"way ".as_slice(), number.as_bytes(), b" is not a template the project offers after this decision"] {
        for &byte in part {
            words.push(byte).expect("bounded way refusal");
        }
    }
    Some(words.into_boxed())
}

// temper/docs/design/domain/forge/change/gates.md, 3: eligibility joins the forge's rule with the core's people.
fn approval_refusal(domain: &Domain, facts: &Facts, asked: &settings::Asked) -> Option<Box<[u8]>> {
    let rule = approval_rule(asked)?;
    for project in &facts.projects {
        if let Some(why) = approval_for_project(
            domain,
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
pub(super) fn call_approval_refusal(
    domain: &Domain,
    roster: &application::Roster,
    kinds: &[crate::KindValue],
) -> Option<Box<[u8]>> {
    for value in kinds {
        let asked = settings::Asked {
            kind: value.kind,
            scope: value.scope,
            number: value.number,
            edit: settings::Edit::Set(value.value.clone()),
        };
        if let Some(rule) = approval_rule(&asked)
            && let Some(why) = approval_for_project(domain, asked.scope, roster.scope, &roster.members, rule)
        {
            return Some(why);
        }
    }
    None
}
fn approval_rule(asked: &settings::Asked) -> Option<&settings::LandingRule> {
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
    if rule.enforce && !rule.approvals.is_empty() { Some(rule) } else { None }
}

fn approval_for_project(
    domain: &Domain,
    scope: u32,
    project: u32,
    members: &[Member],
    rule: &settings::LandingRule,
) -> Option<Box<[u8]>> {
    if scope != 0 && scope != project {
        return None;
    }
    let repositories = domain.forge.writable_repositories(project);
    let capacity = u32::try_from(repositories.len()).expect("bounded repositories");
    let mut seen = skein_lib::Set::with_capacity(capacity);
    for repository in repositories {
        let forge = repository.provider.forge;
        if !covers_repository(rule, repository) || !seen.insert(forge).expect("one entry per covered forge") {
            continue;
        }
        if fake_forge(domain, forge) {
            return Some(fake_approval_words(project));
        }
        for approval in &rule.approvals {
            let count = eligible_roster(domain, members, forge, approval.role);
            if count < approval.people {
                return Some(approval_words(project, &repository.host, approval.role, approval.people, count));
            }
        }
    }
    None
}

fn eligible_roster(domain: &Domain, members: &[Member], forge: u16, role: u32) -> u32 {
    let link = domain.forge.link(forge);
    let mut count = 0_u32;
    for member in members {
        if member.role.number() != role {
            continue;
        }
        let user = match link {
            Some(link) if link.person == member.number => link.user,
            Some(_) | None => {
                let Some((identity_forge, user)) = temper_engine_domain_forge::key_user(&member.identity) else {
                    continue;
                };
                if identity_forge != forge {
                    continue;
                }
                if let Some(link) = link
                    && link.user == user
                {
                    continue;
                }
                user
            }
        };
        if !domain.forge.is_writer(forge, user) {
            count = count.checked_add(1).expect("bounded scope roster");
        }
    }
    count
}

/// Ways can land in any writable repository, so every such forge must have signers.
pub(super) fn work_signers(
    domain: &Domain,
    project: u32,
    roster: Option<&jig_domain_contract::settings::Roster>,
    approvals: &[temper_protocol_temper_dir::Approval],
) -> Option<Box<[u8]>> {
    if approvals.is_empty() {
        return None;
    }
    let repositories = domain.forge.writable_repositories(project);
    let mut seen = skein_lib::Set::with_capacity(u32::try_from(repositories.len()).expect("bounded repositories"));
    for repository in repositories {
        let forge = repository.provider.forge;
        if !seen.insert(forge).expect("one entry per forge") {
            continue;
        }
        if fake_forge(domain, forge) {
            return Some(fake_approval_words(project));
        }
        for approval in approvals {
            let count = match roster {
                Some(roster) => eligible_roster(domain, &roster.members, forge, approval.role),
                None => 0,
            };
            if count < approval.people {
                return Some(approval_words(project, &repository.host, approval.role, approval.people, count));
            }
        }
    }
    None
}

fn fake_forge(domain: &Domain, forge: u16) -> bool {
    match domain.forge.configured(forge) {
        Some(configured) => configured.mode == temper_engine_domain_forge::Mode::Fake,
        None => false,
    }
}

pub(super) fn covers_repository(
    rule: &settings::LandingRule,
    repository: &temper_engine_domain_forge::Repository,
) -> bool {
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

/// Eligible members in roster order (domain/forge/change/questions.md, 2).
pub(super) fn eligible_members(domain: &Domain, roster: &application::Roster, forge: u16, role: u32) -> List<u64> {
    let mut people = List::with_capacity(u32::try_from(roster.members.len()).expect("bounded project roster"));
    for member in &roster.members {
        if member.role.number() == role
            && super::forge_route::forge_human(domain, forge, member.number, &member.identity)
        {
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

fn bounds(limits: &Limits) -> settings::Bounds {
    settings::Bounds {
        landing_members: limits.forge.landing_members,
        rerun_processes: limits.rerun_processes,
        repositories: limits.forge.repositories,
        landing_gates: limits.forge.gates,
        tiers: limits.forge.tiers.tiers,
        ignored_paths: limits.forge.ignored_paths,
        landing_rules: limits.forge.landing_rules,
        gates: limits.forge.change_policy.gates,
        roles: limits.forge.roles,
        segments: limits.authority.segments,
        segment_bytes: limits.authority.segment_bytes.min(limits.forge.name_bytes),
        follows: limits.forge.follows,
        dependencies: limits.forge.dependencies,
        follow_paths: limits.forge.follow_paths,
        name_bytes: limits.forge.name_bytes,
    }
}

fn typed(domain: &Domain, proposal: Option<u64>, item: &application::Item) -> Option<settings::Asked> {
    let mut edit = match &item.edit {
        application::Edit::Set(_) => {
            let mut kept = None;
            if let Some(proposal) = proposal {
                for (key, edit) in &domain.forge.proposal_settings(proposal) {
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
                    for value in &domain.kinds {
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
    project_settings::follow_defaults(&domain.forge, &mut edit);
    Some(settings::Asked { kind: item.kind, scope: item.scope, number: item.number, edit })
}

fn typed_items(domain: &Domain, proposal: Option<u64>, items: &[application::Item]) -> Box<[settings::Asked]> {
    let mut asked = List::uncapped();
    for item in items {
        asked
            .push(typed(domain, proposal, item).expect("kept items have their judged typed values"))
            .expect("one typed value per kept item");
    }
    asked.into_boxed()
}

/// Settings reads require membership in their requested scope (temper/docs/design/client/forge/served.md).
pub(super) fn read(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: skein_lib::ReplyTo,
    sign_in: u64,
    scope: jig_domain_core_vocabulary::people::ApplicationScope,
    query: crate::ForgeRead,
) {
    use jig_domain_core::reads::Answer;
    if let crate::ForgeRead::Documents { task, query } = query {
        let admission = super::documents_read::Admission { sign_in, scope, task, query };
        super::documents_read::start(domain, env, decision, reply, admission);
        return;
    }
    let frame = super::page_reads::frame(domain, env, decision, sign_in);
    if let crate::ForgeRead::Copy { task } = query {
        let party = match frame {
            Ok(frame) => Some(frame.party),
            Err(_) => None,
        };
        super::copy_read::start(
            domain,
            env,
            decision,
            party,
            scope,
            task,
            super::copy_read::Destination::Copy(reply.into_token()),
        );
        return;
    }
    let frame = match frame {
        Ok(frame) => frame,
        Err(why) => {
            return super::emit(decision, &env.limits, crate::Delivery::Read { reply, answer: Answer::None(why) });
        }
    };
    if !read_allowed(domain, env, decision, &frame, scope, &query) {
        return super::emit(
            decision,
            &env.limits,
            crate::Delivery::Read { reply, answer: Answer::None(jig_domain_core::reads::Why::Unknown) },
        );
    }
    let answer = match query {
        crate::ForgeRead::Copy { .. } | crate::ForgeRead::Documents { .. } => unreachable!("task visibility reads"),
        crate::ForgeRead::History(query) => return history_begin(domain, env, decision, reply, sign_in, query),
        crate::ForgeRead::View { project, address } => {
            return super::ways::view::read_as(domain, env, decision, reply, project, address, frame.party, frame.kind);
        }
        crate::ForgeRead::Ways { project } => {
            crate::ForgeReadAnswer::Ways(Box::new(super::work::ways(domain, project)))
        }
        crate::ForgeRead::Milestone { project, task } => {
            return super::page_reads::milestone(domain, env, decision, frame.party, project, task, reply);
        }
        crate::ForgeRead::Finding { project, number } => read_finding(domain, env, frame.party, project, number),
        crate::ForgeRead::Limits { after } => {
            let status = crate::engine::status(&mut domain.engine, env);
            crate::ForgeReadAnswer::Limits { after, held: domain.held_with(status.transcript_bytes) }
        }
        crate::ForgeRead::LimitHolds { after } => limit_holds(domain, env, decision, &frame, scope, after),
        crate::ForgeRead::ProgramEnvironment => crate::ForgeReadAnswer::ProgramEnvironment,
        crate::ForgeRead::Setting { kind, scope: setting_scope, number } => {
            let setting = jig_domain_core::settings::Setting::Application { kind, scope: setting_scope, number };
            let revision = setting_revision(domain, env, decision, &frame, scope, setting);
            crate::ForgeReadAnswer::Setting {
                value: match domain.forge.setting(kind, setting_scope, number) {
                    Some(value) => Some(Box::new(value.clone())),
                    None => None,
                },
                revision,
                areas_from: if kind == 14 { held_areas(&domain.forge, setting_scope) } else { None },
                combine_from: if kind == 18 {
                    temper_engine_domain_translate::project_ways::held_combine(&domain.forge, setting_scope)
                } else {
                    None
                },
                files: if kind == 17 || kind == 18 {
                    temper_engine_domain_translate::project_ways::repository_files(&domain.forge, setting_scope)
                } else {
                    Box::new([])
                },
            }
        }
        query @ crate::ForgeRead::RevisionSetting { .. } => {
            return revision_begin(domain, env, decision, reply, frame.party, scope, query);
        }
        crate::ForgeRead::ProposalItems { key } => {
            let items = domain.forge.proposal_settings(key);
            crate::ForgeReadAnswer::ProposalItems {
                owned_approval: super::approvals::owned_approval(domain, &items),
                items,
            }
        }
    };
    super::emit(decision, &env.limits, crate::Delivery::ForgeRead { reply, answer });
}

fn member(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    frame: &jig_domain_core::documents::Frame,
    project: u32,
) -> bool {
    for role in &frame.projects {
        if role.project == project {
            return true;
        }
    }
    frame.cut && super::page_reads::project(domain, env, decision, frame.party, project).is_some()
}

fn read_finding(
    domain: &mut Domain,
    env: &Env<Limits>,
    party: u64,
    project: u32,
    number: u32,
) -> crate::ForgeReadAnswer {
    let roster = super::findings::roster(domain, env, project);
    let finding = super::findings::read_by(domain, env, project, number, forge::Filer::Party(party), roster.as_ref());
    crate::ForgeReadAnswer::Finding(match finding {
        Some(answer) => Some(Box::new(answer)),
        None => None,
    })
}

fn read_allowed(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    frame: &jig_domain_core::documents::Frame,
    scope: jig_domain_core_vocabulary::people::ApplicationScope,
    query: &crate::ForgeRead,
) -> bool {
    use jig_domain_core_vocabulary::people::{ApplicationScope, DEPLOYMENT};
    match scope {
        ApplicationScope::Deployment => match query {
            crate::ForgeRead::Copy { .. } | crate::ForgeRead::Documents { .. } => unreachable!("task visibility reads"),
            crate::ForgeRead::History(query) => member(domain, env, decision, frame, query.project),
            crate::ForgeRead::View { project, .. }
            | crate::ForgeRead::Finding { project, .. }
            | crate::ForgeRead::Ways { project }
            | crate::ForgeRead::Milestone { project, .. } => member(domain, env, decision, frame, *project),
            crate::ForgeRead::ProgramEnvironment => {
                frame.deployment_role == Some(jig_domain_core_vocabulary::people::Role::Owner)
            }
            crate::ForgeRead::LimitHolds { .. }
            | crate::ForgeRead::Setting { kind: 20, scope: 0, number: 1 }
            | crate::ForgeRead::RevisionSetting { kind: 20, scope: 0, number: 1, .. } => true,
            crate::ForgeRead::Limits { .. }
            | crate::ForgeRead::Setting { .. }
            | crate::ForgeRead::RevisionSetting { .. }
            | crate::ForgeRead::ProposalItems { .. } => frame.deployment_role.is_some(),
        },
        ApplicationScope::Project(project) => {
            let own_kind = match query {
                crate::ForgeRead::Copy { .. } | crate::ForgeRead::Documents { .. } => {
                    unreachable!("task visibility reads")
                }
                crate::ForgeRead::History(query) => query.project == project,
                crate::ForgeRead::View { project: requested, .. }
                | crate::ForgeRead::Finding { project: requested, .. }
                | crate::ForgeRead::Ways { project: requested }
                | crate::ForgeRead::Milestone { project: requested, .. } => *requested == project,
                crate::ForgeRead::Setting { kind, scope, .. }
                | crate::ForgeRead::RevisionSetting { kind, scope, .. } => {
                    [2, 6, 7, 8, 10, 12, 13, 14, 15].contains(kind) && *scope == project
                }
                crate::ForgeRead::LimitHolds { .. } => true,
                crate::ForgeRead::Limits { .. }
                | crate::ForgeRead::ProposalItems { .. }
                | crate::ForgeRead::ProgramEnvironment => false,
            };
            project != DEPLOYMENT && own_kind && member(domain, env, decision, frame, project)
        }
        ApplicationScope::Own => false,
    }
}

fn setting_revision(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    frame: &jig_domain_core::documents::Frame,
    scope: jig_domain_core_vocabulary::people::ApplicationScope,
    setting: jig_domain_core::settings::Setting,
) -> Option<u32> {
    use jig_domain_core::{
        documents::Document,
        reads::{Answer, Read},
    };
    if let jig_domain_core_vocabulary::people::ApplicationScope::Project(project) = scope {
        let project = super::page_reads::project(domain, env, decision, frame.party, project)?;
        for (named, revision) in &project.application_settings {
            if *named == setting {
                return *revision;
            }
        }
        return None;
    }
    if frame.deployment_role.is_none() {
        // The public deployment setting is also available to signed-in project members.
        return domain.public_setting_revision;
    }
    let token = domain.fresh_part();
    let (answer, _) = super::page_reads::read(domain, env, decision, token, frame.party, Read::Settings)
        .expect("settings inventory has no store lane");
    if let Answer::Document(document) = answer
        && let Document::Settings(settings) = *document
    {
        for line in &settings.settings {
            if line.setting == setting {
                return line.last;
            }
        }
    }
    None
}

// A deployment-wide inbox may include several projects, through the party's live held-task query.
fn limit_holds(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    frame: &jig_domain_core::documents::Frame,
    scope: jig_domain_core_vocabulary::people::ApplicationScope,
    after: Option<u64>,
) -> crate::ForgeReadAnswer {
    use jig_domain_core::{
        documents::{PhaseClass, QueryOrder, TaskQuery},
        reads::{Answer, Read},
    };
    use jig_domain_core_vocabulary::people::ApplicationScope;
    let project = match scope {
        ApplicationScope::Project(project) => Some(project),
        ApplicationScope::Deployment => None,
        ApplicationScope::Own => unreachable!("admitted hold scope"),
    };
    let mut ordered = skein_lib::Map::uncapped();
    for row in domain.forge_limit_holds() {
        if row.task > after.unwrap_or(0) {
            ordered.insert(row.task, row).expect("one hold per task");
        }
    }
    let mut rows = List::with_capacity(32);
    if scope == ApplicationScope::Deployment && frame.deployment_role.is_some() {
        // Deployment members see the connector's own kept limit holds. These
        // are reconciled on the task transitions that change the hold.
        let mut last = None;
        for (task, row) in &ordered {
            if rows.room() == 0 {
                return crate::ForgeReadAnswer::LimitHolds { rows: rows.into_boxed(), next: last };
            }
            rows.push(row.clone()).expect("bounded hold page");
            last = Some(*task);
        }
        return crate::ForgeReadAnswer::LimitHolds { rows: rows.into_boxed(), next: None };
    }
    let mut next = None;
    if !ordered.is_empty() {
        let query = TaskQuery {
            project,
            requester: None,
            root: None,
            parent: None,
            label: None,
            phase: Some(PhaseClass::Held),
            executor: None,
            tracked: None,
            order: QueryOrder::Number,
            parts: List::with_capacity(0),
        };
        let mut cursor = None;
        for _ in 0..env.limits.tasks.tasks {
            let token = domain.fresh_part();
            let (answer, _) = super::page_reads::read(
                domain,
                env,
                decision,
                token,
                frame.party,
                Read::Tasks { query: query.clone(), live: cursor, ended: None },
            )
            .expect("held tasks have no store lane");
            let Answer::Tasks(page) = answer else { break };
            for line in &page.live {
                if let Some(row) = ordered.remove(&line.chip.number) {
                    if rows.room() == 0 {
                        return crate::ForgeReadAnswer::LimitHolds { rows: rows.into_boxed(), next };
                    }
                    next = Some(row.task);
                    rows.push(row).expect("bounded hold page");
                }
            }
            cursor = page.live_next;
            if cursor.is_none() || ordered.is_empty() {
                break;
            }
        }
    }
    crate::ForgeReadAnswer::LimitHolds { rows: rows.into_boxed(), next: None }
}

fn revision_begin(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: skein_lib::ReplyTo,
    party: u64,
    scope: jig_domain_core_vocabulary::people::ApplicationScope,
    query: crate::ForgeRead,
) {
    use jig_domain_core::reads::{Answer, Read, Why};
    let crate::ForgeRead::RevisionSetting { revision, .. } = query else { unreachable!("revision query") };
    let right = reply.into_token();
    let token = domain.fresh_part();
    if domain.revision_reads.insert(token, (right, query)).is_err() {
        return super::emit(
            decision,
            &env.limits,
            crate::Delivery::Read { reply: skein_lib::ReplyTo::new(right), answer: Answer::None(Why::Busy) },
        );
    }
    let read = match scope {
        jig_domain_core_vocabulary::people::ApplicationScope::Project(project) => {
            Read::RevisionMetadata { project, number: revision }
        }
        jig_domain_core_vocabulary::people::ApplicationScope::Deployment => Read::Revision { number: revision },
        jig_domain_core_vocabulary::people::ApplicationScope::Own => unreachable!("revision has a scope"),
    };
    if let Some((answer, facts)) = super::page_reads::read(domain, env, decision, token, party, read) {
        revision_answered(domain, env, decision, token, answer, facts);
    }
}

pub(super) fn revision_answer(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: skein_lib::ReplyTo,
    answer: jig_domain_core::reads::Answer,
) {
    let token = reply.into_token();
    let reply = skein_lib::ReplyTo::new(token);
    if let Some(admission) = domain.documents_admitting.remove(&token) {
        super::documents_read::admitted(domain, env, decision, reply, admission, answer);
    } else {
        super::emit(decision, &env.limits, crate::Delivery::Read { reply, answer });
    }
}

#[expect(clippy::wildcard_enum_match_arm, reason = "refused or non-revision answers keep the core's terminal")]
pub(super) fn revision_answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    token: skein_lib::Token,
    answer: jig_domain_core::reads::Answer,
    facts: Option<Box<jig_domain_core::reads::ApplicationFacts>>,
) {
    use jig_domain_core::reads::{Answer, ApplicationFacts, RevisionAnswer};
    let (right, query) = domain.revision_reads.remove(&token).expect("owned revision read");
    let reply = skein_lib::ReplyTo::new(right);
    let crate::ForgeRead::RevisionSetting { kind, scope, number, revision } = query else {
        unreachable!("revision query")
    };
    let setting = match &answer {
        Answer::Revision(answer) => match answer.as_ref() {
            RevisionAnswer::Revision { revision: record, .. } => {
                let Some(ApplicationFacts::Settings(window)) = facts.as_deref() else {
                    unreachable!("revision window")
                };
                revision_value(domain, record, (kind, scope, number), revision, window.oldest)
            }
            RevisionAnswer::Unknown | RevisionAnswer::Forgotten { .. } => crate::ForgeReadAnswer::Setting {
                value: None,
                revision: None,
                areas_from: None,
                combine_from: None,
                files: Box::new([]),
            },
        },
        _ => return super::emit(decision, &env.limits, crate::Delivery::Read { reply, answer }),
    };
    super::emit(decision, &env.limits, crate::Delivery::ForgeRead { reply, answer: setting });
}

fn revision_value(
    domain: &Domain,
    record: &jig_domain_core::settings::Revision,
    selector: (u32, u32, u32),
    revision: u32,
    oldest: u32,
) -> crate::ForgeReadAnswer {
    if record.head.number != revision || revision < oldest {
        return crate::ForgeReadAnswer::Setting {
            value: None,
            revision: None,
            files: Box::default(),
            areas_from: None,
            combine_from: None,
        };
    }
    let mut value = None;
    for item in &record.applications {
        if (item.kind, item.scope, item.number) == selector
            && let SizedEdit::Set { .. } = item.edit
        {
            if let Some(kept) = domain.forge.revision_setting(item.kind, item.scope, item.number, revision) {
                value = Some(Box::new(kept.clone()));
            }
            break;
        }
    }
    crate::ForgeReadAnswer::Setting {
        value,
        revision: Some(record.head.number),
        files: Box::default(),
        areas_from: None,
        combine_from: None,
    }
}

fn history_begin(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: skein_lib::ReplyTo,
    sign_in: u64,
    query: temper_engine_domain_forge::history::Query,
) {
    let Some(read) = domain.next_history_read.checked_add(1) else {
        super::emit(
            decision,
            &env.limits,
            crate::Delivery::Read {
                reply,
                answer: jig_domain_core::reads::Answer::None(jig_domain_core::reads::Why::Busy),
            },
        );
        return;
    };
    let token = reply.into_token();
    if domain.history_reads.insert(read, (skein_lib::ReplyTo::new(token), sign_in, query)).is_err() {
        super::emit(
            decision,
            &env.limits,
            crate::Delivery::Read {
                reply: skein_lib::ReplyTo::new(token),
                answer: jig_domain_core::reads::Answer::None(jig_domain_core::reads::Why::Busy),
            },
        );
        return;
    }
    domain.next_history_read = read;
    domain.work.push(Work::Forge(temper_engine_domain_forge::Event::ReadHistory { read, query }));
}
pub(super) fn history_answer(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    read: u64,
    answer: temper_engine_domain_forge::history::Reply,
) {
    let Some((reply, sign_in, query)) = domain.history_reads.remove(&read) else { return };
    let why = match super::page_reads::frame(domain, env, decision, sign_in) {
        Ok(frame) if member(domain, env, decision, &frame, query.project) => None,
        Ok(_) => Some(jig_domain_core::reads::Why::Unknown),
        Err(why) => Some(why),
    };
    let delivery = match why {
        Some(why) => crate::Delivery::Read { reply, answer: jig_domain_core::reads::Answer::None(why) },
        None => crate::Delivery::ForgeRead { reply, answer: crate::ForgeReadAnswer::History(answer) },
    };
    super::emit(decision, &env.limits, delivery);
}

fn held_areas(forge: &forge::Domain, project: u32) -> Option<Box<crate::HeldAreas>> {
    let areas = forge.project_areas(project);
    let source = areas.source?;
    let home = forge.repository(source.home).expect("the project's home supplied the areas");
    let mut names = List::with_capacity(u32::try_from(areas.areas.len()).expect("judged area count"));
    for area in areas.areas {
        names.push(area.name).expect("one name per area");
    }
    Some(Box::new(crate::HeldAreas {
        home: temper_engine_domain_translate::project_ways::repository_file_name(home),
        revision: source.revision,
        names: names.into_boxed(),
    }))
}
