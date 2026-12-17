//! Route the engine's connector port and temper's application asks
//! (jig's `domain/root.md`, 5; `examples/ops/domain/src/route.rs`).
use super::{
    Decision, Delivery, Domain, Env, Limits, List, ReplyTo, Work, emit, forge, forge_release_ending, forge_route,
};
use alloc::boxed::Box;
use jig_domain_contract::ops::Why;
use jig_domain_contract::{
    Ask, Connector, Released, Up, effects, lifecycle, parts, procedures, projections, requests, resources, settings,
    topics,
};
use jig_domain_core as core;
use jig_domain_core_vocabulary::people;
use jig_domain_core_vocabulary::tasks;

/// Contract cases that need root state stay here; the rest reach the forge unchanged.
#[expect(clippy::too_many_lines, reason = "root-owned cases of the connector port, grouped by capability")]
pub(super) fn connector_ask(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    Connector(connector): Connector,
    ask: Ask,
) {
    match ask {
        Ask::Parts(parts::Ask::Plan(context)) if connector == domain.config.forge_connector => {
            if domain.forge.design_workspace_waiting(context.task) {
                super::forge_event(domain, env, decision, forge::Event::GoalReleased { task: context.task });
            }
            super::now::plan_brief(domain, env, context);
        }
        Ask::Parts(parts::Ask::Abandon { task }) if connector == domain.config.forge_connector => {
            super::now::abandon_brief(domain, task);
        }
        Ask::Parts(parts::Ask::Gather { task, section, budget, deadline })
            if connector == domain.config.forge_connector =>
        {
            crate::assemble::gather(domain, &env.limits, task, section, budget, deadline);
        }
        Ask::Parts(parts::Ask::Cut { task, section, size }) if connector == domain.config.forge_connector => {
            crate::assemble::cut(domain, task, section, size);
        }
        Ask::Parts(parts::Ask::Claim { request, task, part, optional, .. })
            if connector == domain.config.forge_connector =>
        {
            let taken = forge_route::claim_workspace(domain, env, decision, task, part, &optional);
            super::forge_up(domain, Up::Parts(parts::Up::Claim { request, part, taken }));
        }
        Ask::Parts(parts::Ask::Claimed { task, attempt, part, .. }) if connector == domain.config.forge_connector => {
            // Claim has already applied the same selection to the checkout.
            forge_route::workspace_claimed(domain, env, decision, task, attempt, part);
        }
        Ask::Parts(parts::Ask::Drop { task, part }) if connector == domain.config.forge_connector => {
            if domain.run_workspaces.remove(&(task, part)).is_none() {
                crate::assemble::drop_section(domain, task, part);
            }
        }
        Ask::Parts(parts::Ask::Lines(ask)) => {
            super::parts::ask(domain, env, decision, connector, ask);
        }
        Ask::Parts(parts::Ask::Document { watcher, scope, subject, party, rosters, signers, window: _ }) => {
            super::panels::document(
                domain, env, decision, connector, watcher, scope, subject, party, &rosters, &signers,
            );
        }
        Ask::Parts(parts::Ask::Read { reply, scope, read, party, .. }) => {
            let right = reply.into_token();
            let reply = ReplyTo::new(right);
            if super::see::person_reading(domain, right) {
                let document = if connector == domain.config.forge_connector {
                    domain.forge.document(read.raw(), scope, party, env.wall, &env.limits.forge)
                } else {
                    None
                };
                let document = match document {
                    Some(document) => Some(Box::new(document)),
                    None => None,
                };
                super::see::person_answered(domain, reply, temper_engine_domain_see::person::Part::Forge(document));
                return;
            }
            emit(
                decision,
                &env.limits,
                Delivery::Read { reply, answer: core::reads::Answer::None(core::reads::Why::Unknown) },
            );
        }
        Ask::Procedures(
            procedures::Ask::Seeded { .. }
            | procedures::Ask::PersonSeeded { .. }
            | procedures::Ask::PersonQuestionMade { .. },
        ) => {
            unreachable!("seed replies return inline to their requesting route")
        }
        Ask::Procedures(procedures::Ask::StepMade {
            task, step, first, tasks, questions, context, no_account, ..
        }) => {
            if connector == domain.config.forge_connector {
                domain.forge.answer_procedure_step(task, step);
                if let Some(context) = context {
                    domain.forge.keep_procedure_context(context);
                    forge_route::procedure_changed(domain, env, decision, task);
                }
                forge_route::status_route::step_made(domain, task, first, &no_account);
                if let Some(child) = first {
                    super::publication::made(domain, env, decision, task, child);
                    super::flake_trials::made(domain, env, decision, task, child);
                    super::warm_jobs::made(domain, task, step, child);
                }
            }
            step_made(domain, env, decision, (task, step), first, &tasks, &questions);
        }
        Ask::Procedures(procedures::Ask::StepRefused { task, step, why, context }) => {
            let pending = match &context {
                Some(context) => context.procedure_pending,
                None => false,
            };
            if connector == domain.config.forge_connector {
                // A refusal can leave the step offered for an in-decision fallback.
                if !pending {
                    domain.forge.answer_procedure_step(task, step);
                }
                if let Some(context) = context {
                    domain.forge.keep_procedure_context(context);
                    forge_route::procedure_changed(domain, env, decision, task);
                }
            }
            let offer = domain.forge.offered_step(task);
            if connector == domain.config.forge_connector && offer == Some((connector, forge::PUBLISH_WAYS_CODE, step))
            {
                super::publication::refused(domain, env, decision, task);
            }
            if connector == domain.config.forge_connector && offer == Some((connector, forge::FLAKE_TRIALS_CODE, step))
            {
                super::flake_trials::unrunnable(domain, env, decision, task, b"its trial job admission was refused");
                if pending {
                    domain.work.push(super::procedure_step(
                        connector,
                        task,
                        step,
                        forge::FLAKE_TRIALS_CODE,
                        core::ProcedureStep::new(core::StepEnd::Wait),
                    ));
                    return;
                }
            }
            if connector == domain.config.forge_connector
                && super::warm_jobs::step_refused(domain, env, task, step, &why, pending)
            {
                return;
            }
            step_refused(domain, env, connector, (task, step), offer, why);
            if connector == domain.config.forge_connector {
                domain.forge.answer_procedure_step(task, step);
            }
        }
        Ask::Procedures(procedures::Ask::Start { context, step, .. }) => {
            if connector == domain.config.forge_connector
                && let tasks::Executor::Procedure { code, .. } = context.executor
            {
                domain.forge.offer_procedure_step(connector, code, step, context.clone());
                forge_route::procedure_changed(domain, env, decision, context.task);
            }
            start(domain, env, decision, connector, step, &context);
        }
        Ask::Procedures(procedures::Ask::Made { context }) => {
            if connector == domain.config.forge_connector {
                let task = context.task;
                super::ways::written_changed(domain, &context);
                if let Some(handed) = domain.handed_made.remove(&task) {
                    super::land_offer::made(domain, env, handed, &context);
                }
                forge_route::follow_route::spec_changed(domain, &context);
                domain.forge.keep_procedure_context(context);
                forge_route::procedure_changed(domain, env, decision, task);
                forge_route::goal_member_made(domain, env, task);
            }
        }
        Ask::Procedures(procedures::Ask::Messaged { context, word }) => {
            if connector == domain.config.forge_connector {
                let task = context.task;
                forge_route::follow_route::spec_changed(domain, &context);
                domain.forge.keep_procedure_context(context);
                forge_route::procedure_changed(domain, env, decision, task);
                if let tasks::MessageKind::Met { removed, .. } = word.kind {
                    if removed {
                        forge_route::dependency_releases_change(domain, env, decision, task);
                    } else {
                        super::dependency_met(domain, env, decision, task);
                    }
                }
            }
        }
        Ask::Procedures(procedures::Ask::Held { context }) => {
            if connector == domain.config.forge_connector {
                let (task, requester) = (context.task, context.requester);
                if domain.forge.follow_task(task).is_some()
                    && let tasks::Phase::Held { why, .. } = context.phase
                {
                    forge_route::follow_route::held_wait(&mut domain.forge, task, why);
                }
                forge_route::follow_route::spec_changed(domain, &context);
                domain.forge.keep_procedure_context(context);
                forge_route::procedure_changed(domain, env, decision, task);
                forge_route::follow_route::member_changed(domain, requester);
            }
        }
        Ask::Procedures(procedures::Ask::Closing { context } | procedures::Ask::Ended { context }) => {
            if connector == domain.config.forge_connector {
                procedure_phase(domain, env, decision, context);
            }
        }
        Ask::Procedures(procedures::Ask::Restored { context }) => {
            if connector == domain.config.forge_connector {
                super::flake_trials::restored(domain, &context);
                super::warm_jobs::restored(domain, env, &context);
                procedure_phase(domain, env, decision, context);
            }
        }
        Ask::Procedures(procedures::Ask::WaitsChanged { task, waits }) => {
            if connector == domain.config.forge_connector {
                domain.forge.keep_procedure_waits(task, &waits);
            }
        }
        Ask::Procedures(procedures::Ask::DelegateMoved { context, .. }) => {
            if connector == domain.config.forge_connector {
                domain.forge.keep_procedure_context(context);
            }
        }
        Ask::Procedures(procedures::Ask::Released { context }) => {
            if connector == domain.config.forge_connector {
                let (task, requester) = (context.task, context.requester);
                domain.forge.release_follow_wait(task);
                domain.forge.keep_procedure_context(context);
                forge_route::procedure_changed(domain, env, decision, task);
                let _released = forge_route::delegate_record::release(domain, env, decision, task);
                forge_route::follow_route::member_changed(domain, requester);
            }
        }
        Ask::Requests(requests::Ask::Continued { request, facts, named_tasks }) => {
            if connector == domain.config.forge_connector {
                super::land_offer::milestone::continued(domain, env, decision, request, facts.as_ref(), &named_tasks);
            }
        }
        ask @ Ask::Requests(requests::Ask::PartAnswered { .. }) => {
            if connector == domain.config.forge_connector {
                if let Ask::Requests(requests::Ask::PartAnswered { request, outcome, closed }) = &ask {
                    super::land_offer::creation(domain, env, *request, outcome);
                    if super::land_offer::milestone::answered(domain, env, decision, *request, outcome, *closed) {
                        return;
                    }
                }
                forward(domain, ask);
            }
        }
        Ask::Lifecycle(lifecycle::Ask::Adopt { request, project, adoption, application, permission_roles }) => {
            if connector == domain.config.forge_connector
                && application.is_none()
                && let Some((adoption, repository)) = super::making::asked(domain, project, &adoption)
            {
                if domain.adoption_restore.len() < env.limits.forge.adoptions {
                    let previous = domain.forge.repository(repository).cloned();
                    assert!(
                        domain
                            .adoption_restore
                            .insert(request, crate::domain::AdoptionRestore { request, previous, permission_roles })
                            == Ok(None),
                        "one act adoption flight"
                    );
                    domain.work.push(Work::Forge(forge::Event::MakingAsked { request, adoption, repository }));
                } else {
                    super::forge_up(
                        domain,
                        Up::Lifecycle(lifecycle::Up::Decided {
                            request,
                            outcome: people::Outcome::Again(people::Again::Busy),
                        }),
                    );
                }
                return;
            }
            let located = if connector == domain.config.forge_connector
                && let Some(application) = application
                && let Some(repository) = domain.forge.applying(application)
            {
                Some((application, repository))
            } else {
                None
            };
            match located {
                Some((application, repository)) if domain.adoption_restore.len() < env.limits.forge.adoptions => {
                    let previous = domain.forge.repository(repository).cloned();
                    assert!(
                        domain.adoption_restore.insert(
                            application,
                            crate::domain::AdoptionRestore { request, previous, permission_roles }
                        ) == Ok(None),
                        "one keyed adoption flight"
                    );
                    domain.work.push(Work::Forge(forge::Event::Adopt { request: application }));
                }
                Some(_) => super::forge_up(
                    domain,
                    Up::Lifecycle(lifecycle::Up::Decided {
                        request,
                        outcome: people::Outcome::Again(people::Again::Busy),
                    }),
                ),
                None => super::forge_up(
                    domain,
                    Up::Lifecycle(lifecycle::Up::Decided {
                        request,
                        outcome: people::Outcome::refused(people::Refusal::NotOffered),
                    }),
                ),
            }
        }
        Ask::Effects(effects::Ask::Close { task, root, ending }) => {
            if connector == domain.config.forge_connector {
                forge_route::goal_report::forget(domain, task);
                let mut out = skein_lib::Queue::uncapped();
                domain.forge.close_copy_holdings(task, &mut out);
                forge_route::outputs(domain, env, decision, &mut out);
                forward(domain, Ask::Effects(effects::Ask::Close { task, root, ending }));
            }
        }
        Ask::Effects(effects::Ask::Release { task, root, ending, entry, saved }) => {
            if connector == domain.config.forge_connector {
                super::findings::goal_ended(domain, env, decision, task, forge_release_ending(ending.clone()));
                let branches = forge_route::saved_branches(domain, env, task, root, &saved);
                if !branches.is_empty() {
                    domain.work.push(Work::Forge(forge::Event::SavedWork { task, branches }));
                }
                let account = match &ending {
                    tasks::Ending::Done(tasks::TaskResult::NoChange { .. }) => forge::Ending::NoChange,
                    tasks::Ending::Done(_) => forge::Ending::Landed,
                    tasks::Ending::Failed { reason } => {
                        forge::Ending::Failed { line: temper_engine_domain_forge_closer::first_line(reason).into() }
                    }
                    tasks::Ending::Cancelled { .. } => forge::Ending::Cancelled,
                };
                domain.work.push(Work::Forge(forge::Event::ChangeEnding { task, ending: account }));
                if let Some(mut row) = domain.forge.closer(task).cloned() {
                    row.done = true;
                    domain.work.push(Work::Forge(forge::Event::Closer { row }));
                }
                let reason = release_reason(&ending);
                domain.work.push(Work::Forge(forge::Event::Release {
                    task,
                    root,
                    ending: forge_release_ending(ending),
                    reason,
                    entry,
                }));
            }
        }
        Ask::Resources(resources::Ask::Left { .. }) => unreachable!("answer parts join their terminal writes"),
        Ask::Resources(resources::Ask::Forget { part }) => {
            if connector == domain.config.forge_connector {
                crate::link::forget(domain, part);
            }
        }
        ask @ Ask::Resources(resources::Ask::Lost { task, attempt, .. }) => {
            if connector == domain.config.forge_connector {
                forge_route::push_admission::forget(domain, task, attempt);
                let pushed = domain.forge_left.remove(&(task, attempt));
                domain.work.push(Work::Forge(forge::Event::Finished { task, attempt, lost: pushed.is_none() }));
                match pushed {
                    Some(pushed) if !pushed.is_empty() => {
                        forge_route::left(domain, env, task, attempt, pushed);
                    }
                    Some(_) | None => {
                        forward(domain, ask);
                    }
                }
            }
        }
        Ask::Resources(resources::Ask::Holdings {
            request,
            project,
            root,
            number,
            executor,
            spec,
            work_numbers,
            tracked,
            symbols,
            parent_lineage,
        }) => {
            let (holdings, refused) = if connector == domain.config.forge_connector {
                match forge_route::task_holdings_in(
                    domain,
                    env,
                    project,
                    root,
                    number,
                    executor,
                    &spec,
                    &parent_lineage,
                    tracked,
                    &symbols,
                    &work_numbers,
                ) {
                    Ok(holdings) => (Some(holdings), None),
                    Err(refused) => (None, refused),
                }
            } else {
                (None, None)
            };
            domain.work.push(Work::Connector(
                Connector(connector),
                Up::Resources(resources::Up::Holdings { refused, request, holdings }),
            ));
        }
        Ask::Resources(resources::Ask::DelegateHoldings { request, from, members }) => {
            let (holdings, refused) = batch_holdings(domain, env, connector, from, &members);
            domain.work.push(Work::Connector(
                Connector(connector),
                Up::Resources(resources::Up::DelegateHoldings { refused, request, holdings }),
            ));
        }
        Ask::Resources(resources::Ask::ProcedureHoldings { request, task, members, .. }) => {
            let (holdings, refused) = batch_holdings(domain, env, connector, task, &members);
            domain.work.push(Work::Connector(
                Connector(connector),
                Up::Resources(resources::Up::ProcedureHoldings { request, holdings, refused }),
            ));
        }
        Ask::Resources(resources::Ask::RepairRefused { repair, number, why }) => {
            if connector == domain.config.forge_connector {
                domain.landing.refused(number, why);
                super::flake_trials::refused(domain, number);
                super::warm_jobs::repair_refused(domain, env, number, why);
            }
            if connector == domain.config.forge_connector
                && let Some(task) = repair
                && let Some((party, project)) = domain.forge.status_owner(task)
            {
                domain.work.push(Work::Forge(forge::Event::StatusRefused { project, party }));
            }
            if connector == domain.config.forge_connector
                && let Some(repair) = repair
                && let Some(owner) = domain.forge.queue_repair_owner(repair)
            {
                forge_route::hold_reason(domain, owner, b"landing branch repair admission was refused");
            }
        }
        Ask::Resources(resources::Ask::DelegateRefused { task }) => {
            if connector == domain.config.forge_connector
                && let Some(task) = task
                && let Some(row) = domain.forge.change(task)
                && let Some((child, _)) = row.delegate
            {
                domain.work.push(Work::Forge(forge::Event::DelegateRefused { task, child }));
                forge_route::hold_reason(
                    domain,
                    task,
                    b"its delegate admission was refused before work could be accepted",
                );
            }
        }
        Ask::Projections(projections::Ask::Project { feed, context }) => {
            if connector == domain.config.forge_connector {
                domain.work.push(Work::ProjectGoal { feed, context });
            } else if feed.closing {
                domain.work.push(Work::Connector(
                    Connector(connector),
                    Up::Projections(projections::Up::Settled { goal: feed.goal.number }),
                ));
            }
        }
        Ask::Topics(
            topics::Ask::TopicNumbered { .. } | topics::Ask::CallNumbered { .. } | topics::Ask::CallReserved { .. },
        ) => unreachable!("subscription exchanges answer in place"),
        Ask::Topics(topics::Ask::Subscribed { request, .. }) => {
            if connector == domain.config.forge_connector
                && let Some(pending) = domain.forge_subscribing.remove(&request)
            {
                let names = forge_route::watch_names(domain, &env.limits, &pending)
                    .expect("connector names preflighted at subscription");
                let owner = pending.task;
                domain.work.push(Work::Forge(forge::Event::Subscribe { subscription: pending }));
                domain.work.push(Work::Forge(forge::Event::Names { task: owner, resources: names }));
            }
        }
        Ask::Topics(topics::Ask::Unsubscribed { key, subscription, .. }) => {
            if connector == domain.config.forge_connector
                && let Some(topic) = domain.forge.subscription(key.task, subscription)
            {
                domain.work.push(Work::Forge(forge::Event::Unsubscribe { task: key.task, topic }));
            }
        }
        Ask::Topics(topics::Ask::Refused { request }) => {
            if connector == domain.config.forge_connector {
                drop(domain.forge_subscribing.remove(&request));
            }
        }
        Ask::Requests(requests::Ask::Kept { .. } | requests::Ask::Reserved { .. })
        | Ask::Lifecycle(lifecycle::Ask::Adopted { .. }) => {
            unreachable!("the connector takes these notifications in the step that asked for them")
        }
        Ask::Requests(ask @ requests::Ask::Call { .. }) => {
            assert_eq!(connector, domain.config.forge_connector, "staged calls name temper's forge connector");
            super::host_route::take_up(domain, env, decision, ask, None);
        }
        Ask::Requests(requests::Ask::Asked { owner, channel, run, attempt, number, caller, workspace, .. }) => {
            assert_eq!(connector, domain.config.forge_connector, "staged asks name temper's forge connector");
            super::worker_asks::take_up(
                domain,
                env,
                decision,
                owner,
                crate::wire::Asking { channel, run, attempt, number },
                &caller.context,
                workspace.as_deref(),
            );
        }
        Ask::Requests(requests::Ask::Drop { owner }) if domain.host_calls.take_ask(&owner).is_some() => {}
        Ask::Requests(requests::Ask::Drop { owner }) if domain.host_calls.take_staged(&owner).is_some() => {}
        Ask::Requests(requests::Ask::Drop { owner }) => {
            super::applications::drop(domain, owner);
        }
        Ask::Requests(requests::Ask::Decide {
            request,
            token,
            owner,
            retention,
            role,
            person,
            facts,
            named_tasks,
            ..
        }) => {
            super::applications::admitted(
                domain,
                request,
                token,
                owner,
                retention,
                role,
                person,
                facts,
                &named_tasks,
                env,
                decision,
            );
        }
        Ask::Lifecycle(lifecycle::Ask::ReleaseProject { project }) if connector != domain.config.forge_connector => {
            domain.work.push(Work::Connector(Connector(connector), Up::Lifecycle(lifecycle::Up::Released { project })));
        }
        Ask::Resources(resources::Ask::Unname { task }) if connector == domain.config.forge_connector => {
            forge_route::drop_erased(domain, env, decision, task);
            forward(domain, ask);
        }
        Ask::Effects(
            ask @ (effects::Ask::EntryNumbered { .. }
            | effects::Ask::EntryCandidateCeiling { .. }
            | effects::Ask::Owner { .. }
            | effects::Ask::Describe { .. }
            | effects::Ask::DescribeProposal { .. }
            | effects::Ask::Keep { .. }
            | effects::Ask::KeepProposal { .. }
            | effects::Ask::Drop { .. }
            | effects::Ask::Judge { .. }),
        ) => {
            forge_route::effect_ask(domain, env, decision, connector, ask);
        }
        Ask::Parts(ask @ parts::Ask::Public { .. }) => super::public::ask(domain, env, connector, ask),
        Ask::Settings(settings::Ask::Judge { owner, revision, proposal, items, facts }) => {
            if connector == domain.config.forge_connector {
                let mut local = true;
                for item in &items {
                    local &= item.edit == settings::Edit::Remove && item.kind != 12 && item.kind != 13;
                }
                let asked = settings::Ask::Judge { owner, revision, proposal, items, facts };
                if local {
                    forward(domain, Ask::Settings(asked));
                } else {
                    super::kinds::ask(domain, env, decision, asked);
                }
            }
        }
        Ask::Settings(
            ask @ (settings::Ask::Keep { .. }
            | settings::Ask::KeepProposal { .. }
            | settings::Ask::Restore { .. }
            | settings::Ask::Revision { .. }),
        ) => {
            if connector == domain.config.forge_connector {
                if let settings::Ask::Revision { facts } = &ask {
                    super::page_reads::keep_public_setting(domain, facts);
                    domain.work_settings.revision(facts);
                    super::refresh_signers(domain);
                    super::findings::keep_areas(domain, facts);
                    domain.forge.revise_charter_floors(&facts.current);
                    super::playground::revision(domain, facts);
                }
                super::kinds::ask(domain, env, decision, ask);
            }
        }
        Ask::Lifecycle(lifecycle::Ask::Restore { .. }) => {
            assert_eq!(connector, domain.config.forge_connector, "the configured restore connector");
            crate::store_route::load_forge(domain, env, decision, None);
        }
        Ask::Parts(
            parts::Ask::Plan(_)
            | parts::Ask::Abandon { .. }
            | parts::Ask::Gather { .. }
            | parts::Ask::Cut { .. }
            | parts::Ask::Drop { .. }
            | parts::Ask::Claim { .. }
            | parts::Ask::Claimed { .. },
        )
        | Ask::Effects(effects::Ask::ProjectRoster { .. })
        | Ask::Resources(resources::Ask::TaskContexts { .. } | resources::Ask::TaskHoldRefused { .. }) => {}
        Ask::Resources(resources::Ask::TaskHold { task, project, revision, held }) => {
            if connector == domain.config.forge_connector {
                domain.forge.task_hold_changed(task, project, revision, held);
                forge_route::limit_holds::reconcile(domain, env, decision);
            }
        }
        Ask::Lifecycle(lifecycle::Ask::CatchUp) => {
            if connector == domain.config.forge_connector {
                forward(domain, Ask::Lifecycle(lifecycle::Ask::CatchUp));
            }
        }
        Ask::Resources(resources::Ask::Hold { task, resource, entry, context }) => {
            if connector == domain.config.forge_connector {
                let routed = forge_route::hold_goal_at_base(domain, env, &context, entry, &resource);
                domain.forge.resource_taken(resource.clone(), context);
                if !routed {
                    domain.work.push(Work::Forge(forge::Event::ResourceHold { entry, task, resource }));
                }
            }
        }
        Ask::Resources(resources::Ask::HoldTaken { resource, context, .. }) => {
            if connector == domain.config.forge_connector {
                if domain.start_phase().is_some() {
                    forge_route::work_change::restore_holder_base(domain, env, &resource, &context);
                }
                super::copy_marks::holder_moved(domain, &context);
                domain.forge.resource_taken(resource, context);
            }
        }
        Ask::Resources(resources::Ask::HoldClaimed { resource, context, .. }) => {
            if connector == domain.config.forge_connector {
                domain.forge.resource_claimed(resource, context);
            }
        }
        Ask::Resources(resources::Ask::HolderMoved { context, .. }) => {
            if connector == domain.config.forge_connector {
                super::copy_marks::holder_moved(domain, &context);
                domain.forge.holder_recipes_moved(context);
            }
        }
        Ask::Resources(resources::Ask::HolderWorkMoved { holder, via, .. }) => {
            if connector == domain.config.forge_connector {
                super::copy_marks::holder_work_moved(domain, holder, via);
            }
        }
        Ask::Resources(resources::Ask::HoldReleased { task, resource }) => {
            if connector == domain.config.forge_connector {
                super::copy_marks::holder_released(domain, task);
                domain.forge.resource_released(&resource, task);
            }
        }
        Ask::Effects(effects::Ask::CharterHolder { project, charter, label, task }) => {
            if connector == domain.config.forge_connector {
                domain.forge.charter_holder_notice(project, charter, label, task);
                if label == 3 {
                    super::ways::mark(domain, project);
                }
            }
        }
        Ask::Resources(resources::Ask::WriterTaken { task, resource, writer }) => {
            if connector == domain.config.forge_connector {
                domain.forge.writer_taken(resource, writer, task);
            }
        }
        Ask::Resources(resources::Ask::WriterFreed { resource, writer, .. }) => {
            if connector == domain.config.forge_connector {
                domain.forge.writer_freed(&resource, writer);
            }
        }
        Ask::Lifecycle(lifecycle::Ask::ReleaseProject { project }) => {
            super::ways::project_released(domain, project);
            forward(domain, Ask::Lifecycle(lifecycle::Ask::ReleaseProject { project }));
        }
        Ask::Topics(topics::Ask::Holding { holder, subject, generation, news }) => {
            if connector == domain.config.forge_connector {
                super::holding_notices::notice(domain, env, decision, (holder, subject, generation), news);
            }
        }
        ask @ (Ask::Parts(parts::Ask::DropDocument { .. })
        | Ask::Resources(resources::Ask::Unname { .. })
        | Ask::Effects(effects::Ask::Resolve { .. } | effects::Ask::DropProposal { .. })
        | Ask::Topics(topics::Ask::Ended { .. })
        | Ask::Procedures(procedures::Ask::WaitsRefused { .. })
        | Ask::Projections(projections::Ask::Forget { .. })
        | Ask::Settings(
            settings::Ask::ForgetReplaced { .. }
            | settings::Ask::DropProposal { .. }
            | settings::Ask::SaveDefaults { .. },
        )) => {
            if connector == domain.config.forge_connector {
                forward(domain, ask);
            }
        }
    }
}

