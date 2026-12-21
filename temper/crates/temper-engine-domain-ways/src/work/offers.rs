//! Select from the project's home `.temper/` in force.
use super::{OfferedWorkWay, Refusal, WorkWays, WorkWaysState, bounded_text};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::ProjectCharters;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Decimal, List, bytes};
use temper_engine_domain_forge_vocabulary as forge;
use temper_protocol_temper_dir::{self as method, AgentCharter, Recipe, Way, WaysToml};

pub const WAYS_TOML: &[u8] = b".temper/ways.toml";
const STOCK: &[u8] = concat!("stock at temper-engine ", env!("CARGO_PKG_VERSION")).as_bytes();

#[derive(Debug)]
pub enum Catalog<'a> {
    Own { ways: Box<WaysToml>, row: &'a forge::DotTemperRevision, source: Box<[u8]> },
    Stock,
}

pub fn catalog<'a>(home: Option<&forge::Repository>, in_force: forge::InForce<'a>) -> Result<Catalog<'a>, Refusal> {
    let Some(home) = home else { return Ok(Catalog::Stock) };
    let row = match in_force {
        forge::InForce::Unread => return Err(Refusal::Unread),
        forge::InForce::Revision(row) => row,
        forge::InForce::Stock(_) => return Ok(Catalog::Stock),
    };
    let Some(file) = file(row, WAYS_TOML) else { return Ok(Catalog::Stock) };
    let ways = match method::read_ways_toml(&file.bytes) {
        Ok(ways) => ways,
        Err(faults) => return Err(damaged(row.number, &faults)),
    };
    let source = source(home, row.commit.as_ref().expect("good read"));
    Ok(Catalog::Own { ways: Box::new(ways), row, source })
}

/// Read the offered ways in catalogue order, without the chat recipe.
pub fn read_offered(catalog: &Catalog<'_>) -> Result<Box<[Way]>, Refusal> {
    let names = names(catalog);
    let mut offered = List::with_capacity(u32::try_from(names.len()).expect("bounded catalogue"));
    for name in &names {
        offered.push(read_way(catalog, name)?).expect("one way per offered name");
    }
    Ok(offered.into_boxed())
}

/// The offered ways that take a chat's delivery.
pub fn exits(catalog: &Catalog<'_>) -> Result<Box<[method::Exit]>, Refusal> {
    Ok(method::exits(&read_offered(catalog)?))
}

/// Project the offered catalogue's exits into a readable copy.
#[must_use]
pub fn exit_views(catalog: &Catalog<'_>) -> Box<[forge::CopyExitView]> {
    let Ok(exits) = exits(catalog) else { return Box::default() };
    exit_views_from(exits)
}

/// Give parsed chat exits the copy's vocabulary.
#[must_use]
pub fn exit_views_from(exits: Box<[method::Exit]>) -> Box<[forge::CopyExitView]> {
    let mut view = List::with_capacity(u32::try_from(exits.len()).expect("bounded exits"));
    for exit in exits {
        view.push(forge::CopyExitView {
            name: exit.name,
            kind: exit_kind_view(exit.kind),
            headline: exit.headline,
            line: exit.line,
            takes: exit_takes_view(&exit.takes),
        })
        .expect("one row per exit");
    }
    view.into_boxed()
}

#[must_use]
pub const fn exit_kind_view(kind: method::ExitKind) -> forge::CopyExitKind {
    match kind {
        method::ExitKind::Landing => forge::CopyExitKind::Landing,
        method::ExitKind::Delegate => forge::CopyExitKind::Delegate,
    }
}

#[must_use]
pub fn exit_takes_view(takes: &[method::Take]) -> Box<[forge::CopyExitTake]> {
    let mut view = List::with_capacity(u32::try_from(takes.len()).expect("bounded takes"));
    for take in takes {
        let take = match take {
            method::Take::Diff => forge::CopyExitTake::Diff,
            method::Take::Branch => forge::CopyExitTake::Branch,
            method::Take::Words => forge::CopyExitTake::Words,
            method::Take::Documents => forge::CopyExitTake::Documents,
        };
        view.push(take).expect("one entry per input");
    }
    view.into_boxed()
}

pub fn select(project: &[u8], catalog: &Catalog<'_>, wanted: Option<&[u8]>) -> Result<Way, Refusal> {
    match wanted {
        Some(name) => named(project, catalog, name),
        None => match default(catalog)? {
            Some(way) => Ok(way),
            None => Err(offer_refusal(b"no default way", project, &names(catalog))),
        },
    }
}

/// The project's landing exit, the first landing exit in `offer` order.
pub fn landing_exit(catalog: &Catalog<'_>) -> Result<Option<Way>, Refusal> {
    for name in names(catalog) {
        let way = read_way(catalog, &name)?;
        if is_landing_exit(&way) {
            return Ok(Some(way));
        }
    }
    Ok(None)
}

pub fn select_direct(project: &[u8], catalog: &Catalog<'_>, wanted: Option<&[u8]>, from: bool) -> Result<Way, Refusal> {
    if wanted.is_none() && from {
        return match landing_exit(catalog)? {
            Some(way) => Ok(way),
            None => Err(Refusal::Words(bytes::concat(&[project, b" offers no way that lands code you hand in"]))),
        };
    }
    select(project, catalog, wanted)
}

/// Check a direct start's code input against the selected way, not its executor.
pub fn check_direct_start(way: &Way, from: bool) -> Result<(), Refusal> {
    let why: &[u8] = if !from && is_landing_exit(way) {
        b"` lands code you hand in: give --from BRANCH"
    } else if from && !takes_diff(way) && !way.takes.contains(&method::Take::Branch) {
        b"` takes no code: leave out --from"
    } else {
        return check_conversation(way);
    };
    Err(Refusal::Words(bytes::concat(&[b"way `", &way.name, why])))
}

/// Select the offered start of a follow, excluding landing exits.
/// # Errors
/// The way is not offered or it does not start with a change.
pub fn follow_change(project: &[u8], catalog: &Catalog<'_>, name: Option<&[u8]>) -> Result<Way, Refusal> {
    let way = select_follow(project, catalog, name)?;
    let executor = start_executor(start_recipe(&way));
    if executor != StartExecutor::Change {
        return Err(Refusal::Words(bytes::concat(&[
            b"way `",
            &way.name,
            b"` starts with ",
            executor.subject(),
            b"; a follow's changes start a way whose start is a change",
        ])));
    }
    check_words_start(&way)?;
    Ok(way)
}

fn select_follow(project: &[u8], catalog: &Catalog<'_>, name: Option<&[u8]>) -> Result<Way, Refusal> {
    let result = select(project, catalog, name);
    // A follow, like an ordinary default start, supplies no diff.
    if let Some(name) = name
        && let Err(Refusal::Words(_)) = &result
    {
        let listed = follow_start_names(catalog)?;
        return Err(Refusal::Words(bytes::concat(&[
            b"way `",
            name,
            b"` isn't offered in ",
            project,
            b"; it offers ",
            &listed,
        ])));
    }
    result
}

