//! Documents push settlement.
use super::temper_revision::World;
use super::*;
use skein_fake_forge_domain::{api as raw, commit_count};
use skein_forge::api::{Commit, Error, Read};

const WORK: u64 = 7;
const ATTEMPT: u64 = 2;
const REFERENCE: &[u8] = b"refs/temper/temper/7/d7";
const FIRST: [u8; 32] = [5; 32];
const NEXT: [u8; 32] = [6; 32];
const SENDER: Sender = Sender::Attempt { task: WORK, attempt: ATTEMPT };

fn reference() -> Name {
    branch_name(REPO, REFERENCE)
}

fn explained() -> CopyLanding {
    CopyLanding::Explained(CopyPushFailure {
        repository: None,
        reason: CopyPushReason::Refused,
        diagnostic: CopyDiagnostic { output: b"draft.md is past its bound".as_slice().into(), cut: 0 },
    })
}

#[test]
fn a_documents_end_confirms_only_the_admitted_commit_and_is_idempotent() {
    let mut d = domain();
    let name = reference();
    let mut out = Queue::uncapped();
    let at = env().wall;
    d.admit_documents_push(&LIMITS, &name, None, None, FIRST, SENDER, DocumentsChange::default(), &mut out).unwrap();
    assert!(d.documents_push_waiting(&name, SENDER));
    assert!(d.documents(WORK).is_none());
    let outcome = CopyLanding::Landed { commit: FIRST };
    assert_eq!(
        d.tell_documents_push(at, &name, SENDER, CopyLanding::Landed { commit: NEXT }, None, &mut out),
        Err(b"the landed commit is not the admitted documents push".as_slice()),
    );
    assert!(d.documents_push_waiting(&name, SENDER));
    d.tell_documents_push(at, &name, SENDER, outcome.clone(), None, &mut out).unwrap();
    assert_eq!(d.nearest_write(&name).unwrap().state, WriteState::Confirmed);
    let row = Documents {
        unsaved_holding: None,
        ending: None,
        work: WORK,
        reference: REFERENCE.into(),
        repository: REPO,
        source: None,
        head: Some(FIRST),
        saved: Some(CopySave { at, outcome: outcome.clone() }),
    };
    assert_eq!(d.documents(WORK), Some(&row));
    let mut duplicate = Queue::uncapped();
    d.tell_documents_push(at, &name, SENDER, outcome, None, &mut duplicate).unwrap();
    assert!(duplicate.is_empty());
    assert!(!d.documents_push_waiting(&name, SENDER));
    d.admit_documents_push(&LIMITS, &name, Some(FIRST), None, NEXT, SENDER, DocumentsChange::default(), &mut out)
        .unwrap();
}

#[test]
fn a_first_documents_push_requires_an_absent_lease_and_parent() {
    let mut d = domain();
    let name = reference();
    for (lease, parent) in [(Some(FIRST), None), (None, Some(FIRST)), (Some(FIRST), Some(FIRST))] {
        let mut out = Queue::uncapped();
        let result =
            d.admit_documents_push(&LIMITS, &name, lease, parent, NEXT, SENDER, DocumentsChange::default(), &mut out);
        assert_eq!(
            result.expect_err("a first push cannot lease an existing commit").as_ref(),
            b"the expected head is not the documents' lease"
        );
        assert!(!d.documents_push_waiting(&name, SENDER));
    }
}

#[test]
fn a_failed_documents_push_stops_fencing_but_waits_for_full_ref_readback() {
    for (outcome, state) in [
        (CopyLanding::Moved, WriteState::Refused),
        (explained(), WriteState::Sent),
        (CopyLanding::Failed, WriteState::Sent),
    ] {
        let mut d = domain();
        let name = reference();
        let mut out = Queue::uncapped();
        let at = env().wall;
        d.admit_documents_push(&LIMITS, &name, None, None, FIRST, SENDER, DocumentsChange::default(), &mut out)
            .unwrap();
        d.tell_documents_push(at, &name, SENDER, outcome.clone(), None, &mut out).unwrap();
        assert_eq!(d.nearest_write(&name).unwrap().state, state);
        let row = d.documents(WORK).unwrap();
        assert_eq!(row.head, None);
        assert_eq!(row.saved, Some(CopySave { at, outcome }));
        assert!(!d.documents_push_waiting(&name, SENDER));
        assert_eq!(d.inspection_write_readback(&name, 1), state == WriteState::Sent);
    }
    let mut d = domain();
    let name = reference();
    let mut out = Queue::uncapped();
    d.admit_documents_push(&LIMITS, &name, None, None, FIRST, SENDER, DocumentsChange::default(), &mut out).unwrap();
    d.finished(WORK, ATTEMPT, true, &mut out);
    assert_eq!(d.nearest_write(&name).unwrap().state, WriteState::Uncertain);
    assert!(d.inspection_write_readback(&name, 1));
    assert!(d.documents(WORK).is_none());
}

