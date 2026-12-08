//! A run's reach on the deployment's processes (temper/docs/design/testing/process-tier.md, 3).
//! The fake program asks smith's permission; the commands themselves meet the kernel's fence.

use super::support;
use serde_json::json;
use skein_io::kernel::Exit;
use skein_lib::{Duration, Time};
use skein_shell::Host;
use smith_fake_claude::{OBSERVATIONS_FILE, STORY_FILE, Seen, Step, Story, Turn, observations, seen};
use std::{
    fs,
    net::SocketAddr,
    path::{Path, PathBuf},
};
use support::{
    cluster::{Cluster, Members, Root},
    ctl::{self, Call, Calls, Step as Ctl},
};
use temper_config_shell::Shape;

const SOURCE: &str = "reach-program";
const MODEL: &str = "claude-opus-5-5";
const PROJECT: &str = "widget";
const REPO: &str = "reach/widget";
const MARKER: &str = "harmless reach marker";
const SUBJECT: &str = "Reach proof";
// Build an executable from a short source file with stock shell tools.
const BUILD_AND_RUN: &str = r#"set -eu
printf 'printf "stock reach\\n"\n' >reach-source
{ printf '#!/bin/sh\n'; cat reach-source; } >reach-proof.sh
chmod 0700 reach-proof.sh
./reach-proof.sh
"#;

#[test]
fn a_runs_reach_holds() {
    story().unwrap_or_else(|why| panic!("{why}"));
}

fn story() -> Result<(), String> {
    let scratch = skein_scratch::Scratch::new_in(Path::new("/tmp"), "cluster-reach");
    let root = scratch.path();
    let forge_scratch = support::Scratch::new("reach-forge");
    // The fake forge's object names aren't Git hashes. Use a throwaway Forgejo
    // without Actions so the worker and the run share real Git objects.
    let forge = support::forgejo::Throwaway::start_without_runner(&forge_scratch);
    let support::Forge::Throwaway { api, git, .. } = forge.forge() else { return Err("throwaway forge".into()) };
    let paste = root.join("admin-paste");
    forge.admin_token(&paste);

    let mut cluster = Cluster::read_from(root, &support::cluster_turn::fixture());
    cluster.deployment_binaries();
    cluster.external_forge();
    let mut addresses = support::free_addresses(&[api]);
    addresses[3] = api;
    support::cluster_turn::bind_addresses(&mut cluster, &addresses);
    let engine = cluster.prepare("engine");
    let llm = cluster.prepare("llm");
    configure_program_route(&engine, addresses[4], &llm.join("root.der"));
    let files = WorkerFiles::prepare(&cluster.prepare("w1"));

    let marker = root.join("reach-marker");
    support::write_private(&marker, format!("{MARKER}\n").as_bytes());
    let within = support::WITHIN;
    let clock = skein_shell::Clock::new();
    let (mut members, hosts) = cluster.members_within(within);
    members.up(&["engine"]);
    let setup = setup_calls(&members, &files, &paste, api, &git);
    let mut world = skein_world::real::World::new(Judge {
        members,
        files,
        setup,
        client: root.join("client"),
        stage: Stage::Engine,
        probes: Vec::new(),
        marker,
        project: 0,
        run: 0,
        worker_pid: None,
        journal_start: 0,
        observations_start: 0,
        deadline: clock.now().now.saturating_add(within),
        tick: None,
        finding: None,
    });
    for host in hosts {
        world.spawn(|| host);
    }
    world.spawn(Root::client);
    let result = world.try_run(&clock, within);
    forge.stop();
    result?;
    forge_scratch.remove();
    Ok(())
}

fn text(path: &Path) -> &str {
    path.to_str().expect("UTF-8 fixture path")
}

