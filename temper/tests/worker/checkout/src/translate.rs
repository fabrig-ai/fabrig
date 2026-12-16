//! Between the checkout's operations and the fakes, as the protocol layer
//! and io would translate them: io names a workspace's directory by its token,
//! and a repository's by the workspace's and the repository's name; a commit
//! uses the fake forge's shared object spelling (skein's testing/fakes/forge.md, 3).

use skein_lib::Token;
use std::collections::BTreeMap;
use temper_fake_checkout::Checkout;
use temper_fake_checkout::git::{self, Pushed, Remote, What};
use temper_fake_git::merge_kept;
pub use temper_fake_git::tree::{links, mark_link};
use temper_worker_domain_checkout::{
    FinishHook,
    bases::Copies,
    git::{self as git_limits, Commit, Done, Fault, Missing, Op, Place, Trees},
    goal_plan::{Compare, Compared, Entry, Scan},
};

mod bases;
mod chat;
mod machine;
pub(crate) use bases::{
    HOOK as WARM_HOOK, path as base_path, place_base, restore as restore_bases, token as base_token,
};
pub use machine::{cut, perform_with_capacity, used, writes};

/// The domain's name for the fake's commit `fake`.
#[must_use]
pub fn commit(fake: u64) -> Commit {
    let mut raw = [0; 32];
    raw[..20].copy_from_slice(&skein_fake_forge_domain::object_bytes(fake));
    Commit::new(raw)
}

/// The fake's name for the domain's `commit`.
#[must_use]
pub fn fake(commit: Commit) -> u64 {
    fake_id(commit).expect("a commit the forge named")
}

fn fake_id(commit: Commit) -> Option<u64> {
    let raw = commit.raw();
    let mut count = [0; 8];
    count.copy_from_slice(&raw[8..16]);
    let count = u64::from_be_bytes(count);
    (commit == self::commit(count)).then_some(count)
}

/// Where io keeps the workspace `workspace`.
#[must_use]
pub fn dir(workspace: Token) -> Vec<u8> {
    temper_fake_checkout::layout::dir(workspace)
}

/// Where io keeps the repository at `place`.
#[must_use]
pub fn path(place: &Place) -> Vec<u8> {
    temper_fake_checkout::layout::path(place.workspace, &place.repository)
}

/// Every fake disk file's bytes and write version, including metadata.
#[must_use]
pub fn disk_snapshot(disk: &Checkout) -> BTreeMap<Vec<u8>, (Vec<u8>, u64)> {
    disk.files()
        .into_iter()
        .map(|(path, bytes)| (path.to_vec(), (bytes.to_vec(), disk.version(path).expect("file"))))
        .collect()
}

/// The workspace an operation is in.
#[must_use]
pub fn workspace(op: &Op) -> Option<Token> {
    match op {
        Op::Documents { at, .. } => Some(at.workspace),
        Op::ChatFiles { at, .. } => Some(at.workspace),
        Op::Store { .. } | Op::Base { .. } => None,
        Op::Keep { workspace, .. } | Op::Make { workspace, .. } => Some(*workspace),
        Op::Clone { at, .. }
        | Op::CopyBase { at, .. }
        | Op::Reds { at, .. }
        | Op::Reset { at, .. }
        | Op::Pack { at, .. }
        | Op::Point { at, .. }
        | Op::Fetch { at, .. }
        | Op::Counts { at, .. }
        | Op::Create { at, .. }
        | Op::CheckOut { at, .. }
        | Op::Replay { at, .. }
        | Op::FinishHook { at, .. }
        | Op::DiffPaths { at, .. }
        | Op::Tracked { at, .. }
        | Op::Message { at, .. }
        | Op::CommitMessages { at, .. }
        | Op::Brings { at, .. }
        | Op::IsAncestor { at, .. }
        | Op::Contents { at, .. }
        | Op::Merge { at, .. }
        | Op::ProjectHead { at, .. }
        | Op::WriteFiles { at, .. }
        | Op::Commit { at, .. }
        | Op::Push { at, .. }
        | Op::PushLeased { at, .. } => Some(at.workspace),
    }
}

