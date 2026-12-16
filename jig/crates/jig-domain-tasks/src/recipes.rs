//! The work root owns recipes and the lifetime edge counts (jig/docs/design/domain/tasks/recipes.md, 2–7).
use crate::domain::record;
use crate::{
    Contract, Domain, EndedBy, Executor, InvalidRecipe, Limits, MoveRefusal, New, Parameter, Party, Recipe,
    RecipeCharter, RecipeCount, RecipeExecutor, RecipeFault, RecipeName, RecipeTemplate, Recipes, Request, Symbol,
    TaskRecord, TemplateBudget, TemplateDeadline,
};
use alloc::boxed::Box;
pub use jig_domain_contract::recipes::{Edge, WorkOrigin};
use jig_domain_contract::recipes::{NAME_BYTES, ORIGIN_TITLE_BYTES, SHOWN_BYTES, SOURCE_BYTES, is_name};
use skein_lib::{Env, List, Queue, bytes::concat, usize_of};

const RECIPES: usize = 8;
const SYMBOLS: usize = 32;
/// The stored lifetime count list's bound, also bounded by `tree_tasks`.
pub const COUNTS: u32 = 8192;

/// Where the edge comes from, independent of the creator's executor.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RecipeOrigin {
    Delegate,
    Party,
    Procedure,
    ProcedureStep,
}

/// Durable work state, independent of the live lifetime of the task that started it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WorkRecord {
    pub root: u64,
    pub project: u32,
    pub charters: u64,
    pub start: RecipeName,
    pub recipes: Box<Recipes>,
}

impl Domain {
    /// Current recipes of a live member or of a work named by its root number.
    #[must_use]
    pub fn work(&self, task: u64) -> Option<&Recipes> {
        Some(&self.work_record(task)?.recipes)
    }

    /// The set for future creations, including zero for a work that started without one.
    #[must_use]
    pub fn work_charters(&self, task: u64) -> Option<u64> {
        Some(self.work_record(task)?.charters)
    }

    /// The work record of a live member or of a work named by its root number.
    #[must_use]
    pub fn work_record(&self, task: u64) -> Option<&WorkRecord> {
        let root = match record(self, task) {
            Some(row) => row.work,
            None => task,
        };
        self.works.get(&root)
    }

    /// The symbols a run's delegation takes from its selected recipe.
    #[must_use]
    pub fn recipe_symbols(&self, task: u64, member: &jig_domain_contract::procedures::Delegate) -> Box<[Symbol]> {
        let Some(name) = member.recipe.as_deref() else { return Box::new([]) };
        let Some(set) = member.recipes.as_deref().or(self.work(task)) else { return Box::new([]) };
        let Some(recipe) = set.named(name) else { return Box::new([]) };
        recipe.template.resources.clone()
    }

    /// Validate a replacement as one decision and name the live members whose recipe parameters changed.
    pub fn move_recipes(
        &mut self,
        env: &Env<Limits>,
        root: u64,
        mut recipes: Box<Recipes>,
        out: &mut Queue<Request>,
    ) -> Result<(u64, List<u64>), MoveRefusal> {
        if !self.ready() {
            return Err(MoveRefusal::Unknown);
        }
        let Some(row) = self.works.get(&root) else { return Err(MoveRefusal::Unknown) };
        let revision = recipes.revision;
        if revision <= row.recipes.revision {
            return Err(MoveRefusal::Stale);
        }
        // A move replaces future recipes, never the start snapshot.
        recipes.origin = None;
        if let Err(fault) = valid_recipes(&env.limits, &recipes) {
            return Err(MoveRefusal::Invalid(fault));
        }
        if recipes.named(&row.start).is_none() {
            return Err(MoveRefusal::Missing(row.start.clone()));
        }
        for (&number, _) in &self.names {
            let task = record(self, number).expect("live name indexes its task");
            if task.work == root
                && let Some(name) = task.recipe.as_deref()
                && recipes.named(name).is_none()
            {
                return Err(MoveRefusal::Missing(Box::from(name)));
            }
        }
        let project = row.project;
        let before = row.charters;
        let after = self.newest_project_charters(project);
        if before != after {
            crate::project_charters::forget(self, project, before, out);
            crate::project_charters::retain(self, project, after);
        }
        let row = self.works.get_mut(&root).expect("checked work record");
        recipes.origin = row.recipes.origin.take();
        let prior = core::mem::replace(&mut row.recipes, recipes);
        row.charters = after;
        out.push(Request::Save { record: crate::Stored::Work(Box::new(row.clone())) });
        let current = &self.works.get(&root).expect("moved work record").recipes;
        let mut changed = List::uncapped();
        let mut covered = skein_lib::Set::with_capacity(u32::MAX);
        for (&number, _) in &self.names {
            let task = record(self, number).expect("live name indexes its task");
            if task.work == root {
                crate::holds::holder_moved(self, task, &mut covered, out);
                if number != root
                    && let Some(name) = task.recipe.as_deref()
                    && recipe_parameters(&prior, name) != recipe_parameters(current, name)
                {
                    changed.push(number).expect("one mark per live member");
                }
            }
        }
        Ok((revision, changed))
    }
}

