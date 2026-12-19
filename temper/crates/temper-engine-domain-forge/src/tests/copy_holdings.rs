//! Repair settlements after the waiting state ends.
use super::*;
use crate::tests::{adopted, domain, env, fixtures, outputs};
use crate::{CopyChange, CopyHolding, CopyRecord, CopyUpdate, FindingHolding, HoldingState};
use jig_domain_contract::{Up, topics};
use skein_lib::Wall;

const CHAT: u64 = 8;
const HEAD: [u8; 32] = [1; 32];
const LINKED: Wall = Wall::from_nanos(1);
const MOVED: [u8; 32] = [2; 32];
const REPAIR: [u8; 32] = [3; 32];
const GENERATION: u64 = 2;

fn waiting() -> (Domain, ChangeRow) {
    let mut domain = domain();
    let repository = adopted();
    let mut row = fixtures::opening_row();
    row.repository = repository.provider;
    row.opened_source = Some(crate::ChangeSource { branch: b"temper/7/o8".as_slice().into(), at: None, finish: None });
    row.change.state = change::State::WaitingCopy { holder: CHAT, head: HEAD, why: change::Repair::Ci };
    let mut copy = CopyRecord::new(CHAT, tag(repository.provider.forge, repository.provider.repository), HEAD);
    copy.change = Some(CopyChange {
        wake: Some(LINKED),
        task: row.task,
        offer: 1,
        landed: false,
        onto: None,
        commit: Some(HEAD),
    });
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
    row.change = change::hold_copy(row.change, CHAT, MOVED, change::Repair::Ci, b"Change moved", env().wall).change;
    let mut out = Queue::uncapped();
    copy_repair::held(&mut domain, &row, &mut out);
    assert_settle(&domain, row.task, &out);
}

fn update() -> CopyUpdate {
    CopyUpdate {
        wake: false,
        holder: CHAT,
        number: 2,
        head: HEAD,
        commit: REPAIR,
        base: HEAD,
        hook: true,
        readback: false,
    }
}

#[test]
fn accepting_a_repair_tells_the_chat_and_replaces_the_accept_action_until_applied() {
    use crate::{
        Class, CopyOffer, CopyOfferState, CopyRepair, CopyRepairProgress, FinishHook, News, Subscriber, Topic,
    };
    use temper_protocol_worker_wire::v1 as w;
    use w::Record as _;

    let (mut domain, row) = waiting();
    let task = row.task;
    let repository = adopted();
    let topic = Topic::Copy { holder: CHAT };
    let copy = domain.copies.get_mut(&CHAT).expect("linked chat");
    copy.offer = Some(CopyOffer {
        wake: false,
        landing: None,
        kept_at: env().wall,
        goals: Box::default(),
        documents: None,
        number: 2,
        commit: REPAIR,
        base: HEAD,
        finish: FinishHook::Other,
        title: b"A repaired gate".as_slice().into(),
        body: Box::default(),
        repairs: Some(CopyRepair { change: task, head: HEAD }),
        state: CopyOfferState::Standing,
        way: Some(b"land".as_slice().into()),
        revision: 1,
        recipe: Box::default(),
        recipe_digest: None,
        spend: None,
        prompt: Box::default(),
        hook: None,
    });
    copy.next_offer = 3;
    let subscriber = Subscriber {
        task: CHAT,
        number: 1,
        topic: topic.clone(),
        own_change: None,
        goal_tasks: None,
        paths: Box::default(),
        named: false,
    };
    domain.subscriptions.insert((CHAT, topic.clone()), subscriber).unwrap();
    assert_eq!(domain.offers(1, &[CHAT], env().wall).rows[0].number, 2);
    assert_eq!(domain.copy_repair_progress(CHAT, task), None);

    let mut out = Queue::uncapped();
    copy_repair::accept(&mut domain, &env(), task, update(), &mut out);
    assert_settle(&domain, task, &out);
    let words = format!("Repair offer 2 accepted; applying repair to change {task}.");
    let mut heard = false;
    let mut marked = false;
    for request in &out {
        if let Request::News {
            task: CHAT, topic: kept, news: News::Copy { words: sent, .. }, class: Class::Kept, ..
        } = request
        {
            heard |= kept == &topic && sent.as_ref() == words.as_bytes();
        }
        if let Request::Marked { tasks } = request {
            marked |= tasks.contains(&crate::OFFERS_SUBJECT);
        }
    }
    assert!(heard, "a quiet accepted receipt reaches the chat");
    assert!(marked, "attention is refreshed at acceptance");
    assert!(domain.offers(1, &[CHAT], env().wall).rows.is_empty());
    let read = |domain: &Domain| {
        domain.copy_view(domain.copy(CHAT).unwrap(), repository.project, CHAT, env().limits.name_bytes).unwrap()
    };
    let copy = read(&domain);
    assert!(copy.offer.is_none(), "the accepted offer is no longer actionable");
    assert_eq!(copy.change.unwrap().applying_repair, Some(2));
    let applying = CopyRepairProgress { change: task, offer: 2, applying: true };
    assert_eq!(domain.copy_repair_progress(CHAT, task), Some(applying));
    assert_eq!(domain.copy_repair_progress(CHAT, CHAT), Some(applying));
    assert_eq!(domain.copy_repair_progress(CHAT, task + 2), None);

    let worker = task + 1;
    domain.changes.get_mut(&task).unwrap().delegate = Some((worker, change::Delegate::Finish));
    let passed = w::FinishAnswer::Passed(w::Pushed { commit: Some(REPAIR) }).encode(&w::CEILINGS).unwrap();
    assert!(copy_repair::result(&mut domain, &env(), task, worker, change::Status::Passed, &passed, &mut out));
    assert_eq!(domain.copy_repair_progress(CHAT, task), Some(CopyRepairProgress { applying: false, ..applying }));
    let copy = read(&domain);
    assert!(copy.offer.is_none());
    let change = copy.change.unwrap();
    assert_eq!(change.applying_repair, None);
    assert_eq!(change.state.as_ref(), b"landing", "applying the repair does not land the change");
}

