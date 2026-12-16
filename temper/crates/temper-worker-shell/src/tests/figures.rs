use super::machine::{Disk, ROOT};
use crate::{agent, worker};
use serde_json::json;
use std::{os::unix::ffi::OsStrExt, path::Path};
fn stock_figures() -> jig_protocol_worker_wire::Figures {
    let input: serde_json::Value =
        serde_json::from_slice(&temper_config_shell::init_document(false)).expect("stock document");
    configured_figures(&input)
}
fn configured_figures(input: &serde_json::Value) -> jig_protocol_worker_wire::Figures {
    configured_figures_with(input, &temper_service::stock::Given::Stock)
}
fn configured_figures_with(
    input: &serde_json::Value,
    given: &temper_service::stock::Given,
) -> jig_protocol_worker_wire::Figures {
    let input = serde_json::to_vec(&input["engine"]).expect("engine JSON");
    let document = jig_protocol_config::document(
        &input,
        &jig_protocol_config::DocumentLimits { bytes: 1_048_576, tokens: 1_048_576, depth: 32 },
    )
    .expect("engine document");
    let engine =
        temper_service::startup::engine_with(&document, 0, &jig_protocol_config::Directories::working(), given)
            .expect("stock engine");
    let own = temper_limits_fixtures::small();
    temper_engine_service_vocabulary::figures::Composer::new(&engine, &own).compose(&temper_service::stock::agents())
}
#[test]
fn stock_stop_line_uses_the_applied_workers_bounds() {
    let scratch = skein_scratch::Scratch::new("worker-stop-line");
    let (_, document) = super::worker_document(scratch.path());
    let directories = super::configuration::directories(scratch.path());
    let mut part = temper_worker_service::startup::worker_part(
        &super::worker_start(&document),
        &temper_service_shell::jig_directories(&directories),
        None,
        &[],
    )
    .expect("worker part");
    temper_worker_service::figures::apply(&mut part, stock_figures()).expect("applied figures");
    assert_eq!(
        worker::stop_line(part.worker.jig.stop_bound, part.worker.jig.graces.drain),
        "stop bound 326 s, drain 180 s\n"
    );
}

#[test]
fn stop_line_rounds_both_bounds_up_to_whole_seconds() {
    use skein_lib::Duration;
    assert_eq!(
        worker::stop_line(Duration::from_millis(326_001), Duration::from_millis(180_001)),
        "stop bound 327 s, drain 181 s\n"
    );
    assert_eq!(
        worker::stop_line(Duration::from_nanos(326_000_000_001), Duration::from_nanos(180_000_000_001)),
        "stop bound 327 s, drain 181 s\n"
    );
}

#[test]
fn toml_worker_git_wins_over_path_and_absent_key_uses_path() {
    let root = Path::new(ROOT);
    let directories = super::configuration::directories(root);
    let named = root.join("named-git");
    let found = root.join("git");
    let executable = [(found.clone(), true)];
    for explicit in [true, false] {
        let text = if explicit {
            format!("engine = \"127.0.0.1:7200\"\n[programs]\ngit = {named:?}\n")
        } else {
            "engine = \"127.0.0.1:7200\"\n".into()
        };
        let read = super::configuration::parse(text.as_bytes(), temper_config_shell::Shape::WorkerAlone);
        for environment in [Vec::new(), vec![(Box::from(b"PATH".as_slice()), Box::from(root.as_os_str().as_bytes()))]] {
            let part = worker::part_with(&directories, &read.document, &environment, &read.file.programs, || {
                temper_shell::lookup::lookup(&environment, b"git", &executable)
            })
            .expect("worker part");
            let expected = if explicit {
                Some(&named)
            } else if environment.is_empty() {
                None
            } else {
                Some(&found)
            };
            assert_eq!(part.worker.git.as_deref(), expected.map(|path| path.as_os_str().as_bytes()));
        }
    }
}