fn recipe_parameters<'a>(recipes: &'a Recipes, name: &[u8]) -> Option<&'a [Parameter]> {
    Some(&recipes.named(name)?.parameters)
}

fn bounded_name(name: &[u8]) -> RecipeName {
    Box::from(name.get(..usize_of(NAME_BYTES)).unwrap_or(name))
}

fn invalid(recipe: Option<&[u8]>, why: InvalidRecipe) -> RecipeFault {
    RecipeFault {
        recipe: match recipe {
            Some(name) => Some(bounded_name(name)),
            None => None,
        },
        why,
    }
}

fn valid_recipes(limits: &Limits, recipes: &Recipes) -> Result<(), RecipeFault> {
    valid_recipes_at(limits, recipes, crate::REPORT_FLOOR)
}

fn valid_recipes_at(limits: &Limits, recipes: &Recipes, report_floor: u32) -> Result<(), RecipeFault> {
    use InvalidRecipe as Fault;
    if !is_name(&recipes.name) {
        return Err(invalid(None, Fault::Name));
    }
    if recipes.shown.len() > usize_of(SHOWN_BYTES) {
        return Err(invalid(None, Fault::ShownBound));
    }
    if !skein_lib::bytes::is_utf8(&recipes.shown) {
        return Err(invalid(None, Fault::ShownText));
    }
    if recipes.source.len() > usize_of(SOURCE_BYTES) {
        return Err(invalid(None, Fault::Source));
    }
    if let Some(origin) = &recipes.origin
        && (origin.title.len() > usize_of(ORIGIN_TITLE_BYTES) || !skein_lib::bytes::is_utf8(&origin.title))
    {
        return Err(invalid(None, Fault::Origin));
    }
    if recipes.recipes.is_empty() || recipes.recipes.len() > RECIPES {
        return Err(invalid(
            match recipes.recipes.get(RECIPES) {
                Some(recipe) => Some(recipe.name.as_ref()),
                None => None,
            },
            Fault::Count,
        ));
    }
    if !parameters(limits, &recipes.parameters) {
        return Err(invalid(None, Fault::Parameters));
    }
    for (at, recipe) in recipes.recipes.iter().enumerate() {
        let name = Some(recipe.name.as_ref());
        if !is_name(&recipe.name) {
            return Err(invalid(name, Fault::Name));
        }
        for earlier in recipes.recipes.iter().take(at) {
            if earlier.name == recipe.name {
                return Err(invalid(name, Fault::Duplicate));
            }
        }
        if !parameters(limits, &recipe.parameters) {
            return Err(invalid(name, Fault::Parameters));
        }
        if !delegates(recipes, recipe) {
            return Err(invalid(name, Fault::Delegates));
        }
        if let Some(target) = &recipe.gathers
            && !(crate::gathering::executor(shape(&recipe.template.executor)) && recipes.named(target).is_some())
        {
            return Err(invalid(name, Fault::Gathers));
        }
        if !valid_kinds(&recipe.template.contract, &recipe.kinds) {
            return Err(invalid(name, Fault::Kinds));
        }
        if !template(limits, &recipe.template, report_floor) {
            return Err(invalid(name, Fault::Template));
        }
    }
    Ok(())
}

