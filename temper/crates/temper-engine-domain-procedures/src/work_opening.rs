//! Plan a person's start using admitted work and repository facts (temper/docs/design/domain/forge/change/opened.md, 2–3).
mod copies;
pub mod source;
use crate::{
    change::change_task_limit,
    start_work,
    work_members::{self, CreatingOffer, HandedChange, Inputs, Making, Member, check_inputs, takes_repository},
};
use alloc::boxed::Box;
use jig_domain_contract::{
    ops::{Batch, Op},
    requests::{self, PartyIntent},
};
use jig_domain_core as core;
use jig_domain_core_vocabulary::{people, tasks};
use skein_lib::{Decimal, Env, List, bytes};
use temper_engine_domain_boundary::StartWork;
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_settings::work::resolution::{Selection, StartRecipe, resolution_current};
use temper_engine_domain_ways::{
    Resolved, WorkValues,
    work::{
        Refusal, branch,
        offers::{self, Catalog, Origin, StartExecutor, start_executor, start_recipe},
        party, words,
    },
};
use temper_protocol_temper_dir::{self as method, Way};

#[derive(Debug)]
pub struct Prepared {
    pub intent: PartyIntent,
    pub description: forge::WorkDescription,
}

#[derive(Debug)]
pub struct Direct {
    way: Way,
    landing: Option<Way>,
    source: Option<source::Selected>,
}

impl Direct {
    /// Form the application part after the root ensures the selected origin's charters.
    pub fn prepare(
        self,
        inputs: Inputs<'_>,
        env: &Env<Limits>,
        values: Making<'_>,
        person: u64,
        origin: Origin,
        roster: Option<&jig_domain_contract::settings::Roster>,
    ) -> Result<Prepared, Refusal> {
        let selection = Selection { person, start: StartRecipe::Way(self.way), origin, grant: None, roster };
        match self.landing {
            Some(landing) => land_first(inputs, env, values, selection, landing, self.source.expect("diff checked")),
            None => root_start(inputs, env, values, &selection, self.source),
        }
    }
}

pub fn chat(
    inputs: Inputs<'_>,
    env: &Env<Limits>,
    values: Making<'_>,
    selection: &Selection<'_>,
) -> Result<Prepared, Refusal> {
    root_start(inputs, env, values, selection, None)
}

pub fn direct(
    inputs: Inputs<'_>,
    env: &Env<Limits>,
    call: &StartWork,
    catalog: &Catalog<'_>,
) -> Result<Direct, Refusal> {
    let digits = Decimal::of(u64::from(call.project));
    let project_name = inputs.settings.project_name(call.project).unwrap_or(digits.as_bytes());
    let way = offers::select_direct(project_name, catalog, call.way.as_deref(), call.from.is_some())?;
    let source = source::select(inputs, env, call, &way)?;
    if source.is_some() && method::lands_first(&way) {
        let recipe = start_recipe(&way);
        if start_executor(recipe) == StartExecutor::Gathering {
            return Err(Refusal::Words(bytes::concat(&[
                b"way `",
                &way.name,
                b"` makes a milestone, which can't wait for your branch to land: offer it from a chat, or land the branch first",
            ])));
        }
        let landing = offers::select_direct(project_name, catalog, None, true)?;
        return Ok(Direct { way, landing: Some(landing), source });
    }
    Ok(Direct { way, landing: None, source })
}

fn resolution(
    inputs: Inputs<'_>,
    env: &Env<Limits>,
    project: u32,
    selection: &Selection<'_>,
    values: &WorkValues,
) -> Result<Resolved, Refusal> {
    resolution_current(
        inputs.forge,
        inputs.settings,
        project,
        inputs.connector,
        env.limits.tasks.spec_bytes,
        selection,
        values,
    )
}

