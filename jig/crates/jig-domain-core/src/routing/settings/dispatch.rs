//! Owner settings decisions, atomic with their keyed answer (domain/engine/settings.md, 2).
mod project_policy;

use crate::engine::{Peer, Request, application};
use crate::{
    Core, Limits, Output,
    routing::{
        Work,
        party::dispatch::{Party, Routed},
    },
    settings as s,
};
use alloc::boxed::Box;
use jig_domain_contract::ops::Act;
use jig_domain_people as people;
use skein_lib::{Env, Map, Queue, ReplyTo, Token};

pub(crate) fn start(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    act: Box<Act>,
    models: Box<[Box<[u8]>]>,
    change: Box<s::Change>,
) -> Queue<Output> {
    start_at(core, env, work, act, models, change, false)
}

fn start_at(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    act: Box<Act>,
    models: Box<[Box<[u8]>]>,
    mut change: Box<s::Change>,
    model: bool,
) -> Queue<Output> {
    s::templates::normalize_edits(&mut change.items);
    change.items = s::returns::complete(core.settings.current(), change.items);
    let room = route_writes(&env.limits)
        .expect("validated settings room")
        .saturating_sub(1)
        .saturating_sub(people::outputs_bound(&env.limits.people));
    core.settings.stage_change((
        match s::check::check_edits(core.settings.current(), &change.items, &env.limits) {
            Ok(()) => Ok(change),
            Err(failure) => Err(malformed_refusal(&change.items, failure)),
        },
        room,
        model,
    ));
    let result = crate::routing::party::people::route_people(core, env, work, people::Event::Act { act, models });
    drop(core.settings.take_change_input());
    result
}

/// Build the one item from current state before keyed owner admission (domain/engine/settings-catalogue.md, 1).
pub(crate) fn model_start(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    act: Box<Act>,
    models: Box<[Box<[u8]>]>,
    model: s::catalogue::ModelAct,
) -> Queue<Output> {
    match model_item(core, model) {
        Ok(item) => start_at(
            core,
            env,
            work,
            act,
            models,
            Box::new(s::Change {
                against: core.settings.current().newest(),
                items: Box::new([item]),
                running: s::Running::Stays,
            }),
            true,
        ),
        Err(failure) => {
            core.settings.stage_change((Err(malformed_refusal(&[], failure)), 0, true));
            let result =
                crate::routing::party::people::route_people(core, env, work, people::Event::Act { act, models });
            drop(core.settings.take_change_input());
            result
        }
    }
}

/// The settings item a catalogue act would make, without admitting or applying it.
pub fn model_item(core: &Core, act: s::catalogue::ModelAct) -> Result<s::Item, s::Failure> {
    let value = match act {
        s::catalogue::ModelAct::Picker { number, on } => {
            let Some(value) = core.settings.current().value(s::Setting::Model(number)) else {
                return Err(model_failure(number, s::Fault::Reference));
            };
            let Some(value) = value.as_model() else {
                return Err(model_failure(number, s::Fault::Reference));
            };
            let mut value = value.clone();
            value.picker = on;
            value
        }
        s::catalogue::ModelAct::Add { provider, name } => model_add(core, provider, name)?,
    };
    Ok(s::Item { setting: s::Setting::Model(value.number), edit: s::Edit::Set(s::Value::Model(Box::new(value))) })
}

fn model_failure(number: u32, fault: s::Fault) -> s::Failure {
    s::Failure { setting: s::Setting::Model(number), fault, detail: None }
}

fn model_add(core: &Core, provider: u32, name: Box<[u8]>) -> Result<s::CatalogueModel, s::Failure> {
    if !s::catalogue::valid_name(&name) {
        return Err(model_failure(0, s::Fault::Shape));
    }
    if core.settings.configured().llm_providers.get(provider).is_none() {
        return Err(model_failure(0, s::Fault::Reference));
    }
    let models = s::catalogue::entries(core.settings.current());
    for row in &models {
        if row.model.name == name {
            if !row.withdrawn {
                return Err(model_failure(row.number, s::Fault::Shape));
            }
            let mut row = row.clone();
            row.withdrawn = false;
            return Ok(row);
        }
    }
    let number = s::catalogue::free_number(&models).ok_or(model_failure(0, s::Fault::Count))?;
    s::catalogue::new_model(provider, name, s::ModelSource::Person, &models, &core.settings.configured().endpoints)
        .ok_or(model_failure(number, s::Fault::Reference))
}

