//! Plan reads over the fake forge, including faults at the connector boundary.
#![expect(clippy::disallowed_types, reason = "the fake forge harness uses ordinary Rust collections")]

use super::temper_revision::{World, file};
use super::*;
use skein_forge::api::{Answer, Commit, Entry, EntryKind, Error, Read};

const GOAL: u64 = 71;
const ROOT: &[u8] = b".goal";
const PLAN: &[u8] = b".goal/plan.md";

fn keep(w: &mut World, tip: Commit) {
    crate::goal_plan::keep(&mut w.d, GOAL, REPO, tip);
    w.event(Event::LimitsRaised);
    assert_eq!(
        w.plans.last(),
        Some(&KeptDocuments { work: GOAL, repository: REPO, commit: tip, state: KeptState::Reading })
    );
}

fn next(w: &mut World) -> Option<(Token, Read)> {
    for _ in 0_u32..100 {
        let (call, repository, read) = w.next()?;
        if matches!(&read, Read::File { path, .. } if path.starts_with(ROOT)) {
            assert_eq!(repository, REPO);
            return Some((call, read));
        }
        let answer = w.answer_for(repository, &read);
        w.answer(call, answer);
    }
    panic!("non-plan reads did not finish");
}

fn ask(w: &mut World, tip: Commit, name: &[u8]) -> (Token, Read) {
    let (call, read) = next(w).expect("a plan read");
    assert!(matches!(&read, Read::File { head, path, .. } if *head == tip && path.as_ref() == name), "{read:?}");
    (call, read)
}

fn listing(head: Commit, path: &[u8], entries: Vec<Entry>) -> Answer {
    Answer::Directory { head, path: path.into(), entries: entries.into(), truncated: false }
}

fn kept(w: &World, tip: Commit) -> (&[DocumentFile], u64) {
    let row = w.plans.last().expect("saved plan");
    assert_eq!((row.work, row.repository, row.commit), (GOAL, REPO, tip));
    assert_eq!(w.d.goal_plan(GOAL), Some(row));
    let KeptState::Kept { files, left } = &row.state else { panic!("not kept: {:?}", row.state) };
    (files, *left)
}

#[test]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "ordinary Rust file fixtures at all four bounds"
)]
fn goal_plan_keeps_bounded_markdown_in_name_order() {
    let mut tree = vec![file(b".goal/00-cut.md", b"cut"), file(b".goal/04-total.md", b"too many bytes")];
    for index in 0_u32..4 {
        tree.push(file(format!(".goal/0{index}-full.md").as_bytes(), &vec![b'x'; 65_536]));
    }
    for index in 10_u32..40 {
        tree.push(file(format!(".goal/{index}-empty.md").as_bytes(), b""));
    }
    tree.push(file(b".goal/ignored.txt", b"plain text"));
    tree.push(file(b".goal/nested/ignored.md", b"inside a directory"));
    let mut w = World::new(31, tree);
    let tip = w.tip();
    w.restore_home();
    keep(&mut w, tip);
    let (call, read) = ask(&mut w, tip, ROOT);
    let Answer::Directory { entries, .. } = w.answer_for(REPO, &read).unwrap() else { panic!("directory") };
    let mut entries = entries.into_vec();
    entries.extend([
        Entry { name: b"01-link.md".as_slice().into(), kind: EntryKind::Link },
        Entry { name: b"01-submodule.md".as_slice().into(), kind: EntryKind::Submodule },
        Entry { name: format!("01-{}.md", "x".repeat(123)).into_bytes().into(), kind: EntryKind::File },
    ]);
    let listed = entries.len();
    entries.reverse();
    w.answer(call, Ok(listing(tip, ROOT, entries)));
    let (call, _) = ask(&mut w, tip, b".goal/00-cut.md");
    w.answer(
        call,
        Ok(Answer::File {
            head: tip,
            path: b".goal/00-cut.md".as_slice().into(),
            bytes: vec![b'x'; 65_536].into(),
            truncated: true,
        }),
    );
    w.settle();
    let (files, left) = kept(&w, tip);
    let names: Vec<_> = files.iter().map(|f| f.name.as_ref()).collect();
    let expected: Vec<_> =
        (0_u32..4).map(|n| format!("0{n}-full.md")).chain((10_u32..38).map(|n| format!("{n}-empty.md"))).collect();
    assert_eq!(names, expected.iter().map(String::as_bytes).collect::<Vec<_>>());
    assert_eq!(files.iter().map(|f| f.bytes.len()).sum::<usize>(), 262_144);
    assert_eq!(left, u64::try_from(listed - files.len()).unwrap());
    assert_eq!(w.plans.len(), 2, "only intent and whole result are saved");
}

