//! Path-only admission with supplied descriptor flags.

use super::{Fd, Op, path_descriptors, permits_path_flags};

const FD: Fd = Fd::new(123);

#[test]
fn ordinary_reads_and_path_only_stat_and_close_pass_the_guard() {
    let record = Op::Read { fd: FD, buf: Box::from([0; 1]), at: 0 };
    assert_eq!(path_descriptors(&record), [Some(FD), None]);
    assert!(permits_path_flags(&record, Ok(0)));
    assert!(permits_path_flags(&record, Err(libc::EBADF)));
    assert_eq!(path_descriptors(&Op::Stat { fd: FD }), [None, None]);
    assert_eq!(path_descriptors(&Op::Close { fd: FD }), [None, None]);
}

#[cfg(target_os = "linux")]
#[test]
fn a_startup_anchor_can_open_and_read_links_but_not_its_data() {
    let anchor = Ok(libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW);
    for operation in [
        Op::Open { root: FD, path: Box::from(*b"entry"), how: skein_io::kernel::OpenHow::Read },
        Op::ReadLink { dir: FD, name: Box::from(*b"entry"), buf: vec![0; skein_io::kernel::READ_LINK_MIN].into() },
    ] {
        assert_eq!(path_descriptors(&operation), [Some(FD), None]);
        assert!(permits_path_flags(&operation, anchor), "the startup anchor roots {operation:?}");
        assert!(
            !permits_path_flags(&operation, Ok(libc::O_PATH | libc::O_NOFOLLOW)),
            "a path-only entry is not a directory anchor"
        );
    }
    for operation in [Op::Read { fd: FD, buf: Box::from([0; 1]), at: 0 }, Op::Sync { fd: FD }, Op::Lock { fd: FD }] {
        assert!(!permits_path_flags(&operation, anchor), "an anchor itself has no data access: {operation:?}");
    }
}

#[test]
fn every_file_data_operation_routes_its_descriptor_through_the_flags_guard() {
    for operation in [
        Op::Read { fd: FD, buf: Box::from([0; 1]), at: 0 },
        Op::Write { fd: FD, bytes: Box::from(*b"x"), from: 0, at: 0 },
        Op::Append { fd: FD, bytes: Box::from(*b"x"), from: 0 },
        Op::Truncate { fd: FD, length: 0 },
        Op::Sync { fd: FD },
        Op::Lock { fd: FD },
    ] {
        assert_eq!(path_descriptors(&operation), [Some(FD), None], "{operation:?}");
    }
}
