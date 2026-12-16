// Bounded admission fixtures have a fake runtime and retain fixture-relative file keys.
//! Fixtures for the owned forge commands, shared with the process tier.
//! Process observations follow `temper/docs/design/testing/macos.md`, 3.
use super::patience::Patience;
use skein_forge::forgejo::pin::{RUNNER_VERSION, VERSION};
use skein_lib::Duration;
use skein_world::{Deadline, Expired};
use std::{
    fs,
    net::SocketAddr,
    os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Output},
};
pub struct Names<'a> {
    pub forgejo: &'a Path,
    pub runner: Option<&'a Path>,
    pub port: u16,
    pub bot: &'a str,
    pub person: &'a str,
}
pub fn setup(directory: &Path, names: &Names<'_>) {
    let runner = names.runner.map_or(serde_json::Value::Null, |binary| {
        serde_json::json!({
            "binary":binary, "labels":["temper-host:host"], "capacity":1,"path":"/usr/bin:/bin"
        })
    });
    super::configuration::setup(
        directory,
        1,
        serde_json::json!({
            "kind":"owned", "listen":{"socket":format!("127.0.0.1:{}", names.port)},
            "remote":format!("http://127.0.0.1:{}", names.port), "forgejo":names.forgejo,
            "runner":runner,"person":{"login":names.person,"email":format!("{}@example.invalid", names.person)}
        }),
    );
}

pub fn configuration(directory: &Path, names: &Names<'_>) {
    super::lay_configuration(directory, &super::Forge::Unreached);
    setup(directory, names);
    fs::create_dir_all(directory.join("box/groups")).expect("groups");
    super::write_private(&directory.join("box/groups/1"), b"owned\n");
}

#[must_use]
pub fn prepare_command(directory: &Path, forge: u16) -> Command {
    let mut command = Command::new(skein_scratch::paths::built("temper-box", "temper-box"));
    command
        .args(["forge", "prepare"])
        .args(super::configuration::flags(directory))
        .arg(forge.to_string())
        .current_dir(directory)
        .env_remove("TEMPER_INTERNAL_FORGE_NO_REGISTRATION");
    command
}
#[must_use]
pub fn prepare(directory: &Path, forge: u16) -> Output {
    super::story_command::standalone(
        &mut prepare_command(directory, forge),
        "the owned forge's preparation",
        super::boxed::BOX_DEADLINE,
    )
}
/// Run the forge command in this process, keeping its real source commands and
/// capturing only its two output descriptors. Nextest gives each story one process.
#[must_use]
pub fn prepare_with_reader(directory: &Path, reader: temper_engine_shell::forge::Reader) -> Output {
    use std::{io::Write, os::unix::process::ExitStatusExt};
    let stdout = rustix::io::dup(rustix::stdio::stdout()).expect("save stdout");
    let stderr = rustix::io::dup(rustix::stdio::stderr()).expect("save stderr");
    let out_path = directory.join("prepare.stdout");
    let err_path = directory.join("prepare.stderr");
    let out = fs::File::create(&out_path).expect("stdout file");
    let err = fs::File::create(&err_path).expect("stderr file");
    rustix::stdio::dup2_stdout(&out).expect("capture stdout");
    rustix::stdio::dup2_stderr(&err).expect("capture stderr");
    let code = temper_engine_shell::forge::run_with_shape_reader(
        "temper-box",
        temper_config_shell::Shape::Standalone,
        &super::configuration::directories(directory),
        &["prepare".into(), "1".into()],
        None,
        &[],
        reader,
    );
    std::io::stdout().flush().expect("flush stdout");
    std::io::stderr().flush().expect("flush stderr");
    rustix::stdio::dup2_stdout(stdout).expect("restore stdout");
    rustix::stdio::dup2_stderr(stderr).expect("restore stderr");
    Output {
        status: std::process::ExitStatus::from_raw(i32::from(code) << 8),
        stdout: fs::read(out_path).expect("stdout bytes"),
        stderr: fs::read(err_path).expect("stderr bytes"),
    }
}

#[must_use]
pub fn prepare_no_registration(directory: &Path, forge: u16) -> Output {
    super::story_command::standalone(
        prepare_command(directory, forge).env("TEMPER_INTERNAL_FORGE_NO_REGISTRATION", "1"),
        "the owned forge's preparation without registration",
        super::boxed::BOX_DEADLINE,
    )
}
#[must_use]
pub fn files(directory: &Path) -> Vec<PathBuf> {
    [
        "state",
        "admin_token",
        "person_password",
        "person_read.header",
        "person_write.header",
        "runner/secret",
        "runner/config.yaml",
    ]
    .iter()
    .map(|name| directory.join("forge-1").join(name))
    .collect()
}
pub struct Programs {
    directory: PathBuf,
}
impl Programs {
    pub fn fail(&self, program: &str, command: &str) {
        fs::write(self.directory.join(format!("{program}.fail")), command).expect("failure");
    }
    pub fn mend(&self, program: &str) {
        fs::remove_file(self.directory.join(format!("{program}.fail"))).expect("mended");
    }
    pub fn hang(&self, program: &str, command: &str) {
        fs::write(self.directory.join(format!("{program}.hang")), command).expect("hang");
    }
    #[must_use]
    pub fn hung(&self, child: &mut std::process::Child, within: Duration) -> u32 {
        let mut deadline = Deadline::arm("the scripted command's hung marker", within);
        deadline.watch_process(child.id());
        loop {
            // The shell creates the file before it writes the pid: an empty file is not yet an answer.
            if let Some(pid) =
                fs::read_to_string(self.directory.join("hung")).ok().and_then(|text| text.trim().parse().ok())
            {
                return pid;
            }
            assert!(
                child.try_wait().expect("fixture child status").is_none(),
                "fixture child exited before its marker"
            );
            if deadline.passed() {
                match deadline.expired() {
                    Expired::Starved(starved) => {
                        super::parent::end_child(child);
                        starved.pass();
                    }
                    Expired::Failed(figures) => panic!("command hung within bound: {figures}"),
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
}
#[must_use]
pub fn scripted(directory: &Path) -> Programs {
    for (program, version) in [
        ("forgejo", format!("forgejo version {VERSION}")),
        ("runner", format!("forgejo-runner version v{RUNNER_VERSION}")),
    ] {
        let body = format!(
            r#"#!/bin/sh
if [ "$1" = --version ]; then echo '{version}'; exit; fi
if [ "$1" = web ] || [ "$3" = daemon ] || [ "$5" = web ]; then
    {{ echo $$ && printf '%s\n' "$@" && echo ENVIRONMENT && env; }} > '{directory}/{program}.marker.part' &&
        /bin/mv '{directory}/{program}.marker.part' '{directory}/{program}.marker' || exit 1
    exec sleep 60
fi
if [ "$1" = --work-path ]; then shift 4; fi
base='{directory}'
if [ -f "$base/{program}.fail" ] && [ "$1" = "$(cat "$base/{program}.fail")" ]; then echo broken >&2; exit 1; fi
if [ -f "$base/{program}.hang" ] && [ "$1" = "$(cat "$base/{program}.hang")" ]; then sleep 60 & echo $! > "$base/hung"; wait; fi
case "$1 $3" in
    'admin generate-access-token') echo fixture-admin-token;;
    'admin create') echo "generated random password is 'fixture-person-password'";;
    'forgejo-cli register') echo fixture-runner-uuid;;
esac
"#,
            directory = directory.display()
        );
        let path = directory.join(program);
        fs::write(&path, body).expect("program");
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).expect("executable");
    }
    configuration(
        directory,
        &Names {
            forgejo: &directory.join("forgejo"),
            runner: Some(&directory.join("runner")),
            port: 3000,
            bot: "temper",
            person: "ada",
        },
    );
    Programs { directory: directory.into() }
}
/// Writes a complete pinned preparation with credentials that must never be printed.
pub fn finished(directory: &Path) {
    use skein_lib::Secret;
    use temper_forge_setup::state::{self, Secrets, State};
    let root = directory.join("forge-1");
    fs::create_dir_all(root.join("forgejo")).expect("work path");
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).expect("private directory");
    let state = State {
        forgejo: VERSION.as_bytes().into(),
        runner: Some(RUNNER_VERSION.as_bytes().into()),
        prepared: true,
        secrets: Secrets {
            secret_key: Secret::new(b"secret-key-never-print".as_slice().into()),
            internal_token: Secret::new(b"internal-token-never-print".as_slice().into()),
            jwt_secret: Secret::new(b"jwt-secret-never-print".as_slice().into()),
        },
    };
    super::write_private(&root.join("state"), state::encode(&state).expose());
}