// Restore later stages with a live holding to exercise their own settlement independently.
fn finishing() -> (Domain, ChangeRow, u64) {
    let (mut domain, mut row) = waiting();
    let worker = row.task.checked_add(1).expect("separate finish child");
    row.delegate = Some((worker, change::Delegate::Finish));
    row.copy_update = Some(Box::new(update()));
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
    let copy = domain.copy(CHAT).expect("chat copy");
    assert!(matches!(copy.due, Some(crate::CopyDue::Repair { head: HEAD, .. })));
    assert_eq!(copy.change.unwrap().wake, Some(LINKED));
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
    let copy = domain.copy(CHAT).expect("chat copy");
    assert!(matches!(copy.due, Some(crate::CopyDue::Repair { head: MOVED, .. })));
    assert_eq!(copy.change.unwrap().wake, Some(LINKED));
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
    let copy = domain.copy(CHAT).expect("linked copy");
    assert_eq!(copy.due, None);
    let linked = copy.change.unwrap();
    assert_eq!((linked.offer, linked.commit, linked.wake), (2, Some(HEAD), None));
}

fn work_lines_of(out: &Queue<Request>, chat: u64) -> Vec<u64> {
    out.iter()
        .filter_map(|request| match request {
            Request::Save { record: Stored::Copy(copy), .. } if copy.task == chat => Some(copy.work_lines),
            _ => None,
        })
        .collect()
}

#[test]
fn work_line_numbers_belong_to_each_copy_and_continue_from_a_restored_count() {
    const OTHER: u64 = 9;
    const NONE: u64 = 10;
    let (mut domain, _) = waiting();
    let repository = adopted();
    let tag = tag(repository.provider.forge, repository.provider.repository);
    outputs(&mut domain, Event::Restore { record: Stored::Copy(Box::new(CopyRecord::new(OTHER, tag, HEAD))) });
    let mut out = Queue::uncapped();
    let numbers = [CHAT, CHAT, OTHER, CHAT, OTHER].map(|chat| domain.number_work_line(chat, &mut out));
    assert_eq!(numbers, [Some(1), Some(2), Some(1), Some(3), Some(2)], "each copy counts its own lines");
    assert_eq!(work_lines_of(&out, CHAT), [1, 2, 3], "each number is saved with its copy");
    assert_eq!(work_lines_of(&out, OTHER), [1, 2]);
    assert_eq!(domain.number_work_line(NONE, &mut out), None, "a task with no copy has no lines");

    let mut restored = domain.copy(CHAT).expect("chat copy").clone();
    assert_eq!(restored.work_lines, 3);
    let mut fresh = self::domain();
    outputs(&mut fresh, Event::Restore { record: Stored::Repository(repository) });
    outputs(&mut fresh, Event::Restore { record: Stored::Copy(Box::new(restored.clone())) });
    assert_eq!(fresh.number_work_line(CHAT, &mut out), Some(4), "a restore keeps counting where the copy stopped");

    restored.work_lines = u64::MAX;
    outputs(&mut fresh, Event::Restore { record: Stored::Copy(Box::new(restored)) });
    assert_eq!(fresh.number_work_line(CHAT, &mut Queue::uncapped()), None, "the count has no room past its last");
}

