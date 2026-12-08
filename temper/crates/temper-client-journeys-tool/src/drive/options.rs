//! Preflight and pure program plans (client/drive.md, 2.1–2.3).
use crate::EnvironmentEntry;
use std::{
    ffi::{OsStr, OsString},
    fs, io,
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
};
#[derive(Clone, Debug)]
pub struct Options {
    pub bin: PathBuf,
    pub bundle: Option<PathBuf>,
    pub deployment: Option<PathBuf>,
    pub scratch: PathBuf,
    pub scripts: Vec<PathBuf>,
    pub strict: bool,
    pub ctl: bool,
    pub journey: bool,
    pub widths: Vec<u32>,
    pub ports: Option<String>,
    pub files: Option<PathBuf>,
}
impl Options {
    pub fn parse(arguments: &[Box<[u8]>]) -> Result<Self, String> {
        let (mut bin, mut bundle, mut scratch) = (None, None, None);
        let mut scripts = vec![];
        let mut strict = false;
        let mut ctl = false;
        let mut journey = false;
        let mut widths = None;
        let mut ports = None;
        let mut files = None;
        let mut deployment = None;
        let mut args = arguments.iter();
        while let Some(argument) = args.next() {
            let target = match argument.as_ref() {
                b"--journey" if !journey => {
                    journey = true;
                    continue;
                }
                b"--widths" if widths.is_none() => {
                    let value = args.next().ok_or("missing --widths LIST")?;
                    widths = Some(parse_widths(&String::from_utf8_lossy(value))?);
                    continue;
                }
                b"--ctl" if !ctl => {
                    ctl = true;
                    continue;
                }
                b"--strict" if !strict => {
                    strict = true;
                    continue;
                }
                b"--ports" if ports.is_none() => {
                    let value = args.next().ok_or("missing --ports LIST")?;
                    let list = String::from_utf8_lossy(value);
                    parse_ports(&list)?;
                    ports = Some(list.into_owned());
                    continue;
                }
                b"--deployment" => &mut deployment,
                b"--files" => &mut files,
                b"--bin" => &mut bin,
                b"--bundle" => &mut bundle,
                b"--scratch" => &mut scratch,
                b"--scripts" => {
                    scripts.push(path_arg(&mut args, "--scripts FILE")?);
                    continue;
                }
                other => return Err(format!("unknown or repeated drive option {}", String::from_utf8_lossy(other))),
            };
            if target.is_some() {
                return Err(format!("repeated {}", String::from_utf8_lossy(argument)));
            }
            *target = Some(path_arg(&mut args, &format!("{} DIR", String::from_utf8_lossy(argument)))?);
        }
        validate_journey(journey, ctl, widths.is_some())?;
        let bin = bin.ok_or("missing --bin DIR")?;
        if deployment.is_some() {
            if ports.is_none() {
                return Err("--deployment requires --ports LIST".into());
            }
        } else if bundle.is_none() {
            return Err("missing --bundle DIR".into());
        }
        Ok(Self {
            bin,
            bundle,
            deployment,
            scratch: scratch.ok_or("missing --scratch DIR")?,
            scripts,
            strict,
            ctl,
            journey,
            widths: widths.unwrap_or_default(),
            ports,
            files,
        })
    }
}
fn validate_journey(journey: bool, ctl: bool, widths: bool) -> Result<(), String> {
    if journey && ctl {
        return Err("--journey cannot be used with --ctl".into());
    }
    if widths && !journey {
        return Err("--widths requires --journey".into());
    }
    Ok(())
}
fn parse_widths(list: &str) -> Result<Vec<u32>, String> {
    let why = || format!("--widths {list}: expected distinct widths from 320 to 3840, joined by commas");
    let values = list
        .split(',')
        .map(|word| {
            if word.is_empty() || !word.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(why());
            }
            word.parse::<u32>().map_err(|_| why())
        })
        .collect::<Result<Vec<_>, _>>()?;
    if values.iter().any(|width| !(320..=3840).contains(width))
        || values.iter().collect::<std::collections::BTreeSet<_>>().len() != values.len()
    {
        return Err(why());
    }
    Ok(values)
}
pub(super) fn parse_ports(list: &str) -> Result<[u16; 9], String> {
    let why = || format!("--ports {list}: expected nine distinct nonzero ports");
    let values = list.split(',').map(str::parse::<u16>).collect::<Result<Vec<_>, _>>().map_err(|_| why())?;
    if values.contains(&0) || values.iter().collect::<std::collections::BTreeSet<_>>().len() != 9 {
        return Err(why());
    }
    values.try_into().map_err(|_| why())
}
fn path_arg(args: &mut std::slice::Iter<'_, Box<[u8]>>, flag: &str) -> Result<PathBuf, String> {
    let value = args
        .next()
        .filter(|value| !value.is_empty() && !value.starts_with(b"--"))
        .ok_or_else(|| format!("missing {flag}"))?;
    Ok(PathBuf::from(OsStr::from_bytes(value)))
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    Null,
    Bytes(Box<[u8]>),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub environment: Vec<(OsString, OsString)>,
    pub directory: PathBuf,
    pub input: Input,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub options: Options,
    pub chromium: PathBuf,
    pub environment: Vec<(OsString, OsString)>,
    parent: u32,
    pub(super) tui_display: Option<OsString>,
}
impl Plan {
    #[must_use]
    pub fn new(options: Options, chromium: PathBuf, path: &OsStr, parent: u32) -> Self {
        let mut environment = vec![("PATH".into(), path.into())];
        for (key, dir) in [
            ("HOME", "home"),
            ("XDG_STATE_HOME", "state"),
            ("TMPDIR", "tmp"),
            ("XDG_RUNTIME_DIR", "runtime"),
            ("XDG_CONFIG_HOME", "home/config"),
            ("XDG_CACHE_HOME", "home/cache"),
            ("XDG_DATA_HOME", "home/data"),
        ] {
            environment.push((key.into(), options.scratch.join("session").join(dir).into_os_string()));
        }
        Self { options, chromium, environment, parent, tui_display: None }
    }
    #[must_use]
    pub fn box_program(&self) -> Program {
        let mut args = vec![
            "--fake-backends".into(),
            "--bundle".into(),
            self.options.bundle.as_ref().expect("a box takes a bundle").clone().into_os_string(),
        ];
        for (flag, dir) in [("--config", "config"), ("--data", "data"), ("--cache", "cache")] {
            args.extend([flag.into(), self.options.scratch.join(dir).into_os_string()]);
        }
        for script in &self.options.scripts {
            args.extend(["--scripts".into(), script.clone().into_os_string()]);
        }
        if self.options.strict {
            args.push("--strict".into());
        }
        let mut program = self.program("temper-box", args, Input::Null);
        if let Some(ports) = &self.options.ports {
            program.environment.push((
                "TEMPER_INTERNAL_FAKE_BOX_PORTS".into(),
                super::place::Ports::parse(ports).expect("validated ports").list().into(),
            ));
        }
        self.dying_with_session(program, "terminate")
    }
    /// Exec on the session's loop thread, preserving the process identity and its pipes
    /// (`temper/docs/design/testing/fixture-lifetime.md`, 1 and 2).
    pub(super) fn dying_with_session(&self, mut program: Program, signal: &str) -> Program {
        if cfg!(target_os = "linux") {
            let mut args = vec![
                "internal".into(),
                "forge-child".into(),
                "--parent".into(),
                self.parent.to_string().into(),
                "--signal".into(),
                signal.into(),
                "--".into(),
                program.program.into_os_string(),
            ];
            args.append(&mut program.args);
            program.program = self.options.bin.join("temper-box");
            program.args = args;
        }
        program
    }
    #[must_use]
    pub fn ctl(&self, args: &[Box<[u8]>], input: Input) -> Program {
        let mut all = vec!["ctl".into(), self.options.scratch.join("session/ctl").into_os_string()];
        all.extend(args.iter().map(|arg| OsStr::from_bytes(arg).to_os_string()));
        self.program("temper", all, input)
    }
    pub(super) fn tui(&self, origin: &[u8]) -> Result<Program, String> {
        let mut given = self
            .environment
            .iter()
            .map(|(name, value)| (name.as_bytes().into(), value.as_bytes().into()))
            .collect::<Vec<_>>();
        if let Some(display) = &self.tui_display {
            given.push((b"DISPLAY".as_slice().into(), display.as_bytes().into()));
        }
        let mut environment = crate::tui_driver::environment(&given, &self.options.scratch.join("session"))
            .map_err(|why| format!("cannot build TUI environment: {why}"))?;
        for (name, value) in &mut environment {
            if ["XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME"].iter().any(|key| name == key) {
                value.clone_from(
                    &self.environment.iter().find(|(key, _)| key == name).expect("session XDG directory").1,
                );
            }
        }
        let mut program = self.program("temper", vec![OsStr::from_bytes(origin).into()], Input::Null);
        program.environment = environment;
        Ok(program)
    }
    pub(super) fn program(&self, name: &str, args: Vec<OsString>, input: Input) -> Program {
        Program {
            program: self.options.bin.join(name),
            args,
            environment: self.environment.clone(),
            directory: self.options.scratch.clone(),
            input,
        }
    }
    /// A ctl file destination is explicit and remains in the session's scratch.
    pub fn check_ctl_writes(&self, args: &[Box<[u8]>]) -> Result<(), String> {
        for path in destinations(args, &self.options.scratch) {
            if !path.starts_with(&self.options.scratch) {
                return Err(format!("ctl --out {} is outside scratch", path.display()));
            }
        }
        Ok(())
    }
    #[must_use]
    pub fn look(&self, line: u64, width: u32) -> PathBuf {
        self.options.scratch.join(format!("session/looks/{line:04}-{width}.png"))
    }
}
pub(super) fn destinations(args: &[Box<[u8]>], scratch: &Path) -> Vec<PathBuf> {
    args.windows(2)
        .filter(|pair| pair[0].as_ref() == b"--out")
        .map(|pair| {
            let path = scratch.join(OsStr::from_bytes(&pair[1]));
            let mut normalized = PathBuf::new();
            for component in path.components() {
                match component {
                    std::path::Component::ParentDir => {
                        normalized.pop();
                    }
                    std::path::Component::CurDir => {}
                    other => normalized.push(other.as_os_str()),
                }
            }
            normalized
        })
        .collect()
}
pub(super) fn check_destinations(program: &Program, scratch: &Path) -> Result<(), String> {
    let args: Vec<Box<[u8]>> = program.args.iter().map(|arg| arg.as_bytes().into()).collect();
    for path in destinations(&args, scratch) {
        let resolved = if fs::symlink_metadata(&path).is_ok() {
            fs::canonicalize(&path)
        } else {
            path.parent()
                .ok_or_else(|| format!("ctl --out {} has no parent", path.display()))?
                .canonicalize()
                .map(|parent| parent.join(path.file_name().unwrap_or_default()))
        }
        .map_err(|error| format!("ctl --out {}: {error}", path.display()))?;
        if !resolved.starts_with(scratch) {
            return Err(format!("ctl --out {} follows a path outside scratch", path.display()));
        }
    }
    Ok(())
}
pub(super) fn prepare(options: Options, environment: &[EnvironmentEntry]) -> Result<Plan, String> {
    prepare_with(options, environment, skein_shell::process_id(), &mut Disk)
}