#[test]
fn worker_cp_comes_only_from_the_machine_path() {
    use std::{fs, os::unix::fs::PermissionsExt};

    let scratch = skein_scratch::Scratch::new("worker-cp-path");
    let root = scratch.path();
    let directories = super::configuration::directories(root);
    let blocked = root.join("blocked");
    let first = root.join("first");
    let agents = root.join("agents");
    for (directory, mode) in [(&blocked, 0o600), (&first, 0o700), (&agents, 0o700)] {
        fs::create_dir(directory).expect("scratch PATH directory");
        let cp = directory.join("cp");
        fs::write(&cp, b"").expect("scratch cp file");
        fs::set_permissions(cp, fs::Permissions::from_mode(mode)).expect("scratch cp mode");
    }
    let text = format!("engine = \"127.0.0.1:7200\"\n[environment]\nPATH = {agents:?}\n");
    let read = super::configuration::parse(text.as_bytes(), temper_config_shell::Shape::WorkerAlone);
    let search = std::env::join_paths([&blocked, &first, &agents]).expect("scratch PATH");
    let path = [(Box::from(b"PATH".as_slice()), Box::from(search.as_bytes()))];
    let expected = first.join("cp");
    for (environment, cp) in [(&[][..], None), (path.as_slice(), Some(expected.as_os_str().as_bytes()))] {
        let part = worker::part_with(&directories, &read.document, environment, &read.file.programs, || None)
            .expect("worker part");
        assert_eq!(temper_shell::environment::PATH.value(&part.environment), Some(agents.as_os_str().as_bytes()));
        assert_eq!(part.worker.cp.as_deref(), cp);
    }
}

#[test]
fn toml_worker_claude_wins_then_path_then_fetched_in_written_configuration() {
    let root = Path::new(ROOT);
    let directories = super::configuration::directories(root);
    let named = root.join("named-claude");
    let found = root.join("claude");
    for explicit in [true, false] {
        let text = if explicit {
            format!("engine = \"127.0.0.1:7200\"\n[programs]\nclaude = {named:?}\n")
        } else {
            "engine = \"127.0.0.1:7200\"\n".into()
        };
        let read = super::configuration::parse(text.as_bytes(), temper_config_shell::Shape::WorkerAlone);
        for environment in [Vec::new(), vec![(Box::from(b"PATH".as_slice()), Box::from(root.as_os_str().as_bytes()))]] {
            let mut part = worker::part_with(&directories, &read.document, &environment, &read.file.programs, || {
                temper_shell::lookup::lookup(&environment, b"git", &[])
            })
            .expect("worker part");
            let unknown = temper_worker_service::figures::apply(&mut part, stock_figures()).expect("applied figures");
            assert!(unknown.is_empty());
            let bytes = worker::configuration_with(&part, &directories, &read.file.programs, || {
                worker::find_claude_with(&environment, |candidate| candidate == found)
            })
            .expect("agent configuration");
            let written: serde_json::Value = serde_json::from_slice(&bytes).expect("agent JSON");
            let expected = if explicit {
                named.to_str().expect("named path")
            } else if environment.is_empty() {
                "fetched"
            } else {
                found.to_str().expect("PATH program")
            };
            assert_eq!(written["programs"]["claude_code"]["path"], expected);
        }
    }
}

#[test]
fn the_workers_watchdog_covers_stock_agent_figures_and_a_sixty_minute_tool() {
    use jig_protocol_worker_wire as w;
    use skein_lib::Duration;
    let data = std::path::Path::new("/fixture/worker");
    let mut input: serde_json::Value =
        serde_json::from_slice(&temper_config_shell::init_document(true)).expect("stock box document");
    input["engine"]["clients"]["provider"] = serde_json::Value::Null;
    let given = temper_service::stock::Given::Stock.with_providers(
        temper_service::stock::providers(),
        Box::new([temper_service::stock::scripted(([127, 0, 0, 1], 8370).into())]),
    );
    for (override_ms, expected_seconds) in [(None, 1205), (Some(3_600_000), 3605)] {
        let mut parts = configured_figures_with(&input, &given);
        if let Some(value) = override_ms {
            let mut agents = parts.agents;
            let mut profile = skein_lib::List::with_capacity(agents.profile.len() + 1);
            for figure in agents.profile.into_boxed() {
                profile.push(figure).expect("existing profile figure");
            }
            profile.push(w::Limit { name: b"policy.tool_deadline".as_slice().into(), value }).expect("profile room");
            agents.profile = profile;
            parts.agents = agents;
        }
        for endpoint in parts.agents.endpoints.iter_mut() {
            endpoint.host = b"127.0.0.1".as_slice().into();
            endpoint.transport = w::Transport::Plaintext;
        }
        let figures = parts;
        let bytes = agent::figures::configuration(&figures, Some(std::path::Path::new("/fixture/claude")), data, &[])
            .expect("agent document from engine figures");
        let configured =
            agent::decoded_bytes(&bytes).expect("decode document").resolve(&mut Vec::new()).expect("derive agent");
        let tool_deadline = configured.service.limits.domain.session.tools.tool_deadline;
        let endpoints = configured.service.domain.limits;
        let prepared = agent::prepare_bytes_with(bytes, &mut Vec::new(), |directory| {
            assert_eq!(directory, data.join("programs"));
            Ok(())
        })
        .expect("worker agent settings");
        let host = prepared.agent.host_limits;
        assert_eq!(host.no_progress, Duration::from_secs(expected_seconds));
        assert!(host.no_progress >= tool_deadline);
        assert_eq!(endpoints.len(), 4, "all stock endpoints participate");
        for endpoint in &endpoints {
            assert!(host.no_progress >= endpoint.head.checked_add(endpoint.idle).expect("endpoint turn"));
        }
        assert_eq!(smith_host_domain::check(&host), Ok(()));
    }
}