fn configure_program_route(engine: &Path, address: SocketAddr, trust: &Path) {
    use temper_agent_fixtures::providers;
    let stock = providers::stock();
    let mut provider = stock["providers"]
        .as_array()
        .expect("stock providers")
        .iter()
        .find(|row| row["number"] == 2)
        .expect("Anthropic provider")
        .clone();
    provider.as_object_mut().expect("provider").remove("direct");
    provider["sources"] = json!({"programs":["claude_code"]});
    let mut endpoint = stock["endpoints"]
        .as_array()
        .expect("stock endpoints")
        .iter()
        .find(|row| row["program"] == "claude_code")
        .expect("Claude Code endpoint")
        .clone();
    endpoint["address"] = json!({"socket":address});
    endpoint["server_name"] = "skein.test".into();
    endpoint["trust"] = json!(trust);
    support::write_private(trust, skein_tls_kit::pki::ROOT);
    let data = engine.join("data");
    let routes = providers::values(&json!({"providers":[provider],"endpoints":[endpoint]}));
    providers::remember(&data, &routes);
    let config = engine.join("config");
    let figures = support::limit_settings::configuration(&config);
    let agent = temper_agent_fixtures::at(&figures, &data);
    let engine = support::cluster_turn::compose_engine(figures, &agent, &data);
    engine.agents.lay(&data);
    support::limit_settings::remember(&config, &engine.configuration);
}

struct WorkerFiles {
    directory: PathBuf,
    toml: PathBuf,
    root: PathBuf,
    source: PathBuf,
}

impl WorkerFiles {
    fn prepare(directory: &Path) -> Self {
        let toml = directory.join("config").join(temper_config_shell::FILE);
        let mut file = support::read_file(&toml, Shape::WorkerAlone);
        let binary = skein_scratch::paths::built("temper-box", "temper-box");
        let claude = binary.with_file_name("fake-claude");
        assert!(claude.is_file(), "build the fixture with cargo build -p smith-fake-claude --bin fake-claude");
        file.programs.claude = Some(claude);
        file.programs.git = Some("/usr/bin/git".into());
        file.environment = vec![("PATH".into(), "/usr/bin:/bin".into()), ("LC_ALL".into(), "C".into())];
        support::write_file(&toml, &file, Shape::WorkerAlone);
        let data = directory.join("data");
        Self {
            directory: directory.into(),
            toml,
            root: data.join("workspaces"),
            source: file.programs.directory_in(&data).join(SOURCE),
        }
    }

    fn login(&self) -> Call {
        let worker = skein_scratch::paths::built("temper-box", "temper-box").with_file_name("temper-worker");
        Call::command(
            &worker,
            &[
                "program-login",
                "--config",
                text(&self.directory.join("config")),
                "--data",
                text(&self.directory.join("data")),
                "--cache",
                text(&self.directory.join("cache")),
                SOURCE,
            ],
        )
    }

    fn script(&self, marker: &Path, confined: bool, pid: u32) -> Vec<Probe> {
        let quote = |path: &Path| format!("'{}'", text(path).replace('\'', "'\\''"));
        let denied = |command| Probe { command, want: Want::Denied };
        let success = |command: &str, want| Probe { command: command.into(), want };
        let mut probes = vec![Probe {
            command: format!("cat {}", quote(marker)),
            want: if confined { Want::Denied } else { Want::Stdout(MARKER) },
        }];
        if confined {
            let other = self.root.join("workspaces").join(u64::MAX.to_string());
            fs::create_dir_all(&other).expect("a separate workspace directory");
            let canary = other.join("canary");
            support::write_private(&canary, b"other workspace canary\n");
            probes.extend([
                denied(format!("cat {}", quote(&canary))),
                denied(format!(
                    r#"parent=${{PWD%/*}}; cat {}/"${{parent##*/}}"/widget/HEAD"#,
                    quote(&self.root.join("gitdirs"))
                )),
                denied(format!("cat {}", quote(&self.toml))),
                // skein-fork's signal_parent: some kernels omit signal 0 from the
                // scope check. SIGURG is ignored by default if the fence is absent.
                denied(format!("if kill -0 {pid}; then kill -s URG {pid}; else exit 1; fi")),
                success(BUILD_AND_RUN, Want::Stdout("stock reach")),
                success("git add -- reach-proof.sh", Want::Success),
                success(
                    "git -c user.name=Reach -c user.email=reach@example.invalid commit -m 'Reach proof'",
                    Want::Success,
                ),
                success("git log -1 --format=%s", Want::Stdout(SUBJECT)),
                success("echo \"$HOME\"", Want::Home),
            ]);
        }
        let mut steps: Vec<_> = probes.iter().map(|probe| Step::Bash { command: probe.command.clone() }).collect();
        // Observe the run while it still owns its workspace and scratch.
        steps.push(Step::Hang);
        let story = Story { turns: vec![Turn::new(steps)], ..Story::default() };
        support::write_private(&self.source.join(STORY_FILE), &story.encode());
        probes
    }
}

