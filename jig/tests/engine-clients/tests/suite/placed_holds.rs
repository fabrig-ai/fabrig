use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use jig_domain_core::{self as core, documents as d};
use jig_domain_people as p;
use jig_domain_tasks as t;
use jig_engine_clients_world::fixtures::{self, Peer};
use skein_lib::{Reader, Wall, Writer};

fn request() -> Box<[u8]> {
    let ask = w::Ask::Lift(w::Lift { hold: u64::MAX, revision: u64::MAX, with_tasks: true });
    let mut bytes = Writer::new(ask.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture") as usize);
    ask.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).expect("ask");
    let keyed = w::Keyed {
        key: [9; 16],
        owner: w::Owner::Jig,
        version: jig_client_protocol_wire::VERSION,
        request: bytes.finish(),
        value: None,
    };
    let mut bytes = Writer::new(keyed.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture") as usize);
    keyed.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).expect("keyed bytes");
    bytes.finish()
}

fn answer(reply: p::Reply) -> w::Final {
    let mut peer = Peer::started(&fixtures::settings());
    let bearer = fixtures::signed_in(&mut peer);
    let socket = peer.post(b"/jig/v1/request", request(), Some(&bearer));
    let Some(core::engine::party::In::Act { act, carrying: None, .. }) = peer.take_party() else {
        panic!("native lift")
    };
    let jig_domain_contract::ops::Actor::Party { reply: reply_to, .. } = act.by else { panic!("native lift") };
    let ask = jig_domain_people::PartyIntent { scope: act.scope, ops: act.ops, compound: act.compound };
    assert_eq!(
        ask,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::Lift { hold: u64::MAX, revision: u64::MAX, with_tasks: true }
        )
    );
    peer.answer_request(reply_to, reply);
    let limits = fixtures::limits().wire;
    let w::KeyedAnswer::FinalAnswer(record) =
        w::KeyedAnswer::decode(&limits, &mut Reader::new(peer.answered(socket).expect("durable reply")))
            .expect("envelope")
    else {
        panic!("final")
    };
    w::Final::decode(&limits, &mut Reader::new(record.record.as_ref())).expect("native answer")
}

#[test]
fn lift_and_lifted_cross_the_native_boundary_without_losing_the_count() {
    let w::Final::Done(done) = answer(p::Reply::Outcome(p::Outcome::Lifted { hold: u64::MAX, released: u32::MAX }))
    else {
        panic!("done")
    };
    let w::Outcome::Document(outcome) = &done.outcome else { panic!("owner") };
    let w::DocumentOutcome::Lifted(value) = &outcome.value else { panic!("lifted") };
    assert_eq!((value.hold, value.released), (u64::MAX, u32::MAX));
}

#[test]
fn both_hold_owners_and_the_independent_moved_revision_cross_the_native_boundary() {
    for owner in [p::HoldOwner::Party { person: u64::MAX }, p::HoldOwner::Task { task: u64::MAX }] {
        let w::Final::Refused(refused) = answer(p::Reply::Outcome(p::Outcome::refused(p::Refusal::Authority {
            lacking: p::Lack::HoldOwner { hold: u64::MAX, owner },
            proposable: None,
        }))) else {
            panic!("refused")
        };
        let w::Refusal::Authority(value) = &refused.refusal else { panic!("authority") };
        assert_eq!((&value.proposable), &None);
        let w::Lacking::HoldOwner(value) = &value.lacking else { panic!("hold owner") };
        assert_eq!(value.hold, u64::MAX);
        match (owner, (&value.owner)) {
            (p::HoldOwner::Party { person }, w::HoldOwner::Party(value)) => assert_eq!(value.person, person),
            (p::HoldOwner::Task { task }, w::HoldOwner::Task(value)) => assert_eq!(value.task, task),
            _ => panic!("owner kind preserved"),
        }
    }
    let w::Final::Refused(refused) = answer(p::Reply::Outcome(p::Outcome::refused(p::Refusal::Moved {
        now: p::Moved::PlacedHold { revision: u64::MAX },
    }))) else {
        panic!("refused")
    };
    let w::Refusal::Moved(value) = &refused.refusal else { panic!("moved") };
    assert_eq!(value.now.value, u64::MAX);
    let w::Moved::PlacedHold(value) = &value.what else { panic!("placed revision") };
    assert_eq!(value.revision, u64::MAX);
}

#[test]
fn placed_hold_documents_preserve_the_smallest_and_full_owner_facts() {
    for full in [false, true] {
        let number = if full { u64::MAX } else { 0 };
        let placed = d::PlacedLine {
            number,
            owner: if full { p::HoldOwner::Task { task: number } } else { p::HoldOwner::Party { person: number } },
            mode: if full { t::Mode::Drain } else { t::Mode::Stop },
            scope: if full { t::Scope::Project } else { t::Scope::Subtree { task: number } },
            reason: if full { Box::from([255; 32]) } else { Box::new([]) },
            placed_at: Wall::from_nanos(number),
            revision: number,
            lifted: full,
            may_lift: full,
        };
        let line = d::HoldPhaseLine {
            words: None,
            placed: Some(placed.clone()),
            circle: None,
            account: None,
            source: None,
            reason: t::Hold::Placed { hold: number },
            revision: number,
            before: d::PriorPhase::Waiting,
            escalation: None,
            tries: t::Tries::NONE,
            hold_wait_since: None,
        };
        let encoded = jig_protocol_engine_clients::translate::chips::held(&line);
        let mut bytes =
            Writer::new(encoded.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture") as usize);
        encoded.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).expect("hold bytes");
        let decoded = w::ChipHold::decode(&w::CEILINGS, &mut Reader::new(&bytes.finish())).expect("decode");
        assert_eq!(decoded, encoded);
        let value = decoded.placed.as_ref().expect("placed facts");
        assert_eq!(
            (value.number, value.revision, value.placed_at, value.lifted, value.may_lift),
            (number, number, number, full, full)
        );
        assert_eq!(value.reason.as_ref(), placed.reason.as_ref());
        assert!(matches!(
            ((&value.mode), (&value.scope)),
            (w::HoldMode::Stop, w::HoldScope::Subtree(_)) | (w::HoldMode::Drain, w::HoldScope::Project)
        ));
    }
}

#[test]
fn a_lift_capacity_diagnostic_keeps_the_hold_identity() {
    let value = p::CapacityRefusal {
        key: p::RequestKey { person: u64::MAX, key: [255; 16] },
        project: None,
        action: p::CapacityAction::Lift { hold: u64::MAX },
        at: Wall::EPOCH,
        cause: p::CapacityCause::Requests { limit: u32::MAX },
    };
    let record = jig_protocol_engine_clients::translate::deployment::person_refusal(&value);
    let w::PersonCapacityAction::Lift(action) = &record.action else { panic!("lift action") };
    assert_eq!(action.hold, u64::MAX);
    assert_eq!((&record.project), &None);
}
