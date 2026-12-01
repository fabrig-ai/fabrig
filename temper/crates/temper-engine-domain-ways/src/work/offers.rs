//! Select from the project's last good home revision (domain/ways/README.md, 2 and 4).
use super::{OfferedWorkWay, Refusal, WorkWays, WorkWaysState, bounded_text, words};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::ProjectCharters;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Decimal, List, bytes};
use temper_engine_domain_forge_vocabulary as forge;
use temper_protocol_temper_dir::{self as method, AgentCharter, Command, Recipe, Way, WaysToml};

pub const WAYS_TOML: &[u8] = b".temper/ways.toml";
pub const CHAT_NAMES_NO_WAY: &[u8] = b"a chat names no way; its exits are the project's ways";
const STOCK: &[u8] = concat!("stock at temper-engine ", env!("CARGO_PKG_VERSION")).as_bytes();

#[derive(Debug)]
pub enum Catalog<'a> {
    Own { ways: Box<WaysToml>, row: &'a forge::DotTemperRevision, source: Box<[u8]> },
    Stock,
}

pub fn catalog<'a>(
    home: Option<&forge::Repository>,
    row: Option<&'a forge::DotTemperRevision>,
) -> Result<Catalog<'a>, Refusal> {
    let Some(home) = home else { return Ok(Catalog::Stock) };
    let Some(row) = row else { return Err(Refusal::Unread) };
    if row.home != home.provider || row.number == 0 || row.commit.is_none() {
        return Err(Refusal::Unread);
    }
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

