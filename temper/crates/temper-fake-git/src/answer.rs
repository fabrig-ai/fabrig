//! Git's plumbing outputs over a checkout; no invocation starts a program.
//! The copy's warm clean follows temper/docs/design/domain/copies/README.md, section 3.
use crate::{Checked, Transport, id::id};
use skein_fake_checkout::{
    Checkout, Kind,
    git::{self, Fault, Pushed, Tree, Want, What},
    in_git,
};
use temper_worker_domain_checkout::git::Commit;
use temper_worker_protocol_git::history::Step as History;
use temper_worker_protocol_git::invocation::{self, Command, CopyCommand, Project, SnapshotCheck, Source};

mod documents;
mod hooks;
mod overlay;
pub(super) mod replay;

/// Bytes written to the invocation's pipes and its terminal status.
#[derive(Debug, PartialEq, Eq)]
pub struct Answer {
    pub exit: u8,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}
impl Answer {
    fn success(stdout: Vec<u8>) -> Self {
        Self { exit: 0, stdout, stderr: Vec::new() }
    }
    fn local_failure() -> Self {
        Self { exit: 128, stdout: Vec::new(), stderr: b"fatal: invalid object or repository\n".to_vec() }
    }
    #[must_use]
    pub fn usage() -> Self {
        Self {
            exit: 129,
            stdout: Vec::new(),
            stderr: b"usage: git [--version] [--help] [-C <path>] [-c <name>=<value>] <command> [<args>]\n".to_vec(),
        }
    }
}
/// Answer one admitted invocation using only the fake checkout and transport.
#[must_use]
#[expect(clippy::too_many_lines, reason = "the invocation answer table keeps every supported git command together")]
pub fn answer(checked: &Checked, checkout: &mut Checkout, transport: &mut impl Transport) -> Answer {
    transport.authenticate(checked.credential.as_ref());
    let at = checked.at.as_ref();
    if let Some(directory) = &checked.git_dir {
        git::set_directory(checkout, at, directory);
    }
    match &checked.command {
        Command::Base(_) | Command::Contents(_) | Command::TreeMerge(_) | Command::Staged(_) => Answer::local_failure(),
        Command::Documents(step) => documents::answer(checkout, at, transport, step, &checked.message),
        Command::Copy(CopyCommand::Clean) => clean_copy(checkout, at),
        Command::Copy(
            command @ (CopyCommand::HookDirectory { .. }
            | CopyCommand::HookEntries { .. }
            | CopyCommand::HookLink { .. }),
        ) => hooks::read(command, checkout, at, transport),
        Command::Copy(CopyCommand::Replay { from, onto }) => {
            replay::start(checkout, at, transport, count(*from), count(*onto))
        }
        Command::Copy(CopyCommand::Quit) => replay::quit(checkout, at),
        Command::Copy(CopyCommand::Abort { .. }) => replay::abort(checkout, at, transport),
        Command::Copy(CopyCommand::Head) => replay::head(checkout, at),
        Command::Tracked { .. } => unreachable!("tracked scans are not admitted by this fake"),
        Command::UpdateIndex { .. } => unreachable!("private paging is not admitted by fake git"),
        Command::Project(step) => project(checkout, at, transport, step, &checked.message),
        Command::Overlay(step) => overlay::answer(checkout, at, transport, step, &checked.message),
        Command::Reds(command) => reds(command, checkout, at, transport),
        Command::History(step) => history(step, checkout, at, transport, &checked.message),
        Command::SnapshotHead => {
            let Some(head) = checkout.content(&meta(checkout, at, b"temper-head")).map(count_bytes) else {
                return Answer::local_failure();
            };
            let mut stdout = [id(head).as_slice(), b" "].concat();
            if let Some(parent) = transport.parent(head) {
                stdout.extend(id(parent));
            }
            if let Some(second) = transport.merge_parent(head) {
                stdout.push(b' ');
                stdout.extend(id(second));
            }
            stdout.push(b'\n');
            Answer::success(stdout)
        }
        Command::SnapshotMerge { .. } => match checkout.content(&meta(checkout, at, b"MERGE_HEAD")) {
            Some(head) => Answer::success([id(count_bytes(head)).as_slice(), b"\n"].concat()),
            None => Answer { exit: 1, stdout: Vec::new(), stderr: Vec::new() },
        },
        Command::SnapshotFetch { remote, .. } => {
            let heads = match transport.heads(remote) {
                Ok(heads) => heads,
                Err(fault) => return failed(remote, &fault),
            };
            checkout.remove(&meta(checkout, at, b"temper-delivery-heads"));
            for head in heads {
                if let Err(fault) = git::fetch(transport, checkout, remote, at, Want::Commit(head)) {
                    return failed(remote, &fault);
                }
                checkout.write(
                    &meta(checkout, at, format!("temper-delivery-heads/{head}").as_bytes()),
                    &head.to_le_bytes(),
                );
            }
            Answer::success(Vec::new())
        }
        Command::SnapshotReachable { parents, .. } => {
            let head = checkout
                .tree(&meta(checkout, at, b"temper-delivery-heads"))
                .into_values()
                .map(|bytes| count_bytes(&bytes))
                .find(|head| transport.is_ancestor(count(parents.second), *head));
            Answer::success(head.map_or_else(Vec::new, |head| [id(head).as_slice(), b"\n"].concat()))
        }
        Command::SnapshotCheck(check) => check_merge(checked, checkout, at, transport, *check),
        Command::SnapshotReset { commit } => {
            checkout.write(&meta(checkout, at, b"temper-head"), &count(*commit).to_le_bytes());
            checkout.remove(&meta(checkout, at, b"MERGE_HEAD"));
            checkout.remove(&meta(checkout, at, b"temper-conflicts"));
            write_index(checkout, at, transport.tree(count(*commit)));
            Answer::success(Vec::new())
        }
        Command::CountObjects { .. } => Answer::success(
            b"count: 0\nsize: 0\nin-pack: 0\npacks: 0\nsize-pack: 0\nprune-packable: 0\ngarbage: 0\nsize-garbage: 0\n"
                .to_vec(),
        ),
        // The fake has no missing blobs to fetch during the history comparison.
        Command::Repack { .. } | Command::MergeHistory { .. } => Answer::success(Vec::new()),
        Command::Version => Answer::success(b"git version 2.47.3\n".to_vec()),
        Command::Origin { directory } => {
            let directory = explicit_path(&checked.root, directory);
            if let Some(remote) = checkout.content(&path(&directory, b"temper-remote")) {
                Answer::success([remote, b"\n"].concat())
            } else if checkout.exists(&path(&directory, b"HEAD")) {
                Answer { exit: 1, stdout: Vec::new(), stderr: Vec::new() }
            } else {
                Answer {
                    exit: 128,
                    stdout: Vec::new(),
                    stderr: b"fatal: --local can only be used inside a git repository\n".to_vec(),
                }
            }
        }
        Command::Format => {
            if !checkout.exists(&meta(checkout, at, b"HEAD")) && !checkout.exists(&meta(checkout, at, b"temper-head")) {
                return Answer::local_failure();
            }
            Answer::success(match git::object_format(checkout, at) {
                git::ObjectFormat::Sha1 => b"sha1\n".to_vec(),
                git::ObjectFormat::Sha256 => b"sha256\n".to_vec(),
            })
        }
        Command::Clone { directory, format, bare } => {
            let format = match format {
                temper_worker_protocol_git::invocation::Format::Sha1 => git::ObjectFormat::Sha1,
                temper_worker_protocol_git::invocation::Format::Sha256 => git::ObjectFormat::Sha256,
            };
            git::init_with_format(checkout, &path(&checked.root, directory), *bare, format);
            Answer::success(Vec::new())
        }
        Command::Store { directory, remote } => {
            match git::clone_bare(transport, checkout, remote, &path(&checked.root, directory)) {
                Ok(()) => Answer::success(Vec::new()),
                Err(fault) => failed(remote, &fault),
            }
        }
        Command::Remote { remote, .. } => {
            checkout.write(&meta(checkout, at, b"temper-remote"), remote);
            Answer::success(Vec::new())
        }
        Command::UpdateRef { into, commit } => {
            match git::update_ref(checkout, at, updated_ref(*into), count(*commit)) {
                Ok(()) => Answer::success(Vec::new()),
                Err(_) => Answer::local_failure(),
            }
        }
        Command::Fetch { remote, source, into, workspace } => fetch(
            checkout,
            at,
            transport,
            remote,
            source,
            &temper_worker_protocol_git::invocation::store_reference(*workspace, *into),
        ),
        Command::FetchCounts { remote, workspace } => {
            let reference = crate::counts::store_reference(*workspace);
            match transport.fetch_counts(remote) {
                Ok(Some(commit)) => {
                    let previous = checkout.content(&path(at, &reference)).map_or(0, count_bytes);
                    crate::counts::import(checkout, at, &reference, commit, &transport.tree(commit));
                    fetched(transport, &reference, previous, commit)
                }
                Ok(None) => Answer { exit: 128, stdout: Vec::new(), stderr: crate::counts::ABSENT.to_vec() },
                Err(fault) => failed(remote, &fault),
            }
        }
        Command::UpdateCounts { commit } => {
            if git::update_ref(checkout, at, crate::counts::REFERENCE, count(*commit)).is_ok() {
                Answer::success(Vec::new())
            } else {
                Answer::local_failure()
            }
        }
        Command::DeleteCounts => {
            checkout.remove(&meta(checkout, at, crate::counts::REFERENCE));
            Answer::success(Vec::new())
        }
        Command::Create { remote, branch, commit } => create(checked, checkout, transport, remote, branch, commit),
        Command::CheckOut { commit } => {
            let lock = meta(checkout, at, b"index.lock");
            if checkout.exists(&lock) {
                return Answer {
                    exit: 128,
                    stdout: Vec::new(),
                    stderr: format!("fatal: Unable to create '{}': File exists.\n", text(&lock)).into_bytes(),
                };
            }
            match git::check_out(transport, checkout, at, count(*commit)) {
                Ok(()) => {
                    write_index(checkout, at, working(checkout, at));
                    Answer::success(Vec::new())
                }
                Err(_) => Answer::local_failure(),
            }
        }
        Command::Clean => {
            let index = staged(checkout, at);
            let mut tree = working(checkout, at);
            tree.retain(|name, _| index.contains_key(name));
            checkout.replace_tree(at, &tree);
            Answer::success(Vec::new())
        }
        Command::Merge { theirs } => merge(checkout, at, transport, count(*theirs)),
        Command::Unmerged => {
            let mut bytes = Vec::new();
            let mut files: Vec<_> = checkout.tree(&meta(checkout, at, b"temper-conflicts")).into_values().collect();
            files.sort_unstable();
            for file in files {
                bytes.extend(file);
                bytes.push(0);
            }
            Answer::success(bytes)
        }
        Command::Add => {
            let tree = staged_work(checkout, at);
            if let Some(index) = &checked.private_index {
                if !checkout.exists(index) {
                    return Answer::local_failure();
                }
                let id = tree_id(&tree);
                checkout.replace_tree(&projected_tree(checkout, at, id), &tree);
                checkout.write(index, &id.to_le_bytes());
            } else {
                write_index(checkout, at, tree);
                checkout.remove(&meta(checkout, at, b"temper-conflicts"));
            }
            Answer::success(Vec::new())
        }
        Command::DiffPaths { before, after } => {
            if !git::object_present(checkout, at, count(*before)) || !git::object_present(checkout, at, count(*after)) {
                return Answer::local_failure();
            }
            let (before, after) = (count(*before), count(*after));
            let old = transport.tree(before);
            let new = transport.tree(after);
            let old_links = crate::tree::links(checkout, at, before);
            let new_links = crate::tree::links(checkout, at, after);
            let mut bytes = Vec::new();
            for (change, path) in crate::tree::changed(&old, &old_links, &new, &new_links) {
                bytes.extend([change.word(), 0]);
                bytes.extend(path);
                bytes.push(0);
            }
            Answer::success(bytes)
        }
        Command::GoalTree { commit } => goal_tree(checkout, at, transport, count(*commit)),
        Command::DiffIndex { parent } => {
            if !git::object_present(checkout, at, count(*parent)) {
                return Answer::local_failure();
            }
            let mut out = Answer::success(Vec::new());
            out.exit = u8::from(staged(checkout, at) != transport.tree(count(*parent)));
            out
        }
        Command::WriteTree => {
            let tree = if let Some(index) = &checked.private_index {
                let Some(bytes) = checkout.content(index) else { return Answer::local_failure() };
                count_bytes(bytes)
            } else {
                tree_id(&staged(checkout, at))
            };
            Answer::success([id(tree).as_slice(), b"\n"].concat())
        }
        Command::CommitTree { tree, parent, merging } => {
            if let Some(answer) = overlay::commit(checkout, at, transport, *tree, *parent, *merging, &checked.message) {
                return answer;
            }
            let mut snapshot = staged(checkout, at);
            if count(*tree) != tree_id(&snapshot) {
                let object = projected_tree(checkout, at, count(*tree));
                if !checkout.exists(&object) {
                    return Answer::local_failure();
                }
                snapshot = checkout.tree(&object);
            }
            let parent = count(*parent);
            if !git::object_present(checkout, at, parent)
                || merging.is_some_and(|second| !git::object_present(checkout, at, count(second)))
            {
                return Answer::local_failure();
            }
            let commit = transport.commit_tree(parent, merging.map(count), snapshot, &checked.message);
            checkout.write(&object(checkout, at, commit), b"");
            Answer::success([id(commit).as_slice(), b"\n"].concat())
        }
        Command::MergeBases { head, upstream } => {
            if !git::object_present(checkout, at, count(*head)) || !git::object_present(checkout, at, count(*upstream))
            {
                return Answer::local_failure();
            }
            let bases = if checked.private_index.is_some() {
                crate::merge_kept::bases(transport, count(*head), count(*upstream))
            } else {
                let ours = ancestors(transport, count(*head));
                let theirs = ancestors(transport, count(*upstream));
                let shared: Vec<_> = ours.intersection(&theirs).copied().collect();
                shared
                    .iter()
                    .filter(|candidate| {
                        !shared.iter().any(|other| candidate != &other && transport.is_ancestor(**candidate, *other))
                    })
                    .copied()
                    .collect()
            };
            let mut bytes = Vec::new();
            for base in bases {
                bytes.extend(id(base));
                bytes.push(b'\n');
            }
            Answer { exit: u8::from(bytes.is_empty()), stdout: bytes, stderr: Vec::new() }
        }
        Command::BringsList { bases, base } => {
            if !git::object_present(checkout, at, count(*base))
                || bases.iter().any(|id| !git::object_present(checkout, at, count(*id)))
            {
                return Answer::local_failure();
            }
            let excluded = ancestors(transport, count(*base));
            for tip in bases {
                for commit in ancestors(transport, count(*tip)) {
                    if !excluded.contains(&commit) {
                        return Answer::success([id(commit).as_slice(), b"\n"].concat());
                    }
                }
            }
            Answer::success(Vec::new())
        }
        Command::ReadMessage { commit } => {
            let commit = count(*commit);
            if !git::object_present(checkout, at, commit) {
                return Answer::local_failure();
            }
            // The fake's object model holds the message, not git's object headers.
            Answer::success([b"tree fake\n\n".as_slice(), &transport.message(commit)].concat())
        }
        Command::IsAncestor { expected, commit } => {
            let mut out = Answer::success(Vec::new());
            out.exit = u8::from(!transport.is_ancestor(count(*expected), count(*commit)));
            out
        }
        Command::Push { remote, commit, branch, expected } => {
            push(checkout, at, transport, remote, commit, branch, *expected)
        }
    }
}
fn history(step: &History, checkout: &Checkout, at: &[u8], transport: &impl Transport, input: &[u8]) -> Answer {
    match step {
        History::Base { pin, commit } => {
            let (pin, commit) = (count(*pin), count(*commit));
            if [pin, commit].iter().any(|id| !git::object_present(checkout, at, *id)) {
                return Answer::local_failure();
            }
            match crate::merge_kept::history_base(transport, pin, commit) {
                Some(base) => Answer::success([id(base).as_slice(), b"\n"].concat()),
                None => Answer { exit: 1, stdout: Vec::new(), stderr: Vec::new() },
            }
        }
        History::Range { base, commit } => {
            let (base, commit) = (count(*base), count(*commit));
            if [base, commit].iter().any(|id| !git::object_present(checkout, at, *id)) {
                return Answer::local_failure();
            }
            let mut out = Vec::new();
            for commit in crate::merge_kept::message_range(transport, base, commit) {
                out.extend(id(commit));
                out.push(b'\n');
            }
            Answer::success(out)
        }
        History::Batch { .. } => {
            let Some(input) = input.strip_suffix(b"\n") else { return Answer::local_failure() };
            let mut out = Vec::new();
            for object in input.split(|&byte| byte == b'\n') {
                let Some(commit) = invocation::object(object).map(count) else { return Answer::local_failure() };
                if !git::object_present(checkout, at, commit) {
                    return Answer::local_failure();
                }
                let raw = [b"tree fake\n\n".as_slice(), &transport.message(commit)].concat();
                out.extend(object);
                out.extend(format!(" commit {}\n", raw.len()).as_bytes());
                out.extend(raw);
                out.push(b'\n');
            }
            Answer::success(out)
        }
    }
}
fn merge(checkout: &mut Checkout, at: &[u8], transport: &mut impl Transport, theirs: u64) -> Answer {
    // temper-git-transcripts' merge-in-progress records this refusal before even an already-contained head.
    if checkout.exists(&meta(checkout, at, b"MERGE_HEAD")) {
        return Answer {
            exit: 128,
            stdout: Vec::new(),
            stderr: b"fatal: You have not concluded your merge (MERGE_HEAD exists).\nPlease, commit your changes before you merge.\n".to_vec(),
        };
    }
    let Some(head) = checkout.content(&meta(checkout, at, b"temper-head")).map(count_bytes) else {
        return Answer::local_failure();
    };
    if transport.is_ancestor(theirs, head) {
        return Answer::success(b"Already up to date.\n".to_vec());
    }
    match git::merge(transport, checkout, at, theirs) {
        Ok(merged) => {
            let mut out = Answer::success(Vec::new());
            out.exit = u8::from(!merged.conflicts.is_empty());
            for file in &merged.conflicts {
                out.stdout.extend(
                    format!("Auto-merging {}\nCONFLICT (content): Merge conflict in {}\n", text(file), text(file))
                        .as_bytes(),
                );
            }
            if out.exit == 1 {
                out.stdout.extend(b"Automatic merge failed; fix conflicts and then commit the result.\n");
            }
            out
        }
        Err(_) => Answer::local_failure(),
    }
}
fn pushed(remote: &[u8], branch: &[u8], commit: u64, flag: u8, summary: &str, exit: u8) -> Answer {
    pushed_ref(remote, &[b"refs/heads/", branch].concat(), commit, flag, summary.as_bytes(), exit)
}
fn pushed_ref(remote: &[u8], reference: &[u8], commit: u64, flag: u8, summary: &[u8], exit: u8) -> Answer {
    let mut stdout =
        format!("To {}\n{}\t{}:{}\t", text(remote), char::from(flag), text(&id(commit)), text(reference)).into_bytes();
    stdout.extend_from_slice(summary);
    stdout.extend_from_slice(b"\nDone\n");
    Answer {
        exit,
        stdout,
        stderr: if exit == 0 {
            Vec::new()
        } else {
            format!("error: failed to push some refs to '{}'\n", text(remote)).into_bytes()
        },
    }
}
fn push_failed(remote: &[u8], reference: &[u8], commit: u64, fault: &Fault, authenticated: bool) -> Answer {
    match fault {
        Fault::Workflows { path } => {
            let summary = [
                b"[remote rejected] (refusing to allow a GitHub App to create or update workflow `".as_slice(),
                path,
                b"` without `workflows` permission)",
            ]
            .concat();
            pushed_ref(remote, reference, commit, b'!', &summary, 1)
        }
        Fault::Refused if authenticated => {
            pushed_ref(remote, reference, commit, b'!', b"[remote rejected] (pre-receive hook declined)", 1)
        }
        fault => failed(remote, fault),
    }
}
fn failed(remote: &[u8], fault: &Fault) -> Answer {
    let stderr = match fault {
        Fault::Missing(What::Repository) => format!("fatal: repository '{}' not found\n", text(remote)),
        Fault::Missing(What::Branch) => "fatal: couldn't find remote ref missing\n".into(),
        Fault::Missing(What::Commit) => "fatal: remote error: upload-pack: not our ref missing\n".into(),
        Fault::Refused | Fault::Workflows { .. } => {
            format!("fatal: unable to access '{}': The requested URL returned error: 401\n", text(remote))
        }
        Fault::Unreachable => format!("fatal: unable to access '{}': Failed to connect to forge\n", text(remote)),
    };
    Answer { exit: 128, stdout: Vec::new(), stderr: stderr.into_bytes() }
}
pub(crate) fn count(commit: Commit) -> u64 {
    skein_fake_forge_forgejo::routes::commit(&skein_forge::forgejo::id::ObjectId {
        format: skein_forge::forgejo::id::ObjectFormat::Sha1,
        bytes: commit.raw(),
    })
    .expect("the shared fake commit spelling")
}
fn count_bytes(bytes: &[u8]) -> u64 {
    u64::from_le_bytes(bytes.try_into().expect("stored eight-byte count"))
}
pub(crate) fn updated_ref(into: temper_worker_domain_checkout::git::Into) -> &'static [u8] {
    match into {
        temper_worker_domain_checkout::git::Into::Fetched => b"refs/temper/fetched",
        temper_worker_domain_checkout::git::Into::Landing => b"refs/temper/landing",
    }
}
pub(crate) fn path(at: &[u8], name: &[u8]) -> Vec<u8> {
    if at.is_empty() { name.to_vec() } else { [at, b"/", name].concat() }
}
/// Resolve a Git option beneath the program's file root.
pub(crate) fn explicit_path(at: &[u8], name: &[u8]) -> Vec<u8> {
    if let Some(absolute) = name.strip_prefix(b"/") {
        return absolute.to_vec();
    }
    path(if at == b"." { b"" } else { at }, name)
}
pub(crate) fn meta(checkout: &Checkout, at: &[u8], name: &[u8]) -> Vec<u8> {
    path(&git::directory(checkout, at), name)
}
fn object(checkout: &Checkout, at: &[u8], commit: u64) -> Vec<u8> {
    meta(checkout, at, format!("objects/{commit}").as_bytes())
}
fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
fn abbreviated(commit: u64) -> String {
    text(&id(commit)[..16])
}
fn working(checkout: &Checkout, at: &[u8]) -> Tree {
    let mut tree = checkout.tree(at);
    tree.retain(|name, _| !in_git(name));
    tree
}
fn staged(checkout: &Checkout, at: &[u8]) -> Tree {
    checkout.tree(&meta(checkout, at, b"temper-index"))
}
fn clean_copy(checkout: &mut Checkout, at: &[u8]) -> Answer {
    let index = staged(checkout, at);
    let patterns = checkout.content(&path(at, b".gitignore")).unwrap_or_default().to_vec();
    let metadata = git::directory(checkout, at);
    let root = checkout.root(at);
    let mut pending = vec![Vec::new()];
    let mut dirs = Vec::new();
    while let Some(directory) = pending.pop() {
        for (entry, kind) in checkout.scan(root, &directory, usize::MAX).expect("model directory").0 {
            let name = path(&directory, &entry);
            let full = path(at, &name);
            let is_dir = kind == Kind::Directory;
            if name == b".git" || full == metadata || ignored(&patterns, &name, is_dir) {
                continue;
            }
            if is_dir {
                pending.push(name);
            } else if !index.contains_key(&name) {
                checkout.remove(&full);
            }
        }
        if !directory.is_empty() {
            dirs.push(directory);
        }
    }
    // Remove an untracked directory only after cleaning its descendants.
    for directory in dirs.into_iter().rev() {
        if checkout.scan(root, &directory, 1).expect("model directory").0.is_empty() {
            checkout.remove(&path(at, &directory));
        }
    }
    Answer::success(Vec::new())
}

