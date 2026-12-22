use super::{documents, repository};
use crate::{DocumentsItem, ForgeRepository, ForgeStart};
use alloc::boxed::Box;
use temper_domain_parts::{Access, CheckoutAddress, Start};

#[test]
fn a_pinned_publication_projects_a_forge_reference_without_transport_settings() {
    let branch = b"temper/ways".as_slice();
    let source = ForgeRepository {
        copy: None,
        prefixes: Box::new([]),
        delivers: false,
        save: None,
        tag: 21,
        provider: skein_forge::api::Repository { forge: 4, repository: 10 },
        name: b"shop".as_slice().into(),
        host: b"api.example".as_slice().into(),
        owner: b"acme".as_slice().into(),
        start: ForgeStart::PublishWays { base: [3; 32], branch: branch.into() },
        push: None,
        expected: None,
        landing: None,
        delivered: None,
        pin: None,
        identity: 7,
    };
    let item = repository(&source, false).unwrap();
    assert_eq!(
        item.address,
        CheckoutAddress::Forge { forge: 4, owner: b"acme".as_slice().into(), repository: b"shop".as_slice().into() }
    );
    assert_eq!(item.start, Start::Commit { commit: [3; 32] });
    assert_eq!(item.access, Access::CreateOnly { branch: branch.into() });
    assert!(item.admit);
    assert_eq!(item.name, source.name);
    assert_eq!(item.identity, 7);
    assert_eq!(item.account, None);
    assert_eq!(item.qualified, None);
}

#[test]
fn documents_project_the_home_repository_not_the_local_directory() {
    let source = DocumentsItem {
        tag: 24,
        name: b"documents".as_slice().into(),
        provider: skein_forge::api::Repository { forge: 6, repository: 18 },
        owner: b"ops".as_slice().into(),
        repository: b"home".as_slice().into(),
        identity: 9,
        reference: b"refs/temper/documents/2".as_slice().into(),
        start: Some([5; 32]),
        writable: true,
        destination: Some(b"refs/temper/documents/3".as_slice().into()),
    };
    let item = documents(&source);
    assert_eq!(
        item.address,
        CheckoutAddress::Forge { forge: 6, owner: b"ops".as_slice().into(), repository: b"home".as_slice().into() }
    );
    assert_eq!(item.name, source.name);
    assert_eq!(item.identity, 9);
    assert_eq!(item.account, None);
    assert_eq!(item.reference, source.reference);
    assert_eq!(item.destination, source.destination);
    assert_eq!(item.start, source.start);
    assert!(item.writable);
}
