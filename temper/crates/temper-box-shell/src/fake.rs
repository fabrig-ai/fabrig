//! The deployment and document forms' files and peer loop (protocol/setup/playground.md).
//! The fake box's steps follow temper/docs/design/protocol/setup/box-backends.md, 1.
use crate::directories::jig_directories;
pub(crate) mod check;
mod control;
pub(crate) mod created;
use created::Created;
pub(super) mod disk;
use disk::Native;
pub use disk::{Disk, Metadata};
pub mod git;
mod state;
use skein_fake_peers::{forge as forge_peer, llm as llm_peer, oauth as oauth_peer};
use skein_io::kernel::{Complete, Done, Exit, Fd, Op, Submit};
use skein_lib::{List, Queue, Time, Token, Wall};
use skein_shell::{Fallback, Host as _, Origin, Setting, Settings};
use std::{
    cell::RefCell,
    fs::File,
    io::{self, Write},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    rc::Rc,
};
use temper_engine_domain_forge::playground_story::Story;
use temper_fake::{
    credential::{self, credential},
    demo, forge, limits, llm, oauth,
};

pub const LLM_SETTINGS: Settings = Settings {
    tool: "temper",
    about: "Configure the fake LLM.",
    table: &[
        Setting {
            name: "document",
            value: "FILE",
            about: "The fake LLM's JSON document.",
            fallback: Fallback::Text(""),
            set: skein_shell::Set::Internal,
            twin: None,
            notes: "",
        },
        Setting {
            name: "ready",
            value: "PREFIX",
            about: "Print PREFIX and the bound address once.",
            fallback: Fallback::Text(""),
            set: skein_shell::Set::Internal,
            twin: None,
            notes: "",
        },
        Setting {
            name: "seed",
            value: "N",
            about: "The domain and credential seed, a decimal u64.",
            fallback: Fallback::Text("0"),
            set: skein_shell::Set::Internal,
            twin: None,
            notes: "",
        },
        Setting {
            name: "observations",
            value: "FILE",
            about: "Create the LLM's JSON lines query stream.",
            fallback: Fallback::Text(""),
            set: skein_shell::Set::Internal,
            twin: None,
            notes: "",
        },
        Setting {
            name: "scripts",
            value: "SCRIPTS",
            about: "Replace the document's scripts with this JSON file.",
            fallback: Fallback::Text(""),
            set: skein_shell::Set::Internal,
            twin: None,
            notes: "Requires --document.",
        },
    ],
};
// The box's fake group passes no --seed (protocol/setup/box.md, 3).
pub(super) const FORGE_SEED: &str = "0";