fn procedure_phase(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, context: Box<tasks::RunContext>) {
    let (task, requester) = (context.task, context.requester);
    let closing = match &context.phase {
        tasks::Phase::Ended(_) => {
            super::ways::written_changed(domain, &context);
            None
        }
        tasks::Phase::Closing(_) => Some(requester),
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } => None,
    };
    forge_route::follow_route::spec_changed(domain, &context);
    domain.forge.keep_procedure_context(context);
    forge_route::procedure_changed(domain, env, decision, task);
    if let Some(requester) = closing {
        forge_route::follow_route::member_closing(domain, requester);
    }
}

fn step_refused(
    domain: &mut Domain,
    env: &Env<Limits>,
    connector: u16,
    (task, step): (u64, u64),
    offer: Option<(u16, u32, u64)>,
    refusal: jig_domain_contract::ops::Refused,
) {
    let jig_domain_contract::ops::Refused { why, .. } = refusal;
    if connector == domain.config.forge_connector && forge_route::closer_refused(domain, task, step, &why) {
        return;
    }
    if connector == domain.config.forge_connector && forge_route::status_refused(domain, (task, step), offer, &why) {
        return;
    }
    if connector == domain.config.forge_connector && forge_route::follow_route::refused(domain, task, step, &why) {
        if let Why::Problem(problem) = &why
            && domain.facts.try_push(crate::Fact::StepRefused { task, step, problem: problem.clone() }).is_err()
        {
            domain.facts_lost = domain.facts_lost.saturating_add(1);
        }
        return;
    }
    let pending = domain.forge_delegating.remove(&(task, step));
    let delegation = if let Some(pending) = &pending
        && let Some(delegate) = &pending.delegate
    {
        Some(delegate.kind.clone())
    } else {
        None
    };
    if let Some(pending) = pending
        && forge_route::relay_refused(domain, env, task, step, pending, &why)
    {
        return;
    }
    // The outcome retired this offer; use the fence captured before taking it.
    let code = match offer {
        Some((owner, code, current)) if owner == connector && current == step => Some(code),
        Some(_) | None => None,
    };
    let held = connector == domain.config.forge_connector
        && code == Some(2)
        && forge_route::hold_changed_charter(domain, task, delegation.clone(), &why);
    if let Why::Denied { findings, .. } = &why {
        if connector == domain.config.forge_connector
            && let Some(kind) = &delegation
        {
            domain.work.push(Work::Forge(forge::Event::DelegateAdmissionRefused { task, kind: kind.clone() }));
        }
        if !held
            && connector == domain.config.forge_connector
            && let Some(code @ (2 | 3)) = code
        {
            forge_route::refused_step(domain, env, (task, step, code), findings);
        }
    }
    if let Why::Problem(problem) = why {
        if connector == domain.config.forge_connector
            && tasks::freeing_count(&problem).is_some()
            && let Some(kind) = delegation
        {
            domain.work.push(Work::Forge(forge::Event::DelegateAdmissionRefused { task, kind }));
        }
        // Jig's domain/connectors-procedures.md, 1.2: step again on refusal. A kept change waits
        // without a deadline; its dependency's Met wakes it (jig's domain/tasks/lifecycle-endings.md, 1).
        if !held
            && connector == domain.config.forge_connector
            && forge_route::waiting_effect_problem(domain, task).as_ref() == Some(&problem)
            && let Some(code @ 2) = code
        {
            let decision =
                forge_route::append_change_replies(domain, env, task, core::ProcedureStep::new(core::StepEnd::Wait));
            domain.work.push(Work::Connector(
                Connector(connector),
                Up::Procedures(procedures::Up::Step { task, step, code, decision }),
            ));
        }
        if domain.facts.try_push(crate::Fact::StepRefused { task, step, problem }).is_err() {
            domain.facts_lost = domain.facts_lost.saturating_add(1);
        }
    }
}

fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    connector: u16,
    step: u64,
    context: &tasks::RunContext,
) {
    if domain.engine_settling {
        return;
    }
    let task = context.task;
    let code = match context.executor {
        tasks::Executor::Job { .. } => return,
        tasks::Executor::Procedure { code, .. } => code,
        tasks::Executor::Agent { .. } | tasks::Executor::Person(_) => {
            unreachable!("procedure route owns a procedure context")
        }
    };
    if connector == domain.config.forge_connector && code == forge_route::CHANGE_CODE {
        if super::land_offer::awaiting_landing(domain, context) {
            domain.work.push(super::procedure_step(
                connector,
                task,
                step,
                code,
                core::ProcedureStep::new(core::StepEnd::Wait),
            ));
            return;
        }
        if forge_route::delegate_record::start(domain, env, decision, context) {
            return;
        }
        if !forge_route::start_change(domain, env, context) {
            forge_route::start_refused(domain, task);
        }
    } else if connector == domain.config.forge_connector && code == forge_route::LANDING_CODE {
        forge_route::start_landing_step(domain, env, context);
    } else if connector == domain.config.forge_connector && code == forge_route::GOAL_CLOSER_CODE {
        if context.due_reason == jig_domain_contract::ops::DueReason::Released {
            domain.forge.release_closer_wait(task, env.wall);
        }
        forge_route::start_closer_step(domain, env, decision, context);
    } else if connector == domain.config.forge_connector && code == forge_route::STATUS_CODE {
        forge_route::start_status_step(domain, env, context);
    } else if connector == domain.config.forge_connector && code == forge_route::FOLLOW_CODE {
        forge_route::follow_route::step(domain, env, decision, context);
    } else if connector == domain.config.forge_connector && code == forge_route::AFTER_LANDING_CODE {
        forge_route::start_tier_step(domain, env, context);
    } else if connector == domain.config.forge_connector && code == forge::FLAKE_TRIALS_CODE {
        super::flake_trials::start(domain, env, decision, context, step);
    } else if connector == domain.config.forge_connector && code == forge::WARM_CODE {
        super::warm_jobs::start(domain, env, context, step);
    } else if connector == domain.config.forge_connector && code == forge::PUBLISH_WAYS_CODE {
        super::publication::start(domain, env, decision, context, step);
    } else {
        emit(decision, &env.limits, Delivery::Procedure { task, step, connector, code });
    }
}

