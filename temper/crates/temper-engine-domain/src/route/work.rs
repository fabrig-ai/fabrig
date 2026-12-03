//! Start and move work at the project's repository revision (temper/docs/design/domain/ways/README.md, 2, 4 and 9).
mod copies;
mod members;
mod offers;
pub(super) mod role_control;
pub(super) mod tool;

use super::{Decision, Domain, Env, Limits, Work, core, forge, forge_route, people, tasks};
use crate::{StartChat, StartWork as Start};
use alloc::boxed::Box;
use jig_domain_contract::{
    Up,
    requests::{self, PartyIntent},
};
use jig_domain_core::engine::application;
use skein_lib::{Decimal, Duration, List, Queue, Token, bytes};
use temper_engine_domain_ways::{CharterNames, Resolved, Resolving, WorkValues, resolve, resolve_chat};
use temper_protocol_temper_dir::{self as method, Way};
use temper_protocol_ways::Grant;

use temper_engine_domain_procedures::work_members::{check_inputs, takes_repository};
use temper_engine_domain_ways::work::offers::{Origin, StartExecutor, recipe_executor};
pub(crate) use temper_engine_domain_ways::work::{Refusal, Requester};
use temper_engine_domain_ways::work::{bounded_text, landing_values, move_words, party, unresolved, words};

pub(crate) use members::{Delegates, Making, Member, gather, make};
pub(super) use offers::{catalog, ways};

pub(super) type CreatingOffer = Result<jig_domain_core_vocabulary::authority::Authority, people::Refusal>;

pub(super) fn creating_offer(
    offer: Option<&CreatingOffer>,
) -> Result<&jig_domain_core_vocabulary::authority::Authority, people::Refusal> {
    match offer {
        Some(Ok(authority)) => Ok(authority),
        Some(Err(why)) => Err(why.clone()),
        None => Err(people::Refusal::Unknown),
    }
}

pub(super) fn named(tasks: &[requests::NamedTask], task: u64) -> Option<&tasks::RunContext> {
    for entry in tasks {
        if entry.task == task {
            return entry.context.as_deref();
        }
    }
    None
}

struct Prepared {
    intent: PartyIntent,
    description: forge::WorkDescription,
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
    let prepared = start_chat(domain, env, decision, person, chat, facts);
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
        let Member { delegate, symbols, ignored } = gather(domain, env.wall, context, values)?;
        let description = description(context.recipes.as_deref().expect("member of a work"), ignored);
        let batch = Box::new([party(delegate, symbols)?]);
        return Ok(Prepared {
            intent: PartyIntent::one(
                requests::ApplicationScope::Project(project),
                jig_domain_contract::ops::Op::Delegate { task: parent, batch },
            ),
            description,
        });
    }
    let way = offers::select(domain, project, &catalog, call.way.as_deref())?;
    let start = StartRecipe::Way(way);
    let selection = Selection { person, start, origin: catalog.origin(), grant: None, roster: facts.roster.as_ref() };
    root_start(domain, env, decision, values, selection)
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
    call.llm = chat.llm;
    call.after = chat.after;
    let values = Making {
        call: &call,
        requester: Requester::Person(person),
        offer: facts.creating_offer.as_deref(),
        caller: None,
    };
    root_start(domain, env, decision, values, selection)
}

fn root_start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    values: Making<'_>,
    selection: Selection<'_>,
) -> Result<Prepared, Refusal> {
    let project = values.call.project;
    let Member { delegate, symbols, ignored } = root_member(domain, env, decision, values, selection)?;
    let description = description(delegate.recipes.as_ref().expect("a work start has its recipes"), ignored);
    Ok(Prepared {
        intent: PartyIntent::one(
            requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create {
                batch: jig_domain_contract::ops::Batch::People(Box::new([party(delegate, symbols)?])),
            },
        ),
        description,
    })
}

enum StartRecipe {
    Way(Way),
    Chat(Box<method::Recipe>),
}

struct Selection<'a> {
    person: u64,
    start: StartRecipe,
    origin: Origin,
    grant: Option<&'a Grant>,
    roster: Option<&'a jig_domain_contract::settings::Roster>,
}

