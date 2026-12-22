//! The shared values use the existing records, including their optional parts.

use crate::worker_parts as codec;
use skein_lib::{List, Reader};
use temper_domain_parts as parts;
use temper_protocol_worker_wire::{
    self as wire,
    v1::{self, Record},
};

fn mode_items() -> v1::Items {
    v1::Items {
        confined: true,
        hook_timeout_max_seconds: crate::limits::HOOK_TIMEOUT_MAX_DEFAULT,
        rerun: None,
        repositories: List::with_capacity(0),
        documents: None,
        files: None,
        read_goals: false,
        read_offer_wake: false,
        offer_answers: false,
        check_offer_way: false,
    }
}

fn mode_workspace() -> parts::Workspace {
    parts::Workspace {
        confined: true,
        hook_timeout_max_seconds: crate::limits::HOOK_TIMEOUT_MAX_DEFAULT,
        rerun: None,
        repositories: Box::new([]),
        documents: None,
        files: None,
    }
}

fn copy_repository() -> (parts::Repository, v1::Repository) {
    const TAG: u64 = 8;
    const NAME: &[u8] = b"shop";
    const REMOTE: &[u8] = b"https://forge.example/git/tools/shop.git";
    const COPY: &[u8] = b"turn/copy";
    const OFFER: &[u8] = b"turn/offer";
    const COPY_HEAD: [u8; 32] = [3; 32];
    const OFFER_HEAD: [u8; 32] = [4; 32];
    const ONTO: [u8; 32] = [5; 32];
    const PIN: [u8; 32] = [6; 32];
    (
        parts::Repository {
            tag: TAG,
            name: NAME.into(),
            address: parts::CheckoutAddress::Resolved(parts::GitAddress {
                remote: REMOTE.into(),
                git: Some(b"/tools/git".as_slice().into()),
            }),
            qualified: Some("tools/shop".into()),
            start: parts::Start::Replay { branch: COPY.into(), from: OFFER_HEAD, onto: ONTO },
            access: parts::Access::Writable {
                push: COPY.into(),
                expected: Some(COPY_HEAD),
                landing: Some(b"main".as_slice().into()),
                delivered: Some([7; 32]),
                pin: Some(PIN),
                offer: Some(parts::Target { branch: OFFER.into(), expected: Some(OFFER_HEAD) }),
            },
            identity: 18,
            account: Some(12),
            save: Some(COPY.into()),
            admit: true,
            copy: true,
        },
        v1::Repository {
            tag: TAG,
            name: NAME.into(),
            remote: REMOTE.into(),
            git: Some(b"/tools/git".as_slice().into()),
            start: v1::Start::Replay(v1::Replay { branch: COPY.into(), from: OFFER_HEAD, onto: ONTO }),
            access: v1::Access::Writable(v1::Writable {
                push: COPY.into(),
                expected: Some(COPY_HEAD),
                landing: Some(b"main".as_slice().into()),
                delivered: Some([7; 32]),
                pin: Some(PIN),
                offer: Some(v1::Target { branch: OFFER.into(), expected: Some(OFFER_HEAD) }),
            }),
            identity: 18,
            account: Some(12),
            save: Some(COPY.into()),
            admit: true,
            copy: true,
        },
    )
}

fn plain_repository() -> (parts::Repository, v1::Repository) {
    const NAME: &[u8] = b"manual";
    const REMOTE: &[u8] = b"https://forge.example/parts/manual";
    const HEADS: [[u8; 32]; 2] = [[1; 32], [2; 32]];
    (
        parts::Repository {
            tag: 11,
            name: NAME.into(),
            address: parts::CheckoutAddress::Resolved(parts::GitAddress { remote: REMOTE.into(), git: None }),
            qualified: None,
            start: parts::Start::Merged { branch: b"topic".as_slice().into(), heads: Box::new(HEADS) },
            access: parts::Access::ReadOnly,
            identity: 17,
            account: None,
            save: None,
            admit: false,
            copy: false,
        },
        v1::Repository {
            tag: 11,
            name: NAME.into(),
            remote: REMOTE.into(),
            git: None,
            start: v1::Start::Merged(v1::Merged {
                branch: b"topic".as_slice().into(),
                heads: List::from_boxed(Box::new(HEADS)),
            }),
            access: v1::Access::ReadOnly,
            identity: 17,
            account: None,
            save: None,
            admit: false,
            copy: false,
        },
    )
}

