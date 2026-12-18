//! Serial prepared suite dispatch; every attempt gets a fresh harness process.
//! An adapter owns request preparation, not this dispatcher. The shared kit owns
//! the child tree and the suite wall bound (../../docs/design/benchmarks/README.md, section 5.3, and ../../docs/design/benchmarks/isolation.md, section 1).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::Path;

use skein_lib::Duration;
use skein_shell::Clock;
use skein_world::end_to_end::Command;

use crate::guard::Guard;
use crate::isolate::Machine;
use crate::process::{Bounds, Capture, ProcessResult, execute};
use crate::run::{Request, read_prepared};
use crate::{AttemptResult, Design, End, Fault, Input, Measure, ScopeKind, Suite, bound, input, mismatch, refuse_if};

mod credentials;
mod dispatch;

use dispatch::DispatchFiles;

pub(crate) mod testing {
    pub use super::credentials::testing::run;
    pub use super::dispatch::{DispatchFiles, dispatch_result};
}

pub(crate) fn validate_credentials(task: &crate::Task) -> Result<(), Fault> {
    credentials::validate(task)
}

/// A completed dispatch retains all results, including setup refusals.
#[derive(Debug)]
pub struct Batch {
    pub results: Vec<AttemptResult>,
    pub incomplete: bool,
    pub probes: BTreeMap<String, crate::ProbeVerdict>,
}

fn requests(directory: &Path) -> Result<Vec<Request>, Fault> {
    let mut paths = fs::read_dir(directory)?.collect::<Result<Vec<_>, _>>()?;
    paths.sort_by_key(fs::DirEntry::file_name);
    paths.into_iter().map(|entry| read_prepared(&entry.path())).collect()
}

pub(crate) fn ordered(suite: &Suite, requests: Vec<Request>, seed: u64) -> Result<Vec<Request>, Fault> {
    order(suite, requests, seed, false)
}

fn order(suite: &Suite, requests: Vec<Request>, seed: u64, logical: bool) -> Result<Vec<Request>, Fault> {
    let mut groups: BTreeMap<String, BTreeMap<String, Vec<Request>>> = BTreeMap::new();
    let mut ids = BTreeSet::new();
    let run = requests.first().map(|request| request.identity.run.clone());
    for request in requests {
        refuse_if(Some(&request.identity.run) != run.as_ref(), Input, "prepared attempts must belong to one run")?;
        if !ids.insert((request.identity.run.clone(), request.identity.attempt.clone())) {
            return Err(input("prepared attempts must have unique run/attempt ids"));
        }
        groups
            .entry(request.identity.task.clone())
            .or_default()
            .entry(request.identity.arm.clone())
            .or_default()
            .push(request);
    }
    let mut ordered = Vec::new();
    for (name, arms) in groups {
        let mut arms: Vec<_> = arms.into_values().collect();
        for attempts in &mut arms {
            attempts.sort_by(|left, right| left.identity.attempt.cmp(&right.identity.attempt));
        }
        let authored = crate::read_task(&arms[0][0].task)?.repetitions;
        let repetitions = suite.task_repetitions(&name, authored, logical)?;
        if arms.iter().any(|attempts| attempts.len() != usize::try_from(repetitions).expect("u32 fits usize")) {
            return Err(input("each prepared task/arm must supply its declared repetition count"));
        }
        let order = match suite.design {
            Design::Single => (0..repetitions).map(|_| (0..arms.len()).collect()).collect(),
            Design::Interleaved => crate::interleave(arms.len(), repetitions, seed),
        };
        for (repetition, block) in order.into_iter().enumerate() {
            for arm in block {
                ordered.push(arms[arm][repetition].clone());
            }
        }
    }
    refuse_if(ordered.is_empty(), Input, "prepared suite has no requests")?;
    Ok(ordered)
}

