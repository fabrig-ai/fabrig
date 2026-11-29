//! Settled stop and its abort over the simulated directory (jig/docs/design/protocol/service.md, 5).
use crate::{End, Service, tests::fixtures::directory::Directory};
use jig_protocol_store::{Event, Request, SecretOwner, SecretValue, Secrets};
use skein_fake_machine::{How, Refusal};
use skein_lib::{Time, Token};

const PASSES: u32 = 256; // Calm opens, snapshots and closes with the clock held fixed.
const MAPS: [&[u8]; 2] = [b"generations/1/store", b"generations/1/secrets"];

fn running() -> (Directory, Service) {
    let mut directory = Directory::new();
    let mut service = directory.service();
    for _ in 0..PASSES {
        directory.full_turn(&mut service);
        assert_eq!(service.end(), None, "directory start");
        if !service.work_pending(Time::from_nanos(1)) {
            break;
        }
    }
    let engine = service.engine.as_mut().expect("engine");
    assert!(engine.domain.ready() && engine.store.idle());
    let owner = Token::new(990);
    engine.store.host.ask(Request::Secrets {
        owner,
        request: Secrets::Keep {
            owner: SecretOwner::Service,
            number: 1,
            value: SecretValue::Digest { expiry: u64::MAX, digest: [19; 32] },
        },
    });
    for _ in 0..PASSES {
        directory.io(&mut engine.store);
        if let Some(event) = engine.store.host.above.pop() {
            let Event::Kept { owner: saved } = event else { panic!("secret keep: {event:?}") };
            assert_eq!(saved, owner);
            for map in MAPS {
                let files = files(&mut directory, map);
                assert_eq!(files.start, None, "commits are below the snapshot ceiling");
                assert!(files.segments.iter().any(|(_, bytes)| *bytes != 0), "both maps have frames to snapshot");
            }
            return (directory, service);
        }
    }
    panic!("secret keep did not settle");
}

struct MapFiles {
    start: Option<u64>,
    temporary: bool,
    segments: Vec<(u64, u64)>,
}

fn files(directory: &mut Directory, path: &[u8]) -> MapFiles {
    let disk = directory.disk();
    let root = disk.reopen_root(0);
    let dir = disk.open(root, path, How::Directory).expect("map directory");
    let start = match disk.open(dir, b"snapshot", How::Read) {
        Ok(snapshot) => {
            let header = disk.read(snapshot, 0, 14).expect("snapshot header");
            assert_eq!(&header[..4], b"SKVS");
            disk.close(snapshot);
            Some(u64::from_be_bytes(header[6..14].try_into().expect("snapshot start")))
        }
        Err(Refusal::NotFound) => None,
        Err(why) => panic!("snapshot open: {why:?}"),
    };
    let mut temporary = false;
    let mut segments = Vec::new();
    for (_, name) in disk.list(dir, 64, 4096).expect("small map directory") {
        temporary |= name.as_ref() == b"snapshot.tmp";
        if let Some(number) = name.strip_prefix(b"log-") {
            let number = core::str::from_utf8(number).expect("segment name").parse().expect("segment number");
            let log = disk.open(dir, &name, How::Read).expect("segment");
            segments.push((number, disk.stat(log).size));
            disk.close(log);
        }
    }
    disk.close(dir);
    disk.close(root);
    MapFiles { start, temporary, segments }
}

#[test]
fn a_directory_drain_leaves_no_frame_to_replay_in_either_map() {
    let (mut directory, mut service) = running();
    service.shutdown();
    for _ in 0..PASSES {
        directory.full_turn(&mut service);
        if service.end().is_some() {
            break;
        }
    }
    assert_eq!(service.end(), Some(&End::Drained));
    let engine = service.engine.as_ref().expect("engine");
    assert!(engine.accounts.as_ref().expect("accounts").idle());
    assert!(engine.store.closed());
    for map in MAPS {
        let files = files(&mut directory, map);
        let start = files.start.expect("drain finished snapshotting before End::Drained");
        assert!(start > 1, "snapshot covers the commits");
        assert_eq!(files.segments, [(start, 0)], "nothing to replay after the snapshot");
    }
}

#[test]
fn a_second_signal_drops_the_snapshots_in_flight() {
    let (mut directory, mut service) = running();
    service.shutdown();
    for _ in 0..PASSES {
        directory.full_turn(&mut service);
        let taking = files(&mut directory, MAPS[0]);
        if taking.temporary {
            assert_eq!(taking.start, None, "the snapshot has not been installed");
            break;
        }
    }
    assert!(files(&mut directory, MAPS[0]).temporary, "the drain started a snapshot");
    assert_eq!(service.end(), None, "the store has not closed yet");
    service.shutdown();
    assert_eq!(service.end(), Some(&End::Aborted));
    for _ in 0..PASSES {
        directory.full_turn(&mut service);
        if service.is_empty() {
            break;
        }
    }
    assert!(service.is_empty(), "abort does not wait for a snapshot terminal");
    for map in MAPS {
        let files = files(&mut directory, map);
        assert_eq!(files.start, None, "abort did not install a snapshot");
        assert!(files.segments.iter().any(|(_, bytes)| *bytes != 0), "the log remains for recovery");
    }
}
