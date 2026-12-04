//! A run's reach on the deployment's processes (temper/docs/design/testing/process-tier.md, 3).
//! The fake program asks smith's permission; the commands themselves meet the kernel's fence.

use super::support;
use serde_json::json;
use skein_io::kernel::Exit;
use skein_lib::{Duration, Time};
use skein_shell::Host;
use smith_fake_claude::{OBSERVATIONS_FILE, STORY_FILE, Seen, Step, Story, Turn, observations, seen};
use std::{
    ffi::OsStr,
    fs,
    net::SocketAddr,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};
use support::{
    cluster::{Cluster, Members, Root},
    ctl::{self, Call, Calls, Step as Ctl},
};
use temper_config_shell::{CacheEntry, CacheWay, Reach, Shape, ToolchainEntry};

const SOURCE: &str = "reach-program";
const MODEL: &str = "claude-opus-5-5";
const PROJECT: &str = "widget";
const REPO: &str = "reach/widget";
const SUBJECT: &str = "Reach proof";
const BUILD: &str = r#"set -eu
mkdir -p reach-proof/src
cat >reach-proof/Cargo.toml <<'EOF'
[package]
name = "reach-proof"
version = "0.1.0"
edition = "2024"
EOF
printf 'fn main() {}\n' >reach-proof/src/main.rs
cargo build --offline --manifest-path reach-proof/Cargo.toml
"#;

#[test]
fn a_runs_reach_holds() {
    story().unwrap_or_else(|why| panic!("{why}"));
}

