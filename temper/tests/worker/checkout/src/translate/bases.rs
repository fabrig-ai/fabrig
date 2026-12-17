//! Bases on the domain-face fake disk (temper/docs/design/protocol/git-bases.md, 2–6).

use skein_lib::Token;
use temper_fake_checkout::git::{self, Remote};
use temper_fake_checkout::{Checkout, Kind};
use temper_worker_domain_checkout::bases::{self, Copies, Kept, Operation};
use temper_worker_domain_checkout::git::{Commit, Done, Fault, Place, PushDiagnostic};

use super::{failed, fake, init_workspace_repository, machine, store_path};

pub(crate) const HOOK: &[u8] = b".temper/hooks/warm";
const HEAD: &[u8] = b"temper-base 1";

pub(crate) fn token(remote: &[u8]) -> Token {
    Token::new(u64::from_be_bytes(*skein_lib::sha256::digest(remote).first_chunk().expect("SHA-256 prefix")))
}

pub(crate) fn path(base: Token, warming: bool) -> Vec<u8> {
    let root = if warming { "warming" } else { "bases" };
    format!("{root}/{}", base.raw()).into_bytes()
}

fn beneath(dir: &[u8], name: &[u8]) -> Vec<u8> {
    [dir, b"/", name].concat()
}

pub(super) fn perform(forge: &mut impl Remote, disk: &mut Checkout, base: Token, op: Operation) -> Done {
    let warm = path(base, true);
    let live = path(base, false);
    let store = store_path(base);
    let git = beneath(&warm, b"git");
    let tree = beneath(&warm, b"tree");
    match op {
        Operation::Look { remote, head, .. } => look(forge, disk, base, &store, &remote, head),
        Operation::Copy { by: Copies::Clone | Copies::Bytes } => {
            aside(disk, &warm);
            if disk.content(&beneath(&live, b"head")).is_none() {
                return Done::Failed { fault: Fault::Broken };
            }
            copy_base(disk, &live, &warm);
            Done::Succeeded
        }
        Operation::Make { remote } => {
            assert!(disk.exists(&store), "a base borrows a made store");
            aside(disk, &warm);
            disk.mkdir(&beneath(&warm, b"home"));
            git::init_with_format(disk, &git, true, git::object_format(disk, &store));
            disk.write(&beneath(&git, b"remote"), &remote);
            let alternate = format!("../../../../stores/{}/objects\n", base.raw());
            disk.write(&beneath(&git, b"objects/info/alternates"), alternate.as_bytes());
            disk.write(&beneath(&tree, b".git/objects/info/alternates"), b"../../../git/objects\n");
            Done::Succeeded
        }
        Operation::CheckOut { head, .. } => {
            let head = fake(head);
            git::update_ref(disk, &git, b"refs/temper/fetched", head).expect("Look brought the head into the store");
            check_out(disk, &tree, &forge.tree(head), None, true);
            disk.write(&beneath(&git, b"index"), &head.to_le_bytes());
            let head = head_line(head);
            disk.write(&beneath(&git, b"HEAD"), &head);
            disk.write(&beneath(&tree, b".git/HEAD"), &head);
            machine::add_pack(disk, &git);
            Done::Succeeded
        }
        Operation::Contents { head, .. } => {
            // Commit objects in this fake already carry all their files' contents.
            assert!(git::object_present(disk, &git, fake(head)), "Contents borrows the fetched head");
            Done::Succeeded
        }
        Operation::Check { head } => {
            let files = forge
                .tree(fake(head))
                .into_iter()
                .filter_map(|(name, bytes)| {
                    (disk.content(&beneath(&tree, &name)) != Some(&bytes)).then_some(name.into())
                })
                .collect();
            Done::Base(bases::Done::Checked { files, cut: false })
        }
        Operation::Pack { store: pack_store } => {
            if pack_store {
                machine::pack(disk, &store);
            }
            machine::pack(disk, &git);
            Done::Succeeded
        }
        Operation::Place { remote, head, when } => place_base(disk, base, &remote, head, when, false),
        Operation::Discard => {
            aside(disk, &warm);
            Done::Succeeded
        }
        Operation::Retire => {
            aside(disk, &live);
            aside(disk, &warm);
            Done::Succeeded
        }
    }
}