/// The identity an operation acts as, if it names one.
#[must_use]
pub fn identity(op: &Op) -> Option<u32> {
    match op {
        Op::Base { operation, .. } => {
            let (identity, _) = operation.identity_and_account()?;
            Some(identity)
        }
        Op::Documents { operation, .. } => operation.identity(),
        Op::Store { identity, .. }
        | Op::CheckOut { identity, .. }
        | Op::Contents { identity, .. }
        | Op::Replay { identity, .. }
        | Op::Merge { identity, .. }
        | Op::Fetch { identity, .. }
        | Op::Counts { identity, .. }
        | Op::Create { identity, .. }
        | Op::ProjectHead { identity, .. }
        | Op::WriteFiles { identity, .. }
        | Op::Commit { identity, .. }
        | Op::Push { identity, .. }
        | Op::PushLeased { identity, .. } => Some(*identity),
        Op::ChatFiles { .. }
        | Op::Reds { .. }
        | Op::Reset { .. }
        | Op::Pack { .. }
        | Op::Point { .. }
        | Op::Clone { .. }
        | Op::CopyBase { .. }
        | Op::Keep { .. }
        | Op::Make { .. }
        | Op::DiffPaths { .. }
        | Op::Tracked { .. }
        | Op::Message { .. }
        | Op::CommitMessages { .. }
        | Op::FinishHook { .. }
        | Op::Brings { .. }
        | Op::IsAncestor { .. } => None,
    }
}

/// The repository a remote operation reaches, by the forge's address for it.
#[must_use]
pub fn remote(op: &Op) -> Option<&[u8]> {
    match op {
        Op::Documents { operation, .. } => match operation.as_ref() {
            temper_worker_domain_checkout::documents::Operation::Prepare { remote, .. }
            | temper_worker_domain_checkout::documents::Operation::Push { remote, .. }
            | temper_worker_domain_checkout::documents::Operation::Tip { remote, .. } => Some(remote),
            temper_worker_domain_checkout::documents::Operation::Empty
            | temper_worker_domain_checkout::documents::Operation::Scan
            | temper_worker_domain_checkout::documents::Operation::Commit { .. } => None,
        },
        Op::Store { remote, .. }
        | Op::Fetch { remote, .. }
        | Op::Counts { remote, .. }
        | Op::Create { remote, .. }
        | Op::Push { remote, .. }
        | Op::PushLeased { remote, .. } => Some(remote),
        Op::Commit { snapshot, .. } => snapshot.as_ref().map(|snapshot| snapshot.remote.as_ref()),
        Op::Base { .. }
        | Op::ChatFiles { .. }
        | Op::ProjectHead { .. }
        | Op::WriteFiles { .. }
        | Op::Reds { .. }
        | Op::Reset { .. }
        | Op::Pack { .. }
        | Op::Point { .. }
        | Op::Clone { .. }
        | Op::CopyBase { .. }
        | Op::Keep { .. }
        | Op::Make { .. }
        | Op::CheckOut { .. }
        | Op::Contents { .. }
        | Op::Replay { .. }
        | Op::Merge { .. }
        | Op::DiffPaths { .. }
        | Op::Tracked { .. }
        | Op::Message { .. }
        | Op::CommitMessages { .. }
        | Op::FinishHook { .. }
        | Op::Brings { .. }
        | Op::IsAncestor { .. } => None,
    }
}

/// Runs `op` on the fakes, as the protocol layer would run its git
/// invocation, git reaching the forge through `forge`, and says how it ended.
pub fn perform(forge: &mut impl temper_fake_git::counts::Remote, disk: &mut Checkout, op: Op) -> Done {
    perform_with_capacity(forge, disk, op, None)
}