pub(crate) fn admitted(core: &mut Core, env: &Env<Limits>, routed: &mut Routed, party: Party, against: u32) {
    let Party { request, person, .. } = party;

    let outcome = match core.settings.take_change_input() {
        Some((_, _, false)) if against != core.settings.current().newest() => {
            people::Outcome::refused(people::Refusal::Stale { newest: core.settings.current().newest() })
        }
        Some((Ok(change), room, _)) => {
            if has_application(&change.items) {
                if let Err(why) = preflight(core, env, &change, None) {
                    people::Outcome::refused(why)
                } else {
                    s::application::start(
                        core,
                        routed,
                        &env.limits,
                        s::application::Decision { request, person, change: *change, room, proposal: None },
                    );
                    return;
                }
            } else {
                match decide(core, env, routed, s::Decider::Party(person), None, *change, room) {
                    Ok(revision) => people::Outcome::SettingsChanged { revision },
                    Err(why) => people::Outcome::refused(why),
                }
            }
        }
        Some((Err(why), _, _)) => people::Outcome::refused(why),
        None => people::Outcome::refused(people::Refusal::NotOffered),
    };
    routed.work.push(Work::People(people::Event::Decided { request, outcome }));
}
/// An out-of-shape refusal (domain/engine/settings.md, 2): `at` is the position in
/// `items` of the last item naming `failure.setting`, or 0 when none does.
pub(crate) fn malformed_refusal(items: &[s::Item], failure: s::Failure) -> people::Refusal {
    malformed_at(s::returns::position_of(items, failure.setting).unwrap_or(0), failure)
}

fn change_refusal(core: &Core, limits: &Limits, items: &[s::Item], failure: s::Failure) -> people::Refusal {
    match s::check::return_position(core.settings.current(), items, failure, limits) {
        Some(at) => malformed_at(at, failure),
        None => malformed_refusal(items, failure),
    }
}

fn malformed_at(at: u32, failure: s::Failure) -> people::Refusal {
    people::Refusal::NotWellFormed {
        at,
        why: people::Malformed::Settings { setting: failure.setting, fault: failure.fault, detail: failure.detail },
    }
}
fn has_application(items: &[s::Item]) -> bool {
    for item in items {
        if s::application::is_application(item.setting) {
            return true;
        }
    }
    false
}
fn preflight(
    core: &Core,
    env: &Env<Limits>,
    change: &s::Change,
    proposal: Option<(people::Proposer, u32)>,
) -> Result<(), people::Refusal> {
    if !withdrawal_room(core, proposal) || core.settings.current().newest().checked_add(1).is_none() {
        return Err(people::Refusal::Limit { which: people::LimitKind::Arithmetic });
    }
    if change.against != core.settings.current().newest() {
        return Err(people::Refusal::Stale { newest: core.settings.current().newest() });
    }
    // A restore can bring back a default charter or model not judged at its entrance.
    if proposal.is_some()
        && rechecks_room(core.settings.current(), &change.items)
        && let Some((at, setting, _)) = core.charter_room_edit(&env.limits, &change.items)
    {
        return Err(people::Refusal::Judged {
            at,
            setting,
            why: b"charter leaves too little room for its brief".as_slice().into(),
        });
    }
    if let Err(failure) = s::check::check_edits(core.settings.current(), &change.items, &env.limits) {
        return Err(malformed_refusal(&change.items, failure));
    }
    if let Err(failure) = s::application::check(core, &change.items) {
        return Err(change_refusal(core, &env.limits, &change.items, failure));
    }
    for item in &change.items {
        let removed = match item.edit {
            s::Edit::Removed => true,
            s::Edit::Set(_) | s::Edit::Reset => false,
        };
        match item.setting {
            s::Setting::Provider(number) if s::providers::fixed(core.settings.current(), number) => {
                return Err(malformed_refusal(
                    &change.items,
                    s::Failure { setting: item.setting, fault: s::Fault::Shape, detail: None },
                ));
            }
            s::Setting::Provider(number) if removed && core.accounts.holds_provider(number) => {
                return Err(malformed_refusal(
                    &change.items,
                    s::Failure { setting: item.setting, fault: s::Fault::Accounts, detail: None },
                ));
            }
            s::Setting::Provider(_)
            | s::Setting::Worker(_)
            | s::Setting::Charter(_)
            | s::Setting::Template(_)
            | s::Setting::Policy(_)
            | s::Setting::Rules
            | s::Setting::Limits
            | s::Setting::Model(_)
            | s::Setting::Application { .. }
            | s::Setting::ProjectPolicy { .. } => {}
        }
        let number = match item.setting {
            s::Setting::Worker(number) => number,
            s::Setting::Provider(_)
            | s::Setting::Rules
            | s::Setting::Limits
            | s::Setting::Policy(_)
            | s::Setting::Charter(_)
            | s::Setting::Template(_)
            | s::Setting::Model(_)
            | s::Setting::ProjectPolicy { .. }
            | s::Setting::Application { .. } => continue,
        };
        let removed = match item.edit {
            s::Edit::Removed => true,
            s::Edit::Reset | s::Edit::Set(_) => false,
        };
        if removed && core.fleet.worker_link_at(number.saturating_sub(1)).0 {
            return Err(malformed_refusal(
                &change.items,
                s::Failure { setting: item.setting, fault: s::Fault::Linked, detail: None },
            ));
        }
    }
    match s::check::check_change_with_budgets(
        core.settings.current(),
        &change.items,
        core.settings.configured(),
        core.config.connectors(),
        &env.limits,
        core.counters.deployment.budgets,
    ) {
        Ok(()) => project_policy::check(core, &env.limits, &change.items),
        Err(failure) => Err(change_refusal(core, &env.limits, &change.items, failure)),
    }
}

