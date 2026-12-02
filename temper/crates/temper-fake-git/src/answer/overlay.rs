//! Fake loose trees for overlay invocations (temper/docs/design/domain/worker/jobs.md, 2).
use super::{Answer, count, documents, meta, object};
use crate::{Transport, id::id};
use skein_fake_checkout::{
    Checkout,
    git::{self, Tree},
};
use std::collections::{BTreeMap, BTreeSet};
use temper_worker_domain_checkout::git::Commit;
use temper_worker_protocol_git::{invocation, overlay::Step};

pub(super) fn answer(
    checkout: &mut Checkout,
    at: &[u8],
    transport: &impl Transport,
    step: &Step,
    input: &[u8],
) -> Answer {
    match step {
        Step::Hash { .. } => documents::line(documents::blob(checkout, at, input)),
        Step::Make { .. } => match canonical(input) {
            Some(listing) => documents::line(save(checkout, at, &listing).to_vec()),
            None => Answer::local_failure(),
        },
        Step::List { tree, .. } => {
            let Some(tree) = invocation::object(tree) else { return Answer::local_failure() };
            if let Some(listing) = checkout.content(&loose(checkout, at, tree)) {
                return Answer::success(listing.to_vec());
            }
            let commit = count(tree);
            if !git::object_present(checkout, at, commit) {
                return Answer::local_failure();
            }
            let links = crate::tree::links(checkout, at, commit);
            let snapshot = transport.tree(commit);
            let files = snapshot
                .iter()
                .map(|(name, bytes)| (name.as_slice(), bytes.as_slice(), links.contains(name)))
                .collect();
            Answer::success(materialize(checkout, at, files))
        }
    }
}

fn materialize(checkout: &mut Checkout, at: &[u8], files: Vec<(&[u8], &[u8], bool)>) -> Vec<u8> {
    let mut listing = Vec::new();
    let mut directories = BTreeMap::<_, Vec<_>>::new();
    for (name, bytes, link) in files {
        if let Some((parent, child)) = split(name, b'/') {
            directories.entry(parent).or_default().push((child, bytes, link));
        } else {
            let digits = documents::blob(checkout, at, bytes);
            let mode = if link { b"120000 blob " } else { b"100644 blob " };
            row(&mut listing, mode, &digits, name);
        }
    }
    for (name, files) in directories {
        let subtree = materialize(checkout, at, files);
        let digits = save(checkout, at, &subtree);
        row(&mut listing, b"040000 tree ", &digits, name);
    }
    canonical(&listing).expect("the forge's file paths form a tree")
}

fn canonical(mut input: &[u8]) -> Option<Vec<u8>> {
    let mut entries = BTreeMap::new();
    while !input.is_empty() {
        let (row, next) = split(input, 0)?;
        let (_, name) = split(row, b'\t')?;
        if name.is_empty() || name.contains(&b'/') || entries.insert(name, row).is_some() {
            return None;
        }
        input = next;
    }
    let mut listing = Vec::new();
    for row in entries.values() {
        listing.extend_from_slice(row);
        listing.push(0);
    }
    Some(listing)
}

fn save(checkout: &mut Checkout, at: &[u8], listing: &[u8]) -> [u8; 40] {
    let mut hash = skein_lib::sha1::Sha1::new();
    hash.update(listing);
    let name = id(u64::from_be_bytes(*hash.finish().first_chunk().expect("eight bytes of tree digest")));
    let tree = invocation::object(&name).expect("counted tree id");
    checkout.write(&loose(checkout, at, tree), listing);
    name
}

fn loose(checkout: &Checkout, at: &[u8], tree: Commit) -> Vec<u8> {
    meta(checkout, at, &[b"objects/overlay/", invocation::hex(tree).as_ref()].concat())
}

fn split(bytes: &[u8], separator: u8) -> Option<(&[u8], &[u8])> {
    let (before, after) = bytes.split_at(bytes.iter().position(|&b| b == separator)?);
    Some((before, after.get(1..)?))
}

fn row(out: &mut Vec<u8>, mode: &[u8], object: &[u8], name: &[u8]) {
    for part in [mode, object, b"\t", name, b"\0"] {
        out.extend_from_slice(part);
    }
}

pub(super) fn commit(
    checkout: &mut Checkout,
    at: &[u8],
    transport: &mut impl Transport,
    tree: Commit,
    parent: Commit,
    merging: Option<Commit>,
    message: &[u8],
) -> Option<Answer> {
    let listing = checkout.content(&loose(checkout, at, tree))?;
    let parent = count(parent);
    if merging.is_some() || !git::object_present(checkout, at, parent) {
        return Some(Answer::local_failure());
    }
    let mut snapshot = Tree::new();
    let mut links = BTreeSet::new();
    if flatten(checkout, at, listing, b"", &mut snapshot, &mut links).is_none() {
        return Some(Answer::local_failure());
    }
    let commit = transport.commit_tree(parent, None, snapshot, message);
    checkout.write(&object(checkout, at, commit), b"");
    for name in links {
        crate::tree::mark_link(checkout, at, commit, &name);
    }
    Some(documents::line(id(commit).to_vec()))
}

fn flatten(
    checkout: &Checkout,
    at: &[u8],
    mut listing: &[u8],
    prefix: &[u8],
    snapshot: &mut Tree,
    links: &mut BTreeSet<Vec<u8>>,
) -> Option<()> {
    while !listing.is_empty() {
        let (row, next) = split(listing, 0)?;
        let (header, name) = split(row, b'\t')?;
        let path = [prefix, name].concat();
        if let Some(tree) = header.strip_prefix(b"040000 tree ") {
            let sub = checkout.content(&loose(checkout, at, invocation::object(tree)?))?;
            flatten(checkout, at, sub, &[path.as_slice(), b"/"].concat(), snapshot, links)?;
        } else {
            let id = header.rsplit(|&b| b == b' ').next()?;
            let contents = checkout.content(&documents::loose(checkout, at, b"blobs", id))?;
            if header.starts_with(b"120000 blob ") {
                links.insert(path.clone());
            }
            snapshot.insert(path, contents.to_vec());
        }
        listing = next;
    }
    Some(())
}