fn delegates(recipes: &Recipes, recipe: &Recipe) -> bool {
    if recipe.delegates.len() > RECIPES {
        return false;
    }
    for (at, edge) in recipe.delegates.iter().enumerate() {
        if recipes.named(&edge.recipe).is_none() {
            return false;
        }
        for earlier in recipe.delegates.iter().take(at) {
            if earlier.recipe == edge.recipe {
                return false;
            }
        }
    }
    true
}

fn valid_kinds(contract: &Contract, kinds: &[u16]) -> bool {
    if kinds.is_empty() {
        return true;
    }
    let kind = match contract {
        Contract::Change { kind, .. } => kind,
        Contract::Approval { .. } | Contract::Job { .. } | Contract::Report { .. } | Contract::Verdict { .. } => {
            return false;
        }
    };
    if kinds.len() > 4 {
        return false;
    }
    for (at, alternate) in kinds.iter().enumerate() {
        if alternate == kind {
            return false;
        }
        for earlier in kinds.iter().take(at) {
            if earlier == alternate {
                return false;
            }
        }
    }
    true
}

fn parameters(limits: &Limits, parameters: &[Parameter]) -> bool {
    if parameters.len() > usize_of(limits.parameters) {
        return false;
    }
    let mut bytes = 0_usize;
    for parameter in parameters {
        match parameter {
            Parameter::Number { .. } => {}
            Parameter::Resource { .. } => return false,
            Parameter::Bytes { value, .. } => {
                bytes = bytes.saturating_add(value.len());
                if bytes > usize_of(limits.spec_bytes) || !skein_lib::bytes::is_utf8(value) {
                    return false;
                }
            }
        }
    }
    true
}

fn shape(executor: &RecipeExecutor) -> Executor {
    match executor {
        RecipeExecutor::Agent(RecipeCharter::Deployment(charter)) => Executor::Agent { charter: *charter },
        RecipeExecutor::Agent(RecipeCharter::Project(_) | RecipeCharter::Composed) => Executor::Agent { charter: 1 },
        RecipeExecutor::Procedure { connector, code } => Executor::Procedure { connector: *connector, code: *code },
        RecipeExecutor::Person(address) => Executor::Person(*address),
    }
}

fn template(limits: &Limits, template: &RecipeTemplate, report_floor: u32) -> bool {
    let executor = shape(&template.executor);
    if !crate::shaped(template.flags, executor)
        || template.flags.conversation && !agent(executor)
        || crate::gathering::executor(executor) && !report(&template.contract)
        || !crate::batch::person_report_at_least(executor, &template.contract, report_floor)
        || template.flags.ended_by == EndedBy::Standing && template.tracked.is_some()
        || !crate::valid_contract(limits, &template.contract)
        || template.resources.len() > SYMBOLS
        || !wake_valid(template.wake.as_ref())
    {
        return false;
    }
    if let Some(choice) = &template.llm
        && !crate::llm::valid_shape(choice)
    {
        return false;
    }
    for (at, symbol) in template.resources.iter().enumerate() {
        for earlier in template.resources.iter().take(at) {
            if earlier == symbol {
                return false;
            }
        }
    }
    match template.contract {
        Contract::Approval { .. } | Contract::Job { .. } => return false,
        Contract::Change { .. } | Contract::Report { .. } | Contract::Verdict { .. } => {}
    }
    match &template.executor {
        RecipeExecutor::Agent(RecipeCharter::Project(name)) => is_name(name),
        RecipeExecutor::Agent(RecipeCharter::Deployment(number)) => *number != 0,
        RecipeExecutor::Agent(RecipeCharter::Composed) => true,
        RecipeExecutor::Procedure { code, .. } => *code != 0 && template.llm.is_none(),
        RecipeExecutor::Person(crate::PersonAddress::Person(number)) => *number != 0 && template.llm.is_none(),
        RecipeExecutor::Person(crate::PersonAddress::Role(number)) => *number != 0 && template.llm.is_none(),
    }
}

