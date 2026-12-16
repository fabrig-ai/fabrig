//! Start and move work at the project's repository revision (temper/docs/design/domain/ways/README.md, 2, 4 and 9).
//! A pushed diff can land before its work starts (temper/docs/design/domain/forge/change/opened.md, 3).
pub(super) mod following;
pub(super) mod members;
pub(super) mod offers;
pub(super) mod repair;
pub(super) mod tool;

use super::{Decision, Domain, Env, Limits, Work, forge, forge_route, people, tasks};
use crate::{StartChat, StartWork as Start, WorkLlm};
use alloc::boxed::Box;
use jig_domain_contract::{
    Up,
    ops::Op,
    requests::{self, PartyIntent},
};
use jig_domain_core::{documents, engine::application};
use skein_lib::{Decimal, Duration, Queue, Token, bytes};
use temper_engine_domain_settings::work::resolution::{Selection, StartRecipe, resolution_current as current};
use temper_engine_domain_ways::{Resolved, WorkValues};
use temper_protocol_temper_dir::{self as method, Way};

pub(super) use temper_engine_domain_procedures::{work_members::CreatingOffer, work_opening::creating_offer};
use temper_engine_domain_procedures::{
    work_members::{self, takes_repository},
    work_opening::{self, Prepared, description, keep_branch_repository},
};
use temper_engine_domain_ways::work::accept::DelegateExit;
use temper_engine_domain_ways::work::branch;
use temper_engine_domain_ways::work::offers::{Origin, StartExecutor, recipe_executor};
pub(crate) use temper_engine_domain_ways::work::{Refusal, Requester};
use temper_engine_domain_ways::work::{bounded_text, landing_values, move_words, party, unresolved, words};

pub(crate) use members::{Delegates, Making, Member, gather, make};
pub(super) use offers::{catalog, ways};

pub(super) fn named(tasks: &[requests::NamedTask], task: u64) -> Option<&tasks::RunContext> {
    for entry in tasks {
        if entry.task == task {
            return entry.context.as_deref();
        }
    }
    None
}

#[derive(Clone, Copy, Debug, Hash)]
pub(crate) struct Admission {
    pub request: Token,
    pub token: Token,
    pub retention: Duration,
}

#[expect(clippy::too_many_arguments, reason = "the start carries its admitted party and named milestone facts")]
pub(super) fn admitted(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: Admission,
    person: u64,
    call: Start,
    facts: &requests::PartyFacts,
    named_tasks: &[requests::NamedTask],
) {
    let project = call.project;
    let prepared = start(domain, env, decision, person, call, facts, named_tasks);
    answer_start(domain, env, decision, admission, project, prepared);
}

pub(super) fn chat_admitted(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: Admission,
    person: u64,
    chat: StartChat,
    facts: &requests::PartyFacts,
) {
    let project = chat.project;
    let candidate = domain.tours.kept.candidate(&domain.forge, project, person, &chat.words);
    let prepared = start_chat(domain, env, decision, person, chat, facts);
    if prepared.is_ok()
        && let Some(candidate) = candidate
    {
        domain.tours.kept.starting(admission.request, candidate);
    }
    answer_start(domain, env, decision, admission, project, prepared);
}

fn answer_start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: Admission,
    project: u32,
    prepared: Result<Prepared, Refusal>,
) {
    match prepared {
        Ok(Prepared { intent, description }) => {
            let mut out = Queue::uncapped();
            let ready = domain.forge.work_creation(
                &crate::translate::environment_forge(env),
                admission.request,
                admission.token,
                admission.retention,
                description,
                &mut out,
            );
            forge_route::outputs(domain, env, decision, &mut out);
            if ready {
                super::forge_up(domain, Up::Requests(requests::Up::Part { request: admission.request, intent }));
            }
        }
        Err(why) => refuse(domain, env, decision, admission, project, why),
    }
}

