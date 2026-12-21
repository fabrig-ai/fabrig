//! Named link reads beneath a startup anchor that cannot list its directory.

use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};

use skein_io::kernel::{Complete, Done, Error, Op, READ_LINK_MIN, Submit};
use skein_lib::{Queue, Token};
use skein_scratch::Scratch;

use crate::{Backend, Config, Kernel, Wait, open_path_root};

#[test]
fn a_path_root_reads_named_links_on_the_ring() {
    read_named_links(Backend::Ring);
}

#[test]
fn a_path_root_reads_named_links_on_readiness() {
    read_named_links(Backend::Readiness);
}

fn read_named_links(backend: Backend) {
    let scratch = Scratch::new("path-root-readlink");
    let directory = scratch.path();
    fs::write(directory.join("version"), b"program").expect("regular entry");
    symlink("version", directory.join("program")).expect("program link");
    fs::set_permissions(directory, fs::Permissions::from_mode(0o100)).expect("search-only directory");
    let root = open_path_root(directory).expect("an anchor needs no directory read permission");
    let mut kernel = Kernel::open_on(Config { operations: 1 }, backend).expect("kernel backend");
    for (name, expected) in [
        (b"program".as_slice(), Ok(Done::Count(7))),
        (b"version", Err(Error::NotALink)),
        (b"missing", Err(Error::NotFound)),
    ] {
        let answer = submit(
            &mut kernel,
            Op::ReadLink { dir: root, name: name.into(), buf: vec![0; READ_LINK_MIN].into_boxed_slice() },
        );
        assert_eq!(answer.result, expected, "named entry {name:?} on {backend:?}");
        let Op::ReadLink { dir, buf, .. } = answer.kind else { panic!("the submitted readlink returns") };
        assert_eq!(dir, root, "the anchor is returned unchanged");
        if expected.is_ok() {
            assert_eq!(buf.get(..7), Some(b"version".as_slice()), "the link target is not followed");
        }
    }
    assert_eq!(submit(&mut kernel, Op::Close { fd: root }).result, Ok(Done::Nothing), "release the anchor");
    fs::set_permissions(directory, fs::Permissions::from_mode(0o700)).expect("restore directory for cleanup");
}

fn submit(kernel: &mut Kernel, kind: Op) -> Complete {
    let mut records = Queue::with_capacity(1);
    records.push(Submit { op: Token::new(1), kind });
    kernel.submit(&mut records, Wait::Forever);
    assert!(records.is_empty(), "the backend accepted the operation");
    let mut answers = Queue::with_capacity(1);
    kernel.reap(&mut answers);
    let answer = answers.pop().expect("the operation completed");
    assert_eq!(answer.op, Token::new(1), "the submitted token returns");
    assert!(answers.is_empty(), "the operation completes exactly once");
    answer
}