fn documents() -> (parts::DocumentsItem, v1::DocumentsItem) {
    const NAME: &[u8] = b"notes";
    const REMOTE: &[u8] = b"https://forge.example/tools/notes.git";
    const REFERENCE: &[u8] = b"refs/temper/documents/19";
    const DESTINATION: &[u8] = b"refs/temper/next/19";
    (
        parts::DocumentsItem {
            tag: 13,
            name: NAME.into(),
            address: parts::CheckoutAddress::Resolved(parts::GitAddress { remote: REMOTE.into(), git: None }),
            identity: 20,
            account: Some(21),
            reference: REFERENCE.into(),
            start: Some([22; 32]),
            writable: true,
            destination: Some(DESTINATION.into()),
        },
        v1::DocumentsItem {
            tag: 13,
            name: NAME.into(),
            remote: REMOTE.into(),
            git: None,
            identity: 20,
            account: Some(21),
            reference: REFERENCE.into(),
            start: Some([22; 32]),
            writable: true,
            destination: Some(DESTINATION.into()),
        },
    )
}

fn files() -> (parts::FilesItem, v1::FilesItem) {
    const NAME: &[u8] = b"brief.txt";
    const RECEIVED: &[u8] = b"received";
    const TO_HAND: &[u8] = b"to-hand";
    const BRIEF_BYTES: u32 = 128;
    const FILE_BYTES: u32 = 512;
    const FILES: u32 = 4;
    const TOTAL_BYTES: u32 = 1024;
    (
        parts::FilesItem {
            received: RECEIVED.into(),
            to_hand: TO_HAND.into(),
            waiting: Box::new([parts::WaitingFile {
                number: 31,
                name: NAME.into(),
                size: BRIEF_BYTES,
                sha256: [8; 32],
            }]),
            hand: parts::HandBounds { file_bytes: FILE_BYTES, files: FILES, bytes: TOTAL_BYTES },
        },
        v1::FilesItem {
            received: RECEIVED.into(),
            to_hand: TO_HAND.into(),
            waiting: List::from_boxed(Box::new([v1::WaitingFile {
                number: 31,
                name: NAME.into(),
                size: BRIEF_BYTES,
                sha256: [8; 32],
            }])),
            hand: v1::HandBounds { file_bytes: FILE_BYTES, files: FILES, bytes: TOTAL_BYTES },
        },
    )
}

fn check_workspace(workspace: &parts::Workspace, record: &v1::Items) {
    let bytes = wire::items(&codec::items(workspace, &v1::CEILINGS).unwrap());
    let expected = wire::items(record);
    assert_eq!(bytes, expected);
    let decoded = v1::Items::decode(&v1::CEILINGS, &mut Reader::new(&expected)).unwrap();
    assert_eq!(codec::workspace(decoded), *workspace);
}

#[test]
fn mixed_workspace_keeps_copy_leases_and_all_item_fields() {
    let (plain, plain_record) = plain_repository();
    let (copy, copy_record) = copy_repository();
    let (documents, documents_record) = documents();
    let (files, files_record) = files();
    let workspace = parts::Workspace {
        confined: false,
        rerun: Some(3),
        hook_timeout_max_seconds: 600,
        repositories: Box::new([plain, copy]),
        documents: Some(documents),
        files: Some(files),
    };
    let record = v1::Items {
        confined: false,
        rerun: Some(3),
        hook_timeout_max_seconds: 600,
        repositories: List::from_boxed(Box::new([plain_record, copy_record])),
        documents: Some(documents_record),
        files: Some(files_record),
        read_goals: true,
        read_offer_wake: true,
        offer_answers: true,
        check_offer_way: true,
    };
    check_workspace(&workspace, &record);
}

#[test]
fn mode_only_items_keep_confinement_without_workspace_content() {
    check_workspace(&mode_workspace(), &mode_items());
}