#[expect(clippy::too_many_lines, reason = "the world translates every checkout operation in one table")]
fn perform_unchecked(forge: &mut impl temper_fake_git::counts::Remote, disk: &mut Checkout, op: Op) -> Done {
    match op {
        Op::Base { at, operation } => bases::perform(forge, disk, at.base, *operation),
        Op::ChatFiles { at, operation } => chat::perform(disk, &at, *operation),
        Op::Documents { at, operation } => {
            temper_fake_git::documents::perform(forge, disk, &dir(at.workspace), &at, *operation)
        }
        Op::Replay { .. } => panic!("replay is exercised with real git"),
        Op::FinishHook { at, commit } => {
            assert_cloned(disk, &at);
            let tree = forge.tree(fake(commit));
            let present = tree.contains_key(b".temper/hooks/finish".as_slice());
            let finish = if present { FinishHook::Other } else { FinishHook::None };
            Done::FinishHook { present, finish, hook: None }
        }
        Op::Tracked { .. } => panic!("finish git is scripted at the worker boundary"),
        Op::PushLeased { at, remote, commit, branch, expected, identity, account } => perform_unchecked(
            forge,
            disk,
            Op::Push {
                at,
                remote,
                commit,
                branch,
                expected: Some(expected),
                rewind: false,
                lazy_blobs: false,
                identity,
                account,
            },
        ),
        Op::Keep { workspace, mark } => {
            let path = format!("kept/{}", workspace.raw());
            if let Some(mark) = mark {
                disk.write(path.as_bytes(), format!("{mark:?}").as_bytes());
            } else {
                disk.remove(path.as_bytes());
            }
            Done::Succeeded
        }
        Op::Reset { at, commit: head } => {
            assert_cloned(disk, &at);
            assert!(git::object_present(disk, &path(&at), fake(head)));
            disk.write(&[path(&at).as_slice(), b"/.git/temper-head"].concat(), &fake(head).to_le_bytes());
            disk.remove(&[path(&at).as_slice(), b"/.git/MERGE_HEAD"].concat());
            disk.remove(&[path(&at).as_slice(), b"/.git/temper-conflicts"].concat());
            Done::Committed { commit: head }
        }
        Op::Reds { at, action } => {
            if !matches!(action, temper_worker_domain_checkout::git::Reds::Clear)
                && disk.content(&[path(&at).as_slice(), b"/.git/refs/temper/landing"].concat()).is_none()
            {
                return Done::Succeeded;
            }
            let directory = [path(&at).as_slice(), b"/.git/temper"].concat();
            let file = [directory.as_slice(), b"/reds"].concat();
            let results = [directory.as_slice(), b"/check-results"].concat();
            match action {
                temper_worker_domain_checkout::git::Reds::Prepare { wait_ms, rerun_processes } => {
                    disk.remove(&results);
                    disk.remove(&file);
                    disk.mkdir(&directory);
                    disk.write(
                        &[directory.as_slice(), b"/reds-wait"].concat(),
                        format!("temper-reds-wait 1 {wait_ms}\n").as_bytes(),
                    );
                    disk.write(
                        &[directory.as_slice(), b"/rerun"].concat(),
                        format!("temper-rerun 1 {rerun_processes}\n").as_bytes(),
                    );
                }
                temper_worker_domain_checkout::git::Reds::Clear => {
                    disk.remove(&file);
                    disk.remove(&results);
                }
                temper_worker_domain_checkout::git::Reds::Read { .. } => {
                    disk.remove(&file);
                    let bytes = disk.content(&results).map(|bytes| Box::from(&bytes[..bytes.len().min(262_145)]));
                    disk.remove(&results);
                    return Done::Results { bytes };
                }
                temper_worker_domain_checkout::git::Reds::Write { .. } => return Done::Failed { fault: Fault::Broken },
            }
            Done::Succeeded
        }
        Op::Make { workspace, stores } => {
            // Empty: whatever is there goes first.
            let dir = dir(workspace);
            disk.remove(&dir);
            disk.mkdir(&dir);
            for store in stores {
                disk.remove(
                    &[store_path(store).as_slice(), b"/refs/temper/", workspace.raw().to_string().as_bytes()].concat(),
                );
            }
            Done::Succeeded
        }
        Op::Store { store, aside, remote, .. } => {
            if let Some(aside) = aside {
                disk.remove(&store_path(aside));
                bases::aside(disk, &bases::path(aside, false));
                bases::aside(disk, &bases::path(aside, true));
            }
            if !disk.exists(&store_path(store))
                && let Err(fault) = git::clone_bare(forge, disk, &remote, &store_path(store))
            {
                return failed(&fault);
            }
            Done::Succeeded
        }
        Op::CopyBase { at, remote, store, head, by: Copies::Clone | Copies::Bytes } => {
            bases::copy_workspace(disk, &at, &remote, store, head)
        }
        Op::Clone { at, remote, store } => {
            init_workspace_repository(disk, &at, &remote, store);
            Done::Succeeded
        }
        Op::Fetch { at, store, remote, want, into, identity: _, account: _ } => {
            assert_cloned(disk, &at);
            machine::fetch(forge, disk, &at, store, &remote, &want, into, false)
        }
        Op::Counts { at, store, remote, .. } => {
            assert_cloned(disk, &at);
            machine::counts(forge, disk, &at, store, &remote, false)
        }
        Op::Pack { at, store } => {
            if let Some(store) = store {
                machine::pack(disk, &store_path(store));
            }
            machine::pack(disk, &[path(&at).as_slice(), b"/.git"].concat());
            Done::Succeeded
        }
        Op::Point { at, into, commit } => {
            assert_cloned(disk, &at);
            let reference = machine::reference(into);
            match git::update_ref(disk, &path(&at), reference, fake(commit)) {
                Ok(()) => Done::Succeeded,
                Err(_) => Done::Failed { fault: Fault::Broken },
            }
        }
        Op::Create { at, remote, branch, commit, identity: _, account: _ } => {
            assert_cloned(disk, &at);
            match forge.push_new(&remote, &branch, fake(commit)) {
                Ok(None) => Done::Succeeded,
                Ok(Some(_)) => Done::Exists,
                Err(fault) => failed(&fault),
            }
        }
        Op::CheckOut { at, commit, clean, keep_ignored, copied_index, .. } => {
            assert_cloned(disk, &at);
            assert!(!copied_index || (clean && keep_ignored), "a copied index is refreshed after a clean checkout");
            let repository = path(&at);
            let git = [repository.as_slice(), b"/.git"].concat();
            if clean && keep_ignored {
                let previous = local_head(disk, &at, b"temper-head").map(fake);
                let done = bases::check_out_workspace(forge, disk, &repository, fake(commit), previous, copied_index);
                if done != Done::Succeeded {
                    return done;
                }
            } else {
                git::check_out(forge, disk, &repository, fake(commit))
                    .expect("a checkout is of a commit fetched into the repository");
            }
            machine::add_pack(disk, &git);
            Done::Succeeded
        }
        Op::Commit { at, mut parent, mut merging, mut always, title, body, identity: _, snapshot, .. } => {
            assert_cloned(disk, &at);
            assert!(!title.is_empty(), "a commit has a title");
            if let Some(snapshot) = &snapshot {
                let head = local_head(disk, &at, b"temper-head").expect("a prepared checkout has HEAD");
                merging = local_head(disk, &at, b"MERGE_HEAD").or(if head == parent { merging } else { None });
                if head != parent {
                    always = false;
                }
                parent = head;
                let parents = if let Some(second) = merging {
                    Some((fake(head), fake(second)))
                } else if snapshot.pushed == Some(head) {
                    None
                } else {
                    forge
                        .merge_parent(fake(head))
                        .map(|second| (forge.parent(fake(head)).expect("merge first parent"), second))
                };
                if let Some((first, second)) = parents {
                    let heads = match forge.heads(&snapshot.remote) {
                        Ok(heads) => heads,
                        Err(fault) => return failed(&fault),
                    };
                    if !heads.iter().any(|head| contains(forge, second, *head)) {
                        return Done::ParentUnreachable { head, merging, parent: commit(second) };
                    }
                    if let Some(done) = snapshot_merge(forge, disk, &at, merging.is_some(), first, second) {
                        return done;
                    }
                }
            }
            let message =
                if body.is_empty() { title.to_vec() } else { [title.as_ref(), b"\n\n", body.as_ref()].concat() };
            match merging {
                None if always => Done::Committed {
                    commit: commit(
                        git::commit_always(forge, disk, &path(&at), fake(parent), &message).expect("parent fetched"),
                    ),
                },
                None => match git::commit(forge, disk, &path(&at), fake(parent), &message)
                    .expect("parent is locally fetched")
                {
                    Some(committed) => Done::Committed { commit: commit(committed) },
                    None => {
                        if snapshot.is_some() {
                            Done::Committed { commit: parent }
                        } else {
                            Done::Unchanged
                        }
                    }
                },
                Some(second) => {
                    match git::commit_merging(forge, disk, &path(&at), fake(parent), fake(second), &message) {
                        Ok(committed) => Done::Committed { commit: commit(committed) },
                        Err(git::CommitFailure::Unresolved { files }) => {
                            Done::conflicted(files.into_iter().map(Vec::into_boxed_slice).collect(), false)
                        }
                        Err(git::CommitFailure::NotFetched) => panic!("both merge parents are locally fetched"),
                    }
                }
            }
        }
        Op::WriteFiles { at, tip, request, .. } => written(forge, disk, &at, tip, &request),
        Op::ProjectHead { at, tip, source, base, title, .. } => {
            let at = path(&at);
            let (tip, source, base) = (fake(tip), fake(source), fake(base));
            for commit in [tip, source, base] {
                assert!(git::object_present(disk, &at, commit), "projection input was fetched");
            }
            let mut tree = forge.tree(source);
            tree.retain(|path, _| !goal_path(path));
            for (path, content) in forge.tree(base) {
                if goal_path(&path) {
                    tree.insert(path, content);
                }
            }
            if tip != source && tree == forge.tree(tip) && contains(forge, source, tip) {
                Done::Unchanged
            } else {
                let merging = (tip != source).then_some(source);
                let made = forge.store(tip, merging, true, tree, &title).expect("projection commits its tree");
                let object = [git::directory(disk, &at).as_slice(), format!("/objects/{made}").as_bytes()].concat();
                disk.write(&object, b"");
                Done::Committed { commit: commit(made) }
            }
        }
        Op::DiffPaths { at, before, after, markdown } => {
            assert_cloned(disk, &at);
            let (before, after) = (fake(before), fake(after));
            let old = forge.tree(before);
            let new = forge.tree(after);
            let directory = path(&at);
            let old_links = temper_fake_git::tree::links(disk, &directory, before);
            let new_links = temper_fake_git::tree::links(disk, &directory, after);
            let mut compare = Compare::new(markdown);
            for (change, path) in temper_fake_git::tree::changed(&old, &old_links, &new, &new_links) {
                compare.path(path, change == temper_fake_git::tree::Change::Deleted);
            }
            match compare.result() {
                Compared::First { path } => return Done::paths(Box::new([path.clone()])),
                Compared::Neither => return Done::paths(Box::new([])),
                Compared::CheckPlan => {}
            }
            let mut plan = Scan::empty();
            for (name, bytes) in new.range(b".goal/".to_vec()..) {
                if !name.starts_with(b".goal/") {
                    break;
                }
                let entry = if new_links.contains(name) {
                    Entry::Link
                } else {
                    Entry::Regular { bytes: skein_lib::len_u64(bytes.len()) }
                };
                plan.entry(name, entry);
            }
            plan.done()
        }
        Op::Brings { at, head, base, upstream } => {
            assert_cloned(disk, &at);
            let shared = ancestors(forge, fake(head));
            let upstream = ancestors(forge, fake(upstream));
            let base = ancestors(forge, fake(base));
            Done::Brings { brings: shared.intersection(&upstream).any(|commit| !base.contains(commit)) }
        }
        Op::Message { at, commit } => {
            let head = fake(commit);
            if !git::object_present(disk, &path(&at), head) {
                return Done::Failed { fault: Fault::Broken };
            }
            Done::Message { message: Some(forge.message(head).into_boxed_slice()) }
        }
        Op::CommitMessages { at, pin, commit } => {
            assert_cloned(disk, &at);
            let (pin, head) = (fake(pin), fake(commit));
            let Some(base) = merge_kept::history_base(forge, pin, head) else {
                return Done::Failed { fault: Fault::Broken };
            };
            let commits = merge_kept::message_range(forge, base, head);
            let messages = if commits.len() > skein_lib::usize_of(git_limits::MESSAGE_RANGE_COMMITS) {
                None
            } else {
                let messages: Vec<_> = commits.iter().map(|&commit| forge.message(commit).into_boxed_slice()).collect();
                if messages.iter().map(|message| message.len()).sum::<usize>() > git_limits::MESSAGE_RANGE_BYTES {
                    None
                } else {
                    Some(messages.into_boxed_slice())
                }
            };
            Done::CommitMessages { base: self::commit(base), messages }
        }
        Op::IsAncestor { at, ancestor, commit } => {
            assert_cloned(disk, &at);
            Done::IsAncestor { contains: contains(forge, fake(ancestor), fake(commit)) }
        }

        // The fake's commit objects come with their contents.
        Op::Contents { at, .. } => {
            assert_cloned(disk, &at);
            Done::Succeeded
        }
        Op::Merge { at, theirs, trees, .. } => {
            assert_cloned(disk, &at);
            let repository = path(&at);
            let merged = if let Some(trees) = trees {
                let Some(merged) = merge_supplied(forge, disk, &repository, fake(theirs), trees) else {
                    return Done::Failed { fault: Fault::Broken };
                };
                merged
            } else {
                git::merge(forge, disk, &repository, fake(theirs)).expect("merge parent is locally fetched")
            };
            machine::add_pack(disk, &[path(&at).as_slice(), b"/.git"].concat());
            if merged.conflicts.is_empty() {
                Done::Merged
            } else {
                Done::conflicted(merged.conflicts.into_iter().map(Vec::into_boxed_slice).collect(), false)
            }
        }
        Op::Push { at, remote, commit, branch, expected, .. } => {
            assert_cloned(disk, &at);
            let pushed = match expected {
                Some(expected) => {
                    git::push_expected(forge, disk, &remote, &path(&at), fake(commit), &branch, fake(expected))
                }
                None => git::push(forge, disk, &remote, &path(&at), fake(commit), &branch),
            };
            match pushed {
                Ok(Pushed::Pushed) => Done::Succeeded,
                Ok(Pushed::Rejected) => Done::Rejected,
                Err(git::Fault::Refused) => Done::FailedWithOutput {
                    fault: Fault::Refused,
                    diagnostic: temper_worker_domain_checkout::git::PushDiagnostic::new(b"remote: push refused", 0),
                },
                Err(fault) => failed(&fault),
            }
        }
    }
}