pub const FORGE_SETTINGS: Settings = Settings {
    tool: "temper",
    about: "Configure the fake forge.",
    table: &[
        Setting {
            name: "document",
            value: "FILE",
            about: "The fake forge's JSON document.",
            fallback: Fallback::Text(""),
            set: skein_shell::Set::Internal,
            twin: None,
            notes: "",
        },
        Setting {
            name: "ready",
            value: "PREFIX",
            about: "Print PREFIX and the bound address once.",
            fallback: Fallback::Text(""),
            set: skein_shell::Set::Internal,
            twin: None,
            notes: "",
        },
        Setting {
            name: "seed",
            value: "N",
            about: "The domain and credential seed, a decimal u64.",
            fallback: Fallback::Text(FORGE_SEED),
            set: skein_shell::Set::Internal,
            twin: None,
            notes: "",
        },
        Setting {
            name: "observations",
            value: "FILE",
            about: "Create the forge's JSON lines observation stream.",
            fallback: Fallback::Text(""),
            set: skein_shell::Set::Internal,
            twin: None,
            notes: "",
        },
        Setting {
            name: "state",
            value: "STATE",
            about: "Keep the forge's state across orderly stops.",
            fallback: Fallback::Text(""),
            set: skein_shell::Set::Internal,
            twin: None,
            notes: "A present file must be this user's private single-link regular file. A refused image leaves it unchanged.",
        },
    ],
};
pub const OAUTH_SETTINGS: Settings = Settings {
    tool: "temper",
    about: "Configure the fake OAuth issuer.",
    table: &[
        Setting {
            name: "document",
            value: "FILE",
            about: "The fake OAuth issuer's JSON document.",
            fallback: Fallback::Text(""),
            set: skein_shell::Set::Internal,
            twin: None,
            notes: "",
        },
        Setting {
            name: "ready",
            value: "PREFIX",
            about: "Print PREFIX and the bound address once.",
            fallback: Fallback::Text(""),
            set: skein_shell::Set::Internal,
            twin: None,
            notes: "",
        },
        Setting {
            name: "seed",
            value: "N",
            about: "The signed-in model credential seed, a decimal u64.",
            fallback: Fallback::Text("0"),
            set: skein_shell::Set::Internal,
            twin: None,
            notes: "",
        },
    ],
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Llm,
    Forge,
    Oauth,
}
impl Kind {
    fn command(self) -> &'static str {
        match self {
            Self::Llm => "temper fake llm",
            Self::Forge => "temper fake forge",
            Self::Oauth => "temper fake oauth",
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Source {
    Document(PathBuf),
    Demo { directories: super::Directories },
    Setup { directories: super::Directories, forge: u16 },
}
#[derive(Debug, PartialEq, Eq)]
pub struct Arguments {
    pub kind: Kind,
    pub source: Source,
    pub ready: Option<Box<[u8]>>,
    pub seed: u64,
    pub observations: Option<PathBuf>,
    pub state: Option<PathBuf>,
    pub scripts: Option<PathBuf>,
    pub strict: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Check {
    pub forge: u16,
    pub observations: PathBuf,
    pub store: PathBuf,
}
type Bytes = Box<[u8]>;
type EnvironmentEntry = (Bytes, Bytes);
pub(crate) fn configure(
    row: &skein_shell::Command,
    arguments: &[Bytes],
    environment: &[EnvironmentEntry],
    working: &[u8],
) -> Result<super::Command, String> {
    let (kind, table) = match row.reach {
        skein_shell::Reach::Words(["fake", "git"]) => {
            return Ok(super::Command::FakeGit { arguments: arguments.into() });
        }
        skein_shell::Reach::Words(["fake", "forge", "check"]) => return check_command(arguments, environment, working),
        skein_shell::Reach::Words(["fake", "llm"]) => (Kind::Llm, &LLM_SETTINGS),
        skein_shell::Reach::Words(["fake", "forge"]) => (Kind::Forge, &FORGE_SETTINGS),
        skein_shell::Reach::Words(["fake", "oauth"]) => (Kind::Oauth, &OAUTH_SETTINGS),
        skein_shell::Reach::Words(_) | skein_shell::Reach::RunAs(_) => {
            unreachable!("the command table dispatches fake rows")
        }
    };
    let strict_count =
        if kind == Kind::Llm { arguments.iter().filter(|word| word.as_ref() == b"--strict").count() } else { 0 };
    if strict_count > 1 {
        return Err("invalid arguments: repeated --strict".into());
    }
    let strict = strict_count == 1;
    let filtered: Vec<_> = arguments.iter().filter(|word| !strict || word.as_ref() != b"--strict").cloned().collect();
    let resolved = skein_shell::resolve(table, &filtered, environment).map_err(|why| why.to_string())?;
    let source = if resolved.value(0).origin == Origin::Default {
        if kind == Kind::Oauth {
            return Err("invalid arguments".into());
        }
        let (directories, rest) =
            super::directories::resolve(resolved.rest(), environment, working).map_err(|why| why.to_string())?;
        match kind {
            Kind::Forge => {
                let [number] = rest.as_ref() else {
                    return Err("invalid arguments".into());
                };
                let forge = forge_number(number).map_err(str::to_string)?;
                Source::Setup { directories, forge }
            }
            Kind::Llm => {
                if !rest.is_empty() {
                    return Err("invalid arguments".into());
                }
                Source::Demo { directories }
            }
            Kind::Oauth => unreachable!("OAuth requires a document before resolving directories"),
        }
    } else {
        if let Some(word) = resolved.rest().first() {
            let why = if kind == Kind::Forge {
                "invalid arguments".into()
            } else {
                format!("unexpected argument {}", String::from_utf8_lossy(word))
            };
            return Err(why);
        }
        Source::Document(super::path(&resolved.value(0).bytes).to_path_buf())
    };
    let seed = &resolved.value(2).bytes;
    let seed = std::str::from_utf8(seed)
        .ok()
        .filter(|text| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|text| text.parse::<u64>().ok())
        .ok_or_else(|| "--seed N: expected a decimal u64".to_string())?;
    // skein/docs/design/runtime/shell-startup.md 1.5 has no absent setting; Default alone means absent.
    // In particular --ready "" is a present, empty prefix.
    let ready = if resolved.value(1).origin == Origin::Default { None } else { Some(resolved.value(1).bytes.clone()) };
    let observations = if kind == Kind::Oauth || resolved.value(3).origin == Origin::Default {
        None
    } else {
        Some(super::path(&resolved.value(3).bytes).to_path_buf())
    };
    let scripts = if kind == Kind::Llm && resolved.value(4).origin != Origin::Default {
        if !matches!(source, Source::Document(_)) {
            return Err("--scripts SCRIPTS requires --document FILE".into());
        }
        Some(super::path(&resolved.value(4).bytes).to_path_buf())
    } else {
        None
    };
    let state = if kind == Kind::Forge && resolved.value(4).origin != Origin::Default {
        Some(super::path(&resolved.value(4).bytes).to_path_buf())
    } else {
        None
    };
    Ok(super::Command::Fake {
        arguments: Arguments { kind, source, ready, seed, observations, state, scripts, strict },
    })
}

fn forge_number(number: &[u8]) -> Result<u16, &'static str> {
    std::str::from_utf8(number)
        .ok()
        .filter(|text| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|text| text.parse::<u16>().ok())
        .ok_or("FORGE: expected a forge number, a decimal u16")
}

fn check_command(
    arguments: &[Bytes],
    environment: &[EnvironmentEntry],
    working: &[u8],
) -> Result<super::Command, String> {
    let refused = |why: &str| why.to_string();
    let (directories, rest) =
        super::directories::resolve(arguments, environment, working).map_err(|why| refused(&why.to_string()))?;
    let [number, observations, store] = rest.as_ref() else {
        return Err(refused("expected FORGE OBSERVATIONS STORE"));
    };
    let forge = forge_number(number).map_err(refused)?;
    Ok(super::Command::FakeCheck {
        directories,
        check: Check { forge, observations: super::path(observations).into(), store: super::path(store).into() },
    })
}

/// Creates the peer outputs before readiness. A refused start rolls
/// back only what this invocation created; a running peer leaves every file.
pub(crate) fn run(arguments: &Arguments, playground: demo::Playground) -> Result<u8, String> {
    let (mut host, mut kernel) = start(arguments, playground)?;
    let clock = skein_shell::Clock::new();
    let exit = skein_shell::drive(&mut kernel, &clock, &mut host);
    host.finish(arguments, &mut Native, exit, temper_forge_setup_shell::process::id)
}

/// File and setup facts for the fake's admission.
pub trait Inputs: Disk {
    fn document(&mut self, path: &Path, bound: u32) -> Result<Box<[u8]>, skein_shell::Unread>;
    fn private_file(&mut self, path: &Path, bound: u32) -> Result<skein_lib::Secret, skein_shell::Unread>;
    fn forge_entry(
        &mut self,
        directories: &super::Directories,
        forge: u16,
        story: &Story,
    ) -> Result<temper_forge_setup::setup::Entry, String>;
}
impl Inputs for Native {
    fn document(&mut self, path: &Path, bound: u32) -> Result<Box<[u8]>, skein_shell::Unread> {
        skein_shell::read_file(path, bound)
    }
    fn private_file(&mut self, path: &Path, bound: u32) -> Result<skein_lib::Secret, skein_shell::Unread> {
        skein_shell::read_private_file(path, bound, self.user())
    }
    fn forge_entry(
        &mut self,
        directories: &super::Directories,
        forge: u16,
        story: &Story,
    ) -> Result<temper_forge_setup::setup::Entry, String> {
        forge_entry(directories, forge, story)
    }
}

fn read_document(inputs: &mut impl Inputs, path: &Path, bound: u32) -> Result<Box<[u8]>, String> {
    inputs.document(path, bound).map_err(|why| format!("{}: {}", path.display(), super::unread(why)))
}
/// The box's group selects its machine kind (temper/docs/design/protocol/setup/box.md, 1).
fn forge_entry(
    directories: &super::Directories,
    forge: u16,
    story: &Story,
) -> Result<temper_forge_setup::setup::Entry, String> {
    super::forge::entry(directories, forge, Some(story))
}
struct ForgeStart {
    document: forge::Document,
    token: [u8; 40],
    laid_image: Option<PathBuf>,
}

fn forge_document(
    inputs: &mut impl Inputs,
    source: &Source,
    seed: u64,
    created: &mut Created,
    playground: demo::Playground,
) -> Result<ForgeStart, String> {
    match source {
        Source::Demo { .. } => unreachable!("forge has document and setup forms"),
        Source::Document(path) => {
            let bytes = read_document(inputs, path, temper_fake::DOCUMENT_BYTES)?;
            let document =
                forge::Document::decode(&bytes).map_err(|why| String::from_utf8_lossy(&why.line()).into_owned())?;
            let token = credential(seed, credential::ADMIN_TOKEN);
            let path = super::path(document.admin_token());
            created.directory(inputs, path.parent().expect("absolute token file"))?;
            created.output_with(inputs, path, &token)?;
            Ok(ForgeStart { document, token, laid_image: None })
        }
        Source::Setup { directories, forge } => {
            let screenplay = match playground {
                demo::Playground::Whiteboard => Some(crate::scripted::whiteboard().map_err(|why| refusal_line(&why))?),
                demo::Playground::Widget => None,
            };
            let widget;
            let story = if let Some(screenplay) = &screenplay {
                screenplay.story()
            } else {
                widget = Story::widget();
                &widget
            };
            let entry = inputs.forge_entry(directories, *forge, story)?;
            let fake = match &entry.mode {
                temper_forge_setup::setup::Mode::Fake(fake) => fake,
                temper_forge_setup::setup::Mode::Owned(_) => return Err("it is owned, not fake".into()),
                temper_forge_setup::setup::Mode::Managed { .. } => return Err("it is managed, not fake".into()),
            };
            let directory = super::path(&entry.directory);
            let path = directory.join("admin_token");
            let bytes =
                inputs.private_file(&path, 40).map_err(|why| format!("{}: {}", path.display(), super::unread(why)))?;
            let token: [u8; 40] = bytes
                .expose()
                .try_into()
                .ok()
                .filter(|bytes: &[u8; 40]| bytes.iter().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b)))
                .ok_or_else(|| format!("{}: expected 40 lowercase hexadecimal digits", path.display()))?;
            let document = match screenplay {
                Some(screenplay) => screenplay.forge(fake.listen, path.as_os_str().as_bytes()),
                None => forge::Document::fake_paced(fake, path.as_os_str().as_bytes(), demo::WIDGET_FORGE_PACE),
            }
            .map_err(|why| refusal_line(&why))?;
            Ok(ForgeStart { document, token, laid_image: Some(directory.join("forge-image")) })
        }
    }
}