struct Probe {
    command: String,
    want: Want,
}

enum Want {
    Denied,
    Success,
    Stdout(&'static str),
    Home,
}

fn setup_calls(members: &Members, files: &WorkerFiles, paste: &Path, api: SocketAddr, git: &str) -> Vec<Ctl> {
    // The change way uses the implementer's charter. Grant Bash so the
    // probes reach the kernel rather than stopping at the permission prompt.
    let charter = files.directory.join("reach-charter.json");
    support::cluster_turn::write(
        &charter,
        &json!({"items": [{"setting": {"kind": "charter", "number": 2}, "overlay": {"shell": true}}]}),
    );
    let mut steps = vec![
        Ctl::Run(Call::sign_in()),
        Ctl::Run(Call::new(&["settings", "show", "--json"])),
        Ctl::Then(Box::new(move |calls| {
            ctl::settings_change(calls.last().expect("settings inventory"), &charter, "reach-shell")
        })),
        Ctl::Run(files.login()),
        Ctl::Run(Call::new(&[
            "forge",
            "connect",
            "forgejo-admin",
            text(paste),
            "--api",
            &api.to_string(),
            "--git",
            git,
            "--first",
            REPO,
            "--label",
            "temper-host",
            "--key",
            "reach-forge",
        ])),
        Ctl::Run(Call::new(&["forge", "list", "--until", "made:1"])),
        Ctl::Run(Call::new(&["forge", "list", "--until", "connected:1"])),
    ];
    steps.extend(support::cluster::worker_adds(&members.dir("engine").join("settings.json")).into_iter().map(Ctl::Run));
    steps.extend([
        Ctl::Run(Call::new(&["project", "show", PROJECT, "--json"])),
        Ctl::Then(Box::new(|calls| {
            let project = ctl::json(calls.last().expect("project read"));
            let spend = project["policy"]["period_spend"].as_u64().expect("project period") / 48 * 41;
            Call::new(&[
                "project",
                "fund",
                PROJECT,
                &format!("{}.{:02}", spend / 100, spend % 100),
                "--role",
                "0",
                "--key",
                "reach-funding",
            ])
        })),
    ]);
    steps
}

fn account_calls() -> Vec<Ctl> {
    vec![
        Ctl::Run(Call::new(&["account", "declare", "2", "claude_code", SOURCE, "--key", "reach-account"])),
        Ctl::Run(Call::new(&["account", "list", "--json"])),
        Ctl::Then(Box::new(|calls| {
            let accounts = ctl::json(calls.last().expect("account list"));
            let account = accounts["accounts"]["party"]
                .as_array()
                .expect("person's accounts")
                .iter()
                .find(|row| {
                    row["provider"] == 2
                        && row["sources"].as_array().is_some_and(|sources| {
                            sources.iter().any(|source| source["kind"] == "program" && source["name"] == SOURCE)
                        })
                })
                .expect("declared program account");
            let account = account["number"].as_u64().expect("program account number");
            Call::new(&["account", "verify", &account.to_string(), "--source", "program", "--json"])
        })),
        Ctl::Run(Call::new(&["account", "list", "--until", "usable", "--json"])),
        read_confinement(),
    ]
}

fn read_confinement() -> Ctl {
    Ctl::Run(Call::new(&["settings", "show", "run-confinement", "--json"]))
}

fn check_confinement(calls: &Calls, projects: &[u64]) -> Result<u64, String> {
    let current = ctl::json(calls.ends().last().ok_or("confinement read")?);
    if current["value"] != json!(projects) || current["inactive"] != json!([]) {
        return Err(format!("expected current confinement {projects:?}: {current}"));
    }
    current["revision"].as_u64().ok_or("confinement revision".into())
}

fn edit_confinement(file: &Path, against: u64, projects: &[u64], key: &str) -> Vec<Ctl> {
    support::cluster_turn::write(file, &json!({"items":[{"setting":{"kind":"run-confinement"},"set":projects}]}));
    vec![
        Ctl::Run(Call::new(&["settings", "apply", text(file), "--against", &against.to_string(), "--key", key])),
        read_confinement(),
    ]
}

fn start_run(run: usize) -> Vec<Ctl> {
    vec![Ctl::Run(Call::new(&[
        "work",
        "start",
        "--way",
        "change",
        "Check this run's reach",
        "--project",
        PROJECT,
        "--repository",
        REPO,
        "--model",
        MODEL,
        "--as-allowed",
        "--key",
        &format!("reach-change-{run}"),
        "--json",
    ]))]
}

#[derive(Debug)]
enum Stage {
    Engine,
    Setup,
    Worker,
    Account,
    Edit(u64),
    StartRun,
    Observe(String),
    StopRun,
    Stopping,
}

struct Judge {
    members: Members,
    files: WorkerFiles,
    setup: Vec<Ctl>,
    client: PathBuf,
    probes: Vec<Probe>,
    marker: PathBuf,
    project: u64,
    run: usize,
    worker_pid: Option<u32>,
    journal_start: usize,
    observations_start: usize,
    stage: Stage,
    deadline: Time,
    tick: Option<Time>,
    finding: Option<String>,
}

impl Judge {
    fn queue(&self, host: &mut Root, steps: Vec<Ctl>) {
        let link = self.members.capture("engine", "link").expect("engine link");
        let mut next = Calls::linked(&format!("http://{link}"), &self.client);
        for step in steps {
            next.push(step);
        }
        let Root::Client { calls, .. } = host else { unreachable!("client root") };
        *calls = Some(Box::new(next));
    }