fn rechecks_room(current: &s::Current, items: &[s::Item]) -> bool {
    let preview = s::preview::Preview::new(current);
    for item in items {
        if let (s::Setting::Charter(_), s::Edit::Reset) = (item.setting, &item.edit) {
            return true;
        }
        if s::returns::for_holder(preview, items, item.setting).is_some() {
            return true;
        }
    }
    false
}

pub(crate) struct Judged {
    pub change: s::Change,
    pub room: u32,
    pub kept: Box<[s::application::Kept]>,
    pub proposal: Option<(people::Proposer, u32)>,
}

pub(crate) fn decide_judged(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    person: u64,
    judged: Judged,
) -> Result<u32, people::Refusal> {
    decide_with(core, env, routed, s::Decider::Party(person), judged)
}

pub(crate) fn decide(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    by: s::Decider,
    proposal: Option<(people::Proposer, u32)>,
    change: s::Change,
    room: u32,
) -> Result<u32, people::Refusal> {
    decide_with(core, env, routed, by, Judged { change, room, kept: Box::default(), proposal })
}
#[expect(
    clippy::too_many_lines,
    reason = "the decision envelope and judged metadata commit atomically along the existing settings path"
)]
fn decide_with(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    by: s::Decider,
    judged: Judged,
) -> Result<u32, people::Refusal> {
    let Judged { mut change, room, kept, proposal } = judged;
    let previous = core.settings.current().newest();
    if !withdrawal_room(core, proposal) {
        return Err(people::Refusal::Limit { which: people::LimitKind::Arithmetic });
    }
    if change.against != previous {
        return Err(people::Refusal::Stale { newest: previous });
    }
    s::templates::normalize_edits(&mut change.items);
    change.items = s::returns::complete(core.settings.current(), change.items);
    preflight(core, env, &change, proposal)?;
    if kept.is_empty() && !project_policy::changes(core, &change.items) {
        return Err(people::Refusal::NotWellFormed { at: 0, why: people::Malformed::SettingsUnchanged });
    }
    match by {
        s::Decider::Party(person) => {
            for item in &change.items {
                if let Some(project) = project_policy::project(item.setting) {
                    core.role_allowed(person, project, env.limits.tasks.tree_tasks)?;
                }
            }
        }
        s::Decider::FirstStart | s::Decider::Release | s::Decider::List { .. } => {}
    }
    if let Err(failure) = s::application::references(core.settings.current(), &change.items, &kept) {
        return Err(change_refusal(core, &env.limits, &change.items, failure));
    }
    let mut jig_items = skein_lib::List::with_capacity(u32::try_from(change.items.len()).expect("bounded items"));
    for item in change.items {
        if !s::application::is_application(item.setting) {
            jig_items.push(item).expect("jig items");
        }
    }
    change.items = jig_items.into_boxed();
    let charters =
        s::check::changed_charters(core.settings.current(), &change.items, core.settings.configured(), &env.limits);
    let Some(number) = previous.checked_add(1) else {
        return Err(people::Refusal::Limit { which: people::LimitKind::Arithmetic });
    };
    let mut after = Map::with_capacity(env.limits.settings.revisions.checked_add(1).expect("held names"));
    let moves = change.running == s::Running::Moves;
    if moves {
        let returning = s::returns::model_moves(core.settings.current(), &change.items);
        core.tasks.held_after_moves(None, number, &charters, returning.as_ref(), &mut after);
    }
    let keep_previous = if moves { after.contains_key(&previous) } else { core.tasks.holders(previous) > 0 };
    if !moves {
        for (&revision, _) in &core.settings.held_revisions().heads {
            after.insert(revision, ()).expect("existing held names");
        }
        if keep_previous {
            after.insert(previous, ()).expect("previous newest name");
        }
    }
    let version_items = s::charters::version_items(core.settings.current(), &change.items, None, &env.limits);
    let plan =
        core.settings.held_revisions().plan_held(core.settings.current(), &version_items, number, &after, &env.limits);
    let held_count = after.len();
    if held_count > env.limits.settings.revisions || plan.versions() > env.limits.settings.versions {
        let revision = match after.first() {
            Some((&revision, ())) => revision,
            None => previous,
        };
        let (tasks, more) = core.tasks.holding(revision, env.limits.tasks.circle);
        return Err(people::Refusal::Full { revision, tasks, more });
    }
    let mut templates = false;
    let mut rules = false;
    let mut charters = version_items.len() > change.items.len();
    let mut models = false;
    let mut workers = false;
    let mut providers = false;
    for item in &change.items {
        if s::change::item_changes(core.settings.current(), &change.items, item) {
            match item.setting {
                s::Setting::Charter(_) => charters = true,
                s::Setting::Template(_) | s::Setting::Policy(_) => templates = true,
                s::Setting::Rules => rules = true,
                s::Setting::Model(_) => models = true,
                s::Setting::Worker(_) => workers = true,
                s::Setting::Provider(_) => providers = true,
                s::Setting::Limits | s::Setting::Application { .. } | s::Setting::ProjectPolicy { .. } => {}
            }
        }
    }
    let before = routed.out.len();
    charters |= core.settings.retain_versions(&plan, &mut routed.out);
    let held_writes = routed.out.len().checked_sub(before).expect("held writes appended");
    drop(plan);
    drop(after);
    if keep_previous {
        core.settings.hold_current_head();
    }
    let mut items = skein_lib::List::with_capacity(u32::try_from(change.items.len()).expect("bounded revision items"));
    for item in &change.items {
        let replaced = match item.setting {
            s::Setting::ProjectPolicy { project } => s::Replaced::Value(s::Value::Policy(Box::new(
                core.configured_policy(project).expect("checked live project"),
            ))),
            s::Setting::Charter(_)
            | s::Setting::Template(_)
            | s::Setting::Policy(_)
            | s::Setting::Provider(_)
            | s::Setting::Worker(_)
            | s::Setting::Model(_)
            | s::Setting::Rules
            | s::Setting::Limits
            | s::Setting::Application { .. } => core.settings.current().replaced(item.setting),
        };
        items
            .push(s::RevisionItem { setting: item.setting, edit: item.edit.clone(), replaced })
            .expect("revision items");
    }
    let proposal_number = match proposal {
        Some(key) => core.settings.proposals().get(&key).expect("accepted proposal set").key,
        None => None,
    };
    let facts = if !kept.is_empty() || proposal_number.is_some() {
        Some(s::facts::settings(core, &change.items, &env.limits))
    } else {
        None
    };
    let charter_names = crate::routing::view::marks::charter_names_before(core, &version_items);
    let (mut writes, model_moves) = s::apply(core.settings.current_mut(), &change.items, number);
    let mut implicit = skein_lib::List::with_capacity(env.limits.tasks.charters);
    for item in version_items {
        if s::check::edit(&change.items, item.setting).is_none() {
            implicit.push(item).expect("implicit charter count");
        }
    }
    for write in s::charters::stamp(core.settings.current_mut(), implicit.as_slice(), number).into_boxed() {
        writes.push(write).expect("settings write bound");
    }
    core.settings.refresh_models();
    s::charters::rebuild(core.settings.current_mut(), &env.limits);
    if models {
        core.tell_catalogue(&mut routed.out);
    }
    core.settings.current_mut().head =
        s::Head { number, against: previous, at: env.wall, by, proposal, moved: change.running == s::Running::Moves };
    let (charter_facts, catalogue) = s::facts::preview_charters(core, &env.limits);
    routed.out.push(Output::Port(Request::Now(Peer::Application(application::Out::SettingsHead {
        revision: number,
        charters: charter_facts,
        catalogue,
    }))));
    let application_writes = u32::try_from(kept.len()).expect("bounded application writes");
    let applications = s::application::keep(core, &mut routed.out, kept, number, proposal_number, facts);
    let revision = s::Revision { head: core.settings.current().head.clone(), items: items.into_boxed(), applications };
    let (writes, oldest) = s::restart::revision_writes_with_hold(
        Some(revision),
        writes,
        core.settings.current().oldest,
        core.settings.current().keys,
        (core.settings.current().newest(), env.limits.settings.history),
        room.saturating_sub(s::withdrawal_writes(&env.limits).expect("withdrawal write bound"))
            .saturating_sub(held_writes)
            .saturating_sub(application_writes)
            .saturating_sub(project_policy::writes_bound(&env.limits).expect("policy write bound"))
            .saturating_sub(s::move_writes(&env.limits).expect("move write bound")),
        keep_previous,
    );
    core.settings.current_mut().oldest = oldest;
    let before = oldest.max(core.settings.current().newest().saturating_sub(env.limits.settings.history)).max(1);
    if s::restart::erased_revision(&writes, before) {
        s::restart::forget_replaced(core, before, &mut routed.out);
    }
    for write in writes.into_boxed() {
        routed.out.push(Output::Port(Request::Write(write)));
    }
    let returning = model_moves.is_some();
    if !returning {
        withdraw_stale(core, env, &mut routed.out, proposal);
    }
    if providers {
        core.tell_providers(&mut routed.out);
    }
    if workers {
        core.tell_workers(&env.limits, &mut routed.out);
    }
    let deployment_spend = core.funding_policy(people::DEPLOYMENT);
    core.tell_replaced_settings(env, rules, charters || models);
    if let Some(model_moves) = model_moves {
        core.decision.returning_model();
        tell_models_moved(core, env, &mut routed.out, model_moves, moves);
    }
    core.tell_funding_policy_change(people::DEPLOYMENT, deployment_spend, &mut routed.out);
    project_policy::commit(core, env, routed, &change.items);
    if moves && !returning {
        move_tasks(core, env, &mut routed.out, None);
    }
    if returning {
        // A withdrawal also saves the proposer; it must see its final choice and revision.
        withdraw_stale(core, env, &mut routed.out, proposal);
    }
    if charters || rules || workers {
        core.touch_deployment();
        core.touch_run_waits();
    }
    crate::routing::view::marks::settings_revised(
        core,
        &env.limits,
        templates || charters || rules || models,
        &charter_names,
    );
    s::facts::revision(core, &env.limits, &mut routed.out);
    Ok(number)
}