#[test]
#[expect(clippy::disallowed_macros, reason = "scripted retry assertions")]
fn goal_plan_retries_only_the_unanswered_read_with_capped_backoff() {
    let mut limits = env();
    limits.limits.client.read_attempts = 1;
    let mut w = World::with_env(32, vec![file(PLAN, b"first")], limits);
    w.restore_home();
    let tip = w.tip();
    keep(&mut w, tip);
    let (mut call, first) = ask(&mut w, tip, ROOT);
    for (answer, delay) in [
        (Err(Error::Unavailable), 1),
        (Ok(listing([9; 32], ROOT, Vec::new())), 2),
        (Ok(listing(tip, b"wrong", Vec::new())), 4),
        (Err(Error::Forbidden), 8),
        (Err(Error::Forbidden), 16),
        (Err(Error::Forbidden), 30),
        (Err(Error::Forbidden), 30),
    ] {
        w.answer(call, answer);
        assert_eq!(w.plans.len(), 1, "a failed listing is not an empty plan");
        w.tick(Duration::from_millis(delay * 1000 - 1));
        assert_eq!(next(&mut w), None, "backoff has not expired");
        w.tick(Duration::from_millis(1));
        let (retry, read) = ask(&mut w, tip, ROOT);
        assert_eq!(read, first);
        call = retry;
    }
    let answer = w.answer_for(REPO, &first);
    w.answer(call, answer);
    let (call, read) = ask(&mut w, tip, PLAN);
    w.answer(
        call,
        Ok(Answer::File {
            head: tip,
            path: b".goal/other.md".as_slice().into(),
            bytes: Box::new([]),
            truncated: false,
        }),
    );
    assert_eq!(w.plans.len(), 1);
    w.tick(Duration::from_secs(1));
    let (retry, repeated) = ask(&mut w, tip, PLAN);
    assert_eq!(repeated, read, "a good listing resets the backoff and only the file is retried");
    let answer = w.answer_for(REPO, &read);
    w.answer(retry, answer);
    assert_eq!(kept(&w, tip).0[0].bytes.as_ref(), b"first");
}

#[test]
fn a_goal_plan_restarts_at_its_saved_commit_and_can_be_replaced() {
    let mut w = World::new(33, Vec::new());
    w.restore_home();
    let empty = w.tip();
    let source = w.advance(PLAN, b"source");
    keep(&mut w, source);
    let (call, read) = ask(&mut w, source, ROOT);
    let answer = w.answer_for(REPO, &read);
    w.answer(call, answer);
    ask(&mut w, source, PLAN);
    let reading = w.plans.last().unwrap().clone();
    w.advance(PLAN, b"new tip");
    w.restart_with(Some(Stored::KeptDocuments(reading)));
    let (call, read) = ask(&mut w, source, ROOT);
    let answer = w.answer_for(REPO, &read);
    w.answer(call, answer);
    w.settle();
    assert_eq!(kept(&w, source).0[0].bytes.as_ref(), b"source");
    keep(&mut w, empty);
    w.settle();
    assert_eq!(kept(&w, empty), (&[][..], 0));
}