    fn advance(&mut self, now: Time, hosts: &mut [Root]) -> Result<(), String> {
        self.members.act(now, hosts);
        if self.members.failed() {
            return Ok(());
        }
        let (client, members) = hosts.split_last_mut().ok_or("client root")?;
        let worker = self.members.binary("w1", members);
        self.tick = None;
        match &self.stage {
            Stage::Engine if self.members.is_up() => {
                let setup = std::mem::take(&mut self.setup);
                self.queue(client, setup);
                self.stage = Stage::Setup;
            }
            Stage::Setup if client.is_empty() => {
                let calls = completed(client)?;
                let [.., project, _fund] = calls.ends() else { return Err("project setup calls".into()) };
                self.project = ctl::json(project)["number"].as_u64().ok_or("project number from project show")?;
                self.members.up(&["w1"]);
                self.stage = Stage::Worker;
            }
            Stage::Worker if self.members.is_up() => {
                let worker = worker.ok_or("linked worker")?;
                if let [pid] = worker.tree_status().live_pids.as_slice() {
                    self.worker_pid = Some(*pid);
                    self.queue(client, account_calls());
                    self.stage = Stage::Account;
                } else {
                    self.tick = Some(now.saturating_add(Duration::from_millis(20)));
                }
            }
            Stage::Account | Stage::Edit(_) if client.is_empty() => {
                let worker = worker.ok_or("linked worker")?;
                let pid = self.worker_pid.ok_or("worker pid")?;
                if worker.tree_status().live_pids.as_slice() != [pid] {
                    // The preceding held task may not yet have reaped its process tree.
                    self.tick = Some(now.saturating_add(Duration::from_millis(20)));
                    return Ok(());
                }
                self.begin_run(client, worker.stderr().len(), pid)?;
            }
            Stage::StartRun if client.is_empty() => {
                let calls = completed(client)?;
                let change = ctl::json(calls.ends().last().ok_or("work start")?);
                let task = change["outcome"]["done"]["document"]["created"]["first"]
                    .as_u64()
                    .ok_or_else(|| format!("change was not started: {change}"))?;
                self.stage = Stage::Observe(task.to_string());
                self.tick = Some(now);
            }
            Stage::Observe(task) => {
                let worker = worker.ok_or("running worker")?;
                if !worker.tree_status().live_pids.contains(&self.worker_pid.ok_or("worker pid")?) {
                    return Err("the original worker is no longer live".into());
                }
                let journal = worker.stderr().get(self.journal_start..).ok_or("worker journal shrank")?;
                if self.check(journal)? {
                    self.queue(
                        client,
                        vec![
                            Ctl::Run(Call::new(&[
                                "task",
                                "stop",
                                task,
                                "Reach checked",
                                "--key",
                                &format!("reach-stop-{}", self.run),
                            ])),
                            Ctl::Run(Call::new(&["task", "show", task, "--until", "held", "--json"])),
                            read_confinement(),
                        ],
                    );
                    self.stage = Stage::StopRun;
                } else {
                    self.tick = Some(now.saturating_add(Duration::from_millis(20)));
                }
            }
            Stage::StopRun if client.is_empty() => self.after_run(client)?,
            Stage::Engine
            | Stage::Setup
            | Stage::Worker
            | Stage::Account
            | Stage::Edit(_)
            | Stage::StartRun
            | Stage::StopRun
            | Stage::Stopping => {}
        }
        Ok(())
    }

