//! Select from the project's last good home revision (domain/ways/README.md, 2 and 4).
use super::{Command, Domain, Refusal, bounded_text, forge};
use crate::{OfferedWorkWay, WorkWays, WorkWaysState};
use alloc::boxed::Box;
use jig_domain_tasks as tasks;
use skein_lib::{Decimal, List, bytes};
use temper_protocol_temper_dir::{self as method, Way, WaysToml};

pub(super) const WAYS_TOML: &[u8] = b".temper/ways.toml";
const STOCK: &[u8] = concat!("stock at temper-engine ", env!("CARGO_PKG_VERSION")).as_bytes();

pub(super) enum Catalog {
    Own { ways: Box<WaysToml>, revision: u64, source: Box<[u8]> },
    Stock,
}

pub(super) fn catalog(domain: &Domain, project: u32) -> Result<Catalog, Refusal> {
    let Some(home) = domain.forge.home(project) else { return Ok(Catalog::Stock) };
    let Some(row) = domain.forge.temper_revision(project) else { return Err(Refusal::Unread) };
    if row.home != home.provider || row.number == 0 || row.commit.is_none() {
        return Err(Refusal::Unread);
    }
    let Some(file) = file(row, WAYS_TOML) else { return Ok(Catalog::Stock) };
    let ways = match method::read_ways_toml(&file.bytes) {
        Ok(ways) => ways,
        Err(faults) => return Err(damaged(row.number, &faults)),
    };
    let source = super::super::forge_route::project_charters::source(home, row.commit.as_ref().expect("good read"));
    Ok(Catalog::Own { ways: Box::new(ways), revision: row.number, source })
}