#[test]
#[expect(clippy::disallowed_macros, reason = "scripted task and repository erasure assertions")]
fn unname_and_repository_release_erase_goal_plans_and_ignore_late_answers() {
    for unname in [true, false] {
        let mut w = World::new(34, vec![file(PLAN, b"source")]);
        w.restore_home();
        let tip = w.tip();
        keep(&mut w, tip);
        let (call, read) = ask(&mut w, tip, ROOT);
        if unname {
            w.event(Event::Ask(jig_domain_contract::Ask::Resources(jig_domain_contract::resources::Ask::Unname {
                task: GOAL,
            })));
        } else {
            w.event(Event::ForgetAdoption { repository: REPO, restore: None });
        }
        assert_eq!(w.d.goal_plan(GOAL), None);
        assert!(w.erased.contains(&Key::KeptDocuments { work: GOAL }));
        let answer = w.answer_for(REPO, &read);
        w.answer(call, answer);
        w.settle();
        assert_eq!(w.plans.len(), 1, "the answer does not recreate the erased row");
        assert_eq!(w.d.goal_plan(GOAL), None);
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "fake forge tree and stored-row fixtures")]
fn released_documents_are_kept_from_the_pinned_root_and_erased_with_the_work() {
    const REFERENCE: &[u8] = b"refs/temper/temper/71/d71";
    let mut w = World::new(
        35,
        vec![
            file(b"z.md", b"last"),
            file(b"a.md", b"first"),
            file(b"skip.txt", b"not markdown"),
            file(b"nested/skip.md", b"not top-level"),
            file(PLAN, b"not the legacy plan"),
        ],
    );
    w.restore_home();
    let tip = w.tip();
    let mut documents = Documents {
        work: GOAL,
        repository: REPO,
        reference: REFERENCE.into(),
        head: None,
        saved: None,
        source: None,
        unsaved_holding: None,
        ending: None,
    };
    w.event(Event::Restore { record: Stored::Documents(documents.clone()) });
    w.event(Event::Release { task: GOAL, root: GOAL, ending: ReleaseEnding::Done, reason: None, entry: 1 });
    assert!(w.plans.is_empty(), "a release with no saved head keeps nothing");

    documents.head = Some(tip);
    w.event(Event::Restore { record: Stored::Documents(documents.clone()) });
    w.event(Event::Release { task: GOAL, root: GOAL, ending: ReleaseEnding::Done, reason: None, entry: 1 });
    let reading = w.plans.last().expect("a saved head starts a read at release").clone();
    assert_eq!(reading, KeptDocuments { work: GOAL, repository: REPO, commit: tip, state: KeptState::Reading });
    w.advance(b"a.md", b"not the saved head");
    w.restart_rows(&[Stored::KeptDocuments(reading), Stored::Documents(documents)]);
    w.settle();
    let (files, left) = kept(&w, tip);
    assert_eq!(left, 3);
    assert_eq!(
        files,
        [
            DocumentFile { name: b"a.md".as_slice().into(), bytes: b"first".as_slice().into() },
            DocumentFile { name: b"z.md".as_slice().into(), bytes: b"last".as_slice().into() }
        ]
    );
    w.event(Event::Unnamed { task: GOAL });
    assert_eq!(w.d.goal_plan(GOAL), None);
    assert_eq!(w.d.documents(GOAL), None);
    assert!(w.erased.contains(&Key::KeptDocuments { work: GOAL }));
    assert!(w.erased.contains(&Key::Documents { work: GOAL }));
}

#[test]
fn a_change_landed_from_the_goals_own_plan_branch_keeps_the_plan_at_its_source_head() {
    const BRANCH: &[u8] = b"temper/71/g71";
    let held = |ownership| Hold {
        name: branch_name(REPO, BRANCH),
        task: GOAL,
        writer: None,
        design_writers: Box::new([]),
        beside: None,
        caught_up: None,
        start_head: None,
        dot_goal: ownership,
        drift: None,
    };
    let tip = [9; 32];
    // The plan is kept for a landing from the goal's branch where the goal owns its plan, and for no other.
    for (ownership, source, head, goal, kept) in [
        (DotGoal::Goal, Some(BRANCH), Some(tip), Some(GOAL), true),
        (DotGoal::Project, Some(BRANCH), Some(tip), Some(GOAL), false),
        (DotGoal::Documents, Some(BRANCH), Some(tip), Some(GOAL), false),
        (DotGoal::Unrecorded, Some(BRANCH), Some(tip), Some(GOAL), false),
        (DotGoal::Goal, None, Some(tip), Some(GOAL), false),
        (DotGoal::Goal, Some(BRANCH), None, Some(GOAL), false),
        (DotGoal::Goal, Some(BRANCH), Some(tip), Some(GOAL + 1), false),
        (DotGoal::Goal, Some(b"temper/72/g72".as_slice()), Some(tip), Some(GOAL), false),
    ] {
        let mut w = World::new(36, Vec::new());
        w.restore_home();
        w.event(Event::Restore { record: Stored::Hold(held(ownership)) });
        let mut row = fixtures::opening_row();
        row.goal = goal;
        row.source = match source {
            Some(branch) => Some(Box::from(branch)),
            None => None,
        };
        row.source_head = head;
        crate::goal_plan::landed(&mut w.d, &row);
        let expected = KeptDocuments { work: GOAL, repository: REPO, commit: tip, state: KeptState::Reading };
        assert_eq!(w.d.goal_plan(GOAL), kept.then_some(&expected), "{ownership:?} {source:?} {head:?} {goal:?}");
    }
}