pub(crate) fn route_writes(limits: &Limits) -> Option<u32> {
    s::writes_bound(limits)?.checked_add(people::outputs_bound(&limits.people))
}

pub(crate) fn propose_start(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    act: Box<Act>,
    models: Box<[Box<[u8]>]>,
    change: s::Proposed,
) -> Queue<Output> {
    core.settings.assert_proposal_idle();
    prepare_proposal(core, env, change.against, change.items);
    let result = crate::routing::party::people::route_people(core, env, work, people::Event::Act { act, models });
    drop(core.settings.take_proposal_input());
    result
}

pub(crate) fn propose_admitted(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    party: Party,
    against: u32,
    reason: Box<[u8]>,
) {
    let Party { request, person, .. } = party;

    let result = proposal_check(core, env, against);
    let mut change = match result {
        Ok(change) => change,
        Err(why) => {
            routed.work.push(Work::People(people::Event::Decided { request, outcome: people::Outcome::refused(why) }));
            return;
        }
    };
    let Some(next) = core.counters.deployment().messages.checked_add(1) else {
        return crate::routing::refusals::pool_refused(
            &mut routed.work,
            request,
            people::Refusal::Limit { which: people::LimitKind::Arithmetic },
        );
    };
    let Ok(number) = u32::try_from(next) else {
        return crate::routing::refusals::pool_refused(
            &mut routed.work,
            request,
            people::Refusal::Limit { which: people::LimitKind::Arithmetic },
        );
    };
    let fresh = crate::fresh(&mut core.counters, crate::Family::Message).expect("proposal number preflighted");
    assert!(fresh == u64::from(number), "same proposal sequence");
    super::restore::proposal_value(core, request, &mut change);
    let heads = s::proposal_heads(&change.items);
    let request = core.flights.fly_goal(
        request,
        crate::GoalRoute::Offering { proposal: fresh, to: people::Role::Owner.number(), stubs: Box::new([]) },
    );
    core.flights.stage_settings_offer(request, people::Proposer::Party(person), number, *change);
    routed.work.push(Work::Tasks(jig_domain_tasks::Event::ProposePerson {
        reply_to: ReplyTo::new(request),
        proposal: jig_domain_tasks::PersonProposal {
            number: fresh,
            proposer: person,
            project: people::DEPLOYMENT,
            action: jig_domain_tasks::PersonAction::Settings { against, items: heads },
            reason,
            state: jig_domain_tasks::PersonProposalState::Pending { since: env.wall },
        },
    }));
}
pub(super) fn proposal_check(
    core: &mut Core,
    env: &Env<Limits>,
    against: u32,
) -> Result<Box<s::Proposal>, people::Refusal> {
    let input = core.settings.take_proposal_input().ok_or(people::Refusal::NotOffered)?;
    if against != core.settings.current().newest() {
        return Err(people::Refusal::Stale { newest: core.settings.current().newest() });
    }
    let change = match input {
        Ok(change) => change,
        Err(why) => return Err(people::Refusal::NotWellFormed { at: 0, why }),
    };
    if change.against != against {
        return Err(people::Refusal::NotOffered);
    }
    let completed = s::returns::completed(core.settings.current(), &change.items);
    let items = completed.as_deref().unwrap_or(&change.items);
    if let Err(failure) = s::application::check(core, items) {
        return Err(change_refusal(core, &env.limits, items, failure));
    }
    if let Err(failure) = s::check::check_change_with_budgets(
        core.settings.current(),
        items,
        core.settings.configured(),
        core.config.connectors(),
        &env.limits,
        core.counters.deployment.budgets,
    ) {
        return Err(change_refusal(core, &env.limits, items, failure));
    }
    project_policy::check(core, &env.limits, items)?;
    if !project_policy::has_approver(core, items) {
        return Err(people::Refusal::Authority {
            lacking: people::Lack::Approver,
            proposable: Some(people::Accepter::Nobody),
        });
    }
    if core.settings.proposals().len() >= env.limits.settings.proposals {
        return Err(people::Refusal::Limit { which: people::LimitKind::SettingsProposals });
    }
    if has_application(items) && core.settings.current().keys.checked_add(1).is_none() {
        return Err(people::Refusal::Limit { which: people::LimitKind::Arithmetic });
    }
    Ok(change)
}