/// Resolve a party's start once for its application part.
fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    person: u64,
    call: Start,
    facts: &requests::PartyFacts,
    named_tasks: &[requests::NamedTask],
) -> Result<Prepared, Refusal> {
    let project = call.project;
    if let Err(why) = creating_offer(facts.creating_offer.as_deref()) {
        return Err(Refusal::Core(why));
    }
    let values = Making {
        call: &call,
        requester: Requester::Person(person),
        offer: facts.creating_offer.as_deref(),
        caller: None,
    };
    if let Some(parent) = call.into
        && call.way.is_some()
    {
        return Err(Refusal::Words(bytes::concat(&[
            b"--into: task ",
            Decimal::of(parent).as_bytes(),
            b"'s way decides what it adds; name no way beside it",
        ])));
    }
    let catalog = catalog(domain, project)?;
    if let Some(parent) = call.into {
        let context = named(named_tasks, parent).ok_or(Refusal::Core(people::Refusal::Unknown))?;
        let project_offer = start_account_offer(domain, env, decision, person, &call);
        let inputs = members::inputs(domain).with_model_offer(project_offer.as_ref());
        let Member { delegate, symbols, ignored } = work_members::gather(inputs, env.wall, context, values)?;
        let description = description(context.recipes.as_deref().expect("member of a work"), ignored, false);
        let batch = Box::new([party(delegate, symbols)?]);
        return Ok(Prepared {
            intent: PartyIntent::one(
                requests::ApplicationScope::Project(project),
                Op::Delegate { task: parent, batch },
            ),
            description,
        });
    }
    let direct = work_opening::direct(members::inputs(domain), env, &call, &catalog)?;
    let origin = catalog.origin();
    forge_route::project_charters::ensure(domain, env, decision, project, origin.revision);
    let project_offer = start_account_offer(domain, env, decision, person, &call);
    let inputs = members::inputs(domain).with_model_offer(project_offer.as_ref());
    direct.prepare(inputs, env, values, person, origin, facts.roster.as_ref())
}

fn start_chat(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    person: u64,
    chat: StartChat,
    facts: &requests::PartyFacts,
) -> Result<Prepared, Refusal> {
    let project = chat.project;
    if let Err(why) = creating_offer(facts.creating_offer.as_deref()) {
        return Err(Refusal::Core(why));
    }
    if let Err(reason) = temper_engine_domain_translate::copy_home(&domain.forge, project) {
        return Err(words(reason));
    }
    let catalog = catalog(domain, project)?;
    let start = StartRecipe::Chat(Box::new(offers::select_chat(domain, project, &catalog)?));
    let selection = Selection { person, start, origin: catalog.origin(), grant: None, roster: facts.roster.as_ref() };
    let mut call = temper_engine_domain_ways::work::creation(project, chat.words);
    call.values.budget = chat.budget;
    call.values.deadline = chat.deadline;
    call.after = chat.after;
    forge_route::project_charters::ensure(domain, env, decision, project, selection.origin.revision);
    let project_offer = match &chat.llm {
        Some(llm) if llm.account.is_none() => None,
        Some(_) | None => start_project(domain, env, decision, person, project),
    };
    call.llm = chat_flags(&domain.models, project_offer.as_ref(), chat.llm);
    let values = Making {
        call: &call,
        requester: Requester::Person(person),
        offer: facts.creating_offer.as_deref(),
        caller: None,
    };
    let inputs = members::inputs(domain).with_model_offer(project_offer.as_ref());
    work_opening::chat(inputs, env, values, &selection)
}

fn start_account_offer(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    person: u64,
    call: &Start,
) -> Option<documents::FrameProjectRole> {
    call.llm.as_ref()?.account?;
    start_project(domain, env, decision, person, call.project)
}

#[expect(clippy::manual_find, reason = "the step uses a loop without closures")]
fn start_project(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    person: u64,
    project: u32,
) -> Option<documents::FrameProjectRole> {
    let frame = super::page_reads::frame_for(domain, env, decision, person)?;
    for row in frame.projects.into_boxed() {
        if row.project == project {
            return Some(row);
        }
    }
    None
}

fn chat_flags(
    catalogue: &[jig_domain_core::Model],
    project: Option<&documents::FrameProjectRole>,
    named: Option<WorkLlm>,
) -> Option<WorkLlm> {
    let Some(mut named) = named else { return chat_default(catalogue, project) };
    if named.account.is_some()
        && named.model.is_none()
        && let Some(default) = chat_default(catalogue, project)
    {
        named.model = default.model;
        named.effort = named.effort.or(default.effort);
        named.speed = named.speed.or(default.speed);
    }
    Some(named)
}

/// The same preview `me` serves, taken as this start's model flags (domain/copies/README.md, 6).
fn chat_default(
    catalogue: &[jig_domain_core::Model],
    project: Option<&documents::FrameProjectRole>,
) -> Option<WorkLlm> {
    const CHAT_TEMPLATE: u32 = 1;
    for (template, choice) in &project?.defaults {
        if *template == CHAT_TEMPLATE {
            return chat_model_flags(catalogue, choice.main?);
        }
    }
    None
}