// protocol/git-operations.md, 1.7: excluded logs retain the index's contents, even when deleted.
fn staged_work(checkout: &Checkout, at: &[u8]) -> Tree {
    let mut tree = working(checkout, at);
    let prior = staged(checkout, at);
    let patterns = tree.get(b".gitignore".as_slice()).cloned().unwrap_or_default();
    tree.retain(|name, _| !hidden_log(name) && (prior.contains_key(name) || !ignored(&patterns, name, false)));
    for (name, content) in prior {
        if hidden_log(&name) {
            tree.insert(name, content);
        }
    }
    tree
}
fn hidden_log(path: &[u8]) -> bool {
    path.rsplit(|b| *b == b'/')
        .next()
        .is_some_and(|name| name.len() > b".log".len() && name.starts_with(b".") && name.ends_with(b".log"))
}
fn write_index(checkout: &mut Checkout, at: &[u8], tree: Tree) {
    // The hosted component streams this file into its private validation index.
    // The fake keeps the entries in temper-index and the file carries their tree id.
    checkout.write(&meta(checkout, at, b"index"), &tree_id(&tree).to_le_bytes());
    let index = meta(checkout, at, b"temper-index");
    checkout.remove(&index);
    checkout.mkdir(&index);
    for (name, content) in tree {
        checkout.write(&path(&index, &name), &content);
    }
}
fn ignored(patterns: &[u8], name: &[u8], is_dir: bool) -> bool {
    patterns.split(|b| *b == b'\n').filter(|line| !line.is_empty() && !line.starts_with(b"#")).any(|line| {
        let Some(pattern) = line.strip_suffix(b"/") else { return glob(line, name) };
        // A slash at the end restricts the match to a directory. With no
        // other slash, the pattern can match a directory at any depth.
        name.iter()
            .enumerate()
            .filter_map(|(end, byte)| (*byte == b'/').then_some(&name[..end]))
            .chain(is_dir.then_some(name))
            .any(|directory| {
                if pattern.contains(&b'/') {
                    glob(pattern.strip_prefix(b"/").unwrap_or(pattern), directory)
                } else {
                    glob(pattern, directory.rsplit(|b| *b == b'/').next().expect("directory name"))
                }
            })
    })
}
fn glob(pattern: &[u8], name: &[u8]) -> bool {
    match pattern.split_first() {
        None => name.is_empty(),
        Some((b'*', rest)) => (0..=name.len()).any(|skip| glob(rest, &name[skip..])),
        Some((b'?', rest)) => !name.is_empty() && glob(rest, &name[1..]),
        Some((first, rest)) => name.first() == Some(first) && glob(rest, &name[1..]),
    }
}
// This fake represents ordinary files and directories. Each listing record's id
// names the commit supplying that root entry; the name selects its subtree.
fn project(checkout: &mut Checkout, at: &[u8], transport: &mut impl Transport, step: &Project, input: &[u8]) -> Answer {
    match step {
        Project::Base { commit } | Project::Source { commit, .. } => {
            let commit = count(*commit);
            if !git::object_present(checkout, at, commit) {
                return Answer::local_failure();
            }
            let mut roots = std::collections::BTreeMap::new();
            for name in transport.tree(commit).keys() {
                let root = root_name(name);
                if matches!(step, Project::Base { .. }) && root != b".goal" {
                    continue;
                }
                roots.insert(root.to_vec(), root.len() < name.len());
            }
            let mut listing = Vec::new();
            for (name, directory) in roots {
                listing.extend(if directory { b"040000 tree " } else { b"100644 blob " });
                listing.extend(id(commit));
                listing.push(b'\t');
                listing.extend(name);
                listing.push(0);
            }
            Answer::success(listing)
        }
        Project::Make { .. } => match project_entries(checkout, at, transport, input) {
            Some(tree) => {
                let id_number = tree_id(&tree);
                let object = projected_tree(checkout, at, id_number);
                checkout.mkdir(&object);
                for (name, bytes) in tree {
                    checkout.write(&path(&object, &name), &bytes);
                }
                Answer::success([id(id_number).as_slice(), b"\n"].concat())
            }
            None => Answer::local_failure(),
        },
        Project::Tip { commit, .. } => {
            let commit = count(*commit);
            if !git::object_present(checkout, at, commit) {
                return Answer::local_failure();
            }
            Answer::success([id(tree_id(&transport.tree(commit))).as_slice(), b"\n"].concat())
        }
        Project::Contains { tip, source, .. } => Answer {
            exit: u8::from(!transport.is_ancestor(count(*source), count(*tip))),
            stdout: Vec::new(),
            stderr: Vec::new(),
        },
    }
}