#[test]
fn plain_workspace_does_not_retain_wire_only_compatibility_flags() {
    let (plain, plain_record) = plain_repository();
    let canonical = v1::Items { repositories: List::from_boxed(Box::new([plain_record])), ..mode_items() };
    let raw = v1::Items { read_goals: true, offer_answers: true, ..canonical.clone() };
    let decoded = v1::Items::decode(&v1::CEILINGS, &mut Reader::new(&wire::items(&raw))).unwrap();
    let workspace = codec::workspace(decoded);
    assert_eq!(workspace, parts::Workspace { repositories: Box::new([plain]), ..mode_workspace() });
    assert_eq!(wire::items(&codec::items(&workspace, &v1::CEILINGS).unwrap()), wire::items(&canonical));
}

#[test]
fn workspace_encoding_refuses_unbound_repository_and_documents_addresses() {
    let reference = parts::CheckoutAddress::Forge {
        forge: 1,
        owner: b"tools".as_slice().into(),
        repository: b"shop".as_slice().into(),
    };
    let (mut repository, _) = copy_repository();
    repository.address = reference.clone();
    let (mut documents, _) = documents();
    documents.address = reference;
    let mut workspace = parts::Workspace { repositories: Box::new([repository]), ..mode_workspace() };
    let repository = codec::items(&workspace, &v1::CEILINGS);
    workspace.repositories = Box::new([]);
    workspace.documents = Some(documents);
    assert_eq!(
        (repository, codec::items(&workspace, &v1::CEILINGS)),
        (
            Err(v1::paths::REPOSITORY_REMOTE.problem(skein_codec::Reason::Malformed)),
            Err(v1::paths::DOCUMENTS_ITEM_REMOTE.problem(skein_codec::Reason::Malformed)),
        )
    );
}

#[test]
fn workspace_checks_each_merge_before_bounded_repository_insertion() {
    const FIRST_REPOSITORY_ONLY: u32 = 1;
    const ONE_HEAD_SHORT: u32 = 1;
    const ALL_HEADS: u32 = 2;
    let (copy, _) = copy_repository();
    let (plain, _) = plain_repository();
    let workspace = parts::Workspace { repositories: Box::new([copy, plain]), ..mode_workspace() };
    for (heads, path) in [(ONE_HEAD_SHORT, v1::paths::MERGED_HEADS), (ALL_HEADS, v1::paths::ITEMS_REPOSITORIES)] {
        let limits = v1::Limits { items_repositories: FIRST_REPOSITORY_ONLY, merged_heads: heads, ..v1::CEILINGS };
        assert_eq!(codec::items(&workspace, &limits), Err(path.problem(skein_codec::Reason::Bound)));
    }
}

fn no_work() -> parts::Work {
    parts::Work {
        landed: Box::new([]),
        replayed: Box::new([]),
        saved: None,
        documents: None,
        unhanded: Box::new([]),
        unhanded_more: 0,
    }
}

fn no_save_rows() -> v1::Saved {
    v1::Saved {
        repositories: List::with_capacity(0),
        documents: None,
        unhanded: List::with_capacity(0),
        unhanded_more: 0,
    }
}

fn left_report() -> (Box<[parts::Landed]>, Box<[parts::Replayed]>, v1::Left) {
    const FIRST: u64 = 11;
    const SECOND: u64 = 15;
    const CONFLICT: &[u8] = b"src/main.rs";
    let landed = Box::new([
        parts::Landed { tag: FIRST, commit: [1; 32], checked: false },
        parts::Landed { tag: SECOND, commit: [2; 32], checked: true },
    ]);
    let replayed = Box::new([
        parts::Replayed { tag: SECOND, conflicts: Box::new([CONFLICT.into()]) },
        parts::Replayed { tag: FIRST, conflicts: Box::new([]) },
    ]);
    let record = v1::Left {
        landed: List::from_boxed(Box::new([
            v1::Landed { tag: FIRST, commit: [1; 32], checked: false },
            v1::Landed { tag: SECOND, commit: [2; 32], checked: true },
        ])),
        replayed: List::from_boxed(Box::new([
            v1::Replayed { tag: SECOND, conflicts: v1::Files { files: List::from_boxed(Box::new([CONFLICT.into()])) } },
            v1::Replayed { tag: FIRST, conflicts: v1::Files { files: List::with_capacity(0) } },
        ])),
    };
    (landed, replayed, record)
}