pub(crate) fn place_base(
    disk: &mut Checkout,
    base: Token,
    remote: &[u8],
    head: Commit,
    when: u64,
    fail_move: bool,
) -> Done {
    let warm = path(base, true);
    let live = path(base, false);
    let head_line = head_line(fake(head));
    assert_eq!(disk.content(&beneath(&warm, b"git/HEAD")), Some(head_line.as_slice()), "the head being placed");
    let when = when.to_string();
    let mark = [HEAD, b"\n", remote, b"\n", &head_line, when.as_bytes(), b"\n"].concat();
    disk.write(&beneath(&warm, b"head"), &mark);
    aside(disk, &live);
    if fail_move {
        return Done::FailedWithOutput {
            fault: Fault::Broken,
            diagnostic: super::git_limits::PushDiagnostic::new(b"scripted second move fault", 0),
        };
    }
    copy_base(disk, &warm, &live);
    disk.remove(&warm);
    Done::Succeeded
}

fn look(forge: &mut impl Remote, disk: &mut Checkout, base: Token, store: &[u8], remote: &[u8], head: Commit) -> Done {
    assert!(disk.exists(store), "Look uses a made store");
    let Some(head) = super::fake_id(head) else {
        return Done::Failed { fault: Fault::Missing { missing: super::Missing::Commit } };
    };
    match git::fetch(forge, disk, remote, store, git::Want::Commit(head)) {
        Ok(fetched) => {
            assert_eq!(fetched, head);
            let reference = format!("refs/temper/bases/{}", base.raw());
            git::update_ref(disk, store, reference.as_bytes(), head).expect("head fetched");
            machine::add_pack(disk, store);
            let tree = forge.tree(head);
            let hook = tree.contains_key(HOOK) || tree.keys().any(|name| name.starts_with(b".temper/hooks/warm/"));
            Done::Base(bases::Done::Looked { hook })
        }
        Err(fault) => failed(&fault),
    }
}

pub(super) fn copy_workspace(disk: &mut Checkout, at: &Place, remote: &[u8], store: Token, head: Commit) -> Done {
    assert!(disk.exists(&super::dir(at.workspace)), "a workspace made before its copy");
    let to = super::path(at);
    aside(disk, &to);
    let live = path(store, false);
    let tree = beneath(&live, b"tree");
    let index = beneath(&live, b"git/index");
    let objects = beneath(&live, b"git/objects");
    let head = fake(head);
    if !disk.exists(&tree) || !disk.exists(&objects) || disk.content(&index) != Some(head.to_le_bytes().as_slice()) {
        return broken(b"cp", b"incomplete base tree, index or objects");
    }

    // This face folds the worker's git directory into the view. Both copy modes
    // give it private bytes: the fake models neither reflinks nor mtimes.
    copy_files(disk, &tree, &to);
    let git = beneath(&to, b".git");
    aside(disk, &git);
    copy_files(disk, &index, &beneath(&git, b"index"));
    copy_files(disk, &objects, &beneath(&git, b"objects"));
    init_workspace_repository(disk, at, remote, store);
    if !git::object_present(disk, &to, head) {
        aside(disk, &to);
        return broken(b"update-ref", b"base head missing");
    }
    workspace_head(disk, &git, head);
    Done::Succeeded
}

pub(super) fn check_out_workspace(
    forge: &impl Remote,
    disk: &mut Checkout,
    dir: &[u8],
    head: u64,
    previous: Option<u64>,
    copied_index: bool,
) -> Done {
    assert!(git::object_present(disk, dir, head), "a checkout is of a commit fetched into the repository");
    let git = beneath(dir, b".git");
    let index = beneath(&git, b"index");
    if copied_index && previous.is_none_or(|head| disk.content(&index) != Some(head.to_le_bytes().as_slice())) {
        return broken(b"checkout", b"copied index does not match HEAD");
    }
    let tracked = previous.map(|head| forge.tree(head));
    check_out(disk, dir, &forge.tree(head), tracked.as_ref(), copied_index);
    // The fake represents the refreshed index by the commit whose tree it holds.
    disk.write(&index, &head.to_le_bytes());
    workspace_head(disk, &git, head);
    disk.remove(&beneath(&git, b"temper-conflicts"));
    disk.remove(&beneath(&git, b"MERGE_HEAD"));
    Done::Succeeded
}

fn head_line(head: u64) -> Vec<u8> {
    [temper_fake_git::id::id(head).as_slice(), b"\n"].concat()
}

fn workspace_head(disk: &mut Checkout, git: &[u8], head: u64) {
    disk.write(&beneath(git, b"HEAD"), &head_line(head));
    disk.write(&beneath(git, b"temper-head"), &head.to_le_bytes());
}

fn broken(invocation: &'static [u8], output: &[u8]) -> Done {
    Done::FailedWithOutput { fault: Fault::Broken, diagnostic: PushDiagnostic::new(output, 0).named(invocation) }
}