#[expect(clippy::result_large_err, reason = "same admission problem as the tasks batch check")]
impl Domain {
    /// Reuse the admission check before authority or connector requests and again at Make.
    pub fn check_recipes(
        &self,
        limits: &Limits,
        creator: Party,
        origin: RecipeOrigin,
        batch: &[New],
        role_depth: Option<u32>,
    ) -> Result<(), crate::Problem> {
        let parent = match creator {
            Party::Task(number) => record(self, number),
            Party::Person(_) | Party::Deployment { .. } => None,
        };
        for (at, new) in batch.iter().enumerate() {
            let own = new.recipes.as_deref();
            let party_work = parent.is_some() && own.is_some() && origin == RecipeOrigin::Party;
            if party_work && batch.len() != 1 {
                let why = b"a work started beneath a task has one member";
                return Err(crate::Problem::recipe(Some(new.number), denied(own, None, new.recipe.as_deref(), why)));
            }
            let (parent, recipes, depth) = match parent {
                Some(parent) if !party_work => {
                    (Some(parent), self.work(parent.number), Some(parent.authority.delegation.depth))
                }
                Some(_) | None => (None, None, role_depth),
            };
            if let Err(words) =
                check(limits, parent, recipes, origin, batch.get(..at).expect("prior batch members"), new, depth)
            {
                return Err(crate::Problem::recipe(Some(new.number), words));
            }
        }
        Ok(())
    }
}

fn check(
    limits: &Limits,
    parent: Option<&TaskRecord>,
    inherited: Option<&Recipes>,
    origin: RecipeOrigin,
    earlier: &[New],
    new: &New,
    depth: Option<u32>,
) -> Result<(), Box<[u8]>> {
    let own = new.recipes.as_deref();
    let recipes = inherited.or(own);
    let asked = new.recipe.as_deref();
    let from = match parent {
        Some(parent) => parent.recipe.as_deref(),
        None => None,
    };
    if own.is_some()
        && (inherited.is_some()
            || origin == RecipeOrigin::Procedure
            || origin == RecipeOrigin::ProcedureStep && parent.is_none())
    {
        return Err(denied(recipes, from, asked, b"only a work's root can carry recipes"));
    }
    let Some(recipes) = recipes else {
        if asked.is_some() {
            return Err(denied(None, from, asked, b"outside a work"));
        }
        return Ok(());
    };
    if new.recurring.is_some() {
        return Err(denied(Some(recipes), from, asked, b"a recurring task cannot be in a work"));
    }
    if own.is_some()
        && let Err(fault) = valid_recipes(limits, recipes)
    {
        return Err(denied(Some(recipes), from, fault.recipe.as_deref().or(asked), fault.why.words()));
    }
    let Some(asked) = asked else {
        // A gathering never runs: its makerless batches come from the application.
        let machinery = match origin {
            RecipeOrigin::Procedure | RecipeOrigin::ProcedureStep => true,
            RecipeOrigin::Party => false,
            RecipeOrigin::Delegate => match parent {
                Some(parent) => crate::gathering::executor(parent.executor()),
                None => false,
            },
        };
        if own.is_some() || !machinery && !leaf(new) {
            return Err(denied(Some(recipes), from, None, b"a task without a recipe must be a leaf"));
        }
        return Ok(());
    };
    let why = match origin {
        RecipeOrigin::ProcedureStep | RecipeOrigin::Party | RecipeOrigin::Delegate if own.is_some() => None,
        RecipeOrigin::Procedure | RecipeOrigin::ProcedureStep => {
            Some(b"a procedure step cannot name a recipe".as_slice())
        }
        RecipeOrigin::Party | RecipeOrigin::Delegate => edge(recipes, parent, from, asked, earlier, origin),
    };
    if let Some(why) = why {
        return Err(denied(Some(recipes), from, Some(asked), why));
    }
    let Some(recipe) = recipes.named(asked) else {
        return Err(denied(Some(recipes), from, Some(asked), b"no such recipe"));
    };
    if let Some(parent) = parent
        && own.is_none()
        && made(parent, asked) == 0
        && parent.recipe_counts.len().saturating_add(new_names(parent, earlier, asked)) >= usize_of(COUNTS)
    {
        return Err(denied(Some(recipes), from, Some(asked), b"lifetime recipe count is full"));
    }
    if let Some(why) = differs(
        recipe,
        &recipes.name,
        new,
        depth,
        match parent {
            Some(parent) => parent.authority.budget.deadline,
            None => None,
        },
    ) {
        return Err(denied(Some(recipes), from, Some(asked), why));
    }
    Ok(())
}