fn project_entries(checkout: &Checkout, at: &[u8], transport: &mut impl Transport, mut listing: &[u8]) -> Option<Tree> {
    let mut tree = Tree::new();
    let mut commits = std::collections::BTreeMap::new();
    while !listing.is_empty() {
        let (record, rest) = listing.split_at(listing.iter().position(|&byte| byte == 0)?);
        listing = rest.get(1..)?;
        let (header, name) = record.split_at(record.iter().position(|&byte| byte == b'\t')?);
        let name = name.get(1..)?;
        let digits = header.rsplit(|&byte| byte == b' ').next()?;
        let id = count(invocation::object(digits)?);
        if !git::object_present(checkout, at, id) {
            return None;
        }
        let source = commits.entry(id).or_insert_with(|| transport.tree(id));
        for (path, content) in source {
            if root_name(path) == name {
                tree.insert(path.clone(), content.clone());
            }
        }
    }
    Some(tree)
}

fn root_name(path: &[u8]) -> &[u8] {
    path.split(|&byte| byte == b'/').next().expect("the root component")
}

fn check_merge(
    checked: &Checked,
    checkout: &mut Checkout,
    at: &[u8],
    transport: &impl Transport,
    check: SnapshotCheck,
) -> Answer {
    match check {
        SnapshotCheck::Read { parents, tree, base } => {
            let Some(index) = &checked.private_index else { return Answer::local_failure() };
            let object = projected_tree(checkout, at, count(tree));
            if !checkout.exists(index)
                || !checkout.exists(&object)
                || !git::object_present(checkout, at, count(base))
                || !git::object_present(checkout, at, count(parents.second))
            {
                return Answer::local_failure();
            }
            let proposed = checkout.tree(&object);
            let base = transport.tree(count(base));
            let theirs = transport.tree(count(parents.second));
            let mut listing = Vec::new();
            for path in crate::merge_kept::drops(&base, &theirs, &proposed) {
                listing.extend(path);
                listing.push(0);
            }
            checkout.write(index, &listing);
            Answer::success(Vec::new())
        }
        SnapshotCheck::Drops { .. } => {
            let Some(bytes) = checked.private_index.as_ref().and_then(|index| checkout.content(index)) else {
                return Answer::local_failure();
            };
            Answer::success(bytes.to_vec())
        }
        SnapshotCheck::Changed { head, tree } => {
            let object = projected_tree(checkout, at, count(tree));
            if !checkout.exists(&object) || !git::object_present(checkout, at, count(head)) {
                return Answer::local_failure();
            }
            let mut answer = Answer::success(Vec::new());
            answer.exit = u8::from(checkout.tree(&object) != transport.tree(count(head)));
            answer
        }
        SnapshotCheck::Stage { .. } | SnapshotCheck::Tree { .. } | SnapshotCheck::Bases { .. } => {
            unreachable!("shared argv parses as Add, WriteTree or MergeBases")
        }
    }
}