fn check_out(disk: &mut Checkout, dir: &[u8], tree: &git::Tree, previous: Option<&git::Tree>, only_changed: bool) {
    // The fixtures use a root .gitignore with directory names, and regular files.
    let ignored = tree.get(b".gitignore".as_slice()).into_iter().flat_map(|bytes| bytes.split(|byte| *byte == b'\n'));
    let ignored: Vec<_> = ignored.filter(|line| line.ends_with(b"/")).collect();
    for name in disk.tree(dir).keys() {
        if !temper_fake_checkout::in_git(name)
            && !tree.contains_key(name)
            && (previous.is_some_and(|tracked| tracked.contains_key(name))
                || !ignored.iter().any(|prefix| name.starts_with(prefix)))
        {
            disk.remove(&beneath(dir, name));
        }
    }
    for (name, bytes) in tree {
        let at = beneath(dir, name);
        if !only_changed || disk.content(&at) != Some(bytes) {
            disk.write(&at, bytes);
        }
    }
}

fn copy_base(disk: &mut Checkout, from: &[u8], to: &[u8]) {
    assert!(disk.exists(from) && !disk.exists(to), "a base moves or copies to an absent destination");
    // Keep the empty directories the base needs, and copy its regular files. The
    // fake has no block sharing, so both cp modes produce the same file contents.
    for dir in [b"home".as_slice(), b"tree", b"git"] {
        if disk.exists(&beneath(from, dir)) {
            disk.mkdir(&beneath(to, dir));
        }
    }
    copy_files(disk, from, to);
}

fn copy_files(disk: &mut Checkout, from: &[u8], to: &[u8]) {
    if let Some(bytes) = disk.content(from) {
        let bytes = bytes.to_vec();
        disk.write(to, &bytes);
    } else {
        disk.mkdir(to);
        for (name, bytes) in disk.tree(from) {
            disk.write(&beneath(to, &name), &bytes);
        }
    }
}

pub(super) fn aside(disk: &mut Checkout, from: &[u8]) {
    if !disk.exists(from) {
        return;
    }
    let mut serial = 0_u64;
    let to = loop {
        let at = format!("trash/base-{serial}").into_bytes();
        if !disk.exists(&at) {
            break at;
        }
        serial = serial.checked_add(1).expect("trash serial fits");
    };
    copy_files(disk, from, &to);
    disk.remove(from);
}

pub(crate) fn restore(disk: &mut Checkout) -> Box<[Kept]> {
    disk.mkdir(b"bases");
    aside(disk, b"warming");
    disk.mkdir(b"warming");
    let root = disk.root(b"");
    let (entries, _) = disk.scan(root, b"bases", usize::MAX).expect("base directory");
    let mut kept = Vec::new();
    for (name, kind) in entries {
        let at = beneath(b"bases", &name);
        if kind == Kind::Directory
            && let Some(base) = read(disk, root, &at, &name)
        {
            kept.push(base);
        } else {
            aside(disk, &at);
        }
    }
    kept.sort_by_key(|base| std::cmp::Reverse(base.when));
    kept.into_boxed_slice()
}

fn read(disk: &Checkout, root: u64, at: &[u8], name: &[u8]) -> Option<Kept> {
    let mark = disk.content(&beneath(at, b"head"))?;
    if mark.len() > 4096 {
        return None;
    }
    let mut lines = mark.split(|byte| *byte == b'\n');
    if lines.next()? != HEAD {
        return None;
    }
    let (remote, id, when) = (lines.next()?, lines.next()?, lines.next()?);
    if lines.next()? != b"" || lines.next().is_some() || remote.contains(&0) || remote.is_empty() {
        return None;
    }
    let base = token(remote);
    if base.raw().to_string().as_bytes() != name || !when.iter().all(u8::is_ascii_digit) {
        return None;
    }
    for dir in [beneath(at, b"tree"), beneath(at, b"git"), store_path(base)] {
        // Scan the parent so a final link is not mistaken for a directory.
        let split = dir.iter().rposition(|byte| *byte == b'/')?;
        let (parent, name) = (&dir[..split], &dir[split + 1..]);
        let (entries, _) = disk.scan(root, parent, usize::MAX).ok()?;
        if !entries.iter().any(|(entry, kind)| entry == name && *kind == Kind::Directory) {
            return None;
        }
    }
    if disk.content(&beneath(at, b"git/HEAD"))? != [id, b"\n"].concat() {
        return None;
    }
    // The fake forge uses its counted SHA-1 spelling.
    let hex = str::from_utf8(id.get(16..32)?).ok()?;
    let count = u64::from_str_radix(hex, 16).ok()?;
    if id != temper_fake_git::id::id(count) {
        return None;
    }
    Some(Kept { remote: remote.into(), head: super::commit(count), when: str::from_utf8(when).ok()?.parse().ok()? })
}