/// Read the alternatives a follow can select; a fault in an offered way is a refusal.
fn follow_start_names(catalog: &Catalog<'_>) -> Result<Box<[u8]>, Refusal> {
    let offered = read_offered(catalog)?;
    let mut names: List<&[u8]> = List::uncapped();
    for way in &offered {
        if !is_landing_exit(way) {
            if !names.is_empty() {
                names.push(b", ").expect("separator per offered way");
            }
            names.push(&way.name).expect("one name per offered way");
        }
    }
    if names.is_empty() {
        return Ok(b"none".as_slice().into());
    }
    Ok(bytes::concat(names.as_slice()))
}

/// The named way at this revision, also used to move an already running work.
pub fn named(project: &[u8], catalog: &Catalog<'_>, wanted: &[u8]) -> Result<Way, Refusal> {
    let names = names(catalog);
    for name in &names {
        if name.as_ref() == wanted {
            return read_way(catalog, wanted);
        }
    }
    let what = bytes::concat(&[b"way `", wanted, b"` isn't offered"]);
    Err(offer_refusal(&what, project, &names))
}

pub fn check_words_start(way: &Way) -> Result<(), Refusal> {
    if is_landing_exit(way) {
        return Err(Refusal::Words(bytes::concat(&[
            b"way `",
            &way.name,
            b"` takes a diff; this start supplies no code",
        ])));
    }
    check_conversation(way)
}

fn check_conversation(way: &Way) -> Result<(), Refusal> {
    let recipe = start_recipe(way);
    if let method::Executor::Agent { .. } = recipe.executor
        && recipe.conversation == Some(true)
    {
        return Err(Refusal::Words(bytes::concat(&[
            b"way `",
            &way.name,
            b"` starts with an agent in a conversation; only a chat holds one",
        ])));
    }
    Ok(())
}

/// The chat starts independently of the offered ways.
pub fn select_chat(project: &[u8], catalog: &Catalog<'_>) -> Result<Recipe, Refusal> {
    Ok(match catalog {
        Catalog::Own { ways, row, .. } => {
            if let method::Executor::Agent { charter: AgentCharter::Named(name), .. } = &ways.chat.executor
                && name.as_ref() == b"chat"
                && file(row, b".temper/charters/chat.md").is_none()
            {
                return Err(Refusal::Words(bytes::concat(&[
                    project,
                    b"'s ways hold no chat charter: .temper/charters/chat.md; temper ctl charter copy chat writes the stock's",
                ])));
            }
            ways.chat.clone()
        }
        Catalog::Stock => method::stock_chat(),
    })
}

/// A delivery must name one of the chat's current exits.
pub fn select_delivery_exit(catalog: &Catalog<'_>, wanted: Option<&[u8]>) -> Result<Way, Refusal> {
    if let Some(wanted) = wanted {
        return select_exit(catalog, wanted);
    }
    let mut names = List::uncapped();
    for exit in exits(catalog)? {
        names.push(exit.name).expect("one name per exit");
    }
    Err(Refusal::Words(bytes::concat(&[b"deliver: name a way: ", &list_names(names.as_slice())])))
}

/// The named exit of this chat.
pub fn select_exit(catalog: &Catalog<'_>, wanted: &[u8]) -> Result<Way, Refusal> {
    let mut exits = List::uncapped();
    for name in names(catalog) {
        let way = read_way(catalog, &name)?;
        if method::exit_kind(&way).is_some() {
            if wanted == way.name.as_ref() {
                return Ok(way);
            }
            exits.push(name).expect("at most one exit per offered way");
        }
    }
    let mut parts = List::uncapped();
    for part in [b"way `".as_slice(), wanted, b"` isn't one of this chat's exits; its exits: "] {
        parts.push(part).expect("the refusal grows with the list of exits");
    }
    if exits.is_empty() {
        parts.push(b"none").expect("the empty list is named");
    }
    for (index, name) in exits.as_slice().iter().enumerate() {
        if index != 0 {
            parts.push(b", ").expect("one separator per additional exit");
        }
        parts.push(name).expect("one name per exit");
    }
    Err(Refusal::Words(bytes::concat(parts.as_slice())))
}

fn offer_refusal(what: &[u8], project: &[u8], names: &[method::Name]) -> Refusal {
    Refusal::Words(bytes::concat(&[what, b" in ", project, b"; it offers ", &list_names(names)]))
}

/// List ways in catalogue or grant order.
#[must_use]
pub fn list_names(names: &[method::Name]) -> Box<[u8]> {
    if names.is_empty() {
        return b"none".as_slice().into();
    }
    let mut pieces: List<&[u8]> = List::uncapped();
    for name in names {
        if !pieces.is_empty() {
            pieces.push(b", ").expect("one separator per name");
        }
        pieces.push(name).expect("offered names");
    }
    bytes::concat(pieces.as_slice())
}

/// List ways for a words-only start, or the whole offer if all are landing exits.
#[must_use]
pub fn start_names(catalog: &Catalog<'_>) -> Box<[u8]> {
    let offered = names(catalog);
    let mut starts = List::with_capacity(u32::try_from(offered.len()).expect("bounded catalogue"));
    for name in &offered {
        match read_way(catalog, name) {
            Ok(way) if is_landing_exit(&way) => {}
            Ok(_) | Err(_) => starts.push(name.clone()).expect("at most one start per offered name"),
        }
    }
    if starts.is_empty() { list_names(&offered) } else { list_names(starts.as_slice()) }
}

#[must_use]
pub fn offerings(
    catalog: Result<Catalog<'_>, Refusal>,
    refused: Option<Box<[u8]>>,
    limit: usize,
    set: Option<&ProjectCharters>,
    charters: super::models::View<'_>,
    models: &[jig_domain_core_vocabulary::Model],
) -> WorkWays {
    let catalog = match catalog {
        Ok(catalog) => catalog,
        Err(why) => return unread(refused, why, limit),
    };
    let state = match &catalog {
        Catalog::Stock => WorkWaysState::Stock,
        Catalog::Own { row, source, .. } => WorkWaysState::Own { revision: row.number, source: source.clone() },
    };
    let bindings = match &catalog {
        Catalog::Stock => PreviewCharters::Stock,
        Catalog::Own { .. } => PreviewCharters::Own(set),
    };
    let names = names(&catalog);
    let mut choice = DefaultWay::new(&catalog);
    let mut offered = List::with_capacity(u32::try_from(names.len()).expect("the revision bounds offered ways"));
    for name in names {
        let way = match read_way(&catalog, &name) {
            Ok(way) => way,
            Err(why) => return unread(refused, why, limit),
        };
        let marked = choice.take(&way);
        let ignored = ignored_recipes(charters, models, bindings, &name, &way.tasks);
        let recipe = start_recipe(&way);
        let start = Some(start_executor(recipe).name().into());
        let mut inputs = List::with_capacity(3);
        for &input in start_inputs(recipe) {
            inputs.push(input.into()).expect("at most two recipe controls");
        }
        if way.takes.contains(&method::Take::Branch) || takes_diff(&way) {
            inputs.push(b"from".as_slice().into()).expect("room for the source control");
        }
        offered
            .push(OfferedWorkWay {
                name,
                start,
                inputs: inputs.into_boxed(),
                takes: exit_takes_view(&way.takes),
                headline: way.headline,
                line: way.line,
                default: marked,
                ignored,
            })
            .expect("one entry per offer");
    }
    let ignored = match catalog {
        Catalog::Own { ways, .. } => ignored_recipes(charters, models, bindings, WAYS_TOML, &ways.tasks),
        Catalog::Stock => Box::new([]),
    };
    WorkWays { state, refused: refused_line(refused, limit), offered: offered.into_boxed(), ignored }
}