/// Whether the process is blocked in its `sleep`. The kernel names the process `sleep` as the exec begins, and
/// the dynamic loader holds a descriptor (3) until it has mapped the libraries, so only a process asleep has
/// closed every descriptor the exec and its startup opened.
#[cfg(target_os = "linux")]
fn asleep(pid: u32) -> bool {
    fs::read_to_string(format!("/proc/{pid}/stat"))
        .is_ok_and(|stat| stat.rsplit_once(") ").is_some_and(|(_, rest)| rest.starts_with("S ")))
}

#[cfg(target_os = "linux")]
fn execed_asleep(pid: u32) -> bool {
    fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|name| name.trim() == "sleep") && asleep(pid)
}

#[cfg(not(target_os = "linux"))]
fn execed_asleep(pid: u32) -> bool {
    Command::new("/bin/ps").args(["-o", "ucomm=,state=", "-p", &pid.to_string()]).output().is_ok_and(|output| {
        let text = String::from_utf8_lossy(&output.stdout);
        let mut words = text.split_whitespace();
        output.status.success()
            && words.next() == Some("sleep")
            && words.next().is_some_and(|state| state.starts_with('S') || state.starts_with('I'))
    })
}

#[cfg(target_os = "linux")]
fn descriptors(pid: u32) -> Vec<u32> {
    fs::read_dir(format!("/proc/{pid}/fd"))
        .expect("descriptors")
        .map(|entry| entry.expect("fd").file_name().to_str().expect("number").parse().expect("fd number"))
        .collect()
}

#[cfg(not(target_os = "linux"))]
fn descriptors(pid: u32) -> Vec<u32> {
    let output = Command::new("/usr/sbin/lsof")
        .args(["-a", "-p", &pid.to_string(), "-d", "0-65535", "-F", "f"])
        .output()
        .expect("descriptors");
    assert!(output.status.success(), "lsof reads descriptors");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.strip_prefix('f'))
        .map(|number| number.parse().expect("fd number"))
        .collect()
}

/// Whether the process holds the given file as standard input.
#[cfg(target_os = "linux")]
#[must_use]
pub fn stdin_is(pid: u32, file: &Path) -> bool {
    fs::read_link(format!("/proc/{pid}/fd/0")).expect("stdin") == file
}

/// Whether the process holds the given file as standard input.
#[cfg(not(target_os = "linux"))]
#[must_use]
pub fn stdin_is(pid: u32, file: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;

    let output = Command::new("/usr/sbin/lsof")
        .args(["-a", "-p", &pid.to_string(), "-d", "0", "-F", "i"])
        .output()
        .expect("stdin");
    assert!(output.status.success(), "lsof reads stdin");
    let inode = fs::metadata(file).expect("stdin file").ino();
    // macOS can name the same file under /var and /private/var.
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.strip_prefix('i'))
        .any(|number| number.parse::<u64>().expect("stdin inode") == inode)
}

