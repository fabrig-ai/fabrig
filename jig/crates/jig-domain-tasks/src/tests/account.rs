//! The pin belongs to the successful claim, separately from the creator's preference.
#![expect(clippy::disallowed_macros, reason = "unit tests build fixtures and inspect selected child events")]
use super::revisions::{Harness, task, to};
use crate::{Event, LlmChoice, ModelEffort, Models};
const TASK: u64 = 1;
const PREFERENCE: u32 = 41;
const SELECTED: u32 = 42;
const REJECTED: u32 = 43;

fn preparing() -> Harness {
    preparing_with(crate::Flags::PLAIN)
}

fn preparing_with(flags: crate::Flags) -> Harness {
    let mut h = Harness::new();
    let mut new = task(TASK, &[]);
    new.flags = flags;
    new.authority.models = Models::Named(1);
    new.llm = Some(LlmChoice {
        later: None,
        account: Some(PREFERENCE),
        main: Some(ModelEffort { model: 0, effort: None, speed: None }),
        subagents: Some(Box::new([])),
    });
    h.make(vec![new]);
    h.send(Event::Prepare { reply_to: to(), task: TASK });
    h
}
fn claim(h: &mut Harness, attempt: u64, account: u32, budget: u64) {
    h.send(Event::Claim {
        sources: None,
        fresh: None,
        session_end: None,
        offered: crate::Reasons::ALL,
        reasons: crate::Reasons::FIRST,
        reply_to: to(),
        task: TASK,
        attempt,
        resumed: false,
        budget,
        account: Some(account),
        writes: Box::new([]),
    });
}

#[test]
fn only_a_successful_claim_keeps_its_account() {
    let mut h = preparing();
    claim(&mut h, 1, REJECTED, 0);
    assert_eq!(h.domain.task(TASK).unwrap().agent().unwrap().kept_account, None);
    claim(&mut h, 1, SELECTED, 10);
    let claimed = h.domain.task(TASK).unwrap().clone();
    claim(&mut h, 1, REJECTED, 10);
    assert_eq!(h.domain.task(TASK).unwrap(), &claimed);
    let agent = claimed.agent().unwrap();
    assert_eq!(agent.kept_account, Some(SELECTED));
    assert_eq!(agent.run_reserved, 10);
    assert_eq!(claimed.agent().unwrap().llm.as_ref().unwrap().account, Some(PREFERENCE));
}

#[test]
fn kept_account_survives_restore_separately_from_preference() {
    let mut h = preparing();
    claim(&mut h, 1, SELECTED, 10);
    h.restart();
    let restored = h.domain.task(TASK).unwrap();
    assert_eq!(restored.agent().unwrap().kept_account, Some(SELECTED));
    assert_eq!(restored.agent().unwrap().llm.as_ref().unwrap().account, Some(PREFERENCE));
    assert_eq!((restored.attempt, restored.agent().unwrap().run_reserved, restored.numbers.reserved), (1, 10, 10));
}

#[test]
fn an_account_wait_releases_reserve_and_charges_once_without_a_try() {
    let mut h = preparing();
    claim(&mut h, 1, SELECTED, 10);
    let terminal = || Event::Activation {
        reads_project: false,
        reply_to: to(),
        task: TASK,
        attempt: 1,
        cause: crate::Cause::Priced { cumulative: 3 },
        end: crate::End::Recheck,
        saved: None,
        stopped: crate::RunStop::empty(),
    };
    h.send(terminal());
    h.send(terminal());
    let row = h.domain.task(TASK).unwrap();
    let agent = row.agent().unwrap();
    assert_eq!((agent.run_reserved, row.numbers.reserved, row.numbers.spent), (0, 0, 3));
    assert_eq!(agent.run_spent, 3);
    assert_eq!(row.tries(), crate::Tries::NONE);
    assert_eq!(row.phase, crate::Phase::Active(crate::Active::Due));
    assert_eq!(row.agent().unwrap().kept_account, Some(SELECTED));
    assert_eq!(h.domain.next_deadline(), None);
}

