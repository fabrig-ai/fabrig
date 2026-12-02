//! Bare-store argv and objects (temper/docs/design/testing/fakes.md, section 3).
use super::{Answer, count_bytes, failed, fetched, meta, object, pushed_ref, text};
use crate::{
    Transport,
    id::{hex, id},
};
use skein_fake_checkout::{
    Checkout,
    git::{self, Fault, ObjectFormat, Pushed, Tree, What},
};
use skein_lib::{sha1::Sha1, sha256::Sha256};
use std::collections::BTreeMap;
use temper_worker_domain_checkout::git::Commit;
use temper_worker_protocol_git::{documents::Step, invocation};

pub(super) fn answer(
    checkout: &mut Checkout,
    at: &[u8],
    transport: &mut impl Transport,
    step: &Step,
    input: &[u8],
) -> Answer {
    if !checkout.exists(&meta(checkout, at, b"HEAD")) {
        return Answer::local_failure();
    }
    match step {
        Step::Hash { .. } => line(blob(checkout, at, input)),
        Step::Tree { .. } => make_tree(checkout, at, input).map_or_else(Answer::local_failure, line),
        Step::Commit { tree, parent } => commit(checkout, at, transport, *tree, *parent, input),
        Step::Push { reference, remote, commit, expected } => {
            push(checkout, at, transport, remote, reference, *commit, *expected)
        }
        Step::Fetch { workspace, remote, reference } => {
            let target = format!("refs/temper/{}/documents", workspace.raw());
            fetch(checkout, at, transport, remote, reference, target.as_bytes())
        }
        Step::Ancestor { start, tip } => {
            let (Some(start), Some(tip)) = (present(checkout, at, *start), present(checkout, at, *tip)) else {
                return Answer::local_failure();
            };
            Answer { exit: u8::from(!transport.is_ancestor(start, tip)), ..Answer::success(Vec::new()) }
        }
        Step::List { start } => list(checkout, at, transport, *start),
        Step::Blobs { .. } => batch(checkout, at, input),
    }
}

pub(super) fn line(mut name: Vec<u8>) -> Answer {
    name.push(b'\n');
    Answer::success(name)
}

pub(super) fn blob(checkout: &mut Checkout, at: &[u8], bytes: &[u8]) -> Vec<u8> {
    let name = hash(git::object_format(checkout, at), "blob", bytes);
    checkout.write(&loose(checkout, at, b"blobs", &name), bytes);
    name
}

fn hash(format: ObjectFormat, kind: &str, bytes: &[u8]) -> Vec<u8> {
    let header = format!("{} {}\0", kind, bytes.len());
    match format {
        ObjectFormat::Sha1 => {
            let mut hash = Sha1::new();
            hash.update(header.as_bytes());
            hash.update(bytes);
            hex(&hash.finish()).to_vec()
        }
        ObjectFormat::Sha256 => {
            let mut hash = Sha256::new();
            hash.update(header.as_bytes());
            hash.update(bytes);
            let bytes = hash.finish();
            [
                hex(bytes.first_chunk::<20>().expect("SHA-256 prefix")).as_slice(),
                &hex(bytes.last_chunk::<20>().expect("SHA-256 suffix"))[16..],
            ]
            .concat()
        }
    }
}

pub(super) fn loose(checkout: &Checkout, at: &[u8], kind: &[u8], name: &[u8]) -> Vec<u8> {
    meta(checkout, at, &[b"objects/documents/", kind, b"/", name].concat())
}

fn make_tree(checkout: &mut Checkout, at: &[u8], input: &[u8]) -> Option<Vec<u8>> {
    let entries = entries(input)?;
    let format = git::object_format(checkout, at);
    let mut bytes = Vec::new();
    for (name, digits) in entries {
        let raw = invocation::object(digits)?.raw();
        let raw: &[u8] = match format {
            ObjectFormat::Sha1 if digits.len() == 40 => &raw[..20],
            ObjectFormat::Sha256 if digits.len() == 64 => &raw,
            ObjectFormat::Sha1 | ObjectFormat::Sha256 => return None,
        };
        if !checkout.exists(&loose(checkout, at, b"blobs", digits)) {
            return None;
        }
        bytes.extend(b"100644 ");
        bytes.extend(name);
        bytes.push(0);
        bytes.extend(raw);
    }
    let name = hash(format, "tree", &bytes);
    checkout.write(&loose(checkout, at, b"trees", &name), input);
    Some(name)
}

fn entries(mut input: &[u8]) -> Option<BTreeMap<&[u8], &[u8]>> {
    let mut files = BTreeMap::new();
    while !input.is_empty() {
        let (row, rest) = split(input, b'\0')?;
        let (digits, name) = split(row.strip_prefix(b"100644 blob ")?, b'\t')?;
        if name.is_empty()
            || name == b"."
            || name == b".."
            || name.contains(&b'/')
            || files.insert(name, digits).is_some()
        {
            return None;
        }
        input = rest;
    }
    Some(files)
}

fn split(bytes: &[u8], separator: u8) -> Option<(&[u8], &[u8])> {
    let (before, after) = bytes.split_at(bytes.iter().position(|&byte| byte == separator)?);
    Some((before, after.get(1..)?))
}

