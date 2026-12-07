//! The worker's file reaches its part and program-login without an engine (configuration/file.md, 6).
use crate::tests::machine::{Disk, ROOT};
use skein_fake_machine::{Item, Refusal};
use std::{ffi::OsStr, fs, os::unix::ffi::OsStrExt, path::Path};
use temper_config_shell::{FILE, FORMER, Shape};

const WORKER_TOML: &[u8] = b"engine = \"127.0.0.1:7200\"\nname = \"w1\"\n";

#[test]
fn toml_worker_prepares_its_part_from_the_file() {
    let root = Path::new(ROOT);
    let directories = crate::tests::configuration::directories(root);
    let disk =
        Disk::new(&[Item::file(FILE.as_bytes(), WORKER_TOML), Item::file(b"temper-agent", b"agent").mode(0o700)]);
    let read = disk.configuration(Shape::WorkerAlone);
    let mut part = temper_worker_service::startup::worker_part(
        &read.document,
        &temper_service_shell::jig_directories(&directories),
        None,
        &[],
    )
    .expect("worker part");
    let executable = root.join("temper-worker");
    let agent = root.join("temper-agent");
    crate::worker::inputs_with(&mut part, &executable, disk.former_agent(), |path| disk.executable(path))
        .expect("derived worker program");
    assert_eq!(part.named.program.as_ref(), agent.as_os_str().as_bytes());
}

#[test]
fn toml_worker_program_login_reads_the_file() {
    let root = Path::new(ROOT);
    let disk = Disk::new(&[Item::file(FILE.as_bytes(), WORKER_TOML), Item::file(b"claude", b"claude").mode(0o700)]);
    let program = root.join("claude");
    let command = disk.login().expect("worker login without link secret");
    assert_eq!(command.get_program(), program.as_os_str());
    assert_eq!(command.get_args().collect::<Vec<_>>(), ["auth", "login"]);
    assert_eq!(disk.metadata(&root.join("state")), Err(Refusal::NotFound));
    assert_eq!(disk.metadata(&root.join("secrets/worker.secret")), Err(Refusal::NotFound));
}

#[test]
fn toml_worker_program_login_uses_the_named_claude() {
    let program = Path::new(ROOT).join("named-claude");
    let text = format!("engine = \"127.0.0.1:7200\"\n[programs]\nclaude = {program:?}\n");
    let disk = Disk::new(&[
        Item::file(FILE.as_bytes(), text.as_bytes()),
        Item::file(b"named-claude", b"named").mode(0o700),
        Item::file(b"claude", b"claude").mode(0o700),
    ]);
    let command = disk.login().expect("named login");
    assert_eq!(command.get_program(), program.as_os_str());
}

