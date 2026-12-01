//! A placement refreshes a procedure's held context without starting another hold.
use super::revisions::{Harness, task, to};
use crate::{Event, Executor, Hold, HoldSource, Mode, Owner, Party, PlacedHold, Request, RunContext, Scope};
use jig_domain_contract::procedures::Ask;

pub(super) const PERSON: u64 = 9;
pub(super) const PLACEMENT: u64 = 400;

pub(super) fn stop(task: u64) -> Event {
    Event::Place {
        reply_to: to(),
        hold: PlacedHold {
            number: PLACEMENT,
            project: 1,
            owner: Owner::Party { person: PERSON },
            mode: Mode::Stop,
            scope: Scope::Subtree { task },
            reason: b"Pause".as_slice().into(),
            placed_at: 0,
            revision: 1,
            exempt: Box::new([]),
            lifted: false,
        },
    }
}

pub(super) fn lift() -> Event {
    Event::Lift { reply_to: to(), by: Party::Person(PERSON), hold: PLACEMENT, revision: 1, with_tasks: true }
}

fn held(out: &[Request], owner: u16) -> &RunContext {
    let mut found = None;
    for request in out {
        if let Request::ProcedureNotice { connector, ask: Ask::Held { context } } = request {
            assert_eq!(*connector, owner);
            assert!(found.replace(context.as_ref()).is_none(), "one Held per placement decision");
        }
        if let Request::ProcedureNotice { ask: Ask::Released { .. }, .. } = request {
            panic!("the connector's hold was not lifted");
        }
    }
    found.expect("the procedure connector was told Held")
}

#[test]
fn a_placed_hold_refreshes_an_already_held_procedure_on_place_and_lift() {
    const TASK: u64 = 1;
    const CONNECTOR: u16 = 3;
    let mut h = Harness::new();
    let mut procedure = task(TASK, &[]);
    procedure.executor = Executor::Procedure { connector: CONNECTOR, code: 1 };
    h.make([procedure].into());
    let out = h.send(Event::HoldFrom {
        task: TASK,
        why: Hold::Effects,
        source: Box::new(HoldSource::Account {
            connector: CONNECTOR,
            entry: None,
            words: b"Pause for the connector".as_slice().into(),
        }),
    });
    let before = held(&out, CONNECTOR);
    assert_eq!(before.placed, None);

    for (event, placement, person) in [(stop(TASK), Some(PLACEMENT), Some(PERSON)), (lift(), None, None)] {
        let out = h.send(event);
        let after = held(&out, CONNECTOR);
        assert_eq!((after.task, after.placed, after.placed_person), (TASK, placement, person));
        assert_eq!(after.phase, before.phase, "the connector's hold remains in place");
        assert_eq!(after.revisions.hold, before.revisions.hold, "placement does not revise the connector's hold");
    }
}