pub(super) fn prepare_with(
    mut options: Options,
    environment: &[EnvironmentEntry],
    parent: u32,
    disk: &mut impl PreflightDisk,
) -> Result<Plan, String> {
    validate_journey(options.journey, options.ctl, !options.widths.is_empty())?;
    if !options.widths.is_empty() {
        parse_widths(&options.widths.iter().map(u32::to_string).collect::<Vec<_>>().join(","))?;
    }
    if let Some(files) = &mut options.files {
        *files = absolute(disk, files)?;
        if !disk.facts(files, true).is_ok_and(|facts| facts.directory) {
            return Err(format!("{}: --files needs a directory", files.display()));
        }
    }
    options.bin = absolute(disk, &options.bin)?;
    for name in ["temper-box", "fake-claude", "temper"] {
        executable(disk, &options.bin.join(name))?;
    }
    if let Some(deployment) = &mut options.deployment {
        if options.ports.is_none() {
            return Err("--deployment requires --ports LIST".into());
        }
        for name in ["temper-engine", "temper-worker", "temper-agent"] {
            executable(disk, &options.bin.join(name))?;
        }
        let scratch = absolute(disk, &options.scratch)?;
        let held = disk.facts(&scratch.join("config"), true).is_ok() && disk.facts(&scratch.join("data"), true).is_ok();
        *deployment = if held {
            disk.current_dir().map_err(|why| why.to_string())?.join(&*deployment)
        } else {
            absolute(disk, deployment)?
        };
        if !held && !disk.facts(deployment, true).is_ok_and(|facts| facts.directory) {
            return Err(format!("{}: --deployment needs a directory", deployment.display()));
        }
    } else if options.bundle.is_none() {
        return Err("missing --bundle DIR".into());
    }
    if let Some(bundle) = &mut options.bundle {
        *bundle = absolute(disk, bundle)?;
        if !disk.facts(&bundle.join("index.html"), true).is_ok_and(|facts| facts.file) {
            return Err(format!("{} is not a file", bundle.join("index.html").display()));
        }
    }
    options.scratch = private_scratch(disk, &options.scratch)?;
    for script in &mut options.scripts {
        *script = absolute(disk, script)?;
    }
    let chromium = if options.ctl {
        PathBuf::new()
    } else {
        let chromium =
            crate::table::CHROMIUM.value(environment).ok_or("set SKEIN_TEST_CHROMIUM to the Chromium executable")?;
        let chromium = absolute(disk, Path::new(OsStr::from_bytes(chromium)))?;
        executable(disk, &chromium)?;
        chromium
    };
    let path = OsStr::from_bytes(crate::table::PATH.value(environment).unwrap_or_default());
    let mut plan = Plan::new(options, chromium, path, parent);
    plan.tui_display = environment
        .iter()
        .find(|(name, _)| name.as_ref() == b"DISPLAY")
        .map(|(_, value)| OsStr::from_bytes(value).to_os_string());
    fresh_session(disk, &plan.options.scratch)
        .map_err(|error| format!("cannot prepare {}/session: {error}", plan.options.scratch.display()))?;
    Ok(plan)
}
fn private_scratch(disk: &mut impl PreflightDisk, path: &Path) -> Result<PathBuf, String> {
    let path = absolute(disk, path)?;
    let metadata = disk.facts(&path, true).map_err(|error| format!("{}: {error}", path.display()))?;
    if !metadata.directory || metadata.owner != disk.effective_user() || metadata.mode & 0o077 != 0 {
        return Err(format!("{} is not an owned private scratch directory", path.display()));
    }
    Ok(path)
}

