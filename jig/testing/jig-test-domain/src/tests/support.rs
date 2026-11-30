//! Direct core entrances for fixtures of the testing application.

use alloc::boxed::Box;
pub use jig_domain_core::test_access::Event as CoreEvent;
use jig_domain_core::{
    Core,
    engine::{Engine, Out},
    test_access,
};
use skein_lib::{Env, Queue};

/// Borrow the composed core exclusively to set up test state.
pub fn core_mut(domain: &mut crate::Domain) -> &mut Core {
    test_access::core_mut(&mut domain.engine)
}

/// Step a core-owned event and append its port outputs to the test decision.
pub fn step_core_for_test(
    engine: &mut Engine,
    env: &Env<jig_domain_core::Limits>,
    event: CoreEvent,
    out: &mut Queue<Out>,
) {
    test_access::step_core(engine, env, event, out);
}

pub(crate) fn is_notes_answer(event: &CoreEvent) -> bool {
    if let CoreEvent::Notes(_) = event { !event.new_work() } else { false }
}

/// Script an engine drive with no equivalent peer input.
#[must_use]
pub fn fleet_input(event: jig_domain_fleet::Event) -> CoreEvent {
    CoreEvent::Fleet(event)
}

/// Script a task drive with no equivalent peer input.
#[must_use]
pub fn task_input(event: jig_domain_tasks::Event) -> CoreEvent {
    CoreEvent::Tasks(event)
}

/// Script a note decision with no equivalent peer input.
#[must_use]
pub fn notes_input(event: jig_domain_notes::Event) -> CoreEvent {
    CoreEvent::Notes(event)
}

/// Script a people decision with no equivalent peer input.
#[must_use]
pub fn people_input(event: jig_domain_people::Event) -> CoreEvent {
    CoreEvent::People(event)
}

/// A live call-only report; the link does not carry this independent view value.
#[must_use]
pub fn live_call(run: skein_lib::Token, attempt: skein_lib::Token, call: jig_domain_views::Call) -> crate::Event {
    crate::Event::CoreForTest(CoreEvent::RunCall { run, attempt, call })
}

/// A text piece with a call attached; the link's text pieces have no call field.
#[must_use]
pub fn live_text_with_call(
    run: skein_lib::Token,
    attempt: skein_lib::Token,
    turn: u32,
    retry: u32,
    offset: u32,
    text: Box<[u8]>,
    call: jig_domain_views::Call,
) -> crate::Event {
    crate::Event::CoreForTest(CoreEvent::RunText { run, attempt, turn, retry, offset, text, call: Some(call) })
}

/// Carry a drive through the same journal decision as the test root's other inputs.
#[must_use]
pub fn drive(event: CoreEvent) -> crate::Event {
    crate::Event::CoreForTest(event)
}
