use crate::{Capture, Result, invocation::base64};
use serde_json::{Value, json};
use skein_throwaway_forgejo::{Account, Forgejo, Init, Instance, Outgoing};
use std::{
    fmt::Write,
    fs,
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{Duration, UNIX_EPOCH},
};
fn api(instance: &Instance, method: &str, target: &str, body: &Value) -> Result<Value> {
    let body = body.to_string();
    let response = instance
        .exchange(&Outgoing::json(method, target, Some(&instance.admin().token), body.as_bytes()))
        .map_err(|e| format!("{e:?}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!("fixture {target}: HTTP {}", response.status).into());
    }
    Ok(if response.body.is_empty() { Value::Null } else { serde_json::from_slice(&response.body)? })
}
fn put(instance: &Instance, branch: &str, content: &str) -> Result<String> {
    let route = "/api/v1/repos/fixture/specimen/contents/conflict.txt";
    let old = api(instance, "GET", &format!("{route}?ref={branch}"), &Value::Null).unwrap_or(Value::Null);
    let body = json!({"branch":branch,"message":"fixture","content":base64(content),"sha":old["sha"]});
    api(instance, if old["sha"].is_string() { "PUT" } else { "POST" }, route, &body)?;
    let head = api(instance, "GET", &format!("/api/v1/repos/fixture/specimen/branches/{branch}"), &Value::Null)?;
    Ok(head["commit"]["id"].as_str().ok_or("fixture head missing")?.into())
}
struct Fixture {
    instance: Instance,
    writer: Account,
    stranger: Account,
    workspace: PathBuf,
    repo: PathBuf,
    store: PathBuf,
    base: String,
    topic: String,
}
impl Fixture {
    fn new(mut instance: Instance) -> Result<Self> {
        let writer = instance.create_user("writer").map_err(|e| format!("{e:?}"))?;
        let stranger = instance.create_user("stranger").map_err(|e| format!("{e:?}"))?;
        let owner = instance.admin().clone();
        for (name, init) in [
            ("specimen", Init::Readme),
            ("empty", Init::Empty),
            ("private", Init::Readme),
            ("hashed", Init::Sha256),
            ("guarded", Init::Readme),
        ] {
            instance.create_repository(&owner, name, init).map_err(|e| format!("{e:?}"))?;
            instance.add_collaborator(&owner, name, &writer, "write").map_err(|e| format!("{e:?}"))?;
        }
        api(&instance, "PATCH", "/api/v1/repos/fixture/private", &json!({"private":true}))?;
        let base = put(&instance, "main", "base\n")?;
        api(
            &instance,
            "POST",
            "/api/v1/repos/fixture/specimen/branches",
            &json!({"new_branch_name":"topic","old_ref_name":"main"}),
        )?;
        let topic = put(&instance, "topic", "topic\n")?;
        for branch in ["main", "blocked"] {
            api(
                &instance,
                "POST",
                "/api/v1/repos/fixture/guarded/branch_protections",
                &json!({"branch_name":branch,"enable_push":false}),
            )?;
        }
        let workspace = instance.scratch().join("worker/workspaces/1");
        fs::create_dir_all(&workspace)?;
        let repo = workspace.join("specimen");
        let store = instance.scratch().join("worker/stores/1");
        fs::create_dir_all(store.parent().ok_or("store parent")?)?;
        Ok(Self { instance, writer, stranger, workspace, repo, store, base, topic })
    }
    fn remote(&self, repo: &str) -> String {
        format!("{}/fixture/{repo}.git", self.instance.base())
    }
    fn identity(&self) -> (&str, &str) {
        (&self.writer.login, self.writer.token.value())
    }
}
fn success(output: &Output) -> Result<()> {
    if output.status.success() {
        Ok(())
    } else {
        Err(format!("git fixture failed: {}", String::from_utf8_lossy(&output.stderr)).into())
    }
}
fn fetch(
    c: &mut Capture,
    case: Option<&str>,
    dir: &Path,
    url: &str,
    source: &str,
    identity: Option<(&str, &str)>,
) -> Result<Output> {
    c.execute(
        case,
        dir,
        &[
            "fetch",
            "--porcelain",
            "--verbose",
            "--no-tags",
            "--no-write-fetch-head",
            "--no-recurse-submodules",
            "--",
            url,
            &format!("+{source}:refs/temper/1/fetched"),
        ],
        identity,
        false,
        b"",
    )
}
fn push(
    c: &mut Capture,
    f: &Fixture,
    case: &str,
    url: &str,
    commit: &str,
    branch: &str,
    lease: Option<&str>,
) -> Result<Output> {
    let lease = lease.map(|old| format!("--force-with-lease=refs/heads/{branch}:{old}"));
    let refspec = format!("{commit}:refs/heads/{branch}");
    let mut args = vec!["push", "--porcelain"];
    if let Some(lease) = &lease {
        args.push(lease);
    }
    args.extend(["--", url, &refspec]);
    c.execute(Some(case), &f.repo, &args, Some(f.identity()), false, b"")
}
pub(crate) fn record(forgejo: &Forgejo, instance: Instance, c: &mut Capture) -> Result<()> {
    let workspace = instance.scratch().join("worker/workspaces/1");
    fs::create_dir_all(&workspace)?;
    let version = c.execute(Some("version"), &workspace, &["version"], None, false, b"")?;
    let printed = String::from_utf8_lossy(&version.stdout);
    let nums: Vec<u32> = printed
        .split_whitespace()
        .nth(2)
        .unwrap_or_default()
        .split('.')
        .take(2)
        .filter_map(|n| n.parse().ok())
        .collect();
    if !version.status.success() || nums.len() != 2 || nums[0] < 2 || (nums[0] == 2 && nums[1] < 41) {
        return Err(format!("git {}: requires 2.41 or later, printed {printed}", c.git.display()).into());
    }
    let f = Fixture::new(instance)?;
    c.secrets = f.instance.secrets();
    for account in [&f.writer, &f.stranger] {
        c.secrets.push(base64(&format!("{}:{}", account.login, account.token.value())));
    }
    clones(&f, c)?;
    fetches(&f, c)?;
    counts(&f, c)?;
    let url = f.remote("specimen");
    let identity = Some(f.identity());
    success(&push(c, &f, "create-new-branch", &url, &f.base, "created", Some(""))?)?;
    push(c, &f, "create-exists-at-commit", &url, &f.base, "created", Some(""))?;
    push(c, &f, "create-exists-elsewhere", &url, &f.topic, "created", Some(""))?;
    push(c, &f, "create-protected", &f.remote("guarded"), &f.topic, "blocked", Some(""))?;
    let commit = locals(&f, c)?;
    pushes(&f, c, &commit)?;
    checkout_index_locked(&f, c)?;
    api(&f.instance, "PATCH", "/api/v1/repos/fixture/specimen", &json!({"name":"renamed"}))?;
    fetch(c, Some("fetch-renamed"), &f.store, &url, "refs/heads/main", identity)?;
    success(&local(c, &f, Some("read-message"), &["cat-file", "commit", &commit])?)?;
    kept_snapshot(c, &f)?;
    let copy_facts = copied_index(c, &f)?;
    let exit = fs::read(c.out.join("transcripts/fetch-renamed/exit"))?;
    let stderr = fs::read(c.out.join("transcripts/fetch-renamed/stderr"))?;
    let redirected = followed(&exit, &stderr);
    let protected = fs::read(c.out.join("transcripts/push-protected/stdout"))?;
    let protected = String::from_utf8_lossy(&protected);
    let declined =
        protected.lines().any(|s| s.starts_with('!') && s.contains("[remote rejected]") && s.ends_with("declined)"));
    let facts = format!(
        "# forgejo {} sha256 {}\n# {}\n{} git-follows-a-renamed-repository-redirect{}\n{} protected-push-is-remote-rejected-declined{}\n{copy_facts}",
        forgejo.version(),
        forgejo.sha256(),
        printed.trim(),
        if redirected { "holds" } else { "fails" },
        if redirected {
            String::new()
        } else {
            format!(
                ": exit {}; {}",
                String::from_utf8_lossy(&exit).trim(),
                String::from_utf8_lossy(&stderr).replace(['\r', '\n'], " ")
            )
        },
        if declined { "holds" } else { "fails" },
        if declined { String::new() } else { format!(": {}", protected.replace(['\r', '\n'], " ")) }
    );
    c.scan("facts.txt", facts.as_bytes())?;
    fs::write(c.out.join("facts.txt"), facts)?;
    f.instance.stop().map_err(|e| format!("{e:?}").into())
}
// temper/docs/design/protocol/git-operations.md, 1.7.
fn kept_snapshot(c: &mut Capture, f: &Fixture) -> Result<()> {
    let tip_tree = format!("{}^{{tree}}", f.topic);
    let head = printed(c.execute(
        None,
        &f.repo,
        &["commit-tree", &tip_tree, "-p", &f.base, "-p", &f.topic, "-F", "-"],
        None,
        true,
        b"Kept merge\n",
    )?)?;
    success(&local(c, f, None, &["checkout", "--force", "--detach", &head])?)?;
    success(&local(c, f, Some("commit-snapshot-head"), &["log", "-1", "--format=%H %P", "HEAD", "--"])?)?;
    let absent = local(c, f, Some("commit-snapshot-no-merge"), &["rev-parse", "--verify", "--quiet", "MERGE_HEAD"])?;
    if absent.status.code() != Some(1) {
        return Err("the kept merge must not have a MERGE_HEAD".into());
    }
    success(&c.execute(
        Some("commit-snapshot-fetch"),
        &f.repo,
        &[
            "fetch",
            "--quiet",
            "--prune",
            "--no-tags",
            "--no-write-fetch-head",
            "--no-recurse-submodules",
            "--",
            &f.remote("renamed"),
            "+refs/heads/*:refs/temper/delivery/heads/*",
            "+refs/tags/*:refs/temper/delivery/tags/*",
        ],
        Some(f.identity()),
        false,
        b"",
    )?)?;
    success(&local(
        c,
        f,
        Some("commit-snapshot-reachable"),
        &["for-each-ref", "--count=1", "--format=%(objectname)", "--contains", &f.topic, "refs/temper/delivery/"],
    )?)?;
    let index = f.repo.join(".git/temper-scan");
    fs::copy(f.repo.join(".git/index"), &index)?;
    c.index = Some(fs::canonicalize(&index)?);
    success(&local(c, f, Some("commit-snapshot-add"), &["add", "--all", "--", ".", ":(exclude,glob)**/.*.log"])?)?;
    let tree = printed(local(c, f, Some("commit-snapshot-tree"), &["write-tree"])?)?;
    let base = printed(local(c, f, Some("commit-snapshot-base"), &["merge-base", "--all", &f.base, &f.topic])?)?;
    success(&local(
        c,
        f,
        Some("commit-snapshot-read"),
        &["read-tree", "-m", "-i", "--aggressive", &base, &tree, &f.topic],
    )?)?;
    success(&local(
        c,
        f,
        Some("commit-snapshot-drops"),
        &[
            "diff-index",
            "--cached",
            "-r",
            "--name-only",
            "-z",
            "--no-renames",
            "--ignore-submodules=none",
            "--diff-filter=ADMT",
            &tree,
            "--",
        ],
    )?)?;
    c.index = None;
    fs::remove_file(index)?;
    success(&local(
        c,
        f,
        Some("commit-snapshot-unchanged"),
        &[
            "diff-tree",
            "--quiet",
            "-r",
            "--no-renames",
            "--no-ext-diff",
            "--ignore-submodules=none",
            &head,
            &tree,
            "--",
        ],
    )?)
}

const COPY_BASE: &str = "bases/2/tree";
const COPY_STORE: &str = "stores/2";
const COPY_TREE: &str = "workspaces/1/copied";
const COPY_GIT: &str = "gitdirs/1/copied";
const COPY_START_BYTES: &[u8] = b"start\n";
const COPY_EDIT_BYTES: &[u8; COPY_START_BYTES.len()] = b"edit!\n";
const COPY_IGNORED: &str = "target/output";

fn copy_archive(root: &Path, paths: &[&str]) -> Result<()> {
    let output = Command::new("cp").current_dir(root).env_clear().args(["-a", "--"]).args(paths).output()?;
    if !output.status.success() {
        return Err(format!("cp fixture failed: {}", String::from_utf8_lossy(&output.stderr)).into());
    }
    Ok(())
}

fn copy_git(c: &mut Capture, root: &Path, case: Option<&str>, args: &[&str], input: &[u8]) -> Result<Output> {
    let settings: &[&str] = if args.first() == Some(&"checkout") {
        &["-c", "core.checkStat=minimal", "-c", "core.trustctime=false", "-c", "remote.origin.promisor=true"]
    } else {
        &[]
    };
    let git_dir = format!("--git-dir={COPY_GIT}");
    let work_tree = format!("--work-tree={COPY_TREE}");
    let invocation = [settings, &[&git_dir, &work_tree], args].concat();
    c.execute(case, root, &invocation, None, args.first() == Some(&"commit-tree"), input)
}

// temper/docs/design/protocol/git-bases.md, 2.9; temper/docs/design/protocol/git-operations.md, 1.2.
fn prepare_copy(c: &mut Capture, root: &Path) -> Result<(String, String)> {
    let base_tree = root.join(COPY_BASE);
    fs::create_dir_all(&base_tree)?;
    let mut base_git = |args: &[&str]| c.execute(None, &base_tree, args, None, args.first() == Some(&"commit"), b"");
    success(&base_git(&["init", "--quiet", "--object-format=sha1"])?)?;
    for (name, bytes) in [
        (".gitignore", b"/target/\n".as_slice()),
        ("unchanged", b"keep\n"),
        ("changed", b"base\n"),
        ("deleted", b"remove\n"),
    ] {
        fs::write(base_tree.join(name), bytes)?;
    }
    success(&base_git(&["add", "--all"])?)?;
    success(&base_git(&["commit", "--quiet", "-m", "Base"])?)?;
    let base = printed(base_git(&["rev-parse", "HEAD"])?)?;
    fs::write(base_tree.join("changed"), COPY_START_BYTES)?;
    fs::remove_file(base_tree.join("deleted"))?;
    success(&base_git(&["commit", "--quiet", "--all", "-m", "Start"])?)?;
    let start = printed(base_git(&["rev-parse", "HEAD"])?)?;
    success(&base_git(&["checkout", "--quiet", "--detach", &base])?)?;
    fs::create_dir(base_tree.join("target"))?;
    fs::write(base_tree.join(COPY_IGNORED), b"output\n")?;
    fs::write(base_tree.join("untracked"), b"discard\n")?;
    for name in [".gitignore", "unchanged", "changed", "deleted", COPY_IGNORED, "untracked"] {
        fs::File::open(base_tree.join(name))?.set_modified(UNIX_EPOCH + Duration::from_secs(1_000_000_000))?;
    }
    success(&base_git(&["update-index", "-q", "--refresh"])?)?;

    copy_archive(root, &[COPY_BASE, COPY_TREE])?;
    let tree = root.join(COPY_TREE);
    fs::rename(tree.join(".git"), root.join("copied-view"))?;
    if fs::metadata(tree.join("unchanged"))?.modified()? != fs::metadata(base_tree.join("unchanged"))?.modified()? {
        return Err("cp -a did not preserve the unchanged file's mtime".into());
    }

    success(&c.execute(
        None,
        root,
        &["-c", "protocol.file.allow=always", "clone", "--quiet", "--bare", "--", COPY_BASE, COPY_STORE],
        None,
        false,
        b"",
    )?)?;
    let store_dir = format!("--git-dir={COPY_STORE}");
    let format =
        printed(c.execute(None, root, &[&store_dir, "rev-parse", "--show-object-format"], None, false, b"")?)?;
    let object_format = format!("--object-format={format}");
    success(&c.execute(
        None,
        root,
        &["init", "--quiet", "--bare", &object_format, "--", COPY_GIT],
        None,
        false,
        b"",
    )?)?;
    copy_archive(root, &[&format!("{COPY_BASE}/.git/index"), &format!("{COPY_BASE}/.git/objects"), COPY_GIT])?;
    fs::write(root.join(COPY_GIT).join("objects/info/alternates"), b"../../../../stores/2/objects\n")?;
    let git_dir = format!("--git-dir={COPY_GIT}");
    success(&c.execute(None, root, &[&git_dir, "remote", "add", "origin", "--", COPY_STORE], None, false, b"")?)?;
    success(&copy_git(c, root, None, &["update-ref", "--no-deref", "HEAD", &base], b"")?)?;
    Ok((base, start))
}

// temper/docs/design/protocol/git-bases.md, 2.10.
fn copied_index(c: &mut Capture, f: &Fixture) -> Result<String> {
    let root = f.instance.scratch().join("worker");
    let (base, start) = prepare_copy(c, &root)?;
    let tree = root.join(COPY_TREE);
    let unchanged = tree.join("unchanged");
    let before = fs::metadata(&unchanged)?.modified()?;
    let checkout = copy_git(c, &root, Some("copy-checkout"), &["checkout", "--force", "--detach", &start], b"")?;
    let clean = copy_git(c, &root, Some("copy-clean"), &["clean", "-ffdq"], b"")?;
    let refresh = copy_git(c, &root, Some("copy-refresh"), &["update-index", "-q", "--refresh"], b"")?;
    let refreshed_at = fs::metadata(root.join(COPY_GIT).join("index"))?.modified()?;
    let status = copy_git(c, &root, Some("copy-status"), &["status", "--porcelain"], b"")?;
    let staged = copy_git(c, &root, None, &["diff", "--cached", "--name-only", "--"], b"")?;
    let changed = tree.join("changed");
    let at_start = checkout.status.success()
        && fs::read(&changed).is_ok_and(|bytes| bytes == COPY_START_BYTES)
        && !tree.join("deleted").try_exists()?;
    let mut facts = String::new();
    for (name, holds, why) in [
        (
            "copy-keeps-unchanged-mtimes",
            checkout.status.success() && fs::metadata(&unchanged).and_then(|m| m.modified()).is_ok_and(|m| m == before),
            "checkout failed or the unchanged file did not keep its mtime",
        ),
        (
            "copy-writes-changed-and-removes-deleted",
            at_start,
            "the work tree did not have the start's changed and deleted paths",
        ),
        (
            "copy-stages-nothing",
            staged.status.success() && staged.stdout.is_empty(),
            "the staged diff failed or was not empty",
        ),
        (
            "copy-status-is-clean",
            clean.status.success()
                && refresh.status.success()
                && status.status.success()
                && status.stdout.is_empty()
                && fs::read(tree.join(COPY_IGNORED)).is_ok_and(|bytes| bytes == b"output\n")
                && !tree.join("untracked").try_exists()?,
            "clean, refresh or status failed, status was not empty, or clean did not keep only the ignored output",
        ),
    ] {
        if holds {
            writeln!(facts, "holds {name}")?;
        } else {
            writeln!(facts, "fails {name}: {why}")?;
        }
    }

    let delivery = (|| -> Result<()> {
        if !at_start || !refresh.status.success() {
            return Err("the start's changed file was not checked out and refreshed".into());
        }
        fs::write(&changed, COPY_EDIT_BYTES)?;
        // Use the index's timestamp, not the clock, so crossing a second cannot affect the edit.
        fs::File::open(&changed)?.set_modified(refreshed_at)?;
        if fs::metadata(&changed)?.modified()? != refreshed_at {
            return Err("the edit's mtime did not match the refreshed index's mtime".into());
        }
        let commit = copy_delivery(c, &root, &base, &start)?;
        let blob = copy_git(c, &root, None, &["cat-file", "blob", &format!("{commit}:changed")], b"")?;
        success(&blob)?;
        if blob.stdout != COPY_EDIT_BYTES {
            return Err("the committed blob did not contain the edit".into());
        }
        Ok(())
    })();
    match delivery {
        Ok(()) => writeln!(facts, "holds copy-commits-an-edit-within-the-refresh-second")?,
        Err(why) => {
            let why = why.to_string().replace(['\r', '\n'], " ");
            let why = c.mask.bytes(why.as_bytes());
            writeln!(facts, "fails copy-commits-an-edit-within-the-refresh-second: {}", String::from_utf8_lossy(&why))?;
        }
    }
    Ok(facts)
}

// The one-parent delivery sequence (temper/docs/design/protocol/git-operations.md, 1.7).
fn copy_delivery(c: &mut Capture, root: &Path, base: &str, start: &str) -> Result<String> {
    let head = printed(copy_git(c, root, None, &["log", "-1", "--format=%H %P", "HEAD", "--"], b"")?)?;
    let merge = copy_git(c, root, None, &["rev-parse", "--verify", "--quiet", "MERGE_HEAD"], b"")?;
    if head != format!("{start} {base}") || merge.status.code() != Some(1) {
        return Err("delivery did not start at the single-parent start commit with no merge in progress".into());
    }
    success(&copy_git(c, root, None, &["add", "--all", "--", ".", ":(exclude,glob)**/.*.log"], b"")?)?;
    let diff = copy_git(c, root, None, &["diff-index", "--cached", "--quiet", start, "--"], b"")?;
    if diff.status.code() != Some(1) {
        return Err(format!("delivery expected a staged edit, diff-index exited {}", diff.status).into());
    }
    let tree = printed(copy_git(c, root, None, &["write-tree"], b"")?)?;
    let commit = printed(copy_git(c, root, None, &["commit-tree", &tree, "-p", start, "-F", "-"], b"Edit\n")?)?;
    success(&copy_git(c, root, None, &["reset", "--mixed", "-q", &commit], b"")?)?;
    Ok(commit)
}

fn store_clone(
    c: &mut Capture,
    f: &Fixture,
    case: Option<&str>,
    url: &str,
    directory: &str,
    identity: Option<(&str, &str)>,
) -> Result<Output> {
    let making = f.store.parent().ok_or("store parent")?.with_file_name("making");
    fs::create_dir_all(making.join(directory))?;
    c.execute(
        case,
        &making,
        &["clone", "--bare", "--single-branch", "--no-tags", "--quiet", "--", url, directory],
        identity,
        false,
        b"",
    )
}
fn clones(f: &Fixture, c: &mut Capture) -> Result<()> {
    success(&store_clone(c, f, Some("clone"), &f.remote("specimen"), "1", Some(f.identity()))?)?;
    fs::rename(f.store.parent().ok_or("store parent")?.with_file_name("making").join("1"), &f.store)?;
    success(&store_clone(c, f, Some("clone-empty"), &f.remote("empty"), "2", Some(f.identity()))?)?;
    success(&c.execute(Some("object-format"), &f.store, &["rev-parse", "--show-object-format"], None, false, b"")?)?;
    success(&c.execute(
        Some("init"),
        &f.workspace,
        &["init", "--quiet", "--object-format=sha1", "--", "specimen"],
        None,
        false,
        b"",
    )?)?;
    fs::write(f.repo.join(".git/objects/info/alternates"), b"../../../../../stores/1/objects\n")?;
    let url = f.remote("specimen");
    success(&c.execute(Some("remote-add"), &f.repo, &["remote", "add", "origin", "--", &url], None, false, b"")?)?;
    let origin = local(c, f, None, &["config", "--local", "--get", "remote.origin.url"])?;
    if !origin.status.success() || origin.stdout != format!("{url}\n").as_bytes() {
        return Err("clone did not write its given URL".into());
    }
    store_clone(c, f, Some("clone-missing-repository"), &f.remote("missing"), "3", Some(f.identity()))?;
    store_clone(c, f, Some("clone-wrong-token"), &f.remote("specimen"), "4", Some(("writer", "wrong-token")))?;
    store_clone(
        c,
        f,
        Some("clone-stranger-private"),
        &f.remote("private"),
        "5",
        Some((&f.stranger.login, f.stranger.token.value())),
    )?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    c.mask.port(port);
    drop(listener);
    store_clone(
        c,
        f,
        Some("clone-refused-connection"),
        &format!("http://127.0.0.1:{port}/fixture/specimen.git"),
        "6",
        Some(f.identity()),
    )?;
    Ok(())
}
fn fetches(f: &Fixture, c: &mut Capture) -> Result<()> {
    let url = f.remote("specimen");
    for (name, source) in [
        ("fetch-branch", "refs/heads/topic"),
        ("fetch-commit", f.base.as_str()),
        ("fetch-default", "HEAD"),
        ("fetch-up-to-date", "HEAD"),
        ("fetch-missing-branch", "refs/heads/missing"),
        ("fetch-missing-commit", "ffffffffffffffffffffffffffffffffffffffff"),
    ] {
        fetch(c, Some(name), &f.store, &url, source, Some(f.identity()))?;
    }
    fetch(c, Some("fetch-wrong-token"), &f.store, &url, "HEAD", Some(("writer", "wrong-token")))?;
    success(&c.execute(
        Some("update-ref"),
        &f.repo,
        &["update-ref", "refs/temper/fetched", &f.base],
        None,
        false,
        b"",
    )?)?;
    let hashed = f.store.with_file_name("hashed");
    success(&store_clone(c, f, Some("clone-sha256"), &f.remote("hashed"), "7", Some(f.identity()))?)?;
    fs::rename(f.store.parent().ok_or("store parent")?.with_file_name("making").join("7"), &hashed)?;
    success(&c.execute(
        Some("object-format-sha256"),
        &hashed,
        &["rev-parse", "--show-object-format"],
        None,
        false,
        b"",
    )?)?;
    success(&c.execute(
        Some("init-sha256"),
        &f.workspace,
        &["init", "--quiet", "--object-format=sha256", "--", "hashed"],
        None,
        false,
        b"",
    )?)?;
    fetch(c, Some("fetch-sha256-branch"), &hashed, &f.remote("hashed"), "refs/heads/main", Some(f.identity()))?;
    Ok(())
}
fn counts(f: &Fixture, c: &mut Capture) -> Result<()> {
    const REF: &str = "refs/temper/counts";
    const DIR: &str = "gitdirs/1/specimen";
    let root = f.instance.scratch().join("worker");
    let url = f.remote("specimen");
    let fetch = [
        "--git-dir=stores/1",
        "fetch",
        "--porcelain",
        "--verbose",
        "--no-filter",
        "--no-tags",
        "--no-write-fetch-head",
        "--no-recurse-submodules",
        "--",
        &url,
        "+refs/temper/counts:refs/temper/1/counts",
    ];
    let forge = f.instance.scratch().join("repositories/fixture/specimen.git");
    let blob = printed(c.execute(None, &forge, &["hash-object", "-w", "--stdin"], None, false, b"{}\n")?)?;
    let tree = printed(c.execute(
        None,
        &forge,
        &["mktree"],
        None,
        false,
        format!("100644 blob {blob}\tcounts.json\n").as_bytes(),
    )?)?;
    let commit = printed(c.execute(None, &forge, &["commit-tree", &tree, "-m", "counts"], None, true, b"")?)?;
    success(&c.execute(None, &forge, &["update-ref", REF, &commit], None, false, b"")?)?;
    success(&c.execute(Some("counts-present"), &root, &fetch, Some(f.identity()), false, b"")?)?;
    success(&c.execute(
        None,
        &root,
        &["init", "--quiet", "--bare", "--object-format=sha1", "--", DIR],
        None,
        false,
        b"",
    )?)?;
    fs::write(root.join(DIR).join("objects/info/alternates"), b"../../../../stores/1/objects\n")?;
    let directory = ["--git-dir=gitdirs/1/specimen", "--work-tree=workspaces/1/specimen"];
    success(&c.execute(
        Some("counts-update"),
        &root,
        &[directory[0], directory[1], "update-ref", REF, &commit],
        None,
        false,
        b"",
    )?)?;
    success(&c.execute(None, &forge, &["update-ref", "-d", REF], None, false, b"")?)?;
    let absent = c.execute(Some("counts-absent"), &root, &fetch, Some(f.identity()), false, b"")?;
    if absent.status.code() != Some(128)
        || !absent
            .stderr
            .split(|&byte| byte == b'\n')
            .any(|line| line == b"fatal: couldn't find remote ref refs/temper/counts")
    {
        return Err("fixture did not give git's counts-absence diagnostic".into());
    }
    success(&c.execute(
        Some("counts-delete"),
        &root,
        &[directory[0], directory[1], "update-ref", "-d", REF],
        None,
        false,
        b"",
    )?)
}

fn printed(output: Output) -> Result<String> {
    success(&output)?;
    Ok(String::from_utf8(output.stdout)?.trim_end().into())
}

fn local(c: &mut Capture, f: &Fixture, case: Option<&str>, args: &[&str]) -> Result<Output> {
    let commit =
        case.is_some_and(|name| name.starts_with("commit-")) || matches!(args[0], "add" | "diff-index" | "write-tree");
    c.execute(case, &f.repo, args, None, commit, b"")
}
fn locals(f: &Fixture, c: &mut Capture) -> Result<String> {
    success(&local(c, f, Some("checkout-1"), &["checkout", "--force", "--detach", &f.base])?)?;
    fs::write(f.repo.join("untracked"), b"discard\n")?;
    success(&local(c, f, Some("checkout-2"), &["clean", "-ffdxq"])?)?;
    success(&local(c, f, Some("merge-clean"), &["merge", "--no-commit", "--no-ff", "--", &f.topic])?)?;
    let refused = local(c, f, Some("merge-in-progress"), &["merge", "--no-commit", "--no-ff", "--", &f.base])?;
    if refused.status.code() != Some(128) {
        return Err("a merge in progress must refuse another merge with exit 128".into());
    }
    success(&local(c, f, None, &["checkout", "--force", "--detach", &f.base])?)?;
    success(&local(c, f, Some("merge-up-to-date"), &["merge", "--no-commit", "--no-ff", "--", &f.base])?)?;
    success(&local(c, f, None, &["checkout", "--force", "--detach", &f.base])?)?;
    success(&local(c, f, Some("commit-add"), &["add", "--all", "--", ".", ":(exclude,glob)**/.*.log"])?)?;
    local(c, f, Some("commit-unchanged"), &["diff-index", "--cached", "--quiet", &f.base, "--"])?;
    fs::write(f.repo.join("conflict.txt"), b"ours\n")?;
    success(&local(c, f, None, &["add", "--all", "--", ".", ":(exclude,glob)**/.*.log"])?)?;
    local(c, f, Some("commit-changed"), &["diff-index", "--cached", "--quiet", &f.base, "--"])?;
    let tree = local(c, f, Some("commit-write-tree"), &["write-tree"])?;
    success(&tree)?;
    let tree = String::from_utf8(tree.stdout)?.trim().to_owned();
    let commit = c.execute(
        Some("commit-tree-one-parent"),
        &f.repo,
        &["commit-tree", &tree, "-p", &f.base, "-F", "-"],
        None,
        true,
        b"Fixture\n\nOne parent.\n",
    )?;
    success(&commit)?;
    c.execute(
        Some("commit-tree-two-parents"),
        &f.repo,
        &["commit-tree", &tree, "-p", &f.base, "-p", &f.topic, "-F", "-"],
        None,
        true,
        b"Merge\n\nTwo parents.\n",
    )?;
    let commit = String::from_utf8(commit.stdout)?.trim().to_owned();
    success(&local(c, f, None, &["checkout", "--force", "--detach", &commit])?)?;
    local(c, f, Some("merge-conflict"), &["merge", "--no-commit", "--no-ff", "--", &f.topic])?;
    for name in ["merge-conflict-2", "commit-unmerged"] {
        local(c, f, Some(name), &["diff-files", "--name-only", "-z", "--diff-filter=U"])?;
    }
    Ok(commit)
}
fn pushes(f: &Fixture, c: &mut Capture, commit: &str) -> Result<()> {
    let url = f.remote("specimen");
    let identity = Some(f.identity());
    success(&push(c, f, "push-fast-forward", &url, commit, "main", None)?)?;
    success(&push(c, f, "push-new-branch", &url, commit, "pushed", None)?)?;
    success(&push(c, f, "push-up-to-date", &url, commit, "main", None)?)?;
    push(c, f, "push-non-fast-forward", &url, &f.base, "main", None)?;
    let tree = local(c, f, None, &["rev-parse", &format!("{commit}^{{tree}}")])?;
    success(&tree)?;
    let tree = String::from_utf8(tree.stdout)?.trim().to_owned();
    let later =
        c.execute(None, &f.repo, &["commit-tree", &tree, "-p", commit, "-F", "-"], None, true, b"Stale lease\n")?;
    success(&later)?;
    let later = String::from_utf8(later.stdout)?.trim().to_owned();
    push(c, f, "push-lease-stale", &url, &later, "main", Some(&f.base))?;
    let guarded = f.remote("guarded");
    let head = fetch(c, None, &f.store, &guarded, "refs/heads/main", identity)?;
    success(&head)?;
    let head = api(&f.instance, "GET", "/api/v1/repos/fixture/guarded/branches/main", &Value::Null)?;
    let head = head["commit"]["id"].as_str().ok_or("guarded head missing")?;
    let tree = local(c, f, None, &["rev-parse", &format!("{commit}^{{tree}}")])?;
    success(&tree)?;
    let tree = String::from_utf8(tree.stdout)?.trim().to_owned();
    let guarded_commit =
        c.execute(None, &f.repo, &["commit-tree", &tree, "-p", head, "-F", "-"], None, true, b"Guarded\n")?;
    success(&guarded_commit)?;
    let guarded_commit = String::from_utf8(guarded_commit.stdout)?.trim().to_owned();
    push(c, f, "push-protected", &guarded, &guarded_commit, "main", None)?;
    c.execute(
        Some("push-no-permission"),
        &f.repo,
        &["push", "--porcelain", "--", &url, &format!("{commit}:refs/heads/forbidden")],
        Some((&f.stranger.login, f.stranger.token.value())),
        false,
        b"",
    )?;
    local(c, f, Some("push-ancestor-yes"), &["merge-base", "--is-ancestor", &f.base, commit])?;
    local(c, f, Some("push-ancestor-no"), &["merge-base", "--is-ancestor", commit, &f.base])?;
    Ok(())
}

/// Whether the recorded fetch followed the redirect to the renamed repository.
pub(crate) fn followed(exit: &[u8], stderr: &[u8]) -> bool {
    exit == b"0\n"
        && stderr.split(|byte| *byte == b'\n').any(|line| {
            line.starts_with(b"warning: redirecting to ") && line.windows(16).any(|part| part == b"/fixture/renamed")
        })
}

fn checkout_index_locked(f: &Fixture, c: &mut Capture) -> Result<()> {
    let lock = f.repo.join(".git/index.lock");
    fs::write(&lock, b"")?;
    let result = c.execute(
        Some("checkout-index-locked"),
        &f.repo,
        &["checkout", "--force", "--detach", &f.base],
        None,
        false,
        b"",
    );
    fs::remove_file(lock)?;
    if result?.status.code() != Some(128) {
        return Err("checkout with a locked index must refuse with exit 128".into());
    }
    Ok(())
}