#[test]
fn a_chat_leaving_while_its_change_is_held_for_it_ends_the_hold_and_leaves_the_change_to_temper() {
    let (mut domain, mut row) = waiting();
    row.change = change::hold_copy(row.change, CHAT, HEAD, change::Repair::Ci, b"2 checks failed", env().wall).change;
    outputs(&mut domain, Event::Restore { record: Stored::Change(Box::new(row.clone())) });
    let held = domain.change(row.task).expect("held change").clone();
    assert!(
        matches!(&held.change.state, change::State::Held { hold, .. } if hold.cause == (change::Cause::Copy { holder: CHAT }))
    );
    assert_eq!(copy_repair::live_holder(&domain, &held), Some(CHAT), "the chat repairs it while it is there");

    let mut out = Queue::uncapped();
    copy_branch::released(&mut domain, &env(), CHAT, &mut out);

    assert!(domain.copy(CHAT).is_none(), "the chat's copy leaves with it");
    let freed = domain.change(row.task).expect("the change stays").clone();
    assert!(
        matches!(freed.change.state, change::State::WaitingCopy { holder: CHAT, head: HEAD, .. }),
        "the hold ends and the change waits where it was: {:?}",
        freed.change.state
    );
    assert_eq!(copy_repair::live_holder(&domain, &freed), None, "no chat is left to repair it: temper does");
    let mut woken = false;
    for request in &out {
        woken |= *request == Request::WakeProcedure { task: row.task };
    }
    assert!(woken, "the change's procedure is woken to take the repair itself");
}

#[test]
fn a_persons_yes_starts_the_repair_holding_the_chat_hears_then_defers_and_a_closing_chat_settles() {
    use crate::{Class, News, Subscriber, Topic};
    use jig_domain_contract::{ops::DeferUntil, topics::HoldingNews};
    let (mut domain, mut row) = waiting();
    row.person = Some(1);
    row.change = change::hold_copy(row.change, CHAT, HEAD, change::Repair::Ci, b"2 checks failed", env().wall).change;
    domain.copies.get_mut(&CHAT).expect("linked chat").repair_holding = None;
    outputs(&mut domain, Event::Restore { record: Stored::Change(Box::new(row.clone())) });
    let held = domain.change(row.task).expect("held change").clone();
    let kind = crate::CopyHoldingKind::Repair(row.task);
    let topic = Topic::Copy { holder: CHAT };
    let subscriber = Subscriber {
        task: CHAT,
        number: 1,
        topic: topic.clone(),
        own_change: None,
        goal_tasks: None,
        paths: Box::default(),
        named: false,
    };
    domain.subscriptions.insert((CHAT, topic), subscriber).unwrap();

    let mut out = Queue::uncapped();
    copy_repair::yes(&mut domain, env().wall, &held, &mut out);
    let kept = domain.copy(CHAT).unwrap().repair_holding.clone().expect("the yes starts a holding");
    assert_eq!((kept.holding.generation, &kept.holding.state), (1, &HoldingState::Delivered));
    let text = crate::commit_text(&HEAD);
    let start = skein_lib::bytes::concat(&[b"Person 1 asks you to repair it at ", &text, b": "]);
    assert!(kept.line.starts_with(&start));
    let mut offered = false;
    let mut woken = false;
    for request in &out {
        offered |= matches!(request, Request::Up(Up::Topics(topics::Up::Hold { task: CHAT, subject, generation: 1, wakes: true, .. })) if *subject == kind.subject());
        woken |= matches!(request, Request::News { task: CHAT, topic: Topic::Copy { holder: CHAT }, class: Class::Wakes, news: News::Copy { words, .. }, .. } if words.starts_with(format!("Person 1 asks you to repair change {} at ", row.task).as_bytes()));
    }
    assert!(offered, "jig is offered the holding under its subject, waking the chat");
    assert!(woken, "the chat is told in its words, waking it");

    let heard = Wall::from_nanos(7);
    let mut out = Queue::uncapped();
    domain.copy_holding_notice(CHAT, kind, 1, HoldingNews::Heard { attempt: 3, at: heard }, &mut out);
    let state = domain.copy(CHAT).unwrap().repair_holding.as_ref().unwrap().holding.clone();
    assert_eq!((state.state, state.due), (HoldingState::Heard { attempt: 3, at: heard }, None));

    let until = DeferUntil::Task { task: CHAT };
    let news = HoldingNews::Deferred { attempt: 3, until, words: b"waiting for checks".as_slice().into() };
    domain.copy_holding_notice(CHAT, kind, 1, news, &mut out);
    let deferred = &domain.copy(CHAT).unwrap().repair_holding.as_ref().unwrap().holding.state;
    assert_eq!(deferred, &HoldingState::Deferred { until, words: b"waiting for checks".as_slice().into() });

    let mut out = Queue::uncapped();
    copy_branch::released(&mut domain, &env(), CHAT, &mut out);
    assert!(domain.copy(CHAT).is_none());
    let settle = Request::Up(Up::Topics(topics::Up::Settle { task: CHAT, generation: 1, subject: kind.subject() }));
    assert!(out.into_boxed().contains(&settle), "closing the chat settles its repair holding");
}