pub(crate) fn stage_chat_files(scratch: &Path) -> Result<(), String> {
    use std::io::Write;
    use temper_client_walk_lines::chat_files;

    // The driver starts temper here; relative paths and saves stay in scratch.
    let path = private_scratch(&mut Disk, scratch)?.join(chat_files::INPUT_NAME);
    fs::File::create_new(&path)
        .and_then(|mut file| file.write_all(chat_files::INPUT_BYTES))
        .map_err(|why| format!("{}: cannot stage the TUI's input: {why}", path.display()))
}

pub(super) struct FileFacts {
    pub(super) directory: bool,
    pub(super) file: bool,
    pub(super) owner: u32,
    pub(super) mode: u32,
}

pub(super) trait PreflightDisk {
    fn canonicalize(&mut self, path: &Path) -> io::Result<PathBuf>;
    fn facts(&mut self, path: &Path, follow: bool) -> io::Result<FileFacts>;
    fn current_dir(&mut self) -> io::Result<PathBuf>;
    fn effective_user(&self) -> u32;
    fn remove_dir_all(&mut self, path: &Path) -> io::Result<()>;
    fn remove_file(&mut self, path: &Path) -> io::Result<()>;
    fn make_session_dir(&mut self, path: &Path) -> io::Result<()>;
    fn link(&mut self, target: &Path, path: &Path) -> io::Result<()>;
    fn make_session_file(&mut self, path: &Path) -> io::Result<()>;
}

