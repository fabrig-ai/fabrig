//! Start and move work at the project's repository revision (temper/docs/design/domain/ways/README.md, 2, 4 and 9).
//! A pushed diff can land before its work starts (temper/docs/design/domain/forge/change/opened.md, 3).
mod copies;
pub(super) mod following;
pub(super) mod members;
pub(super) mod offers;
pub(super) mod repair;
mod source;
pub(super) mod tool;

use super::{Decision, Domain, Env, Limits, Work, core, forge, forge_route, people, tasks};
use crate::{StartChat, StartWork as Start};
use alloc::boxed::Box;
use jig_domain_contract::{
    Up,
    ops::{Batch, Op},
    requests::{self, PartyIntent},
};
use jig_domain_core::engine::application;
use skein_lib::{Decimal, Duration, List, Queue, Token, bytes};
use temper_engine_domain_settings::work::resolution::{
    Selection, StartRecipe, charter_bindings, questions, resolution_current as current,
};
use temper_engine_domain_ways::{Resolved, WorkValues};
use temper_protocol_temper_dir::{self as method, Way};

use temper_engine_domain_procedures::{
    change::change_task_limit,
    start_work,
    work_members::{check_inputs, takes_repository},
};
use temper_engine_domain_ways::work::accept::DelegateExit;
use temper_engine_domain_ways::work::branch;
use temper_engine_domain_ways::work::offers::{
    Origin, StartExecutor, landing_exit, recipe_executor, start_executor, start_recipe,
};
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
    let way = offers::select_direct(domain, project, &catalog, call.way.as_deref(), call.from.is_some())?;
    let source = source::select(domain, env, &call, &way)?;
    if method::lands_first(&way) {
        let recipe = start_recipe(&way);
        if start_executor(recipe) == StartExecutor::Gathering {
            return Err(Refusal::Words(bytes::concat(&[
                b"way `",
                &way.name,
                b"` makes a milestone, which can't wait for your branch to land: offer it from a chat, or land the branch first",
            ])));
        }
        let landing = offers::select_direct(domain, project, &catalog, None, true)?;
        let selection = Selection {
            person,
            start: StartRecipe::Way(way),
            origin: catalog.origin(),
            grant: None,
            roster: facts.roster.as_ref(),
        };
        return land_first(domain, env, decision, values, selection, landing, source.expect("diff checked"));
    }
    let start = StartRecipe::Way(way);
    let selection = Selection { person, start, origin: catalog.origin(), grant: None, roster: facts.roster.as_ref() };
    root_start(domain, env, decision, values, &selection, source)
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
    root_start(domain, env, decision, values, &selection, None)
}

fn root_start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    values: Making<'_>,
    selection: &Selection<'_>,
    source: Option<source::Selected>,
) -> Result<Prepared, Refusal> {
    let project = values.call.project;
    let Member { delegate, symbols, ignored } = root_member(domain, env, decision, values, selection, source)?;
    let description = description(delegate.recipes.as_ref().expect("a work start has its recipes"), ignored, false);
    Ok(root_creation(project, Box::new([party(delegate, symbols)?]), description))
}

/// The two roots share an admission; only the named work waits on the landing.
fn land_first(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    values: Making<'_>,
    mut selection: Selection<'_>,
    landing: Way,
    source: source::Selected,
) -> Result<Prepared, Refusal> {
    let project = values.call.project;
    let [landing_room, work_room] = landing_rooms(env, values.offer)?;
    let mut work = values.call.clone();
    work.from = None;
    let resolved = resolution(domain, env, decision, project, &selection, &work.values)?;
    let recipe = resolved.recipes.named(&resolved.start).expect("the resolution includes its start recipe");
    // If the work has no branch or change of its own, --repository is only the source's.
    if !takes_repository(domain.config.forge_connector, recipe) {
        work.repository = None;
    }
    let work_values = Making { call: &work, ..values };
    let Member { mut delegate, symbols, ignored } =
        root_resolved(domain, env, work_values, selection.person, resolved, None)?;
    let description = description(delegate.recipes.as_ref().expect("a work start has its recipes"), ignored, true);
    let mut dependencies = List::uncapped();
    dependencies.push(core::Dependency::Batch(0)).expect("the landing is the first batch member");
    for dependency in delegate.dependencies {
        dependencies.push(dependency).expect("the work keeps each requested dependency");
    }
    delegate.dependencies = dependencies.into_boxed();
    delegate.authority.delegation.tasks = delegate.authority.delegation.tasks.min(work_room);
    let work = party(delegate, symbols)?;

    selection.start = StartRecipe::Way(landing);
    let mut call = values.call.clone();
    call.after = Box::default();
    call.llm = None;
    call.values.llm = None;
    // Resolve the recipe without the request's budget override. A recipe that
    // leaves funding to the start gets zero when we fill the landing member.
    call.values.budget = None;
    let resolved = resolution(domain, env, decision, project, &selection, &call.values)?;
    call.values.budget = Some(tasks::TemplateBudget::Amount(0));
    let values = Making { call: &call, ..values };
    let Member { mut delegate, symbols, .. } =
        root_resolved(domain, env, values, selection.person, resolved, Some(source))?;
    delegate.authority.delegation.tasks = delegate.authority.delegation.tasks.min(landing_room);
    let landing = party(delegate, symbols)?;
    Ok(root_creation(project, Box::new([landing, work]), description))
}