fn refusal_line(why: &temper_fake::Refusal) -> String {
    String::from_utf8_lossy(&why.line()).into_owned()
}

#[cfg(test)]
fn llm_configuration(arguments: &Arguments, created: &mut Created) -> Result<llm::Configuration, String> {
    llm_configuration_at(&mut Native, arguments, created, crate::scripted::PREFERRED, demo::Playground::Whiteboard)
}
fn llm_configuration_at(
    inputs: &mut impl Inputs,
    arguments: &Arguments,
    created: &mut Created,
    address: std::net::SocketAddr,
    playground: demo::Playground,
) -> Result<llm::Configuration, String> {
    let seed = arguments.seed;
    Ok(match &arguments.source {
        Source::Document(path) => {
            let bytes = read_document(inputs, path, temper_fake::DOCUMENT_BYTES)?;
            let scripts = arguments
                .scripts
                .as_ref()
                .map(|path| read_document(inputs, path, temper_fake::DOCUMENT_BYTES))
                .transpose()?;
            let document = llm::Document::decode_with_scripts(&bytes, scripts.as_deref())
                .map_err(|why| String::from_utf8_lossy(&why.line()).into_owned())?
                .with_strict(arguments.strict);
            let key = credential(seed, credential::KEY);
            created.output_with(inputs, super::path(document.key()), &key)?;
            for (i, path) in document.added_keys().iter().enumerate() {
                let stream = credential::added_key(u32::try_from(i).expect("fifteen added keys"));
                created.output_with(inputs, super::path(path), &credential(seed, stream))?;
            }
            if let Some(root) = document.root() {
                created.output_with(inputs, super::path(root), skein_fake_peers::transport::ROOT)?;
            }
            llm::configuration(&document, &key, seed)
        }
        Source::Demo { directories } => {
            let fixed = temper_service::stock::scripted(address);
            let mut running = jig_protocol_config::Llm {
                providers: Box::new([fixed.provider]),
                endpoints: fixed.endpoints,
                models: Box::new([]),
            };
            running.models = temper_service::stock::models(&running);
            let dirs = jig_directories(directories);
            let documents = match playground {
                demo::Playground::Whiteboard => {
                    demo::Documents::Whiteboard(crate::scripted::whiteboard().map_err(|why| refusal_line(&why))?)
                }
                demo::Playground::Widget => demo::Documents::Widget,
            };
            let demo = demo::read_with(&demo::Facts { llm: &running, listeners: &[], directories: &dirs }, documents)
                .map_err(|why| refusal_line(&why))?
                .expect("the box's scripted provider");
            let path = super::path(demo.llm().key());
            let file = inputs
                .private_file(path, demo::KEY_FILE_BYTES)
                .map_err(|why| format!("{}: {}", path.display(), super::unread(why)))?;
            let key = demo::key(file.expose()).map_err(|why| format!("{}: {}", path.display(), why.reason()))?;
            llm::configuration(&demo.llm().clone().with_strict(arguments.strict), key, seed)
        }
        Source::Setup { .. } => unreachable!("LLM has document and demo forms"),
    })
}