fn projected_tree(checkout: &Checkout, at: &[u8], tree: u64) -> Vec<u8> {
    meta(checkout, at, format!("objects/projected/{tree}").as_bytes())
}

fn goal_tree(checkout: &Checkout, at: &[u8], transport: &impl Transport, commit: u64) -> Answer {
    if !git::object_present(checkout, at, commit) {
        return Answer::local_failure();
    }
    let tree = transport.tree(commit);
    let links = crate::tree::links(checkout, at, commit);
    let mut bytes = Vec::new();
    let mut previous: &[u8] = b"";
    for (path, contents) in tree.range(b".goal/".to_vec()..) {
        if !path.starts_with(b".goal/") {
            break;
        }
        for (end, _) in path.iter().enumerate().filter(|(_, byte)| **byte == b'/') {
            let prefix = &path[..=end];
            if !previous.starts_with(prefix) {
                bytes.extend(b"040000 tree ");
                bytes.extend(id(commit));
                bytes.extend(b"       -\t");
                bytes.extend(&path[..end]);
                bytes.push(0);
            }
        }
        bytes.extend(if links.contains(path) { b"120000 blob " } else { b"100644 blob " });
        bytes.extend(id(commit));
        bytes.extend(format!(" {:>7}\t", contents.len()).as_bytes());
        bytes.extend(path);
        bytes.push(0);
        previous = path;
    }
    Answer::success(bytes)
}