fn landing_rooms(env: &Env<Limits>, offer: Option<&CreatingOffer>) -> Result<[u32; 2], Refusal> {
    const TREE: Refusal = Refusal::Core(people::Refusal::Limit { which: people::LimitKind::Tree });
    let offer = match creating_offer(offer) {
        Ok(offer) => offer,
        Err(why) => return Err(Refusal::Core(why)),
    };
    let tasks_left = offer.delegation.tasks;
    // Unlike a running task's tool, a party needs room for both new roots.
    if tasks_left == 0 {
        return Err(TREE);
    }
    let rooms = start_work::rooms(tasks_left, &[true, false], change_task_limit(env)).or(Err(TREE))?;
    let &[landing, work] = rooms.as_ref() else { unreachable!("two shares for two roots") };
    Ok([landing, work])
}

fn root_creation(project: u32, batch: Box<[people::Member]>, description: forge::WorkDescription) -> Prepared {
    Prepared {
        intent: PartyIntent::one(
            requests::ApplicationScope::Project(project),
            Op::Create { batch: Batch::People(batch) },
        ),
        description,
    }
}

fn root_member(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    values: Making<'_>,
    selection: &Selection<'_>,
    source: Option<source::Selected>,
) -> Result<Member, Refusal> {
    let call = values.call;
    let resolved = resolution(domain, env, decision, call.project, selection, &call.values)?;
    root_resolved(domain, env, values, selection.person, resolved, source)
}

fn root_resolved(
    domain: &mut Domain,
    env: &Env<Limits>,
    values: Making<'_>,
    person: u64,
    mut resolved: Resolved,
    source: Option<source::Selected>,
) -> Result<Member, Refusal> {
    let call = values.call;
    let handed = match source {
        Some(source::Selected { repository, input: source::Input::Diff(input) }) => {
            Some(members::HandedChange { repository, input, title: None, holder: None })
        }
        Some(source::Selected { repository, input: source::Input::Branch(source) }) => {
            keep_branch_repository(&mut resolved.recipes, &repository);
            branch::keep_source(&mut resolved.recipes, &source);
            None
        }
        None => None,
    };
    let recipe = resolved.recipes.named(&resolved.start).expect("the resolution includes its start recipe");
    check_inputs(domain.config.forge_connector, &resolved.recipes.name, recipe, call)?;
    if copies::holds_copy(domain, recipe) {
        copies::admit(domain, call.project, person)?;
    }
    members::resolved_root(domain, env, values, resolved, handed)
}

fn description(recipes: &tasks::Recipes, ignored: Box<[Box<[u8]>]>, lands_first: bool) -> forge::WorkDescription {
    forge::WorkDescription { way: recipes.name.clone(), source: recipes.source.clone(), ignored, lands_first }
}

pub(super) struct CapturedExit {
    pub offer: forge::OfferExit,
    pub start: CapturedStart,
}

pub(super) enum CapturedStart {
    Landing(Box<LandingExit>),
    Delegate(Box<DelegateExit>),
}

pub(super) struct LandingExit {
    pub way: Way,
    pub origin: Origin,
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
    at_base: bool,
) -> Result<CapturedExit, Refusal> {
    let offered_ways = match &origin.ways {
        Some(ways) => ways.offer.clone(),
        None => {
            temper_engine_domain_ways::work::offers::names(&temper_engine_domain_ways::work::offers::Catalog::Stock)
        }
    };
    let (mut offer, start) = if method::exit_kind(&way) == Some(method::ExitKind::Landing) {
        let offer = capture_handed_exit(domain, env, decision, project, &origin, &way)?;
        (offer, CapturedStart::Landing(Box::new(LandingExit { way, origin })))
    } else {
        let mut landing = None;
        if method::lands_first(&way) {
            let landing_way = landing_exit(&catalog(domain, project)?)?.ok_or(Refusal::Unread)?;
            if !at_base {
                let captured = capture_handed_exit(domain, env, decision, project, &origin, &landing_way)?;
                landing =
                    Some(forge::OfferLanding { way: captured.way, recipe: captured.recipe, spend: captured.spend });
            }
        }
        let roster = super::findings::roster(domain, env, project);
        let selection =
            Selection { person, start: StartRecipe::Way(way), origin, grant: None, roster: roster.as_ref() };
        let resolved = resolution(domain, env, decision, project, &selection, &WorkValues::EMPTY)?;
        let StartRecipe::Way(way) = selection.start else { unreachable!("a delegate exit is a way") };
        let offer = match temper_engine_domain_ways::capture_delegate_exit(&way, &resolved, goals, landing) {
            Ok(offer) => offer,
            Err(why) => return Err(Refusal::Unresolved(why)),
        };
        (offer, CapturedStart::Delegate(Box::new(DelegateExit { resolved, takes: way.takes })))
    };
    offer.offered_ways = offered_ways;
    Ok(CapturedExit { offer, start })
}

fn capture_handed_exit(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    origin: &Origin,
    way: &Way,
) -> Result<forge::OfferExit, Refusal> {
    forge_route::project_charters::ensure(domain, env, decision, project, origin.revision);
    let bindings = charter_bindings(&domain.work_settings, &domain.forge, project, origin.revision);
    let input = temper_engine_domain_ways::ChangeResolving {
        ways: origin.ways.as_deref(),
        stock: origin.ways.is_none(),
        questions: questions(&domain.forge, project),
        values: &WorkValues::EMPTY,
        charters: bindings.names(),
    };
    match temper_engine_domain_ways::capture_landing_exit(&input, way, origin.revision, env.limits.tasks.spec_bytes) {
        Ok(offer) => Ok(offer),
        Err(why) => Err(Refusal::Unresolved(why)),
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

fn keep_branch_repository(recipes: &mut tasks::Recipes, repository: &forge::Repository) {
    let provider = repository.provider;
    branch::keep_repository(recipes, forge::tag(provider.forge, provider.repository));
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