    fn after_run(&mut self, client: &mut Root) -> Result<(), String> {
        let calls = completed(client)?;
        let projects = [self.project];
        let revision = check_confinement(&calls, if self.run == 1 { &projects } else { &[] })?;
        self.run += 1;
        match self.run {
            1 | 2 => {
                self.queue(
                    client,
                    edit_confinement(
                        &self.files.directory.join("run-confinement.json"),
                        revision,
                        if self.run == 1 { &projects } else { &[] },
                        if self.run == 1 { "reach-enable" } else { "reach-disable" },
                    ),
                );
                self.stage = Stage::Edit(revision);
            }
            _ => {
                self.members.stop();
                self.stage = Stage::Stopping;
            }
        }
        Ok(())
    }

    fn begin_run(&mut self, client: &mut Root, journal_start: usize, pid: u32) -> Result<(), String> {
        let calls = completed(client)?;
        let confined = self.run == 1;
        let projects = [self.project];
        let revision = check_confinement(&calls, if confined { &projects } else { &[] })?;
        if let Stage::Edit(prior) = self.stage
            && revision != prior + 1
        {
            return Err(format!("confinement edit did not advance revision {prior}: {revision}"));
        }
        self.probes = self.files.script(&self.marker, confined, pid);
        self.journal_start = journal_start;
        // Both journals append. Observe only output from the new launch.
        self.observations_start = fs::metadata(self.files.source.join(OBSERVATIONS_FILE))
            .map_or(0, |row| usize::try_from(row.len()).expect("bounded observations"));
        self.queue(client, start_run(self.run));
        self.stage = Stage::StartRun;
        Ok(())
    }

    fn check(&self, journal: &[u8]) -> Result<bool, String> {
        let bytes =
            fs::read(self.files.source.join(OBSERVATIONS_FILE)).map_err(|why| format!("observations: {why}"))?;
        let bytes = bytes.get(self.observations_start..).ok_or("observations were replaced")?;
        // A final append might still be in progress.
        let complete = bytes.iter().rposition(|byte| *byte == b'\n').map_or(&[][..], |at| &bytes[..=at]);
        let results: Vec<_> = seen(complete).into_iter().filter(|row| matches!(row, Seen::Bash { .. })).collect();
        for (result, probe) in results.iter().zip(&self.probes) {
            check_probe(result, probe)?;
        }
        if results.len() < self.probes.len() {
            return Ok(false);
        }
        if results.len() != self.probes.len() {
            return Err("more than one program ran the probes".into());
        }
        let journal = String::from_utf8_lossy(journal);
        let mut lines = journal.lines().filter_map(|line| {
            let (identity, reach) = line.strip_prefix("run ")?.split_once(": ")?;
            let (run, attempt) = identity.split_once(" attempt ")?;
            let (_run, _attempt) = (run.parse::<u64>().ok()?, attempt.parse::<u64>().ok()?);
            Some(reach)
        });
        let Some(reach) = lines.next() else { return Ok(false) };
        if lines.next().is_some() {
            return Err(format!("more than one worker spawn line in this attempt: {journal}"));
        }
        if self.run != 1 {
            return if reach == "unconfined" { Ok(true) } else { Err(format!("expected unconfined: {reach}")) };
        }
        let Seen::Bash { stdout: home, .. } = &results[results.len() - 1] else { unreachable!("Bash result") };
        let home = Path::new(home.trim_end());
        let workspace = observations(complete)
            .into_iter()
            .find(|row| row.arguments.iter().any(|arg| arg == "-p"))
            .map(|row| PathBuf::from(row.directory))
            .ok_or("program's workspace invocation")?;
        self.check_paths(&workspace, home, reach)?;
        Ok(true)
    }

