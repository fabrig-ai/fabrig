//! The load that refused a watch's part, and its next change mark (jig/docs/design/domain/engine/views.md, 2).

use crate::Core;
use skein_lib::{List, Token};

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Wait {
    None,
    Slots,
    Connectors(List<u16>),
}

pub(super) fn slots(core: &mut Core, watcher: Token, limit: u32) {
    core.flights.watch_binding_mut(watcher).expect("making watch").parts = Wait::Slots;
    core.part_load_limit = Some(limit);
}

pub(super) fn connector(core: &mut Core, watcher: Token, source: u16) {
    if core.views.is_closing(watcher) {
        return;
    }
    let wait = &mut core.flights.watch_binding_mut(watcher).expect("making watch").parts;
    match wait {
        Wait::None => {
            let mut sources = List::with_capacity(4);
            sources.push(source).expect("first connector");
            *wait = Wait::Connectors(sources);
        }
        Wait::Connectors(sources) => sources.push(source).expect("at most one answer per connector and kind"),
        Wait::Slots => unreachable!("a making refused a core slot did not ask connectors"),
    }
}

pub(crate) fn freed(core: &mut Core, source: u16) {
    for (id, _) in core.flights.iter() {
        let Some(binding) = core.flights.watch_binding(id.token()) else { continue };
        match &binding.parts {
            Wait::Connectors(sources) if sources.as_slice().contains(&source) && !core.views.is_closing(id.token()) => {
                let _new = core.changed_watches.insert(id.token()).expect("bounded watch marks");
            }
            Wait::None | Wait::Slots | Wait::Connectors(_) => {}
        }
    }
}

pub(crate) fn reclaimed(core: &mut Core) {
    let Some(limit) = core.part_load_limit else { return };
    if core.loads.reads() >= limit {
        return;
    }
    core.part_load_limit = None;
    for (id, _) in core.flights.iter() {
        let Some(binding) = core.flights.watch_binding(id.token()) else { continue };
        if binding.parts == Wait::Slots && !core.views.is_closing(id.token()) {
            let _new = core.changed_watches.insert(id.token()).expect("bounded watch marks");
        }
    }
}