#[test]
fn toml_worker_login_refuses_the_former_file_alone_or_beside_the_current_file() {
    for present in [false, true] {
        let scratch = skein_scratch::Scratch::new("worker-both-files");
        let directories = crate::tests::configuration::directories(scratch.path());
        fs::write(scratch.path().join(FILE), "engine = \"127.0.0.1:7200\"\n").expect("worker file");
        fs::create_dir(scratch.path().join(FORMER)).expect("former directory");
        if !present {
            fs::remove_file(scratch.path().join(FILE)).expect("current absent");
        }
        let why = crate::program_login::command(&directories, OsStr::new("source"), []).unwrap_err();
        assert_eq!(
            why,
            format!(
                "{FORMER}: moved: the configuration is {FILE}; write it from temper-worker help config, then remove {FORMER}"
            )
        );
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "the start table pins each path verdict and checks the good mapped value")]
fn toml_worker_checks_and_maps_its_reach_at_start() {
    use std::{
        fmt::Write as _,
        os::unix::fs::{PermissionsExt, symlink},
    };
    use temper_worker_service::settings::{Confinement, Way};

    let scratch = skein_scratch::Scratch::new("worker-reach");
    let root = scratch.path().canonicalize().expect("scratch directory");
    let config = root.join("config");
    let data = root.join("data");
    let programs = root.join("programs");
    let toolchain = root.join("toolchain");
    let link = root.join("toolchain-link");
    let machine = root.join("machine");
    let parent = root.join("run-files");
    let scratch_link = root.join("scratch-link");
    let public = root.join("public");
    let missing = root.join("none");
    let below_programs = programs.join("source");
    for directory in [&config, &data, &toolchain, &machine, &public, &below_programs] {
        fs::create_dir_all(directory).expect("fixture directory");
    }
    fs::set_permissions(&data, fs::Permissions::from_mode(0o700)).expect("private data");
    fs::set_permissions(&public, fs::Permissions::from_mode(0o755)).expect("public scratch fixture");
    symlink(&toolchain, &link).expect("linked toolchain");
    symlink(&toolchain, &scratch_link).expect("linked scratch fixture");
    let dirs = temper_shell::directories::Directories {
        config: config.as_os_str().as_bytes().into(),
        data: data.as_os_str().as_bytes().into(),
        cache: root.join("cache").as_os_str().as_bytes().into(),
        ..crate::tests::configuration::directories(&root)
    };
    let good = format!(
        "[reach]\nscratch = {parent:?}\nmachine = [{machine:?}, {machine:?}]\n[[reach.toolchains]]\npath = {link:?}\nvariables = ['RUSTUP_HOME']\n[[reach.caches]]\nname = 'target'\nway = 'workstream'\nvariables = ['CARGO_TARGET_DIR']\n[[reach.caches]]\nname = 'registry'\nway = 'read-only'\npath = {machine:?}\n[[reach.caches]]\nname = 'shared'\nway = 'shared'\npath = {toolchain:?}\n"
    );
    let missing_path = format!("[reach]\nmachine = [{machine:?}, {missing:?}]\n");
    let mut many = String::new();
    let paths = (0..52)
        .map(|i| {
            let at = root.join(format!("path-{i}"));
            fs::create_dir(&at).expect("distinct path");
            format!("{at:?}")
        })
        .collect::<Vec<_>>();
    let (machine_paths, more) = paths.split_at(32);
    let (toolchains, caches) = more.split_at(16);
    writeln!(many, "[reach]\nmachine = [{}]", machine_paths.join(", ")).expect("paths");
    for path in toolchains {
        writeln!(many, "[[reach.toolchains]]\npath = {path}").expect("toolchain");
    }
    for (index, path) in caches.iter().enumerate() {
        writeln!(many, "[[reach.caches]]\nname = 'cache-{index}'\nway = 'read-only'\npath = {path}").expect("cache");
    }
    let missing_words = format!("{FILE}: reach.machine[1]: {}: no such file or directory", missing.display());
    let unsafe_scratch = |at: &Path| {
        format!(
            "{FILE}: reach.scratch: {}: must be a private directory of this user's, not reached through a link",
            at.display()
        )
    };
    assert!(!parent.exists(), "the scratch parent has not been made");
    let rows = [
        ("good", good.clone(), None),
        ("empty table", "[reach]\n".into(), None),
        ("opt-in stock", "[reach]\nunconfined = false\n".into(), None),
        ("legacy", String::new(), None),
        ("unconfined", good.replacen("[reach]", "[reach]\nunconfined = true", 1), None),
        ("no such path", missing_path.clone(), Some(missing_words.clone())),
        (
            "unconfined is still checked",
            missing_path.replacen("[reach]", "[reach]\nunconfined = true", 1),
            Some(missing_words),
        ),
        (
            "holds data",
            format!("[reach]\n[[reach.toolchains]]\npath = {root:?}\n"),
            Some(format!(
                "{FILE}: reach.toolchains[0].path: {} holds the data directory {}",
                root.display(),
                data.display()
            )),
        ),
        (
            "under programs",
            format!("[reach]\nmachine = [{below_programs:?}]\n"),
            Some(format!(
                "{FILE}: reach.machine[0]: {} lies beneath the programs directory {}",
                below_programs.display(),
                programs.display()
            )),
        ),
        (
            "is config",
            format!("[reach]\nmachine = [{config:?}]\n"),
            Some(format!(
                "{FILE}: reach.machine[0]: {} is the configuration directory {}",
                config.display(),
                config.display()
            )),
        ),
        ("public scratch", format!("[reach]\nscratch = {public:?}\n"), Some(unsafe_scratch(&public))),
        ("linked scratch", format!("[reach]\nscratch = {scratch_link:?}\n"), Some(unsafe_scratch(&scratch_link))),
        (
            "too many rules",
            many,
            Some(format!("{FILE}: reach: a run may need 71 rules, past skein's 64; name fewer paths")),
        ),
    ];
    for (name, reach, error) in rows {
        fs::write(
            config.join(FILE),
            format!("engine = '127.0.0.1:7200'\n[programs]\ndirectory = {programs:?}\n{reach}"),
        )
        .expect("TOML fixture");
        let read = temper_service_shell::configuration::read(&dirs, Shape::WorkerAlone).expect("parsed worker file");
        let programs = read.programs().expect("checked programs");
        let mut part = crate::worker::part_with(&dirs, &read.document, &[], &programs, || None).expect("worker part");
        let checked = crate::worker::configure_reach(&mut part, &read.file.reach, &dirs, &programs);
        assert_eq!(checked.err(), error, "{name}");
        if name == "good" {
            let Confinement::Confined(settings) = part.worker.confinement else { panic!("a confined worker") };
            assert_eq!(settings.machine.as_ref(), [Box::from(machine.as_os_str().as_bytes())]);
            assert_eq!(settings.scratch.as_deref(), Some(parent.as_os_str().as_bytes()));
            assert_eq!(fs::metadata(&parent).expect("created scratch").permissions().mode() & 0o777, 0o700);
            let [tool] = settings.toolchains.as_ref() else { panic!("one toolchain") };
            assert_eq!(tool.path.as_ref(), toolchain.as_os_str().as_bytes());
            assert_eq!(tool.variables.as_ref(), [Box::from(b"RUSTUP_HOME".as_slice())]);
            assert_eq!(tool.key.as_ref(), b"reach.toolchains[0]");
            let [target, registry, shared] = settings.caches.as_ref() else { panic!("three cache ways") };
            assert_eq!(target.name.as_ref(), b"target");
            assert!(matches!(target.way, Way::Workstream));
            assert_eq!(target.variables.as_ref(), [Box::from(b"CARGO_TARGET_DIR".as_slice())]);
            assert!(matches!(&registry.way, Way::ReadOnly(path) if path.as_ref() == machine.as_os_str().as_bytes()));
            assert!(matches!(&shared.way, Way::Shared(path) if path.as_ref() == toolchain.as_os_str().as_bytes()));
        } else if name == "opt-in stock" {
            let Confinement::Confined(settings) = part.worker.confinement else { panic!("stock reach") };
            for path in temper_config_shell::reach::MACHINE {
                if let Ok(target) = Path::new(path).canonicalize() {
                    assert!(
                        settings.machine.iter().any(|grant| target.starts_with(Path::new(OsStr::from_bytes(grant))))
                    );
                }
            }
            assert!(settings.machine.iter().all(|grant| Path::new(OsStr::from_bytes(grant)).exists()));
        } else if name == "legacy" || name == "empty table" {
            assert!(matches!(part.worker.confinement, Confinement::Stock), "{name}");
        } else if error.is_none() {
            assert!(matches!(part.worker.confinement, Confinement::Unconfined), "{name}");
        }
    }
}
