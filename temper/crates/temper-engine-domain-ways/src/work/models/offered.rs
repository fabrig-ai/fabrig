//! The deployment's charter names and model choices (temper/docs/design/domain/ways/values.md, 1).
use alloc::boxed::Box;
use jig_domain_core_vocabulary::{Charter, Model};
use skein_lib::List;

/// The fields work reads from the deployment's offered charters. A model value
/// shared by several charters is kept once; equal names alone do not make
/// values equal (a charter can choose a different default effort).
#[derive(Debug, Hash)]
pub struct Offers {
    charters: List<Entry>,
    models: List<Model>,
}

#[derive(Debug, Hash)]
struct Entry {
    number: u32,
    name: Option<Box<[u8]>>,
    resume: bool,
    wake: jig_domain_core_vocabulary::tasks::WakePolicy,
    first: Phase,
    later: Option<Phase>,
}

#[derive(Debug, Hash)]
struct Phase {
    model: u32,
    alternatives: Box<[u32]>,
    subagents: Box<[u32]>,
}

impl Offers {
    #[must_use]
    pub fn new() -> Self {
        Self { charters: List::uncapped(), models: List::uncapped() }
    }

    pub fn push(&mut self, charter: &Charter) {
        let policy = &charter.policy;
        let first = self.phase(&policy.model, &policy.alternatives, policy.subagents.as_deref());
        #[expect(clippy::manual_map, reason = "step code interns the optional phase without a closure")]
        let later = match &policy.later {
            Some(phase) => Some(self.phase(&phase.model, &phase.alternatives, phase.subagents.as_deref())),
            None => None,
        };
        self.charters
            .push(Entry {
                number: charter.number,
                name: charter.name.clone(),
                resume: charter.policy.resume,
                wake: charter.wake,
                first,
                later,
            })
            .expect("bounded deployment charters");
    }

    /// Keep a completed snapshot without the spare room used while building it.
    #[must_use]
    pub fn compact(self) -> Self {
        let mut charters = List::from_boxed(self.charters.into_boxed());
        let mut models = List::from_boxed(self.models.into_boxed());
        charters.raise(u32::MAX);
        models.raise(u32::MAX);
        Self { charters, models }
    }

    fn phase(&mut self, model: &Model, alternatives: &[Model], subagents: Option<&[Model]>) -> Phase {
        Phase {
            model: self.intern(model),
            alternatives: self.intern_list(alternatives),
            subagents: self.intern_list(subagents.unwrap_or_default()),
        }
    }

    fn intern_list(&mut self, models: &[Model]) -> Box<[u32]> {
        let mut out = List::with_capacity(u32::try_from(models.len()).expect("bounded charter models"));
        for model in models {
            out.push(self.intern(model)).expect("one index per model");
        }
        out.into_boxed()
    }

    fn intern(&mut self, model: &Model) -> u32 {
        let mut at = 0_u32;
        for kept in &self.models {
            if kept == model {
                return at;
            }
            at = at.checked_add(1).expect("bounded charter models");
        }
        self.models.push(model.clone()).expect("bounded charter models");
        at
    }

    #[must_use]
    pub fn view(&self) -> View<'_> {
        View { charters: self.charters.as_slice(), models: self.models.as_slice() }
    }

    /// The forge's supplied defaults and its revision notices keep offer order.
    #[must_use]
    pub fn first_named(&self, name: &[u8]) -> Option<u32> {
        for charter in &self.charters {
            if charter.name.as_deref() == Some(name) {
                return Some(charter.number);
            }
        }
        None
    }
}

impl Default for Offers {
    fn default() -> Self {
        Self::new()
    }
}

/// A read of the accepted offers (empty before the revision notice).
#[derive(Clone, Copy, Debug)]
pub struct View<'a> {
    charters: &'a [Entry],
    models: &'a [Model],
}

impl<'a> View<'a> {
    pub const EMPTY: Self = Self { charters: &[], models: &[] };

    #[must_use]
    pub fn get(self, number: u32) -> Option<Offer<'a>> {
        for charter in self.charters {
            if charter.number == number {
                return Some(self.offer(charter));
            }
        }
        None
    }

    /// Work resolves a name to its lowest offered number.
    #[must_use]
    pub fn named(self, name: &[u8]) -> Option<Offer<'a>> {
        let mut lowest: Option<&Entry> = None;
        for charter in self.charters {
            if charter.name.as_deref() == Some(name)
                && match lowest {
                    Some(old) => charter.number < old.number,
                    None => true,
                }
            {
                lowest = Some(charter);
            }
        }
        Some(self.offer(lowest?))
    }

    fn offer(self, entry: &'a Entry) -> Offer<'a> {
        Offer { entry, models: self.models }
    }
}

fn at(models: &[Model], index: u32) -> &Model {
    models.get(skein_lib::length::usize_of(index)).expect("an offered model was kept")
}

/// What a choice reads from a charter, without its instructions or parts.
#[derive(Clone, Copy, Debug)]
pub struct Offer<'a> {
    entry: &'a Entry,
    models: &'a [Model],
}

impl<'a> Offer<'a> {
    #[must_use]
    pub const fn number(self) -> u32 {
        self.entry.number
    }

    #[must_use]
    pub fn name(self) -> Option<&'a [u8]> {
        self.entry.name.as_deref()
    }

    #[must_use]
    pub const fn wake(self) -> jig_domain_core_vocabulary::tasks::WakePolicy {
        self.entry.wake
    }

    pub(super) const fn resume(self) -> bool {
        self.entry.resume
    }

    pub(super) fn model(self) -> &'a Model {
        at(self.models, self.entry.first.model)
    }

    pub(super) fn later_model(self) -> &'a Model {
        let phase = self.entry.later.as_ref().unwrap_or(&self.entry.first);
        at(self.models, phase.model)
    }

    pub(super) fn alternative(self, index: usize) -> Option<&'a Model> {
        Some(at(self.models, *self.entry.first.alternatives.get(index)?))
    }

    pub(super) fn model_named(self, name: &[u8]) -> Option<&'a Model> {
        for phase in [Some(&self.entry.first), self.entry.later.as_ref()].into_iter().flatten() {
            let main = at(self.models, phase.model);
            if main.name.as_ref() == name {
                return Some(main);
            }
            for &index in phase.alternatives.iter().chain(&phase.subagents) {
                let model = at(self.models, index);
                if model.name.as_ref() == name {
                    return Some(model);
                }
            }
        }
        None
    }
}