#[expect(clippy::disallowed_types, reason = "the shared fake forge fixture takes its initial files as a Vec")]
fn world() -> World {
    const SEED: u64 = 1;
    let mut w = World::new(SEED, Vec::new());
    w.restart_rows(&[]);
    w.settle();
    w
}

fn ref_read() -> Read {
    Read::Ref { name: REFERENCE.into() }
}

fn push_ref(w: &mut World, commit: Commit, expected: Option<Commit>) {
    let expected = match expected {
        Some(commit) => Some(commit_count(&commit).unwrap()),
        None => None,
    };
    let git = raw::Git::PushRef { reference: REFERENCE.into(), commit: commit_count(&commit).unwrap(), expected };
    assert_eq!(w.call(raw::Op::Git(git)), Ok(raw::Answer::Pushed(raw::Pushed::Pushed)));
}

fn take_read(w: &mut World, expected: &Read) -> Token {
    w.tick(Duration::ZERO);
    let Some((call, repository, read)) = w.next() else { panic!("documents readback owed: {expected:?}") };
    assert_eq!(repository, REPO);
    assert_eq!(&read, expected);
    call
}

fn read(w: &mut World, expected: &Read) {
    let call = take_read(w, expected);
    let result = w.answer_for(REPO, expected);
    w.answer(call, result);
}

fn read_back(w: &mut World, tip: Option<Commit>, pushed: Commit) {
    read(w, &ref_read());
    if let Some(tip) = tip
        && tip != pushed
    {
        read(w, &Read::Commits { before: tip, after: pushed, page: 1 });
    }
}

fn admit(w: &mut World, before: Option<Commit>, after: Commit) {
    w.d.admit_documents_push(
        &LIMITS,
        &reference(),
        before,
        None,
        after,
        SENDER,
        DocumentsChange::default(),
        &mut Queue::uncapped(),
    )
    .unwrap();
}

fn tell(w: &mut World, outcome: CopyLanding, out: &mut Queue<Request>) {
    w.d.tell_documents_push(env().wall, &reference(), SENDER, outcome, None, out).unwrap();
}

fn repeated(w: &mut World, outcome: CopyLanding) {
    let mut out = Queue::uncapped();
    tell(w, outcome, &mut out);
    assert!(out.is_empty(), "a duplicate end decides nothing");
}

fn landed(w: &World, commit: Commit) {
    let row = w.d.documents(WORK).unwrap();
    assert_eq!(row.head, Some(commit));
    assert_eq!(row.saved, Some(CopySave { at: env().wall, outcome: CopyLanding::Landed { commit } }));
    assert_eq!(w.d.nearest_write(&reference()).unwrap().state, WriteState::Confirmed);
}

fn restart(w: &mut World, out: &Queue<Request>) {
    let mut rows = skein_lib::List::with_capacity(out.len());
    for request in out {
        if let Request::Save {
            record:
                record @ (Stored::Writes(_)
                | Stored::Documents(_)
                | Stored::PendingDocumentsChange(_)
                | Stored::Subscription(_)),
            ..
        } = request
        {
            rows.push(record.clone()).unwrap();
        }
    }
    w.restart_rows(rows.as_slice());
    w.tick(Duration::ZERO);
}

const DRAFT: &[u8] = b"draft.md";

#[test]
fn told_documents_failures_confirm_the_commit_beneath_the_ref_tip() {
    for outcome in [CopyLanding::Failed, explained()] {
        let mut w = world();
        let commit = w.advance(DRAFT, b"saved");
        admit(&mut w, None, commit);
        let tip = w.advance(DRAFT, b"another edit");
        push_ref(&mut w, tip, None);
        tell(&mut w, outcome.clone(), &mut Queue::uncapped());
        w.tick(Duration::ZERO);
        read_back(&mut w, Some(tip), commit);
        landed(&w, commit);
        repeated(&mut w, outcome);
    }
}