/// Append settings after the task's settings and before its positional input.
pub(crate) fn settings_arguments(arguments: &mut Vec<std::ffi::OsString>, overrides: &[String]) {
    let end =
        if arguments.last().is_some_and(|argument| argument == "-") { arguments.len() - 1 } else { arguments.len() };
    arguments.splice(end..end, overrides.iter().map(Into::into));
}

fn observed_checks(result: &AttemptResult, names: &[&str]) -> bool {
    names.iter().all(|name| {
        result.outcome.deciding.iter().any(|deciding| deciding == *name)
            && result
                .outcome
                .checks
                .iter()
                .any(|check| check.check == *name && check.passed == Measure::Observed { value: true })
    })
}

/// A task's expected refused end passes only with every deciding check observed true.
pub(crate) fn expected_refusal(result: &AttemptResult) -> bool {
    matches!(result.outcome.end, End::Refused { .. }) && crate::judge(result) == crate::Judgment::Pass
}

/// A selected startup refusal passes every check of its empty-run story.
pub(crate) fn expected_startup_refusal(result: &AttemptResult) -> bool {
    expected_refusal(result) && observed_checks(result, &["no-run", "end", "exit-code", "last-line", "tree-ended"])
}

fn observed_no_request(result: &AttemptResult) -> bool {
    observed_checks(result, &["no-request", "stream-whole"]) || expected_startup_refusal(result)
}

fn rejected_before_output(result: &AttemptResult) -> bool {
    matches!(result.counts.provider_attempts, Measure::Observed { value } if value > 0)
        && result.health.passive_checks.iter().any(|check| {
            check.check == "provider-rejected-before-output" && check.passed == Measure::Observed { value: true }
        })
}

fn known_tokens(result: &AttemptResult) -> Option<u64> {
    let total = result.tokens.iter().find(|record| record.role == ScopeKind::Total)?;
    // Cache write is already within fresh input; reasoning is within output.
    let mut used = 0_u64;
    for count in [&total.usage.fresh, &total.usage.cache_read, &total.usage.output] {
        used = used.checked_add(crate::tokens::reported(count)?)?;
    }
    Some(used)
}

fn configuration_matches(pin: &crate::PinnedConfiguration, request: &Request) -> Result<bool, Fault> {
    if pin.pin.agent != request.identity.agent
        || pin.pin.provider != request.identity.provider
        || pin.sha256 != request.identity.configuration_sha256
    {
        return Ok(false);
    }
    match pin.pin.agent {
        crate::Agent::Smith if pin.pin.version == "built-arm" => {
            let build = crate::arm::read_build(&request.program)?;
            Ok(build.arm.commit == request.identity.agent_version && build.arm.sha256 == request.identity.binary_sha256)
        }
        crate::Agent::Smith | crate::Agent::Codex | crate::Agent::ClaudeCode => {
            Ok(pin.pin.version == request.identity.agent_version)
        }
    }
}

fn selected_configuration_matches(
    agents: &[crate::SuiteAgent],
    pins: &[crate::PinnedConfiguration],
    request: &Request,
) -> Result<bool, Fault> {
    let mut matched = false;
    for (agent, pin) in agents.iter().zip(pins) {
        if agent.tasks.is_empty() || agent.tasks.contains(&request.identity.task) {
            matched |= configuration_matches(pin, request)?;
        }
    }
    Ok(matched)
}

fn allowed_agents(suite: &Suite) -> Vec<crate::SuiteAgent> {
    let mut allowed = suite.agents.clone();
    for arm in &suite.arms {
        match arm {
            crate::Arm::Agent { agent, provider, config, .. } => {
                allowed.push(crate::SuiteAgent {
                    agent: *agent,
                    provider: *provider,
                    config: config.clone(),
                    tasks: Vec::new(),
                });
            }
            crate::Arm::Binary { .. } | crate::Arm::Override { .. } => {}
        }
    }
    allowed
}

