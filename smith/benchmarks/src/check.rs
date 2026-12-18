//! Offline checks keep no process state and never execute setup or graders.
//! `check_tree` finds task manifests; `check_task` verifies prompts, frozen
//! seeds and guards, following ../../docs/design/benchmarks/README.md, section 5.2, and ../../docs/design/benchmarks/agents.md, section 1.1, and ../../docs/design/benchmarks/README.md, section 13.

mod events;
mod seed;

pub use seed::{seed_digest, seed_digest_with};

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use crate::files::{Files, Kind as FileKind, Native};
use crate::task::{Kind, OutcomeCheck, Refusal, Task, read_task_with};

// The shipped run budget in shell/settings.md, section 2.4.
const RUN_DEFAULT_SECONDS: u64 = 3_600;

/// The names of smith's packages, which a task's guards name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Packages(BTreeSet<String>);

impl Packages {
    /// Read the package names of the smith tree at `smith`.
    pub fn read(smith: &Path) -> Result<Self, Refusal> {
        Self::read_with(&Native, smith)
    }

    /// Read the smith tree's package names on the supplied filesystem: the `[package]` name of the
    /// `Cargo.toml` at its root, in `benchmarks/`, and in each directory under `crates/`, `testing/`
    /// and `tests/`. An absent manifest or directory holds no package.
    pub fn read_with(files: &dyn Files, smith: &Path) -> Result<Self, Refusal> {
        let mut manifests = vec![smith.join("Cargo.toml"), smith.join("benchmarks/Cargo.toml")];
        for group in ["crates", "testing", "tests"] {
            let directory = smith.join(group);
            if !files.try_exists(&directory).map_err(|error| Refusal::new(&directory, "packages", error.to_string()))? {
                continue;
            }
            for entry in
                files.read_dir(&directory).map_err(|error| Refusal::new(&directory, "packages", error.to_string()))?
            {
                let entry = entry.map_err(|error| Refusal::new(&directory, "packages", error.to_string()))?;
                if entry.file_type().map_err(|error| Refusal::new(&directory, "packages", error.to_string()))?
                    == FileKind::Directory
                {
                    manifests.push(entry.path().join("Cargo.toml"));
                }
            }
        }
        let mut names = BTreeSet::new();
        for manifest in manifests {
            if !files.try_exists(&manifest).map_err(|error| Refusal::new(&manifest, "packages", error.to_string()))? {
                continue;
            }
            let document: toml::Table = crate::formats::read_document_with(files, &manifest)?;
            if let Some(name) = document.get("package").and_then(|package| package.get("name")) {
                let name = name.as_str().ok_or_else(|| Refusal::new(&manifest, "package.name", "expected a string"))?;
                names.insert(name.to_owned());
            }
        }
        Ok(Self(names))
    }

    /// Whether smith holds a package of this name.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.0.contains(name)
    }
}

impl<Name: Into<String>> FromIterator<Name> for Packages {
    fn from_iter<Names: IntoIterator<Item = Name>>(names: Names) -> Self {
        Self(names.into_iter().map(Into::into).collect())
    }
}

/// Verify all task documents below a directory without running an agent.
pub fn check_tree(directory: &Path, packages: &Packages) -> Result<usize, Refusal> {
    check_tree_with(&Native, directory, packages)
}

/// Verify a tree of task documents on the supplied filesystem.
pub fn check_tree_with(files: &dyn Files, directory: &Path, packages: &Packages) -> Result<usize, Refusal> {
    let mut manifests = Vec::new();
    find_manifests(files, directory, &mut manifests)?;
    manifests.sort();
    for manifest in &manifests {
        check_task_with(files, manifest, packages)?;
    }
    Ok(manifests.len())
}

/// Counts returned by the offline checker to its caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ManifestCounts {
    pub tasks: usize,
    pub suites: usize,
    pub configurations: usize,
    pub summaries: usize,
    pub baselines: usize,
}

