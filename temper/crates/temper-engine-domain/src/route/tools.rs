//! The decoded engine tools, translated into core or connector vocabulary
//! (domain/routing.md, 2; jig's `domain/engine/executors-tools.md`, 1).
use super::{
    Decision, Delegate, Domain, Env, Limits, MessageForm, ProposedAction, ReplyTo, Tool, Work, delegate_call,
    forge_route, relay_call,
};
use alloc::boxed::Box;
use jig_domain_contract::{ops, requests::Disposition};
use jig_domain_core as core;
use jig_domain_core_vocabulary::tasks;
use skein_lib::Token;
use temper_engine_domain_procedures::role_control;

/// Resolve a read's project repository before either read is admitted.
fn read_repository(
    domain: &mut Domain,
    right: Token,
    repository: Option<Box<[u8]>>,
) -> Option<temper_engine_domain_forge::Repository> {
    let project = domain.host_calls.render(&right)?.project?;
    match temper_engine_domain_procedures::change::named_repository(&domain.forge, project, repository.as_deref()) {
        Ok(adopted) => Some(adopted),
        Err(_) => {
            let repositories = temper_engine_domain_procedures::change::read_repositories(&domain.forge, project);
            super::host_route::read(
                domain,
                ReplyTo::new(right),
                super::CallAnswer::ReadRepositoryRefused { named: repository, repositories },
            );
            None
        }
    }
}

/// Resume the engine's unsettled decision without taking up the tool again.
pub(super) fn resume_call(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    right: Token,
    key: crate::CallKey,
    disposition: Disposition,
    decided: Option<Box<core::CallPart>>,
) -> bool {
    use core::effects::connector::OutboxOutcome;
    let part = match disposition {
        Disposition::Fresh => return false,
        Disposition::Decided => *decided.expect("decided call carries its typed part"),
        Disposition::Effect { connector, entry, deadline, outcome } => {
            core::CallPart::Effect { connector, entry, deadline, outcome }
        }
    };
    let answer = forge_route::effect_answer(domain, key, &part);
    super::host_route::kept(domain, right, &answer, Box::new([]));
    if let Disposition::Effect {
        deadline,
        outcome: None | Some(OutboxOutcome::Uncertain | OutboxOutcome::Held { .. }),
        ..
    } = disposition
        && env.wall < deadline
    {
        let start = forge_route::prepare_effect_start(
            domain,
            env,
            decision,
            None,
            core::EffectOrigin::Call { to: ReplyTo::new(right), key, deadline },
        );
        super::forge_up(domain, start);
        return true;
    }
    relay_call(domain, &env.limits, decision, ReplyTo::new(right), answer);
    true
}

pub(crate) struct CallFacts<'a> {
    pub caller: &'a jig_domain_contract::requests::Caller,
    pub named: &'a [jig_domain_contract::requests::NamedTask],
    pub answering: Option<&'a jig_domain_contract::requests::Answering>,
}