fn check_override(suite: &Suite, request: &Request) -> Result<(), Fault> {
    if !suite.arms.is_empty() && matches!(suite.arms[0], crate::Arm::Override { .. }) {
        let fields = suite
            .arms
            .iter()
            .find_map(|arm| match arm {
                crate::Arm::Override { name, smith } if name == &request.identity.arm => Some(smith),
                crate::Arm::Binary { .. } | crate::Arm::Override { .. } | crate::Arm::Agent { .. } => None,
            })
            .ok_or_else(|| input("prepared request names an undeclared override arm"))?;
        if request.arguments != crate::suite::override_arguments(fields) {
            return Err(input("prepared override settings differ from the suite"));
        }
    }
    Ok(())
}

fn check_requests(
    root: &Path,
    packages: &crate::Packages,
    suite_file: &Path,
    suite: &Suite,
    requests: &[Request],
) -> Result<(), Fault> {
    let catalogue = crate::catalogue(&root.join("tasks"), packages)?;
    let models = crate::read_model_tiers(&root.join("agents/models.toml"))?;
    let selected = crate::validate_suite(suite_file, suite, &catalogue, &root.join("agents"), &models)?;
    let asked: Vec<String> = requests
        .iter()
        .map(|request| &request.identity.task)
        .filter(|name| !selected.contains(name))
        .cloned()
        .collect();
    let selected = crate::include(suite_file, suite, &selected, &asked)?;
    let selected =
        if suite.name == "smoke" { crate::probe::gating::smoke_tasks(&catalogue, &selected)? } else { selected };
    let allowed = allowed_agents(suite);
    let mut pins = Vec::new();
    for agent in &allowed {
        let path = root.join("agents").join(agent.agent.directory()).join(format!("{}.pin.toml", agent.config));
        pins.push(crate::read_configuration(&path)?);
    }
    for request in requests {
        refuse_if(!selected.contains(&request.identity.task), Input, "prepared request is not a selected suite task")?;
        check_override(suite, request)?;
        let entry = catalogue
            .iter()
            .find(|entry| {
                request.identity.task == entry.name || request.identity.task.starts_with(&format!("{}/", entry.name))
            })
            .ok_or_else(|| input("prepared task is not in the catalogue"))?;
        if request.task.canonicalize()? != entry.manifest.canonicalize()? {
            return Err(input("prepared request names a different task manifest"));
        }
        if !selected_configuration_matches(&allowed, &pins, request)? {
            return Err(mismatch("prepared agent configuration differs from the suite's pins"));
        }
        let model = models.lookup(&root.join("agents/models.toml"), &suite.tier, request.identity.provider)?;
        let task = if request.identity.task == entry.name {
            entry.task.clone()
        } else {
            let variant = request
                .identity
                .task
                .strip_prefix(&format!("{}/", entry.name))
                .ok_or_else(|| mismatch("task variant identity differs"))?;
            entry.task.with_variant(variant)?
        };
        let expected_model = task.requested_model(
            request.identity.agent,
            model.model.as_deref().ok_or_else(|| input("suite tier has no model"))?,
        )?;
        if expected_model != request.identity.model.requested_model
            || task.effort.as_ref().or(model.effort.as_ref()) != Some(&request.identity.model.requested_effort)
        {
            return Err(mismatch("prepared model/effort differs from the suite's tier"));
        }
    }
    for task in &selected {
        for agent in &suite.agents {
            if !agent.tasks.is_empty() && !agent.tasks.contains(task) {
                continue;
            }
            let pin = pins
                .iter()
                .find(|pin| {
                    pin.pin.agent == agent.agent && pin.pin.provider == agent.provider && pin.pin.name == agent.config
                })
                .expect("validated base pin");
            if !requests.iter().any(|request| {
                request.identity.task == *task
                    && request.identity.agent == agent.agent
                    && request.identity.provider == agent.provider
                    && request.identity.configuration_sha256 == pin.sha256
            }) {
                return Err(input("prepared requests omit a selected task/configuration"));
            }
        }
        if suite.change {
            for name in ["change", "parent"] {
                if !requests.iter().any(|request| request.identity.task == *task && request.identity.arm == name) {
                    return Err(input("prepared requests omit a change suite arm"));
                }
            }
        }
        for arm in &suite.arms {
            let name = match arm {
                crate::Arm::Binary { name, .. }
                | crate::Arm::Override { name, .. }
                | crate::Arm::Agent { name, .. } => name,
            };
            if !requests.iter().any(|request| request.identity.task == *task && request.identity.arm == *name) {
                return Err(input("prepared requests omit a selected comparison arm"));
            }
        }
    }
    Ok(())
}