/// Revision changes and release startup share the exact durable withdrawal path.
pub(crate) fn withdraw_stale(
    core: &mut Core,
    env: &Env<Limits>,
    out: &mut Queue<Output>,
    except: Option<(people::Proposer, u32)>,
) {
    let mut pending = skein_lib::List::with_capacity(env.limits.settings.proposals);
    for (&key, _) in core.settings.proposals() {
        if Some(key) != except {
            pending.push(key).expect("bounded pending sets");
        }
    }
    withdraw_pending(core, env, out, pending);
}

/// Deletion admits all its settings withdrawals before changing any project state.
/// Their writes fit `settings::withdrawal_writes`: at most `settings.proposals` sets.
pub(crate) fn withdraw_project(
    core: &mut Core,
    env: &Env<Limits>,
    out: &mut Queue<Output>,
    project: u32,
) -> Result<(), people::Refusal> {
    let mut pending = skein_lib::List::with_capacity(env.limits.settings.proposals);
    for (&key, set) in core.settings.proposals() {
        for item in &set.items {
            if item.setting == (s::Setting::ProjectPolicy { project }) {
                pending.push(key).expect("one policy per pending set");
                break;
            }
        }
    }
    let mut messages = 0_u64;
    for &(proposer, _) in &pending {
        if let people::Proposer::Task(_) = proposer {
            messages = messages.checked_add(1).expect("bounded pending sets");
        }
    }
    if core.counters.deployment().messages.checked_add(messages).is_none() {
        return Err(people::Refusal::Limit { which: people::LimitKind::Arithmetic });
    }
    withdraw_pending(core, env, out, pending);
    Ok(())
}

