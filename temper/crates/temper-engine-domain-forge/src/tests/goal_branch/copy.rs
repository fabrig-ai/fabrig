use super::*;

const HOLDER: u64 = 8;
const COPY: &[u8] = b"temper/7/p8";
const OFFER: &[u8] = b"temper/7/o8";
const OFFER_TAKING: u64 = TAKING + 1;
const OFFER_CLOSING: u64 = CLOSING + 1;
fn marked_copy(requests: &[Request]) {
    assert!(requests.contains(&Request::Marked { tasks: Box::new([copy_subject(HOLDER)]) }), "{requests:?}");
}

#[test]
fn copy_subjects_are_disjoint_from_other_forge_subjects() {
    let tasks = [HOLDER, u64::from(u32::MAX), (1_u64 << 63_u32) - 1];
    for task in tasks {
        let subject = copy_subject(task);
        assert_eq!(copy_task(subject), Some(task));
        for bare in tasks {
            assert_ne!(subject, bare);
            assert_eq!(copy_task(bare), None);
        }
        for project in [0, adopted().project, u32::MAX] {
            for other in [
                CHATS_SUBJECT,
                OFFERS_SUBJECT,
                DIAL_SUBJECT,
                DEVICES_SUBJECT,
                DISMISSED_SUBJECT,
                APPROVALS_SUBJECT,
                temper_engine_domain_trials::TRIALS_SUBJECT,
                temper_engine_domain_ways::subject(project),
                decided_subject(project),
                status_subject(project),
                changes_subject(project),
                landings_subject(project, false),
                landings_subject(project, true),
                follows_subject(project),
            ] {
                if other != CHATS_SUBJECT {
                    assert_ne!(CHATS_SUBJECT, other);
                }
                assert_ne!(subject, other);
                assert_eq!(copy_task(other), None);
            }
        }
    }
}

#[test]
fn a_copy_subject_is_not_a_forge_panel() {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut change = fixtures::opening_row();
    let subject = copy_subject(HOLDER);
    change.task = subject;
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(change)) });
    assert_eq!(
        d.document(
            subject,
            jig_domain_people::ApplicationScope::Project(adopted().project),
            1,
            env().wall,
            &env().limits,
        ),
        None
    );
}

fn record() -> CopyRecord {
    CopyRecord::new(HOLDER, tag(REPO.forge, REPO.repository), TIP)
}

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
    let record = Request::Save { release: None, read_afresh: None, record: Stored::Copy(Box::new(record())) };
    assert!(saved.contains(&record), "{saved:?}");
    marked_copy(&saved);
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
    assert_eq!(after.copy(HOLDER), Some(&record()));
}