#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "the root translates each admitted tool with its call facts"
)]
pub(crate) fn relay_payload(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply_to: ReplyTo,
    key: crate::CallKey,
    body: crate::Call,
    caller: Option<&super::settings_parts::Caller>,
    facts: Option<CallFacts<'_>>,
) {
    let right = reply_to.into_token();
    if let Tool::ReadBranchFile { repository, mut branch, path, mut max_bytes } = body.tool {
        let Some(adopted) = read_repository(domain, right, repository) else { return };
        if branch.is_empty() {
            branch = adopted.settings.default_branch;
        }
        if max_bytes == 0 {
            max_bytes = env.limits.forge.client.answer_bytes;
        }
        let read = skein_forge::api::Read::Branch { branch: branch.clone() };
        domain.host_calls.render_mut(&right).expect("decoded branch-file flight").render =
            super::host_route::FlightRender::BranchFile { repository: adopted.provider, branch, path, max_bytes };
        Domain::read_forge_call(domain, &env.limits, ReplyTo::new(right), key, adopted.provider, read);
        return;
    }
    if let Tool::ReadNamedTests { repository, commit, tests } = body.tool {
        let Some(adopted) = read_repository(domain, right, repository) else { return };
        forge_route::named_tests::start(domain, &env.limits, right, key, adopted.provider, commit, tests);
        return;
    }
    let tool = if let Tool::ReadNamed { repository, mut read } = body.tool {
        let Some(adopted) = read_repository(domain, right, repository) else { return };
        if let skein_forge::api::Read::Branch { branch } | skein_forge::api::Read::Protection { branch } = &mut read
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
        domain.host_calls.render_mut(&right).expect("decoded named read").render =
            super::host_route::FlightRender::ForgeRead(Box::new(read.clone()));
        Tool::ReadForge { repository: adopted.provider, read }
    } else {
        body.tool
    };
    let reply_to = ReplyTo::new(right);
    match tool {
        Tool::See { line, from, page } => super::see::call(domain, env, decision, reply_to, line, from, page),
        Tool::ReadWays { read, from } => {
            let caller = facts.expect("ways reader's call context").caller;
            super::ways::read_call(domain, env, decision, reply_to, caller, read, from);
        }
        Tool::Document { action, body } => {
            super::document::call(domain, env, decision, reply_to, key, action, body);
        }
        Tool::Remember { action } => super::remember::call(domain, env, decision, reply_to, key, action),
        Tool::Red(call) => super::red_tool::call(domain, env, decision, reply_to, key, call),
        Tool::Finding(call) => {
            let facts = facts.expect("finding caller");
            super::finding_tool::call(domain, env, decision, reply_to, key, call, (facts.caller, facts.named));
        }
        Tool::Follow(call) => super::follow_tool::call(
            domain,
            env,
            decision,
            reply_to,
            key,
            call,
            facts.expect("follow caller").caller.context.project,
        ),
        Tool::Decided(call) => {
            let facts = facts.expect("decided caller");
            super::decided::call(domain, env, decision, reply_to, key, call, &facts.caller.context, facts.answering);
        }
        tool @ Tool::ProposeSettingsNote { .. } => {
            super::host_route::settings_note(
                domain,
                env,
                decision,
                reply_to,
                crate::Call { completion: body.completion, position: body.position, tool },
            );
        }
        tool @ Tool::ProposeSettings { .. } => super::settings_parts::call(
            domain,
            reply_to,
            key,
            tool,
            caller.expect("settings proposal carried by an admitted call"),
        ),
        Tool::ReadNamed { .. } | Tool::ReadBranchFile { .. } | Tool::ReadNamedTests { .. } => {
            unreachable!("named reads resolved before deciding")
        }
        Tool::Start { batch } => {
            work_tool(
                domain,
                env,
                decision,
                reply_to,
                key,
                facts.expect("start caller").caller,
                WorkTool::Start(batch),
            );
        }
        Tool::Change { changes } => {
            work_tool(
                domain,
                env,
                decision,
                reply_to,
                key,
                facts.expect("work tool call context").caller,
                WorkTool::Change(changes),
            );
        }
        Tool::Goal { words, recipe, work, advisor, agree } => {
            let goal = GoalTool { words, recipe, work, advisor, agree };
            work_tool(
                domain,
                env,
                decision,
                reply_to,
                key,
                facts.expect("work tool call context").caller,
                WorkTool::Goal(goal),
            );
        }
        Tool::Unavailable => named_answer(domain, reply_to, key, core::CallPart::Unavailable),
        Tool::RejectedNote(why) => named_answer(domain, reply_to, key, core::CallPart::NoteRefused(why)),
        Tool::Rejected(why) => {
            named_answer(domain, reply_to, key, core::CallPart::DelegationRefused(tasks::Problem::new(None, why)));
        }
        Tool::RejectedMessage(why) => {
            named_answer(domain, reply_to, key, core::CallPart::MessageRefused(tasks::Problem::new(None, why)));
        }
        Tool::RejectedControl(why) => {
            named_answer(domain, reply_to, key, core::CallPart::ControlRefused(tasks::Problem::new(None, why)));
        }
        Tool::RejectedProposal(why) => {
            named_answer(domain, reply_to, key, core::CallPart::ProposalRefused(tasks::Problem::new(None, why)));
        }
        Tool::Delegate { batch } => {
            let caller = &facts.expect("delegate caller").caller.context;
            if let Some(words) = super::roots::run(domain, caller, &batch, b"delegate") {
                refuse_host_call(domain, reply_to, words);
            } else {
                delegate_call(domain, env, reply_to, key, batch);
            }
        }
        Tool::Propose { action, reason, as_holder } => match action {
            ProposedAction::Effect { repository, resource, write } => {
                let deadline = effect_deadline(domain, right);
                forge_route::effect_call(
                    domain,
                    env,
                    decision,
                    reply_to,
                    key,
                    repository,
                    resource,
                    *write,
                    Some((reason, as_holder)),
                    deadline,
                );
            }
            ProposedAction::Batch(batch) => {
                let caller = &facts.expect("proposal caller").caller.context;
                if let Some(words) = super::roots::run(domain, caller, &batch, b"propose") {
                    refuse_host_call(domain, reply_to, words);
                } else {
                    propose_batch(domain, reply_to, key, batch, reason, as_holder);
                }
            }
            ProposedAction::Amend { .. } | ProposedAction::Widen { .. } | ProposedAction::Release { .. } => {
                unreachable!("task action proposals are decoded into operations")
            }
        },
        Tool::Amend { keep_parameters, target, revision, amendment } => {
            if let Some(words) = role_control::amendment(
                &facts.as_ref().expect("amend caller").caller.context,
                super::work::named(facts.expect("amend facts").named, target),
                &amendment,
            ) {
                refuse_host_call(domain, reply_to, words);
                return;
            }
            super::run_act(
                domain,
                reply_to,
                key,
                ops::Op::Amend {
                    task: target,
                    revision,
                    change: ops::Amending::Tasks { amendment: Box::new(amendment), keep_parameters },
                },
                None,
            );
        }
        Tool::DeferHolding { .. } => unreachable!("deferrals are decoded into operations"),
        Tool::Message { target, form, words } => {
            let kind = match form {
                MessageForm::Words => {
                    if let Some(words) =
                        temper_engine_domain_procedures::relay::own_agents_words(&domain.forge, key.task, target)
                    {
                        super::host_route::rendered(
                            domain,
                            reply_to,
                            core::SettledAnswer::Host { error: true, body: words.into() },
                        );
                        return;
                    }
                    tasks::MessageKind::Words
                }
                MessageForm::Question | MessageForm::Defer { .. } => {
                    unreachable!("questions and deferrals are decoded into operations")
                }
                MessageForm::Answer { question } => {
                    if let Some(words) = temper_engine_domain_procedures::relay::refused_answer(
                        &domain.forge,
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
            super::run_act(domain, reply_to, key, ops::Op::Message { task: target, kind, words }, None);
        }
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
            let deadline = effect_deadline(domain, right);
            forge_route::effect_call(
                domain, env, decision, reply_to, key, repository, resource, *write, None, deadline,
            );
        }
        Tool::ReadTask { .. }
        | Tool::ReadModels { .. }
        | Tool::Settings { .. }
        | Tool::Recall { .. }
        | Tool::Introduce { .. }
        | Tool::MarkRead { .. }
        | Tool::Note { .. }
        | Tool::NoteLines { .. }
        | Tool::Cancel { .. }
        | Tool::Release { .. }
        | Tool::Measure { .. }
        | Tool::Decide { .. }
        | Tool::DecideEscalation { .. }
        | Tool::Withdraw { .. }
        | Tool::Subscribe { .. }
        | Tool::Unsubscribe { .. } => unreachable!("the protocol translates jig's tool before staging"),
    }
}

fn named_answer(domain: &mut Domain, to: ReplyTo, key: crate::CallKey, part: core::CallPart) {
    domain.work.push(Work::Engine(core::Event::Hosting(core::engine::host::Hosting::Decided { to, key, part })));
}

enum WorkTool {
    Start(Box<[crate::StartCall]>),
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

fn effect_deadline(domain: &Domain, right: Token) -> skein_lib::Wall {
    domain.host_calls.render(&right).expect("taken up effect call").deadline.expect("the engine's call deadline")
}

fn work_tool(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: ReplyTo,
    key: crate::CallKey,
    caller: &jig_domain_contract::requests::Caller,
    tool: WorkTool,
) {
    let right = to.into_token();
    let to = ReplyTo::new(right);
    let role = super::work::tool::role(&caller.context);
    let (tool, wake_marks) = match tool {
        WorkTool::Start(batch) if role => {
            match temper_engine_domain_procedures::start_work::role_starts(&caller.context, &caller.delegation, batch) {
                Ok(starts) => (WorkTool::Change(starts.changes), Some(starts.wake_marks)),
                Err(why) => return finish_work(domain, env, to, key, Err(why)),
            }
        }
        tool @ (WorkTool::Start(_) | WorkTool::Change(_) | WorkTool::Goal(_)) => (tool, None),
    };
    let expanded = match tool {
        WorkTool::Start(batch) => running_start(domain, env, caller, &batch, right),
        WorkTool::Change(changes) => {
            let plan = if role {
                use forge_route::work_change::Standing;
                match forge_route::work_change::standing(domain, env, decision, caller, &changes, wake_marks.is_some())
                {
                    Ok(Standing::Delegate(plan)) => Ok(plan),
                    Ok(Standing::Propose { batch, reason }) => {
                        propose_batch(domain, to, key, batch, reason, true);
                        return;
                    }
                    Err(why) => Err(why),
                }
            } else {
                forge_route::change_batch(domain, env, caller, &changes)
            };
            match plan {
                Ok(mut plan) => {
                    if let Some(marks) = wake_marks {
                        for (member, mark) in plan.batch.iter_mut().zip(&marks) {
                            member.wake_mark = *mark;
                        }
                    }
                    super::host_route::change_ignored(domain, right, plan.ignored);
                    Ok(plan.batch)
                }
                Err(why) => Err(why),
            }
        }
        WorkTool::Goal(goal) => match goal_grant(domain, &caller.context, role, &goal) {
            Err(why) => Err(why),
            Ok(grant) if role => match super::goal::standing(domain, env, decision, caller, goal, grant.as_ref()) {
                Ok(super::goal::Standing::Delegate(member)) => one_member(Ok(*member)),
                Ok(super::goal::Standing::Propose { batch, reason }) => {
                    propose_batch(domain, to, key, batch, reason, true);
                    return;
                }
                Err(why) => Err(why),
            },
            Ok(_) if goal.agree => {
                super::goal::request_words(
                    domain,
                    env,
                    decision,
                    to,
                    key,
                    goal.words,
                    goal.recipe,
                    super::goal::Facts::of(caller),
                );
                return;
            }
            Ok(_) => {
                let goal = super::goal::Goal {
                    words: goal.words,
                    recipe: goal.recipe.as_deref(),
                    advisor: goal.advisor,
                    person_words: None,
                };
                one_member(super::goal::member(domain, env, &super::goal::Facts::of(caller), goal))
            }
        },
    };
    finish_work(domain, env, to, key, expanded);
}

fn finish_work(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    key: crate::CallKey,
    expanded: Result<Box<[Delegate]>, forge_route::ChangeRefused>,
) {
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
        named_answer(domain, to, key, core::CallPart::DelegationRefused(tasks::Problem::new(None, why)));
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
    task: &tasks::RunContext,
    role: bool,
    goal: &GoalTool,
) -> Result<Option<temper_protocol_ways::Grant>, forge_route::ChangeRefused> {
    use super::work::tool;
    let recipe = goal.recipe.as_deref();
    let grant = if role {
        let grant = tool::grant(task)?;
        tool::check_grant(grant.as_ref(), &goal.work, recipe.is_some(), None)?;
        if goal.advisor {
            return Err(tool::ask_person(&[b"an advisor is a leaf and starts no way"]));
        }
        grant
    } else {
        if !tool::in_work(domain, task) {
            return Err(tool::outside_work(domain, task.project, b"goal"));
        }
        tool::outside(&goal.work)?;
        if goal.advisor && recipe.is_some() {
            return Err(forge_route::ChangeRefused::Words(b"an advisor is a leaf: omit recipe".as_slice().into()));
        }
        None
    };
    if let Some(words) = super::goal::refusal(task, goal.advisor, goal.agree) {
        return Err(forge_route::ChangeRefused::Words(words.into()));
    }
    Ok(grant)
}

fn refuse_host_call(domain: &mut Domain, to: ReplyTo, body: Box<[u8]>) {
    super::host_route::rendered(domain, to, core::SettledAnswer::Host { error: true, body });
}

// A standing role may also propose a gathering already resolved from its way.
fn propose_batch(
    domain: &mut Domain,
    to: ReplyTo,
    key: core::CallKey,
    batch: Box<[Delegate]>,
    reason: Box<[u8]>,
    as_holder: bool,
) {
    super::run_act(
        domain,
        to,
        key,
        ops::Op::Propose { proposed: ops::Proposed::Batch(ops::Batch::Tasks(batch)), reason, as_holder },
        None,
    );
}

fn running_start(
    domain: &mut Domain,
    env: &Env<Limits>,
    caller: &jig_domain_contract::requests::Caller,
    starts: &[crate::StartCall],
    right: Token,
) -> Result<Box<[Delegate]>, forge_route::ChangeRefused> {
    use temper_engine_domain_procedures::{change, start_work};
    use temper_engine_domain_ways::work::offers::StartExecutor;
    let context = &caller.delegation;
    let task = &caller.context;
    let inputs = super::work::members::inputs(domain);
    let edges = start_work::edges(inputs.connector, task, context.authority.tools, starts)?;
    let count = u32::try_from(edges.len()).expect("bounded start batch");
    let spend = start_work::spend(inputs.settings, context, count, domain.deployment().budgets)?;
    let mut changes = skein_lib::List::with_capacity(count);
    let mut change_edges = skein_lib::List::with_capacity(count);
    for (start, edge) in starts.iter().zip(&edges) {
        changes.push(start.call.clone()).expect("one call per start");
        let needs_producer = match edge {
            start_work::Edge::Advisor => false,
            start_work::Edge::Recipe { executor, .. } => *executor == StartExecutor::Change,
        };
        change_edges.push(needs_producer).expect("one executor per start");
    }
    let rooms = start_work::rooms(context.tasks_left, change_edges.as_slice(), change::change_task_limit(env))?;
    let mut batch = skein_lib::List::with_capacity(count);
    let mut ignored = skein_lib::List::with_capacity(count.saturating_mul(2));
    for (index, ((start, edge), room)) in starts.iter().zip(&edges).zip(&rooms).enumerate() {
        let mut context = context.clone();
        if count > 1 && context.tasks_left != 0 {
            context.tasks_left = room.saturating_add(1);
        }
        let mut member = match edge {
            start_work::Edge::Advisor => {
                use forge_route::ChangeRefused;
                let mut facts = super::goal::Facts::of(caller);
                facts.delegation.tasks_left = context.tasks_left;
                let mut member = match super::goal::advisor(domain, env, &facts, start.call.words.clone()) {
                    Ok(member) => member,
                    Err(why) => return Err(ChangeRefused::Refusal(why)),
                };
                member.authority.budget.spend = spend;
                member
            }
            start_work::Edge::Recipe { recipes, recipe, executor } => {
                if *executor == StartExecutor::Change {
                    let mut call = start.call.clone();
                    call.recipe = Some(recipe.name.clone());
                    let member = start_work::change_member(inputs, env, task, &context, &call, spend, &mut ignored)?;
                    super::work::tool::task_member(member, spend)
                } else {
                    start_work::recipe_member(inputs, env.wall, task, &context, start, (recipes, recipe), spend)?
                }
            }
        };
        member.wake_mark = start.wake_mark;
        member.dependencies =
            change::change_dependencies(&start.call, changes.as_slice().get(..index).expect("earlier starts"))?;
        batch.push(member).expect("one delegate per start");
    }
    super::host_route::change_ignored(domain, right, ignored.into_boxed());
    Ok(batch.into_boxed())
}