fn start(arguments: &Arguments, playground: demo::Playground) -> Result<(Host, skein_shell::Kernel), String> {
    start_with(
        arguments,
        &mut Native,
        skein_shell::inherited_listeners().map_err(super::listeners_refusal),
        playground,
        |admitted, listeners| {
            let admitted = admitted.adopt(&listeners)?;
            let signals = skein_shell::open_termination_signals().map_err(|why| format!("signals: errno {why}"))?;
            let host = Host::new(arguments, admitted, signals, Box::new(io::stdout()), Box::new(io::stderr()));
            let kernel = match skein_shell::Kernel::open(skein_shell::Config { operations: host.operations() }) {
                Ok(kernel) => kernel,
                Err(why) => {
                    super::close(vec![signals]);
                    return Err(why.to_string());
                }
            };
            Ok((host, kernel))
        },
    )
}

type Listeners = Box<[(Fd, std::net::SocketAddr)]>;

/// Admits the fake over supplied file facts, descriptors and writers. The caller
/// drives the host with the kernel that owns the descriptors.
pub fn start_host<D: Inputs<File: Write>>(
    arguments: &Arguments,
    inputs: &mut D,
    listeners: Listeners,
    signals: Fd,
    ready: Box<dyn Write>,
    log: Box<dyn Write>,
) -> Result<Host<D::File>, String> {
    start_with(arguments, inputs, Ok(listeners), demo::Playground::Whiteboard, |admitted, listeners| {
        Ok(Host::new(arguments, admitted.adopt(&listeners)?, signals, ready, log))
    })
}

/// A refused start rolls back its own outputs, even when host opening refuses them.
fn start_with<D: Inputs, T>(
    arguments: &Arguments,
    inputs: &mut D,
    listeners: Result<Listeners, String>,
    playground: demo::Playground,
    finish: impl FnOnce(Admitted<D::File>, Listeners) -> Result<T, String>,
) -> Result<T, String> {
    let mut created = Created::default();
    listeners
        .and_then(|listeners| {
            let address = listeners.first().map_or(crate::scripted::PREFERRED, |(_, address)| *address);
            let admitted = admit(arguments, inputs, &mut created, address, playground)?;
            finish(admitted, listeners)
        })
        .map_err(|why| {
            created.rollback_with(inputs);
            let command = if arguments.kind == Kind::Forge && why.starts_with("state ") {
                "temper-box fake forge"
            } else {
                arguments.kind.command()
            };
            super::prefixed(command, &why)
        })
}