pub fn select(project: &[u8], catalog: &Catalog<'_>, wanted: Option<&[u8]>, command: Command) -> Result<Way, Refusal> {
    let (way, _) = select_start(project, catalog, wanted, command, false)?;
    Ok(way)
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

/// Select the named exit or, for an unnamed delivery, the landing exit.
pub fn select_exit(catalog: &Catalog<'_>, wanted: Option<&[u8]>) -> Result<Way, Refusal> {
    let mut exits = List::uncapped();
    for name in names(catalog) {
        let way = read_way(catalog, &name)?;
        if let Some(kind) = method::exit_kind(&way) {
            match wanted {
                Some(wanted) if wanted == way.name.as_ref() => return Ok(way),
                None if kind == method::ExitKind::Landing => return Ok(way),
                Some(_) | None => {}
            }
            exits.push(name).expect("at most one exit per offered way");
        }
    }
    let Some(wanted) = wanted else {
        return Err(words(b"this project's ways offer no landing exit, so nothing delivered can be offered"));
    };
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

/// An explicit role goal can name a gathering; an unnamed one still uses the goal default.
pub fn select_role(
    project: &[u8],
    catalog: &Catalog<'_>,
    wanted: Option<&[u8]>,
    command: Command,
) -> Result<(Way, Command), Refusal> {
    select_start(project, catalog, wanted, command, wanted.is_some() && command == Command::Goal)
}

fn select_start(
    project: &[u8],
    catalog: &Catalog<'_>,
    wanted: Option<&[u8]>,
    command: Command,
    gathering: bool,
) -> Result<(Way, Command), Refusal> {
    if command == Command::Chat && wanted.is_some() {
        return Err(words(CHAT_NAMES_NO_WAY));
    }
    let names = names(catalog);
    let requested = wanted.or(default(catalog, command));
    if let Some(name) = requested {
        for offered in &names {
            if offered.as_ref() == name {
                let way = read_way(catalog, name)?;
                let (fits, description) = fits(&way);
                if fits == Some(command) {
                    return Ok((way, command));
                }
                if gathering && fits == Some(Command::Milestone) {
                    return Ok((way, Command::Milestone));
                }
                return Err(Refusal::NotFitting(bytes::concat(&[
                    b"way `",
                    name,
                    b"` starts with ",
                    description,
                    b"; it does not fit `",
                    command.name(),
                    b"`",
                ])));
            }
        }
    } else if let Catalog::Own { .. } = catalog {
        for name in &names {
            let way = read_way(catalog, name)?;
            if fits(&way).0 == Some(command) {
                return Ok((way, command));
            }
        }
    }
    let mut pieces: List<&[u8]> = List::uncapped();
    for name in &names {
        if !pieces.is_empty() {
            pieces.push(b", ").expect("one separator per name");
        }
        pieces.push(name).expect("offered names");
    }
    let what = match requested {
        Some(name) => bytes::concat(&[b"way `", name, b"` isn't offered"]),
        None => bytes::concat(&[b"no offered way fits `", command.name(), b"`"]),
    };
    Err(Refusal::NotOffered(bytes::concat(&[
        &what,
        b" in ",
        project,
        b"; it offers ",
        &bytes::concat(pieces.as_slice()),
    ])))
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
    let mut recognized = List::with_capacity(3);
    let mut offered = List::with_capacity(u32::try_from(names.len()).expect("the revision bounds offered ways"));
    for name in names {
        let way = match read_way(&catalog, &name) {
            Ok(way) => way,
            Err(why) => return unread(refused, why, limit),
        };
        let command = fits(&way).0;
        let marked = match command {
            Some(command) => match default(&catalog, command) {
                Some(default) => default == name.as_ref(),
                None if matches_own(&catalog) && !recognized.as_slice().contains(&command) => {
                    recognized.push(command).expect("three ways commands");
                    true
                }
                None => false,
            },
            None => false,
        };
        let ignored = ignored_recipes(charters, models, bindings, &name, &way.tasks);
        offered
            .push(OfferedWorkWay { name, command, headline: way.headline, line: way.line, default: marked, ignored })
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

fn matches_own(catalog: &Catalog<'_>) -> bool {
    match catalog {
        Catalog::Own { .. } => true,
        Catalog::Stock => false,
    }
}

#[must_use]
pub fn default<'a>(catalog: &'a Catalog<'_>, command: Command) -> Option<&'a [u8]> {
    match catalog {
        Catalog::Stock if command == Command::Change => Some(b"hand-it-over"),
        Catalog::Stock => None,
        Catalog::Own { ways, .. } => {
            for (fit, name) in &ways.default {
                if *fit == command {
                    return Some(name);
                }
            }
            None
        }
    }
}

/// The granted ways a role can name for this command, in grant order.
#[must_use]
pub fn fitting<'a>(catalog: &Catalog<'_>, granted: &'a [Box<[u8]>], command: Command) -> Box<[&'a [u8]]> {
    let offered = names(catalog);
    let mut fitting = List::with_capacity(u32::try_from(granted.len()).expect("the grant bounds its ways"));
    for name in granted {
        if offered.contains(name)
            && let Ok(way) = read_way(catalog, name)
        {
            let kind = fits(&way).0;
            if kind == Some(command) || command == Command::Goal && kind == Some(Command::Milestone) {
                fitting.push(name.as_ref()).expect("one fitting entry per granted way");
            }
        }
    }
    fitting.into_boxed()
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

fn fits(way: &Way) -> (Option<Command>, &'static [u8]) {
    if method::exit_kind(way) == Some(method::ExitKind::Landing) {
        return (None, b"a landing exit, which only an accept starts");
    }
    for recipe in &way.tasks {
        if recipe.name == way.start {
            return match recipe.executor {
                method::Executor::Change => (Some(Command::Change), b"a change"),
                method::Executor::Gathering => (Some(Command::Milestone), b"a gathering"),
                method::Executor::Person => (None, b"a person"),
                method::Executor::Agent { .. } if recipe.conversation == Some(true) => {
                    (None, b"an agent in a conversation")
                }
                method::Executor::Agent { .. } => (Some(Command::Goal), b"an agent in no conversation"),
            };
        }
    }
    unreachable!("the way reader checks the start's recipe")
}

#[must_use]
pub fn command(connector: u16, change_code: u32, executor: tasks::Executor, flags: tasks::Flags) -> Option<Command> {
    match executor {
        tasks::Executor::Agent { .. } if flags.conversation => None,
        tasks::Executor::Agent { .. } => Some(Command::Goal),
        tasks::Executor::Procedure { connector: owner, code } if owner == connector && code == change_code => {
            Some(Command::Change)
        }
        tasks::Executor::Procedure {
            connector: jig_domain_core_vocabulary::RECURRING,
            code: jig_domain_core_vocabulary::GATHERING,
        } => Some(Command::Milestone),
        tasks::Executor::Procedure { .. } | tasks::Executor::Job { .. } | tasks::Executor::Person(_) => None,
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
mod tests {
    use super::{Command, fits, method};

    #[test]
    fn conversation_ways_fit_no_command() {
        let conversation = method::read_way(
            b"talk",
            b"headline = 'Talk'\nstart = 'talk'\n[tasks.talk]\nexecutor = { agent = 'guide' }\nconversation = true\n",
        )
        .expect("a conversation can be a recipe");
        assert_eq!(fits(&conversation), (None, b"an agent in a conversation".as_slice()));
    }

    #[test]
    fn landing_exits_fit_no_direct_start_command() {
        let landing = method::read_way(b"ship", method::STOCK_LAND.text).expect("a named landing exit");
        assert_eq!(fits(&landing), (None, b"a landing exit, which only an accept starts".as_slice()));
        let hand = method::stock_ways().get(1).expect("the second stock way is Hand it over");
        assert_eq!(hand.name, b"hand-it-over");
        let change = method::read_way(hand.name, hand.text).expect("an agent-produced change");
        assert_eq!(fits(&change), (Some(Command::Change), b"a change".as_slice()));
    }
}