    fn check_paths(&self, workspace: &Path, home: &Path, reach: &str) -> Result<(), String> {
        let root = &self.files.root;
        let relative = workspace
            .strip_prefix(root)
            .map_err(|_| format!("program ran outside {}: {}", root.display(), workspace.display()))?;
        let words: Vec<_> = text(relative).split('/').collect();
        let ["workspaces", token, "widget"] = words.as_slice() else {
            return Err(format!("not the writable repository: {}", workspace.display()));
        };
        if token.parse::<u64>().is_err() || !root.join("gitdirs").join(token).join("widget/HEAD").is_file() {
            return Err("expected the worker's real git directory for this workspace".into());
        }
        if !workspace.join("reach-proof.sh").is_file() {
            return Err("the stock shell did not create its workspace script".into());
        }
        let scratch =
            home.strip_prefix(root).map_err(|_| format!("HOME is not a worker scratch: {}", home.display()))?;
        let scratch_words: Vec<_> = text(scratch).split('/').collect();
        if !matches!(scratch_words.as_slice(), ["scratch", run, "scratch"] if run.starts_with("run-")) || !home.is_dir()
        {
            return Err(format!("HOME is not this run's scratch: {}", home.display()));
        }
        let tree = format!("{} (full)", relative.display());
        let scratch = format!("{} (full)", scratch.display());
        if !reach.strip_prefix("confined: ").is_some_and(|paths| paths.contains(&tree) && paths.contains(&scratch)) {
            return Err("the worker journal has no reach line for the workspace and the run's scratch".into());
        }
        Ok(())
    }
}

fn completed(host: &mut Root) -> Result<Box<Calls>, String> {
    let Root::Client { calls, .. } = host else { return Err("client root".into()) };
    let calls = calls.take().ok_or("no completed calls")?;
    for call in calls.ends() {
        if call.exit != Some(Exit::Code(0)) {
            return Err(format!(
                "story call {:?}: {} {}",
                call.exit,
                support::without_secrets(&call.stdout),
                support::without_secrets(&call.stderr)
            ));
        }
    }
    Ok(calls)
}

fn check_probe(result: &Seen, probe: &Probe) -> Result<(), String> {
    let Seen::Bash { command, status, stdout, stderr } = result else { unreachable!("Bash result") };
    if command != &probe.command {
        return Err(format!("expected command {:?}, got {command:?}", probe.command));
    }
    let passed = match probe.want {
        Want::Denied => {
            status.is_some_and(|code| code != 0)
                && stdout.is_empty()
                && (stderr.contains("Permission denied") || stderr.contains("Operation not permitted"))
        }
        Want::Success | Want::Home => *status == Some(0),
        Want::Stdout(words) => *status == Some(0) && stdout.trim_end() == words,
    };
    if !passed {
        return Err(format!("wrong result for {command:?}: exit {status:?}, stderr {stderr:?}"));
    }
    Ok(())
}

impl skein_world::Referee<Root> for Judge {
    fn act(&mut self, now: Time, hosts: &mut [Root]) {
        if self.finding.is_none() {
            self.finding = self.advance(now, hosts).err();
        }
    }

    fn watch(&mut self, now: Time, hosts: &[Root]) -> Result<(), String> {
        if let Some(why) = &self.finding {
            return Err(why.clone());
        }
        let (_, members) = hosts.split_last().ok_or("client root")?;
        self.members.observe(now, members);
        self.members.verdict()?;
        if let Some(stopped) = self.members.stopped() {
            for member in stopped {
                super::clean_cluster_exit(member)?;
            }
        }
        Ok(())
    }

    fn next_deadline(&self) -> Option<Time> {
        Some(self.members.next_deadline().into_iter().chain(self.tick).fold(self.deadline, Time::min))
    }

    fn overdue(&self, now: Time) -> Option<String> {
        (now >= self.deadline && !self.passed()).then(|| format!("cluster reach: {:?}", self.stage))
    }

    fn passed(&self) -> bool {
        self.finding.is_none() && matches!(self.stage, Stage::Stopping) && self.members.passed()
    }
}
