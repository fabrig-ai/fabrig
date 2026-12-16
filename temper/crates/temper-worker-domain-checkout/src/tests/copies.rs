use super::*;

const WORKSTREAM: &[u8] = b"holder";
const COPY: &[u8] = b"copy";
const OFFER: &[u8] = b"offer";
const OLD: Commit = Commit::new([1; 32]);
const OFFERED: Commit = Commit::new([2; 32]);
const NEXT: Commit = Commit::new([3; 32]);
const ONTO: Commit = Commit::new([4; 32]);
const FROM: Commit = Commit::new([5; 32]);
const CLIENT: Token = Token::new(1);
const REPLAY_LIMITS: Limits = Limits { conflicts: 2, path_bytes: 64, ..LIMITS };

fn copy(start: Start) -> Spec {
    let repo = Repository {
        copy: true,
        admit: true,
        start,
        push: Some(bytes(COPY)),
        save: Some(bytes(COPY)),
        expected: Some(OLD),
        offer: Some(crate::OfferTarget { branch: bytes(OFFER), expected: Some(OFFERED) }),
        ..repository(b"a", true)
    };
    spec(WORKSTREAM, Box::new([repo]))
}

fn saved() -> Spec {
    copy(Start::Saved { branch: bytes(COPY) })
}

fn branch_read(op: Op, destination: &[u8]) {
    let Op::Fetch { want: Want::Branch { branch }, .. } = op else { panic!("read {destination:?}: {op:?}") };
    assert_eq!(branch.as_ref(), destination);
}

fn end(h: &mut Harness, hold: Token, done: Done) -> Request {
    h.one(Event::Done { owner: hold, done })
}

fn grant(h: &mut Harness, hold: Token) -> Op {
    io(h.one(Event::PushAdmission { hold, answer: Ok(crate::Admitted::Push) }), hold)
}

fn push_of(op: Op, branch: &[u8], old: Commit, new: Commit, rewind: bool) {
    let Op::Push { branch: destination, expected, commit, rewind: forced, .. } = op else {
        panic!("leased push: {op:?}")
    };
    assert_eq!((destination.as_ref(), expected, commit, forced), (branch, Some(old), new, rewind));
}

fn question(hold: Token, branch: &[u8], expected: Commit, commit: Commit, admission: crate::Admission) -> Request {
    Request::AdmitPush {
        client: CLIENT,
        hold,
        repository: 0,
        branch: bytes(branch),
        expected: Some(expected),
        commit,
        admission,
    }
}

#[test]
fn a_saved_copy_starts_again_in_its_warm_workspace() {
    let mut h = Harness::new(LIMITS);
    let hold = h.ready(CLIENT.raw(), saved());
    h.one(Event::Release { hold });
    let (hold, op) = h.prepare(CLIENT.raw(), saved());
    branch_read(op, COPY);
    let Op::Point { .. } = h.next(hold, Done::Fetched { commit: OLD }) else { panic!("pin the start") };
    let Op::Counts { .. } = h.next(hold, Done::Succeeded) else { panic!("counts for the pin") };
    let Op::CheckOut { clean, keep_ignored, commit, .. } = h.next(hold, Done::Succeeded) else {
        panic!("reset the warm tree")
    };
    assert_eq!((clean, keep_ignored, commit), (true, true, OLD));
}

#[test]
fn parking_a_changed_copy_saves_unchecked_under_its_lease() {
    let mut h = Harness::new(LIMITS);
    let hold = h.ready(CLIENT.raw(), saved());
    let Op::Commit { always, snapshot, .. } = io(h.one(Event::Save { hold, message: message() }), hold) else {
        panic!("commit the park")
    };
    assert!(!always && snapshot.is_none(), "a save takes the tree without a delivery snapshot");
    branch_read(h.next(hold, Done::Committed { commit: NEXT }), COPY);
    assert_eq!(
        end(&mut h, hold, Done::Fetched { commit: OLD }),
        question(hold, COPY, OLD, NEXT, crate::Admission::Ordinary)
    );
    push_of(grant(&mut h, hold), COPY, OLD, NEXT, false);
    assert_eq!(
        end(&mut h, hold, Done::Succeeded),
        Request::Saved {
            client: CLIENT,
            outcome: Outcome::Pushed { documents: None, landings: Box::new([Landing::Landed { commit: NEXT }]) },
        }
    );
}