fn tree_id(tree: &Tree) -> u64 {
    tree.iter()
        .flat_map(|(path, content)| path.iter().chain(content))
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3))
}

fn fetch(
    checkout: &mut Checkout,
    at: &[u8],
    transport: &mut impl Transport,
    remote: &[u8],
    source: &Source,
    reference: &[u8],
) -> Answer {
    let target = path(at, reference);
    let previous = checkout.content(&target).map_or(0, count_bytes);
    let want = match source {
        Source::Branch(branch) => Want::Branch(branch),
        Source::Commit(commit) => Want::Commit(count(*commit)),
        Source::Default => Want::Default,
    };
    match git::fetch(transport, checkout, remote, at, want) {
        Ok(commit) => {
            checkout.write(&target, &commit.to_le_bytes());
            fetched(transport, reference, previous, commit)
        }
        Err(fault) => failed(remote, &fault),
    }
}

fn fetched(transport: &mut impl Transport, reference: &[u8], previous: u64, commit: u64) -> Answer {
    let flag = if previous == 0 {
        b'*'
    } else if previous == commit {
        b'='
    } else if transport.is_ancestor(previous, commit) {
        b' '
    } else {
        b'+'
    };
    // An absent previous head is git's zero marker, not the fake's count-zero id.
    let previous_id = if previous == 0 { [b'0'; 40] } else { id(previous) };
    Answer::success(
        format!("{} {} {} {}\n", char::from(flag), text(&previous_id), text(&id(commit)), text(reference)).into_bytes(),
    )
}

