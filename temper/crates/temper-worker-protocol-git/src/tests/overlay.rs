use super::fixtures;
use crate::{
    invocation::{self, Command},
    overlay::{Dir, Step},
    sequence::{self, Next},
};
use alloc::boxed::Box;
use skein_lib::{Writer, bytes};
use temper_worker_domain_checkout::{git, write};

const INDEX: &[u8] = b"ways.toml";
const WAY: &[u8] = b"same.toml";
const CHARTER: &[u8] = b"new.md";

fn digits(digit: u8) -> [u8; 40] {
    [digit; 40]
}

fn line(digit: u8) -> Box<[u8]> {
    bytes::concat(&[&digits(digit), b"\n"])
}

fn row(mode: &[u8], digit: u8, name: &[u8]) -> Box<[u8]> {
    bytes::concat(&[mode, b" ", &digits(digit), b"\t", name, b"\0"])
}

fn after(op: &git::Op, next: Next, stdout: &[u8]) -> Next {
    let Next::Run(command) = next else { panic!("expected a Git invocation: {next:?}") };
    sequence::after(op, &command, 0, stdout, b"", 0, &fixtures::checkout())
}

fn listed(op: &git::Op, next: Next, expected: &[u8], entries: &[Box<[u8]>]) -> Next {
    let Next::Run(Command::Overlay(Step::List { tree, .. })) = &next else { panic!("expected ls-tree: {next:?}") };
    assert_eq!(tree.as_ref(), expected);
    let mut listing = Writer::new(size(entries));
    for entry in entries {
        listing.put(entry).unwrap();
    }
    after(op, next, &listing.finish())
}

fn made(op: &git::Op, next: Next, expected: Dir, entries: &[Box<[u8]>], digit: u8) -> Next {
    let Next::Run(Command::Overlay(Step::Make { dir, entries: input, .. })) = &next else {
        panic!("expected mktree: {next:?}")
    };
    assert_eq!(*dir, expected);
    assert_eq!(input.len(), size(entries));
    for row in entries {
        assert!(bytes::find(input, row).is_some(), "absent row: {row:?}");
    }
    after(op, next, &line(digit))
}

fn size(entries: &[Box<[u8]>]) -> usize {
    let mut size = 0_usize;
    for entry in entries {
        size = size.checked_add(entry.len()).unwrap();
    }
    size
}

#[test]
fn overlay_rebuilds_only_changed_trees_and_keeps_unrelated_entries_verbatim() {
    let tip = fixtures::COMMIT;
    let op = git::Op::WriteFiles {
        at: fixtures::at(),
        tip,
        request: Box::new(write::Request {
            message: b"write ways".as_slice().into(),
            files: Box::new([
                write::File { path: b".temper/ways.toml".as_slice().into(), text: b"index".as_slice().into() },
                write::File { path: b".temper/ways/same.toml".as_slice().into(), text: b"same way".as_slice().into() },
                write::File {
                    path: b".temper/charters/new.md".as_slice().into(),
                    text: b"new charter".as_slice().into(),
                },
            ]),
        }),
        identity: 7,
        account: None,
    };
    let mut next = sequence::first(&op);
    for (body, digit) in [(b"index".as_slice(), b'1'), (b"same way", b'2'), (b"new charter", b'3')] {
        let Next::Run(Command::Overlay(step @ Step::Hash { .. })) = &next else { panic!("expected hash-object") };
        assert_eq!(step.input(&op).as_ref(), body);
        next = after(&op, next, &line(digit));
    }
    let outside = row(b"160000 commit", b'd', b"submodule");
    let link = row(b"120000 blob", b'e', b"link\xff");
    let ways = row(b"040000 tree", b'a', b"ways");
    let ci = row(b"100644 blob", b'c', b"ci.toml");
    let hooks = row(b"040000 tree", b'b', b"hooks");
    let next = listed(
        &op,
        next,
        &invocation::hex(tip),
        &[row(b"040000 tree", b'f', b".temper"), link.clone(), outside.clone()],
    );
    let next =
        listed(&op, next, &digits(b'f'), &[ci.clone(), hooks.clone(), ways.clone(), row(b"100755 blob", b'e', INDEX)]);
    let next = listed(&op, next, &digits(b'a'), &[row(b"100644 blob", b'2', WAY)]);
    let next = made(&op, next, Dir::Charters, &[row(b"100644 blob", b'3', CHARTER)], b'4');
    let next = made(
        &op,
        next,
        Dir::Temper,
        &[ci, hooks, ways, row(b"040000 tree", b'4', b"charters"), row(b"100755 blob", b'1', INDEX)],
        b'5',
    );
    let next = made(&op, next, Dir::Root, &[row(b"040000 tree", b'5', b".temper"), outside, link], b'6');
    assert_eq!(
        next,
        Next::Run(Command::CommitTree { tree: invocation::object(&digits(b'6')).unwrap(), parent: tip, merging: None })
    );
    assert_eq!(
        after(&op, next, &line(b'7')),
        Next::End(git::Done::Committed { commit: invocation::object(&digits(b'7')).unwrap() })
    );
}
