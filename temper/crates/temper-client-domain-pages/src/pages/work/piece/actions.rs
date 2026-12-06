//! Task's message, pause, release and close requests, without its transcript (temper/docs/design/client/pages/piece.md, 2).
use crate::Limits;
use crate::owner::Owner;
use crate::pages::{
    Request, chat,
    task::{self, Sending},
};
use alloc::boxed::Box;
use jig_client::{Key, Outcome, contract as c};
use skein_lib::{List, Queue};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Pause,
    Resume,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offers {
    pub control: Option<Control>,
    pub close: bool,
    pub message: bool,
}
impl Offers {
    const NONE: Self = Self { control: None, close: false, message: false };
}

pub(super) fn offers(task: Option<&c::Task>, me: Option<&c::Me>) -> Offers {
    let (Some(task), Some(me)) = (task, me) else { return Offers::NONE };
    if task.chip.details.phase == c::ChipPhase::Ended {
        return Offers::NONE;
    }
    let paused = chat::paused(&task.chip, me);
    let control = if paused && task::chip_hold(&task.chip).is_some() && chat::allowed(task, c::ActKind::Release) {
        Some(Control::Resume)
    } else if !paused && chat::allowed(task, c::ActKind::Stop) {
        Some(Control::Pause)
    } else {
        None
    };
    Offers { control, close: chat::allowed(task, c::ActKind::Cancel), message: task::admits_message(task, false) }
}

#[derive(Debug)]
pub(super) struct Actions {
    pub(super) words: Box<[u8]>,
    pub(super) beyond: u64,
    pub(super) focus: u64,
    pub(super) outcome: Option<Outcome>,
    pending: List<(Key, Sending)>,
}
impl Actions {
    pub(super) fn new() -> Self {
        Self { words: Box::default(), beyond: 0, focus: 0, outcome: None, pending: List::with_capacity(4) }
    }
    pub(super) fn sending(&self, kind: Sending) -> bool {
        for (_, pending) in &self.pending {
            if *pending == kind {
                return true;
            }
        }
        false
    }
    pub(super) fn send(
        &mut self,
        task: &c::Task,
        kind: Sending,
        me: Option<&c::Me>,
        limits: &Limits,
        serial: &mut u64,
        out: &mut Queue<Request>,
    ) -> Option<Key> {
        if self.sending(kind) {
            return None;
        }
        let admitted = offers(Some(task), me);
        let ask = match kind {
            Sending::Message if admitted.message => task::message(task, false, &self.words, self.beyond, me?, limits)?,
            Sending::Stop if admitted.control == Some(Control::Pause) => task::control(task, kind, false)?,
            Sending::Resume if admitted.control == Some(Control::Resume) => task::control(task, kind, true)?,
            Sending::Cancel if admitted.close => task::cancel(task, task::close_reason(task::Shape::Tracked))?,
            Sending::Leave | Sending::Amend | Sending::Message | Sending::Stop | Sending::Resume | Sending::Cancel => {
                return None;
            }
        };
        *serial = serial.checked_add(1).expect("page request keys fit");
        let key = Key { asker: Owner::Pages.asker(), number: *serial };
        self.pending.push((key, kind)).expect("one in flight per offered act");
        self.outcome = None;
        if kind == Sending::Message {
            self.words = Box::default();
            self.beyond = 0;
        }
        out.push(Request::Client(jig_client::Event::Send {
            key,
            name: None,
            request: jig_client::Ask::Jig(Box::new(ask)),
        }));
        Some(key)
    }
    pub(super) fn answered(&mut self, key: Key, outcome: &Outcome) -> bool {
        for index in 0..self.pending.len() {
            if let Some((held, _)) = self.pending.get(index)
                && *held == key
            {
                self.pending.swap_remove(index).expect("matched request remains");
                self.outcome = Some(outcome.clone());
                return true;
            }
        }
        false
    }
}
