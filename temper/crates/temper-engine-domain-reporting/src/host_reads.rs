//! Host deliveries assembled from one admitted rendering flight.
use crate::calls::{Flight, FlightRender, SeeReading};
use alloc::boxed::Box;
use jig_domain_contract::{lifecycle, ops};
use jig_domain_core::{self as core, engine::host, settings::Setting};
use skein_lib::{List, ReplyTo};
use temper_engine_domain_boundary::{AskHow, HostDelivery};
use temper_engine_domain_forge as forge;
use temper_engine_domain_see::{PersonForge, ProjectPerson, SeeAnswer, SeeNotRead, SeeSettings, inventory};
use temper_engine_domain_store::CallAnswer;

#[must_use]
pub fn render(forge: &forge::Domain, flight: &Flight, to: ReplyTo, answer: CallAnswer) -> HostDelivery {
    let key = flight.key.expect("decoded typed call");
    if let FlightRender::Settings { see: Some(see), from, .. } = &flight.render {
        match see.reading {
            SeeReading::Settings | SeeReading::Proposal | SeeReading::Person(_) => {
                return HostDelivery::See {
                    to,
                    line: see.line.clone(),
                    from: *from,
                    page: see.page.clone(),
                    answer: Box::new(SeeAnswer::Call { tool: b"settings", answer: Box::new(answer) }),
                };
            }
            SeeReading::Head | SeeReading::File => {}
        }
    }
    // Fresh and unsettled replay replies carry only the core's part.
    let answer = match &flight.render {
        FlightRender::Document(document) => document.join(answer),
        FlightRender::Remember(remember) => remember.join(answer),
        FlightRender::Amended(changed) => {
            if let CallAnswer::Revised { task, revision } = answer {
                CallAnswer::Amended { task, revision, changed: *changed }
            } else {
                answer
            }
        }
        FlightRender::Change(change) => {
            if let CallAnswer::DelegationRefused(problem) = &answer
                && problem.why == jig_domain_core_vocabulary::tasks::Refusal::Unknown
            {
                CallAnswer::ChangeRefused {
                    problem: Box::new(problem.clone()),
                    named: change.named.clone(),
                    repositories: change_repositories(forge, change.project),
                }
            } else {
                answer
            }
        }
        FlightRender::Plain
        | FlightRender::RunRead
        | FlightRender::ProjectRead
        | FlightRender::ForgeRead(_)
        | FlightRender::BranchFile { .. }
        | FlightRender::NamedTests(_)
        | FlightRender::Settings { .. }
        | FlightRender::PersonRoles(_) => answer,
    };
    HostDelivery::Render {
        to,
        key,
        name: flight.name.clone(),
        tool: flight.tool.clone(),
        read: flight.render.read(),
        job: flight.job,
        page: flight.page,
        ask: if is_decided(&answer) { flight.how } else { AskHow::None },
        start_view: flight.work.starts(),
        answer,
    }
}

fn is_decided(answer: &CallAnswer) -> bool {
    let CallAnswer::Decided { .. } = answer else { return false };
    true
}