fn chat_model_flags(catalogue: &[jig_domain_core::Model], choice: tasks::ModelEffort) -> Option<WorkLlm> {
    let model = catalogue.get(usize::from(choice.model))?;
    if model.is_hole() {
        return None;
    }
    let mut flags = WorkLlm { model: Some(model.name.clone()), effort: None, speed: None, account: None };
    let effort = if let Some(position) = choice.effort {
        let Some(name) = model.efforts.get(usize::from(position)) else { return Some(flags) };
        Some(name.clone())
    } else {
        None
    };
    let speed = match &choice.speed {
        Some(speed) if model.takes_speed(Some(speed.as_bytes())) => Some(bytes::copy_of(speed.as_bytes())),
        Some(_) => return Some(flags),
        None => None,
    };
    flags.effort = effort;
    flags.speed = speed;
    Some(flags)
}

pub(super) use temper_engine_domain_settings::work::offer_exits::{CapturedStart, ExitCheck, LandingExit, StaleExit};

#[expect(clippy::too_many_arguments, reason = "the admission's kept goals accompany the chosen exit")]
pub(super) fn capture_exit(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    person: u64,
    origin: Origin,
    way: Way,
    goals: Box<[forge::OfferGoal]>,
    at_base: bool,
    wake: bool,
) -> Result<temper_engine_domain_settings::work::offer_exits::CapturedExit, Refusal> {
    let roster = super::findings::roster(domain, env, project);
    forge_route::project_charters::ensure(domain, env, decision, project, origin.revision);
    offer_resolution(domain, env, project, person, roster.as_ref()).capture(origin, way, goals, at_base, wake)
}

pub(super) fn check_exit(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    person: u64,
    offer: &forge::CopyOffer,
) -> ExitCheck {
    let Ok(catalog) = catalog(domain, project) else { return ExitCheck::Unread };
    let revision = catalog.origin().revision;
    let roster = super::findings::roster(domain, env, project);
    forge_route::project_charters::ensure(domain, env, decision, project, revision);
    offer_resolution(domain, env, project, person, roster.as_ref()).check(offer)
}

fn offer_resolution<'a>(
    domain: &'a Domain,
    env: &Env<Limits>,
    project: u32,
    person: u64,
    roster: Option<&'a jig_domain_contract::settings::Roster>,
) -> temper_engine_domain_settings::work::offer_exits::OfferResolution<'a> {
    temper_engine_domain_settings::work::offer_exits::OfferResolution {
        forge: &domain.forge,
        settings: &domain.work_settings,
        roster,
        project,
        person,
        connector: domain.config.forge_connector,
        text_bytes: env.limits.tasks.spec_bytes,
        budgets: domain.deployment().budgets,
    }
}

/// Use the same filling as a party's own root, including their authority, not the chat's.
#[expect(clippy::too_many_arguments, reason = "the admitted party and selected offer supply the root delegate")]
pub(super) fn delegate_exit_member(
    domain: &Domain,
    wall: skein_lib::Wall,
    person: u64,
    creating: Option<&CreatingOffer>,
    call: &Start,
    repository: &forge::Repository,
    exit: DelegateExit,
    offered: skein_forge::api::Commit,
) -> Result<Member, Refusal> {
    let DelegateExit { mut resolved, takes } = exit;
    let takes_branch = takes.contains(&method::Take::Branch);
    if takes_branch {
        keep_branch_repository(&mut resolved.recipes, repository);
        branch::pin_branch(&mut resolved.recipes, offered);
    }
    let recipe = resolved.recipes.named(&resolved.start).expect("the resolution includes its start recipe");
    // A gathering's task spec has no parameters. Its held branch uses the
    // commit pinned in the work record rather than a task repository parameter.
    let mut call = call.clone();
    let connector = domain.config.forge_connector;
    if !takes_branch
        && takes_repository(connector, recipe)
        && recipe_executor(recipe, connector, temper_engine_domain_translate::CHANGE_CODE) != StartExecutor::Gathering
    {
        call.repository =
            Some(forge::DraftRepository { owner: repository.owner.clone(), name: repository.name.clone() });
    }
    let values = Making { call: &call, requester: Requester::Person(person), offer: creating, caller: None };
    let mut member = members::fill(domain, wall, values, None, &resolved.recipes, recipe)?;
    member.delegate.recipes = Some(Box::new(resolved.recipes));
    Ok(member)
}

pub(super) fn resolution(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    selection: &Selection<'_>,
    values: &WorkValues,
) -> Result<Resolved, Refusal> {
    forge_route::project_charters::ensure(domain, env, decision, project, selection.origin.revision);
    resolution_current(domain, env, project, selection, values)
}

fn resolution_current(
    domain: &Domain,
    env: &Env<Limits>,
    project: u32,
    selection: &Selection<'_>,
    values: &WorkValues,
) -> Result<Resolved, Refusal> {
    current(
        &domain.forge,
        &domain.work_settings,
        project,
        domain.config.forge_connector,
        env.limits.tasks.spec_bytes,
        selection,
        values,
    )
}