fn first_save(w: &mut World) -> Commit {
    let head = w.advance(DRAFT, b"first save");
    admit(w, None, head);
    push_ref(w, head, None);
    tell(w, CopyLanding::Landed { commit: head }, &mut Queue::uncapped());
    head
}

fn told_refusal(w: &mut World, before: Option<Commit>, tip: Option<Commit>, lost: bool, outcome: CopyLanding) {
    let commit = w.advance(DRAFT, b"next save");
    admit(w, before, commit);
    let mut saved = Queue::uncapped();
    tell(w, outcome.clone(), &mut saved);
    w.d.finished(WORK, ATTEMPT, lost, &mut saved);
    assert_eq!(w.d.nearest_write(&reference()).unwrap().state, WriteState::Sent);
    restart(w, &saved);
    assert_eq!(w.d.nearest_write(&reference()).unwrap().state, WriteState::Sent);
    read_back(w, tip, commit);
    assert_eq!(w.d.nearest_write(&reference()).unwrap().state, WriteState::Refused);
    let row = w.d.documents(WORK).unwrap();
    assert_eq!(row.head, before);
    assert_eq!(row.saved, Some(CopySave { at: env().wall, outcome: outcome.clone() }));
    repeated(w, outcome);
}

#[test]
fn a_told_first_save_refuses_a_missing_ref_after_restart() {
    told_refusal(&mut world(), None, None, true, explained());
}

#[test]
fn a_told_documents_failure_refuses_a_tip_without_its_commit() {
    let mut w = world();
    let elsewhere = w.tip();
    let head = first_save(&mut w);
    push_ref(&mut w, elsewhere, Some(head));
    told_refusal(&mut w, Some(head), Some(elsewhere), false, CopyLanding::Failed);
}

fn lost_before_restart(w: &mut World, before: Option<Commit>, commit: Commit) {
    admit(w, before, commit);
    let mut ending = Queue::uncapped();
    if let Some(record) = w.d.documents(WORK) {
        ending.push(Request::Save { record: Stored::Documents(record.clone()), read_afresh: None, release: None });
    }
    w.d.finished(WORK, ATTEMPT, true, &mut ending);
    restart(w, &ending);
}

fn loose_lease_refused(w: &mut World, leased: Option<Commit>, elsewhere: Commit) {
    let saved = w.d.documents(WORK).cloned();
    let commit = w.advance(DRAFT, b"might land");
    lost_before_restart(w, leased, commit);
    read_back(w, leased, commit);
    let write = w.d.nearest_write(&reference()).unwrap();
    assert_eq!(write.state, WriteState::Uncertain);
    assert_eq!(w.d.documents(WORK), saved.as_ref());
    assert!(w.d.inspection_write_readback(&reference(), write.order));
    w.settle(); // Finish the home's other reads from catch-up.

    push_ref(w, elsewhere, leased);
    w.tick(LIMITS.client.poll);
    read_back(w, Some(elsewhere), commit);
    assert_eq!(w.d.nearest_write(&reference()).unwrap().state, WriteState::Refused);
    assert_eq!(w.d.documents(WORK), saved.as_ref());
}

#[test]
fn a_lost_first_save_waits_for_a_tip_before_refusing() {
    let mut w = world();
    let elsewhere = w.tip();
    loose_lease_refused(&mut w, None, elsewhere);
}

#[test]
fn a_lost_documents_save_waits_at_its_leased_head() {
    let mut w = world();
    let elsewhere = w.tip();
    let head = first_save(&mut w);
    loose_lease_refused(&mut w, Some(head), elsewhere);
}

#[test]
fn a_lost_documents_push_is_confirmed_beneath_the_ref_tip() {
    let mut w = world();
    let commit = w.advance(DRAFT, b"might land");
    lost_before_restart(&mut w, None, commit);
    let tip = w.advance(DRAFT, b"another edit");
    push_ref(&mut w, tip, None);
    read_back(&mut w, Some(tip), commit);
    landed(&w, commit);
}