struct Dispatcher<'a> {
    guard: &'a Guard,
    machine: &'a Machine,
    state: &'a Path,
    executable: &'a Path,
    repository: &'a Path,
}

impl Dispatcher<'_> {
    fn command(&self, request: &Request) -> Result<(Command, bool), Fault> {
        let Self { guard, machine, state, executable, repository } = *self;
        let root = state.join("requests");
        crate::run::private_parent(guard, &root)?;
        let name = format!("{}-{}.request", request.identity.run, request.identity.attempt);
        // scratch_root validates ids before either the request or agent can write.
        let scratch = crate::run::scratch_root(state, request)?;
        let existed = scratch.exists();
        let document = serde_json::to_vec_pretty(request)?;
        crate::grade::archive(guard, &root, &name, &document)?;
        let home = std::env::var_os("HOME").ok_or_else(|| input("suite requires the user's directory choices"))?;
        let mut environment = vec![
            ("HOME".into(), home),
            ("PATH".into(), machine.path.clone()),
            ("XDG_STATE_HOME".into(), state.parent().ok_or_else(|| input("state needs a parent"))?.as_os_str().into()),
        ];
        for name in ["XDG_CONFIG_HOME", "CODEX_HOME", "CLAUDE_CONFIG_DIR", "RUSTUP_HOME"] {
            if let Some(value) = std::env::var_os(name) {
                environment.push((name.into(), value));
            }
        }
        Ok((
            Command {
                program: executable.to_path_buf(),
                arguments: vec![
                    "attempt".into(),
                    root.join(&name).into_os_string(),
                    "--repository".into(),
                    repository.as_os_str().into(),
                ],
                environment,
                directory: state.to_path_buf(),
            },
            existed,
        ))
    }
}

struct NativeDispatchFiles<'a>(&'a Guard);

impl DispatchFiles for NativeDispatchFiles<'_> {
    fn read_result(&self, file: &Path) -> Result<AttemptResult, Fault> {
        crate::read_result(file)
    }

    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn snapshot(&mut self, directory: &Path) -> Result<crate::grade::Snapshot, Fault> {
        crate::run::private_parent(self.0, directory)?;
        crate::grade::snapshot_all(directory)
    }

    fn archive(&mut self, directory: &Path, name: &str, bytes: &[u8]) -> Result<crate::Artifact, Fault> {
        crate::grade::archive(self.0, directory, name, bytes)
    }

    fn remove_scratch(&mut self, path: &Path) -> Result<(), Fault> {
        let path = self.0.write_path(path)?;
        fs::remove_dir_all(path).map_err(Fault::from)
    }

    fn replace_result(&mut self, file: &Path, result: &AttemptResult) -> Result<(), Fault> {
        let path = self.0.write_path(file)?;
        fs::write(path, crate::render_result(result)?).map_err(Fault::from)
    }
}

fn dispatch_result(
    guard: &Guard,
    state: &Path,
    request: &Request,
    process: &ProcessResult,
    existed: bool,
) -> Result<AttemptResult, Fault> {
    dispatch::dispatch_result(&mut NativeDispatchFiles(guard), state, request, process, existed)
}

