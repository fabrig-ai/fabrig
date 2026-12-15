//! Charter defaults read and written by the rehearsal (temper/docs/design/protocol/binaries-box.md, 2).
use alloc::boxed::Box;
use jig_domain_core::{CoreRecord, Record};
use jig_domain_core_vocabulary::{CharterLater, settings};
use skein_lib::{List, Map};

#[derive(Clone, Copy, Hash, Debug)]
pub enum ReplacedModels {
    Model,
    Alternatives,
    Both,
}

#[derive(Hash, Debug)]
pub struct LaterChange {
    pub number: u32,
    pub replaces: ReplacedModels,
    pub use_of_later: UseOfLater,
}

#[derive(Hash, Debug)]
pub enum UseOfLater {
    Resumes,
    Takes { phase: Box<CharterLater>, rest: bool },
}

#[derive(Hash, Debug)]
struct Inheriting {
    replaces: ReplacedModels,
    resume: Option<bool>,
    rest: Option<bool>,
}

#[derive(Hash, Debug)]
pub(crate) struct Rehearsal {
    pub(crate) opened: bool,
    previous: Map<u32, Box<CharterLater>>,
    inheriting: Map<u32, Inheriting>,
    changes: Map<u32, LaterChange>,
}

impl Rehearsal {
    pub(crate) fn new(charters: u32) -> Self {
        Self {
            opened: false,
            previous: Map::with_capacity(charters),
            inheriting: Map::with_capacity(charters),
            changes: Map::with_capacity(charters),
        }
    }

    pub(crate) fn restored(&mut self, row: &Record) {
        // Jig admits the same rows against its charter count; out-of-room rows refuse the start.
        if let Record::Core(CoreRecord::Settings(settings::Record::Default {
            setting: settings::Setting::Charter(number),
            default,
        })) = row
            && let settings::Value::Charter(charter) = &default.value
            && let Some(later) = &charter.policy.later
        {
            let _retained = self.previous.insert(*number, later.clone());
        } else if let Record::Core(CoreRecord::Settings(settings::Record::Changed {
            setting: settings::Setting::Charter(number),
            changed,
        })) = row
            && let Some(settings::Value::Overlay(overlay)) = &changed.value
            && overlay.later.is_none()
        {
            let replaces = if overlay.model.is_some() {
                if overlay.alternatives.is_some() { ReplacedModels::Both } else { ReplacedModels::Model }
            } else if overlay.alternatives.is_some() {
                ReplacedModels::Alternatives
            } else {
                return;
            };
            let _retained =
                self.inheriting.insert(*number, Inheriting { replaces, resume: overlay.resume, rest: overlay.rest });
        }
    }

    pub(crate) fn saved(&mut self, row: &Record) {
        // Compare with the default the start records, not the charter resolved through the overlay.
        if !self.opened
            && let Record::Core(CoreRecord::Settings(settings::Record::Default {
                setting: settings::Setting::Charter(number),
                default,
            })) = row
            && let Some(overlay) = self.inheriting.get(number)
            && let settings::Value::Charter(charter) = &default.value
            && let Some(phase) = &charter.policy.later
            && self.previous.get(number) != Some(phase)
        {
            let use_of_later = if overlay.resume.unwrap_or(charter.policy.resume) {
                UseOfLater::Resumes
            } else {
                UseOfLater::Takes { phase: phase.clone(), rest: overlay.rest.unwrap_or(charter.rest) }
            };
            let change = LaterChange { number: *number, replaces: overlay.replaces, use_of_later };
            let _replaced = self.changes.insert(*number, change).expect("one report per restored overlay");
        }
    }

    pub(crate) fn take_later_changes(&mut self) -> Box<[LaterChange]> {
        let mut changes = List::with_capacity(self.changes.len());
        for _ in 0..self.changes.len() {
            let number = *self.changes.first().expect("counted changes").0;
            changes.push(self.changes.remove(&number).expect("first change")).expect("counted changes");
        }
        changes.into_boxed()
    }
}