#[test]
fn a_failed_documents_read_leaves_the_entry_and_retries_the_ref() {
    let mut w = world();
    let commit = w.advance(DRAFT, b"saved");
    admit(&mut w, None, commit);
    push_ref(&mut w, commit, None);
    tell(&mut w, CopyLanding::Failed, &mut Queue::uncapped());
    let expected = w.d.documents(WORK).cloned();
    w.tick(Duration::ZERO);
    let call = take_read(&mut w, &ref_read());
    w.answer(call, Err(Error::Forbidden));
    assert_eq!(w.d.nearest_write(&reference()).unwrap().state, WriteState::Sent);
    assert_eq!(w.d.documents(WORK), expected.as_ref());
    assert!(w.next().is_none(), "failed reads back off");
    w.tick(LIMITS.client.poll);
    read(&mut w, &ref_read());
    landed(&w, commit);
}

#[test]
fn a_final_documents_save_reports_the_failure_and_keeps_the_head() {
    let name = reference();
    for (outcome, why) in [
        (CopyLanding::Moved, "their ref moved outside temper."),
        (explained(), "draft.md is past its bound."),
        (CopyLanding::Failed, "the push failed."),
        (
            CopyLanding::Explained(CopyPushFailure {
                repository: None,
                reason: CopyPushReason::Workflows,
                diagnostic: CopyDiagnostic { output: b"remote rejection".as_slice().into(), cut: 0 },
            }),
            "GitHub refused the push: this change edits `.github/workflows/`, and temper's App on this installation lacks the Workflows permission. Grant it on the App's page on GitHub, or leave the workflow change out.",
        ),
    ] {
        for (head, stay) in [(None, "They stay empty"), (Some(FIRST), "They stay at 050505050505")] {
            let mut d = domain();
            let mut out = Queue::uncapped();
            let at = env().wall;
            let topic = Topic::Copy { holder: WORK };
            let subscription = Subscriber {
                named: false,
                task: WORK,
                number: 1,
                topic: topic.clone(),
                own_change: None,
                goal_tasks: None,
                paths: Box::new([]),
            };
            step(&mut d, &env(), Event::Subscribe { subscription }, &mut out);
            if head.is_some() {
                d.admit_documents_push(&LIMITS, &name, None, None, FIRST, SENDER, DocumentsChange::default(), &mut out)
                    .unwrap();
                d.tell_documents_push(at, &name, SENDER, CopyLanding::Landed { commit: FIRST }, None, &mut out)
                    .unwrap();
            }
            d.documents_answered(at, &name, SENDER, outcome.clone(), &mut out);
            let row = d.documents(WORK).unwrap();
            assert_eq!(row.head, head);
            assert_eq!(row.saved, Some(CopySave { at, outcome: outcome.clone() }));
            let expected = format!(
                "Your documents weren't saved as run {WORK} ended: {why} {stay}; the edits since weren't kept."
            );
            let requests = out.into_boxed();
            let mut count = 0_u32;
            for request in &requests {
                if let Request::News { task: WORK, news: News::Copy { words, class: Class::Kept }, .. } = request {
                    assert_eq!(words.as_ref(), expected.as_bytes());
                    count += 1;
                }
            }
            assert_eq!(count, 1, "{requests:?}");
        }
    }
}

/// A goal designer's documents are the project's home repository's, named `documents`, writable from nothing, on
/// the ref of its own.
#[test]
fn a_designers_documents_item_is_the_homes_and_writable_on_its_own_ref() {
    let mut d = fixtures::connected_domain();
    let home = adopted();
    outputs(&mut d, Event::Restore { record: Stored::Repository(home.clone()) });
    let reference = routing::documents_reference(&home, WORK, WORK, LIMITS.name_bytes).expect("a bounded ref");
    assert_eq!(reference.as_ref(), REFERENCE);
    let item = d.documents_item(&home, b"documents".as_slice().into(), reference, None, true, None).expect("an item");
    assert_eq!((item.tag, item.provider), (tag(home.provider.forge, home.provider.repository), home.provider));
    assert_eq!((item.owner.as_ref(), item.repository.as_ref()), (home.owner.as_ref(), home.name.as_ref()));
    assert_eq!((item.name.as_ref(), item.reference.as_ref(), item.start), (b"documents".as_slice(), REFERENCE, None));
    assert!(item.writable && item.destination.is_none());
}

