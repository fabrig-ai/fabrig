//! The fake's committed hook reads (temper/docs/design/protocol/git-operations.md, 1.16).
use super::{Answer, id};
use skein_fake_checkout::{
    Checkout,
    git::{self, Remote, Tree},
};
use temper_worker_domain_checkout::git::Commit;
use temper_worker_protocol_git::invocation::CopyCommand;

const HOOKS: &[u8] = b".temper/hooks";
const DELIVER: &[u8] = b".temper/hooks/deliver";
const FINISH: &[u8] = b".temper/hooks/finish";

#[derive(Clone, Copy)]
enum Tag {
    Hooks = 1,
    DeliverTree = 2,
    FinishTree = 3,
    FinishLink = 4,
}

pub(super) fn read(command: &CopyCommand, checkout: &Checkout, at: &[u8], transport: &impl Remote) -> Answer {
    lookup(command, checkout, at, transport).map_or_else(Answer::local_failure, Answer::success)
}

fn lookup(command: &CopyCommand, checkout: &Checkout, at: &[u8], transport: &impl Remote) -> Option<Vec<u8>> {
    let mut stdout = Vec::new();
    match command {
        CopyCommand::HookDirectory { commit } => {
            let commit = skein_fake_forge_domain::commit_count(&commit.raw())?;
            let tree = committed_tree(checkout, at, transport, commit)?;
            if let Some(content) = tree.get(HOOKS) {
                let mode = blob_mode(crate::tree::links(checkout, at, commit).contains(HOOKS));
                entry(&mut stdout, mode, &blob_id(content), HOOKS);
            } else if is_tree(&tree, HOOKS) {
                entry(&mut stdout, b"040000 tree", &tagged_id(commit, Tag::Hooks), HOOKS);
            }
        }
        CopyCommand::HookEntries { tree } => {
            let commit = source(*tree, Tag::Hooks)?;
            let tree = committed_tree(checkout, at, transport, commit)?;
            if !is_tree(&tree, HOOKS) {
                return None;
            }
            let links = crate::tree::links(checkout, at, commit);
            for (name, path, tag) in
                [(b"deliver".as_slice(), DELIVER, Tag::DeliverTree), (b"finish", FINISH, Tag::FinishTree)]
            {
                if let Some(content) = tree.get(path) {
                    let linked = links.contains(path);
                    let oid =
                        if linked && path == FINISH { tagged_id(commit, Tag::FinishLink) } else { blob_id(content) };
                    entry(&mut stdout, blob_mode(linked), &oid, name);
                } else if is_tree(&tree, path) {
                    entry(&mut stdout, b"040000 tree", &tagged_id(commit, tag), name);
                }
            }
        }
        CopyCommand::HookLink { blob, .. } => {
            let commit = source(*blob, Tag::FinishLink)?;
            let mut tree = committed_tree(checkout, at, transport, commit)?;
            return if crate::tree::links(checkout, at, commit).contains(FINISH) { tree.remove(FINISH) } else { None };
        }
        CopyCommand::Clean
        | CopyCommand::Quit
        | CopyCommand::Replay { .. }
        | CopyCommand::Head
        | CopyCommand::Abort { .. } => {
            unreachable!("only hook reads are dispatched here")
        }
    }
    Some(stdout)
}

fn committed_tree(checkout: &Checkout, at: &[u8], transport: &impl Remote, commit: u64) -> Option<Tree> {
    git::object_present(checkout, at, commit).then(|| transport.tree(commit))
}

fn is_tree(tree: &Tree, path: &[u8]) -> bool {
    let prefix = [path, b"/"].concat();
    tree.range(prefix.clone()..).next().is_some_and(|(name, _)| name.starts_with(&prefix))
}

fn entry(stdout: &mut Vec<u8>, mode: &[u8], id: &[u8; 40], name: &[u8]) {
    stdout.extend_from_slice(mode);
    stdout.push(b' ');
    stdout.extend(id);
    stdout.push(b'\t');
    stdout.extend_from_slice(name);
    stdout.push(0);
}

fn blob_mode(link: bool) -> &'static [u8] {
    if link { b"120000 blob" } else { b"100644 blob" }
}

fn blob_id(content: &[u8]) -> [u8; 40] {
    // A deliver receipt keeps its identity across commits with the same blob.
    let mut hash = skein_lib::sha1::Sha1::new();
    hash.update(format!("blob {}\0", content.len()).as_bytes());
    hash.update(content);
    crate::id::hex(&hash.finish())
}

// The fake stores flat trees. A tag in the counted id's zero suffix lets a
// later invocation find a subtree or link in its locally held source commit.
fn tagged_id(commit: u64, tag: Tag) -> [u8; 40] {
    let mut digits = id(commit);
    digits[39] = b'0' + tag as u8;
    digits
}

fn source(object: Commit, tag: Tag) -> Option<u64> {
    let mut raw = object.raw();
    if raw[19] != tag as u8 {
        return None;
    }
    raw[19] = 0;
    skein_fake_forge_domain::commit_count(&raw)
}
