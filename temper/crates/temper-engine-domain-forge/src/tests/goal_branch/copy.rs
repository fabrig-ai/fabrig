use super::*;

const HOLDER: u64 = 8;
const COPY: &[u8] = b"temper/7/p8";
const OFFER: &[u8] = b"temper/7/o8";
const OFFER_TAKING: u64 = TAKING + 1;
const OFFER_CLOSING: u64 = CLOSING + 1;
const RECORD: CopyRecord = CopyRecord {
    task: HOLDER,
    repository: tag(REPO.forge, REPO.repository),
    base: TIP,
    copy_head: TIP,
    offer_head: TIP,
};

fn holders(d: &mut Domain) {
    for (entry, branch) in [(TAKING, COPY), (OFFER_TAKING, OFFER)] {
        outputs(d, Event::Hold { entry, task: HOLDER, resource: name(branch), from: None });
    }
}

fn target_missing(d: &mut Domain, branch: &[u8]) -> Box<[Request]> {
    let (call, op) = fixtures::next_call(d);
    assert_eq!(op, Op::Read(Read::Branch { branch: branch.into() }));
    fixtures::answer(d, call, Err(Error::Missing))
}

fn landing_tip(d: &mut Domain) -> Box<[Request]> {
    target_missing(d, COPY);
    let (call, op) = fixtures::next_call(d);
    assert_eq!(op, Op::Read(Read::Branch { branch: b"main".as_slice().into() }));
    fixtures::answer(d, call, Ok(Answer::Commit(TIP)))
}

fn committed_write(d: &mut Domain, entry: u64, write: Write) -> Token {
    outputs(d, Event::Committed { entry });
    fixtures::answer_next(d, Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }));
    let (call, op) = fixtures::next_call(d);
    assert_eq!(op, Op::Write(write));
    call
}

fn make(d: &mut Domain, entry: u64, branch: &[u8]) -> Token {
    committed_write(d, entry, Write::CreateBranch { branch: branch.into(), commit: TIP })
}

fn made_at(d: &mut Domain, entry: u64, branch: &[u8]) {
    let call = make(d, entry, branch);
    fixtures::answer(d, call, Ok(Answer::Branch(BranchCreation::Created)));
}

fn take_second(d: &mut Domain) {
    target_missing(d, OFFER);
    outputs(d, Event::ContinueGoalBranch { task: HOLDER, entry: OFFER_TAKING });
}

#[test]
fn a_copy_is_taken_only_after_both_refs_use_one_landing_read() {
    let mut d = fresh_with_home_read();
    holders(&mut d);
    let saved = landing_tip(&mut d);
    let record = Request::Save { release: None, read_afresh: None, record: Stored::Copy(RECORD) };
    assert!(saved.contains(&record), "{saved:?}");
    assert!(d.copy_waiting(HOLDER));
    made_at(&mut d, TAKING, COPY);
    assert!(d.copy_waiting(HOLDER));
    take_second(&mut d);
    made_at(&mut d, OFFER_TAKING, OFFER);
    assert!(!d.copy_waiting(HOLDER));
}

#[test]
fn a_copy_restarts_after_the_base_read_without_reading_a_new_tip() {
    let mut before = fresh_with_home_read();
    holders(&mut before);
    let saved = landing_tip(&mut before);
    let mut after = fixtures::connected_domain();
    outputs(&mut after, Event::Restore { record: Stored::Repository(adopted()) });
    restore_goal(&mut after, &env(), HOLDER, name(OFFER));
    for request in saved {
        if let Request::Save {
            record: record @ (Stored::Copy(_) | Stored::Hold(_) | Stored::Entry { .. } | Stored::Writes(_)),
            ..
        } = request
        {
            outputs(&mut after, Event::Restore { record });
        }
    }
    restore_done(&mut after);
    target_missing(&mut after, COPY);
    // The restored outbox is already committed. It can start at its kept tip.
    fixtures::answer_next(
        &mut after,
        Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }),
    );
    let (call, op) = fixtures::next_call(&mut after);
    assert_eq!(op, Op::Write(Write::CreateBranch { branch: COPY.into(), commit: TIP }));
    fixtures::answer(&mut after, call, Ok(Answer::Branch(BranchCreation::Created)));
    take_second(&mut after);
    made_at(&mut after, OFFER_TAKING, OFFER);
    assert_eq!(after.copy(HOLDER), Some(&RECORD));
}

#[test]
fn finishing_a_copy_deletes_even_an_already_absent_ref() {
    let mut d = fresh_with_home_read();
    holders(&mut d);
    landing_tip(&mut d);
    made_at(&mut d, TAKING, COPY);
    take_second(&mut d);
    made_at(&mut d, OFFER_TAKING, OFFER);
    outputs(
        &mut d,
        Event::Release { task: HOLDER, root: GOAL, ending: ReleaseEnding::Done, reason: None, entry: CLOSING },
    );
    let call = committed_write(&mut d, CLOSING, Write::DeleteBranch { branch: OFFER.into() });
    fixtures::answer(&mut d, call, Err(Error::Missing));
    outputs(&mut d, Event::ContinueRelease { task: HOLDER, entry: OFFER_CLOSING });
    let call = committed_write(&mut d, OFFER_CLOSING, Write::DeleteBranch { branch: COPY.into() });
    fixtures::answer(&mut d, call, Ok(Answer::Done));
    let settled = outputs(&mut d, Event::ContinueRelease { task: HOLDER, entry: OFFER_CLOSING });
    assert!(settled.contains(&Request::Erase { key: Key::Copy(HOLDER) }), "{settled:?}");
    assert!(settled.contains(&Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: HOLDER }))));
}

fn lost_copy_make(d: &mut Domain, clock: &mut Env<Limits>, call: Token) -> Result<Token, Box<[Request]>> {
    // The client's find, the taking's conditional read and the remaking's find, then the retry.
    const STEPS_PER_EXPIRED_MAKE: u32 = 4;
    at_answer_call(d, clock, call, Err(Error::Timeout));
    *clock = outbox_room::later(clock, CLIENT.lifetime.saturating_add(CLIENT.clock_margin));
    fire_at(d, clock, clock.wall);
    for _ in 0..STEPS_PER_EXPIRED_MAKE {
        let (call, op) = at_call(d, clock);
        if op == Op::Write(Write::CreateBranch { branch: COPY.into(), commit: TIP }) {
            return Ok(call);
        }
        assert_eq!(op, Op::Read(Read::Branch { branch: COPY.into() }));
        let requests = at_answer_call(d, clock, call, Err(Error::Missing));
        for request in &requests {
            if let Request::MakeFailed { .. } = request {
                return Err(requests);
            }
        }
    }
    panic!("a missing ref retries or holds")
}

#[test]
fn a_copy_make_retries_at_its_base_then_holds_at_the_bound() {
    let mut d = fresh_with_home_read();
    holders(&mut d);
    landing_tip(&mut d);
    let mut clock = env();
    let mut call = make(&mut d, TAKING, COPY);
    for _ in 1..CLIENT.write_attempts {
        call = lost_copy_make(&mut d, &mut clock, call).expect("making retries before its bound");
    }
    let held = lost_copy_make(&mut d, &mut clock, call).expect_err("making held at its bound");
    assert!(
        held.contains(&Request::MakeFailed {
            task: HOLDER,
            resource: name(COPY),
            reason: b"forge timed out".as_slice().into(),
        }),
        "{held:?}"
    );
    assert!(d.copy_waiting(HOLDER));
}