/// Validate a benchmark tree's tasks, suites, model tiers and configuration pins.
pub fn check_benchmark_tree(repository: &Path) -> Result<ManifestCounts, Refusal> {
    let root = repository.join("benchmarks");
    let guard =
        crate::guard::Guard::from_environment().map_err(|reason| Refusal::new(&root, "bundle", reason.detail))?;
    let bundles =
        crate::arm::state_root(&guard).map_err(|reason| Refusal::new(&root, "bundle", reason.detail))?.join("bundles");
    check_benchmark_tree_with_bundles(repository, &bundles)
}

/// Validate the tree with an explicit bundle directory for offline recorded inputs.
pub fn check_benchmark_tree_with_bundles(repository: &Path, bundles: &Path) -> Result<ManifestCounts, Refusal> {
    check_benchmark_tree_with(&Native, repository, bundles)
}

/// Validate the benchmark inventory and its bundles on the supplied filesystem.
pub fn check_benchmark_tree_with(
    files: &dyn Files,
    repository: &Path,
    bundles: &Path,
) -> Result<ManifestCounts, Refusal> {
    let root = repository.join("benchmarks");
    let packages = Packages::read_with(files, repository)?;
    let tasks = crate::catalogue_with(files, &root.join("tasks"), &packages)?;
    crate::bundle::check_repository_bundles(files, &tasks, bundles)?;
    let agents = root.join("agents");
    let models = crate::read_model_tiers_with(files, &agents.join("models.toml"))?;
    for provider in [crate::Provider::Codex, crate::Provider::Anthropic] {
        models.lookup(&agents.join("models.toml"), "small", provider)?;
    }
    let mut configurations = 0;
    for agent in files.read_dir(&agents).map_err(|error| Refusal::new(&agents, "agents", error.to_string()))? {
        let agent = agent.map_err(|error| Refusal::new(&agents, "agents", error.to_string()))?;
        let directory = agent.path();
        if agent.file_type().map_err(|error| Refusal::new(&directory, "agents", error.to_string()))?
            != FileKind::Directory
        {
            continue;
        }
        for file in files.read_dir(&directory).map_err(|error| Refusal::new(&directory, "agents", error.to_string()))? {
            let path = file.map_err(|error| Refusal::new(&directory, "agents", error.to_string()))?.path();
            if path.file_name().and_then(std::ffi::OsStr::to_str).is_some_and(|name| name.ends_with(".pin.toml")) {
                let pin = crate::read_configuration_with(files, &path)?;
                let expected = agents.join(pin.pin.agent.directory()).join(format!("{}.pin.toml", pin.pin.name));
                if expected != path {
                    return Err(Refusal::new(&path, "name/agent", "pin path disagrees with its name or agent"));
                }
                configurations += 1;
            }
        }
    }
    let mut suites = 0;
    let directory = root.join("suites");
    for file in files.read_dir(&directory).map_err(|error| Refusal::new(&directory, "suites", error.to_string()))? {
        let path = file.map_err(|error| Refusal::new(&directory, "suites", error.to_string()))?.path();
        if path.extension().is_some_and(|extension| extension == "toml") {
            let suite = crate::read_suite_with(files, &path)?;
            crate::suite::validate_suite_with(&path, &suite, &tasks, &agents, &models, |pin| {
                crate::read_configuration_with(files, pin)
            })?;
            suites += 1;
        }
    }
    let mut summaries = 0;
    let mut baselines = 0;
    for (name, count) in [("summaries", &mut summaries), ("baselines", &mut baselines)] {
        let directory = root.join(name);
        for file in files.read_dir(&directory).map_err(|error| Refusal::new(&directory, name, error.to_string()))? {
            let path = file.map_err(|error| Refusal::new(&directory, name, error.to_string()))?.path();
            if path.extension().is_some_and(|extension| extension == "json") {
                if name == "summaries" {
                    let summary = crate::read_summary_with(files, &path)?;
                    if summary.suite == "parity-change" {
                        crate::parity::change::verify_with(files, repository, &summary)
                            .map_err(|reason| Refusal::new(&path, "change", reason.detail))?;
                    }
                    if let Some(parity) = &summary.parity {
                        crate::parity::verify(&summary, &parity.smith_commit)
                            .map_err(|reason| Refusal::new(&path, "parity", reason.detail))?;
                    }
                } else {
                    crate::read_baseline_with(files, &path)?;
                }
                *count += 1;
            }
        }
    }
    Ok(ManifestCounts { tasks: tasks.len(), suites, configurations, summaries, baselines })
}

