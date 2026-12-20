//! The shared handoff on private synthetic directories and local listeners.
use std::{
    fs,
    net::{SocketAddr, TcpListener},
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
};

use skein_scratch::Scratch;

#[cfg(target_os = "linux")]
use super::FallbackBase;
use super::{
    CHANGED, LIVE, Lease, ManagedSource, NO_LINK, Publisher, Reason, UNAVAILABLE, publish, publish_as, record,
};
use crate::{directories, link_file};

const DEPLOYMENT: [u8; 16] = *b"first deployment";
const OTHER_DEPLOYMENT: [u8; 16] = *b"other deployment";
const CONNECT: &str = "box/connect";
const LINK_BYTES: &[u8] = b"synthetic native link";
const OTHER_LINK_BYTES: &[u8] = b"another synthetic native link";
const BOUND_V4: &str = "127.0.0.1:0";
const BOUND_V6: &str = "[::1]:0";
const TEMPORARY: &str = ".live-fixture.partial";

struct Store {
    _root: Scratch,
    data: PathBuf,
    spelling: PathBuf,
    source: ManagedSource,
}

impl Store {
    fn new() -> Self {
        let root = Scratch::new("box-connect");
        let data = root.path().join("data");
        directories::make_private(&data, skein_shell::effective_user()).expect("private data");
        let spelling = root.path().join("alias");
        symlink(&data, &spelling).expect("data alias");
        let runtime = root.path().join("serve-runtime");
        let source = ManagedSource::prepare(&spelling, Some(&runtime)).expect("native link source");
        Self { _root: root, data, spelling, source }
    }

    fn publish(&self, deployment: [u8; 16], address: SocketAddr) -> Publisher {
        keep(&self.source, LINK_BYTES);
        Publisher::eligible(&self.spelling, deployment, address, &self.source).expect("eligible publication")
    }

    fn lease(&self) -> Lease {
        Lease::open(&self.data).expect("pin publication")
    }

    fn live(&self) -> PathBuf {
        self.data.join(CONNECT).join(LIVE)
    }
}

fn listen(at: &str) -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind(at).expect("local fixture listener");
    let address = listener.local_addr().expect("assigned address");
    (listener, address)
}

fn keep(source: &ManagedSource, bytes: &[u8]) {
    link_file::keep(source.path(), bytes, skein_shell::effective_user()).expect("keep fixture local link");
}

fn refused<T>(result: Result<T, String>) -> String {
    result.err().expect("refused without using the publication")
}

#[test]
fn assigned_ipv4_and_ipv6_select_the_right_store() {
    let first = Store::new();
    let other = Store::new();
    let (_v4_listener, v4) = listen(BOUND_V4);
    let (_v6_listener, v6) = listen(BOUND_V6);
    let _a = first.publish(DEPLOYMENT, v4);
    let _b = other.publish(OTHER_DEPLOYMENT, v6);
    keep(&other.source, OTHER_LINK_BYTES);

    for (row, selected, store, id, address, expected) in [
        ("canonical IPv4", &first.data, &first, DEPLOYMENT, v4, LINK_BYTES),
        ("alias IPv6", &other.spelling, &other, OTHER_DEPLOYMENT, v6, OTHER_LINK_BYTES),
    ] {
        let lease = Lease::open(selected).expect("live Box");
        assert_eq!((lease.data(), lease.deployment(), lease.address()), (store.data.as_path(), id, address), "{row}");
        assert!(
            lease.read_link(|pinned, bytes| Some(pinned == address && bytes == expected)).expect("native Box link"),
            "{row}: serve spelling and runtime's link"
        );
    }
}

#[test]
fn serving_spelling_must_resolve_to_the_selected_store() {
    let selected = Store::new();
    let other = Store::new();
    let (_listener, address) = listen(BOUND_V4);
    let choice = other.source.choice(&other.spelling, &other.data).expect("source for other store");
    let record = record::Record::Eligible { data: &other.spelling, deployment: OTHER_DEPLOYMENT, address, choice };
    let _publisher = publish(&selected.data, record).expect("locked record transplanted to selected store");
    assert_eq!(refused(Lease::open(&selected.data)), UNAVAILABLE);
}