pub struct Marker {
    pub pid: u32,
    pub arguments: Vec<String>,
    pub environment: Vec<String>,
    pub descriptors: Vec<u32>,
}
impl Programs {
    #[must_use]
    pub fn lock(&self, program: &str) -> PathBuf {
        self.directory.join(format!("forge-1/{program}.lock"))
    }
    pub fn marker(&self, program: &str, child: &mut std::process::Child, within: Duration) -> Marker {
        let mut deadline = Deadline::arm("the scripted process's exec marker", within);
        deadline.watch_process(child.id());
        let path = self.directory.join(format!("{program}.marker"));
        loop {
            // The first read identifies the process; parse the record only after exec.
            if let Ok(probe) = fs::read_to_string(&path)
                && let Some(pid) = probe.lines().next().and_then(|line| line.parse::<u32>().ok())
                && execed_asleep(pid)
            {
                let text = fs::read_to_string(&path).expect("marker after exec");
                let mut lines = text.lines();
                assert_eq!(lines.next().and_then(|line| line.parse().ok()), Some(pid), "exec marker PID");
                let arguments = lines.by_ref().take_while(|line| *line != "ENVIRONMENT").map(String::from).collect();
                // macOS's /bin/sh (bash) adds SHLVL and _ itself; Linux's list stays exact.
                #[cfg(not(target_os = "linux"))]
                let lines = lines.filter(|line| !line.starts_with("SHLVL=") && !line.starts_with("_="));
                let environment = lines.map(String::from).collect();
                let mut descriptors = descriptors(pid);
                descriptors.sort_unstable();
                return Marker { pid, arguments, environment, descriptors };
            }
            assert!(
                child.try_wait().expect("fixture child status").is_none(),
                "fixture child exited before its marker"
            );
            if deadline.passed() {
                match deadline.expired() {
                    Expired::Starved(starved) => {
                        super::parent::end_child(child);
                        starved.pass();
                    }
                    Expired::Failed(figures) => panic!("process execs sleep within bound: {figures}"),
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
}
#[must_use]
pub fn command(directory: &Path, program: &str) -> Command {
    let mut command = Command::new(skein_scratch::paths::built("temper-box", "temper-box"));
    command
        .args(["forge", "run"])
        .args(super::configuration::flags(directory))
        .args(["1", program])
        .current_dir(directory);
    command
}
/// A process proof's child, reaped even when an assertion fails.
/// On Linux it dies with its starting thread, which must outlive its use.
pub struct Running {
    child: Option<std::process::Child>,
    log: PathBuf,
}
impl Running {
    #[must_use]
    pub fn id(&self) -> u32 {
        self.child.as_ref().expect("owned child").id()
    }
    #[must_use]
    pub fn start(directory: &Path, program: &str) -> Self {
        if program == "forgejo" {
            use std::io::Write;
            // Override logging without reading the prepared secrets.
            fs::OpenOptions::new()
                .append(true)
                .open(file(directory, 1, temper_forge_setup::place::File::AppIni))
                .expect("prepared Forgejo configuration")
                .write_all(b"\n[log]\nMODE = console\nLEVEL = Info\nROUTER = console\n")
                .expect("Forgejo request logging");
        }
        let log = directory.join(if program == "forgejo" { "server.log" } else { "runner.log" });
        let output = fs::File::create(&log).expect("log");
        let mut command = command(directory, program);
        command.stdout(output.try_clone().expect("log clone")).stderr(output);
        let child = super::fixture::spawn(&mut command, skein_io::kernel::Signal::Kill).expect("run");
        Self { child: Some(child), log }
    }
    #[must_use]
    pub fn into_child(mut self) -> std::process::Child {
        self.child.take().expect("owned child")
    }
    pub fn declared(&mut self) {
        let mut deadline = Deadline::arm("the runner's declaration", super::WITHIN);
        deadline.watch_process(self.id());
        loop {
            let text = fs::read_to_string(&self.log).expect("runner log");
            if text.contains("declared successfully") {
                return;
            }
            assert!(
                self.child.as_mut().expect("owned child").try_wait().expect("status").is_none(),
                "runner exited: {text}"
            );
            if deadline.passed() {
                match deadline.expired() {
                    Expired::Starved(starved) => {
                        self.kill();
                        starved.pass();
                    }
                    Expired::Failed(figures) => panic!("runner did not declare: {text}; {figures}"),
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    pub fn stop(mut self) {
        self.kill();
    }
    fn kill(&mut self) {
        if let Some(mut child) = self.child.take() {
            super::parent::end_child(&mut child);
        }
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        self.kill();
    }
}
pub fn answer(port: u16, path: &str, token: Option<&str>) -> std::io::Result<serde_json::Value> {
    use std::io::{Read, Write};
    // These probes also run in live-check callbacks; the enclosing world owns the processes.
    let mut connect = Patience::arm("the owned forge's HTTP connection", Duration::from_millis(200));
    let address = ([127, 0, 0, 1], port).into();
    let mut socket = loop {
        let result = match connect.socket_timeout() {
            Some(timeout) => std::net::TcpStream::connect_timeout(&address, timeout),
            None => std::net::TcpStream::connect(address),
        };
        match result {
            Ok(socket) => break socket,
            Err(error) => connect.socket_retry(error)?,
        }
    };
    let auth = token.map_or_else(String::new, |token| format!("Authorization: token {token}\r\n"));
    write!(socket, "GET {path} HTTP/1.0\r\nHost: 127.0.0.1\r\n{auth}Connection: close\r\n\r\n")?;
    let mut read = Patience::arm("the owned forge's HTTP reply", Duration::from_secs(2));
    let mut bytes = Vec::new();
    let mut buf = [0; 8192];
    while bytes.len() < 1 << 20 {
        socket.set_read_timeout(read.socket_timeout())?;
        let room = buf.len().min((1 << 20) - bytes.len());
        match socket.read(&mut buf[..room]) {
            Ok(0) => break,
            Ok(count) => bytes.extend_from_slice(&buf[..count]),
            Err(error) => read.socket_retry(error)?,
        }
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| std::io::ErrorKind::InvalidData)?;
    let (head, body) = text.split_once("\r\n\r\n").ok_or(std::io::ErrorKind::InvalidData)?;
    if !head.starts_with("HTTP/1.0 200 ") && !head.starts_with("HTTP/1.1 200 ") {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    serde_json::from_str(body).map_err(std::io::Error::other)
}
#[must_use]
pub fn await_answer(port: u16, path: &str, token: Option<&str>) -> serde_json::Value {
    let mut deadline = Patience::arm("the owned forge's readiness", super::WITHIN);
    loop {
        let error = match answer(port, path, token) {
            Ok(value) => return value,
            Err(error) => error,
        };
        if let Some(figures) = deadline.failed() {
            panic!("{path} did not answer: {error}; {figures}");
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
#[must_use]
pub fn prepared_processes(directory: &Path) -> u16 {
    let forgejo = temper_test_env::value(&temper_test_env::FORGEJO).expect("TEMPER_TEST_FORGEJO");
    let runner = temper_test_env::value(&temper_test_env::FORGEJO_RUNNER).expect("TEMPER_TEST_FORGEJO_RUNNER");
    let [address] = super::free_addresses(&[]);
    let port = address.port();
    configuration(
        directory,
        &Names { forgejo: Path::new(&forgejo), runner: Some(Path::new(&runner)), port, bot: "temper", person: "ada" },
    );
    let prepared = prepare(directory, 1);
    assert_eq!(prepared.status.code(), Some(0), "{}", String::from_utf8_lossy(&prepared.stderr));
    port
}

/// The setup's typed file under a numbered forge directory.
#[must_use]
pub fn file(directory: &Path, forge: u16, file: temper_forge_setup::place::File) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    let place = temper_forge_setup::place::Place {
        directory: directory.join(format!("forge-{forge}")).as_os_str().as_bytes().into(),
        user: Box::new([]),
    };
    PathBuf::from(std::ffi::OsStr::from_bytes(&place.path(file)))
}
pub fn record_versions(directory: &Path, forgejo: Option<&[u8]>, runner: Option<&[u8]>) {
    let path = file(directory, 1, temper_forge_setup::place::File::State);
    let mut state = temper_forge_setup::state::decode(&fs::read(&path).expect("state")).expect("record");
    if let Some(version) = forgejo {
        state.forgejo = version.into();
    }
    if let Some(version) = runner {
        state.runner = Some(version.into());
    }
    super::write_private(&path, temper_forge_setup::state::encode(&state).expose());
}
pub fn recorded_without_runner(directory: &Path) {
    let path = file(directory, 1, temper_forge_setup::place::File::State);
    let mut state = temper_forge_setup::state::decode(&fs::read(&path).expect("state")).expect("record");
    state.runner = None;
    super::write_private(&path, temper_forge_setup::state::encode(&state).expose());
}
pub fn setup_without_runner(directory: &Path) {
    let path = directory.join("forge-1/setup");
    let mut config: serde_json::Value = serde_json::from_slice(&fs::read(&path).expect("config")).expect("JSON");
    config["runner"] = serde_json::Value::Null;
    super::write_private(&path, &serde_json::to_vec(&config).expect("JSON"));
}
pub fn refused(directory: &Path, verb: &str, expected: &[u8]) {
    let result = if verb == "prepare" {
        prepare(directory, 1)
    } else {
        command(directory, "forgejo").output().expect("run refuses")
    };
    assert_eq!(result.status.code(), Some(1));
    assert_eq!(result.stderr, expected);
}

/// Checks the dump archive's recorded evidence and keeps its bytes and timestamp for a repeated upgrade.
#[must_use]
pub fn dump(directory: &Path) -> (PathBuf, Vec<u8>, fs::Metadata) {
    let backups: Vec<_> = fs::read_dir(directory.join("forge-1/backups"))
        .expect("backups")
        .map(|entry| entry.expect("backup entry").path())
        .collect();
    assert_eq!(backups.len(), 1);
    let backup = backups[0].clone();
    assert_eq!(backup.file_name().expect("backup name"), format!("forgejo-16.0.5-to-{VERSION}.zip").as_str());
    let bytes = fs::read(&backup).expect("backup");
    let meta = fs::metadata(&backup).expect("metadata");
    assert_eq!(meta.permissions().mode() & 0o777, 0o600);
    assert!(bytes.starts_with(b"PK"));
    assert!(skein_lib::bytes::find(&bytes, b"forgejo-db.sql").is_some());
    assert!(skein_lib::bytes::find(&bytes, b"app.ini").is_some());
    (backup, bytes, meta)
}
/// Starts one owned process with its output retained for a failing proof.
#[must_use]
pub fn run(directory: &Path, program: &str) -> Running {
    Running::start(directory, program)
}
/// Prepares and starts, leaving readiness to the attachment's first exchange.
#[must_use]
pub fn start(directory: &Path) -> Running {
    let clock = skein_shell::Clock::new();
    let began = clock.now().now;
    let prepared = prepare(directory, 1);
    assert_eq!(prepared.status.code(), Some(0), "{}", String::from_utf8_lossy(&prepared.stderr));
    eprintln!("stage prepare: {} ms", clock.now().now.saturating_since(began).as_nanos() / 1_000_000);
    let began = clock.now().now;
    let running = run(directory, "forgejo");
    eprintln!("stage start: {} ms", clock.now().now.saturating_since(began).as_nanos() / 1_000_000);
    running
}
/// Attaches the owned Forgejo through preparation's private admin token.
#[must_use]
pub fn attach(directory: &Path, port: u16, running: Running) -> skein_throwaway_forgejo::Instance {
    use skein_throwaway_forgejo::{Instance, Settings, Token};
    let token = fs::read_to_string(directory.join("forge-1/admin_token")).expect("admin token");
    Instance::attach(running.into_child(), port, directory, Token::new(token.trim().into()), &Settings::small())
        .expect("owned forge answers")
}
#[must_use]
pub fn setup_value(directory: &Path, forge: u16, kind: &str) -> serde_json::Value {
    let prefix = if kind == "fake" {
        "playground"
    } else {
        assert_eq!(kind, "owned");
        "forge"
    };
    serde_json::from_slice(&fs::read(directory.join(format!("{prefix}-{forge}/setup"))).expect("kept setup"))
        .expect("setup JSON")
}

pub fn configuration_value(directory: &Path, change: fn(&mut temper_config_shell::File)) {
    let path = directory.join(temper_config_shell::FILE);
    let mut file = super::read_file(&path, temper_config_shell::Shape::Standalone);
    change(&mut file);
    super::write_file(&path, &file, temper_config_shell::Shape::Standalone);
}

/// Both pinned executables are required before the process tier starts anything.
#[must_use]
pub fn binaries() -> (PathBuf, PathBuf) {
    let forgejo =
        temper_test_env::value(&temper_test_env::FORGEJO).expect("TEMPER_TEST_FORGEJO must name the pinned Forgejo");
    let runner = temper_test_env::value(&temper_test_env::FORGEJO_RUNNER)
        .expect("TEMPER_TEST_FORGEJO_RUNNER must name the pinned runner");
    (forgejo.into(), runner.into())
}
/// Writes the process tier's owned setup and engine configuration without starting a process.
#[must_use]
pub fn tier_configuration(directory: &Path) -> std::net::SocketAddr {
    tier_configuration_with_runner(directory, true)
}

pub(super) fn tier_configuration_with_runner(directory: &Path, runner: bool) -> std::net::SocketAddr {
    let owned = Owned::tier();
    super::lay_configuration(
        directory,
        &super::Forge::Throwaway {
            forgejo: &owned.forgejo_binary,
            api: owned.forgejo,
            git: format!("http://{}", owned.forgejo),
        },
    );
    setup(
        directory,
        &Names {
            forgejo: &owned.forgejo_binary,
            runner: runner.then_some(owned.runner_binary.as_path()),
            port: owned.forgejo.port(),
            bot: "temper",
            person: "ada",
        },
    );
    owned.forgejo
}

/// The complete owned deployment and its non-secret files, as the walk server's step 1 writes them (temper help server).
pub const EXAMPLE: &[u8] = temper_service_core::startup::OWNED.as_bytes();
/// The example's three listeners, provider, binaries and optional agent review.
pub struct Owned {
    pub forgejo: SocketAddr,
    pub clients: SocketAddr,
    pub webhooks: SocketAddr,
    pub llm: SocketAddr,
    pub forgejo_binary: PathBuf,
    pub runner_binary: PathBuf,
    pub review: bool,
}
impl Owned {
    #[must_use]
    pub fn example() -> Self {
        Self {
            forgejo: "127.0.0.1:3000".parse().expect("example Forgejo"),
            clients: "127.0.0.1:7100".parse().expect("example clients"),
            webhooks: "127.0.0.1:7101".parse().expect("example webhooks"),
            llm: "127.0.0.1:0".parse().expect("fake peer"),
            forgejo_binary: "/opt/forgejo/forgejo".into(),
            runner_binary: "/opt/forgejo/forgejo-runner".into(),
            review: true,
        }
    }
    #[must_use]
    pub fn tier() -> Self {
        let [forgejo] = super::free_addresses(&[]);
        Self::beside(forgejo)
    }
    #[must_use]
    pub fn beside(forgejo: SocketAddr) -> Self {
        let (forgejo_binary, runner_binary) = binaries();
        let [clients, webhooks] = super::free_addresses(&[forgejo]);
        Self { forgejo, clients, webhooks, forgejo_binary, runner_binary, review: false, ..Self::example() }
    }
}
/// Each value the example names and the test's own in its place; the runner's path goes before Forgejo's,
/// which prefixes it.
fn stand_ins(owned: &Owned) -> [(&'static str, String); 2] {
    [("127.0.0.1:7100", owned.clients.to_string()), ("127.0.0.1:7101", owned.webhooks.to_string())]
}
/// One shipped file with the test's values; a value the example no longer names is refused rather than kept.
fn edited(bytes: &[u8], owned: &Owned) -> String {
    let text = std::str::from_utf8(bytes).expect("example UTF-8").to_owned();
    stand_ins(owned).iter().fold(text, |text, (needle, value)| {
        assert!(
            std::str::from_utf8(EXAMPLE).expect("example UTF-8").contains(needle),
            "the owned example names {needle}"
        );
        text.replace(needle, value)
    })
}
fn example_value(owned: &Owned) -> serde_json::Value {
    let mut value: serde_json::Value = serde_json::from_str(&edited(EXAMPLE, owned)).expect("owned JSON");
    let providers = temper_agent_fixtures::providers::input(&mut value);
    providers["providers"].as_array_mut().expect("providers").truncate(1);
    providers["endpoints"].as_array_mut().expect("endpoints").truncate(1);
    providers["endpoints"][0]["address"] = serde_json::json!({"socket":owned.llm.to_string()});
    value
}
#[must_use]
pub fn application(owned: &Owned) -> serde_json::Value {
    example_value(owned)["application"].take()
}
/// The owned example's served file has only its two listener values.
#[must_use]
pub fn example_file(owned: &Owned) -> temper_config_shell::File {
    temper_config_shell::File { listen: Some(owned.clients), webhooks: Some(owned.webhooks), ..Default::default() }
}

/// The machine configuration used to start the owned example, without a kept forge.
#[must_use]
pub fn example_read() -> temper_config_shell::Read {
    let shape = temper_config_shell::Shape::Standalone;
    super::configuration::parse(&temper_config_shell::render(&example_file(&Owned::example()), shape), shape)
}

/// The owned example's named-file inventory before any forge is kept.
#[must_use]
pub fn example_files() -> temper_service::settings::Files {
    let mut entries = skein_lib::List::with_capacity(2);
    for (name, bytes) in [(b"root.der".as_slice(), skein_tls_kit::pki::ROOT), (b"worker.secret", EXAMPLE_WORKER_SECRET)]
    {
        entries.push((name.into(), skein_lib::Secret::new(bytes.into()))).expect("owned inventory count");
    }
    temper_service::settings::Files { entries }
}

const EXAMPLE_WORKER_SECRET: &[u8] = b"worker-secret\n";

fn example_start(directory: &Path, owned: &Owned) -> (Vec<u8>, Box<[jig_protocol_config::ProviderSetting]>) {
    let mut value = example_value(owned);
    value["workers"][0]["secret"] = "worker.secret".into();
    for endpoint in temper_agent_fixtures::providers::input(&mut value)["endpoints"].as_array_mut().expect("endpoints")
    {
        if endpoint["transport"] == "tls" {
            endpoint["server_name"] = "skein.test".into();
            endpoint["trust"] = serde_json::json!(directory.join("root.der"));
        }
    }
    let providers = temper_agent_fixtures::providers::take(&mut value).expect("example providers");
    let document = serde_json::to_string(&value)
        .expect("example JSON")
        .replace("/home/me/temper", directory.to_str().expect("deployment path"))
        .replace("/usr/local/bin/temper", "/fixture/temper-box")
        .into_bytes();
    (document, providers)
}
/// The files the walk server copies before its start (temper help server) and private forge credentials.
pub fn lay(directory: &Path, owned: &Owned) {
    let path = directory.join("secrets");
    fs::create_dir_all(&path).expect("example directory");
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).expect("private directory");
    super::write_private(&directory.join("root.der"), skein_tls_kit::pki::ROOT);
    if let Some(bytes) = owned_landing_settings(owned) {
        write_landing_settings(directory, &bytes);
    }
    super::write_private(&directory.join("worker.secret"), EXAMPLE_WORKER_SECRET);
}

/// The strings the service counts, at checked bounds; these paths are never opened.
pub struct Bounded {
    figures: Option<jig_protocol_worker_wire::Figures>,
    given: temper_service::stock::Given,
    pub document: Vec<u8>,
    limits: temper_playground::documents::Configuration,
    pub files: temper_service::settings::Files,
    pub agent: temper_service::settings::Agent,
    pub seeds: temper_service::settings::Seeds,
    setup: temper_forge_setup::check::Checked,
    forges: Box<[temper_service::ForgeRuntime]>,
}
impl Bounded {
    #[must_use]
    pub fn forges(&self) -> skein_lib::List<temper_service::ForgeRuntime> {
        use skein_forge_connection::settings::Transport;
        let mut forges = skein_lib::List::with_capacity(u32::try_from(self.forges.len()).expect("forge count"));
        for forge in &self.forges {
            let transport = match &forge.transport {
                Transport::Plaintext { name } => Transport::Plaintext { name: name.clone() },
                Transport::Tls { server_name, trust } => {
                    Transport::Tls { server_name: server_name.clone(), trust: trust.clone() }
                }
            };
            forges
                .push(temper_service::ForgeRuntime {
                    log_family: None,
                    log_origins: skein_lib::List::with_capacity(0),
                    number: forge.number,
                    address: forge.address,
                    transport,
                })
                .expect("configured forge count");
        }
        forges
    }
    #[must_use]
    pub fn accounts(&self) -> temper_service::AccountsRuntime {
        super::admission::accounts(&self.given)
    }
    /// Admission without constructing a service, for both split and standalone profiles.
    pub fn admission(&self) -> Result<(), temper_service::startup::Problems> {
        let value: serde_json::Value = serde_json::from_slice(&self.document).expect("profile JSON");
        if let Some(figures) = &self.figures {
            let mut part = temper_worker_service::startup::worker_part(
                &self.document,
                &jig_protocol_config::Directories::working(),
                None,
                &[],
            )
            .expect("worker fixture");
            let checked = temper_worker_service::figures::apply(&mut part, figures.clone()).and_then(|_| {
                temper_worker_service::startup::worker::check_worker_part(&mut part, &self.files, &self.agent)
            });
            return checked.map_err(|found| {
                let mut result = temper_service::startup::Problems::empty();
                for problem in found.problems.into_boxed() {
                    result.push_file(problem.path, problem.what.extend(), problem.file);
                }
                result.past = found.past;
                result
            });
        }
        temper_service::startup::checked_start_with_limits(
            &self.document,
            &jig_protocol_config::Directories::working(),
            &self.files,
            Some(&self.agent),
            &self.seeds,
            self.forges(),
            value.get("engine").map(|_| &self.setup),
            &self.given,
            None,
            &self.limits.jig,
            &self.limits.limits,
            &[],
        )
        .map(|_| ())
    }

    pub fn startup(&self, document: &[u8]) -> Result<temper_service::Service, temper_service::startup::Problems> {
        let checked = temper_service::startup::checked_start_with_limits(
            document,
            &jig_protocol_config::Directories::working(),
            &self.files,
            Some(&self.agent),
            &self.seeds,
            self.forges(),
            Some(&self.setup),
            &self.given,
            None,
            &self.limits.jig,
            &self.limits.limits,
            &[],
        )?;
        temper_service::startup::from_checked(
            checked,
            &self.files,
            Some(&self.agent),
            &self.seeds,
            Some(self.accounts()),
            Some(temper_service::WorkerRuntime {
                reach: Err(b"stock fence not prepared".as_slice().into()),
                root: skein_io::kernel::Fd::new(9),
                path: b"/worker".as_slice().into(),
                agent: temper_playground::documents::pinned_agent(),
            }),
            None,
            None,
            Box::new([]),
        )
    }
}
/// One owned forge's longest base; small's token bound; two worker paths and two program paths.
#[must_use]
pub fn bounded(directory: &Path) -> Bounded {
    bounded_owned(directory, false)
}

/// The shipped owned form has file-free access.
#[must_use]
pub fn bounded_records(directory: &Path) -> Bounded {
    bounded_owned(directory, true)
}

fn bounded_owned(directory: &Path, records: bool) -> Bounded {
    let owned = Owned { forgejo: "127.255.255.254:65535".parse().expect("longest owned forge"), ..Owned::example() };
    let (document, providers) = example_start(directory, &owned);
    let value: serde_json::Value = serde_json::from_slice(&document).expect("example JSON");
    if records {
        // Startup has no setup directory or handover until a forge is kept.
        assert!(value["application"].get("setup").is_none());
    }
    let given = temper_agent_fixtures::providers::given_with(providers, Some(([127, 0, 0, 1], 8370).into()));
    let mut composed = temper_agent_fixtures::with_providers(&value, &given.running());
    local_program(&mut composed, directory);
    bounded_document(
        directory,
        temper_playground::documents::Configuration::from_jig(value),
        given,
        composed,
        b"worker-secret\n",
        temper_service::ForgeRuntime {
            log_family: None,
            log_origins: skein_lib::List::with_capacity(0),
            number: 1,
            address: owned.forgejo,
            transport: skein_forge_connection::settings::Transport::Plaintext { name: None },
        },
    )
}

/// Init's own document and agent, with the same counted paths at their bounds.
#[must_use]
pub fn bounded_template(directory: &Path) -> Bounded {
    bounded_template_profile(directory, None)
}

/// The reference overlays init's document (temper/docs/design/protocol/configuration/reference.md).
#[must_use]
pub fn bounded_reference(directory: &Path) -> Bounded {
    bounded_template_profile(directory, Some(temper_docs::reference::ROOM.as_bytes()))
}

fn merge_profile(value: &mut serde_json::Value, overlay: serde_json::Value) {
    match (value, overlay) {
        (serde_json::Value::Object(members), serde_json::Value::Object(overrides)) => {
            for (name, value) in overrides {
                merge_profile(members.entry(name).or_insert(serde_json::Value::Null), value);
            }
        }
        (value, overlay) => *value = overlay,
    }
}

fn bounded_template_profile(directory: &Path, room: Option<&[u8]>) -> Bounded {
    use temper_init::{Content, Directories, Facts};
    use temper_service_core::derived::{LIVE_GOALS, STOCK, TOOL_PAYLOAD_FLOOR};
    let answer = temper_init::files(
        &Facts {
            binary: b"/usr/local/bin/temper",
            git: Some(b"/usr/bin/git"),
            claude: Some(b"/usr/bin/claude"),
            login: Some(b"ada"),
        },
        &Directories { config: directory.as_os_str().as_bytes(), data: directory.as_os_str().as_bytes() },
        &[7; 32],
    )
    .expect("template files");
    let worker_secret = answer
        .files
        .iter()
        .find_map(|file| match &file.content {
            Content::Bytes { bytes, .. } if file.name == b"worker.secret" => Some(bytes.as_ref()),
            Content::Bytes { .. } | Content::Link { .. } => None,
        })
        .expect("init worker secret");
    let value: serde_json::Value =
        serde_json::from_slice(&temper_config_shell::init_document(false)).expect("init start");
    let given = temper_agent_fixtures::providers::given_with(
        temper_service::stock::providers(),
        Some(([127, 0, 0, 1], 8370).into()),
    );
    let mut agent =
        temper_agent_fixtures::with_figures(&value, &temper_service::stock::agents(), directory, &given.running());
    let mut limits_document = value.clone();
    let mut sources = STOCK;
    let given = if let Some(room) = room {
        let room: serde_json::Value = serde_json::from_slice(room).expect("reference room");
        sources.payload = u32::try_from(room["agent"]["tool_payload"].as_u64().expect("reference payload"))
            .expect("reference payload fits u32");
        agent["profile"]["declared"]["tool_payload"] = sources.payload.into();
        for endpoint in agent["endpoints"].as_array_mut().expect("init endpoints") {
            endpoint["limits"]["output"] = room["agent"]["output"].clone();
        }
        let setting = temper_agent_fixtures::compose_setting(&mut limits_document, &agent, &given.running(), directory);
        agent = temper_agent_fixtures::with_figures(&value, &setting.figures, directory, &setting.providers);
        sources.turn = temper_playground::documents::turn_bounds::turn_body(&agent);
        merge_profile(&mut limits_document["engine"]["limits"], room["worker"]["limits"].clone());
        if let Some(application) = room.get("application") {
            merge_profile(&mut limits_document["application"], application.clone());
        }
        temper_agent_fixtures::providers::given_with(setting.providers, Some(([127, 0, 0, 1], 8370).into()))
    } else {
        given
    };
    local_program(&mut agent, directory);

    let (trust, _) = skein_tls::Config::from_der(&[skein_tls_kit::pki::ROOT.into()], &[]).expect("fixture trust");
    let (jig, own) = temper_service::limits::base(LIVE_GOALS, TOOL_PAYLOAD_FLOOR, sources).expect("agent-derived base");
    bounded_document(
        directory,
        temper_playground::documents::Configuration::from_jig_over(limits_document, &jig, &own),
        given,
        agent,
        worker_secret,
        temper_service::ForgeRuntime {
            log_family: None,
            log_origins: skein_lib::List::with_capacity(0),
            number: 2,
            address: "127.255.255.254:65535".parse().expect("resolved GitHub stand-in"),
            transport: skein_forge_connection::settings::Transport::Tls {
                server_name: skein_tls::Name::new("api.github.com").expect("GitHub name"),
                trust,
            },
        },
    )
}

/// Checked-in process fixture profile with local destinations and synthetic named files.
/// Numeric allowances and policies are left exactly as shipped.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "the profile fixture reads its separate provider inputs beside the existing engine and worker inputs"
)]
pub fn deployment_profile(directory: &Path, source: &Path) -> Bounded {
    let label = source.display();
    let render = |path: &Path| {
        let text = fs::read_to_string(path).expect("profile source");
        let text = text.replace("{{", "{").replace("}}", "}");
        let mut text = text;
        for name in ["box", "engine", "w1", "w2", "forge", "llm"] {
            text = text.replace(&format!("{{proc.{name}.dir}}"), directory.to_str().expect("fixture path"));
        }
        for (name, value) in [
            ("{port.forgejo}", "3000"),
            ("{proc.forge.ready.address}", "127.0.0.1:3000"),
            ("{proc.llm.ready.address}", "127.0.0.1:9000"),
            ("{proc.engine.ready.workers}", "127.0.0.1:7000"),
            ("{artifact.temper}", "/fixture/temper"),
            ("{artifact.git}", "/fixture/git"),
            ("{program.forgejo}", "/fixture/forgejo"),
            ("{program.forgejo-runner}", "/fixture/runner"),
        ] {
            text = text.replace(name, value);
        }
        if path.file_name().is_some_and(|name| name == temper_config_shell::FILE) {
            let shape = if path.parent().expect("template shape").ends_with("engine") {
                temper_config_shell::Shape::EngineAlone
            } else {
                temper_config_shell::Shape::WorkerAlone
            };
            let facts =
                temper_config_shell::Facts { login: "ada".into(), hostname: "fixture".into(), provider_key: false };
            serde_json::from_slice(
                &temper_config_shell::parse(text.as_bytes(), shape, &facts).expect("rendered profile file").document,
            )
            .expect("profile start")
        } else {
            serde_json::from_str::<serde_json::Value>(&text).expect("rendered profile JSON")
        }
    };
    let family = if source.file_name().is_some_and(|name| name == temper_config_shell::FILE) {
        source.parent().expect("shape directory").parent().expect("profile family")
    } else {
        source.parent().expect("profile family")
    };
    let value = render(source);
    let mut engine = if value.get("engine").is_some() {
        value.clone()
    } else {
        render(&family.join("engine").join(temper_config_shell::FILE))
    };
    let providers = family.join("providers.json");
    if providers.is_file() {
        let value = render(&providers);
        let bytes = serde_json::to_vec(&value).expect("rendered providers");
        engine["world_providers"] =
            temper_agent_fixtures::providers::flat(&temper_agent_fixtures::providers::parse(&bytes));
    }
    let figures = if value.get("engine").is_none() { Some(super::cluster::figures(&engine)) } else { None };
    let mut agent = super::cluster::agent_configuration(&engine, directory);
    let agent = prepare_local_agent(&mut agent, "127.0.0.1:9000");
    let mut clean_engine = engine.clone();
    let providers =
        temper_agent_fixtures::providers::take(&mut clean_engine).unwrap_or_else(temper_service::stock::providers);
    let given = temper_agent_fixtures::providers::given_with(providers, None);
    let value = if value.get("engine").is_some() { clean_engine } else { value };
    let document = serde_json::to_vec(&value).expect("profile JSON");
    let (files, setup, forges) = if value.get("engine").is_some() {
        let named =
            temper_service::startup::named_with(&document, &jig_protocol_config::Directories::working(), &given)
                .unwrap_or_else(|why| {
                    panic!("{label}: {}", String::from_utf8_lossy(&temper_service::startup::lines(&why)))
                });
        let setup = checked_setup(&document, &named);
        let mut forges = skein_lib::List::with_capacity(u32::try_from(named.forges.len()).expect("forges"));
        for forge in &named.forges {
            forges
                .push(temper_service::ForgeRuntime {
                    log_family: None,
                    log_origins: skein_lib::List::with_capacity(0),
                    number: forge.number,
                    address: "127.0.0.1:3000".parse().expect("fake forge"),
                    transport: skein_forge_connection::settings::Transport::Plaintext { name: None },
                })
                .expect("forge count");
        }
        (named.files, setup, forges.into_boxed())
    } else {
        let part =
            temper_service::startup::worker_part(&document, &jig_protocol_config::Directories::working(), None, &[])
                .unwrap_or_else(|why| {
                    panic!("{label}: {}", String::from_utf8_lossy(&temper_service::startup::lines(&why)))
                });
        (
            part.files,
            temper_forge_setup::check::Checked {
                fetch_bytes: 0,
                setup: temper_forge_setup::setup::Setup { entries: Box::new([]) },
                limits: temper_forge_setup::limits::stock(),
            },
            Box::<[temper_service::ForgeRuntime]>::default(),
        )
    };
    let mut entries = skein_lib::List::with_capacity(u32::try_from(files.len()).expect("named files"));
    for file in files {
        let bytes = if file.path.ends_with(b".user") || file.path.ends_with(b"/user") {
            b"42".as_slice()
        } else {
            b"fixture".as_slice()
        };
        entries.push((file.path, skein_lib::Secret::new(bytes.into()))).expect("named file count");
    }
    Bounded {
        figures,
        limits: temper_playground::documents::Configuration::from_jig(value),
        given,
        document,
        agent,
        setup,
        forges,
        files: temper_service::settings::Files { entries },
        seeds: temper_service::settings::Seeds {
            first_link: temper_service::settings::FirstLink::Drawn,
            link_secret: None,
            local_secret: None,
            deployment: [7; 16],
            installation: [8; 16],
            seed: 7,
            crypto: skein_lib::Secret::new(Box::new([9; 32])),
        },
    }
}

fn local_program(agent: &mut serde_json::Value, directory: &Path) {
    agent["programs"] =
        serde_json::json!({"claude_code":{"path":"/fixture/claude","directory":directory.join("programs")}});
}

fn prepare_local_agent(agent: &mut serde_json::Value, address: &str) -> temper_service::settings::Agent {
    // Keep every Smith profile/model declaration; only destinations are local.
    for endpoint in agent["endpoints"].as_array_mut().expect("endpoints") {
        endpoint["address"] = address.into();
        endpoint["transport"] = "plaintext".into();
        let endpoint = endpoint.as_object_mut().expect("endpoint");
        for name in ["server_name", "trust_der", "trust"] {
            endpoint.remove(name);
        }
    }
    temper_worker_shell::agent::prepare_bytes_with(
        serde_json::to_vec(agent).expect("agent JSON").into_boxed_slice(),
        &mut std::io::sink(),
        |_| Ok(()),
    )
    .expect("ordinary agent declarations")
    .agent
}

fn bounded_document(
    directory: &Path,
    limits: temper_playground::documents::Configuration,
    given: temper_service::stock::Given,
    mut generated: serde_json::Value,
    worker_secret: &[u8],
    forge: temper_service::ForgeRuntime,
) -> Bounded {
    use skein_lib::{List, Secret};
    use temper_service::settings::{Files, PROGRAM_PATH_BYTES, Seeds};
    let path = format!("/{}", "p".repeat(PROGRAM_PATH_BYTES - 1));
    let document = serde_json::to_vec(&limits).expect("bounded JSON");
    let named = temper_service::startup::named_with(&document, &jig_protocol_config::Directories::working(), &given)
        .expect("bounded example named");
    let mut forges = List::with_capacity(u32::try_from(named.forges.len()).expect("forge count"));
    for local in &named.forges {
        if local.number != forge.number {
            let jig_protocol_config::Address::Addr(address) = &local.api else {
                panic!("additional bounded forges have socket addresses")
            };
            assert!(matches!(local.transport, temper_service::startup::Transport::Plaintext));
            forges
                .push(temper_service::ForgeRuntime {
                    log_family: None,
                    log_origins: skein_lib::List::with_capacity(0),
                    number: local.number,
                    address: address.socket().expect("local forge socket"),
                    transport: skein_forge_connection::settings::Transport::Plaintext { name: None },
                })
                .expect("configured forge count");
        }
    }
    if !named.forges.is_empty() {
        forges.push(forge).expect("primary forge");
    }
    let mut agent = prepare_local_agent(&mut generated, "127.0.0.1:8370");
    assert_eq!(agent.programs.len(), 1, "owned example declares Claude Code");
    agent.programs[0].path = path.as_bytes().into();
    agent.programs[0].directory = path.as_bytes().into();
    let setup = checked_setup(&document, &named);
    let named_files = named.files.into_vec();
    let mut entries = List::with_capacity(u32::try_from(named_files.len()).expect("file count"));
    let token_bytes = temper_limits_fixtures::small().forge_component.token_bytes;
    let trust = directory.join("root.der");
    for file in named_files {
        let bytes = match file.path.as_ref() {
            b"forge-1/api_token" | b"demo/forge/api_token" | b"forge-3/api_token" => {
                vec![b't'; usize::try_from(token_bytes).expect("token bound")]
            }
            b"forge-1/user" | b"demo/forge/user" | b"forge-3/user" => b"42".to_vec(),
            b"forge-1/webhook_secret" | b"demo/forge/webhook_secret" | b"forge-3/webhook_secret" => {
                b"webhook-secret".to_vec()
            }
            b"demo/forge/admin_token" => b"0123456789abcdef0123456789abcdef01234567".to_vec(),
            name if name.ends_with(b"/admin_token") => vec![b't'; usize::try_from(file.max).expect("handover bound")],
            b"forge-1/git_token" | b"demo/forge/git_token" | b"forge-3/git_token" => b"git-token".to_vec(),
            b"worker.secret" => worker_secret.to_vec(),
            name if name == trust.as_os_str().as_bytes() => skein_tls_kit::pki::ROOT.to_vec(),
            name => panic!("no composed bytes for {}", String::from_utf8_lossy(name)),
        };
        entries.push((file.path, Secret::new(bytes.into_boxed_slice()))).expect("named file count");
    }
    Bounded {
        figures: None,
        limits,
        given,
        document,
        setup,
        files: Files { entries },
        agent,
        seeds: Seeds {
            deployment: [7; 16],
            installation: [8; 16],
            seed: 7,
            crypto: Secret::new(Box::new([9; 32])),
            first_link: temper_service::settings::FirstLink::Drawn,
            link_secret: None,
            local_secret: None,
        },
        forges: forges.into_boxed(),
    }
}

// Machine startup has no document forge entries to cross-check.
fn checked_setup(_bytes: &[u8], named: &temper_service::Named) -> temper_forge_setup::check::Checked {
    let overrides: Vec<_> = named.overrides.iter().filter(|(name, _)| name.starts_with(b"setup.")).cloned().collect();
    let (limits, fetch_bytes) = temper_forge_setup::check::limits(&overrides).expect("setup limits");
    temper_forge_setup::check::Checked {
        limits,
        fetch_bytes,
        setup: temper_forge_setup::Setup { entries: Box::new([]) },
    }
}

/// Adopt's stand-in (skein/docs/design/forge/setup/forgejo.md, 1.5 and 1.8).
/// Uses the kept webhook secret, drawing one only when absent.
/// Uses the person's token because preparation's admin token carries no write:repository.
pub fn adopt(
    directory: &Path,
    instance: &skein_throwaway_forgejo::Instance,
    person: &skein_throwaway_forgejo::Token,
    listener: Option<SocketAddr>,
) {
    use skein_throwaway_forgejo::Outgoing;
    let response = instance
        .exchange(&Outgoing::json(
            "PUT",
            "/api/v1/repos/acme/widget/collaborators/temper",
            Some(person),
            br#"{"permission":"write"}"#,
        ))
        .expect("collaborator answers");
    assert_eq!(response.status, 204, "bot collaborator");
    if let Some(listener) = listener {
        let path = directory.join("forge-1/webhook_secret");
        let secret = match fs::read_to_string(&path) {
            Ok(secret) => secret,
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => {
                let seed = skein_shell::crypto_seed().expect("hook entropy");
                let mut secret = String::with_capacity(64);
                for byte in seed.expose() {
                    for nibble in [byte / 16, byte % 16] {
                        secret.push(char::from(b"0123456789abcdef"[usize::from(nibble)]));
                    }
                }
                super::write_private(&path, secret.as_bytes());
                secret
            }
            Err(why) => panic!("kept hook secret unreadable: {why}"),
        };
        let events: Vec<_> = skein_forge::forgejo::delivery::SUBSCRIBED
            .iter()
            .map(|event| std::str::from_utf8(event).expect("event name"))
            .collect();
        let body = serde_json::to_vec(&serde_json::json!({"type":"forgejo", "config":{
            "url":format!("http://{listener}/hooks/1"), "content_type":"json", "secret":secret},
            "events":events, "active":true}))
        .expect("hook JSON");
        let response = instance
            .exchange(&Outgoing::json("POST", "/api/v1/repos/acme/widget/hooks", Some(person), &body))
            .expect("hook answers");
        assert_eq!(response.status, 201, "repository hook");
    }
}

/// The walk server's no-review fixture uses the ordinary producer.
#[must_use]
pub fn owned_landing_settings(owned: &Owned) -> Option<Vec<u8>> {
    (!owned.review).then(|| producer_landing_settings_bytes(1))
}

pub(super) fn write_landing_settings(directory: &Path, bytes: &[u8]) {
    super::write_private(&directory.join("native-landing-settings.json"), bytes);
}

/// Select the fixture's producer charter; the home file holds its no-review rule.
#[must_use]
pub fn producer_landing_settings_bytes(producer: u64) -> Vec<u8> {
    let value = serde_json::json!({"items":[{"setting":{"kind":"forge-charter","number":1},"set":producer}]});
    serde_json::to_vec(&value).expect("native producer settings")
}

/// The fixture's home rule replaces stock review but keeps CI and freshness.
/// Turn stories also use the gate named in the repository's `.temper/ci.toml`.
#[must_use]
pub fn no_review_landing(turn_batch: Option<u16>) -> String {
    let mut file = String::from(
        "format = 1\n\n[[rules]]\npattern = { segments = [\"branch\"], last = \"open\", value = \"\" }\n\
         enforce = true\nci = true\nup_to_date = true\n",
    );
    if let Some(batch) = turn_batch {
        use std::fmt::Write;
        writeln!(file, "gates = [{{ number = 1, blocking = true, freshness = \"clean\" }}]\n\n[landing]\nby = \"turn\"\nbatch = {batch}")
            .expect("writing a String");
    }
    file
}