#[test]
fn a_worker_reads_endpoint_overrides_without_changing_stock_session_retries() {
    use skein_lib::Duration;
    let data = Path::new("/fixture/worker");
    let mut input: serde_json::Value =
        serde_json::from_slice(&temper_config_shell::init_document(true)).expect("stock box document");
    input["engine"]["clients"]["provider"] = serde_json::Value::Null;
    let given = temper_service::stock::Given::Stock.with_providers(
        temper_service::stock::providers(),
        Box::new([temper_service::stock::scripted(([127, 0, 0, 1], 8370).into())]),
    );
    let mut figures = configured_figures_with(&input, &given);
    let endpoint = figures
        .agents
        .endpoints
        .iter_mut()
        .find(|endpoint| endpoint.name.as_ref() == b"demo")
        .expect("scripted endpoint figure");
    let number = endpoint.number;
    endpoint.limits.head = Duration::from_millis(250);
    endpoint.limits.idle = Duration::from_millis(300);
    let bytes = agent::figures::configuration(&figures, Some(Path::new("/fixture/claude")), data, &[])
        .expect("agent document from worker figures");
    let configured =
        agent::decoded_bytes(&bytes).expect("decode document").resolve(&mut Vec::new()).expect("derive agent");
    let endpoint = configured
        .service
        .domain
        .limits
        .iter()
        .find(|endpoint| endpoint.endpoint.0 == number)
        .expect("effective scripted endpoint");
    assert_eq!(endpoint.head.as_millis(), 250);
    assert_eq!(endpoint.idle.as_millis(), 300);
    let session = configured.service.limits.domain.session;
    assert_eq!(session.retries, 3, "stock session retries");
    let retries = u64::from(session.retries);
    let envelope = endpoint
        .head
        .saturating_add(endpoint.idle)
        .saturating_mul(retries + 1)
        .saturating_add(session.backoff_max.saturating_mul(retries));
    let prepared = agent::prepare_bytes_with(bytes, &mut Vec::new(), |directory| {
        assert_eq!(directory, data.join("programs"));
        Ok(())
    })
    .expect("worker agent settings");
    assert!(prepared.agent.host_limits.no_progress >= session.tools.tool_deadline);
    assert!(prepared.agent.host_limits.no_progress > envelope.saturating_mul(10));
}