/// A run that ends with nothing to save makes no documents record and no ref write.
#[test]
fn a_run_ending_with_nothing_to_save_makes_no_documents_record_and_no_ref_write() {
    let mut d = domain();
    let name = reference();
    let mut out = Queue::uncapped();
    d.documents_answered(env().wall, &name, SENDER, CopyLanding::Unchanged, &mut out);
    assert!(d.documents(WORK).is_none());
    assert!(d.nearest_write(&name).is_none());
    assert!(out.is_empty(), "{:?}", out.into_boxed());
}

/// A final push told as failed waits for the run's end: the prior save stays until then, and the end keeps the
/// failure and starts the holding.
#[test]
fn a_told_final_push_failure_keeps_the_prior_save_until_the_run_ends() {
    let mut d = domain();
    let name = reference();
    let mut out = Queue::uncapped();
    let at = env().wall;
    d.admit_documents_push(&LIMITS, &name, None, None, FIRST, SENDER, DocumentsChange::default(), &mut out).unwrap();
    d.tell_documents_push(at, &name, SENDER, CopyLanding::Landed { commit: FIRST }, None, &mut out).unwrap();
    let before = d.documents(WORK).unwrap().saved.clone();
    d.admit_documents_push(&LIMITS, &name, Some(FIRST), None, NEXT, SENDER, DocumentsChange::default(), &mut out)
        .unwrap();
    d.tell_documents_push(at, &name, SENDER, CopyLanding::Failed, Some(DocumentsSavePhase::RunEnd), &mut out).unwrap();
    let waiting = d.documents(WORK).unwrap();
    assert_eq!(waiting.saved, before, "a told final push leaves the prior outcome until the end");
    assert!(waiting.unsaved_holding.is_none());
    assert_eq!(waiting.head, Some(FIRST));
    d.documents_answered(at, &name, SENDER, CopyLanding::Failed, &mut out);
    let ended = d.documents(WORK).unwrap();
    assert!(ended.ending.is_none());
    assert_eq!(ended.saved, Some(CopySave { at, outcome: CopyLanding::Failed }));
    assert_eq!(ended.head, Some(FIRST));
    assert_eq!(ended.unsaved_holding.as_ref().unwrap().holding.generation, 1);
}

/// An unsaved-documents holding is delivered, heard and settled in its own generation: a failure repeated while
/// it stands keeps it, a save with nothing to keep settles it once heard, and a failure after it makes the next.
#[test]
fn an_unsaved_documents_holding_survives_failure_and_settles_on_a_noop_delivery() {
    use jig_domain_contract::topics::HoldingNews;
    let mut d = domain();
    let name = reference();
    let mut out = Queue::uncapped();
    let at = env().wall;
    let run = |attempt| Sender::Attempt { task: WORK, attempt };
    let holding = |d: &Domain| d.documents(WORK).unwrap().unsaved_holding.clone().expect("a holding");
    let noop = |d: &mut Domain, attempt, out: &mut Queue<Request>| {
        d.tell_documents_push(at, &name, run(attempt), CopyLanding::Unchanged, Some(DocumentsSavePhase::Delivery), out)
            .unwrap();
    };
    let hear = |d: &mut Domain, generation, attempt, out: &mut Queue<Request>| {
        d.copy_holding_notice(WORK, CopyHoldingKind::Documents, generation, HoldingNews::Heard { attempt, at }, out);
    };
    d.documents_answered(at, &name, run(1), explained(), &mut out);
    let kept = holding(&d);
    assert_eq!((kept.holding.generation, &kept.holding.state), (1, &HoldingState::Delivered));
    assert_eq!(
        kept.line.as_ref(),
        format!("Your documents weren't saved as run {WORK} ended: draft.md is past its bound. They stay empty; the edits since weren't kept.")
            .as_bytes()
    );
    noop(&mut d, 2, &mut out);
    assert_eq!(holding(&d), kept, "a save without receipt settles nothing");
    hear(&mut d, 1, 2, &mut out);
    assert_eq!(holding(&d).holding.state, HoldingState::Heard { attempt: 2, at });
    noop(&mut d, 2, &mut out);
    assert_eq!(holding(&d).holding.state, HoldingState::Settled);

    d.documents_answered(at, &name, run(2), explained(), &mut out);
    hear(&mut d, 2, 3, &mut out);
    let owed = holding(&d);
    assert_eq!((owed.holding.generation, &owed.holding.state), (2, &HoldingState::Heard { attempt: 3, at }));
    d.documents_answered(at, &name, run(3), explained(), &mut out);
    assert_eq!(holding(&d), owed, "repeat failure keeps the same generation and receipt");
    d.documents_answered(at, &name, run(4), CopyLanding::Moved, &mut out);
    assert_eq!(holding(&d).holding.state, HoldingState::Settled, "a stale save is done once heard");
}