#[test]
fn an_unchanged_copy_parks_without_a_push() {
    let mut h = Harness::new(LIMITS);
    let hold = h.ready(CLIENT.raw(), saved());
    h.one(Event::Save { hold, message: message() });
    assert_eq!(
        end(&mut h, hold, Done::Unchanged),
        Request::Saved {
            client: CLIENT,
            outcome: Outcome::Pushed { documents: None, landings: Box::new([Landing::Unchanged]) }
        }
    );
}

fn preflight(h: &mut Harness, hold: Token, way: Option<Box<[u8]>>) {
    assert_eq!(
        h.one(Event::Push { way: way.clone(), hold, message: message() }),
        Request::CheckOfferWay { client: CLIENT, hold, repository: 0, branch: bytes(OFFER), way }
    );
}

fn checked(h: &mut Harness, hold: Token, way: Option<Box<[u8]>>) -> Op {
    preflight(h, hold, way);
    grant(h, hold)
}

#[test]
fn a_refused_way_stops_before_documents_or_copy_work() {
    const WORDS: &[u8] = b"deliver: name a way: land, milestone";
    let mut h = Harness::new(LIMITS);
    let hold = h.ready(CLIENT.raw(), with_documents());
    preflight(&mut h, hold, None);
    assert_eq!(
        h.one(Event::PushAdmission { hold, answer: Err(bytes(WORDS)) }),
        pushed(Landing::Unadmitted { words: bytes(WORDS) })
    );
    let Op::Documents { operation, .. } = checked(&mut h, hold, Some(bytes(b"land"))) else {
        panic!("a named retry can start documents");
    };
    assert_eq!(*operation, crate::documents::Operation::Scan);
}

#[test]
fn abort_withdraws_the_way_check_without_publishing() {
    let mut h = Harness::new(LIMITS);
    let hold = h.ready(CLIENT.raw(), saved());
    preflight(&mut h, hold, Some(bytes(b"land")));
    assert_eq!(
        h.step(Event::Abort { hold }).as_slice(),
        &[Request::WithdrawAdmission { client: CLIENT }, pushed(Landing::Aborted)]
    );
    assert!(h.step(Event::PushAdmission { hold, answer: Ok(crate::Admitted::Push) }).is_empty());
}

fn ask_offer(h: &mut Harness, hold: Token, op: Op, expected: Commit, commit: Commit, way: Option<Box<[u8]>>) {
    let Op::FinishHook { commit: checked_commit, .. } = op else { panic!("read the checked tree: {op:?}") };
    assert_eq!(checked_commit, commit);
    let finish = crate::FinishHook::Other;
    let hook = Some(bytes(b"cbb0a331444b0829194f6796e949bb088658d6f6"));
    branch_read(
        h.next(hold, Done::FinishHook { present: finish != crate::FinishHook::None, finish, hook: hook.clone() }),
        OFFER,
    );
    assert_eq!(
        end(h, hold, Done::Fetched { commit: expected }),
        question(
            hold,
            OFFER,
            expected,
            commit,
            crate::Admission::Offer { message: message(), finish, way, hook, goals: crate::goals::Delivery::None }
        )
    );
}

fn admitted_offer(h: &mut Harness, hold: Token, offer: crate::Offer) -> Op {
    io(h.one(Event::PushAdmission { hold, answer: Ok(crate::Admitted::Offer(offer)) }), hold)
}

fn pushed(landing: Landing) -> Request {
    Request::Pushed { client: CLIENT, outcome: Outcome::Pushed { documents: None, landings: Box::new([landing]) } }
}

fn way(number: u32, name: &[u8]) -> crate::Offer {
    crate::Offer { number, way: Some(bytes(name)) }
}