#[test]
fn a_boxs_demo_endpoint_keeps_its_name_and_uses_smiths_openai_provider() {
    let mut input: serde_json::Value =
        serde_json::from_slice(&temper_config_shell::init_document(true)).expect("box document");
    input["engine"]["clients"]["provider"] = serde_json::Value::Null;
    let given = temper_service::stock::Given::Stock.with_providers(
        temper_service::stock::providers(),
        Box::new([temper_service::stock::scripted(([127, 0, 0, 1], 8370).into())]),
    );
    let figures = configured_figures_with(&input, &given);
    assert_eq!(figures.agents.endpoints.get(3).expect("demo endpoint").provider.as_ref(), b"demo");
    let scratch = skein_scratch::Scratch::new("demo-agent-endpoint");
    let bytes = agent::figures::configuration(&figures, None, scratch.path(), &[]).expect("written agent");
    let written: serde_json::Value = serde_json::from_slice(&bytes).expect("agent JSON");
    assert_eq!(written["endpoints"][3]["name"], "demo");
    assert_eq!(written["endpoints"][3]["number"], 3);
    assert_eq!(written["endpoints"][3]["dialect"], 3);
    assert_eq!(written["endpoints"][3]["provider"], "openai");
    let _decoded = agent::decoded_bytes(&bytes).expect("smith reads every box endpoint");
}
#[cfg(target_os = "linux")]
#[test]
fn pinned_stock_agent_figures_give_the_documented_ring_sizes() {
    let root = Path::new(ROOT);
    let program = root.join("temper-agent");
    let configuration = root.join("agent.json");
    let programs = root.join("programs");
    let claude = root.join("claude");
    let launch = crate::testing::launch(&program, &configuration, &[configuration.as_os_str().as_bytes()]);
    let figures = stock_figures();
    let trust = skein_tls_kit::pki::client(&[]);
    let ring = |figures: &jig_protocol_worker_wire::Figures, claude: Option<&Path>| {
        let bytes = agent::figures::configuration_in(figures, claude, &programs, &[]).expect("stock agent document");
        let disk = Disk::new(&[skein_fake_machine::Item::file(b"temper-agent", b"worker agent")]);
        let pinned = disk.pin(root, &launch, &bytes);
        let prepared = agent::prepare_bytes_resolving(
            disk.read(crate::path(&pinned.configuration)).into_boxed_slice(),
            |_| Ok(()),
            |decoded| decoded.resolve_with(|_| Ok(([127, 0, 0, 1], 9).into()), Some(&trust), |_| None),
        )
        .expect("pinned stock agent");
        skein_shell::ring_bytes(prepared.kernel_operations.expect("stock agent operations"))
    };
    // A fetched launcher is bound even before the launcher exists on disk.
    assert_eq!(ring(&figures, None), 139_264);
    assert_eq!(ring(&figures, Some(&claude)), 139_264);

    let mut unbound = figures;
    for endpoint in unbound.agents.endpoints.iter_mut() {
        endpoint.program = None;
    }
    assert_eq!(ring(&unbound, None), 73_728);
}

#[test]
fn figures_write_the_given_programs_directory() {
    let bytes = agent::figures::configuration_in(&stock_figures(), None, Path::new("/lent/logins"), &[])
        .expect("written agent");
    let written: serde_json::Value = serde_json::from_slice(&bytes).expect("agent JSON");
    assert_eq!(written["programs"]["claude_code"]["directory"], "/lent/logins");
}

#[test]
fn worker_alone_writes_the_configured_programs_directory_or_defaults_to_data() {
    let root = Path::new(ROOT);
    let directories = super::configuration::directories(root);
    for (table, expected) in
        [("", root.join("programs")), ("[programs]\ndirectory = \"/lent/logins\"\n", "/lent/logins".into())]
    {
        let text = format!("engine = \"127.0.0.1:7200\"\n{table}");
        let read = super::configuration::parse(text.as_bytes(), temper_config_shell::Shape::WorkerAlone);
        let mut part =
            worker::part_with(&directories, &read.document, &[], &read.file.programs, || None).expect("worker part");
        temper_worker_service::figures::apply(&mut part, stock_figures()).expect("applied figures");
        let bytes =
            worker::configuration_with(&part, &directories, &read.file.programs, || None).expect("written agent");
        let written: serde_json::Value = serde_json::from_slice(&bytes).expect("agent JSON");
        assert_eq!(written["programs"]["claude_code"]["directory"], serde_json::json!(expected));
    }
}

