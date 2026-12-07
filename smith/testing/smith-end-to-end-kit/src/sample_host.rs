//! The sample host's existing parent, peer and referee on the shipped agent binary.
use super::Process;
use skein_fake_llm_domain::api::{Line, Script};
use skein_lib::{Duration, Time};
use skein_shell::{Clock, Host};
use skein_world::{Referee, real};
use smith_hosts_world::{HostService, referee};
use smith_local_process_world::{Placement, process::Proc};
use smith_real_world::{Scratch, World};
use std::path::{Path, PathBuf};

struct Judge;

impl Referee<Process> for Judge {
    fn act(&mut self, _now: Time, procs: &mut [Process]) {
        let gone = procs.iter().any(|process| {
            matches!(process,
            Process::Sample(host) if host.seen().gone.is_some())
        });
        if gone {
            for process in procs {
                if let Process::Script(Proc::Peer(peer)) = process {
                    peer.shutdown();
                }
            }
        }
    }

    fn watch(&mut self, _now: Time, _procs: &[Process]) -> Result<(), String> {
        Ok(())
    }
    fn passed(&self) -> bool {
        true
    }
}

pub fn run() {
    let scratch = Scratch::new();
    let (program, document) = agent(&scratch, None, None);
    let kind = smith_local_shell::compose::AgentKind::Spawned { program };
    let root = skein_shell::open_root(scratch.path()).expect("sample host fixture");
    let clock = Clock::new();
    let at = clock.now();
    let launch = kind.launch(root, &document);
    let mut world = real::World::new(Judge);
    world.spawn_with_fds(vec![root], || {
        Process::Sample(Box::new(HostService::new(launch, at.now, at.wall, 4096, None)))
    });
    let _outcome = settle(world, &clock, peer_script());
}

/// Runs one script with a reached spawn, returning the fake provider's observed requests.
#[cfg(target_os = "linux")] // Only Linux has Landlock.
pub fn run_reached(
    scratch: &Scratch,
    workspace: &Path,
    script: Script,
    trace: &Path,
    reach: impl FnOnce(skein_io::kernel::Fd, &Path, &Path) -> skein_io::kernel::Reach,
) -> Vec<skein_fake_llm_domain::api::Query> {
    let (program, document) = agent(scratch, Some("/usr/bin:/bin"), Some(trace));
    let root = skein_shell::open_root(Path::new("/")).expect("root for reach rules");
    let reach = reach(root, &program, &document);
    let kind = smith_local_shell::compose::AgentKind::Spawned { program };
    let mut launch = kind.launch(root, &document);
    launch.reach = Some(Box::new(reach));
    launch.environment = Box::new([b"SMITH_REACH=1".as_slice().into()]);
    launch.directory = workspace.strip_prefix("/").expect("absolute workspace").as_os_str().as_encoded_bytes().into();
    let clock = Clock::new();
    let at = clock.now();
    let helper = skein_scratch::paths::built("skein-conformance-real", "process_fixture");
    let mut world = real::World::new(Judge);
    world.set_helper(helper.as_os_str().as_encoded_bytes().into());
    world.spawn_with_fds(vec![root], || {
        Process::Sample(Box::new(HostService::new_in_workspace(launch, at.now, at.wall, 4096, workspace)))
    });
    let outcome = settle(world, &clock, script);
    let answer = host(&outcome).seen().answered.as_ref().expect("the continued run answered");
    assert!(matches!(answer.result, smith_host_domain::RunResult::Accepted { .. }), "the run finished: {answer:?}");
    let peer = outcome
        .procs
        .iter()
        .find_map(|process| match process {
            Process::Script(Proc::Peer(peer)) => Some(peer.as_ref()),
            Process::Binary(_) | Process::Sample(_) | Process::Script(_) => None,
        })
        .expect("sample host fake provider");
    smith_agent_process_world::fake::queries(peer).cloned().collect()
}

fn agent(scratch: &Scratch, commands_path: Option<&str>, trace: Option<&Path>) -> (PathBuf, PathBuf) {
    let mut scenario = World::new(91, scratch, Placement::Spawned, b"First answer").scenario;
    scenario.launch.tls = true;
    scenario.launch.trust_der = Some(scratch.path().join("root.der"));
    if let Some(commands_path) = commands_path {
        scenario.launch.commands_path = Some(commands_path.to_owned());
    }
    let document = scratch.path().join("agent.json");
    let mut configuration = smith_local_process_world::process::agent_document(&scenario.launch);
    if let Some(trace) = trace {
        configuration["trace"] = serde_json::json!({"path":trace,"capture":"none","delivery":"complete"});
    }
    let bytes = serde_json::to_vec(&configuration).expect("sample host fixture");
    std::fs::write(&document, bytes).expect("sample host fixture");
    (skein_scratch::paths::built("smith", "smith-agent"), document)
}

fn settle(mut world: real::World<Process, Judge>, clock: &Clock, script: Script) -> real::Outcome<Process> {
    world.spawn(|| {
        Process::Script(Proc::Peer(Box::new(smith_agent_process_world::fake::configured_openai(
            Box::new([script]),
            skein_llm::Credential::bearer(b"token".as_slice().into()),
            Duration::ZERO,
            skein_fake_peers::Transport::Tls,
        ))))
    });
    let outcome = world.run(clock, Duration::from_secs(4));
    assert!(outcome.procs.iter().all(Host::is_empty), "sample host and peer settle");
    let host = host(&outcome);
    assert!(
        host.seen().started && host.seen().admitted,
        "the generated configuration admitted the run: {:?}",
        host.seen()
    );
    assert!(host.seen().answered.is_some(), "the agent answered");
    assert_eq!(host.seen().exits, 1, "one agent exit");
    assert_eq!(host.seen().reaps, 1, "the child is reaped");
    referee::review(host.observations()).assert_passed(91);
    smith_real_world::settled::assert_no_children();
    outcome
}

fn host(outcome: &real::Outcome<Process>) -> &HostService {
    outcome
        .procs
        .iter()
        .find_map(|process| match process {
            Process::Sample(host) => Some(host.as_ref()),
            Process::Binary(_) | Process::Script(_) => None,
        })
        .expect("sample host fixture")
}

fn peer_script() -> Script {
    Script {
        pace: None,
        cue: Box::new([]),
        turns: Box::new([smith_agent_world::fixture::says(
            Box::new([Line::Text { text: b"Hello".as_slice().into() }]),
            1,
        )]),
    }
}
