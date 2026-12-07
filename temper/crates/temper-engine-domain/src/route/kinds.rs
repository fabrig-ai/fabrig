//! Typed settings handoffs within the root's decision
//! (temper/docs/design/domain/routing.md, 6;
//! temper/docs/design/protocol/configuration/settings-kinds.md, 1).
use alloc::boxed::Box;
use application::{Facts, Follows};
use jig_domain_contract::{Up, settings as application};
use skein_lib::{Env, List, Map, Queue};
use temper_engine_domain_forge::{self as forge, settings};

use crate::{Decision, Domain, Limits, Work};
use temper_engine_domain_translate::project_settings;

pub(super) fn ask(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, ask: application::Ask) {
    let mut out = Queue::uncapped();
    match ask {
        application::Ask::Judge { owner, revision: _, proposal, items, facts } => {
            let bounds = temper_engine_domain_settings::kinds::bounds(&env.limits);
            let mut judged = List::uncapped();
            for item in &items {
                let answer = judge(domain, env, decision, &bounds, &facts, proposal, item);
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
            let judged = restore(
                domain,
                &temper_engine_domain_settings::kinds::bounds(&env.limits),
                env.limits.authority.roles,
                &facts,
                proposal,
                &items,
                &mut out,
            );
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
    domain.give_deployment_charters(&facts.current.charters, &facts.current.catalogue);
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
        project_settings::restored_repairs(facts, &mut domain.forge, env.limits.tasks.spec_bytes);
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
    let limits = domain.limits;
    let config = settings_routes::OfferBounds {
        prepare: domain.config.prepare_kind.is_some(),
        slots: domain.config.prepare_capacity,
        turn: domain.config.turn_capacity,
        limits: &limits,
    };
    settings_routes::restore(&mut domain.forge, config, bounds, owner_roles, facts, proposal, items, out)
}

fn judge(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    bounds: &settings::Bounds,
    facts: &Facts,
    proposal: Option<u64>,
    item: &application::Item,
) -> application::Judged {
    let answer = settings_routes::judge(
        &domain.forge,
        offer_bounds(domain),
        &domain.kinds,
        bounds,
        env.limits.authority.roles,
        facts,
        proposal,
        item,
    );
    if item.kind == 12
        && let application::Judged::Accept { .. } | application::Judged::Same = answer
        && let application::Edit::Set(_) = item.edit
    {
        let asked = typed_items(domain, proposal, core::slice::from_ref(item));
        let Some(settings::Asked { edit: settings::Edit::Set(setting), .. }) = asked.first() else {
            unreachable!("a follow setting was judged")
        };
        let settings::Value::Follow(follow) = &setting.value else { unreachable!("kind 12 sets a follow") };
        if let Some(why) = follow_way_refusal(domain, env, decision, facts, item.scope, follow) {
            return application::Judged::Refuse { why: project_settings::follow_words(item.number, &[&why]) };
        }
    }
    answer
}

fn follow_way_refusal(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    facts: &Facts,
    project: u32,
    follow: &settings::Follow,
) -> Option<Box<[u8]>> {
    use super::work::following::{self, FollowWay};
    let person = match follow.owner {
        settings::FollowOwner::Person(person) => person,
        settings::FollowOwner::Task(task) => {
            let owner = project_settings::task(facts, project, task)
                .expect("structural judgement verified the live owning role");
            let super::tasks::Party::Person(person) = owner.requester else {
                return Some(b"its owning role has no person requester".as_slice().into());
            };
            person
        }
    };
    let mut roster = None;
    for given in &facts.rosters {
        if given.scope == project {
            roster = Some(given);
            break;
        }
    }
    match following::resolve(domain, env, decision, FollowWay { project, person, name: follow.way.as_deref(), roster })
    {
        Ok(_) => None,
        Err(why) => Some(following::refusal_words(domain, project, why)),
    }
}

// temper/docs/design/domain/forge/change/gates.md, 3: eligibility joins the forge's rule with the core's people.
/// Acceptance's approval refusal, judged for one project at the call
/// (temper/docs/design/domain/agent/ask-temper.md, 2; domain/forge/change/gates.md, 3).
pub(super) fn call_approval_refusal(
    domain: &Domain,
    roster: &application::Roster,
    kinds: &[crate::KindValue],
) -> Option<Box<[u8]>> {
    settings_routes::call_approval_refusal(&domain.forge, roster, kinds)
}
fn typed_items(domain: &Domain, proposal: Option<u64>, items: &[application::Item]) -> Box<[settings::Asked]> {
    settings_routes::typed_items(&domain.forge, &domain.kinds, proposal, items)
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
    use super::documents_read::{self, Admission, Query};
    match query {
        crate::ForgeRead::Playground => {
            super::playground::tours::read(domain, env, decision, reply, sign_in);
        }
        crate::ForgeRead::Documents { task, query } => {
            let admission = Admission { sign_in, scope, task, query: Query::Documents(query) };
            documents_read::start(domain, env, decision, reply, admission);
        }
        crate::ForgeRead::CopyChanges { task, query } => {
            let admission = Admission { sign_in, scope, task, query: Query::CopyChanges(query) };
            documents_read::start(domain, env, decision, reply, admission);
        }
        crate::ForgeRead::HandedFile { task, number, from } => {
            let admission = Admission { sign_in, scope, task, query: Query::HandedFile { number, from } };
            documents_read::start(domain, env, decision, reply, admission);
        }
        other @ (crate::ForgeRead::Copy { .. }
        | crate::ForgeRead::Chats { .. }
        | crate::ForgeRead::Limits { .. }
        | crate::ForgeRead::LimitHolds { .. }
        | crate::ForgeRead::Milestone { .. }
        | crate::ForgeRead::Ways { .. }
        | crate::ForgeRead::WaysBatch(_)
        | crate::ForgeRead::History(_)
        | crate::ForgeRead::Finding { .. }
        | crate::ForgeRead::View { .. }
        | crate::ForgeRead::ProgramEnvironment
        | crate::ForgeRead::RevisionSetting { .. }
        | crate::ForgeRead::Setting { .. }
        | crate::ForgeRead::ProposalItems { .. }) => read_visible(domain, env, decision, reply, sign_in, scope, other),
    }
}

#[expect(clippy::too_many_lines, reason = "the forge dispatch keeps each read beside its scope check")]
fn read_visible(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: skein_lib::ReplyTo,
    sign_in: u64,
    scope: jig_domain_core_vocabulary::people::ApplicationScope,
    query: crate::ForgeRead,
) {
    use jig_domain_core::reads::Answer;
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
    if let crate::ForgeRead::Chats { project } = query {
        return super::copy_read::chats::start(
            domain,
            env,
            decision,
            frame,
            project,
            super::copy_read::chats::To::Read(reply),
        );
    }
    if !read_allowed(domain, env, decision, &frame, scope, &query) {
        return super::emit(
            decision,
            &env.limits,
            crate::Delivery::Read { reply, answer: Answer::None(jig_domain_core::reads::Why::Unknown) },
        );
    }
    let answer = match query {
        crate::ForgeRead::Playground
        | crate::ForgeRead::Copy { .. }
        | crate::ForgeRead::Documents { .. }
        | crate::ForgeRead::CopyChanges { .. }
        | crate::ForgeRead::HandedFile { .. }
        | crate::ForgeRead::Chats { .. } => {
            unreachable!("task visibility reads")
        }
        crate::ForgeRead::History(query) => return history_begin(domain, env, decision, reply, sign_in, query),
        crate::ForgeRead::View { project, address } => {
            let reader = super::ways::copy_ways::Reader { party: frame.party, kind: frame.kind };
            return super::ways::view::read_as(domain, env, decision, reply, project, address, sign_in, reader);
        }
        crate::ForgeRead::Ways { project } => {
            crate::ForgeReadAnswer::Ways(Box::new(super::work::ways(domain, project)))
        }
        crate::ForgeRead::WaysBatch(batch) => {
            return super::ways::batch::read(domain, env, decision, reply, &frame, *batch);
        }
        crate::ForgeRead::Milestone { project, task } => {
            return super::page_reads::milestone(domain, env, decision, frame.party, project, task, reply);
        }
        crate::ForgeRead::Finding { project, number } => {
            return read_finding(domain, env, decision, reply, frame.party, project, number);
        }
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
                stock: if (kind == 4 || kind == 5 || kind == 14) && setting_scope != 0 {
                    match temper_engine_domain_translate::project_ways::stock_refusal(&domain.forge, setting_scope) {
                        Some(stock) => Some(Box::new(stock)),
                        None => None,
                    }
                } else {
                    None
                },
                areas_from: if kind == 14 && number == 1 {
                    temper_engine_domain_settings::kinds::held_areas(&domain.forge, setting_scope)
                } else {
                    None
                },
                combine_from: if kind == 4 && number == 1 {
                    temper_engine_domain_translate::project_ways::held_combine(&domain.forge, setting_scope)
                } else {
                    None
                },
                files: if (kind == 4 || kind == 5) && number == 1 {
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
                owned_approval: settings_routes::owned_approval(&domain.forge, &items),
                items,
            }
        }
    };
    super::emit(decision, &env.limits, crate::Delivery::ForgeRead { reply, answer });
}

pub(super) fn member(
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
    decision: &mut Decision,
    reply: skein_lib::ReplyTo,
    party: u64,
    project: u32,
    number: u32,
) {
    let roster = super::findings::roster(domain, env, project);
    let by = forge::Filer::Party(party);
    if let Some(triager) = super::findings::outlook_triager(domain, project, number, by, roster.as_ref()) {
        return super::page_reads::finding_funds(domain, env, decision, party, (project, number), triager, reply);
    }
    let finding = super::findings::read_by(domain, env, project, number, by, roster.as_ref(), None, None);
    finding_reply(env, decision, reply, finding);
}

pub(super) fn finding_reply(
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: skein_lib::ReplyTo,
    finding: Option<forge::FindingAnswer>,
) {
    let answer = crate::ForgeReadAnswer::Finding(match finding {
        Some(answer) => Some(Box::new(answer)),
        None => None,
    });
    super::emit(decision, &env.limits, crate::Delivery::ForgeRead { reply, answer });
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
    if let crate::ForgeRead::Setting { kind: 7 | 8 | 10, .. }
    | crate::ForgeRead::RevisionSetting { kind: 7 | 8 | 10, .. } = query
    {
        return false;
    }
    match scope {
        ApplicationScope::Deployment => match query {
            crate::ForgeRead::Playground
            | crate::ForgeRead::Copy { .. }
            | crate::ForgeRead::Documents { .. }
            | crate::ForgeRead::CopyChanges { .. }
            | crate::ForgeRead::HandedFile { .. }
            | crate::ForgeRead::Chats { .. } => unreachable!("task visibility reads"),
            crate::ForgeRead::History(query) => member(domain, env, decision, frame, query.project),
            crate::ForgeRead::WaysBatch(_) => false,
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
                crate::ForgeRead::Playground
                | crate::ForgeRead::Copy { .. }
                | crate::ForgeRead::Documents { .. }
                | crate::ForgeRead::CopyChanges { .. }
                | crate::ForgeRead::HandedFile { .. }
                | crate::ForgeRead::Chats { .. } => {
                    unreachable!("task visibility reads")
                }
                crate::ForgeRead::History(query) => query.project == project,
                crate::ForgeRead::WaysBatch(batch) => batch.project == project,
                crate::ForgeRead::View { project: requested, .. }
                | crate::ForgeRead::Finding { project: requested, .. }
                | crate::ForgeRead::Ways { project: requested }
                | crate::ForgeRead::Milestone { project: requested, .. } => *requested == project,
                crate::ForgeRead::Setting { kind, scope, .. }
                | crate::ForgeRead::RevisionSetting { kind, scope, .. } => {
                    [2, 6, 8, 12, 13, 14, 15].contains(kind) && *scope == project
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
    let mut ordered = Map::uncapped();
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
            work_roots: false,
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
    if let Some(admission) = domain.task_forge_admitting.remove(&token) {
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
                stock: None,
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
    settings_routes::revision_value(&domain.forge, record, selector, revision, oldest)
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

use temper_engine_domain_settings::kinds as settings_routes;

fn offer_bounds(domain: &Domain) -> settings_routes::OfferBounds<'_> {
    settings_routes::OfferBounds {
        prepare: domain.config.prepare_kind.is_some(),
        slots: domain.config.prepare_capacity,
        turn: domain.config.turn_capacity,
        limits: &domain.limits,
    }
}