fn create(
    checked: &Checked,
    checkout: &Checkout,
    transport: &mut impl Transport,
    remote: &[u8],
    branch: &[u8],
    commit: &Commit,
) -> Answer {
    let commit = count(*commit);
    if !git::object_present(checkout, &checked.at, commit) {
        return Answer::local_failure();
    }
    match transport.push_new(remote, branch, commit) {
        Ok(None) => pushed(remote, branch, commit, b'*', "[new branch]", 0),
        Ok(Some(old)) if old == commit => pushed(remote, branch, commit, b'=', "[up to date]", 0),
        Ok(Some(_)) => pushed(remote, branch, commit, b'!', "[rejected] (stale info)", 1),
        Err(fault) => push_failed(
            remote,
            &[b"refs/heads/", branch].concat(),
            commit,
            &fault,
            checked.credential.is_some() && transport.authenticated(),
        ),
    }
}

fn push(
    checkout: &Checkout,
    at: &[u8],
    transport: &mut impl Transport,
    remote: &[u8],
    commit: &Commit,
    branch: &[u8],
    expected: Option<Commit>,
) -> Answer {
    let commit = count(*commit);
    if !git::object_present(checkout, at, commit) {
        return Answer::local_failure();
    }
    let expected = expected.map(count);
    let old = expected.or_else(|| transport.branch(remote, branch));
    let result = match expected {
        Some(expected) => transport.push_with_lease(remote, branch, commit, expected),
        None => transport.push(remote, branch, commit, None),
    };
    match result {
        Ok(Pushed::Pushed) if old == Some(commit) => pushed(remote, branch, commit, b'=', "[up to date]", 0),
        Ok(Pushed::Pushed) if old.is_none() => pushed(remote, branch, commit, b'*', "[new branch]", 0),
        Ok(Pushed::Pushed) => {
            let old = old.expect("existing branch");
            if expected.is_some() && !transport.is_ancestor(old, commit) {
                let summary = format!("{:.7}...{:.7} (forced update)", text(&id(old)), text(&id(commit)));
                pushed(remote, branch, commit, b'+', &summary, 0)
            } else {
                let summary = format!("{}..{}", abbreviated(old), abbreviated(commit));
                pushed(remote, branch, commit, b' ', &summary, 0)
            }
        }
        Ok(Pushed::Rejected) => pushed(
            remote,
            branch,
            commit,
            b'!',
            if expected.is_some() { "[rejected] (stale info)" } else { "[rejected] (non-fast-forward)" },
            1,
        ),
        Err(fault) => {
            push_failed(remote, &[b"refs/heads/", branch].concat(), commit, &fault, transport.authenticated())
        }
    }
}