fn withdraw_pending(
    core: &mut Core,
    env: &Env<Limits>,
    out: &mut Queue<Output>,
    pending: skein_lib::List<(people::Proposer, u32)>,
) {
    for (proposer, proposal) in pending.into_boxed() {
        match proposer {
            people::Proposer::Task(task) => {
                let message =
                    crate::fresh(&mut core.counters, crate::Family::Message).expect("settings outcome sequence");
                crate::routing::children::append_tasks(
                    core,
                    env,
                    jig_domain_tasks::Event::DecideSettingsProposal {
                        reply_to: None,
                        decision: jig_domain_tasks::SettingsDecision {
                            proposer: task,
                            proposal: u64::from(proposal),
                            message,
                            by: jig_domain_tasks::Party::Deployment { project: people::DEPLOYMENT },
                            outcome: jig_domain_tasks::SettingsOutcome::Stale {
                                newest: core.settings.current().newest(),
                            },
                            reason: Box::new([]),
                        },
                    },
                    out,
                );
            }
            people::Proposer::Party(person) => crate::routing::children::append_tasks(
                core,
                env,
                jig_domain_tasks::Event::WithdrawPersonProposal {
                    reply_to: None,
                    proposer: person,
                    proposal: u64::from(proposal),
                },
                out,
            ),
        }
    }
}

/// Keep or erase the held set beside its task-owned proposal row.
pub(crate) fn proposal_saved(core: &mut Core, record: &jig_domain_tasks::Stored, out: &mut Queue<Output>) {
    if let jig_domain_tasks::Stored::History(history) = record
        && let Some(row) = &history.proposal
        && let jig_domain_tasks::ProposalAction::Settings { .. } = row.action
    {
        let pending = match row.state {
            jig_domain_tasks::ProposalState::Pending { .. } => true,
            jig_domain_tasks::ProposalState::Accepted { .. }
            | jig_domain_tasks::ProposalState::Rejected { .. }
            | jig_domain_tasks::ProposalState::Withdrawn => false,
        };
        keep_set(core, people::Proposer::Task(row.proposer), row.number, pending, out);
        return;
    }
    let row = match record {
        jig_domain_tasks::Stored::PersonProposal(row) | jig_domain_tasks::Stored::DecidedProposal(row) => row,
        jig_domain_tasks::Stored::Live(_)
        | jig_domain_tasks::Stored::Ended(_)
        | jig_domain_tasks::Stored::Activity(_)
        | jig_domain_tasks::Stored::Attempt(_)
        | jig_domain_tasks::Stored::Timeline(_)
        | jig_domain_tasks::Stored::Hold(_)
        | jig_domain_tasks::Stored::PlacedHold(_)
        | jig_domain_tasks::Stored::Summary(_)
        | jig_domain_tasks::Stored::Retention(_)
        | jig_domain_tasks::Stored::Work(_)
        | jig_domain_tasks::Stored::LiveCold { .. }
        | jig_domain_tasks::Stored::Stub(_)
        | jig_domain_tasks::Stored::Ledger(_)
        | jig_domain_tasks::Stored::Writer(_)
        | jig_domain_tasks::Stored::Pool(_)
        | jig_domain_tasks::Stored::ClosedLedger(_)
        | jig_domain_tasks::Stored::History(_)
        | jig_domain_tasks::Stored::Result(_)
        | jig_domain_tasks::Stored::EndedByParty(_)
        | jig_domain_tasks::Stored::EndedByProject(_)
        | jig_domain_tasks::Stored::EndedWorkByProject(_)
        | jig_domain_tasks::Stored::EndedTrackedByProject(_)
        | jig_domain_tasks::Stored::EndedDelegate(_)
        | jig_domain_tasks::Stored::Delegate(_)
        | jig_domain_tasks::Stored::Update(_) => return,
    };
    if !row.action.is_settings() {
        return;
    }
    keep_set(core, people::Proposer::Party(row.proposer), row.number, row.state.pending_since().is_some(), out);
}
fn keep_set(core: &mut Core, proposer: people::Proposer, number: u64, pending: bool, out: &mut Queue<Output>) {
    let number = u32::try_from(number).expect("settings proposal fits key");
    let key = (proposer, number);
    if pending {
        if core.settings.proposals().contains_key(&key) {
            return;
        }
        let (offered_by, offered, mut value) = core.flights.offered_settings().expect("admitted held set");
        assert!(offered_by == proposer && offered == number, "same proposal set");
        if value.key.is_none() && has_application(&value.items) {
            let key = core.settings.current().keys;
            core.settings.current_mut().keys = key.checked_add(1).expect("proposal key preflighted");
            value.key = Some(key);
            out.push(Output::Port(Request::Write(crate::Write::Save(crate::Record::Core(
                crate::CoreRecord::Settings(s::Record::Extent {
                    oldest: core.settings.current().oldest,
                    keys: core.settings.current().keys,
                }),
            )))));
            s::application::keep_proposal(core, &mut value, key, out);
        }
        out.push(Output::Port(Request::Write(crate::Write::Save(crate::Record::Core(crate::CoreRecord::Settings(
            s::Record::Proposal { proposer, proposal: number, value: value.clone() },
        ))))));
        assert!(core.settings.insert_proposal(key, value).expect("settings proposal bound").is_none(), "fresh set");
    } else {
        let value = core.settings.remove_proposal(&key).expect("decided settings set");
        // An accepted set has already become connector changes in this revision.
        if core.settings.current().head.proposal != Some(key)
            && let Some(key) = value.key
        {
            s::application::drop_proposal(core, &value.applications, key, out);
        }
        out.push(Output::Port(Request::Write(crate::Write::Erase(crate::Key::Core(crate::CoreKey::Settings(
            s::Key::Proposal { proposer, proposal: number },
        ))))));
    }
    core.touch_settings();
}

