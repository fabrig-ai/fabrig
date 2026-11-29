//! The decoded engine tools, translated into core or connector vocabulary
//! (domain/routing.md, 2; jig's `domain/engine/executors-tools.md`, 1).
use super::work::role_control;
use super::{
    Decision, Delegate, Domain, Env, EscalationChoice, Limits, MessageForm, ProposalChoice, ProposedAction, ReplyTo,
    Tool, Work, call_answer, current_proof, delegate_call, forge_route, relay_call, tool_kind,
};
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_tasks as tasks;

/// Resolve a read's project repository before either read is admitted.
fn read_repository(
    domain: &mut Domain,
    right: skein_lib::Token,
    key: crate::CallKey,
    repository: Option<Box<[u8]>>,
) -> Option<temper_engine_domain_forge::Repository> {
    let project = match domain.engine.core().tasks.delegation(key.task) {
        Some(context) => Some(context.project),
        None => None,
    };
    let resolved = match project {
        Some(project) => forge_route::named_repository(domain, project, repository.as_deref()),
        None => Err(tasks::Refusal::Unknown),
    };
    match resolved {
        Ok(adopted) => Some(adopted),
        Err(_) => {
            let repositories = match project {
                Some(project) => forge_route::read_repositories(domain, project),
                None => Box::new([]),
            };
            super::host_route::read(
                domain,
                ReplyTo::new(right),
                super::CallAnswer::ReadRepositoryRefused { named: repository, repositories },
            );
            None
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "the root translates every temper host tool into core or connector vocabulary"
)]
pub(crate) fn relay_payload(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply_to: ReplyTo,
    key: crate::CallKey,
    body: crate::Call,
) {
    assert!(current_proof(domain, key.task, key.attempt), "fleet only relays a current claim");
    if let Tool::ReadTask { task, field, from } = body.tool {
        let room = crate::limits::task_read_room(&domain.limits, domain.reply_bound(key));
        domain.work.push(Work::Core(core::Event::Read {
            reader: core::reads::Reader::Run { to: reply_to, key, standing: core::reads::Standing::Itself },
            read: core::reads::Read::RelatedTaskText { task, field, from, room },
        }));
        return;
    }
    // Settings reads enter before replay and admission to the durable call map.
    // The core checks their family and answers denials through its immediate lane.
    if let Tool::Settings { mut read, .. } = body.tool {
        if let core::SettingsRead::Setting { revision, .. } = &mut read
            && *revision == 0
        {
            *revision = domain.engine.core().current.newest();
        }
        domain.work.push(Work::Core(core::Event::Read {
            reader: core::reads::Reader::Run { to: reply_to, key, standing: core::reads::Standing::Itself },
            read: read.into_read(),
        }));
        return;
    }
    if let Some(core::CallPart::Effect {
        deadline,
        outcome:
            None
            | Some(
                core::effects::connector::OutboxOutcome::Uncertain
                | core::effects::connector::OutboxOutcome::Held { .. },
            ),
        ..
    }) = domain.engine.core().call_parts.get(&key)
        && env.wall < *deadline
    {
        let deadline = *deadline;
        let owner = domain.engine.core_mut().effect_owner();
        domain.work.push(Work::Core(core::Event::EffectStart {
            owner,
            connector: domain.config.forge_connector,
            origin: core::EffectOrigin::Call { to: reply_to, key, deadline },
        }));
        return;
    }
    let reading = crate::translate::is_core_read(&body.tool);
    let replay = if reading { None } else { call_answer(domain, key) };
    match replay {
        Some(answer) => relay_call(domain, &env.limits, decision, reply_to, answer),
        None => {
            if let Some(kind) = tool_kind(&body.tool)
                && let Some(part) = domain.engine.core().authorize_tool(key, kind)
            {
                if reading {
                    super::host_route::read(
                        domain,
                        reply_to,
                        super::CallAnswer::from_core(&part).expect("core tool authorization answer"),
                    );
                } else {
                    domain.work.push(Work::Core(core::Event::NamedAnswer { to: reply_to, key, part }));
                }
                return;
            }
            let right = reply_to.into_token();
            if let Tool::ReadBranchFile { repository, mut branch, path, mut max_bytes } = body.tool {
                let Some(adopted) = read_repository(domain, right, key, repository) else { return };
                if branch.is_empty() {
                    branch = adopted.settings.default_branch;
                }
                if max_bytes == 0 {
                    max_bytes = env.limits.forge.client.answer_bytes;
                }
                let read = skein_forge::api::Read::Branch { branch: branch.clone() };
                domain.call_renders.get_mut(&right).expect("decoded branch-file flight").render =
                    super::host_route::FlightRender::BranchFile {
                        repository: adopted.provider,
                        branch,
                        path,
                        max_bytes,
                    };
                Domain::read_forge_call(domain, &env.limits, ReplyTo::new(right), key, adopted.provider, read);
                return;
            }
            let tool = if let Tool::ReadNamed { repository, mut read } = body.tool {
                let Some(adopted) = read_repository(domain, right, key, repository) else { return };
                if let skein_forge::api::Read::Branch { branch } | skein_forge::api::Read::Protection { branch } =
                    &mut read
                    && branch.is_empty()
                {
                    *branch = adopted.settings.default_branch;
                }
                if let skein_forge::api::Read::File { max_bytes, .. } | skein_forge::api::Read::Job { max_bytes, .. } =
                    &mut read
                    && *max_bytes == 0
                {
                    *max_bytes = env.limits.forge.client.answer_bytes;
                }
                domain.call_renders.get_mut(&right).expect("decoded named read").render =
                    super::host_route::FlightRender::ForgeRead(Box::new(read.clone()));
                Tool::ReadForge { repository: adopted.provider, read }
            } else {
                body.tool
            };
            let reply_to = ReplyTo::new(right);
            match tool {
                Tool::See { line, from } => super::see::call(domain, env, decision, reply_to, key, line, from),
                Tool::Document { action, body } => {
                    super::document::call(domain, env, decision, reply_to, key, action, body);
                }
                Tool::Remember { action } => super::remember::call(domain, env, decision, reply_to, key, action),
                Tool::Red(call) => super::red_tool::call(domain, env, decision, reply_to, key, call),
                Tool::Finding(call) => super::finding_tool::call(domain, env, decision, reply_to, key, call),
                Tool::Follow(call) => super::follow_tool::call(domain, env, decision, reply_to, key, call),
                Tool::Decided(call) => super::decided::call(domain, env, decision, reply_to, key, call),
                Tool::ReadTask { .. } => unreachable!("task reads enter before replay"),
                Tool::Settings { .. } => unreachable!("settings reads enter before replay"),
                tool @ Tool::ProposeSettingsNote { .. } => {
                    super::host_route::settings_note(
                        domain,
                        env,
                        decision,
                        reply_to,
                        crate::Call { completion: body.completion, position: body.position, tool },
                    );
                }
                tool @ Tool::ProposeSettings { .. } => propose_settings(domain, reply_to, key, tool),
                Tool::ReadNamed { .. } | Tool::ReadBranchFile { .. } => {
                    unreachable!("named reads resolved before deciding")
                }
                Tool::Change { changes } => {
                    work_tool(domain, env, decision, reply_to, key, WorkTool::Change(changes));
                }
                Tool::Goal { words, recipe, work, advisor, agree } => {
                    let goal = GoalTool { words, recipe, work, advisor, agree };
                    work_tool(domain, env, decision, reply_to, key, WorkTool::Goal(goal));
                }
                Tool::Unavailable => {
                    domain.work.push(Work::Core(core::Event::NamedAnswer {
                        to: reply_to,
                        key,
                        part: core::CallPart::Unavailable,
                    }));
                }
                Tool::RejectedNote(why) => domain.work.push(Work::Core(core::Event::NamedAnswer {
                    to: reply_to,
                    key,
                    part: core::CallPart::NoteRefused(why),
                })),
                Tool::Note { entry, recalled, records } => domain.work.push(Work::Core(core::Event::NamedAction {
                    to: reply_to,
                    key,
                    action: core::NamedAction::Note { entry, recalled, records },
                })),
                Tool::NoteLines { entry, recalled, range, records } => {
                    domain.work.push(Work::Core(core::Event::NamedAction {
                        to: reply_to,
                        key,
                        action: core::NamedAction::NoteLines { entry, recalled, range, records },
                    }));
                }
                Tool::MarkRead { messages } => domain.work.push(Work::Core(core::Event::NamedAction {
                    to: reply_to,
                    key,
                    action: core::NamedAction::MarkRead { messages },
                })),
                Tool::Recall { by, page } => domain.work.push(Work::Core(core::Event::Read {
                    reader: core::reads::Reader::Run { to: reply_to, key, standing: core::reads::Standing::Itself },
                    read: core::reads::Read::Recall { by, page },
                })),
                Tool::Rejected(why) => domain.work.push(Work::Core(core::Event::NamedAnswer {
                    to: reply_to,
                    key,
                    part: core::CallPart::DelegationRefused(tasks::Problem::new(None, why)),
                })),
                Tool::RejectedMessage(why) => domain.work.push(Work::Core(core::Event::NamedAnswer {
                    to: reply_to,
                    key,
                    part: core::CallPart::MessageRefused(tasks::Problem::new(None, why)),
                })),
                Tool::RejectedControl(why) => domain.work.push(Work::Core(core::Event::NamedAnswer {
                    to: reply_to,
                    key,
                    part: core::CallPart::ControlRefused(tasks::Problem::new(None, why)),
                })),
                Tool::RejectedProposal(why) => domain.work.push(Work::Core(core::Event::NamedAnswer {
                    to: reply_to,
                    key,
                    part: core::CallPart::ProposalRefused(tasks::Problem::new(None, why)),
                })),
                Tool::Delegate { batch } => {
                    if let Some(words) = role_control::batch(domain, key.task, &batch) {
                        refuse_role_call(domain, reply_to, words.into());
                    } else {
                        delegate_call(domain, env, reply_to, key, batch);
                    }
                }
                Tool::Propose { action, reason, as_holder } => match action {
                    ProposedAction::Effect { repository, resource, write } => forge_route::effect_call(
                        domain,
                        env,
                        decision,
                        reply_to,
                        key,
                        repository,
                        resource,
                        *write,
                        Some((reason, as_holder)),
                    ),
                    action @ (ProposedAction::Batch(_)
                    | ProposedAction::Amend { .. }
                    | ProposedAction::Widen { .. }
                    | ProposedAction::Release { .. }) => {
                        propose_call(domain, reply_to, key, action, reason, as_holder);
                    }
                },
                Tool::Decide { proposer, proposal, decision: choice } => {
                    domain.work.push(Work::Core(core::Event::NamedAction {
                        to: reply_to,
                        key,
                        action: core::NamedAction::DecideProposal {
                            proposer,
                            proposal,
                            choice: match choice {
                                ProposalChoice::Accept => core::ProposalChoice::Accept,
                                ProposalChoice::Reject { reason } => core::ProposalChoice::Reject { reason },
                                ProposalChoice::Pass => core::ProposalChoice::Pass,
                            },
                        },
                    }));
                }
                Tool::Withdraw { proposal } => {
                    domain.work.push(Work::Core(core::Event::NamedAction {
                        to: reply_to,
                        key,
                        action: core::NamedAction::WithdrawProposal { proposal },
                    }));
                }
                Tool::DecideEscalation { task, revision, decision: choice } => {
                    domain.work.push(Work::Core(core::Event::NamedAction {
                        to: reply_to,
                        key,
                        action: core::NamedAction::DecideEscalation {
                            task,
                            revision,
                            choice: match choice {
                                EscalationChoice::Release => core::EscalationChoice::Release,
                                EscalationChoice::Reject { reason } => core::EscalationChoice::Reject { reason },
                                EscalationChoice::Pass => core::EscalationChoice::Pass,
                            },
                        },
                    }));
                }
                Tool::Amend { keep_parameters, target, revision, amendment } => {
                    if let Some(words) = role_control::amendment(domain, key.task, target, &amendment) {
                        refuse_role_call(domain, reply_to, words);
                        return;
                    }
                    domain.work.push(Work::Core(core::Event::NamedAction {
                        to: reply_to,
                        key,
                        action: core::NamedAction::Amend { keep_parameters, target, revision, amendment },
                    }));
                }
                Tool::Cancel { target, reason } => {
                    domain.work.push(Work::Core(core::Event::NamedAction {
                        to: reply_to,
                        key,
                        action: core::NamedAction::Control {
                            cancel: tasks::Cancel { task: target, reason, grace: None, message: None },
                        },
                    }));
                }
                Tool::Release { target, revision, again } => {
                    domain.work.push(Work::Core(core::Event::NamedAction {
                        to: reply_to,
                        key,
                        action: core::NamedAction::Release { target, revision, again },
                    }));
                }
                Tool::Measure { target, revision } => {
                    domain.work.push(Work::Core(core::Event::NamedAction {
                        to: reply_to,
                        key,
                        action: core::NamedAction::Measure { target, revision },
                    }));
                }
                Tool::Message { target, form, words } => {
                    let kind = match form {
                        MessageForm::Words => {
                            if let Some(words) = forge_route::own_agents_words(domain, key.task, target) {
                                super::host_route::rendered(
                                    domain,
                                    reply_to,
                                    core::SettledAnswer::Host { error: true, body: words.into() },
                                );
                                return;
                            }
                            tasks::MessageKind::Words
                        }
                        MessageForm::Question => tasks::MessageKind::Question,
                        MessageForm::Answer { question } => {
                            if let Some(words) = forge_route::refused_answer(
                                domain,
                                key.task,
                                target,
                                question,
                                env.limits.tasks.message_bytes,
                            ) {
                                super::host_route::rendered(
                                    domain,
                                    reply_to,
                                    core::SettledAnswer::Host { error: true, body: words },
                                );
                                return;
                            }
                            tasks::MessageKind::Answer { question }
                        }
                    };
                    domain.work.push(Work::Core(core::Event::NamedAction {
                        to: reply_to,
                        key,
                        action: core::NamedAction::Message { target, kind, words },
                    }));
                }
                Tool::Introduce { left, right } => {
                    domain.work.push(Work::Core(core::Event::NamedAction {
                        to: reply_to,
                        key,
                        action: core::NamedAction::Introduce { left, right },
                    }));
                }
                Tool::Subscribe { kind } => domain.work.push(Work::Core(core::Event::NamedAction {
                    to: reply_to,
                    key,
                    action: core::NamedAction::Subscribe { kind },
                })),
                Tool::SubscribeNamedForge { repository, topic, own_change, paths } => {
                    forge_route::subscribe_named_call(
                        domain, env, decision, reply_to, key, repository, topic, own_change, paths,
                    );
                }
                Tool::SubscribeForge { topic, own_change, paths } => {
                    forge_route::subscribe_call(domain, env, decision, reply_to, key, topic, own_change, paths);
                }
                Tool::ReadForge { repository, read } => {
                    forge_route::read_call(domain, env, decision, reply_to, key, repository, read);
                }
                Tool::EffectForge { repository, resource, write } => {
                    forge_route::effect_call(domain, env, decision, reply_to, key, repository, resource, *write, None);
                }
                Tool::Unsubscribe { subscription } => {
                    let token = reply_to.into_token();
                    if let Some(topic) = domain.forge.subscription(key.task, subscription) {
                        assert!(
                            domain.forge_unsubscribing.insert(token, (key.task, topic)) == Ok(None),
                            "one connector unsubscribe"
                        );
                    }
                    domain.work.push(Work::Core(core::Event::NamedAction {
                        to: ReplyTo::new(token),
                        key,
                        action: core::NamedAction::Unsubscribe { subscription },
                    }));
                }
            }
        }
    }
}

/// The core's successful newest-revision read supplies the document and family check;
/// the connector supplies only its own value (jig's domain/engine/settings-application.md, 1).
pub(super) fn settings_value(
    domain: &Domain,
    answer: &core::SettingsAnswer,
) -> Option<temper_engine_domain_forge::settings::SizedValue> {
    let core::SettingsAnswer::Setting(document) = answer else { return None };
    let core::settings::Setting::Application { kind, scope, number } = document.setting else { return None };
    if document.revision != domain.engine.core().current.newest() {
        return None;
    }
    domain.forge.setting(kind, scope, number).cloned()
}

enum WorkTool {
    Change(Box<[crate::ChangeCall]>),
    Goal(GoalTool),
}

pub(super) struct GoalTool {
    pub(super) words: Box<[u8]>,
    pub(super) recipe: Option<Box<[u8]>>,
    pub(super) work: crate::RoleWork,
    pub(super) advisor: bool,
    pub(super) agree: bool,
}

fn work_tool(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: ReplyTo,
    key: crate::CallKey,
    tool: WorkTool,
) {
    let right = to.into_token();
    let to = ReplyTo::new(right);
    let expanded = match domain.tasks().delegation(key.task) {
        Some(context) => {
            let role = super::work::tool::role(domain, key.task);
            match tool {
                WorkTool::Change(changes) => {
                    let plan = if role {
                        forge_route::work_change::standing(domain, env, decision, key.task, &context, &changes)
                    } else {
                        forge_route::change_batch(domain, env, key.task, &context, &changes)
                    };
                    match plan {
                        Ok(plan) => {
                            super::host_route::change_ignored(domain, right, plan.ignored);
                            Ok(plan.batch)
                        }
                        Err(why) => Err(why),
                    }
                }
                WorkTool::Goal(goal) => {
                    let named = super::work::tool::member(&goal.work);
                    let starts_way = role
                        && (!goal.advisor || named.is_some())
                        && super::work::tool::starts_way(domain, context.project, &goal.work);
                    match goal_grant(domain, key.task, role, starts_way, &goal) {
                        Err(why) => Err(why),
                        Ok(grant) if starts_way => {
                            match super::goal::standing(domain, env, decision, key.task, &context, goal, grant.as_ref())
                            {
                                Ok(super::goal::Standing::Delegate(member)) => one_member(Ok(*member)),
                                Ok(super::goal::Standing::Propose { batch, reason }) => {
                                    propose_call(domain, to, key, ProposedAction::Batch(batch), reason, true);
                                    return;
                                }
                                Err(why) => Err(why),
                            }
                        }
                        Ok(_) if goal.agree => {
                            super::goal::request_words(domain, env, decision, to, key, goal.words, goal.recipe);
                            return;
                        }
                        Ok(_) => {
                            let goal = super::goal::Goal {
                                words: goal.words,
                                recipe: goal.recipe.as_deref(),
                                advisor: goal.advisor,
                                person_words: None,
                            };
                            one_member(super::goal::member(domain, env, key.task, &context, goal))
                        }
                    }
                }
            }
        }
        None => Err(forge_route::ChangeRefused::Refusal(tasks::Refusal::Unknown)),
    };
    let tool = match expanded {
        Ok(batch) => Tool::Delegate { batch },
        Err(forge_route::ChangeRefused::Refusal(why)) => Tool::Rejected(why),
        Err(forge_route::ChangeRefused::Words(body)) => {
            super::host_route::rendered(domain, to, core::SettledAnswer::Host { error: true, body });
            return;
        }
    };
    let expanded =
        super::checked_call(crate::Call { completion: key.completion, position: key.position, tool }, &env.limits);
    let Tool::Delegate { batch } = expanded.tool else {
        let Tool::Rejected(why) = expanded.tool else { unreachable!("expanded delegation shape") };
        domain.work.push(Work::Core(core::Event::NamedAnswer {
            to,
            key,
            part: core::CallPart::DelegationRefused(tasks::Problem::new(None, why)),
        }));
        return;
    };
    delegate_call(domain, env, to, key, batch);
}

fn one_member(
    member: Result<Delegate, forge_route::ChangeRefused>,
) -> Result<Box<[Delegate]>, forge_route::ChangeRefused> {
    match member {
        Ok(member) => Ok(Box::new([member])),
        Err(why) => Err(why),
    }
}

fn goal_grant(
    domain: &Domain,
    task: u64,
    role: bool,
    starts_way: bool,
    goal: &GoalTool,
) -> Result<Option<temper_protocol_ways::Grant>, forge_route::ChangeRefused> {
    use super::work::tool;
    let recipe = goal.recipe.as_deref();
    let grant = if starts_way {
        let grant = tool::grant(domain, task)?;
        tool::check_grant(grant.as_ref(), &goal.work, recipe.is_some(), None)?;
        if goal.advisor {
            return Err(tool::ask_person(&[b"an advisor is a leaf and starts no way"]));
        }
        grant
    } else {
        tool::outside(&goal.work)?;
        if role && recipe.is_some() {
            return Err(tool::ask_person(&[b"recipe: a standing role has no work with a way; use way"]));
        }
        super::goal::select(domain, task, recipe, goal.advisor)?;
        None
    };
    if let Some(words) = super::goal::refusal(domain, task, goal.advisor, goal.agree) {
        return Err(forge_route::ChangeRefused::Words(words.into()));
    }
    Ok(grant)
}

fn propose_settings(domain: &mut Domain, to: ReplyTo, key: crate::CallKey, tool: Tool) {
    super::settings_parts::call(domain, to, key, tool);
}

fn refuse_role_call(domain: &mut Domain, to: ReplyTo, body: Box<[u8]>) {
    super::host_route::rendered(domain, to, core::SettledAnswer::Host { error: true, body });
}

fn propose_call(
    domain: &mut Domain,
    to: ReplyTo,
    key: core::CallKey,
    action: ProposedAction,
    reason: Box<[u8]>,
    as_holder: bool,
) {
    let action = match action {
        ProposedAction::Effect { .. } => unreachable!("connector effect proposals retain their own payload"),
        ProposedAction::Batch(batch) => {
            if let Some(words) = role_control::batch(domain, key.task, &batch) {
                refuse_role_call(domain, to, words.into());
                return;
            }
            domain.work.push(Work::Core(jig_domain_core::Event::NamedAction {
                to,
                key,
                action: jig_domain_core::NamedAction::ProposeBatch { batch, reason, as_holder },
            }));
            return;
        }
        ProposedAction::Amend { task, revision, amendment } => {
            tasks::ProposalAction::Amend { task, revision, amendment }
        }
        ProposedAction::Widen { task, authority } => tasks::ProposalAction::Widen { task, authority },
        ProposedAction::Release { task, hold, revision } => {
            tasks::ProposalAction::ReleasePlaced { task, hold, revision }
        }
    };
    domain.work.push(Work::Core(jig_domain_core::Event::NamedAction {
        to,
        key,
        action: jig_domain_core::NamedAction::Propose { action, reason, as_holder },
    }));
}