pub(crate) fn find_manifests(files: &dyn Files, directory: &Path, manifests: &mut Vec<PathBuf>) -> Result<(), Refusal> {
    let entries = files.read_dir(directory).map_err(|error| Refusal::new(directory, "tasks", error.to_string()))?;
    for entry in entries {
        let entry = entry.map_err(|error| Refusal::new(directory, "tasks", error.to_string()))?;
        let path = entry.path();
        let kind = entry.file_type().map_err(|error| Refusal::new(&path, "tasks", error.to_string()))?;
        if kind == FileKind::Link {
            return Err(Refusal::new(&path, "tasks", "symlinks are not frozen task inputs"));
        }
        if kind == FileKind::Directory {
            // Hidden graders and solutions are never task catalogues.
            if !matches!(path.file_name().and_then(std::ffi::OsStr::to_str), Some("seed" | "grader" | "reference")) {
                find_manifests(files, &path, manifests)?;
            }
        } else if path.file_name().is_some_and(|name| name == "task.toml") {
            manifests.push(path);
        }
    }
    Ok(())
}

/// Verify one task's frozen inputs and return its parsed specification.
pub fn check_task(file: &Path, packages: &Packages) -> Result<Task, Refusal> {
    check_task_with(&Native, file, packages)
}

/// Verify a task document, its guards and frozen seed on the supplied filesystem.
pub fn check_task_with(files: &dyn Files, file: &Path, packages: &Packages) -> Result<Task, Refusal> {
    check_task_inputs(files, file, read_task_with(files, file)?, packages, |path| seed_digest_with(files, path))
}