fn root_start(
    inputs: Inputs<'_>,
    env: &Env<Limits>,
    values: Making<'_>,
    selection: &Selection<'_>,
    source: Option<source::Selected>,
) -> Result<Prepared, Refusal> {
    let project = values.call.project;
    let Member { delegate, symbols, ignored } = root_member(inputs, env, values, selection, source)?;
    let description = description(delegate.recipes.as_ref().expect("a work start has its recipes"), ignored, false);
    Ok(root_creation(project, Box::new([party(delegate, symbols)?]), description))
}

/// The two roots share an admission; only the named work waits on the landing.
fn land_first(
    inputs: Inputs<'_>,
    env: &Env<Limits>,
    values: Making<'_>,
    mut selection: Selection<'_>,
    landing: Way,
    source: source::Selected,
) -> Result<Prepared, Refusal> {
    let project = values.call.project;
    let [landing_room, work_room] = landing_rooms(env, values.offer)?;
    let mut work = values.call.clone();
    work.from = None;
    let resolved = resolution(inputs, env, project, &selection, &work.values)?;
    let recipe = resolved.recipes.named(&resolved.start).expect("the resolution includes its start recipe");
    // If the work has no branch or change of its own, --repository is only the source's.
    if !takes_repository(inputs.connector, recipe) {
        work.repository = None;
    }
    let work_values = Making { call: &work, ..values };
    let Member { mut delegate, symbols, ignored } =
        root_resolved(inputs, env, work_values, selection.person, resolved, None)?;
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
    let resolved = resolution(inputs, env, project, &selection, &call.values)?;
    call.values.budget = Some(tasks::TemplateBudget::Amount(0));
    let values = Making { call: &call, ..values };
    let Member { mut delegate, symbols, .. } =
        root_resolved(inputs, env, values, selection.person, resolved, Some(source))?;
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

pub fn root_member(
    inputs: Inputs<'_>,
    env: &Env<Limits>,
    values: Making<'_>,
    selection: &Selection<'_>,
    source: Option<source::Selected>,
) -> Result<Member, Refusal> {
    let call = values.call;
    let resolved = resolution(inputs, env, call.project, selection, &call.values)?;
    root_resolved(inputs, env, values, selection.person, resolved, source)
}

fn root_resolved(
    inputs: Inputs<'_>,
    env: &Env<Limits>,
    values: Making<'_>,
    person: u64,
    mut resolved: Resolved,
    source: Option<source::Selected>,
) -> Result<Member, Refusal> {
    let call = values.call;
    let handed = match source {
        Some(source::Selected { repository, input: source::Input::Diff(input) }) => {
            Some(HandedChange { repository, input, title: None, holder: None })
        }
        Some(source::Selected { repository, input: source::Input::Branch(source) }) => {
            keep_branch_repository(&mut resolved.recipes, &repository);
            branch::keep_source(&mut resolved.recipes, &source);
            None
        }
        None => None,
    };
    let recipe = resolved.recipes.named(&resolved.start).expect("the resolution includes its start recipe");
    check_inputs(inputs.connector, &resolved.recipes.name, recipe, call)?;
    if temper_engine_domain_translate::members::holds_copy(inputs.connector, recipe) {
        copies::admit(inputs.forge, &env.limits, call.project, person)?;
    }
    work_members::resolved_root(inputs, env, values, resolved, handed)
}

#[must_use]
pub fn description(recipes: &tasks::Recipes, ignored: Box<[Box<[u8]>]>, lands_first: bool) -> forge::WorkDescription {
    forge::WorkDescription { way: recipes.name.clone(), source: recipes.source.clone(), ignored, lands_first }
}

pub fn keep_branch_repository(recipes: &mut tasks::Recipes, repository: &forge::Repository) {
    let provider = repository.provider;
    branch::keep_repository(recipes, forge::tag(provider.forge, provider.repository));
}

pub fn creating_offer(
    offer: Option<&CreatingOffer>,
) -> Result<&jig_domain_core_vocabulary::authority::Authority, people::Refusal> {
    match offer {
        Some(Ok(authority)) => Ok(authority),
        Some(Err(why)) => Err(why.clone()),
        None => Err(people::Refusal::Unknown),
    }
}
