use crate::{Missing, Parts, Preparation};
use skein_lib::List;
use temper_domain_parts as worker;
use temper_domain_parts::{Landed, Landing, Replayed, SavedRepository, Unhand, Unhanded, Work};
use temper_engine_domain_forge as forge;

fn empty_work() -> Work {
    Work {
        landed: Box::new([]),
        saved: None,
        documents: None,
        replayed: Box::new([]),
        unhanded: Box::new([]),
        unhanded_more: 0,
    }
}

fn empty_save() -> Work {
    Work { saved: Some(Box::new([])), ..empty_work() }
}

#[test]
fn an_absent_save_preserves_tags_and_an_empty_save_clears() {
    for (report, saved) in [(empty_work(), None), (empty_save(), Some(Box::<[u64]>::from([])))] {
        assert_eq!(Parts::from_work(report, None), Parts { saved, ..Parts::none() });
    }
}

#[test]
fn file_only_reports_preserve_tags_and_keep_their_evidence() {
    const DOCUMENT_HEAD: [u8; 32] = [8; 32];
    const OMITTED_FILES: u32 = 3; // Entries beyond the reported unhanded rows.
    let unhanded = Box::new([
        Unhanded { name: b"draft.md".as_slice().into(), why: Unhand::Refused { words: b"quota".as_slice().into() } },
        Unhanded { name: b"notes.md".as_slice().into(), why: Unhand::PastTurn },
    ]);
    let cases = [
        (
            "documents only",
            Work { documents: Some(Box::new(Landing::Landed { commit: DOCUMENT_HEAD })), ..empty_save() },
            Parts { documents: Some(Box::new(forge::CopyLanding::Landed { commit: DOCUMENT_HEAD })), ..Parts::none() },
        ),
        (
            "unhanded rows only",
            Work { unhanded: unhanded.clone(), ..empty_save() },
            Parts { copy: Some(Box::new(forge::CopyWork { unhanded, ..forge::CopyWork::default() })), ..Parts::none() },
        ),
        (
            "unhanded overflow only",
            Work { unhanded_more: OMITTED_FILES, ..empty_save() },
            Parts {
                copy: Some(Box::new(forge::CopyWork { unhanded_more: OMITTED_FILES, ..forge::CopyWork::default() })),
                ..Parts::none()
            },
        ),
    ];
    for (label, report, expected) in cases {
        assert_eq!(Parts::from_work(report, None), expected, "{label}");
    }
}

#[test]
fn an_unsuccessful_repository_save_with_documents_still_replaces_tags() {
    const REPOSITORY: u64 = 29;
    let report = Work {
        saved: Some(Box::new([SavedRepository { tag: REPOSITORY, from_saved: false, landing: Landing::Failed }])),
        documents: Some(Box::new(Landing::Unchanged)),
        ..empty_work()
    };
    let parts = Parts::from_work(report, None);
    assert_eq!(parts.saved, Some(Box::<[u64]>::from([])));
}

#[test]
fn landed_or_resumed_rows_keep_tags_but_all_outcomes_remain_ordered() {
    const LANDED_HEAD: [u8; 32] = [3; 32];
    const FAILED_REPOSITORY: u32 = 1; // Position in workspace order, not a deployment tag.
    const DIAGNOSTIC: &[u8] = b"remote: \xff worktree rejected\n";
    const CUT: u64 = 23; // Bytes the worker discarded before this tail.
    const SAVE_ROWS: u32 = 14; // Fresh and resumed rows for each of the seven outcomes.
    let conflicts: Box<[Box<[u8]>]> = Box::new([b"z.rs".as_slice().into(), b"a.rs".as_slice().into()]);
    let failed = worker::PushFailure {
        repository: Some(FAILED_REPOSITORY),
        reason: worker::PushReason::Workflows,
        diagnostic: worker::PushDiagnostic::new(DIAGNOSTIC, CUT),
    };
    let explained = forge::CopyPushFailure {
        repository: Some(FAILED_REPOSITORY),
        reason: forge::CopyPushReason::Workflows,
        diagnostic: forge::CopyDiagnostic { output: DIAGNOSTIC.into(), cut: CUT },
    };
    let pairs = [
        (30, 18, Landing::Landed { commit: LANDED_HEAD }, forge::CopyLanding::Landed { commit: LANDED_HEAD }),
        (71, 25, Landing::Conflicted { files: conflicts.clone() }, forge::CopyLanding::Conflicted { files: conflicts }),
        (65, 20, Landing::Explained { failure: failed }, forge::CopyLanding::Explained(explained)),
        (49, 28, Landing::Moved, forge::CopyLanding::Moved),
        (70, 27, Landing::Failed, forge::CopyLanding::Failed),
        (21, 13, Landing::Refused, forge::CopyLanding::Refused),
        (36, 16, Landing::Unchanged, forge::CopyLanding::Unchanged),
    ];
    let mut repositories = List::allocated(SAVE_ROWS);
    let mut outcomes = List::allocated(SAVE_ROWS);
    for (fresh, resumed, landing, outcome) in pairs {
        repositories.push(SavedRepository { tag: fresh, from_saved: false, landing: landing.clone() }).unwrap();
        repositories.push(SavedRepository { tag: resumed, from_saved: true, landing }).unwrap();
        outcomes.push(forge::CopySaved { tag: fresh, outcome: outcome.clone() }).unwrap();
        outcomes.push(forge::CopySaved { tag: resumed, outcome }).unwrap();
    }
    let parts = Parts::from_work(Work { saved: Some(repositories.into_boxed()), ..empty_work() }, None);
    assert_eq!(parts.saved.as_deref(), Some([30, 18, 25, 20, 28, 27, 13, 16].as_slice()));
    assert_eq!(parts.copy.expect("copy outcomes").saved, outcomes.into_boxed());
}