#[derive(Clone, Copy)]
enum PreviewCharters<'a> {
    Stock,
    Own(Option<&'a ProjectCharters>),
}

fn ignored_recipes(
    charters: super::models::View<'_>,
    models: &[jig_domain_core_vocabulary::Model],
    bindings: PreviewCharters<'_>,
    way: &[u8],
    recipes: &[Recipe],
) -> Box<[Box<[u8]>]> {
    const LINES: u32 = 8;
    let mut lines = List::with_capacity(LINES);
    for recipe in recipes {
        let method::Executor::Agent { charter, llm: Some(llm), .. } = &recipe.executor else { continue };
        let Some(name) = settings_name(bindings, way, &recipe.name, charter) else { continue };
        let Some(settings) = charters.named(name) else { continue };
        let (_, parts) = super::models::recipe_choice(models, settings, tasks::Models::All, llm);
        if !parts.is_empty() {
            lines.push(ignored_line(&recipe.name, &parts)).expect("room for a recipe's ignored line");
            if lines.len() == LINES {
                break;
            }
        }
    }
    lines.into_boxed()
}

fn settings_name<'a>(
    charters: PreviewCharters<'a>,
    way: &[u8],
    recipe: &[u8],
    charter: &'a AgentCharter,
) -> Option<&'a [u8]> {
    match charters {
        PreviewCharters::Stock => match charter {
            AgentCharter::Named(name) => Some(name),
            AgentCharter::Composed { .. } => None,
        },
        PreviewCharters::Own(set) => {
            let set = set?;
            match charter {
                AgentCharter::Named(name) => {
                    for charter in &set.charters {
                        if charter.name == *name {
                            return Some(&charter.settings);
                        }
                    }
                    None
                }
                AgentCharter::Composed { .. } => Some(&set.composed_named(way, recipe)?.settings),
            }
        }
    }
}

fn ignored_line(recipe: &[u8], parts: &[Box<[u8]>]) -> Box<[u8]> {
    const LINE_BYTES: usize = 480;
    const CUT: &[u8] = "…".as_bytes();
    let mut pieces: List<&[u8]> = List::uncapped();
    pieces.push(recipe).expect("the recipe name");
    let mut separator = b": ";
    for part in parts {
        pieces.push(separator).expect("one separator per part");
        pieces.push(part).expect("one text per part");
        separator = b"; ";
    }
    let line = bytes::concat(pieces.as_slice());
    if line.len() > LINE_BYTES {
        bytes::concat(&[bytes::utf8_prefix(&line, LINE_BYTES.saturating_sub(CUT.len())), CUT])
    } else {
        line
    }
}

fn unread(refused: Option<Box<[u8]>>, why: Refusal, limit: usize) -> WorkWays {
    // A stored refusal is the last read's words; don't replace it with a build's diagnostic.
    let refused = if refused.is_none()
        && let Refusal::Damaged { fault, .. } = why
    {
        Some(fault_words(&fault))
    } else {
        refused
    };
    WorkWays {
        state: WorkWaysState::Unread,
        refused: refused_line(refused, limit),
        offered: Box::new([]),
        ignored: Box::new([]),
    }
}

#[expect(clippy::manual_map, reason = "step code bounds the optional refusal without a closure")]
fn refused_line(refused: Option<Box<[u8]>>, limit: usize) -> Option<Box<[u8]>> {
    match refused {
        Some(words) => Some(bounded_text(words, limit)),
        None => None,
    }
}

struct DefaultWay<'a> {
    written: Option<&'a [u8]>,
    chosen: bool,
}

impl<'a> DefaultWay<'a> {
    fn new(catalog: &'a Catalog<'_>) -> Self {
        let written = match catalog {
            Catalog::Own { ways, .. } => ways.default.as_deref(),
            Catalog::Stock => None,
        };
        Self { written, chosen: false }
    }

    fn take(&mut self, way: &Way) -> bool {
        if self.chosen || is_landing_exit(way) {
            return false;
        }
        if let Some(name) = self.written
            && name != way.name.as_ref()
        {
            return false;
        }
        self.chosen = true;
        true
    }
}

/// The catalogue's named default, or the first offered way that isn't a landing exit.
pub fn default(catalog: &Catalog<'_>) -> Result<Option<Way>, Refusal> {
    let mut choice = DefaultWay::new(catalog);
    if let Some(name) = choice.written {
        let way = read_way(catalog, name)?;
        return if choice.take(&way) { Ok(Some(way)) } else { Ok(None) };
    }
    for name in names(catalog) {
        let way = read_way(catalog, &name)?;
        if choice.take(&way) {
            return Ok(Some(way));
        }
    }
    Ok(None)
}

/// The first eligible way in a role's grant, not in project order.
pub fn granted(catalog: &Catalog<'_>, grant: &[method::Name]) -> Result<Option<Way>, Refusal> {
    let offered = names(catalog);
    for name in grant {
        if let Some(way) = granted_way(catalog, &offered, name)? {
            return Ok(Some(way));
        }
    }
    Ok(None)
}

/// One granted way, if offered and not a landing exit.
pub fn granted_way(
    catalog: &Catalog<'_>,
    offered: &[method::Name],
    name: &method::Name,
) -> Result<Option<Way>, Refusal> {
    if !offered.contains(name) {
        return Ok(None);
    }
    let way = read_way(catalog, name)?;
    if is_landing_exit(&way) { Ok(None) } else { Ok(Some(way)) }
}

fn is_landing_exit(way: &Way) -> bool {
    method::exit_kind(way) == Some(method::ExitKind::Landing)
}

fn takes_diff(way: &Way) -> bool {
    way.takes.contains(&method::Take::Diff)
}

#[must_use]
pub fn names(catalog: &Catalog<'_>) -> Box<[Box<[u8]>]> {
    match catalog {
        Catalog::Own { ways, .. } => ways.offer.clone(),
        Catalog::Stock => {
            let stock = method::stock_ways();
            let mut names = List::with_capacity(u32::try_from(stock.len()).expect("stock ways count"));
            for way in stock {
                names.push(way.name.into()).expect("one name per stock way");
            }
            names.into_boxed()
        }
    }
}

