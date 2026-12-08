use super::fixtures;
use crate::translate;
use skein_lib::{List, Reader};
use temper_engine_domain::ForgeWorkspace;
use temper_engine_domain_forge::{self as forge, workspace};
use temper_protocol_worker_wire::{
    self as wire,
    v1::{self, Record},
};

#[test]
fn files_items_encode_every_assignment_field() {
    let name = b"shot.png".as_slice();
    let workspace = ForgeWorkspace {
        files: Some(Box::new(workspace::FilesItem {
            received: b"received-2".as_slice().into(),
            to_hand: b"to-hand".as_slice().into(),
            waiting: Box::new([workspace::WaitingFile { number: 3, name: name.into(), size: 70_000, sha256: [7; 32] }]),
            hand: workspace::HandBounds { file_bytes: 1_048_576, files: 4, bytes: 4_194_304 },
        })),
        ..ForgeWorkspace::default()
    };
    let limits = fixtures::wire_limits();
    let forges = fixtures::forge_table(&fixtures::forges());
    let tokens = crate::forge::tokens::Tokens::empty();
    let items = translate::workspace_items(&workspace, false, false, &forges, &tokens, &limits)
        .unwrap()
        .expect("files are workspace items");
    let bytes = items.encode(&limits).unwrap();
    let mut reader = Reader::new(&bytes);
    let files = v1::Items::decode(&limits, &mut reader).unwrap().files.expect("files item");
    assert!(reader.is_empty());
    assert_eq!(files.received.as_ref(), b"received-2");
    assert_eq!(files.to_hand.as_ref(), b"to-hand");
    assert_eq!(
        files.waiting.as_slice(),
        &[v1::WaitingFile { number: 3, name: name.into(), size: 70_000, sha256: [7; 32] }]
    );
    assert_eq!(files.hand, v1::HandBounds { file_bytes: 1_048_576, files: 4, bytes: 4_194_304 });
}

#[test]
fn an_unhanded_saved_part_builds_copy_work_without_replacing_saved_tags() {
    let name = b"shot.png".as_slice();
    let words = b"its bytes don't match its SHA-256".as_slice();
    let mut unhanded = List::with_capacity(1);
    unhanded
        .push(v1::Unhanded { name: name.into(), why: v1::Unhand::Refused(v1::Unadmitted { words: words.into() }) })
        .unwrap();
    let saved = v1::Saved { repositories: List::with_capacity(0), documents: None, unhanded, unhanded_more: 3 };
    let bytes = wire::saved(&saved);
    let mut reader = Reader::new(&bytes);
    let saved = v1::Saved::decode(&fixtures::wire_limits(), &mut reader).unwrap();
    assert!(reader.is_empty());
    let parts = translate::parts(None, Some(saved), None);
    assert_eq!(parts.saved, None);
    assert_eq!(parts.documents, None);
    assert_eq!(
        *parts.copy.expect("unhanded is a copy report"),
        forge::CopyWork {
            unhanded: Box::new([forge::Unhanded {
                name: name.into(),
                why: forge::Unhand::Refused { words: words.into() }
            }]),
            unhanded_more: 3,
            ..forge::CopyWork::default()
        }
    );
}