fn leaf(new: &New) -> bool {
    let delegation = &new.authority.delegation;
    (delegation.depth == 0 || delegation.tasks == 0 || delegation.kinds.is_empty())
        && new.symbols.is_empty()
        && new.holdings.is_empty()
        && new.tracked.is_none()
}

fn edge(
    recipes: &Recipes,
    parent: Option<&TaskRecord>,
    from: Option<&[u8]>,
    asked: &[u8],
    earlier: &[New],
    origin: RecipeOrigin,
) -> Option<&'static [u8]> {
    let (Some(parent), Some(from)) = (parent, from) else { return Some(b"no such edge") };
    let recipe = recipes.named(from).expect("live task's recipe kept");
    if origin == RecipeOrigin::Party {
        return if recipe.gathers.as_deref() == Some(asked) { None } else { Some(b"no such gathering edge") };
    }
    for edge in &recipe.delegates {
        if edge.recipe.as_ref() != asked {
            continue;
        }
        if let Some(max) = edge.at_most {
            let mut count = made(parent, asked);
            for member in earlier {
                if member.recipe.as_deref() == Some(asked) {
                    count = count.saturating_add(1);
                }
            }
            if count >= max {
                return Some(b"at_most reached");
            }
        }
        return None;
    }
    Some(b"no such edge")
}

fn made(parent: &TaskRecord, asked: &[u8]) -> u32 {
    for entry in &parent.recipe_counts {
        if entry.recipe.as_ref() == asked {
            return entry.made;
        }
    }
    0
}

fn new_names(parent: &TaskRecord, earlier: &[New], asked: &[u8]) -> usize {
    let mut count: usize = 0;
    for (at, member) in earlier.iter().enumerate() {
        let Some(recipe) = member.recipe.as_deref() else { continue };
        if recipe == asked {
            return 0;
        }
        if made(parent, recipe) == 0 {
            let mut seen = false;
            for old in earlier.iter().take(at) {
                if old.recipe.as_deref() == Some(recipe) {
                    seen = true;
                    break;
                }
            }
            if !seen {
                count = count.saturating_add(1);
            }
        }
    }
    count
}

fn agent(executor: Executor) -> bool {
    match executor {
        Executor::Agent { .. } => true,
        Executor::Procedure { .. } | Executor::Person(_) | Executor::Job { .. } => false,
    }
}

fn report(contract: &Contract) -> bool {
    match contract {
        Contract::Report { .. } => true,
        Contract::Change { .. } | Contract::Verdict { .. } | Contract::Approval { .. } | Contract::Job { .. } => false,
    }
}