#[must_use]
pub fn start_recipe(way: &Way) -> &Recipe {
    for recipe in &way.tasks {
        if recipe.name == way.start {
            return recipe;
        }
    }
    unreachable!("the way reader checks the start's recipe")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartExecutor {
    Agent,
    Change,
    Gathering,
    Person,
}

impl StartExecutor {
    #[must_use]
    pub const fn name(self) -> &'static [u8] {
        match self {
            Self::Agent => b"agent",
            Self::Change => b"change",
            Self::Gathering => b"gathering",
            Self::Person => b"person",
        }
    }

    #[must_use]
    pub const fn subject(self) -> &'static [u8] {
        match self {
            Self::Agent => b"an agent",
            Self::Change => b"a change",
            Self::Gathering => b"a gathering",
            Self::Person => b"a person",
        }
    }
}

#[must_use]
pub const fn start_executor(recipe: &Recipe) -> StartExecutor {
    match recipe.executor {
        method::Executor::Agent { .. } => StartExecutor::Agent,
        method::Executor::Change => StartExecutor::Change,
        method::Executor::Gathering => StartExecutor::Gathering,
        method::Executor::Person => StartExecutor::Person,
    }
}

/// A way's start inputs in terminal and brief order.
#[must_use]
pub fn start_inputs(recipe: &Recipe) -> &'static [&'static [u8]] {
    let executor = start_executor(recipe);
    let change = executor == StartExecutor::Change;
    let repository = change || recipe.holds == Some(method::Holding::Branch);
    let priority = change || executor == StartExecutor::Gathering || recipe.is_tracked();
    match (repository, priority) {
        (true, true) => &[b"repository", b"priority"],
        (true, false) => &[b"repository"],
        (false, true) => &[b"priority"],
        (false, false) => &[],
    }
}

/// A resolved recipe's executor, in the same words as its way file.
#[must_use]
pub fn recipe_executor(recipe: &tasks::Recipe, forge: u16, change_code: u32) -> StartExecutor {
    match recipe.template.executor {
        tasks::RecipeExecutor::Agent(_) => StartExecutor::Agent,
        tasks::RecipeExecutor::Procedure { connector, code } if connector == forge && code == change_code => {
            StartExecutor::Change
        }
        tasks::RecipeExecutor::Procedure {
            connector: jig_domain_core_vocabulary::RECURRING,
            code: jig_domain_core_vocabulary::GATHERING,
        } => StartExecutor::Gathering,
        tasks::RecipeExecutor::Person(_) => StartExecutor::Person,
        tasks::RecipeExecutor::Procedure { .. } => unreachable!("temper resolves recipes to one of four executors"),
    }
}

fn read_way(catalog: &Catalog<'_>, name: &[u8]) -> Result<Way, Refusal> {
    match catalog {
        Catalog::Own { row, .. } => {
            let path = bytes::concat(&[b".temper/ways/", name, b".toml"]);
            let Some(file) = file(row, &path) else {
                return Err(Refusal::Damaged {
                    revision: row.number,
                    fault: method::Fault { path, line: 0, why: b"missing from revision".as_slice().into() },
                });
            };
            match method::read_way(name, &file.bytes) {
                Ok(way) => Ok(way),
                Err(faults) => Err(damaged(row.number, &faults)),
            }
        }
        Catalog::Stock => {
            for way in method::stock_ways() {
                if way.name == name {
                    return Ok(method::read_way(name, way.text).expect("the built-in ways read"));
                }
            }
            unreachable!("the selected stock way is offered")
        }
    }
}

/// What resolution retains from the selected catalog, after the revision view is released.
#[derive(Debug)]
pub struct Origin {
    pub revision: u64,
    pub source: Box<[u8]>,
    pub ways: Option<Box<WaysToml>>,
}

impl Catalog<'_> {
    #[must_use]
    pub fn origin(self) -> Origin {
        match self {
            Self::Own { ways, row, source } => Origin { revision: row.number, source, ways: Some(ways) },
            Self::Stock => Origin { revision: 0, source: STOCK.into(), ways: None },
        }
    }
}

#[expect(clippy::manual_find, reason = "step code scans files without a closure")]
#[must_use]
pub fn file<'a>(row: &'a forge::DotTemperRevision, path: &[u8]) -> Option<&'a forge::DotTemperFile> {
    for file in &row.files {
        if file.path.as_ref() == path {
            return Some(file);
        }
    }
    None
}

fn damaged(revision: u64, faults: &[method::Fault]) -> Refusal {
    let first = faults.first().expect("the way reader reported a fault");
    let fault = method::Fault { path: first.path.clone(), line: first.line, why: first.why.clone() };
    Refusal::Damaged { revision, fault }
}

#[must_use]
pub fn fault_words(fault: &method::Fault) -> Box<[u8]> {
    let line = Decimal::of(u64::from(fault.line));
    bytes::concat(&[&fault.path, b":", line.as_bytes(), b": ", &fault.why])
}

#[must_use]
pub fn source(home: &forge::Repository, commit: &[u8; 32]) -> Box<[u8]> {
    let digits = forge::commit_text(commit);
    let prefix = digits.get(..12).expect("a commit has at least twelve hex digits");
    bytes::concat(&[&forge::routing::repository_name(home), b" at ", prefix])
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "tests build fixtures and compare texts with iterators, strings and vectors"
)]
mod tests {
    use super::{
        Catalog, Refusal, WaysToml, check_direct_start, default, exit_views, follow_change, granted, ignored_line,
        method, offerings, select, select_chat, select_delivery_exit, select_direct, start_names,
    };
    use alloc::boxed::Box;
    use temper_engine_domain_forge_vocabulary::{CopyExitTake, DotTemperFile, DotTemperRevision};

    fn revision(files: Box<[DotTemperFile]>) -> DotTemperRevision {
        DotTemperRevision {
            project: 1,
            method: true,
            delivery_hook: false,
            number: 1,
            home: skein_forge::api::Repository { forge: 1, repository: 1 },
            commit: None,
            files,
            roles: Box::default(),
            observed: 0,
            refused: None,
        }
    }

    const PERSON: &[u8] = b"headline = 'Fix'\nstart = 'fix'\n[tasks.fix]\nexecutor = 'person'\n";