struct Admitted<F> {
    peer: Peer,
    control_address: Option<std::net::SocketAddr>,
    shared: Option<Rc<RefCell<forge_peer::Forge>>>,
    observations: Option<F>,
    writer: Option<skein_fake_forge_forgejo::observations::Writer>,
    buffer: List<u8>,
}
fn admit<D: Inputs>(
    arguments: &Arguments,
    inputs: &mut D,
    created: &mut Created,
    address: std::net::SocketAddr,
    playground: demo::Playground,
) -> Result<Admitted<D::File>, String> {
    let mut control_address = None;
    let (peer, shared, observations, writer, buffer) = match arguments.kind {
        Kind::Llm => {
            let configuration = llm_configuration_at(inputs, arguments, created, address, playground)?;
            control_address = configuration.control;
            let observations = arguments
                .observations
                .as_ref()
                .map(|path| created.file_with(inputs, path, b"{\"observations_lost\":0}\n"))
                .transpose()?;
            let peer =
                if observations.is_some() { llm::recording_peer(configuration) } else { llm::peer(configuration) }
                    .map_err(|why| format!("peer: {why:?}"))?;
            let writer = None;
            let buffer =
                List::with_capacity(if arguments.observations.is_some() { limits::OBSERVATION_BYTES } else { 0 });
            (Peer::Llm(peer), None, observations, writer, buffer)
        }
        Kind::Forge => {
            let (peer, shared) = forge_peer(arguments, inputs, created, playground)?;
            let mut buffer =
                List::with_capacity(if arguments.observations.is_some() { limits::OBSERVATION_BYTES } else { 0 });
            let (observations, writer) = match &arguments.observations {
                Some(path) => {
                    let mut writer = skein_fake_forge_forgejo::observations::Writer::new(&forge::limits().limits);
                    writer
                        .stop(&mut shared.borrow_mut().domain, &mut buffer)
                        .map_err(|why| format!("first checkpoint: {why:?}"))?;
                    let file = created.file_with(inputs, path, buffer.as_slice())?;
                    buffer.clear();
                    (Some(file), Some(writer))
                }
                None => (None, None),
            };
            (Peer::Forge(peer), Some(shared), observations, writer, buffer)
        }
        Kind::Oauth => {
            let Source::Document(path) = &arguments.source else {
                unreachable!("OAuth requires a document when configured")
            };
            let bytes = read_document(inputs, path, oauth::DOCUMENT_BYTES)?;
            let document =
                oauth::Document::decode(&bytes).map_err(|why| String::from_utf8_lossy(&why.line()).into_owned())?;
            let peer = document.peer(arguments.seed).map_err(|why| format!("peer: {why:?}"))?;
            (Peer::Oauth(peer), None, None, None, List::with_capacity(0))
        }
    };
    Ok(Admitted { peer, control_address, shared, observations, writer, buffer })
}

fn forge_peer(
    arguments: &Arguments,
    inputs: &mut impl Inputs,
    created: &mut Created,
    playground: demo::Playground,
) -> Result<forge::Hosted, String> {
    let ForgeStart { document, token, laid_image } =
        forge_document(inputs, &arguments.source, arguments.seed, created, playground)?;
    // Explicit retained state keeps both the domain and the protocol layer.
    // The setup's read-only image is a separate start mode.
    if arguments.state.is_none()
        && let Some(path) = laid_image
    {
        let refused = |why| format!("{}: {why}", path.display());
        if let Some(bytes) = state::read(inputs, &path).map_err(refused)? {
            return forge::peer_from_image(&document, &token, arguments.seed, &bytes).map_err(|why| match why {
                forge::ImageRefusal::Domain(why) => refused(format!("{why:?}")),
                forge::ImageRefusal::Peer(why) => format!("peer: {why:?}"),
            });
        }
    }
    let (mut peer, shared) = forge::peer(&document, &token, arguments.seed).map_err(|why| format!("peer: {why:?}"))?;
    if let Some(path) = &arguments.state {
        state::restore(inputs, path, &mut peer)?;
    }
    Ok((peer, shared))
}