fn call_is_work_member(domain: &Domain, parent: u64) -> bool {
    domain.host_calls.work_member(parent)
}

type BatchHoldings = Box<[Box<[resources::Holding]>]>;

fn batch_holdings(
    domain: &mut Domain,
    env: &Env<Limits>,
    connector: u16,
    parent: u64,
    members: &[resources::HoldingsNeed],
) -> (Option<BatchHoldings>, Option<resources::HoldingsRefusal>) {
    if connector != domain.config.forge_connector {
        return (None, None);
    }
    let mut collected = List::with_capacity(u32::try_from(members.len()).expect("bounded delegate batch"));
    for member in members {
        if !member.tracked
            && member.symbols.is_empty()
            && let tasks::Executor::Agent { .. } = member.executor
            && super::goal::leaf_holdings(call_is_work_member(domain, parent), &member.spec.words)
        {
            collected.push(Box::from([])).expect("one per member");
            continue;
        }
        match forge_route::task_holdings_in(
            domain,
            env,
            member.project,
            member.root,
            member.number,
            member.executor,
            &member.spec,
            &member.parent_lineage,
            member.tracked,
            &member.symbols,
            &[],
        ) {
            Ok(holdings) => collected.push(holdings).expect("one per member"),
            Err(refused) => return (None, refused),
        }
    }
    (Some(collected.into_boxed()), None)
}