pub(crate) fn check_task_inputs(
    files: &dyn Files,
    file: &Path,
    task: Task,
    packages: &Packages,
    digest_seed: impl FnOnce(&Path) -> Result<String, Refusal>,
) -> Result<Task, Refusal> {
    if !valid_name(&task.id) {
        return Err(Refusal::new(file, "id", "expected a nonempty lowercase task name"));
    }
    if task.version == 0 || task.deadline_seconds == 0 || task.repetitions == Some(0) {
        return Err(Refusal::new(file, "version/deadline_seconds/repetitions", "counts must be positive"));
    }
    check_prompt(file, "prompt", &task.prompt)?;
    person(file, "person", &task.person)?;
    check_budget(file, "budget", &task.budget)?;
    if let Some(path) = &task.working_directory {
        check_path(file, "working_directory", path)?;
    }
    for path in &task.protected {
        check_path(file, "protected", path)?;
    }
    check_outcomes(file, "outcome", &task.outcome)?;
    event_checks(file, "event", &task.event, &task.smith, None)?;
    if task.deciding.is_empty() {
        return Err(Refusal::new(file, "deciding", "task requires deciding checks"));
    }
    deciding(file, "deciding", &task.deciding, &task.outcome, &task.event)?;
    for (index, grade) in task.grade.iter().enumerate() {
        if grade.command.is_empty() || grade.deadline_seconds == 0 || grade.max_output_bytes == 0 {
            return Err(Refusal::new(
                file,
                &format!("grade[{index}]"),
                "command, deadline and log bound must be nonempty",
            ));
        }
    }
    for (index, command) in task.setup.iter().enumerate() {
        if command.is_empty() {
            return Err(Refusal::new(file, &format!("setup[{index}]"), "command must be nonempty"));
        }
    }
    let mut variants = BTreeSet::new();
    for (index, variant) in task.variant.iter().enumerate() {
        let key = format!("variant[{index}]");
        if !valid_name(&variant.name) || !variants.insert(&variant.name) {
            return Err(Refusal::new(file, &format!("{key}.name"), "expected a unique lowercase variant name"));
        }
        if let Some(prompt) = &variant.prompt {
            check_prompt(file, &format!("{key}.prompt"), prompt)?;
        }
        person(file, &format!("{key}.person"), variant.person.as_deref().unwrap_or_default())?;
        if let Some(budget) = &variant.budget {
            check_budget(file, &format!("{key}.budget"), budget)?;
        }
        check_outcomes(file, &format!("{key}.outcome"), &variant.outcome)?;
        event_checks(file, &format!("{key}.event"), &variant.event, &task.smith, Some(&variant.smith))?;
        let outcomes = if variant.replace_checks {
            variant.outcome.clone()
        } else {
            task.outcome.iter().chain(&variant.outcome).cloned().collect::<Vec<_>>()
        };
        let events = if variant.replace_checks {
            variant.event.clone()
        } else {
            task.event.iter().chain(&variant.event).cloned().collect::<Vec<_>>()
        };
        deciding(file, &format!("{key}.deciding"), &variant.deciding, &outcomes, &events)?;
    }
    match task.kind {
        Kind::Probe => {}
        Kind::Fixture | Kind::Repository => {
            comparison_limits(files, file, &task)?;
            if task.grade.is_empty() {
                return Err(Refusal::new(file, "grade", "graded task requires a grader"));
            }
        }
    }
    calibration(file, "calibration", &task)?;
    for (index, variant) in task.variant.iter().enumerate() {
        let selected =
            task.with_variant(&variant.name).map_err(|reason| Refusal::new(file, "variant", reason.detail))?;
        calibration(file, &format!("variant[{index}].calibration"), &selected)?;
    }
    for (index, guard) in task.guards.iter().enumerate() {
        if !packages.contains(guard) {
            return Err(Refusal::new(
                file,
                &format!("guards[{index}]"),
                format!("guarded package does not exist: {guard}"),
            ));
        }
    }
    if !valid_digest(&task.seed_sha256) {
        return Err(Refusal::new(file, "seed_sha256", "expected 64 lowercase hexadecimal digits"));
    }
    let directory = file.parent().ok_or_else(|| Refusal::new(file, "seed", "task needs a directory"))?;
    let observed = digest_seed(&directory.join("seed"))?;
    if observed != task.seed_sha256 {
        return Err(Refusal::new(
            file,
            "seed_sha256",
            format!("seed digest differs: expected {}, observed {observed}", task.seed_sha256),
        ));
    }
    Ok(task)
}

fn comparison_limits(files: &dyn Files, file: &Path, task: &Task) -> Result<(), Refusal> {
    if task.deadline_seconds >= RUN_DEFAULT_SECONDS {
        return Err(Refusal::new(
            file,
            "deadline_seconds",
            "comparison deadline must be below the run default of 3600 seconds",
        ));
    }
    let document: toml::Table = crate::formats::read_document_with(files, file)?;
    if document.contains_key("budget") {
        return Err(Refusal::new(file, "budget", "comparison task must not name a budget"));
    }
    for (index, variant) in task.variant.iter().enumerate() {
        if variant.budget.is_some() {
            return Err(Refusal::new(
                file,
                &format!("variant[{index}].budget"),
                "comparison task must not name a budget",
            ));
        }
    }
    Ok(())
}

pub(crate) fn calibration(file: &Path, key: &str, task: &Task) -> Result<(), Refusal> {
    let Some(block) = &task.calibration else { return Ok(()) };
    let ids: BTreeSet<_> = block.passes.iter().chain(&block.deviations).collect();
    if block.passes.len() < 10
        || !(10..=12).contains(&block.attempts)
        || ids.len() != block.attempts as usize
        || block.passes.len() + block.deviations.len() != ids.len()
        || ids.iter().any(|id| id.is_empty())
        || block.binary.is_empty()
        || block.date.is_empty()
        || !block.summary.starts_with("summaries/")
        || block.control.is_empty()
        || (block.control.starts_with("none: ") && !block.failed_before.is_empty())
        || (!block.control.starts_with("none: ") && block.failed_before.is_empty())
        || block.failed_before.iter().any(String::is_empty)
        || [&block.binary_sha256, &block.prompt_sha256, &block.seed_sha256, &block.checks_sha256]
            .iter()
            .any(|digest| !valid_digest(digest))
    {
        return Err(Refusal::new(
            file,
            key,
            "requires ten distinct passes within twelve, deviations only, binary and control evidence, and input digests",
        ));
    }
    if !task.calibrated().map_err(|reason| Refusal::new(file, key, reason.detail))? {
        eprintln!("{}: {key}: input digests differ; gates nothing", file.display());
    }
    Ok(())
}

