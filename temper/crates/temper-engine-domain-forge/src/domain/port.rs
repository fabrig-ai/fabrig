//! The forge's edge on the engine's connector port (jig/docs/design/domain/engine/vocabulary.md, 2.5).
use alloc::boxed::Box;
use jig_domain_contract::{
    Ask, Released, Up, effects, lifecycle, parts, procedures, projections, requests, resources, settings, topics,
};
use skein_lib::{Env, List, Queue};

use super::{Domain, Event, Limits, ReleaseEnding, Request, adoption, committed, decide};
use crate::settings as kinds;

pub(super) fn ask(d: &mut Domain, env: &Env<Limits>, ask: Ask, out: &mut Queue<Request>) {
    match ask {
        Ask::Lifecycle(lifecycle::Ask::CatchUp) => decide(d, env, Event::CatchUp, out),
        Ask::Lifecycle(lifecycle::Ask::ReleaseProject { project }) => adoption::release(d, env, project, out),
        Ask::Lifecycle(lifecycle::Ask::Adopt { .. } | lifecycle::Ask::Adopted { .. }) => {
            unreachable!("the root translates the adoption and its parties")
        }
        Ask::Resources(ask) => resource(d, env, ask, out),
        Ask::Effects(ask) => effect(d, env, ask, out),
        Ask::Topics(topics::Ask::Ended { task, subscription }) => {
            if let Some(topic) = d.subscription(task, subscription) {
                super::unsubscribe(d, env, task, topic, out);
            }
        }
        Ask::Topics(
            topics::Ask::TopicNumbered { .. }
            | topics::Ask::CallNumbered { .. }
            | topics::Ask::CallReserved { .. }
            | topics::Ask::Subscribed { .. }
            | topics::Ask::Unsubscribed { .. }
            | topics::Ask::Refused { .. }
            | topics::Ask::Holding { .. },
        ) => {
            unreachable!("the root keeps subscription flights and replies")
        }
        Ask::Parts(
            parts::Ask::Plan(_)
            | parts::Ask::Abandon { .. }
            | parts::Ask::Gather { .. }
            | parts::Ask::Cut { .. }
            | parts::Ask::Drop { .. }
            // The root routes workspace claims, including their optional write choices.
            | parts::Ask::Claim { .. }
            | parts::Ask::Claimed { .. },
        ) => unreachable!("the forge route keeps brief bindings and reads the root's workspace"),
        Ask::Lifecycle(lifecycle::Ask::Restore { .. })
        | Ask::Parts(parts::Ask::DropDocument { .. })
        | Ask::Procedures(
            procedures::Ask::Made { .. }
            | procedures::Ask::Messaged { .. }
            | procedures::Ask::Held { .. }
            | procedures::Ask::Released { .. }
            | procedures::Ask::Closing { .. }
            | procedures::Ask::Ended { .. }
            | procedures::Ask::DelegateMoved { .. }
            | procedures::Ask::Restored { .. },
        ) => {}
        Ask::Parts(
            parts::Ask::Document { .. } | parts::Ask::Read { .. } | parts::Ask::Lines(_) | parts::Ask::Public { .. },
        ) => {
            unreachable!("the root assembles the answer and owns its delivery")
        }
        Ask::Procedures(procedures::Ask::Seeded { .. } | procedures::Ask::PersonSeeded { .. }) => {
            unreachable!("seed replies go to the forge's requesting route")
        }
        Ask::Procedures(procedures::Ask::WaitsChanged { task, waits }) => d.keep_procedure_waits(task, &waits),
        Ask::Procedures(procedures::Ask::PersonQuestionMade { .. }) => {
            unreachable!("the question's root route takes its same-decision outcome")
        }
        Ask::Procedures(procedures::Ask::WaitsRefused { .. }) => {
            unreachable!("wait refusal is routed before the drain")
        }
        Ask::Procedures(
            procedures::Ask::Start { .. } | procedures::Ask::StepMade { .. } | procedures::Ask::StepRefused { .. },
        ) => {
            unreachable!("a procedure's admission and step read the root's core")
        }
        Ask::Projections(projections::Ask::Forget { goal }) => decide(d, env, Event::ForgetProjection { goal }, out),
        Ask::Projections(projections::Ask::Project { .. }) => {
            unreachable!("a projection draws on the root's plan and counters")
        }
        Ask::Settings(ask) => setting(d, env, ask, out),
        Ask::Requests(requests::Ask::PartAnswered { request, outcome, .. }) => {
            adoption::answered(d, env, request, outcome, out);
        }
        Ask::Requests(requests::Ask::Kept { .. } | requests::Ask::Reserved { .. }) => {
            unreachable!("the root owns named call replies and goal reads")
        }
        Ask::Requests(
            requests::Ask::Continued { .. }
            | requests::Ask::Decide { .. }
            | requests::Ask::Call { .. }
            | requests::Ask::Asked { .. }
            | requests::Ask::Drop { .. },
        ) => {
            unreachable!("the root keeps prepared applications")
        }
    }
}

