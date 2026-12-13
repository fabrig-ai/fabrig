use crate::parts;
use jig_domain_core_vocabulary::{PartInputs, PartKind};
use skein_lib::{List, Reader, Wall};
use temper_client_protocol_wire::{self as wire, v1 as w, v1::Record as _};
use temper_engine_domain_forge_change as change;

#[test]
fn a_change_step_describes_the_saved_state_even_when_held() {
    use change::State;
    use w::ChangeStep::{Building, Repairing, Resolving, Reviewing};

    const HEAD: [u8; 32] = [1; 32];
    const BASE: [u8; 32] = [2; 32];
    let since = Wall::from_nanos(7);
    let gate = State::Gating { head: HEAD, asked: Box::new([]) };
    let queued = State::Queued { head: HEAD, ready_since: since };
    let hold = change::Hold::new(change::Cause::Stalled, since);
    for (state, expected) in [
        (State::Producing { requested: true }, Some(Building)),
        (State::WaitingProducer { base: BASE }, Some(Building)),
        (State::Repairing { requested: true, why: change::Repair::Ci }, Some(Repairing)),
        (State::Repairing { requested: true, why: change::Repair::TemperDir { head: HEAD } }, Some(Repairing)),
        (State::Resolving { requested: true, base: BASE }, Some(Resolving)),
        (gate.clone(), Some(Reviewing)),
        (
            State::Judging {
                head: HEAD,
                ready_since: since,
                asked: Box::new([]),
                target: change::Judgement {
                    landing: 1,
                    round: 1,
                    pull: 1,
                    branch: b"review".as_slice().into(),
                    base: b"main".as_slice().into(),
                    prefix: HEAD,
                    rule_paths: None,
                },
            },
            Some(Reviewing),
        ),
        (State::CancellingGates { head: HEAD }, Some(Reviewing)),
        (State::Held { was: Box::new(gate), hold: hold.clone() }, Some(Reviewing)),
        (State::Held { was: Box::new(queued.clone()), hold }, None),
        (State::Taking { requested: true }, None),
        (State::Opening { requested: true }, None),
        (State::Recreating { head: HEAD }, None),
        (State::Reopening { requested: true, retarget: false }, None),
        (State::Checking { head: HEAD }, None),
        (State::Ready { head: HEAD, ready_since: since }, None),
        (State::Preparing { from: HEAD, main: BASE, ready_since: since }, None),
        (queued, None),
        (State::First { head: HEAD, ready_since: since }, None),
        (State::Updating { from: HEAD, base: BASE, ready_since: since }, None),
        (State::WaitingCopy { holder: 1, head: HEAD, why: change::Repair::Ci }, None),
        (State::Landing { head: HEAD }, None),
        (State::Landed { merge: HEAD, since }, None),
        (State::NoChange { words: b"no change".as_slice().into() }, None),
        (State::Ended, None),
        (State::Red { merge: HEAD, since }, None),
        (State::Cleared { merge: HEAD }, None),
        (State::Uncleared { merge: HEAD }, None),
    ] {
        assert_eq!(parts::display_step(&state), expected, "{state:?}");
    }
}

#[test]
fn work_registers_only_line_and_record_inputs() {
    const CONNECTOR: u16 = 7;
    let kinds = parts::kinds(CONNECTOR);
    let mut work = None;
    for kind in &*kinds {
        if kind.kind == 6 {
            work = Some(kind);
        }
    }
    assert_eq!(
        work,
        Some(&PartKind {
            owner: wire::FORGE,
            connector: CONNECTOR,
            kind: 6,
            bytes: 2048,
            inputs: PartInputs { line: true, notes: false, delegates: false, delegate_notes: false, records: true },
        }),
    );
}

fn at_kind_bound(extra: usize) -> w::WorkPart {
    const NAME_BYTES: usize = 256; // CloseFailures.names item ceiling.
    const FULL_NAMES: u32 = 6;
    // Six full names, a shorter name and a full source title, plus their
    // lengths, the version, fields, presence markers, tags and count.
    const SHORT_NAME: usize = 195;
    const SOURCE_TITLE: usize = 256;
    let mut names = List::with_capacity(FULL_NAMES + 1);
    for _ in 0..FULL_NAMES {
        names.push(Box::<[u8]>::from([b'a'; NAME_BYTES])).unwrap();
    }
    names.push(vec![b'b'; SHORT_NAME.checked_add(extra).unwrap()].into_boxed_slice()).unwrap();
    w::WorkPart {
        source_chat: Some(Box::from([b'c'; SOURCE_TITLE])),
        attention: Some(w::Attention::CloseRepairing(Box::new(w::AttentionClose {
            refusal: Some(w::CloseFailures { names, more: 0 }),
        }))),
        reds_owed: 1,
        closing: w::GoalClosing::Closing,
        live_tasks: Some(w::MilestoneLiveGoals::Waiting),
        waiting_tasks: 3,
    }
}

#[test]
fn work_round_trips_at_the_kind_byte_bound() {
    let record = at_kind_bound(0);
    let bytes = parts::work(&record).expect("the entire part fits");
    assert_eq!(bytes.len(), usize::try_from(wire::WORK_PART_BYTES).unwrap());
    let mut reader = Reader::new(&bytes);
    assert_eq!(w::WorkPart::decode(&w::CEILINGS, &mut reader).unwrap(), record);
    assert!(reader.is_empty());
}

#[test]
fn work_refuses_a_part_past_its_kind_bound() {
    let record = at_kind_bound(1);
    assert!(parts::work(&record).is_none());
}