    #[test]
    fn the_catalogue_reports_source_controls_after_recipe_controls() {
        let branch = b"headline = 'Build'\nline = 'Build it.'\nstart = 'build'\ntakes = ['documents', 'branch', 'words']\n[tasks.build]\nexecutor = { agent = 'implementer' }\nholds = ['branch']\n";
        let row = revision(Box::new([
            DotTemperFile { path: b".temper/ways/land.toml".as_slice().into(), bytes: method::STOCK_LAND.text.into() },
            DotTemperFile { path: b".temper/ways/build.toml".as_slice().into(), bytes: branch.as_slice().into() },
            DotTemperFile { path: b".temper/ways/fix.toml".as_slice().into(), bytes: PERSON.into() },
        ]));
        let ways = Box::new(method::read_ways_toml(b"offer = ['land','build','fix']\n").expect("valid catalogue"));
        let catalog = Catalog::Own { ways, row: &row, source: Box::default() };
        let read = offerings(Ok(catalog), None, 1024, None, super::super::models::View::EMPTY, &[]);
        let [land, build, fix] = read.offered.as_ref() else { panic!("the three offered ways: {read:?}") };
        for (offered, executor, takes, controls) in [
            (
                land,
                b"change".as_slice(),
                [CopyExitTake::Diff].as_slice(),
                [b"repository".as_slice(), b"priority", b"from"].as_slice(),
            ),
            (
                build,
                b"agent".as_slice(),
                [CopyExitTake::Documents, CopyExitTake::Branch, CopyExitTake::Words].as_slice(),
                [b"repository".as_slice(), b"priority", b"from"].as_slice(),
            ),
            (fix, b"person".as_slice(), [].as_slice(), [].as_slice()),
        ] {
            assert_eq!(offered.start.as_deref(), Some(executor));
            assert_eq!(offered.default, offered.name.as_ref() == b"build", "the way an unnamed start takes is marked");
            assert_eq!(offered.takes.as_ref(), takes);
            assert_eq!(offered.inputs.len(), controls.len());
            for (input, control) in offered.inputs.iter().zip(controls) {
                assert_eq!(input.as_ref(), *control);
            }
        }
        assert_eq!(
            (build.headline.as_ref(), build.line.as_deref()),
            (b"Build".as_slice(), Some(b"Build it.".as_slice()))
        );
        assert_eq!((fix.headline.as_ref(), fix.line.as_deref()), (b"Fix".as_slice(), None));
    }

    #[test]
    fn the_catalogue_defaults_only_to_ways_without_diff() {
        let row = revision(Box::new([
            DotTemperFile { path: b".temper/ways/land.toml".as_slice().into(), bytes: method::STOCK_LAND.text.into() },
            DotTemperFile { path: b".temper/ways/ship.toml".as_slice().into(), bytes: method::STOCK_LAND.text.into() },
            DotTemperFile { path: b".temper/ways/fix.toml".as_slice().into(), bytes: PERSON.into() },
            DotTemperFile { path: b".temper/ways/build.toml".as_slice().into(), bytes: PERSON.into() },
        ]));
        for (text, expected) in [
            (b"offer = ['land','ship','fix','build']\ndefault = 'build'\n".as_slice(), Some(b"build".as_slice())),
            (b"offer = ['land','ship','fix','build']\n", Some(b"fix".as_slice())),
            (b"offer = ['land','ship','fix','build']\ndefault = 'ship'\n", None),
            (b"offer = ['land','ship']\n", None),
        ] {
            let ways = Box::new(method::read_ways_toml(text).expect("valid catalogue"));
            let catalog = Catalog::Own { ways, row: &row, source: Box::default() };
            let selected = default(&catalog).expect("valid ways");
            match selected {
                Some(way) => assert_eq!(Some(way.name.as_ref()), expected, "{text:?}"),
                None => assert_eq!(None, expected, "{text:?}"),
            }
        }
    }

    #[test]
    fn a_start_lists_the_ways_but_the_landing_exits_unless_all_are() {
        const GOAL: &[u8] = b"headline = 'Build on the change'\nstart = 'goal'\ntakes = ['diff', 'words', 'documents']\n[tasks.goal]\nexecutor = { agent = 'careful' }\ntracked = true\n";
        let row = revision(Box::new([
            DotTemperFile { path: b".temper/ways/land.toml".as_slice().into(), bytes: method::STOCK_LAND.text.into() },
            DotTemperFile { path: b".temper/ways/goal.toml".as_slice().into(), bytes: GOAL.into() },
            DotTemperFile { path: b".temper/ways/milestone.toml".as_slice().into(), bytes: GOAL.into() },
        ]));
        // (what, the offer, the names a start lists)
        for (what, text, expected) in [
            (
                "the exits taking a diff beside a landing exit",
                b"offer = ['land','goal','milestone']\n".as_slice(),
                "goal, milestone",
            ),
            ("the offer's own order", b"offer = ['milestone','land','goal']\n", "milestone, goal"),
            ("a landing exit alone", b"offer = ['land']\n", "land"),
            ("a way whose file is missing", b"offer = ['land','absent']\n", "absent"),
        ] {
            let ways = Box::new(method::read_ways_toml(text).expect("valid catalogue"));
            let catalog = Catalog::Own { ways, row: &row, source: Box::default() };
            assert_eq!(String::from_utf8_lossy(&start_names(&catalog)), expected, "{what}");
        }
    }

    #[test]
    fn an_own_catalogue_names_its_repository_and_the_first_twelve_digits_of_its_commit() {
        let home = temper_engine_step_kit::project_charters::owned_repository(1);
        let name = temper_engine_domain_forge_vocabulary::routing::repository_name(&home);
        let expected = [name.as_ref(), b" at ".as_slice(), b"abababababab".as_slice()].concat();
        assert_eq!(super::source(&home, &[0xab; 32]).as_ref(), expected);
    }

    #[test]
    fn the_stock_default_is_change() {
        let selected = default(&Catalog::Stock).expect("stock catalogue reads").expect("stock offers a direct start");
        assert_eq!(selected.name.as_ref(), b"change");
    }

    #[test]
    fn a_follow_accepts_the_named_or_default_stock_change() {
        for name in [Some(b"change".as_slice()), None] {
            let way = follow_change(b"project 2", &Catalog::Stock, name).expect("stock change is offered");
            assert_eq!(way.name.as_ref(), b"change");
            assert_eq!(way.start.as_ref(), b"change");
        }
    }

    #[test]
    fn a_follow_refuses_unoffered_agent_landing_and_agent_default_ways() {
        const AGENT: &[u8] = b"way `goal` starts with an agent; a follow's changes start a way whose start is a change";
        const GOAL: &[u8] = b"headline = 'Investigate'\nstart = 'look'\n[tasks.look]\nexecutor = { agent = 'port' }\n";
        let words = |refusal: Result<method::Way, Refusal>| {
            let Err(Refusal::Words(words)) = refusal else { panic!("a refusal in words") };
            words
        };
        for (name, expected) in [
            (
                b"fast".as_slice(),
                b"way `fast` isn't offered in project 2; it offers change, goal, milestone".as_slice(),
            ),
            (b"goal", AGENT),
            (b"land", b"way `land` takes a diff; this start supplies no code"),
        ] {
            let refused = words(follow_change(b"project 2", &Catalog::Stock, Some(name)));
            assert_eq!(refused.as_ref(), expected);
        }
        let row = revision(Box::new([DotTemperFile {
            path: b".temper/ways/goal.toml".as_slice().into(),
            bytes: GOAL.into(),
        }]));
        let offered =
            Box::new(method::read_ways_toml(b"offer = ['goal']\ndefault = 'goal'\n").expect("valid catalogue"));
        let catalog = Catalog::Own { ways: offered, row: &row, source: Box::default() };
        for (name, expected) in
            [(None, AGENT), (Some(b"port".as_slice()), b"way `port` isn't offered in project 2; it offers goal")]
        {
            let refused = words(follow_change(b"project 2", &catalog, name));
            assert_eq!(refused.as_ref(), expected);
        }
    }