#[test]
fn cancelling_a_copy_deletes_even_an_already_absent_ref() {
    let mut d = fresh_with_home_read();
    holders(&mut d);
    landing_tip(&mut d);
    made_at(&mut d, TAKING, COPY);
    take_second(&mut d);
    made_at(&mut d, OFFER_TAKING, OFFER);
    let topic = Topic::Copy { holder: HOLDER };
    let subscriber = Subscriber {
        named: false,
        task: HOLDER,
        number: 9,
        topic: topic.clone(),
        own_change: None,
        goal_tasks: None,
        paths: Box::new([]),
    };
    d.subscriptions.insert((HOLDER, topic.clone()), subscriber).unwrap();
    outputs(
        &mut d,
        Event::Release { task: HOLDER, root: GOAL, ending: ReleaseEnding::Cancelled, reason: None, entry: CLOSING },
    );
    let call = committed_write(&mut d, CLOSING, Write::DeleteBranch { branch: OFFER.into() });
    fixtures::answer(&mut d, call, Err(Error::Missing));
    outputs(&mut d, Event::ContinueRelease { task: HOLDER, entry: OFFER_CLOSING });
    let call = committed_write(&mut d, OFFER_CLOSING, Write::DeleteBranch { branch: COPY.into() });
    fixtures::answer(&mut d, call, Ok(Answer::Done));
    let settled = outputs(&mut d, Event::ContinueRelease { task: HOLDER, entry: OFFER_CLOSING });
    assert!(settled.contains(&Request::Erase { key: Key::Copy(HOLDER) }), "{settled:?}");
    assert!(
        settled.contains(&Request::Erase { key: Key::Subscription { task: HOLDER, topic } }),
        "the cancelled chat's copy subscription goes with it"
    );
    assert!(d.subscriptions.is_empty());
    marked_copy(&settled);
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

const ATTEMPT: u64 = 5;
const AFTER: Commit = [31; 32];
const ONTO: Commit = [32; 32];

fn ready_copy(due: Option<CopyDue>) -> Domain {
    let mut d = fresh_with_home_read();
    holders(&mut d);
    landing_tip(&mut d);
    made_at(&mut d, TAKING, COPY);
    take_second(&mut d);
    made_at(&mut d, OFFER_TAKING, OFFER);
    d.copies.get_mut(&HOLDER).unwrap().due = due;
    d
}

fn copy_item(d: &Domain) -> items::Item {
    d.workspace_item(items::Seed {
        project: adopted().project,
        task: HOLDER,
        modify: true,
        parent: None,
        repository: REPO,
        run_branch: b"unused/r8".as_slice().into(),
        saved_branch: Some(b"unused/s8".as_slice().into()),
    })
    .expect("one copy item")
}

#[test]
fn a_copy_item_delivers_to_its_copy_and_offer() {
    let d = ready_copy(None);
    let item = copy_item(&d);
    assert!(item.delivers);
    assert_eq!(item.push.as_deref(), Some(COPY));
    assert_eq!(item.copy.expect("offer target").offer.as_ref(), OFFER);
    assert_eq!(item.landing, None);
}

fn claim_copy(d: &mut Domain, attempt: u64, start: Option<CopyDue>) {
    outputs(
        d,
        Event::Claim {
            task: HOLDER,
            attempt,
            writes: Box::new([name(COPY), name(OFFER)]),
            designs: Box::new([]),
            holders: Box::new([]),
        },
    );
    outputs(d, Event::CopyAssigned { task: HOLDER, turn: CopyTurn { attempt, start }, files: None });
}

fn facts() -> OfferFacts {
    OfferFacts {
        wake: false,
        way: Some(b"land".as_slice().into()),
        hook: None,
        title: b"A proofread copy".as_slice().into(),
        body: b"Checked words".as_slice().into(),
        finish: FinishHook::Other,
    }
}

fn admit_copy(
    d: &mut Domain,
    branch: &[u8],
    task: u64,
    attempt: u64,
    push: CopyPush,
) -> Result<Option<OfferAdmission>, Box<[u8]>> {
    d.admit_worker_push(
        &env(),
        &name(branch),
        Some(TIP),
        AFTER,
        Sender::Attempt { task, attempt },
        push,
        None,
        &mut Queue::uncapped(),
    )
}

#[test]
fn the_copy_accepts_its_live_holder_and_settles_only_its_own_head() {
    let mut d = ready_copy(None);
    claim_copy(&mut d, ATTEMPT, None);
    admit_copy(&mut d, COPY, HOLDER, ATTEMPT, CopyPush::default()).unwrap();
    assert_eq!(d.copy(HOLDER).unwrap().copy_head, TIP);
    let mut out = Queue::uncapped();
    d.observe(&name(COPY), Some(AFTER), Actor::Writer, env().wall, &mut out);
    marked_copy(&out.into_boxed());
    let copy = d.copy(HOLDER).unwrap();
    assert_eq!((copy.copy_head, copy.offer_head, copy.base, copy.offer.clone()), (AFTER, TIP, TIP, None));
}

#[test]
fn a_copy_keeps_its_turn_start_until_the_next_assignment() {
    for home_reported in [true, false] {
        let mut d = ready_copy(None);
        assert_eq!(d.copy(HOLDER).unwrap().last_turn_start(), None);
        claim_copy(&mut d, ATTEMPT, None);
        assert_eq!(d.copy(HOLDER).unwrap().last_turn_start(), Some(TIP));
        d.copies.get_mut(&HOLDER).unwrap().turn_files = Some(Box::new([1]));

        admit_copy(&mut d, COPY, HOLDER, ATTEMPT, CopyPush::default()).unwrap();
        d.observe(&name(COPY), Some(AFTER), Actor::Writer, env().wall, &mut Queue::uncapped());
        let copy = d.copy(HOLDER).unwrap();
        assert_eq!((copy.last_turn_start(), copy.copy_head), (Some(TIP), AFTER));
        let repository = copy.repository;

        // The turn may end without a matching report even after its push settled.
        let saved = if home_reported {
            CopySaved { tag: repository, outcome: CopyLanding::Landed { commit: AFTER } }
        } else {
            CopySaved { tag: repository + 1, outcome: CopyLanding::Unchanged }
        };
        outputs(
            &mut d,
            Event::CopyAnswered {
                task: HOLDER,
                attempt: ATTEMPT,
                work: Box::new(CopyWork {
                    unhanded: Box::new([]),
                    unhanded_more: 0,
                    saved: Box::new([saved]),
                    replayed: Box::new([]),
                }),
            },
        );
        outputs(&mut d, Event::Finished { task: HOLDER, attempt: ATTEMPT, lost: false });
        let copy = d.copy(HOLDER).unwrap();
        assert_eq!(copy.turn.is_none(), home_reported);
        assert!(copy.turn_files.is_none(), "the answered attempt no longer holds its file snapshot");
        assert_eq!((copy.last_turn_start(), copy.copy_head), (Some(TIP), AFTER));

        claim_copy(&mut d, ATTEMPT + 1, None);
        assert_eq!(d.copy(HOLDER).unwrap().last_turn_start(), Some(AFTER));
    }
}

#[test]
fn only_a_checked_offer_carries_delivery_facts_to_its_ref() {
    let mut d = ready_copy(None);
    claim_copy(&mut d, ATTEMPT, None);
    let mut offer = named_offer();
    let exit = offer.exit.as_mut().expect("resolved exit");
    exit.recipe = b"resolved recipe".as_slice().into();
    exit.spend = Some(105);
    exit.prompt = b"It lands after CI.".as_slice().into();
    assert_eq!(
        admit_copy(&mut d, OFFER, HOLDER, ATTEMPT, offer).unwrap(),
        Some(OfferAdmission { number: 1, way: Some(b"land".as_slice().into()), standing: false })
    );
    assert_eq!(d.copy(HOLDER).unwrap().next_offer, 2);
    assert_eq!(d.copy(HOLDER).unwrap().offer, None, "admission is not settlement");
    let mut out = Queue::uncapped();
    d.observe(&name(OFFER), Some(AFTER), Actor::Writer, env().wall, &mut out);
    marked_copy(&out.into_boxed());
    let row = d.copy(HOLDER).unwrap();
    let OfferFacts { title, body, finish, .. } = facts();
    let kept = row.offer.as_ref().expect("the offer settled");
    assert_eq!((kept.number, kept.commit, kept.state), (1, AFTER, CopyOfferState::Standing));
    assert_eq!((kept.base, &kept.title, &kept.body, kept.finish), (TIP, &title, &body, finish));
    assert_eq!((kept.way.as_deref(), kept.revision), (Some(b"land".as_slice()), 1));
    assert_eq!(kept.recipe.as_ref(), b"resolved recipe");
    assert_eq!(kept.spend, Some(105));
    assert_eq!(kept.prompt.as_ref(), b"It lands after CI.");
    assert_eq!(kept.kept_at, env().wall);
    assert!(!kept.wake && kept.landing.is_none() && kept.goals.is_empty() && kept.documents.is_none());
    assert!(kept.repairs.is_none() && kept.hook.is_none() && kept.recipe_digest.is_none());
    assert_eq!((row.copy_head, row.offer_head, row.next_offer), (TIP, AFTER, 2));
}

fn named_offer() -> CopyPush {
    CopyPush { offer: Some(facts()), rewind: false, exit: Some(Box::new(land_exit(1))) }
}

#[test]
fn the_ending_copy_writers_fresh_read_settles_an_offer_at_the_unchanged_tip() {
    use crate::writes::WriteState;

    let mut d = ready_copy(None);
    claim_copy(&mut d, ATTEMPT, None);
    let mut out = Queue::uncapped();
    let offer = name(OFFER);
    let admitted = admit_land(&mut d, (TIP, TIP), &mut out);
    assert_eq!(admitted.number, 1);
    assert_eq!(d.observe(&offer, Some(TIP), Actor::Writer, env().wall, &mut out), Seen::Current);
    assert!(d.copy(HOLDER).unwrap().offer.is_none(), "a keep at the same tip doesn't settle the offer");

    outputs(&mut d, Event::Finished { task: HOLDER, attempt: ATTEMPT, lost: false });
    outputs(&mut d, Event::Lost { task: HOLDER, attempt: ATTEMPT });
    // Other reads fill the client after the ending writer's reads were admitted.
    // The separate write readback then gets Busy, even though it asks for the same branch.
    for serial in 0..CLIENT.pending - 2 {
        outputs(
            &mut d,
            Event::Client(skein_forge_client::Event::Read {
                owner: root_read(u64::from(serial)).expect("background read owner"),
                repository: REPO,
                read: Read::Branch { branch: format!("other/{serial}").into_bytes().into_boxed_slice() },
            }),
        );
    }
    assert!(!d.client.has_room(), "no room for the separate write readback");
    let mut ending = None;
    for request in ready(&mut d) {
        if let Request::Call { call, op: Op::Read(Read::Branch { branch }), .. } = request
            && branch.as_ref() == OFFER
        {
            assert!(ending.replace(call).is_none(), "one read of the offer ref");
        }
    }
    let answered = fixtures::answer(&mut d, ending.expect("ending writer's read"), Ok(Answer::Commit(TIP)));
    assert!(d.hold(&offer).unwrap().writer.is_none(), "the ending writer's read released its slot");
    marked_copy(&answered);
    let written = d.nearest_write(&offer).unwrap();
    assert_eq!(written.state, WriteState::Confirmed);
    assert!(!d.inspection_write_readback(&offer, written.order), "no second read is needed to settle it");
    let standing = d.copy(HOLDER).unwrap().offer.as_ref().expect("visible standing offer");
    assert_eq!((standing.number, standing.state, standing.commit), (1, CopyOfferState::Standing, TIP));
}

fn land_exit(revision: u64) -> OfferExit {
    OfferExit {
        landing: None,
        goals: Box::default(),
        way: b"land".as_slice().into(),
        revision,
        recipe: Box::default(),
        recipe_digest: None,
        spend: None,
        prompt: Box::default(),
        offered_ways: Box::new([b"land".as_slice().into()]),
    }
}

fn admit_land(d: &mut Domain, heads: (Commit, Commit), out: &mut Queue<Request>) -> OfferAdmission {
    admit_land_with_wake(d, heads, false, out)
}

fn admit_land_with_wake(
    d: &mut Domain,
    (expected, commit): (Commit, Commit),
    wake: bool,
    out: &mut Queue<Request>,
) -> OfferAdmission {
    d.admit_worker_push(
        &env(),
        &name(OFFER),
        Some(expected),
        commit,
        Sender::Attempt { task: HOLDER, attempt: ATTEMPT },
        CopyPush { offer: Some(OfferFacts { wake, ..facts() }), rewind: false, exit: Some(Box::new(land_exit(1))) },
        None,
        out,
    )
    .unwrap()
    .expect("an offer answer")
}

#[test]
fn a_late_offer_write_keeps_its_number_without_superseding_a_newer_reoffer() {
    const NEXT: Commit = [48; 32];
    let mut d = ready_copy(None);
    claim_copy(&mut d, ATTEMPT, None);
    let mut out = Queue::uncapped();
    assert_eq!(admit_land_with_wake(&mut d, (TIP, AFTER), true, &mut out).number, 1);
    d.observe(&name(OFFER), Some(AFTER), Actor::Writer, env().wall, &mut out);
    assert!(d.copy(HOLDER).unwrap().offer(1).unwrap().wake);
    let pending = admit_land(&mut d, (AFTER, NEXT), &mut out);
    assert_eq!((pending.number, pending.standing), (2, false));
    let write = d.nearest_write(&name(OFFER)).unwrap();
    assert!(matches!(write.copy.as_deref(), Some(CopyWrite::Offer { number: Some(2), .. })));
    assert_eq!(d.copy(HOLDER).unwrap().next_offer, 3);

    let reoffered = domain::copy_branch::reoffer(&mut d, HOLDER, 1, land_exit(2), env().wall, &mut out);
    assert_eq!(reoffered, Some(3));
    d.observe(&name(OFFER), Some(NEXT), Actor::Writer, env().wall, &mut out);
    let row = d.copy(HOLDER).unwrap();
    assert_eq!((row.offer_head, row.next_offer), (NEXT, 4));
    let replacement = row.offer.as_ref().unwrap();
    assert_eq!((replacement.number, replacement.wake), (3, true));
    let mut recorded = false;
    for offer in &row.older_offers {
        if offer.number == pending.number {
            recorded = true;
        }
    }
    assert!(recorded, "the approved write is kept under its reserved number");
}

#[test]
fn only_a_standing_offer_matches_an_identical_delivery() {
    for state in [
        CopyOfferState::Standing,
        CopyOfferState::Superseded,
        CopyOfferState::Landed,
        CopyOfferState::Starting { task: 30 },
        CopyOfferState::Started { task: 30 },
        CopyOfferState::Retired,
    ] {
        let mut d = ready_copy(None);
        claim_copy(&mut d, ATTEMPT, None);
        let mut out = Queue::uncapped();
        assert_eq!(admit_land(&mut d, (TIP, AFTER), &mut out).number, 1);
        d.observe(&name(OFFER), Some(AFTER), Actor::Writer, env().wall, &mut out);
        d.copies.get_mut(&HOLDER).unwrap().mutable_offer(1).unwrap().state = state;
        let mut out = Queue::uncapped();
        let answer = admit_land(&mut d, (AFTER, AFTER), &mut out);
        let standing = state == CopyOfferState::Standing;
        assert_eq!(
            (answer.number, answer.way.as_deref(), answer.standing),
            (if standing { 1 } else { 2 }, Some(b"land".as_slice()), standing)
        );
        assert_eq!(d.copy(HOLDER).unwrap().next_offer, if standing { 2 } else { 3 });
        let mut wrote = false;
        for request in &out {
            if let Request::Save { record: Stored::Writes(row), .. } = request
                && row.name == name(OFFER)
            {
                wrote = true;
            }
        }
        assert_eq!(wrote, !standing, "a standing match admits no write");
    }
}

fn documents_at(d: &mut Domain, head: Option<Commit>) {
    outputs(
        d,
        Event::Restore {
            record: Stored::Documents(Documents {
                ending: None,
                unsaved_holding: None,
                work: HOLDER,
                reference: b"refs/temper/temper/7/d8".as_slice().into(),
                repository: REPO,
                source: None,
                head,
                saved: None,
            }),
        },
    );
}

#[test]
fn a_delivery_matches_the_standing_offer_only_while_commit_documents_and_wake_all_agree() {
    const DOCS: Commit = [56; 32];
    const NEXT_DOCS: Commit = [57; 32];
    // (name, first delivery: documents and wake, second delivery: documents and wake, the second's answer).
    let rows = [
        ("the same facts match the standing offer", (None, false), (None, false), (1, true)),
        ("the same facts with documents match it too", (Some(DOCS), true), (Some(DOCS), true), (1, true)),
        ("only the wake changing makes a new offer", (Some(DOCS), false), (Some(DOCS), true), (2, false)),
        ("only the wake dropping makes a new offer", (Some(DOCS), true), (Some(DOCS), false), (2, false)),
        ("only the documents moving makes a new offer", (Some(DOCS), true), (Some(NEXT_DOCS), true), (2, false)),
        ("only the first documents appearing makes a new offer", (None, true), (Some(DOCS), true), (2, false)),
    ];
    for (case, (first_docs, first_wake), (docs, wake), (number, standing)) in rows {
        let mut d = ready_copy(None);
        claim_copy(&mut d, ATTEMPT, None);
        documents_at(&mut d, first_docs);
        let mut out = Queue::uncapped();
        assert_eq!(admit_land_with_wake(&mut d, (TIP, AFTER), first_wake, &mut out).number, 1, "{case}");
        d.observe(&name(OFFER), Some(AFTER), Actor::Writer, env().wall, &mut out);
        documents_at(&mut d, docs);
        let mut second = Queue::uncapped();
        let answer = admit_land_with_wake(&mut d, (AFTER, AFTER), wake, &mut second);
        assert_eq!((answer.number, answer.standing), (number, standing), "{case}");
        if !standing {
            // The new offer's write carries its number, its wake and the documents it pins.
            let write = d.nearest_write(&name(OFFER)).unwrap();
            let Some(CopyWrite::Offer { number, facts, .. }) = write.copy.as_deref() else {
                panic!("{case}: an offer write")
            };
            assert_eq!((*number, facts.wake), (Some(2), wake), "{case}");
            let mut pinned = None;
            for request in &second {
                if let Request::Save { record: Stored::PendingOfferDocuments(row), .. } = request {
                    pinned = Some(row.commit);
                }
            }
            assert_eq!(pinned, docs, "{case}");
            assert_eq!(d.copy(HOLDER).unwrap().next_offer, 3, "{case}");
        }
    }
}

#[test]
fn an_offer_keeps_the_documents_head_its_delivery_checked_though_documents_are_saved_before_it_settles() {
    const CHECKED: Commit = [56; 32];
    const LATER: Commit = [57; 32];
    const HOOK: &[u8] = b"0123456789abcdef";
    let mut d = ready_copy(None);
    claim_copy(&mut d, ATTEMPT, None);
    documents_at(&mut d, Some(CHECKED));
    let base = d.copy(HOLDER).unwrap().base;
    let push = CopyPush {
        offer: Some(OfferFacts { hook: Some(HOOK.into()), ..facts() }),
        rewind: false,
        exit: Some(Box::new(land_exit(1))),
    };
    let mut out = Queue::uncapped();
    d.admit_worker_push(
        &env(),
        &name(OFFER),
        Some(TIP),
        AFTER,
        Sender::Attempt { task: HOLDER, attempt: ATTEMPT },
        push,
        None,
        &mut out,
    )
    .unwrap();
    // The forge's observation of the offer may come after the next documents save.
    documents_at(&mut d, Some(LATER));
    d.observe(&name(OFFER), Some(AFTER), Actor::Writer, env().wall, &mut out);
    let offer = d.copy(HOLDER).unwrap().offer.as_ref().expect("settled offer");
    assert_eq!(
        (offer.commit, offer.base, offer.documents, offer.hook.as_deref(), offer.finish),
        (AFTER, base, Some(CHECKED), Some(HOOK), FinishHook::Other)
    );
}

#[test]
fn pending_offer_documents_survive_restart_and_leave_with_the_settled_write() {
    const DOCS: Commit = [56; 32];
    for (confirmed, legacy) in [(true, false), (false, false), (true, true)] {
        let mut before = ready_copy(None);
        claim_copy(&mut before, ATTEMPT, None);
        let offer = name(OFFER);
        outputs(
            &mut before,
            Event::Restore {
                record: Stored::Documents(Documents {
                    ending: None,
                    unsaved_holding: None,
                    work: HOLDER,
                    reference: b"refs/temper/temper/7/d8".as_slice().into(),
                    repository: REPO,
                    source: None,
                    head: Some(DOCS),
                    saved: None,
                }),
            },
        );
        let mut out = Queue::uncapped();
        before
            .admit_worker_push(
                &env(),
                &offer,
                Some(TIP),
                AFTER,
                Sender::Attempt { task: HOLDER, attempt: ATTEMPT },
                named_offer(),
                None,
                &mut out,
            )
            .unwrap();
        let order = before.nearest_write(&offer).unwrap().order;
        let key = Key::PendingOfferDocuments { name: offer.clone(), order };
        let pending = PendingOfferDocuments { name: offer.clone(), order, commit: DOCS };
        let mut admitted = false;
        for ask in &out {
            if let Request::Save { record: Stored::PendingOfferDocuments(row), .. } = ask {
                assert_eq!(*row, pending);
                assert!(!admitted, "only one pending row per offer write");
                admitted = true;
            }
        }
        assert!(admitted, "the decision records the offer's documents commit");
        assert!(before.copy(HOLDER).unwrap().offer.is_none());

        let mut after = fixtures::connected_domain();
        outputs(&mut after, Event::Restore { record: Stored::Repository(adopted()) });
        restore_goal(&mut after, &env(), HOLDER, offer.clone());
        let mut restored_copy = record();
        restored_copy.next_offer = 7; // A legacy writer had not taken its number yet.
        if legacy {
            outputs(&mut after, Event::Restore { record: Stored::Copy(Box::new(restored_copy)) });
        }
        for ask in out.into_boxed() {
            if let Request::Save { record: Stored::Writes(mut row), .. } = ask {
                if legacy {
                    for entry in &mut row.entries {
                        if let Some(CopyWrite::Offer { number, .. }) = entry.copy.as_deref_mut() {
                            *number = None;
                        }
                    }
                }
                outputs(&mut after, Event::Restore { record: Stored::Writes(row) });
            } else if let Request::Save { record: record @ Stored::PendingOfferDocuments(_), .. } = ask {
                outputs(&mut after, Event::Restore { record });
            } else if let Request::Save { record: record @ Stored::Copy(_), .. } = ask
                && !legacy
            {
                outputs(&mut after, Event::Restore { record });
            }
        }
        restore_done(&mut after);
        fixtures::settle_home_reads(&mut after, &env(), TIP);
        assert!(after.copy(HOLDER).unwrap().offer.is_none());
        // Only the offer's own admission snapshot can provide DOCS after restart.
        let mut out = Queue::uncapped();
        after.finished(HOLDER, ATTEMPT, false, &mut out);
        let (call, op) = fixtures::next_call(&mut after);
        assert_eq!(op, Op::Read(Read::Branch { branch: OFFER.into() }));
        let settled = fixtures::answer(&mut after, call, Ok(Answer::Commit(if confirmed { AFTER } else { TIP })));
        assert!(settled.contains(&Request::Erase { key }));
        let copy = after.copy(HOLDER).unwrap();
        assert_eq!(copy.next_offer, if legacy { 8 } else { 2 });
        if confirmed {
            let kept = copy.offer.as_ref().expect("confirmed offer");
            assert_eq!((kept.commit, kept.documents, kept.number), (AFTER, Some(DOCS), if legacy { 7 } else { 1 }));
        } else {
            assert!(copy.offer.is_none());
        }
    }
}

fn refused_push(branch: &[u8], push: CopyPush, why: &[u8]) {
    let mut d = ready_copy(None);
    claim_copy(&mut d, ATTEMPT, None);
    let words = admit_copy(&mut d, branch, HOLDER, ATTEMPT, push).unwrap_err();
    assert!(skein_lib::bytes::find(&words, why).is_some(), "{words:?}");
}

#[test]
fn an_offer_ref_refuses_missing_delivery_facts() {
    refused_push(OFFER, CopyPush::default(), b"checked delivery");
}

#[test]
fn a_copy_ref_refuses_offer_facts() {
    refused_push(COPY, named_offer(), b"belong to the offer");
}

#[test]
fn an_offer_ref_refuses_rewinds() {
    refused_push(OFFER, CopyPush { offer: Some(facts()), rewind: true, exit: None }, b"only the copy ref");
}

#[test]
fn an_attempt_without_a_replay_cannot_rewind_the_copy() {
    refused_push(COPY, CopyPush { offer: None, rewind: true, exit: None }, b"didn't start with a replay");
}

#[test]
fn another_task_and_an_old_holder_attempt_cannot_push_either_ref() {
    let mut d = ready_copy(None);
    claim_copy(&mut d, ATTEMPT, None);
    for (branch, facts) in [(COPY, None), (OFFER, Some(facts()))] {
        for (task, attempt) in [(HOLDER + 1, ATTEMPT), (HOLDER, ATTEMPT - 1)] {
            let words =
                admit_copy(&mut d, branch, task, attempt, CopyPush { offer: facts.clone(), rewind: false, exit: None })
                    .unwrap_err();
            assert!(skein_lib::bytes::find(&words, b"holder's live attempt").is_some());
        }
    }
}

#[test]
fn a_replay_starts_at_due_and_only_its_settled_rewind_moves_the_base() {
    let due = Some(CopyDue::Replay { from: TIP, onto: ONTO });
    let mut d = ready_copy(due);
    let item = copy_item(&d);
    assert_eq!(item.start, items::Start::Replay { branch: COPY.into(), from: TIP, onto: ONTO });
    claim_copy(&mut d, ATTEMPT, due);
    admit_copy(&mut d, COPY, HOLDER, ATTEMPT, CopyPush { rewind: true, offer: None, exit: None }).unwrap();
    assert_eq!(d.copy(HOLDER).unwrap().due, due);
    d.observe(&name(COPY), Some(AFTER), Actor::Writer, env().wall, &mut Queue::uncapped());
    let row = d.copy(HOLDER).unwrap();
    assert_eq!((row.base, row.copy_head, row.due), (ONTO, AFTER, None));
}

#[test]
fn only_the_homes_replay_conflict_finishes_a_replay_without_moving() {
    let due = Some(CopyDue::Replay { from: TIP, onto: ONTO });
    let mut d = ready_copy(due);
    claim_copy(&mut d, ATTEMPT, due);
    outputs(&mut d, Event::Finished { task: HOLDER, attempt: ATTEMPT, lost: true });
    assert_eq!(d.copy(HOLDER).unwrap().due, due, "no answer leaves the replay due");
    let tag = tag(REPO.forge, REPO.repository);
    let conflict = b"conflicted.txt".as_slice();
    for (reported, still_due) in [(tag + 1, due), (tag, None)] {
        outputs(
            &mut d,
            Event::CopyAnswered {
                task: HOLDER,
                attempt: ATTEMPT,
                work: Box::new(CopyWork {
                    unhanded: Box::new([]),
                    unhanded_more: 0,
                    saved: Box::new([]),
                    replayed: Box::new([CopyReplayed { tag: reported, conflicts: Box::new([conflict.into()]) }]),
                }),
            },
        );
        assert_eq!(d.copy(HOLDER).unwrap().due, still_due);
    }
    let row = d.copy(HOLDER).unwrap();
    assert_eq!((row.base, row.copy_head), (TIP, TIP));
    assert_eq!(row.conflicts, Box::<[Box<[u8]>]>::from([conflict.into()]));
}

#[test]
fn a_repair_offer_names_the_change_and_head_assigned_to_its_turn() {
    let repair = CopyRepair { change: 18, head: ONTO };
    let due = Some(CopyDue::Repair { change: repair.change, head: repair.head });
    let mut d = ready_copy(due);
    let merge = items::Start::Merge { branch: COPY.into(), base: ONTO };
    assert_eq!(copy_item(&d).start, merge);
    assert_eq!(copy_item(&d).start, merge, "preparing another attempt does not consume a repair");
    claim_copy(&mut d, ATTEMPT, due);
    d.copies.get_mut(&HOLDER).unwrap().due = None;
    admit_copy(&mut d, OFFER, HOLDER, ATTEMPT, named_offer()).unwrap();
    d.observe(&name(OFFER), Some(AFTER), Actor::Writer, env().wall, &mut Queue::uncapped());
    assert_eq!(d.copy(HOLDER).unwrap().offer.as_ref().unwrap().repairs, Some(repair));
}

#[test]
fn a_copy_records_its_homes_unsuccessful_save_and_when_it_answered() {
    let due = Some(CopyDue::Replay { from: TIP, onto: ONTO });
    let mut d = ready_copy(due);
    let topic = Topic::Copy { holder: HOLDER };
    outputs(
        &mut d,
        Event::Subscribe {
            subscription: Subscriber {
                named: false,
                task: HOLDER,
                number: 9,
                topic: topic.clone(),
                own_change: None,
                goal_tasks: None,
                paths: Box::new([]),
            },
        },
    );
    claim_copy(&mut d, ATTEMPT, due);
    let tag = tag(REPO.forge, REPO.repository);
    let work = CopyWork {
        unhanded: Box::new([]),
        unhanded_more: 0,
        saved: Box::new([
            CopySaved { tag: tag + 1, outcome: CopyLanding::Unchanged },
            CopySaved { tag, outcome: CopyLanding::Moved },
        ]),
        replayed: Box::new([CopyReplayed { tag, conflicts: Box::new([b"conflict".as_slice().into()]) }]),
    };
    for count in [2, 0] {
        let out = outputs(&mut d, Event::CopyAnswered { task: HOLDER, attempt: ATTEMPT, work: Box::new(work.clone()) });
        let mut messages = skein_lib::List::with_capacity(2);
        for request in &out {
            if let Request::News {
                task: HOLDER,
                subscription: 9,
                topic: which,
                news: News::Copy { words, .. },
                class: Class::Kept,
            } = request
                && *which == topic
            {
                messages.push(words.as_ref()).unwrap();
            }
        }
        assert_eq!(messages.len(), count);
        if count != 0 {
            assert_eq!(
                messages.as_slice(),
                [b"Copy save stale: its branch moved".as_slice(), b"Copy replay conflicted"]
            );
        }
    }
    let row = d.copy(HOLDER).unwrap();
    assert_eq!(row.saved, Some(CopySave { at: env().wall, outcome: CopyLanding::Moved }));
    assert_eq!(row.copy_head, TIP);
}

#[test]
fn copy_save_failures_tell_their_reason_to_the_chat() {
    const DIAGNOSTIC: &[u8] = b"failed to update ref\nerror: failed to push some refs";
    let explained = |reason, output: &[u8]| {
        CopyLanding::Explained(CopyPushFailure {
            repository: Some(0),
            reason,
            diagnostic: CopyDiagnostic { output: output.into(), cut: 0 },
        })
    };
    for (outcome, expected) in [
        (
            explained(CopyPushReason::Workflows, b"refusing to allow a GitHub App to create or update workflow"),
            b"Copy save failed: GitHub refused the push: this change edits `.github/workflows/`, and temper's App on this installation lacks the Workflows permission. Grant it on the App's page on GitHub, or leave the workflow change out.".as_slice(),
        ),
        (explained(CopyPushReason::Broken, DIAGNOSTIC), b"Copy save failed: failed to update ref"),
        (explained(CopyPushReason::Refused, b""), b"Copy save failed: the push was refused"),
        (CopyLanding::Refused, b"Copy save refused"),
        (CopyLanding::Failed, b"Copy save failed"),
    ] {
        let mut d = ready_copy(None);
        let topic = Topic::Copy { holder: HOLDER };
        outputs(&mut d, Event::Subscribe { subscription: Subscriber {
            named: false, task: HOLDER, number: 9, topic: topic.clone(),
            own_change: None, goal_tasks: None, paths: Box::new([]),
        }});
        claim_copy(&mut d, ATTEMPT, None);
        let tag = tag(REPO.forge, REPO.repository);
        let out = outputs(&mut d, Event::CopyAnswered { task: HOLDER, attempt: ATTEMPT, work: Box::new(CopyWork {
            unhanded: Box::new([]), unhanded_more: 0,
            saved: Box::new([CopySaved { tag, outcome: outcome.clone() }]), replayed: Box::new([]),
        }) });
        let mut messages = skein_lib::List::with_capacity(1);
        for request in &out {
            if let Request::News { task: HOLDER, subscription: 9, topic: which,
                news: News::Copy { words, .. }, class: Class::Kept,
            } = request && *which == topic {
                messages.push(words.as_ref()).unwrap();
            }
        }
        assert_eq!(messages.as_slice(), [expected]);
        let row = d.copy(HOLDER).unwrap();
        assert_eq!(row.saved, Some(CopySave { at: env().wall, outcome }));
        assert_eq!(row.copy_head, TIP);
    }
}

#[test]
fn catch_up_gives_the_idle_bound_to_each_restored_copy_holding() {
    use contract::resources::{IdleBound, Name as Resource, Up};
    use skein_lib::Duration;
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    let resource = |branch: &[u8]| Resource {
        connector: 1,
        path: Box::new([REPO.forge.to_be_bytes().into(), REPO.repository.to_be_bytes().into(), branch.into()]),
    };
    for (task, branch) in [(HOLDER, COPY), (HOLDER, OFFER), (GOAL, GOAL_BRANCH)] {
        d.resource_taken(resource(branch), fixtures::holder_context(task));
    }
    let requests = outputs(&mut d, Event::CatchUp);
    let mut count = 0_u32;
    for request in &requests {
        if let Request::Up(contract::Up::Resources(Up::IdleBound { .. })) = request {
            count = count.checked_add(1).unwrap();
        }
    }
    assert_eq!(count, 2, "only copy branches get an idle bound");
    for branch in [COPY, OFFER] {
        assert!(requests.contains(&Request::Up(contract::Up::Resources(Up::IdleBound {
            task: HOLDER,
            resource: resource(branch),
            bound: Some(IdleBound {
                span: Duration::from_secs(259_200),
                words: b"release it to keep it, or cancel it to close it.".as_slice().into(),
            }),
        }))));
    }
}

#[test]
fn a_copy_hold_names_its_idle_bound_to_jig_at_the_projects_span_but_a_goal_branch_hold_does_not() {
    use contract::resources::{IdleBound, Name as Resource, Up};
    use skein_lib::Duration;
    let mut d = fresh_with_home_read();
    let resource = |branch: &[u8]| Resource {
        connector: 1,
        path: Box::new([REPO.forge.to_be_bytes().into(), REPO.repository.to_be_bytes().into(), branch.into()]),
    };
    for (entry, task, branch, bounded) in [
        (TAKING, HOLDER, COPY, true),
        (OFFER_TAKING, HOLDER, OFFER, true),
        (TAKING + 2, GOAL, GOAL_BRANCH, false),
        (TAKING + 3, GOAL, COPY, false), // a holder other than the chat's own is no copy holding
    ] {
        let notice = contract::resources::Ask::Hold {
            task,
            resource: resource(branch),
            entry,
            context: fixtures::holder_context(task),
        };
        let requests = outputs(&mut d, Event::Ask(contract::Ask::Resources(notice)));
        let told = Request::Up(contract::Up::Resources(Up::IdleBound {
            task,
            resource: resource(branch),
            bound: Some(IdleBound {
                span: Duration::from_secs(259_200),
                words: b"release it to keep it, or cancel it to close it.".as_slice().into(),
            }),
        }));
        assert_eq!(requests.contains(&told), bounded, "{task} {branch:?}");
    }
}

#[test]
fn the_copy_read_counts_each_settled_save_after_the_offer_and_resets_for_the_next() {
    const NEXT: [u8; 32] = [6; 32];
    for answer_first in [false, true] {
        let mut d = ready_copy(None);
        let row = d.copies.get_mut(&HOLDER).unwrap();
        row.offer = Some(CopyOffer {
            wake: false,
            landing: None,
            kept_at: env().wall,
            goals: Box::default(),
            documents: None,
            number: 1,
            commit: TIP,
            base: TIP,
            title: "é".repeat(61).into_bytes().into_boxed_slice(),
            body: Box::new([]),
            finish: FinishHook::Same,
            repairs: None,
            state: CopyOfferState::Standing,
            way: Some(b"land".as_slice().into()),
            revision: 0,
            recipe: Box::new([]),
            spend: None,
            prompt: Box::new([]),
            hook: None,
            recipe_digest: None,
        });
        row.next_offer = 2;
        let tag = row.repository;
        let view =
            |d: &Domain| d.copy_view(d.copy(HOLDER).unwrap(), adopted().project, 7, env().limits.name_bytes).unwrap();
        let shown = view(&d);
        assert_eq!(shown.branch.as_ref(), COPY);
        let offer = shown.offer.unwrap();
        assert_eq!(offer.title.as_ref(), "é".repeat(60).as_bytes());
        assert_eq!(offer.saves_after, 0);
        // A copy saves at the end of a turn, and its answer consumes that assignment.
        for (attempt, before, commit, saves) in [(ATTEMPT, TIP, AFTER, 1), (ATTEMPT + 1, AFTER, NEXT, 2)] {
            claim_copy(&mut d, attempt, None);
            let write = |d: &mut Domain| {
                d.observe(&name(COPY), Some(commit), Actor::Writer, env().wall, &mut Queue::uncapped());
            };
            let saved = |d: &mut Domain| {
                outputs(
                    d,
                    Event::CopyAnswered {
                        task: HOLDER,
                        attempt,
                        work: Box::new(CopyWork {
                            unhanded: Box::new([]),
                            unhanded_more: 0,
                            saved: Box::new([CopySaved { tag, outcome: CopyLanding::Landed { commit } }]),
                            replayed: Box::new([]),
                        }),
                    },
                );
            };
            d.admit_push(
                &env(),
                &name(COPY),
                Some(before),
                commit,
                Sender::Attempt { task: HOLDER, attempt },
                &mut Queue::uncapped(),
            )
            .unwrap();
            if answer_first {
                saved(&mut d);
            } else {
                write(&mut d);
            }
            assert_eq!(view(&d).offer.unwrap().saves_after, saves - 1);
            if answer_first {
                write(&mut d);
            } else {
                saved(&mut d);
            }
            let copy = view(&d);
            assert_eq!(copy.head, commit);
            assert_eq!(copy.offer.unwrap().saves_after, saves);
            outputs(&mut d, Event::Finished { task: HOLDER, attempt, lost: false });
        }
        let attempt = ATTEMPT + 2;
        claim_copy(&mut d, attempt, None);
        d.admit_worker_push(
            &env(),
            &name(OFFER),
            Some(TIP),
            NEXT,
            Sender::Attempt { task: HOLDER, attempt },
            named_offer(),
            None,
            &mut Queue::uncapped(),
        )
        .unwrap();
        let mut out = Queue::uncapped();
        d.observe(&name(OFFER), Some(NEXT), Actor::Writer, env().wall, &mut out);
        marked_copy(&out.into_boxed());
        let offer = view(&d).offer.unwrap();
        assert_eq!((offer.number, offer.commit, offer.saves_after), (2, NEXT, 0));
    }
}