fn differs(
    recipe: &Recipe,
    way: &[u8],
    new: &New,
    depth: Option<u32>,
    inherited: Option<skein_lib::Wall>,
) -> Option<&'static [u8]> {
    let template = &recipe.template;
    let executor_matches = match &template.executor {
        RecipeExecutor::Agent(RecipeCharter::Project(_) | RecipeCharter::Composed) => agent(new.executor),
        RecipeExecutor::Agent(RecipeCharter::Deployment(_))
        | RecipeExecutor::Procedure { .. }
        | RecipeExecutor::Person(_) => new.executor == shape(&template.executor),
    };
    if !executor_matches || new.charter.is_some() && new.charter != recipe.charter_ref(way) {
        return Some(b"not made from recipe: executor");
    }
    if !contract_matches(recipe, &new.contract) || new.flags != template.flags || new.label != template.label {
        return Some(b"not made from recipe: contract, flags or label");
    }
    if new.symbols != template.resources {
        return Some(b"not made from recipe: resources");
    }
    if let Some(depth) = depth
        && new.authority.delegation.depth > depth.saturating_sub(template.shallower.max(1))
    {
        return Some(b"not made from recipe: shallower");
    }
    if new.tracked != template.tracked || template.wake.is_some() && template.wake != Some(new.wake) {
        return Some(b"not made from recipe: tracking or wake");
    }
    if template.llm.is_some() && template.llm != new.llm {
        return Some(b"not made from recipe: model choice");
    }
    match template.deadline {
        TemplateDeadline::None
            if new.deadline != crate::Deadline::Named
                || new.authority.budget.deadline.is_some() && new.authority.budget.deadline != inherited =>
        {
            return Some(b"not made from recipe: deadline");
        }
        TemplateDeadline::Span(span)
            if new.deadline != crate::Deadline::Span(span)
                && !(new.deadline == crate::Deadline::Named && new.authority.budget.deadline.is_some()) =>
        {
            return Some(b"not made from recipe: deadline");
        }
        TemplateDeadline::Span(_) | TemplateDeadline::None | TemplateDeadline::Given => {}
    }
    match template.budget {
        TemplateBudget::Amount(amount) if new.authority.budget.spend != amount => Some(b"not made from recipe: budget"),
        TemplateBudget::AsAllowed { cap: Some(cap) } if new.authority.budget.spend > cap => {
            Some(b"not made from recipe: budget")
        }
        TemplateBudget::Amount(_) | TemplateBudget::AsAllowed { .. } | TemplateBudget::Given => None,
    }
}

fn contract_matches(recipe: &Recipe, contract: &Contract) -> bool {
    let template = &recipe.template.contract;
    if contract == template {
        return true;
    }
    let (connector, kind, words, choices) = match contract {
        Contract::Change { connector, kind, words, choices } => (connector, kind, words, choices),
        Contract::Approval { .. } | Contract::Job { .. } | Contract::Report { .. } | Contract::Verdict { .. } => {
            return false;
        }
    };
    match template {
        Contract::Change { connector: expected, kind: _, words: bound, choices: offered } => {
            connector == expected && words == bound && choices == offered && recipe.kinds.contains(kind)
        }
        Contract::Approval { .. } | Contract::Job { .. } | Contract::Report { .. } | Contract::Verdict { .. } => false,
    }
}

fn denied(recipes: Option<&Recipes>, from: Option<&[u8]>, asked: Option<&[u8]>, why: &[u8]) -> Box<[u8]> {
    concat(&[
        b"Work ",
        cap(match recipes {
            Some(recipes) => Some(recipes.name.as_ref()),
            None => None,
        }),
        b", creator recipe ",
        cap(from),
        b", requested recipe ",
        cap(asked),
        b": ",
        why,
    ])
}

fn cap(name: Option<&[u8]>) -> &[u8] {
    let Some(name) = name else { return b"(none)" };
    let name = name.get(..usize_of(NAME_BYTES)).unwrap_or(name);
    if skein_lib::bytes::is_utf8(name) { name } else { b"(invalid name)" }
}

fn wake_valid(policy: Option<&crate::WakePolicy>) -> bool {
    match policy {
        Some(policy) => crate::wake_valid(policy),
        None => true,
    }
}

