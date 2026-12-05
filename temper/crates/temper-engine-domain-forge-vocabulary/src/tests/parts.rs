use crate::parts;
use jig_domain_core_vocabulary::{PartInputs, PartKind};
use skein_lib::{List, Reader};
use temper_client_protocol_wire::{self as wire, v1 as w, v1::Record as _};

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
