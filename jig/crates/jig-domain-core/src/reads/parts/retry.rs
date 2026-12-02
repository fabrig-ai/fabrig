//! The load that refused a watch's part, and its next change mark (jig/docs/design/domain/engine/views.md, 2).

use crate::Core;
use skein_lib::{List, Token};

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Wait {
    None,
    Slots,
    Connectors(List<u16>),
}

pub(super) fn slots(core: &mut Core, watcher: Token) {
    core.flights.watch_binding_mut(watcher).expect("making watch").parts = Wait::Slots;
    core.watches.wait_for_part_slot();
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
                core.watches.mark_watch(id.token());
            }
            Wait::None | Wait::Slots | Wait::Connectors(_) => {}
        }
    }
}

pub(crate) fn room_freed(core: &mut Core) {
    if !core.loads.accepts_new_read() || !core.watches.take_part_slot_wait() {
        return;
    }
    for (id, _) in core.flights.iter() {
        let Some(binding) = core.flights.watch_binding(id.token()) else { continue };
        if binding.parts == Wait::Slots && !core.views.is_closing(id.token()) {
            core.watches.mark_watch(id.token());
        }
    }
}