#[test]
fn a_moved_documents_ref_settles_on_its_first_receipt() {
    use jig_domain_contract::{
        Up,
        topics::{self, HoldingNews},
    };

    let mut d = domain();
    let at = env().wall;
    let holding = |d: &Domain| d.documents(WORK).unwrap().unsaved_holding.clone().expect("a holding").holding;
    d.documents_answered(at, &reference(), SENDER, CopyLanding::Moved, &mut Queue::uncapped());
    let offered = holding(&d);
    assert_eq!(offered.state, HoldingState::Delivered, "the stale save still has to be heard");

    let mut out = Queue::uncapped();
    let receiver = u32::try_from(ATTEMPT + 1).expect("the next attempt");
    d.copy_holding_notice(
        WORK,
        CopyHoldingKind::Documents,
        offered.generation,
        HoldingNews::Heard { attempt: receiver, at },
        &mut out,
    );
    let settled = holding(&d);
    assert_eq!(settled.state, HoldingState::Settled);
    assert_eq!(settled.due, None);
    let mut retired = false;
    for request in &out {
        if let Request::Up(Up::Topics(topics::Up::Settle { task: WORK, subject, generation })) = request
            && subject.as_ref() == b"unsaved documents"
            && *generation == offered.generation
        {
            retired = true;
            break;
        }
    }
    assert!(retired, "receipt retires the holding in jig as well");
}

#[test]
fn a_pending_correction_survives_restart_and_is_consumed_by_readback() {
    const READER: u64 = 9;
    for confirmed in [true, false] {
        let mut w = world();
        let first = first_save(&mut w);
        let subscription = Subscriber {
            named: false,
            task: READER,
            number: 1,
            topic: Topic::Documents { goal: WORK },
            own_change: None,
            goal_tasks: None,
            paths: Box::new([]),
        };
        let second = w.advance(DRAFT, b"a correction");
        let change = DocumentsChange {
            patch: b"--- a/draft.md\n+++ b/draft.md\n@@ -1 +1 @@\n-first save\n+a correction\n".as_slice().into(),
            files: Box::new([EditedDocument { name: DRAFT.into(), edit: DocumentEdit::Changed }]),
            cut: 0,
        };
        let mut out = Queue::uncapped();
        step(&mut w.d, &env(), Event::Subscribe { subscription }, &mut out);
        w.d.admit_documents_push(&LIMITS, &reference(), Some(first), None, second, SENDER, change.clone(), &mut out)
            .unwrap();
        let order = w.d.nearest_write(&reference()).unwrap().order;
        let key = Key::PendingDocumentsChange { work: WORK, order };
        let pending = PendingDocumentsChange { work: WORK, order, change: change.clone() };
        let mut admitted = false;
        for ask in &out {
            if let Request::Save { record: Stored::PendingDocumentsChange(row), .. } = ask {
                assert_eq!(*row, pending);
                assert!(!admitted, "only one pending row per correction");
                admitted = true;
            }
        }
        assert!(admitted, "the decision records the pending correction");
        if confirmed {
            push_ref(&mut w, second, Some(first));
        }
        tell(&mut w, CopyLanding::Failed, &mut out);
        for ask in &out {
            assert!(!matches!(ask, Request::News { .. } | Request::Erase { .. }));
        }
        restart(&mut w, &out);
        assert_eq!(w.corrections, []);
        assert!(!w.erased.contains(&key));
        if confirmed {
            read_back(&mut w, Some(second), second);
            landed(&w, second);
            assert_eq!(w.corrections, [(READER, first, second, Box::new(change))]);
        } else {
            read_back(&mut w, Some(first), second);
            assert_eq!(w.d.documents(WORK).unwrap().head, Some(first));
            assert_eq!(w.d.nearest_write(&reference()).unwrap().state, WriteState::Refused);
            assert_eq!(w.corrections, []);
        }
        let mut erased = false;
        for removed in &w.erased {
            if *removed == key {
                assert!(!erased, "one erasure per pending correction");
                erased = true;
            }
        }
        assert!(erased, "the decision consumes the pending correction");
        repeated(&mut w, CopyLanding::Failed);
    }
}