struct Disk;

impl PreflightDisk for Disk {
    fn canonicalize(&mut self, path: &Path) -> io::Result<PathBuf> {
        fs::canonicalize(path)
    }

    fn facts(&mut self, path: &Path, follow: bool) -> io::Result<FileFacts> {
        let metadata = if follow { fs::metadata(path) } else { fs::symlink_metadata(path) }?;
        Ok(FileFacts {
            directory: metadata.is_dir(),
            file: metadata.is_file(),
            owner: metadata.uid(),
            mode: metadata.mode(),
        })
    }

    fn current_dir(&mut self) -> io::Result<PathBuf> {
        std::env::current_dir()
    }

    fn effective_user(&self) -> u32 {
        skein_shell::effective_user()
    }

    fn remove_dir_all(&mut self, path: &Path) -> io::Result<()> {
        fs::remove_dir_all(path)
    }

    fn remove_file(&mut self, path: &Path) -> io::Result<()> {
        fs::remove_file(path)
    }

    fn make_session_dir(&mut self, path: &Path) -> io::Result<()> {
        fs::DirBuilder::new().mode(0o700).create(path)?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
    }

    fn link(&mut self, target: &Path, path: &Path) -> io::Result<()> {
        std::os::unix::fs::symlink(target, path)
    }