impl Dispatcher<'_> {
    fn dispatch(&self, clock: &Clock, request: &Request, remaining: u64) -> Result<AttemptResult, Fault> {
        let (command, existed) = self.command(request)?;
        let process = execute(
            clock,
            command,
            Box::new([]),
            Capture::Raw,
            Bounds {
                hard: Duration::from_nanos(remaining),
                teardown: Duration::ZERO,
                grace: Duration::from_millis(request.grace_ms),
                settlement: Duration::from_millis(request.settlement_ms),
                stdout: request.max_stdout_bytes,
                stderr: request.max_stderr_bytes,
                force_walk: request.force_walk,
            },
        )?;
        dispatch_result(self.guard, self.state, request, &process, existed)
    }
}

/// Dispatch adapter-prepared requests under the suite's aggregate wall budget.
/// Requests are immutable JSON documents; agent adapters add them when ready.
pub fn run(repository: &Path, suite_file: &Path, prepared_directory: &Path, seed: u64) -> Result<Batch, Fault> {
    let suite = crate::read_suite(suite_file)?;
    run_suite(repository, suite_file, &suite, prepared_directory, seed, false, None)
}

/// Run one authored probe with explicit repetitions, retaining the common suite supervisor.
pub fn run_probe(
    repository: &Path,
    suite_file: &Path,
    prepared_directory: &Path,
    seed: u64,
    probe: &str,
    repetitions: u32,
) -> Result<Batch, Fault> {
    let suite = probe_suite(suite_file, probe, repetitions)?;
    run_suite(repository, suite_file, &suite, prepared_directory, seed, true, None)
}

/// Dispatch calibration with the common aggregate budgets and stop at enough passes or impossibility.
pub fn run_calibration(
    repository: &Path,
    suite_file: &Path,
    prepared_directory: &Path,
    seed: u64,
    probe: &str,
    required: u32,
    ceiling: u32,
) -> Result<Batch, Fault> {
    let mut suite = probe_suite(suite_file, probe, ceiling)?;
    suite.rerun_failed = 0;
    run_suite(repository, suite_file, &suite, prepared_directory, seed, true, Some((required, ceiling)))
}

fn probe_suite(suite_file: &Path, probe: &str, repetitions: u32) -> Result<Suite, Fault> {
    if !probe.starts_with("probes/") || repetitions == 0 {
        return Err(input("probe dispatch requires a probe selector and positive repetitions"));
    }
    let mut suite = crate::read_suite(suite_file)?;
    suite.agents.retain(|agent| agent.tasks.is_empty() || agent.tasks.iter().any(|name| name == probe));
    for agent in &mut suite.agents {
        agent.tasks = vec![probe.into()];
    }
    suite.tasks = vec![probe.into()];
    suite.select.clear();
    suite.repetitions = repetitions;
    Ok(suite)
}

pub(crate) fn probe_requests(
    repository: &Path,
    suite_file: &Path,
    prepared_directory: &Path,
    seed: u64,
    probe: &str,
    repetitions: u32,
) -> Result<Vec<Request>, Fault> {
    let suite = probe_suite(suite_file, probe, repetitions)?;
    let requests = requests(prepared_directory)?;
    check_requests(&repository.join("benchmarks"), &crate::Packages::read(repository)?, suite_file, &suite, &requests)?;
    order(&suite, requests, seed, true)
}