fn init_workspace_repository(disk: &mut Checkout, at: &Place, remote: &[u8], store: Token) {
    assert!(disk.exists(&dir(at.workspace)), "a workspace made before its repository");
    let at = path(at);
    let format = git::object_format(disk, &store_path(store));
    git::init_with_format(disk, &at, false, format);
    let alternate = format!("../../../../../stores/{}/objects\n", store.raw());
    disk.write(&[at.as_slice(), b"/.git/objects/info/alternates"].concat(), alternate.as_bytes());
    disk.write(&[at.as_slice(), b"/.git/temper-remote"].concat(), remote);
}

// Supplied ids in this model name fetched commits' trees. It has no
// separately named tree objects or objects written by a hook's git.
fn merge_supplied(
    forge: &impl Remote,
    disk: &mut Checkout,
    at: &[u8],
    theirs: u64,
    trees: Trees,
) -> Option<git::Merged> {
    let (base, head, their_tree) = (fake_id(trees.base)?, fake_id(trees.head)?, fake_id(trees.theirs)?);
    if [base, head, their_tree, theirs].iter().any(|id| !git::object_present(disk, at, *id)) {
        return None;
    }
    Some(git::merge_trees(disk, at, theirs, &forge.tree(base), &forge.tree(head), &forge.tree(their_tree)))
}

