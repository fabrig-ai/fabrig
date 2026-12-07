//! Repair settlements after the waiting state ends (temper/docs/design/domain/copies/holdings.md, 4).
use super::*;
use crate::tests::{adopted, domain, env, fixtures, outputs};
use crate::{CopyChange, CopyHolding, CopyRecord, CopyUpdate, FindingHolding, HoldingState};
use jig_domain_contract::{Up, topics};

const CHAT: u64 = 8;
const HEAD: [u8; 32] = [1; 32];
const MOVED: [u8; 32] = [2; 32];
const REPAIR: [u8; 32] = [3; 32];
const GENERATION: u64 = 2;

// A fresh acceptance already settles the holding. Restore the later change
// stages with a live holding to exercise their own settlement independently.
fn waiting() -> (Domain, ChangeRow) {
    let mut domain = domain();
    let repository = adopted();
    let mut row = fixtures::opening_row();
    row.repository = repository.provider;
    row.opened_source = Some(crate::ChangeSource { branch: b"temper/7/o8".as_slice().into(), at: None, finish: None });
    row.change.state = change::State::WaitingCopy { holder: CHAT, head: HEAD };
    let mut copy = CopyRecord::new(CHAT, tag(repository.provider.forge, repository.provider.repository), HEAD);
    copy.change = Some(CopyChange { task: row.task, offer: 1, landed: false, onto: None, commit: Some(HEAD) });
    copy.repair_holding = Some(CopyHolding {
        holding: FindingHolding::started(GENERATION, CHAT, env().wall),
        line: b"please repair this change".as_slice().into(),
    });
    outputs(&mut domain, Event::Restore { record: Stored::Repository(repository) });
    outputs(&mut domain, Event::Restore { record: Stored::Copy(Box::new(copy)) });
    outputs(&mut domain, Event::Restore { record: Stored::Change(Box::new(row.clone())) });
    (domain, row)
}

fn assert_settle(domain: &Domain, task: u64, out: &Queue<Request>) {
    let held = domain.copy(CHAT).expect("chat copy").repair_holding.as_ref().expect("repair holding");
    assert_eq!(
        (held.holding.generation, &held.holding.state, held.holding.due),
        (GENERATION, &HoldingState::Settled, None)
    );
    let subject = crate::CopyHoldingKind::Repair(task).subject();
    let settle = Request::Up(Up::Topics(topics::Up::Settle { task: CHAT, generation: GENERATION, subject }));
    let mut sent = false;
    let mut saved = false;
    for request in out {
        sent |= *request == settle;
        if let Request::Save { record: Stored::Copy(copy), .. } = request {
            saved |= copy.task == CHAT && copy.repair_holding.as_ref() == Some(held);
        }
    }
    assert!(sent, "settles the kept subject and generation in jig");
    assert!(saved, "keeps the settled copy record");
}

#[test]
fn holding_the_change_for_the_chat_again_settles_its_repair() {
    let (mut domain, mut row) = waiting();
    row.change = change::hold_copy(row.change, CHAT, MOVED, b"Change moved", env().wall).change;
    let mut out = Queue::uncapped();
    copy_repair::held(&mut domain, &row, &mut out);
    assert_settle(&domain, row.task, &out);
}

fn finishing() -> (Domain, ChangeRow, u64) {
    let (mut domain, mut row) = waiting();
    let worker = row.task.checked_add(1).expect("separate finish child");
    row.delegate = Some((worker, change::Delegate::Finish));
    row.copy_update = Some(Box::new(CopyUpdate {
        holder: CHAT,
        number: 2,
        head: HEAD,
        commit: REPAIR,
        base: HEAD,
        hook: true,
        readback: false,
    }));
    outputs(&mut domain, Event::Restore { record: Stored::Change(Box::new(row.clone())) });
    (domain, row, worker)
}

#[test]
fn a_refused_finish_settles_the_chats_repair() {
    let (mut domain, row, worker) = finishing();
    let mut out = Queue::uncapped();
    assert!(copy_repair::result(
        &mut domain,
        &env(),
        row.task,
        worker,
        change::Status::Failed,
        b"Hook refused",
        &mut out
    ));
    assert!(matches!(domain.copy(CHAT).expect("chat copy").due, Some(crate::CopyDue::Repair { head: HEAD, .. })));
    assert_settle(&domain, row.task, &out);
}

#[test]
fn a_stale_finish_settles_the_chats_repair_on_readback() {
    use temper_protocol_worker_wire::v1 as w;
    use w::Record as _;
    let (mut domain, row, worker) = finishing();
    let stale = w::FinishAnswer::Stale.encode(&w::CEILINGS).expect("stale answer encodes");
    let mut out = Queue::uncapped();
    assert!(copy_repair::result(&mut domain, &env(), row.task, worker, change::Status::Passed, &stale, &mut out));
    let kept = domain.copy(CHAT).expect("chat copy").repair_holding.as_ref().expect("repair holding");
    assert_eq!(kept.holding.state, HoldingState::Delivered, "a stale report still needs the branch readback");
    let mut pending = queue_turn_tests::pending(row.task);
    pending.branch = Some(MOVED);
    assert!(copy_repair::readback(&mut domain, &env(), &pending, &mut out));
    assert!(matches!(domain.copy(CHAT).expect("chat copy").due, Some(crate::CopyDue::Repair { head: MOVED, .. })));
    assert_settle(&domain, row.task, &out);
}

#[test]
fn landing_the_change_settles_its_repair() {
    let (mut domain, row) = waiting();
    let mut out = Queue::uncapped();
    copy_branch::finish_change(&mut domain, Some(CHAT), row.task, Some(REPAIR), &mut out);
    assert!(domain.copy(CHAT).expect("chat copy").change.expect("linked change").landed);
    assert_settle(&domain, row.task, &out);
}

#[test]
fn a_landing_repair_that_keeps_its_head_owes_a_new_gate_run() {
    use temper_protocol_worker_wire::v1 as w;
    use w::Record as _;
    let (mut domain, mut row, worker) = finishing();
    row.copy_update.as_mut().expect("accepted repair").commit = HEAD;
    let regate = crate::Regate {
        receipt: crate::ReceiptKey {
            project: 5,
            repository: row.repository,
            check: crate::Check::Gate(b"gate".as_slice().into()),
            key: [4; 32],
        },
        run: 3,
        taken: None,
    };
    row.copy_landing_repair = Some(Box::new(crate::CopyLandingRepair {
        head: HEAD,
        handed: change::Handed {
            number: 1,
            landing: 9,
            round: 1,
            ask: change::Ask::Repair { gate: 0, candidate: MOVED, below: None, settled: None },
        },
        run: Some(2),
        regate: Some(regate.clone()),
        words: b"Gate run 3".as_slice().into(),
    }));
    outputs(&mut domain, Event::Restore { record: Stored::Change(Box::new(row.clone())) });
    let passed = w::FinishAnswer::Passed(w::Pushed { commit: Some(HEAD) }).encode(&w::CEILINGS).expect("push receipt");
    let mut out = Queue::uncapped();
    assert!(copy_repair::result(&mut domain, &env(), row.task, worker, change::Status::Passed, &passed, &mut out));
    assert_eq!(domain.change(row.task).expect("change with repair taken").regate, Some(regate));
    assert_eq!(domain.copy(CHAT).expect("linked copy").due, None);
}