/// Counts decided by an owner's move (domain/engine/settings.md, 4).
pub(crate) struct Moved {
    pub moved: u32,
    pub stayed: u32,
}
/// An owner's move of a held revision (domain/engine/settings.md, 4).
pub(crate) fn move_to_newest(
    core: &mut Core,
    env: &Env<Limits>,
    out: &mut Queue<Output>,
    revision: u32,
) -> Result<Moved, people::Refusal> {
    if revision == core.settings.current().newest() {
        Ok(Moved { moved: 0, stayed: 0 })
    } else if core.held(revision) {
        Ok(move_tasks(core, env, out, Some(revision)))
    } else {
        Err(people::Refusal::Unknown)
    }
}

fn tell_models_moved(
    core: &mut Core,
    env: &Env<Limits>,
    out: &mut Queue<Output>,
    moves: jig_domain_contract::ModelMoves,
    moving: bool,
) {
    let mut facts = Queue::uncapped();
    crate::routing::step::step_authority(
        core,
        jig_domain_authority::Event::ModelsMoved(Box::new(moves.clone())),
        &mut facts,
    );
    assert!(facts.is_empty(), "remapping policies saved by name emits nothing");
    let mut child = Queue::uncapped();
    crate::routing::step::step_tasks(
        core,
        env,
        jig_domain_tasks::Event::ModelsMoved { moves: Box::new(moves), moving },
        &mut child,
    );
    let counts = take_moved(&mut child);
    assert!(counts.is_some() == moving, "return reports counts only when moving work");
    append_task_outputs(core, env, child, out);
    if moving {
        core.touch_settings();
    }
}

fn move_tasks(core: &mut Core, env: &Env<Limits>, out: &mut Queue<Output>, from: Option<u32>) -> Moved {
    let mut child = Queue::uncapped();
    crate::routing::step::step_tasks(core, env, jig_domain_tasks::Event::MoveToNewest { from }, &mut child);
    let counts = take_moved(&mut child).expect("move answers counts");
    append_task_outputs(core, env, child, out);
    core.touch_settings();
    counts
}

fn take_moved(child: &mut Queue<jig_domain_tasks::Request>) -> Option<Moved> {
    let mut counts = None;
    for _ in 0..child.len() {
        let request = child.pop().expect("move output count");
        if let jig_domain_tasks::Request::MovedToNewest { moved, stayed } = request {
            counts = Some(Moved { moved, stayed });
        } else {
            child.push(request);
        }
    }
    counts
}

fn append_task_outputs(
    core: &mut Core,
    env: &Env<Limits>,
    child: Queue<jig_domain_tasks::Request>,
    out: &mut Queue<Output>,
) {
    let mut routed = crate::routing::tag_task_outputs(core, env, child);
    for _ in 0..routed.len() {
        out.push(routed.pop().expect("routed task output count"));
    }
}

pub(super) fn prepare_proposal(core: &mut Core, env: &Env<Limits>, against: u32, mut items: Box<[s::Item]>) {
    s::templates::normalize_edits(&mut items);
    let completed = s::returns::completed(core.settings.current(), &items);
    let checked = completed.as_deref().unwrap_or(&items);
    let mut extra = 0_usize;
    for item in checked {
        if s::is_project_policy(item.setting) {
            extra = 1;
        }
    }
    let input = if !has_application(checked) && !project_policy::changes(core, checked) {
        Err(people::Malformed::SettingsUnchanged)
    } else if checked.len() > skein_lib::length::usize_of(jig_domain_tasks::SETTINGS_ITEMS).saturating_add(extra) {
        Err(people::Malformed::Settings {
            setting: checked.first().expect("past item bound").setting,
            fault: s::Fault::Count,
            detail: None,
        })
    } else {
        match s::check::check_edits(core.settings.current(), checked, &env.limits) {
            Ok(()) => Ok(Box::new(s::Proposal { key: None, applications: Box::default(), against, items })),
            Err(failure) => Err(people::Malformed::Settings {
                setting: failure.setting,
                fault: failure.fault,
                detail: failure.detail,
            }),
        }
    };
    core.settings.stage_proposal(input);
}