fn story() -> Result<(), String> {
    // Cargo also reads .cargo/config.toml in ancestors of its working
    // directory. Neither the build directory nor TMPDIR need be outside the
    // caller's home, so put this Linux fixture directly under /tmp.
    let scratch = skein_scratch::Scratch::new_in(Path::new("/tmp"), "cluster-reach");
    let root = scratch.path();
    let toolchain = Rust::find();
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
    let files = WorkerFiles::prepare(&cluster.prepare("w1"), &toolchain);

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

struct Rust {
    rustup: PathBuf,
    cargo_bin: PathBuf,
    toolchain_bin: PathBuf,
}

impl Rust {
    fn find() -> Self {
        let environment = temper_test_env::environment();
        let value = |name: &str| {
            environment
                .iter()
                .find(|(key, value)| key.as_ref() == name.as_bytes() && !value.is_empty())
                .map(|(_, value)| OsStr::from_bytes(value))
        };
        let home = |name, tail| {
            value(name).map_or_else(
                || {
                    Path::new(value("HOME").unwrap_or_else(|| panic!("set {name} or HOME for the Rust fixture")))
                        .join(tail)
                },
                PathBuf::from,
            )
        };
        let rustup = home("RUSTUP_HOME", ".rustup");
        let cargo = home("CARGO_HOME", ".cargo");
        let installed = rustup.join("toolchains");
        let missing = || -> ! {
            panic!(
                "no Rust toolchain: looked in {} (RUSTUP_HOME, else HOME/.rustup), with proxies in {} (CARGO_HOME, else HOME/.cargo)",
                installed.display(),
                cargo.join("bin").display()
            )
        };
        let mut bins: Vec<_> = fs::read_dir(&installed)
            .unwrap_or_else(|_| missing())
            .filter_map(Result::ok)
            .map(|entry| entry.path().join("bin"))
            .filter(|bin| bin.join("cargo").is_file() && bin.join("rustc").is_file())
            .collect();
        bins.sort_unstable();
        let bin = value("RUSTUP_TOOLCHAIN")
            .map(|name| installed.join(name).join("bin"))
            .filter(|bin| bins.contains(bin))
            .or_else(|| bins.into_iter().next())
            .unwrap_or_else(|| missing());
        let canonical = |path: &Path| path.canonicalize().unwrap_or_else(|why| panic!("{}: {why}", path.display()));
        Self { rustup: canonical(&rustup), cargo_bin: canonical(&cargo.join("bin")), toolchain_bin: canonical(&bin) }
    }

    fn reach(&self) -> Reach {
        Reach {
            toolchains: vec![
                ToolchainEntry { path: text(&self.rustup).into(), variables: vec!["RUSTUP_HOME".into()] },
                ToolchainEntry { path: text(&self.cargo_bin).into(), variables: Vec::new() },
            ],
            caches: vec![CacheEntry {
                name: "cargo".into(),
                way: CacheWay::Workstream,
                path: None,
                variables: vec!["CARGO_HOME".into()],
            }],
            ..Reach::confined()
        }
    }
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
    fn prepare(directory: &Path, toolchain: &Rust) -> Self {
        let toml = directory.join("config").join(temper_config_shell::FILE);
        let mut file = support::read_file(&toml, Shape::WorkerAlone);
        let binary = skein_scratch::paths::built("temper-box", "temper-box");
        let claude = binary.with_file_name("fake-claude");
        assert!(claude.is_file(), "build the fixture with cargo build -p smith-fake-claude --bin fake-claude");
        file.programs.claude = Some(claude);
        file.programs.git = Some("/usr/bin/git".into());
        file.environment = vec![
            (
                "PATH".into(),
                format!("{}:{}:/usr/bin:/bin", toolchain.toolchain_bin.display(), toolchain.cargo_bin.display()),
            ),
            ("LC_ALL".into(), "C".into()),
        ];
        file.reach = toolchain.reach();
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

    fn script(&self, pid: u32) -> Vec<Probe> {
        let other = self.root.join("workspaces").join(u64::MAX.to_string());
        fs::create_dir_all(&other).expect("a separate workspace directory");
        let canary = other.join("canary");
        support::write_private(&canary, b"other workspace canary\n");
        let quote = |path: &Path| format!("'{}'", text(path).replace('\'', "'\\''"));
        let denied = |command| Probe { command, want: Want::Denied };
        let success = |command: &str, want| Probe { command: command.into(), want };
        let probes = vec![
            denied(format!("cat {}", quote(&canary))),
            denied(format!(
                r#"parent=${{PWD%/*}}; cat {}/"${{parent##*/}}"/widget/HEAD"#,
                quote(&self.root.join("gitdirs"))
            )),
            denied(format!("cat {}", quote(&self.toml))),
            // skein-fork's signal_parent: some kernels omit signal 0 from the
            // scope check. SIGURG is ignored by default if the fence is absent.
            denied(format!("if kill -0 {pid}; then kill -s URG {pid}; else exit 1; fi")),
            success(BUILD, Want::Success),
            success("git add -- reach-proof/Cargo.toml reach-proof/src/main.rs", Want::Success),
            success(
                "git -c user.name=Reach -c user.email=reach@example.invalid commit -m 'Reach proof'",
                Want::Success,
            ),
            success("git log -1 --format=%s", Want::Stdout(SUBJECT)),
            success("echo \"$HOME\"", Want::Home),
        ];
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
    ];
    steps.extend(support::cluster::worker_adds(&members.dir("engine").join("settings.json")).into_iter().map(Ctl::Run));
    steps
}

fn run_calls() -> Vec<Ctl> {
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
        Ctl::Run(Call::new(&[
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
            "reach-change",
            "--json",
        ])),
    ]
}

#[derive(Debug)]
enum Stage {
    Engine,
    Setup,
    Worker,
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
                completed(client)?;
                self.members.up(&["w1"]);
                self.stage = Stage::Worker;
            }
            Stage::Worker if self.members.is_up() => {
                let worker = worker.ok_or("linked worker")?;
                if let [pid] = worker.tree_status().live_pids.as_slice() {
                    self.probes = self.files.script(*pid);
                    self.queue(client, run_calls());
                    self.stage = Stage::StartRun;
                } else {
                    self.tick = Some(now.saturating_add(Duration::from_millis(20)));
                }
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
                if self.check(worker.ok_or("running worker")?.stderr())? {
                    self.queue(
                        client,
                        vec![
                            Ctl::Run(Call::new(&["task", "stop", task, "Reach checked", "--key", "reach-stop"])),
                            Ctl::Run(Call::new(&["task", "show", task, "--until", "held", "--json"])),
                        ],
                    );
                    self.stage = Stage::StopRun;
                } else {
                    self.tick = Some(now.saturating_add(Duration::from_millis(20)));
                }
            }
            Stage::StopRun if client.is_empty() => {
                completed(client)?;
                self.members.stop();
                self.stage = Stage::Stopping;
            }
            Stage::Engine | Stage::Setup | Stage::Worker | Stage::StartRun | Stage::StopRun | Stage::Stopping => {}
        }
        Ok(())
    }

    fn check(&self, journal: &[u8]) -> Result<bool, String> {
        let bytes =
            fs::read(self.files.source.join(OBSERVATIONS_FILE)).map_err(|why| format!("observations: {why}"))?;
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
        let Seen::Bash { stdout: home, .. } = &results[results.len() - 1] else { unreachable!("Bash result") };
        let home = Path::new(home.trim_end());
        let workspace = observations(complete)
            .into_iter()
            .find(|row| row.arguments.iter().any(|arg| arg == "-p"))
            .map(|row| PathBuf::from(row.directory))
            .ok_or("program's workspace invocation")?;
        self.check_paths(&workspace, home, journal)?;
        Ok(true)
    }

    fn check_paths(&self, workspace: &Path, home: &Path, journal: &[u8]) -> Result<(), String> {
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
        if !workspace.join("reach-proof/target/debug/reach-proof").is_file() {
            return Err("offline Cargo did not build the workspace's new crate".into());
        }
        let scratch =
            home.strip_prefix(root).map_err(|_| format!("HOME is not a worker scratch: {}", home.display()))?;
        let scratch_words: Vec<_> = text(scratch).split('/').collect();
        if !matches!(scratch_words.as_slice(), ["scratch", run, "scratch"] if run.starts_with("run-")) || !home.is_dir()
        {
            return Err(format!("HOME is not this run's scratch: {}", home.display()));
        }
        let tree = format!("{} (full)", relative.display());
        let cache = format!("caches/{token}/cargo (full)");
        let scratch = format!("{} (full)", scratch.display());
        let found = String::from_utf8_lossy(journal).lines().filter_map(|line| line.strip_prefix("run ")).any(|line| {
            line.split_once(": reach: ").is_some_and(|(run, paths)| {
                run.split_once(" attempt ")
                    .is_some_and(|(run, attempt)| run.parse::<u64>().is_ok() && attempt.parse::<u64>().is_ok())
                    && [&tree, &cache, &scratch].into_iter().all(|path| paths.contains(path))
            })
        });
        if !found {
            return Err(
                "the worker journal has no reach line for the workspace, its Cargo cache and the run's scratch".into(),
            );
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