#[test]
fn a_checked_copy_lands_one_commit_on_copy_then_offer() {
    let mut h = Harness::new(LIMITS);
    let hold = h.ready(CLIENT.raw(), saved());
    let requested = Some(bytes(b"land"));
    checked(&mut h, hold, requested.clone());
    branch_read(h.next(hold, Done::Committed { commit: NEXT }), COPY);
    assert_eq!(
        end(&mut h, hold, Done::Fetched { commit: OLD }),
        question(hold, COPY, OLD, NEXT, crate::Admission::Ordinary)
    );
    push_of(grant(&mut h, hold), COPY, OLD, NEXT, false);
    let hook = h.next(hold, Done::Succeeded);
    ask_offer(&mut h, hold, hook, OFFERED, NEXT, requested);
    let offer = way(1, b"land");
    push_of(admitted_offer(&mut h, hold, offer.clone()), OFFER, OFFERED, NEXT, false);
    assert_eq!(end(&mut h, hold, Done::Succeeded), pushed(Landing::Offered { commit: NEXT, offer, copy_moved: true }));

    checked(&mut h, hold, Some(bytes(b"milestone")));
    let hook = h.next(hold, Done::Unchanged);
    ask_offer(&mut h, hold, hook, NEXT, NEXT, Some(bytes(b"milestone")));
    let offer = way(2, b"milestone");
    push_of(admitted_offer(&mut h, hold, offer.clone()), OFFER, NEXT, NEXT, false);
    assert_eq!(end(&mut h, hold, Done::Succeeded), pushed(Landing::Offered { commit: NEXT, offer, copy_moved: false }));
}

#[test]
fn the_saved_copy_is_offered_without_making_another_commit() {
    let mut h = Harness::new(LIMITS);
    let hold = h.ready(CLIENT.raw(), saved());
    // An unchecked push earlier in this hold leaves `unchecked` set, which
    // would force an empty commit on a non-copy repository's delivery.
    let Op::Commit { snapshot: Some(snapshot), .. } =
        io(h.one(Event::PushUnchecked { hold, deadline: Time::from_nanos(u64::MAX) }), hold)
    else {
        panic!("a snapshot for an unchecked push")
    };
    assert_eq!(snapshot.pushed, None);
    h.next(hold, Done::Committed { commit: NEXT });
    end(&mut h, hold, Done::Fetched { commit: OLD });
    grant(&mut h, hold);
    end(&mut h, hold, Done::Succeeded);
    let Op::Commit { always: false, snapshot: Some(snapshot), .. } = checked(&mut h, hold, Some(bytes(b"land"))) else {
        panic!("a copy never forces a new commit")
    };
    assert_eq!(snapshot.pushed, None);
    let hook = h.next(hold, Done::Unchanged);
    ask_offer(&mut h, hold, hook, OFFERED, NEXT, Some(bytes(b"land")));
    let offer = way(1, b"land");
    push_of(admitted_offer(&mut h, hold, offer.clone()), OFFER, OFFERED, NEXT, false);
    assert_eq!(end(&mut h, hold, Done::Succeeded), pushed(Landing::Offered { commit: NEXT, offer, copy_moved: false }));
}

#[test]
fn a_fresh_copy_offers_its_base_and_does_not_push_a_standing_match() {
    let mut h = Harness::new(LIMITS);
    let mut spec = copy(Start::Branch { branch: bytes(COPY) });
    spec.repositories[0].offer.as_mut().expect("offer destination").expected = Some(OLD);
    let hold = h.ready(CLIENT.raw(), spec);
    let offer = way(1, b"milestone");
    checked(&mut h, hold, offer.way.clone());
    let hook = h.next(hold, Done::Unchanged);
    ask_offer(&mut h, hold, hook, OLD, OLD, offer.way.clone());
    push_of(admitted_offer(&mut h, hold, offer.clone()), OFFER, OLD, OLD, false);
    assert_eq!(
        end(&mut h, hold, Done::Succeeded),
        pushed(Landing::Offered { commit: OLD, offer: offer.clone(), copy_moved: false })
    );

    checked(&mut h, hold, offer.way.clone());
    let hook = h.next(hold, Done::Unchanged);
    ask_offer(&mut h, hold, hook, OLD, OLD, offer.way.clone());
    assert_eq!(
        h.one(Event::PushAdmission { hold, answer: Ok(crate::Admitted::StandingOffer(offer.clone())) }),
        pushed(Landing::OfferStanding { commit: OLD, offer }),
    );
}