pub(crate) fn record_made(limits: &Limits, parent: &mut TaskRecord, batch: &[New]) {
    if parent.work == 0 {
        return;
    }
    let mut counts = List::with_capacity(limits.tree_tasks.min(COUNTS));
    for entry in &parent.recipe_counts {
        counts.push(entry.clone()).expect("kept recipe counts fit");
    }
    for member in batch {
        if member.recipes.is_some() {
            continue;
        }
        let Some(recipe) = member.recipe.as_deref() else { continue };
        let mut found = false;
        for at in 0..counts.len() {
            let entry = counts.get_mut(at).expect("kept recipe count");
            if entry.recipe.as_ref() == recipe {
                entry.made = entry.made.checked_add(1).expect("lifetime tree bound");
                found = true;
                break;
            }
        }
        if !found {
            counts.push(RecipeCount { recipe: Box::from(recipe), made: 1 }).expect("lifetime tree bound");
        }
    }
    parent.recipe_counts = counts.into_boxed();
}

pub(crate) fn make(
    domain: &mut Domain,
    root: u64,
    project: u32,
    charters: u64,
    start: RecipeName,
    recipes: Box<Recipes>,
    out: &mut Queue<Request>,
) {
    let row = WorkRecord { root, project, charters, start, recipes };
    crate::project_charters::retain(domain, project, charters);
    out.push(Request::Save { record: crate::Stored::Work(Box::new(row.clone())) });
    assert!(domain.works.insert(root, row).expect("one work per live task at most").is_none(), "fresh work root");
}

pub(crate) fn end(domain: &mut Domain, row: &mut TaskRecord, out: &mut Queue<Request>) {
    if row.work == 0 {
        return;
    }
    if row.work == row.number {
        let work = domain.works.get(&row.work).expect("ending root holds its work");
        row.kept_recipes = Some(Box::new(work.recipes.names()));
    }
    if member_lives(domain, row.work, row.number) {
        return;
    }
    let work = domain.works.remove(&row.work).expect("last member holds its work");
    crate::project_charters::forget(domain, work.project, work.charters, out);
    out.push(Request::Erase { key: crate::Key::Work(work.root) });
}

pub(crate) fn restore(domain: &mut Domain, limits: &Limits, row: WorkRecord) -> Result<(), crate::RestoreCause> {
    // A stored definition keeps its former nonempty report bound; new members still pass batch admission.
    if row.root == 0
        || valid_recipes_at(limits, &row.recipes, 1).is_err()
        || row.recipes.named(&row.start).is_none()
        || domain.works.contains_key(&row.root)
    {
        return Err(crate::RestoreCause::Accounting);
    }
    let (project, charters) = (row.project, row.charters);
    if domain.works.insert(row.root, row).is_err() {
        return Err(crate::RestoreCause::Accounting);
    }
    crate::project_charters::retain(domain, project, charters);
    Ok(())
}

pub(crate) fn member_lives(domain: &Domain, work: u64, except: u64) -> bool {
    for (&number, _) in &domain.names {
        if number != except && record(domain, number).expect("live name").work == work {
            return true;
        }
    }
    false
}

/// Validate memberships, not requester edges: a member may have been moved.
pub(crate) fn linked(domain: &Domain, limits: &Limits, row: &TaskRecord) -> bool {
    if row.work == 0 {
        return row.recipe.is_none() && row.recipe_counts.is_empty();
    }
    let Some(work) = domain.works.get(&row.work) else { return false };
    if work.project != row.project || row.recurring().is_some() {
        return false;
    }
    if row.work == row.number && row.recipe.as_deref() != Some(work.start.as_ref()) {
        return false;
    }
    if let Some(name) = row.recipe.as_deref()
        && work.recipes.named(name).is_none()
    {
        return false;
    }
    check_counts(limits, row)
}

fn check_counts(limits: &Limits, row: &TaskRecord) -> bool {
    if row.recipe_counts.len() > usize_of(limits.tree_tasks.min(COUNTS)) {
        return false;
    }
    let mut total = 0_u64;
    for (at, count) in row.recipe_counts.iter().enumerate() {
        if count.made == 0 || !is_name(&count.recipe) {
            return false;
        }
        for prior in row.recipe_counts.iter().take(at) {
            if prior.recipe == count.recipe {
                return false;
            }
        }
        total = total.saturating_add(u64::from(count.made));
    }
    total < u64::from(row.made)
}
