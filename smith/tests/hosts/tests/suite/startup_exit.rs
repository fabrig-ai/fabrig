//! Failed openings of a native child through the sample host's real io loop.
#![cfg(test)]

use skein_io::kernel::Exit;
use skein_shell::{Backend, Clock, Config, Host, Kernel};
use smith_host_domain::End;
use smith_hosts_world::HostService;
use smith_local_process_world::{Files, Placement, process};
use smith_local_shell::compose::AgentKind;
use std::os::unix::fs::PermissionsExt;

#[test]
fn a_real_childs_startup_exit_reaches_gone_with_its_stderr() {
    const LINE: &str = "fixture agent failed to open";
    let scratch = Files::new();
    let scenario = smith_local_process_world::world::World::new(7, &scratch, Placement::Spawned, b"First answer");
    let document = scratch.path().join("agent.json");
    std::fs::write(&document, serde_json::to_vec(&process::agent_document(&scenario.scenario.launch)).expect("JSON"))
        .expect("agent configuration fixture");
    let script = scratch.path().join("exit-before-opening");
    for (code, expected) in [(75_u8, End::NoRoom), (1_u8, End::Unspawned)] {
        std::fs::write(&script, format!("#!/bin/sh\nprintf '%s\\n' '{LINE}' >&2\nexit {code}\n"))
            .expect("agent startup fixture");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).expect("executable fixture");
        let root = skein_shell::open_root(scratch.path()).expect("host fixture root");
        let launch = AgentKind::Spawned { program: script.clone() }.launch(root, &document);
        let clock = Clock::new();
        let now = clock.now();
        let mut host = HostService::new(launch, now.now, now.wall, 128, None);
        let mut kernel = Kernel::open_on(Config { operations: host.operations() }, Backend::Readiness)
            .expect("the real readiness kernel");
        assert_eq!(skein_shell::drive(&mut kernel, &clock, &mut host), Exit::Code(0));
        let seen = host.seen();
        assert!(!seen.started, "no channel ready");
        assert_eq!(seen.gone, Some(expected), "child exit {code}, stderr: {:?}", seen.detail);
        assert_eq!(seen.detail.as_deref(), Some(format!("{LINE}\n").as_bytes()));
        assert!(host.is_empty());
    }
}