    const LAND_SHIP_FIX_BUILD: &[(&str, &[u8])] =
        &[("land", method::STOCK_LAND.text), ("ship", method::STOCK_LAND.text), ("fix", PERSON), ("build", PERSON)];

    fn catalogue(offer: &[u8]) -> (DotTemperRevision, Box<WaysToml>) {
        let files = LAND_SHIP_FIX_BUILD
            .iter()
            .map(|(name, bytes)| DotTemperFile {
                path: alloc::format!(".temper/ways/{name}.toml").into_bytes().into(),
                bytes: (*bytes).into(),
            })
            .collect();
        (revision(files), Box::new(method::read_ways_toml(offer).expect("valid catalogue")))
    }

    #[test]
    fn a_start_takes_the_named_way_the_default_or_the_first_non_landing_one() {
        let offer = b"offer = ['land','ship','fix','build']\n";
        let with_default = b"offer = ['land','ship','fix','build']\ndefault = 'build'\n";
        for (text, wanted, expected) in [
            (offer.as_slice(), Some(b"build".as_slice()), Some(b"build".as_slice())),
            (offer, Some(b"land"), Some(b"land")),
            (offer, None, Some(b"fix")),
            (with_default, None, Some(b"build")),
            (with_default, Some(b"fix"), Some(b"fix")),
            (offer, Some(b"unlisted"), None),
        ] {
            let (row, ways) = catalogue(text);
            let catalog = Catalog::Own { ways, row: &row, source: Box::default() };
            let chosen = select(b"project", &catalog, wanted).ok();
            assert_eq!(chosen.as_ref().map(|way| way.name.as_ref()), expected, "{wanted:?} in {text:?}");
        }
        let (row, ways) = catalogue(b"offer = ['land','ship']\n");
        let catalog = Catalog::Own { ways, row: &row, source: Box::default() };
        assert!(select(b"project", &catalog, None).is_err(), "landing exits alone leave no default");
    }

    #[test]
    fn a_start_refusal_names_the_project_and_its_offers() {
        let (row, ways) = catalogue(b"offer = ['land']\n");
        let catalog = Catalog::Own { ways, row: &row, source: Box::default() };
        for (wanted, expected) in [
            (None, "no default way in acme; it offers land"),
            (Some(b"fast".as_slice()), "way `fast` isn't offered in acme; it offers land"),
        ] {
            let Err(Refusal::Words(words)) = select(b"acme", &catalog, wanted) else { panic!("a refusal in words") };
            assert_eq!(words.as_ref(), expected.as_bytes());
        }
        let land = select(b"acme", &catalog, Some(b"land")).expect("land is offered");
        let Err(Refusal::Words(words)) = check_direct_start(&land, false) else { panic!("a refusal in words") };
        assert_eq!(words.as_ref(), b"way `land` lands code you hand in: give --from BRANCH");
    }

    #[test]
    fn an_unread_home_is_not_a_read_offer_without_the_named_way() {
        use super::forge::InForce;
        use temper_engine_step_kit::project_charters::owned_repository;

        const OFFER: &[u8] = b"offer = ['land', 'fix', 'build']\n";
        let (mut row, _) = catalogue(OFFER);
        let home = owned_repository(row.home.forge);
        row.project = home.project;
        row.commit = Some([1; 32]);
        let mut files = row.files.into_vec();
        files.push(DotTemperFile { path: b".temper/ways.toml".as_slice().into(), bytes: OFFER.into() });
        row.files = files.into_boxed_slice();
        let unread = super::catalog(Some(&home), InForce::Unread);
        let Err(Refusal::Unread) = unread else { panic!("a home still to be read: {unread:?}") };
        let catalog = super::catalog(Some(&home), InForce::Revision(&row)).expect("the home has a read offer");
        let Err(Refusal::Words(words)) = select_direct(b"acme", &catalog, Some(b"fast"), true) else {
            panic!("a read offer refuses a name it does not offer")
        };
        assert_eq!(words.as_ref(), b"way `fast` isn't offered in acme; it offers land, fix, build");
    }

    const GOAL_TAKING_DIFF: &[u8] = b"headline = 'Build on the change'\nstart = 'goal'\ntakes = ['diff', 'words', 'documents']\n[tasks.goal]\nexecutor = { agent = 'careful' }\ntracked = true\n";
    const MILESTONE_TAKING_DIFF: &[u8] = b"headline = 'Bring the pieces together'\nstart = 'milestone'\ntakes = ['diff', 'words', 'documents']\n[tasks.milestone]\nexecutor = 'gathering'\ngathers = 'goal'\n[tasks.goal]\nexecutor = { agent = 'careful' }\ntracked = true\n";

    /// A catalogue offering `offer`, over the landing exit, two delegate exits that take a diff, and a way that takes
    /// no code.
    fn diff_catalogue(offer: &[u8]) -> (DotTemperRevision, Box<WaysToml>) {
        let files = [
            ("land", method::STOCK_LAND.text),
            ("ship", method::STOCK_LAND.text),
            ("goal", GOAL_TAKING_DIFF),
            ("milestone", MILESTONE_TAKING_DIFF),
            ("fix", PERSON),
        ]
        .into_iter()
        .map(|(name, bytes)| DotTemperFile {
            path: alloc::format!(".temper/ways/{name}.toml").into_bytes().into(),
            bytes: bytes.into(),
        })
        .collect();
        (revision(files), Box::new(method::read_ways_toml(offer).expect("valid catalogue")))
    }

