//! Admission of only protocol/git.md's builder vectors and whole environments.
use crate::answer::explicit_path;
use skein_io::kernel::Spawn;
use skein_lib::{Secret, base64};
use std::collections::BTreeMap;
use temper_worker_domain_checkout::git;
use temper_worker_protocol_git::{
    documents::Step as Documents,
    history::{self, Step as History},
    invocation::{self, Command, CopyCommand, Source},
    overlay::{Dir, Plan, Step as Overlay},
    reds::CheckCommand,
};
/// The name and email the commit's environment carries.
pub type Author = (Box<[u8]>, Box<[u8]>);
/// A login and token, kept solely on the fake's transport side.
pub type Credential = (Box<[u8]>, Secret);

/// An admitted invocation; credential debug output contains its length only.
#[derive(Debug)]
pub struct Checked {
    pub command: Command,
    /// The named work tree or bare directory, relative to the held file root.
    pub at: Box<[u8]>,
    /// Explicit metadata path relative to the held file root; no work tree discovery.
    pub git_dir: Option<Box<[u8]>>,
    /// The spawn's directory, beneath which init and clone resolve their operands.
    pub root: Box<[u8]>,
    pub home: Box<[u8]>,
    pub private_index: Option<Box<[u8]>>,
    pub committer: Author,
    pub author: Option<Author>,
    pub credential: Option<Credential>,
    /// The admitted Authorization header, forwarded verbatim on repository calls.
    pub authorization: Option<Secret>,
    /// Stdin of commit-tree or mktree, filled by the hosted program after admission.
    pub message: Vec<u8>,
}
/// Usage is a normal git exit; a broken protocol rule fails the world.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Usage,
    Broken(&'static str),
}