fn resource(d: &mut Domain, env: &Env<Limits>, ask: resources::Ask, out: &mut Queue<Request>) {
    match ask {
        resources::Ask::Unname { task } => decide(d, env, Event::Unnamed { task }, out),
        resources::Ask::Hold { task, resource, entry, context } => {
            d.resource_taken(resource.clone(), context);
            hold(d, env, entry, task, resource, out);
        }
        resources::Ask::HoldTaken { resource, context, .. } => d.resource_taken(resource, context),
        resources::Ask::HoldClaimed { resource, context, .. } => d.resource_claimed(resource, context),
        resources::Ask::HolderMoved { context, .. } => d.holder_recipes_moved(context),
        resources::Ask::HoldReleased { task, resource } => d.resource_released(&resource, task),
        resources::Ask::TaskContexts { .. }
        | resources::Ask::HolderWorkMoved { .. }
        | resources::Ask::TaskHold { .. }
        | resources::Ask::TaskHoldRefused { .. }
        | resources::Ask::WriterTaken { .. }
        | resources::Ask::WriterFreed { .. }
        | resources::Ask::Left { .. }
        | resources::Ask::Forget { .. } => {}
        resources::Ask::Lost { task, attempt, .. } => super::lost(d, env, task, attempt, out),
        resources::Ask::Holdings { .. }
        | resources::Ask::DelegateHoldings { .. }
        | resources::Ask::ProcedureHoldings { .. } => {
            unreachable!("holdings use the root's ancestry, roles and tracked tasks")
        }
        resources::Ask::RepairRefused { .. } | resources::Ask::DelegateRefused { .. } => {
            unreachable!("refusals use the root's admission flights and task holds")
        }
    }
}

pub(super) fn hold(
    d: &mut Domain,
    env: &Env<Limits>,
    entry: u64,
    task: u64,
    resource: resources::Name,
    out: &mut Queue<Request>,
) {
    if let Some(name) = crate::routing::forge_name(resource.connector, &resource, env.limits.name_bytes) {
        if let Some(project) = super::copy_branch::idle_project(d, &name, task) {
            // A queued recipe might have named the holding before a settings change.
            super::copy_branch::set_idle_bound(d, project, task, resource, out);
        }
        take(d, env, entry, task, name, None, out);
    }
}

pub(super) fn take(
    d: &mut Domain,
    env: &Env<Limits>,
    entry: u64,
    task: u64,
    name: crate::Name,
    base: Option<crate::GoalBase>,
    out: &mut Queue<Request>,
) {
    let from = match d.hold(&name) {
        Some(row) if row.task != task => Some(row.task),
        Some(_) | None => None,
    };
    super::hold(d, env, (entry, task, name, from), base, out);
}

fn effect(d: &mut Domain, env: &Env<Limits>, ask: effects::Ask, out: &mut Queue<Request>) {
    match ask {
        effects::Ask::Resolve { entry, again } => super::resolve(d, env, entry, again, out),
        effects::Ask::DropProposal { proposal } => decide(d, env, Event::DropProposedEffect { number: proposal }, out),
        effects::Ask::Close { task, root, ending } => {
            let ending = match ending {
                jig_domain_core_vocabulary::tasks::Ending::Done(_) => ReleaseEnding::Done,
                jig_domain_core_vocabulary::tasks::Ending::Failed { .. } => ReleaseEnding::Failed,
                jig_domain_core_vocabulary::tasks::Ending::Cancelled { .. } => ReleaseEnding::Cancelled,
            };
            super::settle_effects(d, env, task, root, ending, out);
        }
        effects::Ask::CharterHolder { project, charter, label, task } => {
            d.charter_holder_notice(project, charter, label, task);
        }
        effects::Ask::ProjectRoster { .. } => {}
        effects::Ask::EntryNumbered { .. }
        | effects::Ask::EntryCandidateCeiling { .. }
        | effects::Ask::Owner { .. }
        | effects::Ask::Describe { .. }
        | effects::Ask::DescribeProposal { .. }
        | effects::Ask::Judge { .. }
        | effects::Ask::Keep { .. }
        | effects::Ask::KeepProposal { .. }
        | effects::Ask::Drop { .. }
        | effects::Ask::Release { .. } => unreachable!("the root supplies the effect's core context"),
    }
}