fn root_member(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    values: Making<'_>,
    selection: Selection<'_>,
) -> Result<Member, Refusal> {
    let person = selection.person;
    let call = values.call;
    if let StartRecipe::Way(way) = &selection.start {
        temper_engine_domain_ways::work::offers::check_start(way)?;
    }
    let resolved = resolution(domain, env, decision, call.project, &selection, &call.values)?;
    let recipe = resolved.recipes.named(&resolved.start).expect("the resolution includes its start recipe");
    check_inputs(domain.config.forge_connector, &resolved.recipes.name, recipe, call)?;
    if copies::holds_copy(domain, recipe) {
        copies::admit(domain, call.project, person)?;
    }
    let mut member = members::fill(domain, env.wall, values, None, &resolved.recipes, recipe)?;
    member.delegate.recipes = Some(Box::new(resolved.recipes));
    Ok(member)
}

fn description(recipes: &tasks::Recipes, ignored: Box<[Box<[u8]>]>) -> forge::WorkDescription {
    forge::WorkDescription { way: recipes.name.clone(), source: recipes.source.clone(), ignored }
}

pub(super) struct CharterBindings {
    project: List<method::Name>,
    composed: List<(method::Name, method::Name)>,
    deployment: List<(method::Name, u32)>,
}

impl CharterBindings {
    pub(super) fn names(&self) -> CharterNames<'_> {
        CharterNames {
            project: self.project.as_slice(),
            composed: self.composed.as_slice(),
            deployment: self.deployment.as_slice(),
        }
    }
}

pub(super) fn charter_bindings(domain: &Domain, project: u32, revision: u64) -> CharterBindings {
    let settings = &domain.work_settings;
    let mut charters = List::uncapped();
    let mut composed = List::uncapped();
    if let Some(set) = settings.set(project, revision) {
        for charter in &set.charters {
            if settings.charter_named(&charter.settings).is_some() {
                charters.push(charter.name.clone()).expect("the project bounds its charter set");
            }
        }
        for charter in &set.composed {
            if settings.charter_named(&charter.settings).is_some() {
                composed.push((charter.way.clone(), charter.recipe.clone())).expect("one per composed recipe");
            }
        }
    }
    let mut deployment = List::with_capacity(64);
    for charter in &domain.forge.deployment_charters().offered {
        if let Some(number) = settings.charter_named(&charter.name) {
            deployment.push((charter.name.clone(), number)).expect("bounded deployment charters");
        }
    }
    CharterBindings { project: charters, composed, deployment }
}

pub(super) struct CapturedExit {
    pub offer: forge::OfferExit,
    pub delegate: Option<Box<DelegateExit>>,
}

pub(super) struct DelegateExit {
    pub resolved: Resolved,
    pub takes: Box<[method::Take]>,
}