impl<F> Admitted<F> {
    fn adopt(mut self, listeners: &[(Fd, std::net::SocketAddr)]) -> Result<Self, String> {
        for &(fd, addr) in listeners {
            let adopted = match &mut self.peer {
                Peer::Llm(peer) => peer.adopt_listener(fd, addr),
                Peer::Forge(peer) => peer.adopt_listener(fd, addr),
                Peer::Oauth(peer) => peer.adopt_listener(fd, addr),
            };
            adopted.map_err(|fd| format!("listener: fd {} at {addr} refused", fd.raw()))?;
        }
        Ok(self)
    }
}
// One peer lives on the host stack; only one variant is constructed.
enum Peer {
    Llm(llm_peer::Peer),
    Forge(forge_peer::Peer),
    Oauth(oauth_peer::Peer),
}
impl Peer {
    fn host(&self) -> &dyn skein_shell::Host {
        match self {
            Self::Llm(p) => p,
            Self::Forge(p) => p,
            Self::Oauth(p) => p,
        }
    }
    fn host_mut(&mut self) -> &mut dyn skein_shell::Host {
        match self {
            Self::Llm(p) => p,
            Self::Forge(p) => p,
            Self::Oauth(p) => p,
        }
    }
    fn address(&self) -> Option<std::net::SocketAddr> {
        match self {
            Self::Llm(p) => p.address(),
            Self::Forge(p) => p.address(),
            Self::Oauth(p) => p.address(),
        }
    }
    fn shutdown(&mut self) {
        match self {
            Self::Llm(p) => p.shutdown(),
            Self::Forge(p) => p.shutdown(),
            Self::Oauth(p) => p.shutdown(),
        }
    }
}
fn host_operations(peer: &Peer, control: Option<&control::Control>) -> u32 {
    peer.host()
        .operations()
        .checked_add(2 + control.map_or(0, |_| control::Control::operations()))
        .expect("peer, control and signals")
}
// Both own tokens have slot u32::MAX, which io never issues: skein-io's layer
// uses Id::token, skein-lib's Id puts the slot in the high half, and its slab
// allocates only 0..capacity (u32).
const SIGNAL: Token = Token::new(u64::MAX);
const CANCEL_SIGNAL: Token = Token::new(u64::MAX - 1);
#[derive(PartialEq, Eq)]
enum Signal {
    New,
    Reading,
    Close,
    Closing,
    Closed,
}
#[derive(PartialEq, Eq)]
enum Cancel {
    Idle,
    Waiting,
}
/// The fake backend and, when configured, its control listener on one loop.
pub struct Host<F = File> {
    peer: Peer,
    control: Option<control::Control>,
    shared: Option<Rc<RefCell<forge_peer::Forge>>>,
    signals: Fd,
    signal: Signal,
    cancel: Cancel,
    completions: Queue<Complete>,
    submissions: Queue<Submit>,
    ready: Option<Box<[u8]>>,
    observation_path: Option<PathBuf>,
    observations: Option<F>,
    ready_line: Box<dyn Write>,
    log: Box<dyn Write>,
    writer: Option<skein_fake_forge_forgejo::observations::Writer>,
    buffer: List<u8>,
    git_calls: forge::observations::GitCalls,
    installations: forge::observations::Installations,
    llm_cursor: usize,
    rejected: u64,
    stopped: bool,
    peer_submissions: u32,
    checkpoint: bool,
    failed: bool,
    command: &'static str,
    seed: u64,
}
impl<F: Write> Host<F> {
    fn new(
        arguments: &Arguments,
        Admitted { peer, control_address, shared, observations, writer, buffer }: Admitted<F>,
        signals: Fd,
        ready_line: Box<dyn Write>,
        log: Box<dyn Write>,
    ) -> Self {
        let control = control_address.map(control::Control::new);
        let operations = host_operations(&peer, control.as_ref());
        Self {
            peer,
            control,
            shared,
            signals,
            signal: Signal::New,
            cancel: Cancel::Idle,
            completions: Queue::with_capacity(operations),
            submissions: Queue::with_capacity(operations),
            ready: arguments.ready.clone(),
            ready_line,
            log,
            observation_path: arguments.observations.clone(),
            observations,
            writer,
            git_calls: forge::observations::GitCalls::new(),
            installations: forge::observations::Installations::new(temper_fake::ENTRIES, 128),
            llm_cursor: 0,
            rejected: 0,
            buffer,
            stopped: false,
            peer_submissions: 0,
            checkpoint: false,
            failed: false,
            command: arguments.kind.command(),
            seed: arguments.seed,
        }
    }

    /// Completes an orderly stop by storing the configured image, if any.
    pub fn finish(
        self,
        arguments: &Arguments,
        disk: &mut impl Disk,
        exit: Exit,
        process: impl FnOnce() -> u32,
    ) -> Result<u8, String> {
        if exit == Exit::Code(0)
            && self.stopped
            && !self.failed
            && let Some(path) = &arguments.state
        {
            let Peer::Forge(peer) = &self.peer else { unreachable!("only a forge keeps state") };
            state::store(disk, path, peer, process()).map_err(|why| super::prefixed(self.command, &why))?;
        }
        Ok(match exit {
            Exit::Code(code) => code,
            Exit::Signal(_) => 1,
        })
    }