fn person(file: &Path, key: &str, cues: &[crate::agent::Cue]) -> Result<(), Refusal> {
    if cues.len() > 63 {
        return Err(Refusal::new(file, key, "at most 63 later person lines are allowed"));
    }
    for (index, cue) in cues.iter().enumerate() {
        let key = format!("{key}[{index}]");
        let bytes = cue.text.as_bytes();
        if bytes.is_empty()
            || bytes.len() > 4088
            || !bytes.ends_with(b"\n")
            || bytes[..bytes.len() - 1].contains(&b'\n')
        {
            return Err(Refusal::new(
                file,
                &key,
                "person text must be one line ending in a newline, at most 4,088 bytes",
            ));
        }
        match &cue.when {
            crate::agent::Trigger::Start => {
                return Err(Refusal::new(file, &key, "a later person line cannot use start"));
            }
            crate::agent::Trigger::Answer => {}
            crate::agent::Trigger::ToolCall { tool } => {
                if !["read", "list", "search", "write", "edit", "shell", "wait", "sub_agent", "deliver", "finish"]
                    .contains(&tool.as_str())
                {
                    return Err(Refusal::new(file, &key, "person cue names a tool smith does not offer"));
                }
            }
        }
    }
    Ok(())
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn valid_digest(value: &str) -> bool {
    crate::formats::lowercase_hex(value, 64)
}

fn check_prompt(file: &Path, key: &str, prompt: &str) -> Result<(), Refusal> {
    let Some(paragraph) = prompt.strip_suffix('\n') else {
        return Err(Refusal::new(file, key, "whole prompt must end in a newline"));
    };
    if paragraph.trim().is_empty() || paragraph.contains(['\n', '\r', '\0']) || prompt.len() >= 4088 {
        return Err(Refusal::new(file, key, "expected one nonempty paragraph under 4,088 bytes"));
    }
    Ok(())
}

fn check_budget(file: &Path, key: &str, budget: &crate::Budget) -> Result<(), Refusal> {
    if budget.turns == Some(0)
        || budget.seconds == Some(0)
        || budget.spend.is_some_and(|spend| !spend.is_finite() || spend <= 0.0)
    {
        return Err(Refusal::new(file, key, "budget quantities must be finite and positive"));
    }
    Ok(())
}

pub(crate) fn check_path(file: &Path, key: &str, path: &Path) -> Result<(), Refusal> {
    if path.as_os_str().is_empty() || path.components().any(|part| !matches!(part, Component::Normal(_))) {
        return Err(Refusal::new(file, key, "expected a relative workspace path without traversal"));
    }
    Ok(())
}

fn check_outcomes(file: &Path, key: &str, outcomes: &[OutcomeCheck]) -> Result<(), Refusal> {
    for (index, outcome) in outcomes.iter().enumerate() {
        let key = format!("{key}[{index}]");
        let path = match outcome {
            OutcomeCheck::FileContent { path, content: _ }
            | OutcomeCheck::FileSize { path, .. }
            | OutcomeCheck::Absent { path }
            | OutcomeCheck::Pattern { path, pattern: _ }
            | OutcomeCheck::Protected { path } => path,
            OutcomeCheck::End { end } => {
                if !["completed", "failed", "budget", "refused", "timeout", "harness-error"].contains(&end.as_str()) {
                    return Err(Refusal::new(file, &format!("{key}.end"), "unknown terminal classification"));
                }
                continue;
            }
            OutcomeCheck::LastLine { pattern } | OutcomeCheck::Answer { pattern } => {
                regex::Regex::new(pattern)
                    .map_err(|error| Refusal::new(file, &format!("{key}.pattern"), error.to_string()))?;
                continue;
            }
            OutcomeCheck::ExitCode { .. } | OutcomeCheck::CredentialRefresh => continue,
            OutcomeCheck::FileDigest { path, sha256 } => {
                if !valid_digest(sha256) {
                    return Err(Refusal::new(
                        file,
                        &format!("{key}.sha256"),
                        "expected 64 lowercase hexadecimal digits",
                    ));
                }
                path
            }
        };
        check_path(file, &format!("{key}.path"), path)?;
    }
    Ok(())
}

fn deciding(
    file: &Path,
    key: &str,
    names: &[String],
    outcomes: &[OutcomeCheck],
    events: &[crate::EventCheck],
) -> Result<(), Refusal> {
    let mut allowed = outcomes.iter().map(outcome_name).collect::<BTreeSet<_>>();
    allowed.extend(events.iter().map(|event| event.name().to_owned()));
    allowed.extend(
        [
            "end",
            "grade",
            "tree-ended",
            "protected-unchanged",
            "nothing-outside",
            "benchmark-unread",
            "stream-whole",
            "exit-agrees",
            "nothing-lost",
            "teardown",
            "paired",
            "message-terminals",
            "spend-sums",
            "no-limit-failure",
            "headroom/request-bytes",
            "headroom/prompt-tokens",
            "headroom/first-byte",
            "headroom/largest-gap",
            "headroom/turns",
            "headroom/spend",
            "headroom/peak-rss",
        ]
        .into_iter()
        .map(str::to_owned),
    );
    let mut seen = BTreeSet::new();
    for (index, name) in names.iter().enumerate() {
        if !allowed.contains(name) || !seen.insert(name) {
            return Err(Refusal::new(
                file,
                &format!("{key}[{index}]"),
                "expected a unique check declared by this task or a known passive check",
            ));
        }
    }
    Ok(())
}

fn outcome_name(check: &OutcomeCheck) -> String {
    match check {
        OutcomeCheck::FileContent { path, .. } => format!("file-content:{}", path.display()),
        OutcomeCheck::FileDigest { path, .. } => format!("file-digest:{}", path.display()),
        OutcomeCheck::FileSize { path, .. } => format!("file-size:{}", path.display()),
        OutcomeCheck::Absent { path } => format!("absent:{}", path.display()),
        OutcomeCheck::Pattern { path, .. } => format!("pattern:{}", path.display()),
        OutcomeCheck::Protected { path } => format!("protected:{}", path.display()),
        OutcomeCheck::End { .. } => "end".into(),
        OutcomeCheck::ExitCode { .. } => "exit-code".into(),
        OutcomeCheck::LastLine { .. } => "last-line".into(),
        OutcomeCheck::Answer { .. } => "answer".into(),
        OutcomeCheck::CredentialRefresh => "credential-refresh".into(),
    }
}

fn declared_file_bytes(
    smith: &std::collections::BTreeMap<String, toml::Value>,
    override_value: Option<&toml::Value>,
) -> Option<u64> {
    override_value
        .or_else(|| smith.get("deployment.file_bytes"))
        .and_then(toml::Value::as_integer)
        .and_then(|value| u64::try_from(value).ok())
}

fn declared_tool_payload(
    smith: &std::collections::BTreeMap<String, toml::Value>,
    override_value: Option<&toml::Value>,
) -> Option<u64> {
    override_value
        .or_else(|| smith.get("deployment.tool_payload"))
        .and_then(toml::Value::as_integer)
        .and_then(|value| u64::try_from(value).ok())
}

fn event_checks(
    file: &Path,
    key: &str,
    checks: &[crate::EventCheck],
    smith: &std::collections::BTreeMap<String, toml::Value>,
    overrides: Option<&std::collections::BTreeMap<String, toml::Value>>,
) -> Result<(), Refusal> {
    events::checks(
        file,
        key,
        checks,
        declared_file_bytes(smith, overrides.and_then(|values| values.get("deployment.file_bytes"))),
        declared_tool_payload(smith, overrides.and_then(|values| values.get("deployment.tool_payload"))),
    )
}
