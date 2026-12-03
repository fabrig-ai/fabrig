use crate::{Carried, Event, judgements::Pending};
use alloc::boxed::Box;
use skein_lib::{Time, Wall};

/// The core's state for one decision (jig/docs/design/domain/engine/state.md, 2).
#[derive(Hash, Debug)]
pub(crate) struct Decision {
    pending_entrance: Option<Box<Event>>,
    run_now: Time,
    run_wall: Wall,
    judgements: Pending,
    key_input: Option<Carried>,
    returning_model: bool,
}

impl Decision {
    pub(crate) fn new(routes: u32) -> Self {
        Self {
            pending_entrance: None,
            run_now: Time::ZERO,
            run_wall: Wall::EPOCH,
            judgements: Pending::new(routes),
            key_input: None,
            returning_model: false,
        }
    }

    pub(crate) fn returning_model(&mut self) {
        self.returning_model = true;
    }

    pub(crate) fn take_model_return(&mut self) -> bool {
        core::mem::replace(&mut self.returning_model, false)
    }

    pub(crate) const fn entrance_pending(&self) -> bool {
        self.pending_entrance.is_some()
    }

    pub(crate) fn pause_entrance(&mut self, input: Event) {
        assert!(self.pending_entrance.replace(Box::new(input)).is_none(), "one act at the entrance");
    }

    pub(crate) fn resume_entrance(&mut self) -> Event {
        *self.pending_entrance.take().expect("an act is waiting for its entrance judgement")
    }

    pub(crate) const fn now(&self) -> Time {
        self.run_now
    }

    pub(crate) const fn wall(&self) -> Wall {
        self.run_wall
    }

    pub(crate) fn set_clock(&mut self, now: Time, wall: Wall) {
        self.run_now = now;
        self.run_wall = wall;
    }

    pub(crate) const fn judgements(&self) -> &Pending {
        &self.judgements
    }

    pub(crate) const fn judgements_mut(&mut self) -> &mut Pending {
        &mut self.judgements
    }

    pub(crate) fn hold_key_input(&mut self, carried: Option<Carried>) {
        assert!(self.key_input.is_none(), "one key admission at a time");
        self.key_input = carried;
    }

    #[cfg(test)]
    pub(crate) const fn key_input_pending(&self) -> bool {
        self.key_input.is_some()
    }

    pub(crate) fn take_key_input(&mut self) -> Option<Carried> {
        self.key_input.take()
    }
}
