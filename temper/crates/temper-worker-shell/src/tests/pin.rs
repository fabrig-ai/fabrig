use super::machine::{Disk, ROOT};
use crate::{agent, testing::launch, worker};
use skein_fake_machine::Item;
use std::{
    fs,
    os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    path::Path,
};

#[test]
fn pinned_launch_survives_edits_and_renames_of_its_sources() {
    let root = Path::new(ROOT);
    let program = root.join("temper-agent");
    let configuration = root.join("agent.json");
    let configured = configuration.as_os_str().as_bytes();
    for words in [
        vec![b"internal".as_slice(), b"agent", configured],
        vec![configured],
        vec![b"/other.json", configured, configured],
    ] {
        let disk = Disk::new(&[
            Item::file(b"temper-agent", b"program at start"),
            Item::file(b"agent.json", b"configuration at start"),
        ]);
        let pinned = disk.pin(root, &launch(&program, &configuration, &words), b"configuration at start");
        assert_eq!(crate::path(&pinned.program), root.join("agent/temper-agent"));
        assert!(crate::path(&pinned.program).is_absolute());
        for (before, after) in words.iter().zip(&pinned.arguments) {
            assert_eq!(after.as_ref(), if *before == configured { pinned.configuration.as_ref() } else { before });
        }
        for (path, changed, replacement, original, copy) in [
            (
                &program,
                b"edited program".as_slice(),
                root.join("new-program"),
                b"program at start".as_slice(),
                &pinned.program,
            ),
            (
                &configuration,
                b"edited configuration".as_slice(),
                root.join("new-configuration"),
                b"configuration at start".as_slice(),
                &pinned.configuration,
            ),
        ] {
            disk.overwrite(path, changed);
            assert_eq!(disk.read(crate::path(copy)), original, "in-place overwrite");
            disk.create(&replacement, changed, 0o600);
            disk.rename(&replacement, path);
            assert_eq!(disk.read(crate::path(copy)), original, "rename replacement");
        }
    }
}

#[test]
fn the_checked_agent_and_source_environment_need_no_second_configuration_read() {
    let scratch = skein_scratch::Scratch::new("worker-read-once");
    let directory = scratch.path();
    let (bytes, document) = super::worker_document(directory);
    let mut bytes: serde_json::Value = serde_json::from_slice(&bytes).expect("pin fixture");
    bytes["environment"] = serde_json::json!([{"name":"PINNED_ENV","value":"at-start"}]);
    bytes["programs"] =
        serde_json::json!({"claude_code":{"path":"/missing/claude","directory":directory.join("missing/programs")}});
    for endpoint in bytes["endpoints"].as_array_mut().expect("fixture endpoints") {
        endpoint.as_object_mut().expect("fixture endpoint").remove("program");
    }
    bytes["endpoints"][0]["program"] = "claude_code".into();
    let bytes = serde_json::to_vec(&bytes).expect("pin fixture");
    fs::write(directory.join("agent.json"), &bytes).expect("pin fixture");
    fs::write(directory.join("root.der"), skein_tls_kit::pki::ROOT).expect("pin fixture");
    let mut part = temper_worker_service::startup::worker_part(
        &super::worker_start(&document),
        &temper_service_shell::jig_directories(&super::configuration::directories(directory)),
        None,
        &[],
    )
    .expect("pin fixture");
    let program = directory.join("temper-agent");
    fs::write(&program, b"a").expect("pin fixture");
    part.named.program = program.as_os_str().as_bytes().into();
    part.named.agent = directory.join("agent.json").as_os_str().as_bytes().into();
    let prepared = agent::prepare_worker(&part.named).expect("pin fixture");
    assert_eq!(prepared.bytes.as_ref(), bytes);
    assert_eq!(prepared.agent.bounds.program_endpoints.as_ref(), [1]);
    assert_eq!(prepared.agent.bounds.turns, 800);
    // The fixture uses the stock agent's 128,000-token endpoint output.
    assert_eq!(prepared.agent.tool_payload, 106_464);
    assert_eq!(prepared.environment.as_ref(), [Box::from(b"PINNED_ENV=at-start".as_slice())]);
    fs::remove_file(directory.join("agent.json")).expect("pin fixture");
    fs::create_dir(directory.join("secrets")).expect("pin fixture");
    fs::write(directory.join("secrets/worker.secret"), b"worker-secret").expect("pin fixture");
    fs::set_permissions(directory.join("secrets/worker.secret"), fs::Permissions::from_mode(0o600))
        .expect("private fixture secret");
    let files = temper_service_shell::read_files(
        agent::without_configuration(part.files, &part.named.agent),
        skein_shell::effective_user(),
    )
    .expect("pin fixture");
    let files = agent::with_configuration(files, &part.named.agent, &prepared.bytes);
    assert_eq!(files.contents(&part.named.agent), Some(bytes.as_slice()));
    let mut owned = Vec::new();
    let runtime =
        worker::root(&part.named, &prepared.bytes, skein_shell::effective_user(), &mut owned).expect("pin fixture");
    assert_eq!(fs::read(crate::path(&runtime.agent.configuration)).expect("pin fixture"), bytes);
    let sources =
        worker::sources(&prepared.agent, prepared.environment, &program, directory, skein_shell::effective_user(), &[])
            .expect("pin fixture");
    assert!(sources.resources.is_some(), "program resources from the same document");
    temper_service_shell::close(owned);
}