#[cfg(target_os = "linux")]
#[test]
fn fallback_is_private_fresh_and_removed_on_stop() {
    let store = Store::new();
    let (_listener, address) = listen(BOUND_V4);
    let scratch = store.data.parent().expect("fixture root");
    let base = FallbackBase::at(scratch);
    let old = ManagedSource::prepare_with_fallback_base(&store.spelling, None, &base).expect("first fallback");
    // Leave the old link and runtime present as if the first serve died.
    keep(&old, OTHER_LINK_BYTES);
    let source = ManagedSource::prepare_with_fallback_base(&store.spelling, None, &base).expect("successor fallback");
    keep(&source, LINK_BYTES);
    let publisher = Publisher::eligible(&store.spelling, DEPLOYMENT, address, &source).expect("publish fallback");
    let lease = Lease::open_with_fallback_base(&store.data, &base).expect("pin fallback publication");
    let found = lease.read_link(|_, bytes| Some(bytes == LINK_BYTES));
    let [old_root, root] =
        [&old, &source].map(|source| source.path().ancestors().nth(2).expect("temporary runtime").to_owned());
    let mode = fs::metadata(&root).expect("opened runtime").permissions().mode() & 0o777;
    let fresh = old_root != root;
    publisher.withdraw().expect("withdraw before cleanup");
    source.finish();
    old.finish();
    assert!(fresh, "successor did not reuse the existing fallback");
    assert_eq!(root.parent(), Some(scratch));
    assert!(!root.starts_with(lease.data()), "temporary runtime is outside the canonical store");
    assert_eq!(mode, 0o700);
    assert!(found.expect("fallback link via lease"), "fallback link read from generated identifier");
    assert!(!root.exists(), "stop removed the temporary runtime");
}

#[test]
fn ready_refusals_keep_only_the_closed_set_reason() {
    let store = Store::new();
    let reason_record_size = b"box-connect-1\0".len() + 1; // Version and one reason byte.
    for (reason, words) in [
        (Reason::PublicOrigin, "the selected Box has a public origin"),
        (Reason::NonLoopback, "the selected Box does not listen on loopback"),
        (Reason::LocalSignInDisabled, "local sign-in is disabled in the selected Box"),
    ] {
        let publisher = Publisher::ineligible(&store.spelling, reason).expect("ready refusal");
        assert_eq!(refused(Lease::open(&store.data)), words);
        assert_eq!(fs::metadata(store.live()).expect("refusal leaf").len(), reason_record_size as u64);
        publisher.withdraw().expect("remove refusal");
    }
}

#[test]
fn malformed_and_oversized_locked_records_are_not_leases() {
    let store = Store::new();
    let oversized = vec![b'x'; record::MOST + 1];
    for (row, bytes) in [
        ("unknown version", b"box-connect-9\0\x01".as_slice()),
        ("unknown reason", b"box-connect-1\0\x7f"),
        ("trailing reason payload", b"box-connect-1\0\x01extra"),
        ("truncated eligible", b"box-connect-1\0\x00"),
        ("over bound", oversized.as_slice()),
    ] {
        let publisher = publish_as(&store.data, bytes, TEMPORARY).expect("locked fixture publication");
        assert_eq!(refused(Lease::open(&store.data)), UNAVAILABLE, "{row}");
        publisher.withdraw().expect("remove malformed publication");
    }
}

#[test]
fn a_shared_lock_on_residue_is_not_a_publisher() {
    let store = Store::new();
    let (_listener, address) = listen(BOUND_V4);
    drop(store.publish(DEPLOYMENT, address));
    let other_reader = fs::File::open(store.live()).expect("residue");
    rustix::fs::flock(&other_reader, rustix::fs::FlockOperation::NonBlockingLockShared)
        .expect("shared lock on residue");
    assert_eq!(refused(Lease::open(&store.data)), UNAVAILABLE);
}