impl Domain {
    /// Keep the forge's selected holder from an effects notice, without advancing other work.
    pub fn charter_holder_notice(&mut self, project: u32, charter: u32, label: u32, task: Option<u64>) {
        if label == 3 {
            self.remember_standing_task(project, charter, task);
        }
    }
}

pub(super) fn not_made(entry: u64, task: u64) -> Request {
    Request::Up(Up::Effects(effects::Up::Outbox {
        entry,
        task,
        outcome: effects::OutboxOutcome::NotMade,
        account: None,
    }))
}

pub(super) fn released(d: &mut Domain, env: &Env<Limits>, released: Released, out: &mut Queue<Request>) {
    match released {
        Released::Make { entry } => committed(d, env, entry, out),
        Released::Answered { .. } => {} // The application's own acts use reply tokens instead.
    }
}

fn setting(d: &mut Domain, env: &Env<Limits>, ask: settings::Ask, out: &mut Queue<Request>) {
    match ask {
        settings::Ask::Judge { owner, items, .. } => {
            let mut judged = List::uncapped();
            let bounds = setting_bounds(&env.limits);
            for item in &items {
                let answer = match item.edit {
                    settings::Edit::Remove => {
                        let asked = kinds::Asked {
                            kind: item.kind,
                            scope: item.scope,
                            number: item.number,
                            edit: kinds::Edit::Remove,
                        };
                        let answers = d.judge_settings(&bounds, core::slice::from_ref(&asked));
                        judgement(answers.first().expect("one forge judgement per item").clone())
                    }
                    settings::Edit::Set(_) | settings::Edit::Reset => {
                        unreachable!("the root supplies prepared values and checks reset policy")
                    }
                };
                judged.push(answer).expect("one judgement per item");
            }
            out.push(Request::Up(Up::Settings(settings::Up::Judged { owner, judged: judged.into_boxed() })));
        }
        settings::Ask::Revision { facts } => d.revise_charter_floors(&facts.current),
        settings::Ask::ForgetReplaced { before } => d.forget_replaced(before, out),
        settings::Ask::DropProposal { proposal } => d.drop_proposal_settings(proposal, out),
        settings::Ask::SaveDefaults { revision } => {
            if let Some(revision) = revision {
                d.remember_settings_defaults(revision, out);
            }
            d.save_settings_defaults(out);
        }
        settings::Ask::Keep { .. } | settings::Ask::KeepProposal { .. } | settings::Ask::Restore { .. } => {
            unreachable!("the root owns prepared settings and their core checks and deliveries")
        }
    }
}

fn setting_bounds(limits: &Limits) -> kinds::Bounds {
    // A removal has no setting value: it uses the kind's scope and number bounds only.
    kinds::Bounds {
        landing_members: limits.landing_members,
        rerun_processes: 0,
        repositories: limits.repositories,
        landing_gates: limits.gates,
        tiers: limits.tiers.tiers,
        ignored_paths: limits.ignored_paths,
        landing_rules: limits.landing_rules,
        gates: limits.change_policy.gates,
        roles: limits.roles,
        segments: limits.authority_segments,
        segment_bytes: limits.name_bytes,
        follows: limits.follows,
        dependencies: limits.dependencies,
        follow_paths: limits.follow_paths,
        name_bytes: limits.name_bytes,
    }
}

fn judgement(answer: kinds::Judged) -> settings::Judged {
    match answer {
        kinds::Judged::Accept { size, charter } => settings::Judged::Accept {
            size,
            charters: match charter {
                Some(charter) => Box::new([charter]),
                None => Box::default(),
            },
        },
        kinds::Judged::Same => settings::Judged::Same,
        kinds::Judged::Refuse(why) => settings::Judged::Refuse { why: why.words() },
    }
}

impl Domain {
    /// Replace the offered charters' reservation floors at a settings revision.
    pub fn revise_charter_floors(&mut self, current: &settings::Values) {
        self.charter_floors = skein_lib::Map::uncapped();
        for charter in &current.charters {
            if let Some(offered) = &charter.offered {
                let floor = jig_domain_core_vocabulary::reserve_floor(&offered.policy).unwrap_or(u64::MAX);
                self.charter_floors.insert(offered.number, floor).expect("bounded settings charters");
            }
        }
        self.minimum_run_spend = current.rules.minimum_run_spend;
    }

    /// Run reserve and one more completion, for the current charter offer.
    #[must_use]
    pub fn charter_floor(&self, charter: u32) -> Option<u64> {
        self.charter_floors.get(&charter).copied()
    }

    /// The latest revision's smallest admitted run spend.
    #[must_use]
    pub fn minimum_run_spend(&self) -> u64 {
        self.minimum_run_spend
    }
}