fn save_goals(h: &mut Harness, hold: Token, file: Option<&[u8]>, documents: Option<Commit>) -> Op {
    use crate::documents::{File, Operation};
    let scan = checked(h, hold, Some(bytes(b"milestone")));
    let Op::Documents { operation, .. } = scan else { panic!("scan the documents") };
    assert_eq!(*operation, Operation::Scan);
    let files: Box<[File]> = if let Some(bytes) = file {
        Box::new([File { name: crate::goals::FILE.into(), bytes: bytes.into() }])
    } else {
        Box::default()
    };
    let done = Done::DocumentFiles { files };
    if let Some(commit) = documents {
        let Op::Documents { operation, .. } = h.next(hold, done) else { panic!("commit the documents") };
        let Operation::Commit { .. } = *operation else { panic!("commit the documents") };
        let Request::AdmitPush { admission: crate::Admission::Documents { .. }, .. } =
            end(h, hold, Done::Committed { commit })
        else {
            panic!("admit the documents push")
        };
        let Op::Documents { operation, .. } = grant(h, hold) else { panic!("push the documents") };
        let Operation::Push { .. } = *operation else { panic!("push the documents") };
        let Request::TellDocuments { .. } = end(h, hold, Done::Succeeded) else { panic!("settle the documents push") };
    } else {
        assert_eq!(
            end(h, hold, done),
            Request::TellDocuments {
                client: CLIENT,
                hold,
                outcome: Box::new(Landing::Unchanged),
                phase: crate::DocumentsSavePhase::Delivery,
            }
        );
    }
    io(h.one(Event::DocumentsTold { hold, answer: Ok(()) }), hold)
}

fn with_documents() -> Spec {
    use crate::documents::Item;
    let mut spec = saved();
    spec.documents = Some(Box::new(Item {
        name: bytes(b"documents"),
        remote: bytes(b"org/repo.git"),
        git: None,
        identity: 1,
        account: None,
        reference: bytes(b"refs/temper/7/d7"),
        destination: None,
        start: None,
        writable: true,
        task: 4,
        run: 5,
    }));
    spec
}

#[test]
fn each_checked_offer_reads_the_goals_in_that_deliverys_documents() {
    use crate::goals::{Delivery, GoalsFault};
    const EXAMPLE: &[u8] = b"# Goals\n\n## shape: The store's new shape\nBudget: 20\n\nRewrite the store to the shape the draft names.\n\n## reads: Reads of the new shape\nAfter: shape\nBudget: 20\n\nThe reads the pages draw.\n";
    let mut h = Harness::new(LIMITS);
    let hold = h.ready(CLIENT.raw(), with_documents());
    let bad = b"# Goals\n\n## No colon";
    let mut previous_code = OLD;
    let mut previous_offer = OFFERED;
    let cases = [
        (NEXT, None, None, Delivery::None),
        (NEXT, Some(EXAMPLE), Some(Commit::new([6; 32])), Delivery::Read(crate::goals::read(EXAMPLE).unwrap())),
        (
            FROM,
            Some(bad.as_slice()),
            Some(Commit::new([7; 32])),
            Delivery::Fault(GoalsFault { line: 3, why: bytes(b"a goal begins with a line `## NAME: TITLE`") }),
        ),
    ];
    for (i, (code, file, documents, expected_goals)) in cases.into_iter().enumerate() {
        let op = save_goals(&mut h, hold, file, documents);
        let Op::Commit { .. } = op else { panic!("commit the copy") };
        let copy_moved = code != previous_code;
        let hook = if copy_moved {
            branch_read(h.next(hold, Done::Committed { commit: code }), COPY);
            assert_eq!(
                end(&mut h, hold, Done::Fetched { commit: previous_code }),
                question(hold, COPY, previous_code, code, crate::Admission::Ordinary)
            );
            push_of(grant(&mut h, hold), COPY, previous_code, code, false);
            h.next(hold, Done::Succeeded)
        } else {
            h.next(hold, Done::Unchanged)
        };
        let Op::FinishHook { .. } = hook else { panic!("inspect the checked tree") };
        let finish = crate::FinishHook::Same;
        branch_read(
            h.next(hold, Done::FinishHook { present: finish != crate::FinishHook::None, finish, hook: None }),
            OFFER,
        );
        assert_eq!(
            end(&mut h, hold, Done::Fetched { commit: previous_offer }),
            question(
                hold,
                OFFER,
                previous_offer,
                code,
                crate::Admission::Offer {
                    message: message(),
                    finish,
                    hook: None,
                    way: Some(bytes(b"milestone")),
                    goals: expected_goals,
                },
            )
        );
        let landing = if file == Some(bad.as_slice()) {
            let answer = Err(bytes(b"documents/goals.md:3: a goal begins with a line `## NAME: TITLE`"));
            let done = h.one(Event::PushAdmission { hold, answer });
            (
                done,
                Landing::Unadmitted {
                    words: bytes(b"documents/goals.md:3: a goal begins with a line `## NAME: TITLE`"),
                },
            )
        } else {
            let offer = way(u32::try_from(i + 1).expect("test row"), b"milestone");
            push_of(admitted_offer(&mut h, hold, offer.clone()), OFFER, previous_offer, code, false);
            previous_offer = code;
            (end(&mut h, hold, Done::Succeeded), Landing::Offered { commit: code, offer, copy_moved })
        };
        let (Request::Pushed { outcome: Outcome::Pushed { documents: Some(saved), landings }, .. }, landing) = landing
        else {
            panic!("end the delivery with documents and the offer result")
        };
        assert_eq!(*landings, [landing]);
        let expected = if let Some(commit) = documents { Landing::Landed { commit } } else { Landing::Unchanged };
        assert_eq!(*saved, crate::documents::Saved::Landing(Box::new(expected)));
        previous_code = code;
    }
}