pub(super) fn forward(domain: &mut Domain, ask: Ask) {
    domain.work.push(Work::Forge(forge::Event::Ask(ask)));
}

/// The engine marks a held output in the decision; the journal releases it after commit.
pub(super) fn connector_released(
    domain: &Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    Connector(connector): Connector,
    released: Released,
) {
    assert_eq!(connector, domain.config.forge_connector, "numbered forge release");
    match released {
        Released::Make { entry } => emit(decision, &env.limits, Delivery::ForgeCommitted { entry }),
        Released::Answered { .. } => unreachable!("this root sends its own acts with reply tokens"),
    }
}

#[cfg(test)]
pub(crate) fn ask(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, connector: u16, ask: Ask) {
    let mut outputs = skein_lib::Queue::with_capacity(1);
    outputs.push(core::Request::Ask(Connector(connector), ask));
    super::route_engine_requests(domain, env, decision, outputs);
}

fn step_made(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    (task, step): (u64, u64),
    child: Option<u64>,
    made: &[u64],
    questions: &[jig_domain_contract::ops::QuestionContext],
) {
    forge_route::follow_route::made(domain, task, step, made, questions);
    forge_route::closer_made(domain, task, step, child, questions);
    if let Some(tier) = domain.forge.tier_task(task)
        && let Some(row) = domain.forge.procedure_context(task)
    {
        // Every accepted tier step considers the live projection, even
        // when there is no room to add any job words to the specification.
        domain.work.push(Work::Forge(forge::Event::TierWords {
            task,
            words: row.spec.words.clone(),
            jobs: tier.job_observations.clone(),
        }));
    }
    if let Some(pending) = domain.forge_delegating.remove(&(task, step)) {
        let person_question = match &pending.passing {
            Some(passing) => passing.person_question,
            None => false,
        };
        if let Some(delegate) = pending.delegate
            && let Some(child) = child
        {
            super::forge_event(
                domain,
                env,
                decision,
                forge::Event::Delegated {
                    task,
                    child,
                    kind: delegate.kind,
                    close_at: delegate.close_at,
                    recipe: delegate.recipe,
                },
            );
            if let Some(signed) = delegate.signed {
                super::forge_event(domain, env, decision, forge::Event::Signed { task, signed });
            }
            if let Some(row) = domain.forge.change(task)
                && row.child_recipe(child).is_some()
            {
                super::parts::marked(domain, child);
            }
        }
        if let Some(mut relayed) = pending.relayed {
            if person_question {
                let head = relayed.questions.open.first_mut().expect("the card relays the open head");
                head.person = Some(*made.last().expect("the admitted card follows the batch"));
            }
            let event = match pending.refusal {
                Some(words) => forge::Event::RelayRefused { task, questions: relayed.questions, words },
                None => forge::Event::Relayed { task, questions: relayed.questions },
            };
            domain.work.push(Work::Forge(event));
            if relayed.more {
                crate::route::forge_up(domain, Up::Procedures(procedures::Up::Wake { task }));
            }
        }
    }
}

/// The task owns its bounded ending until connector release settles.
fn release_reason(ending: &tasks::Ending) -> Option<Box<[u8]>> {
    match ending {
        tasks::Ending::Cancelled { reason, .. } => Some(reason.clone()),
        tasks::Ending::Done(_) | tasks::Ending::Failed { .. } => None,
    }
}