/// Validate settings, exact argv, environment and remote safety.
/// # Errors
/// Returns Usage for unsupported argv, or Broken naming a contract violation.
#[expect(clippy::too_many_lines, reason = "spawn validation checks the complete invocation and environment together")]
pub fn check(spawn: &Spawn) -> Result<Checked, Refusal> {
    let args: Vec<_> = spawn.args.iter().map(AsRef::as_ref).collect();
    for (pair, setting) in args.chunks(2).take(invocation::SETTINGS.len()).zip(invocation::SETTINGS) {
        if pair != [b"-c".as_slice(), setting] {
            return Err(Refusal::Broken("git settings"));
        }
    }
    let rest = args.get(invocation::SETTINGS.len() * 2..).ok_or(Refusal::Broken("git settings"))?;
    let (command, git_dir, work_tree) = parse_directories(rest).ok_or(Refusal::Usage)?;
    if invocation::arguments_at(&command, git_dir.as_deref(), work_tree.as_deref()) != spawn.args {
        return Err(Refusal::Usage);
    }
    // Git's relative options start at its working directory, not the file root.
    let git_dir = git_dir.map(|directory| explicit_path(&spawn.dir, &directory).into_boxed_slice());
    if let Some(remote) = remote(&command)
        .or_else(|| if let Command::Remote { remote, .. } = &command { Some(remote.as_ref()) } else { None })
    {
        check_remote(remote)?;
    }
    let mut env = BTreeMap::new();
    for entry in &spawn.env {
        let split = entry.iter().position(|b| *b == b'=').ok_or(Refusal::Broken("environment entry"))?;
        let (name, value) = entry.split_at(split);
        if env.insert(name, &value[1..]).is_some() {
            return Err(Refusal::Broken("duplicate environment name"));
        }
    }
    for (name, value) in [
        (b"LC_ALL".as_slice(), b"C".as_slice()),
        (b"TZ", b"UTC"),
        (b"GIT_CONFIG_NOSYSTEM", b"1"),
        (b"GIT_CONFIG_GLOBAL", b"/dev/null"),
        (b"GIT_TERMINAL_PROMPT", b"0"),
        (b"GIT_ASKPASS", b""),
    ] {
        if env.remove(name) != Some(value) {
            return Err(Refusal::Broken("fixed environment value"));
        }
    }
    let home = take(&mut env, b"HOME")?;
    if !home.starts_with(b"/") {
        return Err(Refusal::Broken("absolute HOME"));
    }
    let private_index = env.remove(b"GIT_INDEX_FILE".as_slice());
    let private_index = if let Some(index) = private_index {
        if !matches!(
            command,
            Command::Add
                | Command::WriteTree
                | Command::MergeBases { .. }
                | Command::SnapshotCheck(
                    invocation::SnapshotCheck::Read { .. } | invocation::SnapshotCheck::Drops { .. }
                )
        ) {
            return Err(Refusal::Broken("unexpected private index"));
        }
        let root = home.strip_suffix(b"/home").ok_or(Refusal::Broken("worker home"))?;
        let directory = git_dir.as_deref().ok_or(Refusal::Broken("private index's git directory"))?;
        Some(scan_index(index, directory, root, &spawn.dir)?)
    } else {
        if matches!(
            command,
            Command::SnapshotCheck(invocation::SnapshotCheck::Read { .. } | invocation::SnapshotCheck::Drops { .. })
        ) {
            return Err(Refusal::Broken("merge listing requires a private index"));
        }
        None
    };
    let committer = (take(&mut env, b"GIT_COMMITTER_NAME")?, take(&mut env, b"GIT_COMMITTER_EMAIL")?);
    let author = if env.contains_key(b"GIT_AUTHOR_NAME".as_slice()) || env.contains_key(b"GIT_AUTHOR_EMAIL".as_slice())
    {
        match command {
            Command::SnapshotHead
            | Command::SnapshotMerge { .. }
            | Command::SnapshotReachable { .. }
            | Command::SnapshotCheck(_)
            | Command::SnapshotReset { .. }
            | Command::Staged(_)
            | Command::Unmerged
            | Command::Add
            | Command::DiffIndex { .. }
            | Command::WriteTree
            | Command::CommitTree { .. }
            | Command::Documents(Documents::Commit { .. }) => {}
            Command::MergeBases { .. } if private_index.is_some() => {}
            Command::Base(_)
            | Command::UpdateIndex { .. }
            | Command::Reds(_)
            | Command::Origin { .. }
            | Command::Version
            | Command::Clone { .. }
            | Command::Remote { .. }
            | Command::Store { .. }
            | Command::CountObjects { .. }
            | Command::Repack { .. }
            | Command::Format
            | Command::UpdateRef { .. }
            | Command::UpdateCounts { .. }
            | Command::DeleteCounts
            | Command::SnapshotFetch { .. }
            | Command::Fetch { .. }
            | Command::FetchCounts { .. }
            | Command::Create { .. }
            | Command::CheckOut { .. }
            | Command::Clean
            | Command::Copy(..)
            | Command::Merge { .. }
            | Command::MergeHistory { .. }
            | Command::Documents(
                Documents::Fetch { .. }
                | Documents::Ancestor { .. }
                | Documents::List { .. }
                | Documents::Blobs { .. }
                | Documents::Hash { .. }
                | Documents::Tree { .. }
                | Documents::Push { .. },
            )
            | Command::Contents(_)
            | Command::TreeMerge(_)
            | Command::DiffPaths { .. }
            | Command::GoalTree { .. }
            | Command::Tracked { .. }
            | Command::MergeBases { .. }
            | Command::ReadMessage { .. }
            | Command::History(_)
            | Command::BringsList { .. }
            | Command::IsAncestor { .. }
            | Command::Project(_)
            | Command::Overlay(_)
            | Command::Push { .. } => return Err(Refusal::Broken("author outside commit")),
        }
        let author = (take(&mut env, b"GIT_AUTHOR_NAME")?, take(&mut env, b"GIT_AUTHOR_EMAIL")?);
        if author != committer {
            return Err(Refusal::Broken("author and committer differ"));
        }
        Some(author)
    } else {
        None
    };
    if matches!(
        command,
        Command::Add
            | Command::DiffIndex { .. }
            | Command::WriteTree
            | Command::CommitTree { .. }
            | Command::Documents(Documents::Commit { .. })
    ) && author.is_none()
    {
        return Err(Refusal::Broken("commit author"));
    }
    let credential = if remote(&command).is_some()
        || matches!(
            command,
            Command::CheckOut { .. }
                | Command::Merge { .. }
                | Command::MergeHistory { .. }
                | Command::Copy(CopyCommand::Replay { .. } | CopyCommand::Abort { .. })
        )
        || (matches!(
            command,
            Command::IsAncestor { .. } | Command::Unmerged | Command::Copy(CopyCommand::Quit | CopyCommand::Head)
        ) && env.contains_key(b"GIT_CONFIG_COUNT".as_slice()))
    {
        Some(read_credential(&mut env, spawn)?)
    } else {
        None
    };
    if !env.is_empty() {
        return Err(Refusal::Broken("unexpected environment name"));
    }
    if author.is_none()
        && credential.is_none()
        && !matches!(command, Command::UpdateRef { .. } | Command::UpdateCounts { .. } | Command::DeleteCounts)
        && (committer.0.as_ref() != b"temper" || committer.1.as_ref() != b"temper@temper.invalid")
    {
        return Err(Refusal::Broken("placeholder committer"));
    }
    let authorization = spawn
        .env
        .iter()
        .find_map(|e| e.strip_prefix(b"GIT_CONFIG_VALUE_0=Authorization: ").map(|value| Secret::new(value.into())));
    let at = work_tree
        .map(|directory| explicit_path(&spawn.dir, &directory).into_boxed_slice())
        .or_else(|| git_dir.clone())
        .unwrap_or_else(|| spawn.dir.clone());
    Ok(Checked {
        command,
        at,
        git_dir,
        root: spawn.dir.clone(),
        home,
        private_index,
        committer,
        author,
        credential,
        authorization,
        message: Vec::new(),
    })
}
fn scan_index(index: &[u8], directory: &[u8], worker_root: &[u8], cwd: &[u8]) -> Result<Box<[u8]>, Refusal> {
    const WRONG: Refusal = Refusal::Broken("the private index must belong to the worker git directory");
    let mut prefix = worker_root;
    if let Some(native_root) = worker_root.strip_prefix(b"/")
        && cwd == native_root
    {
        // The native fake's file root is /, so the resolved git directory already includes the worker root.
        let within_worker =
            directory.strip_prefix(native_root).and_then(|path| path.strip_prefix(b"/")).ok_or(WRONG)?;
        if within_worker.split(|byte| *byte == b'/').any(|part| matches!(part, b"" | b"." | b"..")) {
            return Err(WRONG);
        }
        prefix = b"";
    }
    let resolved = [directory, b"/temper-scan"].concat().into_boxed_slice();
    if index.strip_prefix(prefix).and_then(|path| path.strip_prefix(b"/")) != Some(resolved.as_ref()) {
        return Err(WRONG);
    }
    Ok(resolved)
}
fn read_credential(env: &mut BTreeMap<&[u8], &[u8]>, spawn: &Spawn) -> Result<Credential, Refusal> {
    if env.remove(b"GIT_CONFIG_COUNT".as_slice()) != Some(b"1".as_slice())
        || env.remove(b"GIT_CONFIG_KEY_0".as_slice()) != Some(b"http.extraHeader".as_slice())
    {
        return Err(Refusal::Broken("credential configuration"));
    }
    let header = env.remove(b"GIT_CONFIG_VALUE_0".as_slice()).ok_or(Refusal::Broken("credential header"))?;
    let encoded = header.strip_prefix(b"Authorization: Basic ").ok_or(Refusal::Broken("credential scheme"))?;
    let raw = base64::decode(base64::Alphabet::Standard, encoded, u32::MAX)
        .map_err(|_| Refusal::Broken("credential base64"))?;
    let split = raw.iter().position(|b| *b == b':').ok_or(Refusal::Broken("credential login"))?;
    let token = &raw[split + 1..];
    if split == 0 || token.is_empty() {
        return Err(Refusal::Broken("empty credential"));
    }
    if spawn.args.iter().any(|arg| arg.windows(token.len()).any(|part| part == token))
        || spawn
            .env
            .iter()
            .filter(|e| !e.starts_with(b"GIT_CONFIG_VALUE_0="))
            .any(|e| e.windows(token.len()).any(|part| part == token))
    {
        return Err(Refusal::Broken("credential outside header"));
    }
    Ok((raw[..split].into(), Secret::new(token.into())))
}
fn take(env: &mut BTreeMap<&[u8], &[u8]>, name: &[u8]) -> Result<Box<[u8]>, Refusal> {
    env.remove(name).map(Into::into).ok_or(Refusal::Broken("missing environment name"))
}
fn check_remote(url: &[u8]) -> Result<(), Refusal> {
    let authority = if let Some(rest) = url.strip_prefix(b"https://") {
        rest
    } else if let Some(rest) = url.strip_prefix(b"http://") {
        let host = rest.split(|b| *b == b'/').next().expect("split always gives one item");
        let host = host.split(|b| *b == b':').next().expect("split always gives one item");
        if !matches!(host, b"localhost" | b"127.0.0.1") && !rest.starts_with(b"[::1]:") && !rest.starts_with(b"[::1]/")
        {
            return Err(Refusal::Broken("plaintext remote off loopback"));
        }
        rest
    } else {
        return Err(Refusal::Broken("remote scheme"));
    };
    let host = authority.split(|b| *b == b'/').next().expect("split always gives one item");
    if host.is_empty() || host.contains(&b'@') || url.iter().any(|b| *b <= 32 || *b == 127) {
        return Err(Refusal::Broken("remote authority"));
    }
    Ok(())
}
pub(crate) fn remote(command: &Command) -> Option<&[u8]> {
    match command {
        Command::Store { remote, .. }
        | Command::SnapshotFetch { remote, .. }
        | Command::Fetch { remote, .. }
        | Command::FetchCounts { remote, .. }
        | Command::Create { remote, .. }
        | Command::Push { remote, .. }
        | Command::Documents(Documents::Fetch { remote, .. } | Documents::Push { remote, .. }) => Some(remote),
        Command::Base(_)
        | Command::Copy(..)
        | Command::Reds(_)
        | Command::SnapshotHead
        | Command::SnapshotMerge { .. }
        | Command::SnapshotReachable { .. }
        | Command::SnapshotCheck(_)
        | Command::SnapshotReset { .. }
        | Command::Version
        | Command::Clone { .. }
        | Command::Remote { .. }
        | Command::CountObjects { .. }
        | Command::Repack { .. }
        | Command::Format
        | Command::UpdateRef { .. }
        | Command::UpdateCounts { .. }
        | Command::DeleteCounts
        | Command::CheckOut { .. }
        | Command::Clean
        | Command::Merge { .. }
        | Command::MergeHistory { .. }
        | Command::Documents(
            Documents::Ancestor { .. }
            | Documents::List { .. }
            | Documents::Blobs { .. }
            | Documents::Hash { .. }
            | Documents::Tree { .. }
            | Documents::Commit { .. },
        )
        | Command::Contents(_)
        | Command::TreeMerge(_)
        | Command::Staged(_)
        | Command::Unmerged
        | Command::UpdateIndex { .. }
        | Command::Add
        | Command::DiffIndex { .. }
        | Command::WriteTree
        | Command::CommitTree { .. }
        | Command::Origin { .. }
        | Command::DiffPaths { .. }
        | Command::GoalTree { .. }
        | Command::Tracked { .. }
        | Command::MergeBases { .. }
        | Command::ReadMessage { .. }
        | Command::History(_)
        | Command::BringsList { .. }
        | Command::Project(_)
        | Command::Overlay(_)
        | Command::IsAncestor { .. } => None,
    }
}
type Directories = (Command, Option<Box<[u8]>>, Option<Box<[u8]>>);
fn parse_directories(mut args: &[&[u8]]) -> Option<Directories> {
    // Look carries its sole directory in the command.
    if let Some(command @ Command::Origin { .. }) = parse(args) {
        return Some((command, None, None));
    }
    let promisor = args.starts_with(&[b"-c", b"remote.origin.promisor=true"]);
    if promisor {
        args = &args[2..];
    }
    let git_dir = args.first().and_then(|arg| arg.strip_prefix(b"--git-dir=")).map(Box::from);
    if git_dir.is_some() {
        args = &args[1..];
    }
    let work_tree = args.first().and_then(|arg| arg.strip_prefix(b"--work-tree=")).map(Box::from);
    if work_tree.is_some() {
        args = &args[1..];
    }
    let mut words = Vec::new();
    if promisor {
        words.extend([b"-c".as_slice(), b"remote.origin.promisor=true"]);
    }
    words.extend_from_slice(args);
    let bare = git_dir.is_some() && work_tree.is_none();
    let command = if bare { parse_documents(&words).or_else(|| parse(&words)) } else { parse(&words) };
    Some((command?, git_dir, work_tree))
}
fn parse(args: &[&[u8]]) -> Option<Command> {
    use invocation::{MergeParents, Project};
    if let Some(command) = snapshot_check(args) {
        return Some(command);
    }
    Some(match args {
        [b"rev-parse", b"--verify", b"--quiet", b"refs/temper/landing^{commit}"] => Command::Reds(CheckCommand::Pin),
        [b"merge-base", b"refs/temper/landing", b"HEAD"] => Command::Reds(CheckCommand::Base { merging: false }),
        [b"merge-base", b"refs/temper/landing", b"HEAD", b"MERGE_HEAD"] => {
            Command::Reds(CheckCommand::Base { merging: true })
        }
        [b"log", b"-1", b"--format=%H %P", b"HEAD", b"--"] => Command::SnapshotHead,
        [b"rev-parse", b"--verify", b"--quiet", b"MERGE_HEAD"] => {
            Command::SnapshotMerge { head: dummy(), committed: None }
        }
        [
            b"fetch",
            b"--quiet",
            b"--prune",
            b"--no-tags",
            b"--no-write-fetch-head",
            b"--no-recurse-submodules",
            b"--",
            remote,
            b"+refs/heads/*:refs/temper/delivery/heads/*",
            b"+refs/tags/*:refs/temper/delivery/tags/*",
        ] => Command::SnapshotFetch {
            remote: (*remote).into(),
            head: dummy(),
            merging: None,
            parents: MergeParents { first: dummy(), second: dummy() },
        },
        [b"for-each-ref", b"--count=1", b"--format=%(objectname)", b"--contains", second, b"refs/temper/delivery/"] => {
            Command::SnapshotReachable {
                head: dummy(),
                merging: None,
                parents: MergeParents { first: dummy(), second: invocation::object(second)? },
            }
        }
        [b"reset", b"--mixed", b"-q", commit] => Command::SnapshotReset { commit: invocation::object(commit)? },
        [b"count-objects", b"-v"] => Command::CountObjects { store: None },
        [b"-c", b"remote.origin.promisor=true", b"repack", b"-A", b"-d", b"-l", b"-q", b"--no-write-bitmap-index"] => {
            Command::Repack { store: None }
        }
        [b"version"] => Command::Version,
        [git_dir, b"config", b"--local", b"--get", b"remote.origin.url"] => {
            Command::Origin { directory: git_dir.strip_prefix(b"--git-dir=")?.into() }
        }
        [b"rev-parse", b"--show-object-format"] => Command::Format,
        [b"init", b"--quiet", format, b"--", dir] | [b"init", b"--quiet", b"--bare", format, b"--", dir] => {
            Command::Clone {
                directory: (*dir).into(),
                bare: args.get(2) == Some(&b"--bare".as_slice()),
                format: match format.strip_prefix(b"--object-format=")? {
                    b"sha1" => invocation::Format::Sha1,
                    b"sha256" => invocation::Format::Sha256,
                    _ => return None,
                },
            }
        }
        [
            b"clone",
            b"--bare",
            b"--filter=blob:none",
            b"--single-branch",
            b"--no-tags",
            b"--quiet",
            b"--",
            remote,
            directory,
        ] => Command::Store { remote: (*remote).into(), directory: (*directory).into() },
        [b"remote", b"add", b"origin", b"--", remote] => {
            Command::Remote { remote: (*remote).into(), format: invocation::Format::Sha1 }
        }
        [b"update-ref", b"-d", crate::counts::REFERENCE] => Command::DeleteCounts,
        [b"update-ref", crate::counts::REFERENCE, commit] => {
            Command::UpdateCounts { commit: invocation::object(commit)? }
        }
        [b"update-ref", reference, commit] => Command::UpdateRef {
            into: match *reference {
                b"refs/temper/fetched" => git::Into::Fetched,
                b"refs/temper/landing" => git::Into::Landing,
                _ => return None,
            },
            commit: invocation::object(commit)?,
        },
        [
            b"fetch",
            b"--porcelain",
            b"--verbose",
            b"--no-filter",
            b"--no-tags",
            b"--no-write-fetch-head",
            b"--no-recurse-submodules",
            b"--",
            url,
            spec,
        ] => {
            let token = spec.strip_prefix(b"+refs/temper/counts:refs/temper/")?.strip_suffix(b"/counts")?;
            let workspace = skein_lib::Token::new(std::str::from_utf8(token).ok()?.parse().ok()?);
            Command::FetchCounts { remote: (*url).into(), workspace }
        }
        [
            b"fetch",
            b"--porcelain",
            b"--verbose",
            b"--filter=blob:none",
            b"--no-tags",
            b"--no-write-fetch-head",
            b"--no-recurse-submodules",
            b"--",
            url,
            spec,
        ] => {
            let spec = spec.strip_prefix(b"+")?;
            let split = spec.windows(b":refs/temper/".len()).position(|part| part == b":refs/temper/")?;
            let from = &spec[..split];
            let destination = &spec[split + b":refs/temper/".len()..];
            let slash = destination.iter().position(|byte| *byte == b'/')?;
            let workspace = skein_lib::Token::new(std::str::from_utf8(&destination[..slash]).ok()?.parse().ok()?);
            let into = match &destination[slash + 1..] {
                b"fetched" => git::Into::Fetched,
                b"landing" => git::Into::Landing,
                _ => return None,
            };
            let source = if from == b"HEAD" {
                Source::Default
            } else if let Some(branch) = from.strip_prefix(b"refs/heads/") {
                Source::Branch(branch.into())
            } else {
                Source::Commit(invocation::object(from)?)
            };
            Command::Fetch { remote: (*url).into(), source, into, workspace }
        }
        [b"-c", b"remote.origin.promisor=true", b"checkout", b"--force", b"--detach", commit] => {
            Command::CheckOut { commit: invocation::object(commit)? }
        }
        [b"clean", b"-ffdxq"] => Command::Clean,
        [b"clean", b"-ffdq"] => Command::Copy(CopyCommand::Clean),
        [b"rebase", b"--quit"] => Command::Copy(CopyCommand::Quit),
        [
            b"-c",
            b"remote.origin.promisor=true",
            b"rebase",
            b"--quiet",
            b"--no-rebase-merges",
            b"--no-autostash",
            b"--no-update-refs",
            b"--no-autosquash",
            b"--no-fork-point",
            b"--no-gpg-sign",
            b"--reapply-cherry-picks",
            b"--empty=keep",
            b"--force-rebase",
            b"--onto",
            onto,
            from,
        ] => Command::Copy(CopyCommand::Replay { from: invocation::object(from)?, onto: invocation::object(onto)? }),
        [b"rev-parse", b"--verify", b"HEAD"] => Command::Copy(CopyCommand::Head),
        [b"-c", b"remote.origin.promisor=true", b"rebase", b"--abort"] => {
            // The conflict report is sequence state, never part of argv.
            Command::Copy(CopyCommand::Abort { files: Box::new([]), cut: false })
        }
        [b"ls-tree", b"-z", commit, b"--", b".temper/hooks"] => {
            Command::Copy(CopyCommand::HookDirectory { commit: invocation::object(commit)? })
        }
        [b"ls-tree", b"-z", tree, b"--", b"deliver", b"finish"] => {
            Command::Copy(CopyCommand::HookEntries { tree: invocation::object(tree)? })
        }
        // The prior deliver identity is sequence state, never part of argv.
        [b"cat-file", b"blob", blob] => {
            Command::Copy(CopyCommand::HookLink { blob: invocation::object(blob)?, hook: Box::default() })
        }
        [b"-c", b"remote.origin.promisor=true", b"merge", b"--no-commit", b"--no-ff", b"--", theirs] => {
            Command::Merge { theirs: invocation::object(theirs)? }
        }
        [
            b"-c",
            b"remote.origin.promisor=true",
            b"log",
            b"--no-merges",
            b"-M",
            b"--diff-filter=R",
            b"--format=%H",
            range,
            b"--",
        ] => Command::MergeHistory { theirs: invocation::object(range.strip_prefix(b"HEAD...")?)? },
        [b"diff-files", b"--name-only", b"-z", b"--diff-filter=U"] => Command::Unmerged,
        [b"add", b"--all", b"--", b".", b":(exclude,glob)**/.*.log"] => Command::Add,
        [b"diff-tree", b"--no-commit-id", b"--name-status", b"--no-renames", b"-r", b"-z", before, after, b"--"] => {
            Command::DiffPaths { before: invocation::object(before)?, after: invocation::object(after)? }
        }
        [b"ls-tree", b"-r", b"-t", b"-l", b"-z", commit, b"--", b".goal/"] => {
            Command::GoalTree { commit: invocation::object(commit)? }
        }
        [b"diff-index", b"--cached", b"--quiet", parent, b"--"] => {
            Command::DiffIndex { parent: invocation::object(parent)? }
        }
        [b"ls-tree", b"--full-tree", b"-z", base, b"--", b".goal"] => {
            Command::Project(Project::Base { commit: invocation::object(base.strip_suffix(b"^{commit}")?)? })
        }
        [b"ls-tree", b"--full-tree", b"-z", source, b"--"] => Command::Project(Project::Source {
            commit: invocation::object(source.strip_suffix(b"^{commit}")?)?,
            goal: Box::new([]),
        }),
        [b"mktree", b"-z", b"--missing"] => Command::Project(Project::Make { entries: Box::new([]) }),
        [b"hash-object", b"-w", b"--no-filters", b"--stdin"] => {
            Command::Overlay(Overlay::Hash { objects: skein_lib::List::with_capacity(0) })
        }
        [b"ls-tree", b"-z", b"--full-tree", tree, b"--"] => {
            invocation::object(tree)?;
            Command::Overlay(Overlay::List { dir: Dir::Root, tree: (*tree).into(), plan: Box::new(Plan::new(0)) })
        }
        [b"mktree", b"--missing", b"-z"] => {
            Command::Overlay(Overlay::Make { dir: Dir::Root, entries: Box::new([]), plan: Box::new(Plan::new(0)) })
        }
        [b"rev-parse", b"--verify", tip] if tip.ends_with(b"^{tree}") => {
            let commit = invocation::object(tip.strip_suffix(b"^{tree}")?)?;
            Command::Project(Project::Tip { commit, tree: commit })
        }
        [b"write-tree"] => Command::WriteTree,
        [b"commit-tree", tree, b"-p", parent, b"-F", b"-"] => {
            Command::CommitTree { tree: invocation::object(tree)?, parent: invocation::object(parent)?, merging: None }
        }
        [b"commit-tree", tree, b"-p", parent, b"-p", second, b"-F", b"-"] => Command::CommitTree {
            tree: invocation::object(tree)?,
            parent: invocation::object(parent)?,
            merging: Some(invocation::object(second)?),
        },
        [b"merge-base", b"--all", head, upstream] => {
            Command::MergeBases { head: invocation::object(head)?, upstream: invocation::object(upstream)? }
        }
        [b"rev-list", b"--max-count=1", rest @ .., b"--"] => {
            let (base, bases) = rest.split_last()?;
            let base = invocation::object(base.strip_prefix(b"^")?)?;
            let mut ids = Vec::new();
            for id in bases {
                ids.push(invocation::object(id)?);
            }
            if ids.is_empty() {
                return None;
            }
            Command::BringsList { bases: ids.into(), base }
        }
        [b"merge-base", pin, commit] => {
            Command::History(History::Base { pin: invocation::object(pin)?, commit: invocation::object(commit)? })
        }
        [b"rev-list", b"--max-count=257", commit, base, b"--"] => Command::History(History::Range {
            base: invocation::object(base.strip_prefix(b"^")?)?,
            commit: invocation::object(commit)?,
        }),
        [b"cat-file", history::BATCH] => {
            Command::History(History::Batch { base: dummy(), ids: Box::new([]), count: 0 })
        }
        [b"cat-file", b"commit", commit] => Command::ReadMessage { commit: invocation::object(commit)? },
        [b"merge-base", b"--is-ancestor", old, commit] => {
            Command::IsAncestor { expected: invocation::object(old)?, commit: invocation::object(commit)? }
        }
        [b"push", b"--porcelain", b"--", url, spec] => push(url, spec, None)?,
        [b"push", b"--porcelain", lease, b"--", url, spec] => push(url, spec, Some(lease))?,
        _ => return None,
    })
}
fn parse_documents(args: &[&[u8]]) -> Option<Command> {
    Some(match args {
        [
            b"fetch",
            b"--porcelain",
            b"--verbose",
            b"--no-filter",
            b"--no-tags",
            b"--no-write-fetch-head",
            b"--no-recurse-submodules",
            b"--",
            remote,
            spec,
        ] => {
            let (reference, target) = refspec(spec.strip_prefix(b"+")?)?;
            let token = target.strip_prefix(b"refs/temper/")?.strip_suffix(b"/documents")?;
            let workspace = skein_lib::Token::new(std::str::from_utf8(token).ok()?.parse().ok()?);
            Command::Documents(Documents::Fetch {
                workspace,
                remote: (*remote).into(),
                reference: full_ref(reference)?.into(),
            })
        }
        [b"hash-object", b"-w", b"--stdin"] => Command::Documents(Documents::Hash { index: 0, tree: Box::new([]) }),
        [b"mktree", b"-z"] => Command::Documents(Documents::Tree { input: Box::new([]) }),
        [b"ls-tree", b"-lz", start] => Command::Documents(Documents::List { start: invocation::object(start)? }),
        [b"cat-file", b"--batch"] => Command::Documents(Documents::Blobs { entries: Box::new([]) }),
        [b"commit-tree", tree, b"-F", b"-"] => {
            Command::Documents(Documents::Commit { tree: invocation::object(tree)?, parent: None })
        }
        [b"commit-tree", tree, b"-p", parent, b"-F", b"-"] => Command::Documents(Documents::Commit {
            tree: invocation::object(tree)?,
            parent: Some(invocation::object(parent)?),
        }),
        [b"merge-base", b"--is-ancestor", start, tip] => {
            Command::Documents(Documents::Ancestor { start: invocation::object(start)?, tip: invocation::object(tip)? })
        }
        [b"push", b"--porcelain", lease, b"--", remote, spec] => {
            let (commit, reference) = refspec(spec)?;
            let reference = full_ref(reference)?;
            let old = lease.strip_prefix(b"--force-with-lease=")?.strip_prefix(reference)?.strip_prefix(b":")?;
            Command::Documents(Documents::Push {
                reference: reference.into(),
                remote: (*remote).into(),
                commit: invocation::object(commit)?,
                expected: if old.is_empty() { None } else { Some(invocation::object(old)?) },
            })
        }
        _ => return None,
    })
}
fn refspec(spec: &[u8]) -> Option<(&[u8], &[u8])> {
    let (from, to) = spec.split_at(spec.iter().position(|&byte| byte == b':')?);
    Some((from, to.get(1..)?))
}