/// `perform`, with the git layer's rules on the checkout's `conflicts`
/// (temper/docs/design/protocol/git-operations.md, 1.6 and 1.7).
pub fn perform_within(
    forge: &mut impl temper_fake_git::counts::Remote,
    disk: &mut Checkout,
    op: Op,
    conflicts: u32,
) -> Done {
    perform_within_capacity(forge, disk, op, conflicts, None)
}

/// The same conflict bound, with the fake disk's optional byte capacity.
pub fn perform_within_capacity(
    forge: &mut impl temper_fake_git::counts::Remote,
    disk: &mut Checkout,
    op: Op,
    conflicts: u32,
    capacity: Option<u64>,
) -> Done {
    let merge = matches!(op, Op::Merge { .. });
    match perform_with_capacity(forge, disk, op, capacity) {
        Done::Conflicted { files, cut, count, merge_hook_conflicted } if merge => {
            let most = usize::try_from(conflicts).expect("conflicts fits usize");
            let cut = cut || files.len() > most;
            Done::Conflicted { files: files.into_iter().take(most).collect(), cut, count, merge_hook_conflicted }
        }
        done => done,
    }
}

fn snapshot_merge(
    forge: &impl Remote,
    disk: &Checkout,
    at: &Place,
    in_progress: bool,
    first: u64,
    second: u64,
) -> Option<Done> {
    let at = path(at);
    if in_progress {
        let conflicts = [git::directory(disk, &at).as_slice(), b"/temper-conflicts"].concat();
        let files: Box<[_]> = disk
            .tree(&conflicts)
            .into_values()
            .filter(|path| {
                disk.content(&[at.as_slice(), b"/", path].concat()).is_some_and(|contents| {
                    contents.split(|byte| *byte == b'\n').any(|line| {
                        let line = line.strip_suffix(b"\r").unwrap_or(line);
                        line.starts_with(b"<<<<<<< ") || line == b"=======" || line.starts_with(b">>>>>>> ")
                    })
                })
            })
            .map(Vec::into_boxed_slice)
            .collect();
        if !files.is_empty() {
            return Some(Done::conflicted(files, false));
        }
    }
    let base = merge_kept::one_base(forge, first, second)?;
    let files = merge_kept::drops(&forge.tree(base), &forge.tree(second), &disk.tree(&at));
    let [file, others @ ..] = files.as_slice() else { return None };
    let second = temper_fake_git::id::id(second);
    let message = [
        b"delivery drops what merging ".as_slice(),
        &second,
        b" brings: ",
        file,
        b" is as their merge base ",
        &temper_fake_git::id::id(base),
        b" has it",
        if others.is_empty() { b"" } else { b", as are others" },
        b"; take ",
        &second,
        b"'s side of each and deliver again",
    ]
    .concat();
    Some(Done::FailedWithOutput {
        fault: Fault::Refused,
        diagnostic: temper_worker_domain_checkout::git::PushDiagnostic::new(&message, 0).named(b"diff-index"),
    })
}