#[test]
fn pushed_heads_and_replayed_conflicts_keep_order_and_detail() {
    const MAIN: u64 = 7;
    const SUPPORT: u64 = 12;
    let pushed = Box::new([
        Landed { tag: MAIN, commit: [1; 32], checked: false },
        Landed { tag: SUPPORT, commit: [2; 32], checked: true },
    ]);
    let replays = Box::new([
        Replayed { tag: SUPPORT, conflicts: Box::new([b"b.rs".as_slice().into(), b"a.rs".as_slice().into()]) },
        Replayed { tag: MAIN, conflicts: Box::new([b"c.rs".as_slice().into()]) },
    ]);
    let report = Work { landed: pushed.clone(), replayed: replays.clone(), ..empty_work() };
    assert_eq!(
        Parts::from_work(report, None),
        Parts {
            pushed,
            copy: Some(Box::new(forge::CopyWork { replayed: replays, ..forge::CopyWork::default() })),
            ..Parts::none()
        },
    );
}

#[test]
fn only_permanent_preparation_becomes_engine_evidence() {
    const REPOSITORY: u64 = 19;
    const CONFLICT_HEAD: [u8; 32] = [5; 32];
    let missing = [Missing::Repository, Missing::Branch, Missing::Commit];
    let cases = [
        (None, None),
        (Some(worker::Preparation::Transient), None),
        (Some(worker::Preparation::Refused { tag: REPOSITORY }), Some(Preparation::Refused { tag: REPOSITORY })),
        (
            Some(worker::Preparation::Conflicted { tag: REPOSITORY, head: CONFLICT_HEAD }),
            Some(Preparation::Conflicted { tag: REPOSITORY, head: CONFLICT_HEAD }),
        ),
    ];
    for (preparation, expected) in cases.into_iter().chain(missing.map(|missing| {
        (
            Some(worker::Preparation::Missing { tag: REPOSITORY, missing }),
            Some(Preparation::Missing { tag: REPOSITORY, missing }),
        )
    })) {
        assert_eq!(Parts::from_work(empty_work(), preparation).preparation, expected, "{preparation:?}");
    }
}

fn work_with_rows(pushed: u8, kept: u8, dropped: u8, replayed: u8) -> Work {
    let mut landed = List::allocated(u32::from(pushed));
    for row in 0..pushed {
        landed.push(Landed { tag: u64::from(row), commit: [row; 32], checked: true }).unwrap();
    }
    let count = kept.checked_add(dropped).unwrap();
    let mut saved = List::allocated(u32::from(count));
    for row in 0..count {
        let landing = if row < kept { Landing::Landed { commit: [row; 32] } } else { Landing::Failed };
        saved.push(SavedRepository { tag: u64::from(row), from_saved: false, landing }).unwrap();
    }
    let mut replays = List::allocated(u32::from(replayed));
    for row in 0..replayed {
        replays.push(Replayed { tag: u64::from(row), conflicts: Box::new([b"fork.rs".as_slice().into()]) }).unwrap();
    }
    Work {
        landed: landed.into_boxed(),
        saved: Some(saved.into_boxed()),
        replayed: replays.into_boxed(),
        ..empty_work()
    }
}

#[test]
fn saved_tags_pushes_save_outcomes_and_replays_have_independent_limits() {
    const FIT: u8 = 1; // One row of each kind at its limit.
    const OVER: u8 = FIT + 1; // One past that limit.
    const NONE: u8 = 0;
    let cases = [
        ("all at their bounds", work_with_rows(FIT, FIT, NONE, FIT), FIT, FIT, true),
        ("only saved tags exceed", work_with_rows(FIT, OVER, NONE, FIT), FIT, OVER, false),
        ("only pushed exceeds", work_with_rows(OVER, FIT, NONE, FIT), FIT, FIT, false),
        ("only save outcomes exceed", work_with_rows(FIT, FIT, FIT, FIT), FIT, FIT, false),
        ("only replayed exceeds", work_with_rows(FIT, FIT, NONE, OVER), FIT, FIT, false),
    ];
    for (label, report, saved, pushed, expected) in cases {
        let parts = Parts::from_work(report, None);
        assert_eq!(parts.within(u32::from(saved), u32::from(pushed)), expected, "{label}");
    }
}