#[test]
fn start_documents_keeps_the_source_until_the_absent_lease_settles() {
    const CHAT: u64 = 2;
    const CHAT_REF: &[u8] = b"refs/temper/temper/7/d2";
    for read_back_first in [false, true] {
        let mut w = world();
        let offered = w.advance(DRAFT, b"at the offer");
        let chat_tip = w.advance(DRAFT, b"after the offer");
        let own = w.advance(DRAFT, b"at the work's save");
        w.event(Event::Restore {
            record: Stored::Documents(Documents {
                ending: None,
                unsaved_holding: None,
                work: CHAT,
                repository: REPO,
                reference: CHAT_REF.into(),
                head: Some(chat_tip),
                source: None,
                saved: None,
            }),
        });
        let mut out = Queue::uncapped();
        assert!(w.d.can_start_documents(WORK, CHAT, LIMITS.name_bytes));
        step(&mut w.d, &env(), Event::StartDocuments { task: WORK, source: CHAT, commit: offered }, &mut out);
        assert!(!w.d.can_start_documents(WORK, CHAT, LIMITS.name_bytes));
        let started = Documents {
            unsaved_holding: None,
            ending: None,
            work: WORK,
            repository: REPO,
            reference: REFERENCE.into(),
            head: Some(offered),
            source: Some(CHAT),
            saved: None,
        };
        assert_eq!(w.d.documents(WORK), Some(&started));
        let mut saved = None;
        for request in &out {
            if let Request::Save { record: Stored::Documents(row), .. } = request {
                saved = Some(row);
            }
        }
        assert_eq!(saved, Some(&started));

        let name = reference();
        let mut answer = Queue::uncapped();
        w.d.documents_answered(env().wall, &name, SENDER, CopyLanding::Unchanged, &mut answer);
        let unchanged = w.d.documents(WORK).unwrap();
        assert_eq!(unchanged.source, Some(CHAT));
        assert!(unchanged.saved.is_none(), "a no-op does not take ownership of an offered ref");
        for (lease, parent, after) in [
            (Some(offered), None, own),
            (Some(offered), Some(offered), own),
            (None, None, own),
            (None, Some(chat_tip), own),
            (None, Some(offered), offered),
        ] {
            assert!(
                w.d.admit_documents_push(
                    &LIMITS,
                    &name,
                    lease,
                    parent,
                    after,
                    SENDER,
                    DocumentsChange::default(),
                    &mut answer,
                )
                .is_err()
            );
        }
        assert!(answer.is_empty(), "a bad lease or parent admits no write");
        assert_eq!(w.d.documents(WORK), Some(&started));

        w.d.admit_documents_push(
            &LIMITS,
            &name,
            None,
            Some(offered),
            own,
            SENDER,
            DocumentsChange::default(),
            &mut out,
        )
        .unwrap();
        assert_eq!(w.d.nearest_write(&name).unwrap().operation, writes::Operation::Push { before: None, after: own },);
        assert_eq!(w.d.documents(WORK), Some(&started), "admission does not change the documents record");
        push_ref(&mut w, own, None);
        if read_back_first {
            tell(&mut w, CopyLanding::Failed, &mut out);
            assert_eq!(w.d.documents(WORK).unwrap().source, Some(CHAT));
            restart(&mut w, &out);
            read_back(&mut w, Some(own), own);
        } else {
            tell(&mut w, CopyLanding::Landed { commit: own }, &mut out);
        }
        landed(&w, own);
        let owned = w.d.documents(WORK).unwrap();
        assert_eq!(owned.source, None);
        assert_eq!(owned.reference.as_ref(), REFERENCE);
        let later = w.advance(DRAFT, b"another save");
        admit(&mut w, Some(own), later);
    }
}