fn written(
    forge: &mut impl Remote,
    disk: &mut Checkout,
    at: &Place,
    tip: Commit,
    request: &temper_worker_domain_checkout::write::Request,
) -> Done {
    let at = path(at);
    let tip = fake(tip);
    assert!(git::object_present(disk, &at, tip), "the write tip was fetched");
    let original = forge.tree(tip);
    let original_links = temper_fake_git::tree::links(disk, &at, tip);
    let mut tree = original.clone();
    let mut links = original_links.clone();
    for file in &request.files {
        for (i, _) in file.path.iter().enumerate().filter(|(_, byte)| **byte == b'/') {
            let parent = &file.path[..i];
            if original.contains_key(parent) {
                let why = [parent, b": not a directory"].concat();
                return Done::FailedWithOutput {
                    fault: Fault::Refused,
                    diagnostic: temper_worker_domain_checkout::git::PushDiagnostic::new(&why, 0),
                };
            }
        }
        let prefix = [file.path.as_ref(), b"/"].concat();
        tree.retain(|name, _| !name.starts_with(&prefix));
        links.retain(|name| name.as_slice() != file.path.as_ref() && !name.starts_with(&prefix));
        tree.insert(file.path.to_vec(), file.text.to_vec());
    }
    if tree == original && links == original_links {
        return Done::Unchanged;
    }
    let made = forge.store(tip, None, true, tree, &request.message).expect("the tip parents the overlay");
    let object = [git::directory(disk, &at).as_slice(), format!("/objects/{made}").as_bytes()].concat();
    disk.write(&object, b"");
    for link in links {
        temper_fake_git::tree::mark_link(disk, &at, made, &link);
    }
    Done::Committed { commit: commit(made) }
}