#[must_use]
#[expect(clippy::too_many_lines, reason = "the settings flight matches each typed override without closures")]
pub fn settings(
    forge: &forge::Domain,
    flight: &Flight,
    to: ReplyTo,
    answer: Box<core::SettingsAnswer>,
    facts: Option<Box<host::SettingsFacts>>,
) -> HostDelivery {
    let FlightRender::Settings { see, from, requested, asked } = &flight.render else {
        unreachable!("settings rendering context")
    };
    let (project, head, scope_exists, listed) = match facts {
        Some(facts) => match *facts {
            host::SettingsFacts::Inventory(inventory) => (None, None, false, Some(inventory)),
            host::SettingsFacts::Setting { project, head, scope_exists } => {
                (Some(project), Some(head), scope_exists, None)
            }
        },
        None => (None, None, false, None),
    };
    // A home file replaces the whole project list, not just the numbers it names.
    if let Some(see) = see
        && let Some((Setting::Application { kind: 2, scope, number }, 0)) = *asked
        && scope_exists
        && project == Some(scope)
        && let Some((rules, commit)) = forge.file_landing_rules(scope)
    {
        let answer = match file_rule(rules, number) {
            Some(rule) => SeeAnswer::LandingRule { rule: Box::new(rule.clone()), commit },
            None => SeeAnswer::NotRead(SeeNotRead::NoSetting),
        };
        return HostDelivery::See {
            to,
            line: see.line.clone(),
            from: *from,
            page: see.page.clone(),
            answer: Box::new(answer),
        };
    }
    let mut application = match head {
        Some(head) => settings_value(forge, &answer, head),
        None => None,
    };
    let mut answer = answer;
    if let Some(newest) = head {
        let setting = match *asked {
            Some((setting @ Setting::Application { kind: 2, scope, number }, 0))
                if see.is_some() && scope != 0 && project == Some(scope) && scope_exists =>
            {
                if let Some(held) = file_rule(&forge::settings::Held::stock_project(scope), number) {
                    application = Some(forge::settings::SizedValue {
                        size: 0,
                        value: forge::settings::Value::Rule(held.rule.clone()),
                    });
                    Some(setting)
                } else {
                    answer = Box::new(jig_domain_core::SettingsAnswer::Unknown);
                    None
                }
            }
            Some((setting @ Setting::Application { kind: kind @ (9 | 11), scope: 0, number }, revision))
                if let jig_domain_core::SettingsAnswer::Unknown = answer.as_ref()
                    && (revision == 0 || revision == newest)
                    && number > 0
                    && number <= jig_domain_core_vocabulary::people::NUMBERS =>
            {
                application = forge.setting(kind, 0, number).cloned();
                Some(setting)
            }
            _ => None,
        };
        if let Some(setting) = setting {
            answer = Box::new(jig_domain_core::SettingsAnswer::Setting(jig_domain_core::reads::SettingDocument {
                project: None,
                overlay: None,
                setting,
                revision: newest,
                value: None,
                application: None,
                proposed: None,
            }));
        }
    }
    let project_landing_rule = if see.is_some()
        && let jig_domain_core::SettingsAnswer::Unknown = answer.as_ref()
        && let Some((Setting::Application { kind: 1, scope: 0, number }, _)) = *asked
        && let Some(project) = project
        && match forge.file_landing_rules(project) {
            Some((rules, _)) => file_rule(rules, number).is_some(),
            None => file_rule(&forge::settings::Held::stock_project(project), number).is_some(),
        } {
        Some(number)
    } else {
        None
    };
    let (repositories, people, forge_people, offer) = match listed {
        Some(listed) => (
            temper_engine_domain_see::forge::repositories(forge, listed.project),
            settings_people(forge, flight.requester, listed.project, &listed.members),
            inventory::forge_people(forge, listed.project),
            inventory::offer(listed.models),
        ),
        None => (Box::from([]), Box::from([]), Box::from([]), Box::from([])),
    };
    match see {
        Some(see) => {
            // This read is authorized even if kind 14 is absent. Answer with the areas in force.
            let answer = if let Some((Setting::Application { kind: 14, scope, number: 1 }, 0)) = *asked
                && scope != 0
            {
                SeeAnswer::Areas(Box::new(temper_engine_domain_see::forge::areas(forge, scope)))
            } else {
                SeeAnswer::Settings(Box::new(SeeSettings {
                    answer: *answer,
                    repositories,
                    people,
                    forge_people,
                    offer,
                    application,
                    requested: *requested,
                    project_landing_rule,
                }))
            };
            HostDelivery::See {
                to,
                line: see.line.clone(),
                from: *from,
                page: see.page.clone(),
                answer: Box::new(answer),
            }
        }
        None => HostDelivery::Settings {
            to,
            repositories,
            people,
            forge_people,
            offer,
            application,
            answer,
            from: *from,
            requested: *requested,
        },
    }
}

fn file_rule(rules: &[forge::settings::Held], number: u32) -> Option<&forge::settings::Held> {
    rules.get(skein_lib::usize_of(number.checked_sub(1)?))
}

/// Project roles and forge identities are context of an authorized inventory alone.
fn settings_people(
    forge: &forge::Domain,
    requester: Option<ops::Party>,
    project: u32,
    members: &[host::SettingsMember],
) -> Box<[ProjectPerson]> {
    let mut people = List::with_capacity(u32::try_from(members.len()).expect("bounded project members"));
    for member in members {
        match member.kind {
            jig_domain_core_vocabulary::people::Kind::Person => {}
            jig_domain_core_vocabulary::people::Kind::Service => continue,
        }
        people
            .push(ProjectPerson {
                person: member.person,
                role: member.role.number(),
                login: member.identity.login.clone(),
                forges: person_forges(forge, project, member.person, &member.identity.key),
                you: requester == Some(ops::Party::Person(member.person)),
            })
            .expect("at most one person per holding");
    }
    people.into_boxed()
}