pub(super) fn select(
    domain: &Domain,
    project: u32,
    catalog: &Catalog,
    wanted: Option<&[u8]>,
    command: Command,
) -> Result<Way, Refusal> {
    let names = names(catalog);
    let requested = wanted.or(default(catalog, command));
    if let Some(name) = requested {
        for offered in &names {
            if offered.as_ref() == name {
                let way = read_way(domain, project, catalog, name)?;
                let (fits, description) = fits(&way);
                if fits != Some(command) {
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
                return Ok(way);
            }
        }
    } else if let Catalog::Own { .. } = catalog {
        for name in &names {
            let way = read_way(domain, project, catalog, name)?;
            if fits(&way).0 == Some(command) {
                return Ok(way);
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
    let digits = Decimal::of(u64::from(project));
    let project = match domain.engine.core().project_name(project) {
        Some(name) => name.as_bytes(),
        None => digits.as_bytes(),
    };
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

pub(in crate::route) fn ways(domain: &Domain, project: u32) -> WorkWays {
    let mut refused = None;
    if domain.forge.home(project).is_some()
        && let Some(row) = domain.forge.temper_revision(project)
        && let Some(last) = &row.refused
    {
        refused = Some(last.words.clone());
    }
    let catalog = match catalog(domain, project) {
        Ok(catalog) => catalog,
        Err(why) => return unread(refused, why),
    };
    let state = match &catalog {
        Catalog::Stock => WorkWaysState::Stock,
        Catalog::Own { revision, source, .. } => WorkWaysState::Own { revision: *revision, source: source.clone() },
    };
    let names = names(&catalog);
    let mut recognized = List::with_capacity(4);
    let mut offered = List::with_capacity(u32::try_from(names.len()).expect("the revision bounds offered ways"));
    for name in names {
        let way = match read_way(domain, project, &catalog, &name) {
            Ok(way) => way,
            Err(why) => return unread(refused, why),
        };
        let command = fits(&way).0;
        let marked = match command {
            Some(command) => match default(&catalog, command) {
                Some(default) => default == name.as_ref(),
                None if matches_own(&catalog) && !recognized.as_slice().contains(&command) => {
                    recognized.push(command).expect("four start commands");
                    true
                }
                None => false,
            },
            None => false,
        };
        offered
            .push(OfferedWorkWay { name, command, headline: way.headline, line: way.line, default: marked })
            .expect("one entry per offer");
    }
    WorkWays { state, refused: refused_line(refused), offered: offered.into_boxed() }
}

fn unread(refused: Option<Box<[u8]>>, why: Refusal) -> WorkWays {
    // A stored refusal is the last read's words; don't replace it with a build's diagnostic.
    let refused = if refused.is_none()
        && let Refusal::Damaged { fault, .. } = why
    {
        Some(fault_words(&fault))
    } else {
        refused
    };
    WorkWays { state: WorkWaysState::Unread, refused: refused_line(refused), offered: Box::new([]) }
}

fn refused_line(refused: Option<Box<[u8]>>) -> Option<Box<[u8]>> {
    match refused {
        Some(words) => {
            Some(bounded_text(words, skein_lib::usize_of(temper_client_protocol_wire::v1::CEILINGS.ways_refused_some)))
        }
        None => None,
    }
}

fn matches_own(catalog: &Catalog) -> bool {
    match catalog {
        Catalog::Own { .. } => true,
        Catalog::Stock => false,
    }
}

fn default(catalog: &Catalog, command: Command) -> Option<&[u8]> {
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

fn names(catalog: &Catalog) -> Box<[Box<[u8]>]> {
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
    for recipe in &way.tasks {
        if recipe.name == way.start {
            return match recipe.executor {
                method::Executor::Change => (Some(Command::Change), b"a change"),
                method::Executor::Gathering => (Some(Command::Milestone), b"a gathering"),
                method::Executor::Person => (None, b"a person"),
                method::Executor::Agent { .. } if recipe.conversation == Some(true) => {
                    (Some(Command::Chat), b"an agent in a conversation")
                }
                method::Executor::Agent { .. } => (Some(Command::Goal), b"an agent in no conversation"),
            };
        }
    }
    unreachable!("the way reader checks the start's recipe")
}

pub(super) fn command(connector: u16, executor: tasks::Executor, flags: tasks::Flags) -> Option<Command> {
    match executor {
        tasks::Executor::Agent { .. } if flags.conversation => Some(Command::Chat),
        tasks::Executor::Agent { .. } => Some(Command::Goal),
        tasks::Executor::Procedure { connector: owner, code: super::super::forge_route::CHANGE_CODE }
            if owner == connector =>
        {
            Some(Command::Change)
        }
        tasks::Executor::Procedure { connector: jig_domain_core::RECURRING, code: jig_domain_core::GATHERING } => {
            Some(Command::Milestone)
        }
        tasks::Executor::Procedure { .. } | tasks::Executor::Job { .. } | tasks::Executor::Person(_) => None,
    }
}

fn read_way(domain: &Domain, project: u32, catalog: &Catalog, name: &[u8]) -> Result<Way, Refusal> {
    match catalog {
        Catalog::Own { revision, .. } => {
            let path = bytes::concat(&[b".temper/ways/", name, b".toml"]);
            let row = domain.forge.temper_revision(project).expect("own offers name their revision");
            let Some(file) = file(row, &path) else {
                return Err(Refusal::Damaged {
                    revision: *revision,
                    fault: method::Fault { path, line: 0, why: b"missing from revision".as_slice().into() },
                });
            };
            match method::read_way(name, &file.bytes) {
                Ok(way) => Ok(way),
                Err(faults) => Err(damaged(*revision, &faults)),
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

impl Catalog {
    pub(super) fn parts(&self) -> (u64, &[u8], Option<&WaysToml>) {
        match self {
            Self::Own { ways, revision, source } => (*revision, source, Some(ways)),
            Self::Stock => (0, STOCK, None),
        }
    }
}

#[expect(clippy::manual_find, reason = "step code scans files without a closure")]
pub(super) fn file<'a>(row: &'a forge::DotTemperRevision, path: &[u8]) -> Option<&'a forge::DotTemperFile> {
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

pub(super) fn fault_words(fault: &method::Fault) -> Box<[u8]> {
    let line = Decimal::of(u64::from(fault.line));
    bytes::concat(&[&fault.path, b":", line.as_bytes(), b": ", &fault.why])
}