#[test]
fn the_codec_applies_the_same_bound_in_both_directions() {
    let address = "127.0.0.1:1234".parse().expect("fixture listener address");
    let overhead = b"box-connect-1\0x".len() + DEPLOYMENT.len() + b"127.0.0.1:1234\0/data\0x".len();
    let bound_runtime = record::MOST - overhead;
    for (len, fits) in [(bound_runtime, true), (bound_runtime + 1, false)] {
        let runtime = format!("/{}", "x".repeat(len - 1));
        let record = record::Record::Eligible {
            data: Path::new("/data"),
            deployment: DEPLOYMENT,
            address,
            choice: super::source::Choice::Runtime(Path::new(&runtime)),
        };
        let bytes = [b"box-connect-1\0\x00", DEPLOYMENT.as_slice(), b"127.0.0.1:1234\0/data\0\x01", runtime.as_bytes()]
            .concat();
        assert_eq!(record.encode().is_some(), fits, "encoding {len} runtime bytes");
        assert_eq!(record::Record::read(&bytes).is_some(), fits, "decoding {len} runtime bytes");
    }
}

#[test]
fn the_codec_refuses_non_loopback_and_unassigned_listeners() {
    for (row, host) in [("non-loopback", "0.0.0.0:1234"), ("unassigned loopback", "127.0.0.1:0")] {
        let address = host.parse().expect("fixture listener address");
        let record = record::Record::Eligible {
            data: Path::new("/data"),
            deployment: DEPLOYMENT,
            address,
            choice: super::source::Choice::Data,
        };
        let bytes = [b"box-connect-1\0\x00", DEPLOYMENT.as_slice(), host.as_bytes(), b"\0/data\0\x00"].concat();
        assert!(record.encode().is_none(), "{row}: encoding");
        assert!(record::Record::read(&bytes).is_none(), "{row}: decoding");
    }
}

type Tamper = fn(&Path);

fn link_name(path: &Path) {
    let moved = path.with_extension("moved");
    fs::rename(path, &moved).expect("move the held entry");
    symlink(moved, path).expect("substitute a symbolic link");
}

fn link_inode(path: &Path) {
    fs::hard_link(path, path.with_extension("hard")).expect("give the held inode a second name");
}

fn public_directory(path: &Path) {
    fs::set_permissions(path, fs::Permissions::from_mode(0o750)).expect("give the directory group permissions");
}

fn public_file(path: &Path) {
    fs::set_permissions(path, fs::Permissions::from_mode(0o640)).expect("give the file group permissions");
}

const PARENTS: [(&str, Tamper); 2] = [("linked parent", link_name), ("public parent", public_directory)];
const LEAVES: [(&str, Tamper); 3] =
    [("linked leaf", link_name), ("hard-linked leaf", link_inode), ("public leaf", public_file)];

#[test]
fn pin_and_check_refuse_unsafe_publication_parents() {
    let (_listener, address) = listen(BOUND_V4);
    for (row, tamper) in PARENTS {
        let store = Store::new();
        let _publisher = store.publish(DEPLOYMENT, address);
        let lease = store.lease();
        tamper(store.live().parent().expect("live directory"));
        assert_eq!(refused(lease.check()), CHANGED, "{row}");
        assert_eq!(refused(Lease::open(&store.data)), UNAVAILABLE, "{row}");
    }
}

#[test]
fn pin_and_check_refuse_unsafe_publication_leaves() {
    let (_listener, address) = listen(BOUND_V4);
    for (row, tamper) in LEAVES {
        let store = Store::new();
        let _publisher = store.publish(DEPLOYMENT, address);
        let lease = store.lease();
        tamper(&store.live());
        assert_eq!(refused(lease.check()), CHANGED, "{row}");
        assert_eq!(refused(Lease::open(&store.data)), UNAVAILABLE, "{row}");
    }
}

#[test]
fn a_link_requires_its_opened_parent_to_be_private() {
    let (_listener, address) = listen(BOUND_V4);
    for (row, tamper) in PARENTS {
        let store = Store::new();
        let _publisher = store.publish(DEPLOYMENT, address);
        let lease = store.lease();
        // On macOS replacing DATA also replaces the publication's parent path.
        tamper(store.source.path().parent().expect("link directory"));
        let link = lease.source.read(skein_shell::effective_user());
        assert!(link.is_none(), "{row}: opened link directory was refused");
    }
}