fn full_ref(reference: &[u8]) -> Option<&[u8]> {
    let tail = reference.strip_prefix(b"refs/temper/")?;
    (!tail.is_empty() && !tail.contains(&b':')).then_some(reference)
}

fn push(url: &[u8], spec: &[u8], lease: Option<&[u8]>) -> Option<Command> {
    let split = spec.windows(12).position(|part| part == b":refs/heads/")?;
    let commit = invocation::object(&spec[..split])?;
    let branch = &spec[split + 12..];
    let remote = url.into();
    if let Some(lease) = lease {
        let rest = lease.strip_prefix(b"--force-with-lease=refs/heads/")?;
        let expected = rest.strip_prefix(branch)?.strip_prefix(b":")?;
        if expected.is_empty() {
            return Some(Command::Create { remote, branch: branch.into(), commit });
        }
        return Some(Command::Push {
            remote,
            branch: branch.into(),
            commit,
            expected: Some(invocation::object(expected)?),
        });
    }
    Some(Command::Push { remote, branch: branch.into(), commit, expected: None })
}

fn dummy() -> temper_worker_domain_checkout::git::Commit {
    temper_worker_domain_checkout::git::Commit::new([0; 32])
}

fn snapshot_check(args: &[&[u8]]) -> Option<Command> {
    use invocation::{MergeParents, SnapshotCheck};
    Some(match args {
        [b"read-tree", b"-m", b"-i", b"--aggressive", base, tree, second] => {
            Command::SnapshotCheck(SnapshotCheck::Read {
                parents: MergeParents { first: dummy(), second: invocation::object(second)? },
                tree: invocation::object(tree)?,
                base: invocation::object(base)?,
            })
        }
        [
            b"diff-index",
            b"--cached",
            b"-r",
            b"--name-only",
            b"-z",
            b"--no-renames",
            b"--ignore-submodules=none",
            b"--diff-filter=ADMT",
            tree,
            b"--",
        ] => Command::SnapshotCheck(SnapshotCheck::Drops {
            parents: MergeParents { first: dummy(), second: dummy() },
            tree: invocation::object(tree)?,
            base: dummy(),
        }),
        [
            b"diff-tree",
            b"--quiet",
            b"-r",
            b"--no-renames",
            b"--no-ext-diff",
            b"--ignore-submodules=none",
            head,
            tree,
            b"--",
        ] => Command::SnapshotCheck(SnapshotCheck::Changed {
            head: invocation::object(head)?,
            tree: invocation::object(tree)?,
        }),
        _ => return None,
    })
}