fn commit(
    checkout: &mut Checkout,
    at: &[u8],
    transport: &mut impl Transport,
    tree: Commit,
    parent: Option<Commit>,
    message: &[u8],
) -> Answer {
    let parent = match parent {
        Some(parent) => match present(checkout, at, parent) {
            Some(parent) => Some(parent),
            None => return Answer::local_failure(),
        },
        None => None,
    };
    let Some(tree) = checkout.content(&loose(checkout, at, b"trees", &invocation::hex(tree))) else {
        return Answer::local_failure();
    };
    let mut snapshot = Tree::new();
    for (name, digits) in entries(tree).expect("stored tree entries") {
        let content = checkout.content(&loose(checkout, at, b"blobs", digits)).expect("tree names stored blobs");
        snapshot.insert(name.to_vec(), content.to_vec());
    }
    let Some(commit) = transport.commit_documents(parent, snapshot, message) else {
        return Answer::local_failure();
    };
    checkout.write(&object(checkout, at, commit), b"");
    line(id(commit).to_vec())
}

fn present(checkout: &Checkout, at: &[u8], commit: Commit) -> Option<u64> {
    let commit = skein_fake_forge_forgejo::routes::commit(&skein_forge::forgejo::id::ObjectId {
        format: skein_forge::forgejo::id::ObjectFormat::Sha1,
        bytes: commit.raw(),
    })?;
    git::object_present(checkout, at, commit).then_some(commit)
}

fn push(
    checkout: &Checkout,
    at: &[u8],
    transport: &mut impl Transport,
    remote: &[u8],
    reference: &[u8],
    commit: Commit,
    expected: Option<Commit>,
) -> Answer {
    let Some(commit) = present(checkout, at, commit) else {
        return Answer::local_failure();
    };
    let expected = if let Some(old) = expected {
        // A lease names the remote head, even if it is not in this store.
        super::count(old).into()
    } else {
        None
    };
    let reply = |flag, summary, exit| pushed_ref(remote, reference, commit, flag, summary, exit);
    match transport.push_documents(remote, reference, commit, expected) {
        Ok(Pushed::Pushed) => match expected {
            None => reply(b'*', "[new reference]", 0),
            Some(old) if old == commit => reply(b'=', "[up to date]", 0),
            Some(old) => reply(b' ', &format!("{:.7}..{:.7}", text(&id(old)), text(&id(commit))), 0),
        },
        Ok(Pushed::Rejected) => reply(b'!', "[rejected] (stale info)", 1),
        Err(Fault::Refused) if transport.authenticated() => {
            reply(b'!', "[remote rejected] (pre-receive hook declined)", 1)
        }
        Err(fault) => failed(remote, fault),
    }
}

fn fetch(
    checkout: &mut Checkout,
    at: &[u8],
    transport: &mut impl Transport,
    remote: &[u8],
    reference: &[u8],
    target: &[u8],
) -> Answer {
    let commit = match transport.fetch_documents(remote, reference) {
        Ok(commit) => commit,
        Err(Fault::Missing(What::Branch | What::Commit)) => {
            return Answer {
                exit: 128,
                stdout: Vec::new(),
                stderr: format!("fatal: couldn't find remote ref {}\n", text(reference)).into_bytes(),
            };
        }
        Err(fault) => return failed(remote, fault),
    };
    let previous = checkout.content(&meta(checkout, at, target)).map_or(0, count_bytes);
    let mut pending = vec![commit];
    while let Some(parent) = pending.pop() {
        if !git::object_present(checkout, at, parent) {
            checkout.write(&object(checkout, at, parent), b"");
            pending.extend(transport.parent(parent));
            pending.extend(transport.merge_parent(parent));
        }
    }
    git::update_ref(checkout, at, target, commit).expect("documents fetch brought the commit");
    fetched(transport, target, previous, commit)
}

fn list(checkout: &mut Checkout, at: &[u8], transport: &impl Transport, commit: Commit) -> Answer {
    let Some(commit) = present(checkout, at, commit) else {
        return Answer::local_failure();
    };
    let mut out = Vec::new();
    for (name, content) in transport.tree(commit) {
        if name.contains(&b'/') {
            continue;
        }
        // The forge's tree supplies fetched blobs on demand; batch reads them from this store.
        let name_of_blob = blob(checkout, at, &content);
        out.extend(b"100644 blob ");
        out.extend(name_of_blob);
        out.extend(format!(" {:>7}\t", content.len()).as_bytes());
        out.extend(name);
        out.push(0);
    }
    Answer::success(out)
}

fn batch(checkout: &Checkout, at: &[u8], input: &[u8]) -> Answer {
    let mut out = Vec::new();
    if input.is_empty() {
        return Answer::success(out);
    }
    let input = input.strip_suffix(b"\n").unwrap_or(input);
    for digits in input.split(|&byte| byte == b'\n') {
        let bytes = invocation::object(digits).and_then(|_| checkout.content(&loose(checkout, at, b"blobs", digits)));
        out.extend(digits);
        if let Some(bytes) = bytes {
            out.extend(format!(" blob {}\n", bytes.len()).as_bytes());
            out.extend(bytes);
            out.push(b'\n');
        } else {
            out.extend(b" missing\n");
        }
    }
    Answer::success(out)
}