fn applying(h: &mut Harness) -> Token {
    let previous = h.ready(CLIENT.raw(), saved());
    h.one(Event::Release { hold: previous });
    let (hold, op) = h.prepare(CLIENT.raw(), copy(Start::Replay { branch: bytes(COPY), from: FROM, onto: ONTO }));
    branch_read(op, COPY);
    let onto = h.next(hold, Done::Fetched { commit: OLD });
    let Op::Fetch { want: Want::Commit { commit: ONTO }, .. } = onto else { panic!("fetch exact onto") };
    let ancestry = h.next(hold, Done::Fetched { commit: ONTO });
    let Op::IsAncestor { ancestor: FROM, commit: OLD, .. } = ancestry else { panic!("check replay ancestry") };
    let checkout = h.next(hold, Done::IsAncestor { contains: true });
    let Op::CheckOut { commit: OLD, keep_ignored: true, .. } = checkout else { panic!("prepare old copy") };
    let replay = h.next(hold, Done::Succeeded);
    let Op::Replay { from: FROM, onto: ONTO, .. } = replay else { panic!("replay from the offer onto the landing") };
    hold
}

fn prepared_replay(h: &mut Harness, hold: Token, pin: Op, base: Commit, start: Commit) -> Prepared {
    let Op::Point { into: Into::Landing, commit, .. } = pin else { panic!("pin the copy base") };
    assert_eq!(commit, base);
    let Op::Counts { .. } = h.next(hold, Done::Succeeded) else { panic!("counts for the pin") };
    let Op::CheckOut { commit, keep_ignored: true, .. } = h.next(hold, Done::Succeeded) else {
        panic!("warm checkout after replay")
    };
    assert_eq!(commit, start);
    prepared(end(h, hold, Done::Succeeded))
}

#[test]
fn prepare_admits_and_pushes_the_rewind_before_starting_on_it() {
    let mut h = Harness::new(REPLAY_LIMITS);
    let hold = applying(&mut h);
    assert_eq!(
        end(&mut h, hold, Done::Replayed { commit: NEXT }),
        question(hold, COPY, OLD, NEXT, crate::Admission::Rewind)
    );
    push_of(grant(&mut h, hold), COPY, OLD, NEXT, true);
    let pin = h.next(hold, Done::Succeeded);
    let Prepared::Ready { replayed, .. } = prepared_replay(&mut h, hold, pin, ONTO, NEXT) else {
        panic!("ready after rewind")
    };
    assert!(replayed.is_empty());
}

#[test]
fn prepare_keeps_the_conflicted_copy_and_reports_its_paths() {
    let mut h = Harness::new(REPLAY_LIMITS);
    let hold = applying(&mut h);
    let files: Box<[Box<[u8]>]> = Box::new([bytes(b"src/conflicted")]);
    let pin = h.next(hold, Done::conflicted(files.clone(), false));
    let Prepared::Ready { replayed, conflicts, .. } = prepared_replay(&mut h, hold, pin, OLD, OLD) else {
        panic!("ready from old copy, with no push")
    };
    assert!(conflicts.is_empty());
    assert_eq!(replayed.as_ref(), [crate::Conflicts { repository: 0, files, cut: false }]);
}
