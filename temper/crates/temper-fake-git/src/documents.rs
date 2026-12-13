//! Documents at the fake git boundary (temper/docs/design/domain/documents/README.md, 3–4).
use skein_fake_checkout::{
    Checkout, Kind,
    git::{self, Pushed, Tree},
};
use temper_worker_domain_checkout::{
    documents::{File, Invalid, Operation, Place},
    git::{Commit, Done, Fault, Missing},
    goal_plan::{self, Bounds, Why},
};

use crate::counts::Remote;

/// The checkout world arrives at typed operations rather than argv.
#[must_use]
pub fn perform(
    forge: &mut impl Remote,
    disk: &mut Checkout,
    workspace: &[u8],
    at: &Place,
    operation: Operation,
) -> Done {
    let dir = [workspace, b"/", &at.name].concat();
    match operation {
        Operation::Empty => replace(disk, &dir, &Tree::new()),
        Operation::Prepare { start, remote, reference, .. } => match forge.fetch_documents(&remote, &reference) {
            Ok(tip) if reaches(forge, crate::answer::count(start), tip) => {
                replace(disk, &dir, &forge.tree(crate::answer::count(start)))
            }
            Ok(_) => missing(),
            Err(fault) => failed(&fault),
        },
        Operation::Scan => scan(disk, workspace, &at.name, &dir),
        Operation::Commit { parent, files, title, .. } => {
            let tree = files.into_iter().map(|file| (file.name.into_vec(), file.bytes.into_vec())).collect();
            match forge.commit_documents(parent.map(crate::answer::count), tree, &title) {
                Some(commit) => Done::Committed { commit: name(commit) },
                None => Done::Failed { fault: Fault::Broken },
            }
        }
        Operation::Push { remote, reference, commit, expected, .. } => match forge.push_documents(
            &remote,
            &reference,
            crate::answer::count(commit),
            expected.map(crate::answer::count),
        ) {
            Ok(Pushed::Pushed) => Done::Succeeded,
            Ok(Pushed::Rejected) => Done::Rejected,
            Err(fault) => failed(&fault),
        },
        Operation::Tip { remote, reference, .. } => match forge.fetch_documents(&remote, &reference) {
            Ok(commit) => Done::Fetched { commit: name(commit) },
            Err(fault) => failed(&fault),
        },
    }
}

fn replace(disk: &mut Checkout, dir: &[u8], tree: &Tree) -> Done {
    disk.remove(dir);
    disk.mkdir(dir);
    let mut files = Vec::new();
    let mut bounds = Bounds::empty();
    for (name, bytes) in tree {
        if !name.contains(&b'/') {
            if bounds.regular(name, bytes.len() as u64).is_some() {
                return Done::Failed { fault: Fault::Broken };
            }
            disk.write(&[dir, b"/", name].concat(), bytes);
            files.push(File { name: name.as_slice().into(), bytes: bytes.as_slice().into() });
        }
    }
    Done::DocumentFiles { files: files.into_boxed_slice() }
}

fn scan(disk: &mut Checkout, workspace: &[u8], directory: &[u8], dir: &[u8]) -> Done {
    let root = disk.root(workspace);
    let Ok((entries, _)) = disk.scan(root, directory, goal_plan::FILES as usize + 1) else {
        return Done::Failed { fault: Fault::Broken };
    };
    let mut files = Vec::new();
    let mut bounds = Bounds::empty();
    for (name, kind) in entries {
        let path = [dir, b"/", &name].concat();
        let why = match kind {
            Kind::File => {
                let bytes = disk.content(&path).expect("regular listed file");
                let why = bounds.regular(&name, bytes.len() as u64);
                if why.is_none() {
                    files.push(File { name: name.clone().into_boxed_slice(), bytes: bytes.into() });
                }
                why
            }
            Kind::Directory => Some(Why::Directory),
            Kind::Link => Some(Why::Link),
            Kind::Special => Some(Why::NotRegular),
        };
        if let Some(why) = why {
            return Done::InvalidDocuments(Invalid { name: name.into_boxed_slice(), why });
        }
    }
    Done::DocumentFiles { files: files.into_boxed_slice() }
}

fn reaches(forge: &impl Remote, ancestor: u64, tip: u64) -> bool {
    let mut remaining = vec![tip];
    let mut seen = std::collections::BTreeSet::new();
    while let Some(at) = remaining.pop() {
        if at == ancestor {
            return true;
        }
        if seen.insert(at) {
            remaining.extend(forge.parent(at));
            remaining.extend(forge.merge_parent(at));
        }
    }
    false
}

fn name(commit: u64) -> Commit {
    let mut raw = [0_u8; 32];
    raw[..20].copy_from_slice(&skein_fake_forge_domain::object_bytes(commit));
    Commit::new(raw)
}

fn missing() -> Done {
    Done::Failed { fault: Fault::Missing { missing: Missing::Commit } }
}

fn failed(fault: &git::Fault) -> Done {
    let fault = match fault {
        git::Fault::Missing(git::What::Repository) => Fault::Missing { missing: Missing::Repository },
        git::Fault::Missing(git::What::Branch | git::What::Commit) => return missing(),
        git::Fault::Refused => Fault::Refused,
        git::Fault::Workflows { .. } => Fault::Workflows,
        git::Fault::Unreachable => Fault::Unreachable,
    };
    Done::Failed { fault }
}