    fn make_session_file(&mut self, path: &Path) -> io::Result<()> {
        let made = fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(path)?;
        made.set_permissions(fs::Permissions::from_mode(0o600))
    }
}

fn absolute(disk: &mut impl PreflightDisk, path: &Path) -> Result<PathBuf, String> {
    disk.canonicalize(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn executable(disk: &mut impl PreflightDisk, path: &Path) -> Result<(), String> {
    let metadata = disk.facts(path, true).map_err(|error| format!("{}: {error}", path.display()))?;
    if !metadata.file || metadata.mode & 0o111 == 0 {
        return Err(format!("{} is not an executable regular file", path.display()));
    }
    Ok(())
}

fn fresh_session(disk: &mut impl PreflightDisk, scratch: &Path) -> io::Result<()> {
    let session = scratch.join("session");
    match disk.facts(&session, false) {
        Ok(metadata) if metadata.directory => disk.remove_dir_all(&session)?,
        Ok(_) => disk.remove_file(&session)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    for dir in [
        "",
        "home",
        "home/config",
        "home/cache",
        "home/data",
        "state",
        "tmp",
        "runtime",
        "tui-runtime",
        "browser",
        "bin",
        "looks",
    ] {
        disk.make_session_dir(&session.join(dir))?;
    }
    for name in ["xdg-open", "open"] {
        disk.link(Path::new("/usr/bin/true"), &session.join("bin").join(name))?;
    }
    for file in ["lines", "box.log"] {
        disk.make_session_file(&session.join(file))?;
    }
    Ok(())
}