fn amend_choice(h: &mut Harness, account: Option<u32>) {
    let row = h.domain.task(TASK).unwrap();
    let message = row.last_message.checked_add(1).expect("test message room");
    let mut choice = row.agent().unwrap().llm.clone().unwrap();
    choice.account = account;
    h.send(Event::Amend {
        reads_project: false,
        operation: crate::Amend {
            funder: None,
            task: TASK,
            message,
            stop_run: false,
            amendment: Box::new(crate::Amendment {
                wake_mark: None,
                cadence: None,
                name: None,
                tracked: None,
                addressed: None,
                instructions: None,
                spec: None,
                wake: None,
                dependencies: None,
                authority: None,
                llm: Some(choice),
                release: None,
                reason: Box::new([]),
            }),
        },
        places: Box::new([]),
        reply_to: to(),
        by: crate::Party::Person(9),
    });
}

fn amended() -> (Harness, u64) {
    let mut h = preparing();
    claim(&mut h, 1, SELECTED, 10);
    let revision = h.domain.task(TASK).unwrap().revisions.spec;
    // The preference already names PREFERENCE; replacing the pin alone is a real edit.
    amend_choice(&mut h, Some(PREFERENCE));
    (h, revision)
}

#[test]
fn an_explicit_different_account_clears_the_pin_in_the_amendment() {
    let (h, _) = amended();
    assert_eq!(h.domain.task(TASK).unwrap().agent().unwrap().kept_account, None);
}

#[test]
fn replacing_a_pin_advances_the_spec_revision() {
    let (h, revision) = amended();
    assert_eq!(h.domain.task(TASK).unwrap().revisions.spec, revision.checked_add(1).expect("one amendment"));
}

#[test]
fn replacing_a_pin_retains_the_live_reservation() {
    let (h, _) = amended();
    assert_eq!(h.domain.task(TASK).unwrap().agent().unwrap().run_reserved, 10);
}

#[test]
fn a_cleared_account_pin_survives_restore() {
    let (mut h, _) = amended();
    h.restart();
    assert_eq!(h.domain.task(TASK).unwrap().agent().unwrap().kept_account, None);
}

#[test]
fn the_next_claim_keeps_the_replacement_account() {
    let (mut h, _) = amended();
    h.send(Event::Activation {
        reads_project: false,
        reply_to: to(),
        task: TASK,
        attempt: 1,
        cause: crate::Cause::Priced { cumulative: 0 },
        end: crate::End::Recheck,
        saved: None,
        stopped: crate::RunStop::empty(),
    });
    h.send(Event::Prepare { reply_to: to(), task: TASK });
    claim(&mut h, 2, PREFERENCE, 10);
    assert_eq!(h.domain.task(TASK).unwrap().agent().unwrap().kept_account, Some(PREFERENCE));
}

#[test]
fn a_choice_amendment_marks_the_live_requester_run_in_the_agent_part() {
    let mut h =
        preparing_with(crate::Flags { conversation: true, ended_by: crate::EndedBy::Requester, ..crate::Flags::PLAIN });
    claim(&mut h, 1, SELECTED, 10);
    h.send(Event::Started { task: TASK, attempt: 1 });
    let row = h.domain.task(TASK).unwrap();
    assert_eq!(row.phase, crate::Phase::Active(crate::Active::Running { attempt: 1 }));
    let before = row.agent().unwrap();
    assert!(!before.llm_changed);
    let mut next = before.llm.clone().unwrap();
    next.account = None;

    amend_choice(&mut h, None);

    let agent = h.domain.task(TASK).unwrap().agent().unwrap();
    assert_eq!(agent.llm.as_ref(), Some(&next));
    assert!(agent.llm_changed);
}

#[test]
fn clearing_the_preference_keeps_the_claimed_account() {
    let mut h = preparing();
    claim(&mut h, 1, SELECTED, 10);
    amend_choice(&mut h, None);
    assert_eq!(h.domain.task(TASK).unwrap().agent().unwrap().kept_account, Some(SELECTED));
}

#[test]
fn restoring_a_kept_account_does_not_repeat_claim_admission() {
    let h = preparing();
    let mut row = h.domain.task(TASK).unwrap().clone();
    row.agent_mut().unwrap().kept_account = Some(SELECTED);
    let mut fresh = crate::Domain::new(
        &h.env.limits,
        crate::tests::KEPT,
        91,
        1,
        crate::tests::charters(),
        crate::tests::catalogue(),
    );
    let mut out = skein_lib::Queue::uncapped();
    crate::step(&mut fresh, &h.env, Event::Restore { record: crate::Stored::Live(Box::new(row)) }, &mut out);
    assert!(out.is_empty());
    assert_eq!(fresh.task(TASK).unwrap().agent().unwrap().kept_account, Some(SELECTED));
}