pub(super) fn move_admitted(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: Admission,
    person: u64,
    task: u64,
    context: Option<&tasks::RunContext>,
) {
    let Some(row) = context else {
        refuse(domain, env, decision, admission, 0, Refusal::Core(people::Refusal::Unknown));
        return;
    };
    let project = row.project;
    let recipes = match moving(domain, env, decision, person, row) {
        Ok(recipes) => recipes,
        Err(why) => return refuse(domain, env, decision, admission, project, why),
    };
    let mut out = Queue::uncapped();
    let ready = domain.forge.opening(
        &crate::translate::environment_forge(env),
        admission.request,
        admission.token,
        admission.retention,
        None,
        &mut out,
    );
    forge_route::outputs(domain, env, decision, &mut out);
    if ready {
        assert!(domain.moving_work.is_none(), "one move within the admission decision");
        domain.moving_work = Some((task, admission.request));
        domain.work.push(Work::Engine(jig_domain_core::Event::Application(application::In::MoveRecipes {
            root: task,
            recipes,
        })));
    }
}

fn moving(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    person: u64,
    row: &tasks::RunContext,
) -> Result<Box<tasks::Recipes>, Refusal> {
    if row.requester != tasks::Party::Person(person) {
        return Err(words(b"only the work's requester can move it"));
    }
    if row.work_root != Some(row.task) {
        return Err(words(b"name the work's root task to move it"));
    }
    let Some(held) = row.recipes.as_deref() else { return Err(words(b"the task has no way")) };
    let project = row.project;
    let roster = super::findings::roster(domain, env, project);
    let catalog = catalog(domain, project)?;
    let way = offers::named(domain, project, &catalog, &held.name)?;
    let values = landing_values(&held.parameters)?;
    let origin = catalog.origin();
    let selection = Selection { person, start: StartRecipe::Way(way), origin, grant: None, roster: roster.as_ref() };
    let mut resolved = resolution(domain, env, decision, project, &selection, &values)?;
    branch::carry(held, &mut resolved.recipes);
    Ok(Box::new(resolved.recipes))
}

pub(super) fn moved(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    root: u64,
    result: Result<u64, tasks::MoveRefusal>,
) {
    let Some((task, request)) = domain.moving_work.take() else { return };
    assert_eq!(root, task, "the core answered the reserved move");
    let answer = match result {
        Ok(revision) => forge::WorkOutcome::Moved { revision },
        Err(why) => forge::WorkOutcome::Refused { words: move_words(&why) },
    };
    let mut out = Queue::uncapped();
    domain.forge.work_moved(&crate::translate::environment_forge(env), request, answer, &mut out);
    forge_route::outputs(domain, env, decision, &mut out);
}

#[expect(clippy::disallowed_methods, reason = "the way parser gives UTF-8 diagnostics")]
fn refuse(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: Admission,
    project: u32,
    why: Refusal,
) {
    use forge::{ApplicationOutcome as Answer, WorkOutcome as Work};
    let answer = match why {
        Refusal::Core(why) => Answer::CoreRefused(why),
        Refusal::Unread => Answer::Work(Work::Unread),
        Refusal::Approval(words) | Refusal::Words(words) => {
            Answer::Work(Work::Refused { words: bounded_refusal(words) })
        }
        Refusal::Unresolved(why) => Answer::Work(Work::Refused { words: unresolved(why) }),
        Refusal::Damaged { revision, fault } => {
            let words = bytes::concat(&[b"the way does not resolve: ", &offers::fault_words(&fault)]);
            super::diagnostics::emit(
                domain,
                crate::Fact::ProjectCharters(crate::ProjectChartersDiagnostic {
                    project,
                    revision,
                    fault: crate::ProjectChartersFault::Unreadable {
                        path: fault.path,
                        line: fault.line,
                        why: ::core::str::from_utf8(&fault.why).unwrap_or("not UTF-8").into(),
                    },
                }),
            );
            Answer::Work(Work::Refused { words: bounded_refusal(words) })
        }
    };
    let mut out = Queue::uncapped();
    domain.forge.opening(
        &crate::translate::environment_forge(env),
        admission.request,
        admission.token,
        admission.retention,
        Some(answer),
        &mut out,
    );
    forge_route::outputs(domain, env, decision, &mut out);
}

fn bounded_refusal(words: Box<[u8]>) -> Box<[u8]> {
    bounded_text(words, skein_lib::usize_of(temper_client_protocol_wire::v1::CEILINGS.work_refused_words))
}