#[test]
fn written_figures_decode_as_the_stock_agent_and_keep_machine_members() {
    let scratch = skein_scratch::Scratch::new("written-agent");
    let data = scratch.path();
    let figures = stock_figures();
    for explicit in [false, true] {
        let claude = explicit.then(|| data.join("claude"));
        let environment = if explicit {
            vec![(Box::from(b"WORKER_ENV".as_slice()), Box::from(b"given".as_slice()))]
        } else {
            Vec::new()
        };
        let bytes =
            agent::figures::configuration(&figures, claude.as_deref(), data, &environment).expect("written agent");
        let written: serde_json::Value = serde_json::from_slice(&bytes).expect("written JSON");
        let _decoded = agent::decoded_bytes(&bytes).expect("smith reads written bytes");
        assert_eq!(written["profile"]["policy"]["max_turns"], 800);
        assert_eq!(written["endpoints"][0]["name"], "openai");
        assert_eq!(
            written["programs"],
            json!({"claude_code":{"path":claude.as_ref().map_or("fetched",|path| path.to_str().expect("path")),"directory":data.join("programs")}})
        );
        assert_eq!(
            written["environment"],
            if explicit { json!([{"name":"WORKER_ENV","value":"given"}]) } else { json!([]) }
        );
    }
}
#[test]
fn worker_inputs_refuse_the_old_file_and_validate_derived_program_and_claude() {
    let data = Path::new(ROOT);
    let disk = Disk::new(&[]);
    let (_, document) = super::worker_document(data);
    let directories = super::configuration::directories(data);
    let mut part = temper_worker_service::startup::worker_part(
        &super::worker_start(&document),
        &temper_service_shell::jig_directories(&directories),
        None,
        &[],
    )
    .expect("worker part");
    let executable = data.join("temper-worker");
    let program = data.join("temper-agent");
    let inputs = |part: &mut temper_worker_service::startup::WorkerPart| {
        worker::inputs_with(part, &executable, disk.former_agent(), |path| disk.executable(path))
    };
    let why = inputs(&mut part).expect_err("missing derived program");
    assert!(why.contains(program.to_str().expect("path")), "{why}");
    disk.create(&program, b"agent", 0o600);
    assert!(inputs(&mut part).expect_err("not executable").contains("executable file"));
    disk.remove(&program);
    disk.create(&program, b"agent", 0o700);
    inputs(&mut part).expect("derived agent");
    assert_eq!(part.named.program.as_ref(), program.as_os_str().as_bytes());
    assert_eq!(part.named.arguments.as_ref(), [part.named.agent.clone()]);
    part.claude = Some(data.join("missing-claude").as_os_str().as_bytes().into());
    assert!(inputs(&mut part).expect_err("missing claude").starts_with("application.workers[0].claude:"));
    part.claude = Some(program.as_os_str().as_bytes().into());
    inputs(&mut part).expect("explicit executable");
    disk.create(&data.join("agent.json"), b"never read", 0o600);
    assert_eq!(
        inputs(&mut part).expect_err("moved file"),
        "agent.json: moved: temper writes the agent's configuration under the worker's root; remove it"
    );
}
#[test]
fn claude_lookup_requires_an_absolute_path_entry_and_executable_file() {
    let path = [(Box::from(b"PATH".as_slice()), Box::from(b"/fixture/bin".as_slice()))];
    assert_eq!(worker::find_claude_with(&[], |_| false), None);
    let claude = std::path::PathBuf::from("/fixture/bin/claude");
    assert_eq!(worker::find_claude_with(&path, |_| false), None);
    assert_eq!(worker::find_claude_with(&path, |candidate| candidate == claude), Some(claude));
    assert_eq!(
        worker::find_claude_with(&[(Box::from(b"PATH".as_slice()), Box::from(b"relative".as_slice()))], |_| true),
        None
    );
}

#[test]
fn tls_figures_write_smiths_trust_and_keep_endpoint_details() {
    use jig_protocol_worker_wire as w;
    let mut parts = stock_figures();
    let mut agents = parts.agents;
    let endpoint = agents.endpoints.get_mut(0).expect("endpoint");
    let mut value = endpoint.clone();
    value.host = b"::1".as_slice().into();
    value.port = 1234;
    value.program = Some(b"claude_code".as_slice().into());
    value.headers = skein_lib::List::with_capacity(1);
    value
        .headers
        .push(w::Header { name: b"x-fixture".as_slice().into(), value: b"given".as_slice().into() })
        .expect("one header");
    value.transport = w::Transport::Tls(w::Tls {
        server_name: b"skein.test".as_slice().into(),
        trust: Some(b"/fixture/root.der".as_slice().into()),
    });
    let mut limits = value.limits;
    limits.oversized = w::Oversized::Drop;
    value.limits = limits;
    *endpoint = value;
    parts.agents = agents;
    let bytes =
        agent::figures::configuration(&parts, None, std::path::Path::new("/fixture"), &[]).expect("written agent");
    let _decoded = agent::decoded_bytes(&bytes).expect("smith reads endpoint trust");
    let document: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
    let endpoint = &document["endpoints"][0];
    assert_eq!(endpoint["address"], "[::1]:1234");
    assert_eq!(endpoint["trust_der"], "/fixture/root.der");
    assert_eq!(endpoint["server_name"], "skein.test");
    assert_eq!(endpoint["headers"], json!([{"name":"x-fixture","value":"given"}]));
    assert_eq!(endpoint["program"], "claude_code");
    assert_eq!(endpoint["limits"]["oversized_reasoning"], "drop");
}