    #[test]
    fn a_direct_start_takes_its_way_by_the_code_it_is_handed() {
        let words = |refusal: Refusal| {
            let Refusal::Words(words) = refusal else { panic!("a refusal in words: {refusal:?}") };
            String::from_utf8_lossy(&words).into_owned()
        };
        let all = b"offer = ['goal', 'ship', 'land', 'milestone', 'fix']\n".as_slice();
        let ship_first = b"offer = ['ship', 'land']\n".as_slice();
        let landless = b"offer = ['goal', 'fix']\n".as_slice();
        let ships = b"offer = ['land', 'fix']\n".as_slice();
        let land_first = b"offer = ['land', 'ship']\n".as_slice();
        // The offer, the way a person named, whether they handed a branch in, and the way started or the refusal.
        for (offer, wanted, from, expected) in [
            // Handed in without a way, the first landing exit is taken, not a delegate exit taking a diff before it.
            (all, None, true, Ok("ship")),
            (ship_first, None, true, Ok("ship")),
            (land_first, None, true, Ok("land")),
            (b"offer = ['goal', 'land']\n".as_slice(), None, true, Ok("land")),
            // A way named takes its own place: the other landing exit is never a fall-through.
            (ship_first, Some(b"land".as_slice()), true, Ok("land")),
            (all, Some(b"goal".as_slice()), true, Ok("goal")),
            (all, Some(b"milestone".as_slice()), true, Ok("milestone")),
            // A delegate exit that takes a diff starts without code when named, and is no landing exit.
            (all, Some(b"goal".as_slice()), false, Ok("goal")),
            (all, Some(b"milestone".as_slice()), false, Ok("milestone")),
            // Source and way mismatches.
            (all, Some(b"land".as_slice()), false, Err("way `land` lands code you hand in: give --from BRANCH")),
            (all, Some(b"fix".as_slice()), true, Err("way `fix` takes no code: leave out --from")),
            (landless, None, true, Err("acme offers no way that lands code you hand in")),
            (ships, Some(b"fast".as_slice()), true, Err("way `fast` isn't offered in acme; it offers land, fix")),
            (
                all,
                Some(b"fast".as_slice()),
                false,
                Err("way `fast` isn't offered in acme; it offers goal, ship, land, milestone, fix"),
            ),
            (land_first, None, false, Err("no default way in acme; it offers land, ship")),
        ] {
            let (row, ways) = diff_catalogue(offer);
            let catalog = Catalog::Own { ways, row: &row, source: Box::default() };
            let started = select_direct(b"acme", &catalog, wanted, from)
                .and_then(|way| check_direct_start(&way, from).map(|()| way))
                .map(|way| String::from_utf8_lossy(&way.name).into_owned())
                .map_err(words);
            let offer = String::from_utf8_lossy(offer);
            assert_eq!(started.as_deref().map_err(String::as_str), expected, "{wanted:?} from {from} in {offer}");
        }
    }

    #[test]
    fn a_delegate_exit_taking_a_diff_is_a_default_in_words_only() {
        for (offer, expected) in [
            (b"offer = ['land', 'goal', 'milestone']\n".as_slice(), b"goal".as_slice()),
            (b"offer = ['land', 'goal', 'milestone']\ndefault = 'milestone'\n", b"milestone"),
        ] {
            let (row, ways) = diff_catalogue(offer);
            let catalog = Catalog::Own { ways, row: &row, source: Box::default() };
            let chosen = default(&catalog).expect("valid ways").expect("a default way");
            let shown = String::from_utf8_lossy(offer);
            assert_eq!(chosen.name.as_ref(), expected, "{shown}");
            let read = offerings(Ok(catalog), None, 1024, None, super::super::models::View::EMPTY, &[]);
            let marked: Vec<&[u8]> =
                read.offered.iter().filter(|way| way.default).map(|way| way.name.as_ref()).collect();
            assert_eq!(marked, [expected], "{shown}");
            let (row, ways) = diff_catalogue(offer);
            let catalog = Catalog::Own { ways, row: &row, source: Box::default() };
            let started = select_direct(b"acme", &catalog, None, false).expect("words start a default way");
            assert_eq!(started.name.as_ref(), expected, "{shown}");
        }
    }

    #[test]
    fn a_named_way_the_offer_leaves_out_is_refused_in_its_project_naming_the_offer() {
        let (row, ways) = catalogue(b"offer = ['land','ship','fix','build']\n");
        let catalog = Catalog::Own { ways, row: &row, source: Box::default() };
        let fix = super::named(b"acme", &catalog, b"fix").expect("fix is offered");
        assert_eq!(fix.name.as_ref(), b"fix");
        let Err(Refusal::Words(words)) = super::named(b"acme", &catalog, b"missing") else {
            panic!("a refusal in words")
        };
        assert_eq!(words.as_ref(), b"way `missing` isn't offered in acme; it offers land, ship, fix, build");
    }

    #[test]
    fn a_role_starts_the_first_granted_way_in_grant_order_never_a_landing_exit() {
        let (row, ways) = catalogue(b"offer = ['land','ship','fix','build']\ndefault = 'build'\n");
        let catalog = Catalog::Own { ways, row: &row, source: Box::default() };
        let names = |names: &[&str]| names.iter().map(|name| Box::from(name.as_bytes())).collect::<Box<[_]>>();
        for (grant, expected) in [
            (names(&["build", "fix"]), Some(b"build".as_slice())),
            (names(&["fix", "build"]), Some(b"fix")),
            (names(&["land", "unlisted", "ship", "fix", "build"]), Some(b"fix")),
            (names(&["unlisted", "fix"]), Some(b"fix")),
            (names(&["ship", "unlisted"]), None),
            (names(&[]), None),
        ] {
            let way = granted(&catalog, &grant).expect("valid ways");
            assert_eq!(way.as_ref().map(|way| way.name.as_ref()), expected, "{grant:?}");
        }
    }

    #[test]
    fn a_role_starts_a_granted_delegate_exit_though_it_takes_a_diff() {
        const GOAL: &[u8] = b"headline = 'Build on the change'\nstart = 'goal'\ntakes = ['diff', 'words', 'documents']\n[tasks.goal]\nexecutor = { agent = 'careful' }\ntracked = true\n";
        let row = revision(Box::new([
            DotTemperFile { path: b".temper/ways/land.toml".as_slice().into(), bytes: method::STOCK_LAND.text.into() },
            DotTemperFile { path: b".temper/ways/goal.toml".as_slice().into(), bytes: GOAL.into() },
        ]));
        let ways = Box::new(method::read_ways_toml(b"offer = ['land','goal']\n").expect("valid catalogue"));
        let catalog = Catalog::Own { ways, row: &row, source: Box::default() };
        let names = |names: &[&str]| names.iter().map(|name| Box::from(name.as_bytes())).collect::<Box<[_]>>();
        for (grant, expected) in [
            (names(&["land", "goal"]), Some(b"goal".as_slice())),
            (names(&["goal", "land"]), Some(b"goal")),
            (names(&["land"]), None),
        ] {
            let way = granted(&catalog, &grant).expect("valid ways");
            assert_eq!(way.as_ref().map(|way| way.name.as_ref()), expected, "{grant:?}");
        }
    }

    #[test]
    fn an_ignored_line_is_cut_at_a_utf8_boundary() {
        const LINE_BYTES: usize = 480;
        let glyphs = "界".repeat(40);
        let parts: Vec<Box<[u8]>> = (0_u8..3)
            .map(|i| {
                alloc::format!("sub-agent model {i}{glyphs}: the deployment holds no such model").into_bytes().into()
            })
            .collect();
        let line = ignored_line(b"lengthy", &parts);
        let text = core::str::from_utf8(&line).expect("a cut line is still UTF-8");
        // Byte 477 would end inside the third sub-agent's next ideograph.
        let expected = alloc::format!(
            "lengthy: sub-agent model 0{glyphs}: the deployment holds no such model; \
             sub-agent model 1{glyphs}: the deployment holds no such model; sub-agent model 2{}…",
            "界".repeat(33),
        );
        assert_eq!(text, expected);
        assert_eq!(line.len(), LINE_BYTES - 2);
        let short = ignored_line(b"short", &[b"model x: no".as_slice().into()]);
        assert_eq!(short.as_ref(), b"short: model x: no");
    }