fn dispatch_order(
    suite: &Suite,
    requests: Vec<Request>,
    seed: u64,
    logical: bool,
) -> Result<(VecDeque<Request>, usize), Fault> {
    let ordered = if logical { order(suite, requests, seed, true)? } else { ordered(suite, requests, seed)? };
    let physical = ordered.first().map_or(Ok(1), |request| {
        if credentials::selected(request) {
            return Ok(2);
        }
        crate::read_task(&request.task)
            .map(|task| usize::try_from(task.repetitions.unwrap_or(1)).expect("u32 fits usize"))
            .map_err(Fault::from)
    })?;
    let mut requests: VecDeque<_> = ordered.into();
    if requests.iter().any(|request| {
        credentials::selected(request)
            && requests
                .iter()
                .any(|candidate| candidate.identity.attempt == format!("{}-peer", request.identity.attempt))
    }) {
        return Err(input("prepared attempt ids collide with the reserved credentials peer"));
    }
    if requests.iter().any(|request| {
        requests.iter().any(|candidate| {
            candidate.identity.run == request.identity.run
                && candidate.identity.attempt == format!("{}-rerun", request.identity.attempt)
        })
    }) {
        return Err(input("prepared attempt ids collide with the reserved failure rerun"));
    }
    let disk = requests
        .iter()
        .try_fold(0_u64, |sum, request| {
            let multiplier = if credentials::selected(request) { 2 } else { 1 };
            sum.checked_add(request.disk_estimate_bytes.checked_mul(multiplier)?)
        })
        .and_then(|bytes| bytes.checked_mul(u64::from(suite.rerun_failed) + 1))
        .ok_or_else(|| bound("suite disk estimate overflow"))?;
    if let Some(first) = requests.front_mut() {
        first.disk_estimate_bytes = disk;
    }
    Ok((requests, physical))
}

fn run_suite(
    repository: &Path,
    suite_file: &Path,
    suite: &Suite,
    prepared_directory: &Path,
    seed: u64,
    logical: bool,
    calibration: Option<(u32, u32)>,
) -> Result<Batch, Fault> {
    let requests = requests(prepared_directory)?;
    let uncalibrated = crate::probe::gating::suite_tasks(suite, logical, &requests)?;
    check_requests(&repository.join("benchmarks"), &crate::Packages::read(repository)?, suite_file, suite, &requests)?;
    let (mut requests, physical) = dispatch_order(suite, requests, seed, logical)?;
    let guard = Guard::from_environment()?;
    let machine = Machine::from_environment()?;
    let state = crate::arm::state_root(&guard)?;
    let executable = std::env::current_exe()?;
    // Child attempts run in the state directory, not the caller's working directory.
    let repository = std::path::absolute(repository)?;
    let dispatcher = Dispatcher {
        guard: &guard,
        machine: &machine,
        state: &state,
        executable: &executable,
        repository: &repository,
    };
    let clock = Clock::new();
    let deadline = clock
        .now()
        .now
        .checked_add(Duration::from_nanos(
            suite.max_wall_seconds.checked_mul(1_000_000_000).ok_or_else(|| bound("suite deadline overflow"))?,
        ))
        .ok_or_else(|| bound("suite deadline overflow"))?;
    let mut results = Vec::new();
    let mut incomplete = false;
    let mut used = 0_u64;
    let mut probes = BTreeMap::new();
    let mut reruns = BTreeMap::new();
    'attempts: while let Some(request) = requests.pop_front() {
        if let Some((required, ceiling)) = calibration
            && results.len() % physical == 0
        {
            let count = crate::probe::count(&results, required, ceiling);
            if count.calibrated() || !count.reachable() {
                break;
            }
        }
        let remaining = deadline.as_nanos().checked_sub(clock.now().now.as_nanos());
        let Some(remaining) = remaining.filter(|span| *span > 0) else {
            println!("suite max_wall_seconds reached: incomplete");
            incomplete = true;
            break;
        };
        if used >= suite.max_tokens {
            println!("suite max_tokens reached: incomplete");
            incomplete = true;
            break;
        }
        let paired = credentials::selected(&request);
        let settled = if paired {
            credentials::run(&dispatcher, &request, remaining)?
        } else {
            vec![dispatcher.dispatch(&clock, &request, remaining)?]
        };
        let pair_passed =
            settled.iter().try_fold(true, |passed, result| crate::summary::passed(result).map(|next| passed && next));
        for (part, result) in settled.into_iter().enumerate() {
            let deviation = calibration.is_some() && crate::probe::model_deviation(&result);
            incomplete |= !deviation && crate::cache::repetition(&result) == crate::Judgment::Incomplete;
            let key = format!("{}/{}", request.identity.task, request.identity.arm);
            if request.identity.task.starts_with("probes/")
                && !crate::cache::selected(&result)
                && (!paired || part == 0)
            {
                if let Some(passed) = if paired { pair_passed } else { crate::summary::passed(&result) } {
                    if let Some(first) = reruns.remove(&request.identity.attempt) {
                        probes.insert(key, crate::probe_verdict(first, Some(passed)));
                    } else {
                        let verdict = crate::probe_verdict(passed, None);
                        probes.insert(key, verdict);
                        if verdict == crate::ProbeVerdict::Rerun && suite.rerun_failed == 1 {
                            let mut retry = request.clone();
                            retry.identity.attempt.push_str("-rerun");
                            reruns.insert(retry.identity.attempt.clone(), passed);
                            requests.push_front(retry);
                        }
                    }
                } else if !deviation {
                    incomplete = true;
                }
            }
            let tokens = known_tokens(&result);
            let zero_charge = observed_no_request(&result) || rejected_before_output(&result);
            println!("{}", crate::probe::line(&result));
            results.push(result);
            if let Some(count) = tokens {
                used = used.checked_add(count).ok_or_else(|| bound("suite token count overflow"))?;
                incomplete |= used > suite.max_tokens;
            } else if !zero_charge {
                println!("suite token usage unavailable: incomplete");
                incomplete = true;
                break 'attempts;
            }
        }
    }
    cache_verdicts(&results, &mut incomplete, &mut probes);
    Ok(crate::probe::gating::report(Batch { results, incomplete, probes }, &uncalibrated))
}