fn ancestors(transport: &mut impl Transport, tip: u64) -> std::collections::BTreeSet<u64> {
    let mut seen = std::collections::BTreeSet::new();
    let mut pending = vec![tip];
    while let Some(commit) = pending.pop() {
        if !seen.insert(commit) {
            continue;
        }
        pending.extend(transport.parent(commit));
        pending.extend(transport.merge_parent(commit));
    }
    seen
}

fn reds(
    command: &temper_worker_protocol_git::reds::CheckCommand,
    checkout: &Checkout,
    at: &[u8],
    transport: &mut impl Transport,
) -> Answer {
    use temper_worker_protocol_git::reds::CheckCommand;
    let read = |name: &[u8]| checkout.content(&meta(checkout, at, name)).map(count_bytes);
    match command {
        CheckCommand::Pin => match read(b"refs/temper/landing") {
            Some(head) => Answer::success([id(head).as_slice(), b"\n"].concat()),
            None => Answer { exit: 1, stdout: Vec::new(), stderr: Vec::new() },
        },
        CheckCommand::Merge => match read(b"MERGE_HEAD") {
            Some(head) => Answer::success([id(head).as_slice(), b"\n"].concat()),
            None => Answer { exit: 1, stdout: Vec::new(), stderr: Vec::new() },
        },
        CheckCommand::Ancestor { expected, base, .. } => {
            let mut raw = [0; 32];
            for (to, from) in raw.iter_mut().zip(expected.iter()) {
                *to = *from;
            }
            let expected = Commit::new(raw);
            let found = git::object_present(checkout, at, count(expected));
            Answer {
                exit: if found { u8::from(!transport.is_ancestor(count(expected), count(*base))) } else { 128 },
                stdout: Vec::new(),
                stderr: Vec::new(),
            }
        }
        CheckCommand::Base { merging } => {
            let (Some(landing), Some(head)) = (read(b"refs/temper/landing"), read(b"temper-head")) else {
                return Answer::local_failure();
            };
            let mut ours = ancestors(transport, head);
            if *merging && let Some(second) = read(b"MERGE_HEAD") {
                ours.extend(ancestors(transport, second));
            }
            let landing = ancestors(transport, landing);
            let shared: Vec<_> = ours.intersection(&landing).copied().collect();
            let mut bytes = Vec::new();
            for base in &shared {
                if !shared.iter().any(|other| base != other && transport.is_ancestor(*base, *other)) {
                    bytes.extend(id(*base));
                    bytes.push(b'\n');
                }
            }
            Answer { exit: u8::from(bytes.is_empty()), stdout: bytes, stderr: Vec::new() }
        }
    }
}