    fn checkpoint_or_llm(&self) -> bool {
        self.shared.is_none() || self.checkpoint
    }
    fn fail(&mut self, name: &str, why: &dyn std::fmt::Display) {
        writeln!(self.log, "{}: {name}: {why}", self.command).expect("write the fake log");
        self.failed = true;
        self.stopped = true;
        self.peer.shutdown();
        if let Some(control) = &mut self.control {
            control.shutdown();
        }
        if self.signal == Signal::Reading && self.cancel == Cancel::Idle {
            self.submissions.push(Submit { op: CANCEL_SIGNAL, kind: Op::Cancel { target: SIGNAL } });
            self.cancel = Cancel::Waiting;
        }
    }
    /// The host has ended sending after an unwritten pass: `BrokenPipe`, as
    /// after this side's Shutdown.
    /// Unlike `Cancelled`, this reaches `broken` in `open_sent` and `Flush::Done` in
    /// `closing_sent` (crates/skein-io/src/stream.rs:1186-1190,1364-1366).
    /// The protocol closes a failed stream; `Close` on `Broken` cancels its `Recv`,
    /// settles both completions, then releases the fd (stream.rs:501,
    /// 1423-1449,1476-1497,1515-1530), even if the client keeps it open.
    fn suppress_sends(&mut self) {
        for _ in 0..self.submissions.len() {
            let submission = self.submissions.pop().expect("one pass over submissions");
            if matches!(submission.kind, Op::Send { .. }) {
                self.completions.push(Complete {
                    op: submission.op,
                    kind: submission.kind,
                    result: Err(skein_io::kernel::Error::BrokenPipe),
                });
            } else {
                self.submissions.push(submission);
            }
        }
    }
    fn llm_observations(&mut self) {
        if self.observations.is_none() || self.failed || self.checkpoint {
            return;
        }
        let Peer::Llm(peer) = &self.peer else { unreachable!("LLM records") };
        for record in peer.observations().iter().skip(self.llm_cursor) {
            if let llm_peer::Observation::Query { query, .. } = record
                && llm::observations::encode(query, &mut self.buffer).is_err()
            {
                self.buffer.clear();
                self.fail("observations", &"query record exceeds its byte bound");
                return;
            }
        }
        let observed = peer.observations().len() > self.llm_cursor;
        self.llm_cursor = peer.observations().len();
        // The peer retains connection, answer and query records for its whole life.
        let full = peer.observations().len() >= usize::try_from(limits::LLM_OBSERVATIONS).expect("record cap");
        let stopped = self.stopped && peer.is_empty();
        if !observed && !full && !stopped {
            return;
        }
        let file = self.observations.as_mut().expect("record file");
        let written = file.write_all(self.buffer.as_slice());
        self.buffer.clear();
        let written = written.and_then(|()| file.write_all(b"{\"observations_lost\":0}\n"));
        let written = if full {
            written.and_then(|()| {
                writeln!(file, "{{\"observation\":\"records_full\",\"capacity\":{}}}", limits::LLM_OBSERVATIONS)
            })
        } else {
            written
        };
        if let Err(why) = written {
            self.fail("observations", &why);
            return;
        }
        self.checkpoint |= stopped;
        if full {
            self.fail("observations", &"the LLM record is full; the stream has ended");
        }
    }
    /// A line for each connection the issuer turned away since the last drain:
    /// the issuer keeps no records, and this is what its log shows.
    fn rejections(&mut self) {
        let Peer::Oauth(peer) = &self.peer else { return };
        let rejected = peer.rejected();
        for _ in self.rejected..rejected {
            writeln!(self.log, "{}: rejected a connection at the cap of {}", self.command, oauth::CONNECTIONS)
                .expect("write the fake log");
        }
        self.rejected = rejected;
    }
    fn observations(&mut self) {
        if matches!(self.peer, Peer::Llm(_)) {
            self.llm_observations();
            return;
        }
        let Some(shared) = &self.shared else { return };
        let stopped = self.stopped && self.peer.host().is_empty();
        // A later checkpoint would certify observations this FILE has lost.
        // After failure every pass, including stop, only drains and drops.
        if !self.failed && self.writer.is_some() {
            let full = if let Peer::Forge(peer) = &self.peer
                && let Some(calls) = peer.git_calls()
            {
                if let Ok(full) = self.git_calls.drain(calls, &mut self.buffer) {
                    full
                } else {
                    self.buffer.clear();
                    self.fail("observations", &"git-call drain exceeds its byte bound");
                    return;
                }
            } else {
                false
            };
            let installations_full = if let Peer::Forge(peer) = &self.peer
                && let Some(layer) = peer.github_layer()
            {
                if let Ok(full) = self.installations.drain(layer.installations(), &mut self.buffer) {
                    full
                } else {
                    self.buffer.clear();
                    self.fail("observations", &"installation drain exceeds its byte bound");
                    return;
                }
            } else {
                false
            };
            let mut forge = shared.borrow_mut();
            let writer = self.writer.as_mut().expect("writer");
            // GitHub-only passes also need a checkpoint after their records.
            let result = if !self.buffer.is_empty() || stopped && !self.checkpoint {
                writer.stop(&mut forge.domain, &mut self.buffer)
            } else {
                writer.drain(&mut forge.domain, &mut self.buffer)
            };
            self.checkpoint |= stopped;
            drop(forge);
            if result.is_err() {
                self.buffer.clear();
                self.fail("observations", &"drain exceeds its byte bound");
                return;
            }
            if !self.buffer.is_empty() {
                let result = self.observations.as_mut().expect("writer has file").write_all(self.buffer.as_slice());
                self.buffer.clear();
                if let Err(why) = result {
                    let path = self.observation_path.as_ref().expect("writer has path").display().to_string();
                    self.fail(&path, &why);
                    return;
                }
            }
            if installations_full {
                self.fail("observations", &"the GitHub installation record is full; the stream has ended");
            }
            if full {
                self.fail(
                    "observations",
                    &"the GitHub git-call record is full (limits.git_records); the stream has ended",
                );
            }
        } else {
            let mut forge = shared.borrow_mut();
            while forge.domain.pop_observation().is_some() {}
            self.checkpoint |= stopped;
        }
    }
}
impl<F: Write> skein_shell::Host for Host<F> {
    fn iterate(&mut self, now: Time, wall: Wall) {
        for _ in 0..self.completions.len() {
            let mut complete = self.completions.pop().expect("one pass over completions");
            if complete.op != SIGNAL && complete.op != CANCEL_SIGNAL && control::owns(complete.op) {
                let control = self.control.as_mut().expect("control owns its completions");
                if control.completions.room() == 0 {
                    self.completions.push(complete);
                    break;
                }
                control::restore(&mut complete);
                control.completions.push(complete);
                continue;
            }
            if complete.op != SIGNAL && complete.op != CANCEL_SIGNAL && self.peer.host_mut().completions().room() == 0 {
                self.completions.push(complete);
                break;
            }
            if complete.op == CANCEL_SIGNAL {
                self.cancel = Cancel::Idle;
                match complete.result {
                    Ok(Done::Nothing) | Err(skein_io::kernel::Error::TooLate) => {}
                    Err(error) => {
                        // InvalidArgument/Other leave the read running (kernel.rs:45-46).
                        // Retry its cancellation; a descriptor closes only after its read.
                        self.fail("signals: cancel", &format_args!("{error:?}"));
                    }
                    Ok(_) => panic!("cancel completes with Nothing"),
                }
            } else if complete.op == SIGNAL {
                match self.signal {
                    Signal::Reading => {
                        self.signal = Signal::Close;
                        if !(matches!(complete.result, Ok(Done::Signalled(_)))
                            || self.failed && complete.result == Err(skein_io::kernel::Error::Cancelled))
                        {
                            self.fail("signals", &"read failed");
                        }
                        self.stopped = true;
                        self.peer.shutdown();
                        if let Some(control) = &mut self.control {
                            control.shutdown();
                        }
                    }
                    Signal::Closing => self.signal = Signal::Closed,
                    Signal::New | Signal::Close | Signal::Closed => panic!("one own operation"),
                }
            } else {
                self.peer.host_mut().completions().push(complete);
            }
        }
        if self.signal == Signal::New && self.failed {
            self.signal = Signal::Close;
        }
        if self.signal == Signal::New {
            self.submissions.push(Submit { op: SIGNAL, kind: Op::ReadSignal { fd: self.signals } });
            self.signal = Signal::Reading;
        }
        if self.signal == Signal::Close && self.cancel == Cancel::Idle {
            self.submissions.push(Submit { op: SIGNAL, kind: Op::Close { fd: self.signals } });
            self.signal = Signal::Closing;
        }
        if let Some(control) = &mut self.control {
            let Peer::Llm(peer) = &mut self.peer else { unreachable!("only LLM has control") };
            control.iterate(now, wall, peer);
            if control.failed && !self.failed {
                self.fail("control", &"listener failed");
            }
        }
        if !self.stopped
            && let Peer::Oauth(peer) = &mut self.peer
            && let Err(why) = oauth::refill(peer, self.seed)
        {
            self.fail("token plans", &format_args!("{why:?}"));
        }
        self.peer.host_mut().iterate(now, wall);
        while self.submissions.room() > 0 {
            let Some(submission) = self.peer.host_mut().submissions().pop() else { break };
            self.submissions.push(submission);
        }
        self.peer_submissions = self.peer.host_mut().submissions().len();
        if let Some(control) = &mut self.control {
            while self.submissions.room() > 0 {
                let Some(mut submission) = control.submissions.pop() else { break };
                control::tag(&mut submission);
                self.submissions.push(submission);
            }
        }
    }
    fn drain(&mut self) {
        if let Some(address) = self.peer.address()
            && self.control.as_ref().is_none_or(|control| control.address.is_some())
            && let Some(prefix) = self.ready.take()
        {
            let ready = &mut self.ready_line;
            let result = ready
                .write_all(&prefix)
                .and_then(|()| {
                    if let Some(control) = &self.control {
                        writeln!(ready, "{address} {}", control.address.expect("control bound before ready"))
                    } else {
                        writeln!(ready, "{address}")
                    }
                })
                .and_then(|()| ready.flush());
            if let Err(why) = result {
                self.fail("stdout", &why);
            }
        }
        self.observations();
        self.rejections();
        if self.failed {
            self.suppress_sends();
        }
    }
    fn completions(&mut self) -> &mut Queue<Complete> {
        &mut self.completions
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        &mut self.submissions
    }
    fn work_pending(&self, now: Time) -> bool {
        self.peer.host().work_pending(now)
            || self.control.as_ref().is_some_and(|control| control.work_pending(now))
            || self.peer_submissions > 0
            || !self.completions.is_empty()
            || !self.submissions.is_empty()
            || (self.signal == Signal::Close && self.cancel == Cancel::Idle)
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        self.peer
            .host()
            .next_mechanism_deadline()
            .into_iter()
            .chain(self.control.as_ref().and_then(control::Control::next_deadline))
            .min()
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        self.peer.host().next_policy_deadline()
    }
    fn is_empty(&self) -> bool {
        self.peer.host().is_empty()
            && self.control.as_ref().is_none_or(control::Control::is_empty)
            && self.signal == Signal::Closed
            && self.cancel == Cancel::Idle
            && self.checkpoint_or_llm()
            && self.submissions.is_empty()
            && self.completions.is_empty()
    }
    fn operations(&self) -> u32 {
        host_operations(&self.peer, self.control.as_ref())
    }
    fn exit(&self) -> Option<Exit> {
        self.is_empty().then_some(Exit::Code(u8::from(self.failed)))
    }
}

#[cfg(test)]
mod tests;