fn cache_verdicts(
    results: &[AttemptResult],
    incomplete: &mut bool,
    probes: &mut BTreeMap<String, crate::ProbeVerdict>,
) {
    let mut caches: BTreeMap<String, Vec<&AttemptResult>> = BTreeMap::new();
    for result in results {
        if crate::cache::selected(result) {
            caches.entry(format!("{}/{}", result.identity.task, result.identity.arm)).or_default().push(result);
        }
    }
    for (key, group) in caches {
        let verdicts = crate::cache::triplets(&group);
        *incomplete |= verdicts.iter().any(|(verdict, _)| *verdict == crate::Judgment::Incomplete);
        let pass = verdicts.iter().all(|(verdict, _)| *verdict == crate::Judgment::Pass);
        probes.insert(key, if pass { crate::ProbeVerdict::Passed } else { crate::ProbeVerdict::Regression });
    }
}

pub(crate) fn probe_cases(mut value: AttemptResult) {
    value.tokens.clear();
    value.outcome.deciding = vec!["no-request".into(), "stream-whole".into()];
    value.outcome.checks = value
        .outcome
        .deciding
        .iter()
        .map(|name| crate::CheckVerdict {
            check: name.clone(),
            passed: Measure::Observed { value: true },
            evidence: vec![],
        })
        .collect();
    assert!(observed_no_request(&value));
    assert_eq!(known_tokens(&value), None, "NoRequest is evidence, not invented numeric usage");
    value.outcome.checks[1].passed = Measure::unavailable("missing authoritative terminal");
    assert!(!observed_no_request(&value));
    value.outcome.checks[1].passed = Measure::LowerBound { value: true, missing: vec!["loss".into()] };
    assert!(!observed_no_request(&value));
    value.outcome.checks[1].passed = Measure::Observed { value: true };
    value.outcome.deciding.pop();
    assert!(!observed_no_request(&value), "an advisory no-request observation cannot lift a token gap");
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod native_suite_pin_tests;

#[cfg(test)]
mod cache_order_tests;

#[cfg(test)]
mod agent_task_tests;