fn saved_report() -> (Box<[parts::SavedRepository]>, v1::Saved) {
    const SAVED: u64 = 15;
    const REFUSED: u64 = 9;
    const CONFLICTED: u64 = 8;
    const DIAGNOSTIC: &[u8] = b"hook rejected the update";
    const CUT: u64 = 23;
    const CONFLICT_PATH: &[u8] = b"build/spec";
    let repositories = Box::new([
        parts::SavedRepository { tag: SAVED, from_saved: false, landing: parts::Landing::Landed { commit: [5; 32] } },
        parts::SavedRepository {
            tag: REFUSED,
            from_saved: true,
            landing: parts::Landing::Explained {
                failure: parts::PushFailure {
                    repository: Some(2),
                    reason: parts::PushReason::Refused,
                    diagnostic: parts::PushDiagnostic::new(DIAGNOSTIC, CUT),
                },
            },
        },
        parts::SavedRepository {
            tag: CONFLICTED,
            from_saved: false,
            landing: parts::Landing::Conflicted { files: Box::new([CONFLICT_PATH.into()]) },
        },
    ]);
    let record = v1::Saved {
        repositories: List::from_boxed(Box::new([
            v1::SavedRepository {
                tag: SAVED,
                from_saved: false,
                landing: v1::Landing::Landed(v1::Commit { commit: [5; 32] }),
            },
            v1::SavedRepository {
                tag: REFUSED,
                from_saved: true,
                landing: v1::Landing::Explained(v1::PushFailure {
                    repository: Some(2),
                    reason: v1::PushReason::Refused,
                    diagnostic: v1::Diagnostic { output: DIAGNOSTIC.into(), cut: CUT },
                }),
            },
            v1::SavedRepository {
                tag: CONFLICTED,
                from_saved: false,
                landing: v1::Landing::Conflicted(v1::Files {
                    files: List::from_boxed(Box::new([CONFLICT_PATH.into()])),
                }),
            },
        ])),
        ..no_save_rows()
    };
    (repositories, record)
}

#[test]
fn terminal_report_keeps_the_left_and_saved_record_bytes() {
    const HAND_NAME: &[u8] = b"diagram.png";
    const REFUSAL: &[u8] = b"too many files this turn";
    const MORE: u32 = 3;
    let (landed, replayed, left_record) = left_report();
    let (repositories, saved_record) = saved_report();
    let work = parts::Work {
        landed,
        replayed,
        saved: Some(repositories),
        documents: Some(Box::new(parts::Landing::Unchanged)),
        unhanded: Box::new([parts::Unhanded {
            name: HAND_NAME.into(),
            why: parts::Unhand::Refused { words: REFUSAL.into() },
        }]),
        unhanded_more: MORE,
    };
    let saved_record = v1::Saved {
        documents: Some(v1::Landing::Unchanged),
        unhanded: List::from_boxed(Box::new([v1::Unhanded {
            name: HAND_NAME.into(),
            why: v1::Unhand::Refused(v1::Unadmitted { words: REFUSAL.into() }),
        }])),
        unhanded_more: MORE,
        ..saved_record
    };
    let (left, saved) = codec::work(&work);
    let left_bytes = wire::left(&left_record);
    let saved_bytes = wire::saved(&saved_record);
    assert_eq!(wire::left(&left), left_bytes);
    assert_eq!(wire::saved(&saved.unwrap()), saved_bytes);
    let left = v1::Left::decode(&v1::CEILINGS, &mut Reader::new(&left_bytes)).unwrap();
    let saved = v1::Saved::decode(&v1::CEILINGS, &mut Reader::new(&saved_bytes)).unwrap();
    assert_eq!(codec::decode_work(Some(left), Some(saved)), work);
}