fn goal_path(path: &[u8]) -> bool {
    path == b".goal" || path.starts_with(b".goal/")
}

fn failed(fault: &git::Fault) -> Done {
    let fault = match fault {
        git::Fault::Missing(What::Repository) => Fault::Missing { missing: Missing::Repository },
        git::Fault::Missing(What::Branch) => Fault::Missing { missing: Missing::Branch },
        git::Fault::Missing(What::Commit) => Fault::Missing { missing: Missing::Commit },
        git::Fault::Refused => Fault::Refused,
        git::Fault::Workflows { .. } => Fault::Workflows,
        git::Fault::Unreachable => Fault::Unreachable,
    };
    Done::Failed { fault }
}

fn assert_cloned(disk: &Checkout, at: &Place) {
    let git = [path(at).as_slice(), b"/.git"].concat();
    assert!(disk.exists(&git), "an operation in a repository runs in a clone: {:?}", String::from_utf8_lossy(&git));
}

/// Local git ancestry, independent of the checkout's delivery decision.
fn contains(forge: &impl Remote, ancestor: u64, commit: u64) -> bool {
    let mut pending = vec![commit];
    let mut seen = std::collections::BTreeSet::new();
    while let Some(head) = pending.pop() {
        if head == ancestor {
            return true;
        }
        if seen.insert(head) {
            pending.extend(forge.parent(head));
            pending.extend(forge.merge_parent(head));
        }
    }
    false
}

fn local_head(disk: &Checkout, at: &Place, name: &[u8]) -> Option<Commit> {
    let bytes = disk.content(&[path(at).as_slice(), b"/.git/", name].concat())?;
    Some(commit(u64::from_le_bytes(bytes.try_into().expect("fake git head"))))
}

/// A shared bare repository on the world's fake disk.
#[must_use]
pub fn store_path(store: Token) -> Vec<u8> {
    temper_fake_checkout::layout::store_path(store)
}

fn ancestors(forge: &mut impl Remote, head: u64) -> std::collections::BTreeSet<u64> {
    let mut seen = std::collections::BTreeSet::new();
    let mut pending = vec![head];
    while let Some(commit) = pending.pop() {
        if seen.insert(commit) {
            pending.extend(forge.parent(commit));
            pending.extend(forge.merge_parent(commit));
        }
    }
    seen
}