fn run_proposal_set(
    core: &mut Core,
    env: &Env<Limits>,
    against: u32,
    items: Box<[s::Item]>,
    reason: &[u8],
) -> Result<(u64, u32, s::Proposal), people::Refusal> {
    if reason.len() > skein_lib::length::usize_of(env.limits.people.words) {
        return Err(people::Refusal::Limit { which: people::LimitKind::Words });
    }
    prepare_proposal(core, env, against, items);
    let set = *proposal_check(core, env, against)?;
    let next = core
        .counters
        .deployment()
        .messages
        .checked_add(1)
        .ok_or(people::Refusal::Limit { which: people::LimitKind::Arithmetic })?;
    let Ok(number) = u32::try_from(next) else {
        return Err(people::Refusal::Limit { which: people::LimitKind::Arithmetic });
    };
    Ok((next, number, set))
}

pub(crate) fn propose_run(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    to: ReplyTo,
    key: crate::CallKey,
    change: s::Proposed,
) -> Queue<Output> {
    use jig_domain_tasks as tasks;
    let s::Proposed { against, items, reason } = change;
    let completed = s::returns::completed(core.settings.current(), &items);
    let checked = completed.as_deref().unwrap_or(&items);
    if let Some((_, _, failure)) = core.charter_room_edit(&env.limits, checked) {
        use crate::engine::{Peer, Request, host::Assemble};
        core.calls.release_pending_call(key);
        let mut out = Queue::uncapped();
        out.push(Output::Port(Request::Now(Peer::Hosting(Assemble::CharterRoom { to, key, failure }))));
        return out;
    }
    let checked = run_proposal_set(core, env, against, items, &reason);
    let (next, number, set) = match checked {
        Ok(value) => value,
        Err(why) => {
            return crate::routing::run::calls::route_pending_answer(
                core,
                to,
                key,
                crate::CallPart::SettingsRefused(why),
            );
        }
    };
    let proposal = tasks::Proposal {
        number: next,
        proposer: key.task,
        project: people::DEPLOYMENT,
        action: tasks::ProposalAction::Settings {
            against,
            items: s::proposal_heads(&set.items),
            projects: set.projects().into_boxed(),
        },
        reason,
        as_holder: false,
        state: tasks::ProposalState::Pending {
            holder: tasks::ProposalHolder::Policy { project: people::DEPLOYMENT, kind: tasks::ProposalKind::Settings },
            since: env.wall,
            holding: None,
        },
    };
    // Preflight before retaining the full set; the child repeats its entrance check.
    if let Some(problem) = core.tasks.proposal_problem(&env.limits.tasks, &proposal) {
        return crate::routing::run::calls::route_pending_answer(
            core,
            to,
            key,
            crate::CallPart::ProposalRefused(problem),
        );
    }
    let fresh = crate::fresh(&mut core.counters, crate::Family::Message).expect("preflighted proposal number");
    assert!(fresh == next, "same proposal sequence");
    let token = core.flights.fly_call(to.into_token(), crate::RoutedCall::Propose { key, proposal: next });
    core.flights.stage_settings_offer(token, people::Proposer::Task(key.task), number, set);
    work.push(Work::Tasks(tasks::Event::Propose { reply_to: ReplyTo::new(token), proposal }));
    Queue::uncapped()
}

/// The same change commits a party's or a task's owner-approved set (domain/engine/settings-proposals.md, 1).
pub(crate) fn accept(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    person: u64,
    request: Token,
    key: (people::Proposer, u32),
    running: people::Running,
) -> Result<Option<u32>, people::Refusal> {
    let set = core.settings.proposals().get(&key).expect("pending settings set").clone();
    project_policy::owns(core, person, &set.items)?;
    let room = route_writes(&env.limits)
        .expect("settings decision room")
        .saturating_sub(1)
        .saturating_sub(people::outputs_bound(&env.limits.people));
    let mut change = s::application::proposal_change(core, set, running)?;
    change.items = s::returns::complete(core.settings.current(), change.items);
    if has_application(&change.items) {
        preflight(core, env, &change, Some(key))?;
        s::application::start(
            core,
            routed,
            &env.limits,
            s::application::Decision { request, person, change, room, proposal: Some(key) },
        );
        return Ok(None);
    }
    let revision = decide(core, env, routed, s::Decider::Party(person), Some(key), change, room)?;
    Ok(Some(revision))
}

/// Check every new task notification's number before changing a revision or its defaults.
pub(crate) fn withdrawal_room(core: &Core, except: Option<(people::Proposer, u32)>) -> bool {
    let mut messages = 0_u64;
    for (&key, _) in core.settings.proposals() {
        if Some(key) != except
            && let people::Proposer::Task(_) = key.0
        {
            messages = messages.checked_add(1).expect("bounded pending settings");
        }
    }
    core.counters.deployment().messages.checked_add(messages).is_some()
}