#[test]
fn empty_and_report_only_saved_records_keep_their_presence() {
    const MORE: u32 = 1;
    for (work, record) in [
        (parts::Work { saved: Some(Box::new([])), ..no_work() }, no_save_rows()),
        (
            parts::Work { documents: Some(Box::new(parts::Landing::Moved)), ..no_work() },
            v1::Saved { documents: Some(v1::Landing::Moved), ..no_save_rows() },
        ),
        (parts::Work { unhanded_more: MORE, ..no_work() }, v1::Saved { unhanded_more: MORE, ..no_save_rows() }),
    ] {
        let bytes = wire::saved(&record);
        assert_eq!(wire::saved(&codec::work(&work).1.unwrap()), bytes);
        let saved = v1::Saved::decode(&v1::CEILINGS, &mut Reader::new(&bytes)).unwrap();
        assert_eq!(codec::decode_work(None, Some(saved)), parts::Work { saved: Some(Box::new([])), ..work });
    }
}

#[test]
fn absent_work_parts_do_not_synthesize_saved() {
    assert_eq!(codec::decode_work(None, None), no_work());
    assert!(codec::work(&no_work()).1.is_none());
}

#[test]
fn replay_fitting_reserves_space_for_a_later_replay_tag() {
    // Left uses 8 fixed bytes and 12 per replay. After fifteen 4,100-byte
    // paths the two-tag envelope has 4,004 bytes left, not 4,016.
    const FULL_PATHS: u32 = 15;
    const MAX_PATH_BYTES: usize = 4096;
    const LAST_PATH_BYTES: usize = 4000;
    const WOULD_OVERFLOW: usize = 4012;
    const FIRST_TAG: u64 = 11;
    const NEXT_TAG: u64 = 12;
    let mut paths = List::<Box<[u8]>>::with_capacity(FULL_PATHS);
    for _ in 0..FULL_PATHS {
        paths.push(Box::new([b'a'; MAX_PATH_BYTES])).unwrap();
    }
    let mut conflicts = List::with_capacity(FULL_PATHS + 1);
    for path in &paths {
        conflicts.push(path.clone()).unwrap();
    }
    conflicts.push(Box::new([b'b'; WOULD_OVERFLOW])).unwrap();
    let last: Box<[u8]> = Box::new([b'c'; LAST_PATH_BYTES]);
    let work = parts::Work {
        replayed: Box::new([
            parts::Replayed { tag: FIRST_TAG, conflicts: conflicts.into_boxed() },
            parts::Replayed { tag: NEXT_TAG, conflicts: Box::new([last.clone()]) },
        ]),
        ..no_work()
    };
    let expected = v1::Left {
        landed: List::with_capacity(0),
        replayed: List::from_boxed(Box::new([
            v1::Replayed { tag: FIRST_TAG, conflicts: v1::Files { files: paths } },
            v1::Replayed { tag: NEXT_TAG, conflicts: v1::Files { files: List::from_boxed(Box::new([last])) } },
        ])),
    };
    let bytes = wire::left(&codec::work(&work).0);
    assert_eq!(bytes.len(), skein_lib::usize_of(wire::LEFT_BYTES));
    assert_eq!(bytes, wire::left(&expected));
}

#[test]
fn permanent_preparations_keep_their_resource_bytes() {
    const TAG: u64 = 19;
    const HEAD: [u8; 32] = [12; 32];
    for (value, record) in [
        (
            parts::Preparation::Missing { tag: TAG, missing: parts::Missing::Branch },
            v1::Preparation::Missing(v1::Missed { tag: TAG, missing: v1::Missing::Branch }),
        ),
        (parts::Preparation::Refused { tag: TAG }, v1::Preparation::Refused(v1::Tag { tag: TAG })),
        (
            parts::Preparation::Conflicted { tag: TAG, head: HEAD },
            v1::Preparation::Conflicted(v1::Conflicted { tag: TAG, head: HEAD }),
        ),
    ] {
        let bytes = wire::preparation(&record);
        assert_eq!(wire::preparation(&codec::preparation(&value).unwrap()), bytes);
        let decoded = v1::Preparation::decode(&v1::CEILINGS, &mut Reader::new(&bytes)).unwrap();
        assert_eq!(codec::decode_preparation(decoded), value);
    }
}

#[test]
fn transient_preparation_has_no_resource() {
    assert_eq!(codec::decode_preparation(v1::Preparation::Transient), parts::Preparation::Transient);
    assert!(codec::preparation(&parts::Preparation::Transient).is_none());
}