/// Delivery, re-offering and accepting resolve the exit with the same current project inputs.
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
) -> Result<CapturedExit, Refusal> {
    let offered_ways = match &origin.ways {
        Some(ways) => ways.offer.clone(),
        None => {
            temper_engine_domain_ways::work::offers::names(&temper_engine_domain_ways::work::offers::Catalog::Stock)
        }
    };
    let (offer, delegate) = if method::exit_kind(&way) == Some(method::ExitKind::Landing) {
        forge_route::project_charters::ensure(domain, env, decision, project, origin.revision);
        let bindings = charter_bindings(domain, project, origin.revision);
        let input = temper_engine_domain_ways::ChangeResolving {
            ways: origin.ways.as_deref(),
            stock: origin.ways.is_none(),
            questions: questions(domain, project),
            values: &WorkValues::EMPTY,
            charters: bindings.names(),
        };
        (
            temper_engine_domain_ways::capture_landing_exit(&input, &way, origin.revision, env.limits.tasks.spec_bytes),
            None,
        )
    } else {
        let roster = super::findings::roster(domain, env, project);
        let selection =
            Selection { person, start: StartRecipe::Way(way), origin, grant: None, roster: roster.as_ref() };
        let resolved = resolution(domain, env, decision, project, &selection, &WorkValues::EMPTY)?;
        let StartRecipe::Way(way) = selection.start else { unreachable!("a delegate exit is a way") };
        let offer = temper_engine_domain_ways::capture_delegate_exit(&way, &resolved, goals);
        (offer, Some(Box::new(DelegateExit { resolved, takes: way.takes })))
    };
    let mut offer = match offer {
        Ok(offer) => offer,
        Err(why) => return Err(Refusal::Unresolved(why)),
    };
    offer.offered_ways = offered_ways;
    Ok(CapturedExit { offer, delegate })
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
    if takes.contains(&method::Take::Branch) {
        pin_branch(&mut resolved.recipes, offered);
    }
    let recipe = resolved.recipes.named(&resolved.start).expect("the resolution includes its start recipe");
    // A gathering's task spec has no parameters. Its held branch uses the
    // commit pinned in the work record rather than a task repository parameter.
    let mut call = call.clone();
    let connector = domain.config.forge_connector;
    if takes_repository(connector, recipe)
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

// Only acceptance adds this work parameter. The start's task spec stays unchanged,
// including the empty task parameters required of a gathering.
const WORK_START_COMMIT: u32 = 3;

fn pin_branch(recipes: &mut tasks::Recipes, commit: skein_forge::api::Commit) {
    let mut parameters = List::uncapped();
    for parameter in ::core::mem::replace(&mut recipes.parameters, Box::new([])) {
        parameters.push(parameter).expect("the resolved work parameters");
    }
    parameters
        .push(tasks::Parameter::Bytes { name: WORK_START_COMMIT, value: forge::commit_text(&commit) })
        .expect("one offered start commit");
    recipes.parameters = parameters.into_boxed();
}

/// The pin comes from the application's work record, never from a task spec.
pub(super) fn offered_branch(row: &tasks::RunContext) -> Option<skein_forge::api::Commit> {
    if row.work_root != Some(row.task) {
        return None;
    }
    let work = row.recipes.as_ref()?;
    for parameter in &work.parameters {
        if let tasks::Parameter::Bytes { name: WORK_START_COMMIT, value } = parameter {
            return forge::routing::catch_up_commit(value);
        }
    }
    None
}

pub(super) fn questions(domain: &Domain, project: u32) -> method::Questions {
    match domain.forge.project_questions(project) {
        super::forge_change::Route::None => method::Questions::None,
        super::forge_change::Route::Up => method::Questions::Up,
    }
}

fn resolution(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    selection: &Selection<'_>,
    values: &WorkValues,
) -> Result<Resolved, Refusal> {
    let Selection { person, start, origin: Origin { revision, source, ways }, grant, roster } = selection;
    forge_route::project_charters::ensure(domain, env, decision, project, *revision);
    let bindings = charter_bindings(domain, project, *revision);
    let names = bindings.names();
    let mut shapes = List::with_capacity(3);
    for shape in domain.work_settings.project_templates(project) {
        if let 1 | 2 | 8 = shape.number {
            if let tasks::Contract::Report { .. } = shape.contract {
                shapes.push(shape).expect("the three creation shapes");
            } else {
                return Err(words(b"the deployment's chat, goal and milestone templates must report"));
            }
        }
    }
    if shapes.len() != 3 {
        return Err(words(b"the deployment lacks the chat, goal or milestone template"));
    }
    let classes = domain.forge.project_classes(project);
    let name = match start {
        StartRecipe::Way(way) => &way.name,
        StartRecipe::Chat(chat) => &chat.name,
    };
    let input = Resolving {
        ways: ways.as_deref(),
        stock: ways.is_none(),
        name: name.clone(),
        source: source.clone(),
        revision: *revision,
        questions: questions(domain, project),
        classes: &classes,
        values,
        charters: names.project,
        composed: names.composed,
        deployment: names.deployment,
        shapes: shapes.as_slice(),
        text_bytes: env.limits.tasks.spec_bytes,
        requester: tasks::PersonAddress::Person(*person),
        forge: domain.config.forge_connector,
    };
    let resolved = match start {
        StartRecipe::Way(way) => resolve(&input, way),
        StartRecipe::Chat(chat) => resolve_chat(&input, chat),
    };
    let resolved = match resolved {
        Ok(resolved) => resolved,
        Err(why) => return Err(Refusal::Unresolved(why)),
    };
    if let Some(why) =
        temper_engine_domain_settings::kinds::work_signers(&domain.forge, project, *roster, &resolved.approvals)
    {
        return Err(Refusal::Approval(why));
    }
    if let Some(grant) = grant
        && let StartRecipe::Way(way) = start
        && let Some(why) = temper_engine_domain_ways::loosens(&input, way, grant)
    {
        return Err(Refusal::Words(why));
    }
    Ok(resolved)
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
    let pin = offered_branch(row);
    if let Some(commit) = pin {
        pin_branch(&mut resolved.recipes, commit);
    }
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