    const GOAL_EXIT: &[u8] = b"headline = 'Build a goal'\nstart = 'goal'\ntakes = ['words']\n[tasks.goal]\nexecutor = { agent = 'careful' }\ntracked = true\n";
    const OPEN_GOAL: &[u8] =
        b"headline = 'Get it done'\nstart = 'goal'\n[tasks.goal]\nexecutor = { agent = 'careful' }\ntracked = true\n";

    fn words(refusal: Refusal) -> Box<[u8]> {
        let Refusal::Words(words) = refusal else { panic!("a refusal in words: {refusal:?}") };
        words
    }

    #[test]
    fn a_delivery_names_one_of_the_chats_current_exits_in_the_offered_order() {
        const STOCK_EXITS: &str = "land, change, goal, milestone";
        let files = [
            (".temper/ways/land.toml", method::STOCK_LAND.text),
            (".temper/ways/goal.toml", GOAL_EXIT),
            (".temper/ways/deliver.toml", OPEN_GOAL),
        ];
        let row = revision(
            files
                .iter()
                .map(|(path, bytes)| DotTemperFile { path: path.as_bytes().into(), bytes: (*bytes).into() })
                .collect(),
        );
        let own = |offer: &str| Catalog::Own {
            ways: Box::new(method::read_ways_toml(offer.as_bytes()).expect("valid catalogue")),
            row: &row,
            source: Box::default(),
        };
        // A way that takes no diff, branch, words or documents is no exit, and a stock chat's exits are its own.
        for (catalog, wanted, expected) in [
            (Catalog::Stock, None, Err(alloc::format!("deliver: name a way: {STOCK_EXITS}"))),
            (Catalog::Stock, Some(b"land".as_slice()), Ok("land")),
            (Catalog::Stock, Some(b"milestone".as_slice()), Ok("milestone")),
            (
                Catalog::Stock,
                Some(b"fast".as_slice()),
                Err(alloc::format!("way `fast` isn't one of this chat's exits; its exits: {STOCK_EXITS}")),
            ),
            (own("offer = ['goal', 'deliver', 'land']"), None, Err("deliver: name a way: goal, land".into())),
            (own("offer = ['goal', 'deliver', 'land']"), Some(b"goal".as_slice()), Ok("goal")),
            (
                own("offer = ['goal', 'deliver', 'land']"),
                Some(b"deliver".as_slice()),
                Err("way `deliver` isn't one of this chat's exits; its exits: goal, land".into()),
            ),
            (own("offer = ['land']"), None, Err("deliver: name a way: land".into())),
            (
                own("offer = ['land']"),
                Some(b"ship".as_slice()),
                Err("way `ship` isn't one of this chat's exits; its exits: land".into()),
            ),
            (own("offer = ['deliver']"), None, Err("deliver: name a way: none".into())),
            (
                own("offer = ['deliver']"),
                Some(b"land".as_slice()),
                Err("way `land` isn't one of this chat's exits; its exits: none".into()),
            ),
        ] {
            let chosen = select_delivery_exit(&catalog, wanted);
            match (chosen, expected) {
                (Ok(way), Ok(name)) => assert_eq!(way.name.as_ref(), name.as_bytes(), "{wanted:?}"),
                (Err(refusal), Err(expected)) => assert_eq!(words(refusal).as_ref(), expected.as_bytes(), "{wanted:?}"),
                (chosen, expected) => panic!("{wanted:?}: {chosen:?} against {expected:?}"),
            }
        }
    }

    #[test]
    fn a_chat_needs_its_charter_unless_the_project_writes_another_or_takes_the_stock() {
        const CHAT: &[u8] = b"+++\nsettings = 'implementer'\n+++\nTalk.\n";
        const WRITTEN: &[u8] =
            b"offer = ['land']\n[chat]\nexecutor = { agent = 'guide' }\nholds = ['copy']\nconversation = true\n";
        let land = || DotTemperFile {
            path: b".temper/ways/land.toml".as_slice().into(),
            bytes: method::STOCK_LAND.text.into(),
        };
        let chat = || DotTemperFile { path: b".temper/charters/chat.md".as_slice().into(), bytes: CHAT.into() };
        for (offer, files, expected) in [
            (
                b"offer = ['land']\n".as_slice(),
                vec![land()],
                Err(
                    "acme's ways hold no chat charter: .temper/charters/chat.md; temper ctl charter copy chat writes the stock's",
                ),
            ),
            (b"offer = ['land']\n", vec![land(), chat()], Ok(b"chat".as_slice())),
            (WRITTEN, vec![land()], Ok(b"guide".as_slice())),
        ] {
            let row = revision(files.into_boxed_slice());
            let ways = Box::new(method::read_ways_toml(offer).expect("valid catalogue"));
            let catalog = Catalog::Own { ways, row: &row, source: Box::default() };
            match (select_chat(b"acme", &catalog), expected) {
                (Ok(recipe), Ok(charter)) => {
                    let method::Executor::Agent { charter: method::AgentCharter::Named(name), .. } = &recipe.executor
                    else {
                        panic!("a chat's agent: {recipe:?}")
                    };
                    assert_eq!(name.as_ref(), charter);
                }
                (Err(refusal), Err(expected)) => assert_eq!(words(refusal).as_ref(), expected.as_bytes()),
                (chosen, expected) => panic!("{chosen:?} against {expected:?}"),
            }
        }
        assert!(select_chat(b"acme", &Catalog::Stock).is_ok(), "a stock chat holds its own charter");
    }

    #[test]
    fn a_chats_exit_views_name_each_exit_by_kind_headline_and_takes_in_the_offered_order() {
        let files = [
            (".temper/ways/goal.toml", GOAL_EXIT),
            (".temper/ways/land.toml", method::STOCK_LAND.text),
            (".temper/ways/deliver.toml", OPEN_GOAL),
        ];
        let row = revision(
            files
                .iter()
                .map(|(path, bytes)| DotTemperFile { path: path.as_bytes().into(), bytes: (*bytes).into() })
                .collect(),
        );
        let ways = Box::new(method::read_ways_toml(b"offer = ['goal', 'deliver', 'land']\n").expect("valid catalogue"));
        let catalog = Catalog::Own { ways, row: &row, source: Box::default() };
        let views = exit_views(&catalog);
        let seen: Vec<_> = views
            .iter()
            .map(|exit| (exit.name.as_ref(), exit.kind, exit.headline.as_ref(), exit.takes.as_ref()))
            .collect();
        assert_eq!(
            seen,
            [
                (
                    b"goal".as_slice(),
                    super::forge::CopyExitKind::Delegate,
                    b"Build a goal".as_slice(),
                    [CopyExitTake::Words].as_slice()
                ),
                (
                    b"land".as_slice(),
                    super::forge::CopyExitKind::Landing,
                    b"Land".as_slice(),
                    [CopyExitTake::Diff].as_slice()
                ),
            ],
            "a way that takes nothing is no exit"
        );
    }
}
