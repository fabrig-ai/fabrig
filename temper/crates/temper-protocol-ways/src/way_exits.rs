//! Offer inputs and the kinds of chat exits (temper/docs/design/protocol/way-file.md, 4.4).
use crate::way_checks::{find, is_handed_change};
use crate::way_names::Place;
use crate::way_recipe::executor_name;
use crate::way_toml::{File, line, repeated};
use crate::{Executor, Exit, ExitKind, Holding, Producer, Take, Way};
use alloc::boxed::Box;
use skein_lib::{List, bytes};

/// Classify an exit by its starting recipe and inputs, not its name.
#[must_use]
pub fn exit_kind(way: &Way) -> Option<ExitKind> {
    if way.takes.is_empty() {
        return None;
    }
    if way.takes.as_ref() == [Take::Diff]
        && let Some(start) = find(&way.tasks, &way.start)
        && is_handed_change(start)
    {
        return Some(ExitKind::Landing);
    }
    Some(ExitKind::Delegate)
}

/// A delegate exit taking `diff`: it lands the code through the project's
/// landing exit before its work starts (way-file.md, 4.4).
#[must_use]
pub fn lands_first(way: &Way) -> bool {
    exit_kind(way) == Some(ExitKind::Delegate) && way.takes.contains(&Take::Diff)
}

impl Exit {
    /// Whether this exit's way lands first, as [`lands_first`] says of the way.
    #[must_use]
    pub fn lands_first(&self) -> bool {
        self.kind == ExitKind::Delegate && self.takes.contains(&Take::Diff)
    }
}

/// The chat's exits from a catalogue of ways in `offer` order.
#[must_use]
pub fn exits(offered: &[Way]) -> Box<[Exit]> {
    let mut result = List::uncapped();
    for way in offered {
        if let Some(kind) = exit_kind(way) {
            let exit = Exit {
                name: way.name.clone(),
                headline: way.headline.clone(),
                line: way.line.clone(),
                kind,
                takes: way.takes.clone(),
            };
            result.push(exit).expect("at most one exit per offered way");
        }
    }
    result.into_boxed()
}

pub(crate) fn read_takes(file: &mut File, way: &Way, written: bool) -> Box<[Take]> {
    let Some(raw) = file.value(file.root(), b"takes") else { return Box::default() };
    let why = b"an array of distinct offer input names";
    let Some(array) = file.array(raw, b"takes", why, false) else { return Box::default() };
    let before = file.faults.count();
    let mut values = List::with_capacity(4);
    for i in file.elements(array) {
        let item = file.element(array, i);
        let Some(name) = file.string(item) else {
            file.bad(item, b"takes", why);
            continue;
        };
        let Some(take) = named(name) else {
            let why = bytes::concat(&[b"`takes`: unknown offer input `", name, b"`"]);
            file.faults.add(line(item.line), why);
            continue;
        };
        if values.as_slice().contains(&take) {
            repeated(&mut file.faults, line(item.line), b"takes", take.name());
            continue;
        }
        values.push(take).expect("a slot per distinct input");
    }

    let start = find(&way.tasks, &way.start);
    if !values.as_slice().is_empty()
        && let Some(start) = start
        && start.executor == Executor::Person
    {
        if written && before == file.faults.count() {
            let why = bytes::concat(&[
                b"`takes`: an accept can't start a person, so no chat offers this way; `",
                &start.name,
                b"` is a person",
            ]);
            file.faults.add(file.at(file.root(), b"takes"), why);
        }
        return Box::default();
    }

    let has_diff = values.as_slice().contains(&Take::Diff);
    let handed = if let Some(start) = start { is_handed_change(start) } else { false };
    for &take in values.as_slice() {
        let at = file.name_line(file.root(), b"takes", take.name());
        if has_diff && take != Take::Diff {
            if handed {
                let why = bytes::concat(&[
                    b"`takes`: `diff` on a handed change takes nothing beside it, so `",
                    take.name(),
                    b"` can't join it",
                ]);
                file.faults.add(at, why);
            } else if take == Take::Branch {
                file.faults.add(
                    at,
                    bytes::copy_of(b"`takes`: `diff` lands before the work starts, so `branch` can't join it"),
                );
            }
        }
        if let Some(start) = start
            && (take != Take::Diff || values.as_slice().len() == 1)
        {
            placement(file, at, take, start);
        }
    }
    if before == file.faults.count() { values.into_boxed() } else { Box::default() }
}

fn named(name: &[u8]) -> Option<Take> {
    if !Place::Takes.recognizes(name) {
        return None;
    }
    match name {
        b"branch" => Some(Take::Branch),
        b"words" => Some(Take::Words),
        b"documents" => Some(Take::Documents),
        b"diff" => Some(Take::Diff),
        _ => None,
    }
}

fn placement(file: &mut File, at: u32, take: Take, start: &crate::Recipe) {
    let (alone, needs): (&[u8], &[u8]) = match take {
        Take::Diff if !is_handed_change(start) => (b" alone", b"is a handed change"),
        Take::Branch if start.holds != Some(Holding::Branch) => (b"", b"holds a branch"),
        Take::Documents if !takes_documents(start) => (b"", b"is an agent, a gathering or a change an agent produces"),
        Take::Diff | Take::Branch | Take::Documents | Take::Words => return,
    };
    let class = if take == Take::Documents && is_handed_change(start) {
        b"handed change"
    } else {
        executor_name(&start.executor)
    };
    let article = if class == b"agent" { b"an ".as_slice() } else { b"a " };
    let why = bytes::concat(&[
        b"`takes`: `",
        take.name(),
        b"`",
        alone,
        b" needs a start that ",
        needs,
        b"; `",
        &start.name,
        b"` is ",
        article,
        class,
    ]);
    file.faults.add(at, why);
}

fn takes_documents(start: &crate::Recipe) -> bool {
    match start.executor {
        Executor::Agent { .. } | Executor::Gathering => true,
        Executor::Person => false,
        // Recipe agreement checks that a named producer is an agent.
        Executor::Change => match &start.producer {
            Some(Producer::Recipe(_)) => true,
            Some(Producer::Handed) | None => false,
        },
    }
}