#[test]
fn a_link_requires_its_opened_leaf_to_be_private() {
    let (_listener, address) = listen(BOUND_V4);
    for (row, tamper) in LEAVES {
        let store = Store::new();
        let _publisher = store.publish(DEPLOYMENT, address);
        let lease = store.lease();
        tamper(store.source.path());
        assert_eq!(
            refused(lease.read_link::<()>(|_, _| panic!("unsafe bytes must not reach the parser"))),
            NO_LINK,
            "{row}"
        );
    }
}

#[test]
fn an_oversized_link_never_reaches_the_parser() {
    let store = Store::new();
    let address = ([127, 0, 0, 1], 37001).into();
    let _publisher = store.publish(DEPLOYMENT, address);
    let lease = store.lease();
    let bytes = vec![b'x'; skein_lib::length::usize_of(link_file::MOST)];
    fs::write(store.source.path(), &bytes).expect("write at the link bound");
    assert!(lease.read_link(|_, found| Some(found == bytes)).expect("link at its bound"));
    fs::write(store.source.path(), [&bytes[..], b"x"].concat()).expect("exceed the link bound");
    assert_eq!(refused(lease.read_link::<()>(|_, _| panic!("oversized link reached the parser"))), NO_LINK);
}

#[test]
fn a_successor_during_validation_invalidates_the_link_read() {
    let store = Store::new();
    let address = ([127, 0, 0, 1], 37001).into();
    let _publisher = store.publish(DEPLOYMENT, address);
    let lease = store.lease();
    let read = lease.read_link(|_, bytes| {
        assert!(bytes == LINK_BYTES);
        Some(store.publish(DEPLOYMENT, address))
    });
    assert_eq!(refused(read), CHANGED);
    assert_eq!(refused(lease.read_link::<()>(|_, _| panic!("stale lease reached the parser"))), CHANGED);
}

#[test]
fn unlocked_crash_residue_is_dead_at_a_listening_address() {
    let store = Store::new();
    let (_still_listening, address) = listen(BOUND_V4);
    let publisher = store.publish(DEPLOYMENT, address);
    let lease = store.lease();
    drop(publisher);
    assert!(store.live().is_file(), "death left a residue");
    assert_eq!(refused(lease.check()), CHANGED);
    assert_eq!(refused(Lease::open(&store.data)), UNAVAILABLE);
}

fn replaced(store: &Store, address: SocketAddr) -> (Publisher, Lease, Publisher) {
    let first = store.publish(DEPLOYMENT, address);
    let lease = store.lease();
    let next = store.publish(DEPLOYMENT, address);
    (first, lease, next)
}

#[test]
fn an_old_locked_lease_refuses_its_same_port_successor() {
    let store = Store::new();
    let (_listener, address) = listen(BOUND_V6);
    let (_first, lease, _next) = replaced(&store, address);
    assert_eq!(refused(lease.check()), CHANGED);
}

#[test]
fn old_withdrawal_leaves_its_same_port_successor_live() {
    let store = Store::new();
    let (_listener, address) = listen(BOUND_V4);
    let (first, _old, _next) = replaced(&store, address);
    first.withdraw().expect("withdraw superseded publication");
    assert_eq!(store.lease().address(), address);
}

#[test]
fn withdrawal_unlinks_the_named_inode_with_a_reader_open() {
    let store = Store::new();
    let (_listener, address) = listen(BOUND_V4);
    let publisher = store.publish(DEPLOYMENT, address);
    let lease = store.lease();
    publisher.withdraw().expect("withdraw live publication");
    assert_eq!(refused(lease.check()), CHANGED);
    assert!(!store.live().exists(), "matching named inode was withdrawn");
}

#[test]
fn a_temporary_create_fault_cannot_publish_live() {
    let store = Store::new();
    let parent = store.live().parent().expect("live directory").to_owned();
    directories::make_private(&parent, skein_shell::effective_user()).expect("live directory");
    let occupied = parent.join(TEMPORARY);
    fs::write(&occupied, b"other inode").expect("occupied temporary name");
    let bytes = record::Record::Ineligible(Reason::PublicOrigin).encode().expect("refusal record");
    let attempted = publish_as(&store.data, &bytes, TEMPORARY);
    assert_eq!(attempted.err().expect("publication refused").kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(refused(Lease::open(&store.data)), UNAVAILABLE);
    assert!(!store.live().exists(), "nothing renamed into place");
}