/// A person's account on each forge of the project's repositories (domain/agent/agents.md, 1).
#[must_use]
pub fn person_forges(
    connector: &forge::Domain,
    project: u32,
    person: u64,
    identity: &lifecycle::IdentityKey,
) -> Box<[PersonForge]> {
    let repositories = connector.readable_repositories(project);
    let capacity = u32::try_from(repositories.len()).expect("bounded repositories");
    let mut seen = skein_lib::Set::with_capacity(capacity);
    let mut forges = List::with_capacity(capacity);
    for repository in repositories {
        let forge = repository.provider.forge;
        if !seen.insert(forge).expect("at most one forge per repository") {
            continue;
        }
        let user = person_forge_user(connector, forge, person, identity);
        let writer = match user {
            Some(user) => connector.is_writer(forge, user),
            None => false,
        };
        forges
            .push(PersonForge { host: repository.host.clone(), user, writer })
            .expect("at most one forge per repository");
    }
    forges.into_boxed()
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

/// The core's successful newest-revision read supplies the document and family check;
/// the connector supplies only its own value (jig's domain/engine/settings-application.md, 1).
fn settings_value(
    forge: &forge::Domain,
    answer: &core::SettingsAnswer,
    head: u32,
) -> Option<temper_engine_domain_forge::settings::SizedValue> {
    let core::SettingsAnswer::Setting(document) = answer else { return None };
    let Setting::Application { kind, scope, number } = document.setting else { return None };
    if kind == 7 || kind == 8 || kind == 10 || document.revision != head {
        return None;
    }
    forge.setting(kind, scope, number).cloned()
}

fn change_repositories(forge: &forge::Domain, project: u32) -> Box<[Box<[u8]>]> {
    let repositories = forge.writable_repositories(project);
    let mut names = List::with_capacity(u32::try_from(repositories.len()).expect("bounded repositories"));
    for repository in repositories {
        names.push(forge::routing::repository_name(repository)).expect("one name per writable repository");
    }
    names.into_boxed()
}

use crate::calls::Calls;
use crate::replies as reporting;
use jig_domain_core::{SettledAnswer, SettledCall};
use skein_lib::Token;
use temper_engine_domain_boundary::Fact;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_store::CallKey;

#[derive(Debug)]
pub struct Settlement {
    pub key: CallKey,
    pub call: SettledCall,
    pub recorded: bool,
    pub diagnostic: Option<Fact>,
}

pub fn rendered(calls: &mut Calls, limits: &Limits, right: Token, answer: SettledAnswer) -> Option<Settlement> {
    let flight = calls.take_render(&right)?;
    let mut diagnostic = None;
    let key = flight.key?;
    let answer = change_refusal(limits, &flight, answer);
    let answer = person_refusal(limits, &flight, answer);
    let mut call = SettledCall { serial: 0, tool: flight.tool, answer };
    let recorded = !flight.render.is_core_read() && flight.kept.is_some();
    let answer_bytes = match flight.kept {
        Some(kept) if recorded => kept.bytes,
        Some(_) | None => Some(0),
    };
    change_notices(limits, &flight.render, &mut call, answer_bytes);
    let excess = reporting::render_excess(limits, &call, answer_bytes);
    let fits = excess.is_none();
    if let Some((reason, measured, limit)) = excess {
        call.answer = match flight.render {
            FlightRender::ForgeRead(read) => {
                diagnostic = Some(Fact::ReadRefused {
                    task: key.task,
                    attempt: key.attempt,
                    tool: call.tool.clone(),
                    layer: "host-render",
                    reason,
                    findings: Box::new([]),
                    error: None,
                    job: flight.job,
                });
                reporting::read_size_refusal(limits, &call.tool, reason, measured, limit, &read)
            }
            FlightRender::Plain
            | FlightRender::RunRead
            | FlightRender::ProjectRead
            | FlightRender::BranchFile { .. }
            | FlightRender::NamedTests(_)
            | FlightRender::Settings { .. }
            | FlightRender::Amended(_)
            | FlightRender::Change(_)
            | FlightRender::Document(_)
            | FlightRender::Remember(_)
            | FlightRender::PersonRoles(_) => SettledAnswer::Host { error: true, body: Box::from(b"busy".as_slice()) },
        };
    }
    Some(Settlement { key, call, recorded: fits && recorded, diagnostic })
}
/// Name refused person roles before settlement so retries keep the same feedback.
fn person_refusal(limits: &Limits, flight: &Flight, answer: SettledAnswer) -> SettledAnswer {
    let FlightRender::PersonRoles(_) = &flight.render else { return answer };
    let Some(kept) = &flight.kept else { return answer };
    reporting::person_refusal(limits, &kept.executors, answer)
}

/// Add notices only after jig admitted the delegation, and before keeping the answer.
fn change_notices(limits: &Limits, render: &FlightRender, call: &mut SettledCall, answer_bytes: Option<u64>) {
    let FlightRender::Change(change) = render else { return };
    reporting::change_notices(limits, &change.ignored, call, answer_bytes);
}

/// Add the blocked producers before settlement, so replay keeps these words.
fn change_refusal(limits: &Limits, flight: &Flight, answer: SettledAnswer) -> SettledAnswer {
    let FlightRender::Change(change) = &flight.render else { return answer };
    let Some(kept) = &flight.kept else { return answer };
    reporting::change_refusal(limits, &kept.executors, &change.producers, answer)
}
