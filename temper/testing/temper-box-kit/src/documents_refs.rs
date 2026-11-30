//! Live forge contracts for documents' full refs (temper/docs/design/domain/documents/README.md, 9).
use serde_json::Value;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::Duration,
};

pub(crate) const NAME: &str = "temper-documents-proof.txt";
const WINDOW: skein_lib::Duration = skein_lib::Duration::from_secs(180);
const POLL: Duration = Duration::from_secs(4);

pub(crate) struct Probe<'a> {
    pub git: &'a Path,
    pub scratch: &'a Path,
    pub remote: &'a str,
    pub reference: &'a str,
    pub branch: &'a str,
    pub run: &'a str,
}

pub(crate) enum Read<'a> {
    Ref(&'a str),
    File(&'a str),
    Web(&'a str),
    Runs(&'a str),
}

impl Probe<'_> {
    pub(crate) fn prove(
        &self,
        login: &str,
        token: &str,
        read: impl Fn(Read<'_>) -> Result<(u16, Vec<u8>), String>,
    ) -> Result<(), String> {
        let git = Git::new(self.git, self.scratch, login, token)?;
        let mut refs = Vec::new();
        let result = self.exercise(&git, &read, &mut refs);
        let mut cleanup = Vec::new();
        for (reference, head, accepted) in refs {
            // Delete by push under the run's last head, never under a stranger's lease.
            let maybe_created = accepted
                || !git
                    .run(self.scratch, &["ls-remote", "--refs", self.remote, &reference])
                    .is_ok_and(|found| found.is_empty());
            if maybe_created
                && git
                    .run(
                        self.scratch,
                        &[
                            "push",
                            &format!("--force-with-lease={reference}:{head}"),
                            self.remote,
                            &format!(":{reference}"),
                        ],
                    )
                    .is_err()
            {
                cleanup.push(format!("could not delete run ref {reference} by push"));
            }
        }
        if let Err(why) = result {
            cleanup.insert(0, why);
        }
        if cleanup.is_empty() { Ok(()) } else { Err(cleanup.join("; ")) }
    }

    fn exercise(
        &self,
        git: &Git<'_>,
        read: &impl Fn(Read<'_>) -> Result<(u16, Vec<u8>), String>,
        refs: &mut Vec<(String, String, bool)>,
    ) -> Result<(), String> {
        let source = self.scratch.join("documents-source");
        let plain = self.scratch.join("documents-plain");
        let fetched = self.scratch.join("documents-fetched");
        git.run(self.scratch, &["clone", self.remote, "documents-source"])?;
        let base = git.head(&source, "HEAD")?;
        let bytes = format!("documents proof {}\n", self.run);
        fs::write(source.join(NAME), &bytes).map_err(|_| "write proof file")?;
        git.run(&source, &["add", "--", NAME])?;
        git.run(&source, &["commit", "-m", "Documents ref proof"])?;
        let head = git.head(&source, "HEAD")?;
        refs.push((self.reference.into(), head.clone(), false));
        git.run(
            &source,
            &[
                "push",
                &format!("--force-with-lease={}:", self.reference),
                self.remote,
                &format!("{head}:{}", self.reference),
            ],
        )?;

        refs.last_mut().expect("custom ref tracked before its push").2 = true;
        check_tip(read, self.reference, &head)?;
        git.run(self.scratch, &["clone", self.remote, "documents-plain"])?;
        if !git.run(&plain, &["for-each-ref", "refs/temper/"])?.is_empty()
            || git.output(&plain, &["cat-file", "-t", &head])?.status.code() != Some(128)
        {
            return Err("plain clone contains the documents ref or its commit".into());
        }
        fs::create_dir(&fetched).map_err(|_| "create clean fetch directory")?;
        git.run(&fetched, &["init", "-q"])?;
        git.run(&fetched, &["fetch", "--no-tags", self.remote, self.reference])?;
        if git.head(&fetched, "FETCH_HEAD")? != head
            || git.run(&fetched, &["show", &format!("FETCH_HEAD:{NAME}")])? != bytes.as_bytes()
        {
            return Err("fetch by full ref did not return the proof tip and bytes".into());
        }
        check_file(read(Read::File(&head))?, bytes.as_bytes())?;
        let (status, _) = read(Read::Web(&head))?;
        if status != 200 {
            return Err(format!("web file at documents commit returned HTTP {status}"));
        }

        // The same changed path against the same base, with a distinct commit id.
        git.run(&source, &["reset", "--soft", &base])?;
        git.run(&source, &["commit", "-m", "Branch push control"])?;
        let control = git.head(&source, "HEAD")?;
        let branch = format!("refs/heads/{}", self.branch);
        refs.push((branch.clone(), control.clone(), false));
        git.run(
            &source,
            &["push", &format!("--force-with-lease={branch}:"), self.remote, &format!("{control}:{branch}")],
        )
        .map_err(|why| format!("workflow absence inconclusive: branch control: {why}"))?;
        refs.last_mut().expect("control ref tracked before its push").2 = true;
        check_runs(read, &head, &control)
    }
}

fn check_tip(
    read: &impl Fn(Read<'_>) -> Result<(u16, Vec<u8>), String>,
    reference: &str,
    head: &str,
) -> Result<(), String> {
    let (status, body) = read(Read::Ref(reference)).map_err(|why| format!("API tip read for {reference}: {why}"))?;
    if status != 200 {
        return Err(format!("API tip read for {reference} returned HTTP {status}"));
    }
    let value: Value =
        serde_json::from_slice(&body).map_err(|_| format!("API tip read for {reference}: invalid JSON"))?;
    let row = match &value {
        Value::Array(rows) => rows.iter().find(|row| row["ref"] == reference),
        Value::Object(_) if value["ref"] == reference => Some(&value),
        _ => None,
    };
    let tip = row.and_then(|row| row["object"]["sha"].as_str());
    if tip != Some(head) {
        return Err(format!("API tip read for {reference} returned {tip:?}, expected {head}"));
    }
    Ok(())
}

fn check_file((status, body): (u16, Vec<u8>), want: &[u8]) -> Result<(), String> {
    if status != 200 {
        return Err(format!("file API at documents commit returned HTTP {status}"));
    }
    let file: Value = serde_json::from_slice(&body).map_err(|_| "file API JSON")?;
    let encoded: Vec<u8> =
        file["content"].as_str().ok_or("file API content")?.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if file["encoding"] != "base64"
        || !skein_lib::base64::decode(skein_lib::base64::Alphabet::Standard, &encoded, 4096)
            .is_ok_and(|bytes| *bytes == *want)
    {
        return Err("file API bytes differ from the documents commit".into());
    }
    Ok(())
}

fn runs(read: &impl Fn(Read<'_>) -> Result<(u16, Vec<u8>), String>, head: &str) -> Result<Vec<Value>, String> {
    let (status, body) = read(Read::Runs(head))?;
    if status != 200 {
        return Err(format!("workflow runs read returned HTTP {status}"));
    }
    let value: Value = serde_json::from_slice(&body).map_err(|_| "workflow runs JSON")?;
    let rows = value["workflow_runs"].as_array().ok_or("workflow runs array")?;
    if value["total_count"].as_u64().is_none_or(|total| total > skein_lib::len_u64(rows.len()))
        || rows.iter().any(|row| row["head_sha"].as_str().is_none())
    {
        return Err("workflow runs read was incomplete".into());
    }
    Ok(rows.iter().filter(|row| row["head_sha"] == head).cloned().collect())
}

fn check_runs(
    read: &impl Fn(Read<'_>) -> Result<(u16, Vec<u8>), String>,
    head: &str,
    control: &str,
) -> Result<(), String> {
    let clock = skein_shell::Clock::new();
    let until = clock.now().now.saturating_add(WINDOW);
    let mut passed = false;
    loop {
        if !runs(read, head)?.is_empty() {
            return Err("documents ref push started a workflow run".into());
        }
        let controls =
            runs(read, control).map_err(|why| format!("workflow absence inconclusive: branch control: {why}"))?;
        for row in controls.iter().filter(|row| row["event"] == "push") {
            // GitHub separates conclusion and status; Forgejo reports the outcome as status.
            let status = row["status"].as_str();
            let conclusion = row["conclusion"].as_str().filter(|word| !word.is_empty());
            if conclusion == Some("success") || status == Some("success") {
                passed = true;
            } else if conclusion.is_some() || matches!(status, Some("failure" | "cancelled" | "skipped" | "timed_out"))
            {
                return Err("workflow absence inconclusive: branch control did not succeed".into());
            }
        }
        let left = until.saturating_since(clock.now().now);
        if left == skein_lib::Duration::ZERO {
            break;
        }
        std::thread::sleep(POLL.min(Duration::from_nanos(left.as_nanos())));
    }
    if passed {
        Ok(())
    } else {
        Err("workflow absence inconclusive: no successful branch-push control within 180 seconds".into())
    }
}

struct Git<'a> {
    binary: &'a Path,
    scratch: &'a Path,
    config: PathBuf,
}

impl<'a> Git<'a> {
    fn new(binary: &'a Path, scratch: &'a Path, login: &str, token: &str) -> Result<Self, String> {
        let config = scratch.join("documents.gitconfig");
        let basic = format!("{login}:{token}");
        let len = skein_lib::base64::encoded_len(
            skein_lib::base64::Alphabet::Standard,
            u32::try_from(basic.len()).map_err(|_| "git authorization length")?,
        )
        .ok_or("git authorization length")?;
        let mut encoded = skein_lib::Writer::new(skein_lib::usize_of(len));
        skein_lib::base64::encode(skein_lib::base64::Alphabet::Standard, basic.as_bytes(), &mut encoded)
            .map_err(|_| "git authorization encoding")?;
        let header = encoded.finish();
        let git = Self { binary, scratch, config };
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&git.config)
            .map_err(|_| "private git configuration")?;
        writeln!(file, "[http]\n\textraHeader = Authorization: Basic {}\n\tfollowRedirects = false\n[user]\n\tname = Documents proof\n\temail = proof@example.invalid", std::str::from_utf8(&header).map_err(|_| "git authorization encoding")?).map_err(|_| "write private git configuration")?;
        Ok(git)
    }
    fn output(&self, at: &Path, args: &[&str]) -> Result<Output, String> {
        Command::new("timeout")
            .args(["--kill-after=2s", "30s"])
            .arg(self.binary)
            .args(args)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.scratch)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", &self.config)
            .env("GIT_TERMINAL_PROMPT", "0")
            .current_dir(at)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|_| format!("could not start git {}", args[0]))
    }
    fn run(&self, at: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
        let output = self.output(at, args)?;
        if !output.status.success() {
            return Err(format!("git {} failed ({})", args[0], output.status));
        }
        Ok(output.stdout)
    }
    fn head(&self, at: &Path, name: &str) -> Result<String, String> {
        let output = self.run(at, &["rev-parse", "--verify", name])?;
        let sha = std::str::from_utf8(&output).map_err(|_| "git head text")?.trim();
        if sha.len() != 40 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("git head is not a full SHA-1".into());
        }
        Ok(sha.into())
    }
}
impl Drop for Git<'_> {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.config);
    }
}
