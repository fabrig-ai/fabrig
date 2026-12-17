//! The TUI on one kernel and clock (temper/docs/design/client/tui/README.md, 4).
use crate::{
    host, journey, limits,
    opener::{self, Opener},
    start::Refused,
};
use skein_io::{
    self as io,
    kernel::{Complete, Exit, Fd, Op, Submit},
};
use skein_lib::{Duration, Env, Queue, Secret, Time, Token, Wall};
use skein_shell::Host;
use skein_ui_screen::Size;
use skein_ui_screen_terminal::{Background, Depth, Key, Terminal};
use temper_client_tui::{BoxLine, Note, Origin, Scheme};

mod attachment;
mod front;
mod lending;
mod loopback;

const TAG: u64 = 1 << 61;
fn handshake(error: skein_tls::client::Error) -> temper_client_tui::Handshake {
    use skein_tls::client::{Certificate, Error};
    use temper_client_tui::Handshake;
    match error {
        Error::Certificate(Certificate::Issuer | Certificate::Invalid) => Handshake::Untrusted,
        Error::Certificate(Certificate::Expired) => Handshake::Expired,
        Error::Certificate(Certificate::NotYetValid) => Handshake::NotYetValid,
        Error::Certificate(Certificate::Name) => Handshake::OtherName,
        Error::Decrypt
        | Error::Alert(_)
        | Error::Protocol
        | Error::TooLong
        | Error::FlightTooLong
        | Error::Truncated
        | Error::Stream(_)
        | Error::Other => Handshake::Failed,
    }
}

fn handshake_report(
    origin: &Origin,
    previous: &mut Option<skein_tls::client::Error>,
    failed: Option<skein_tls::client::Error>,
) -> Option<host::Report> {
    if let Origin::Http(_) = origin {
        return None;
    }
    if *previous == failed {
        return None;
    }
    *previous = failed;
    Some(host::Report::Handshake { failed: failed.map(handshake) })
}

pub use attachment::AttachmentRoot;

const ROOM: u32 = 64;
const OPENER: Token = Token::new(u64::MAX);

pub struct Settings {
    pub engine: jig_client_shell_native::Engine,
    pub directory: Box<[u8]>,
    /// The last origin's preferences, only for a directory made by this start.
    pub preferences: Vec<jig_client::Record>,
    pub address: Origin,
    pub scheme: Option<Scheme>,
    pub plain: bool,
    pub version: Box<[u8]>,
    pub boxed: bool,
    pub link_file: Option<Box<[u8]>>,
    pub attachment_root: Option<AttachmentRoot>,
    /// A download directory in the filesystem of `attachment_root`, relative to its working directory or absolute.
    pub download_directory: Option<Box<[u8]>>,
    pub note: Option<Note>,
    pub project: Option<u32>,
    pub files: Option<Fd>,
    pub depth: Depth,
    pub size: Size,
    pub limits: limits::Checked,
    pub opener: Option<Opener>,
    pub record: Option<Fd>,
    /// How to fetch and start the box.
    pub front: Option<Front>,
}

impl Settings {
    fn host(bounds: limits::Checked, download_directory: bool, seed: u64) -> (host::Host, limits::Limits) {
        let (limits, words) = bounds.into_parts();
        let settings = host::Settings { limits, download_directory };
        let host = host::Host::with_checked_words(&settings, words, seed, Time::ZERO, Wall::EPOCH);
        (host, settings.limits)
    }
}

/// The captured box start (temper/docs/design/client/tui/box.md).
pub struct Front {
    pub executable: Box<[u8]>,
    pub directories: temper_shell::directories::Directories,
    /// The configuration directory had an entry or could not be read, before the fetch.
    pub set_up: bool,
    pub arguments: Box<[Box<[u8]>]>,
    pub environment: Box<[Box<[u8]>]>,
    /// An owned descriptor of the captured working directory.
    pub directory: Fd,
    /// DATA/box/logs/box.log, for the exit's report.
    pub log: Box<[u8]>,
    pub site: Box<[u8]>,
}

struct Handed {
    engine: io::Addr,
    address: Origin,
    link: Secret,
}

// The front draws its preview before choosing the files that start the client.
enum OriginStart {
    Waiting,
    Preparing(Handed),
    Loading(Handed),
    Ready,
}

/// A changed origin prepared with the same checks as at startup.
pub struct PreparedOrigin {
    pub directory: Box<[u8]>,
    pub preferences: Vec<jig_client::Record>,
    pub note: Option<Note>,
    pub project: Option<u32>,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "box placement, opening, closing and refusal are independent run facts"
)]
pub struct Run {
    host: host::Host,
    shell: jig_client_shell_native::Shell,
    terminal: Terminal,
    kept: Option<skein_shell::Kept>,
    lending: lending::Lending,
    close_after_lending: bool,
    io: io::Io,
    loopback: loopback::Loopback,
    env: Env<io::Limits>,
    signals: Option<Token>,
    root: Fd,
    opener: Option<Opener>,
    opens: Queue<Box<[u8]>>,
    opening: bool,
    child: Option<Token>,
    opened: Option<bool>,
    complete: Queue<Complete>,
    submit: Queue<Submit>,
    raw: Queue<Submit>,
    told: Queue<io::Event>,
    operations: u32,
    start: Option<(Option<Scheme>, Origin)>,
    loaded: Option<(Option<Secret>, Vec<jig_client::Record>)>,
    plain: bool,
    version: Box<[u8]>,
    boxed: bool,
    front: bool,
    box_child: Option<front::Child>,
    spawn_root: Option<LocalFile>,
    origin_start: OriginStart,
    local_wait: bool,
    held: Queue<jig_client::Request>,
    link_file: Option<Box<[u8]>>,
    local: LocalFile,
    attachment: attachment::Attachment,
    note: Option<Note>,
    project: Option<u32>,
    preferences: Vec<jig_client::Record>,
    preferences_writing: bool,
    notes: Option<FileSave>,
    address: Origin,
    handshake: Option<skein_tls::client::Error>,
    size: Option<Size>,
    signed_in: Option<Origin>,
    visited: Option<u32>,
    closing: bool,
    refused: bool,
    handoff_refusal: Option<Refused>,
    terminated: bool,
    recording: Option<Recording>,
}

impl Run {
    /// # Errors
    /// The descriptor io could not adopt.
    pub fn new(
        settings: Settings,
        root: Fd,
        user: u32,
        seed: u64,
        input: Fd,
        output: Fd,
        signals: Fd,
    ) -> Result<Run, Fd> {
        let (host, bounds) = Settings::host(settings.limits, settings.download_directory.is_some(), seed);
        let terminal_settings = limits::terminal(&bounds, settings.depth, settings.scheme.is_some());
        let mut shell = jig_client_shell_native::Shell::new(jig_client_shell_native::Settings {
            mapping: jig_client_protocol_http::Mapping::with_page(b"/jig", temper_client_domain::sign_in::LINK_PAGE)
                .expect("temper mapping"),
            engine: settings.engine,
            directory: settings.directory.clone(),
            limits: bounds.native.connections,
            io: bounds.native.io,
        });
        shell.adopt(root, user, seed);
        let mut terminal = Terminal::new(terminal_settings, settings.size).expect("checked terminal settings and size");
        terminal.adopt(input, output)?;
        let read = temper_client_shell_terminal::limits::terminal().read;
        let returns = u32::try_from(limits::RETURNS).expect("return connection bound");
        let limits = io::Limits {
            // The listener and a socket to reject, beside the bound returns and existing io.
            sockets: 12 + returns + 2,
            names: 0,
            refusals: 1,
            intake: read.max(u32::try_from(BoxLine::MOST).expect("box line bound")).max(limits::RETURN_HEAD),
            receive: read.max(u32::try_from(BoxLine::MOST).expect("box line bound")).max(limits::RETURN_HEAD),
            output: read.max(limits::RETURN_HEAD),
            sends: 1,
            accepts: returns,
            backlog: returns,
            close_timeout: Duration::from_secs(5),
            retry: Duration::from_millis(1),
        };
        let mut io = io::Io::new(&limits);
        let signals = io.adopt_signals(signals)?;
        let front = settings.front.is_some();
        let spawn_root = settings.front.as_ref().map(|front| {
            let mut root = LocalFile::new(front.directory, user);
            root.owned = Some(root.io.adopt_root(front.directory).expect("spawn directory room"));
            root
        });
        let box_child = settings.front.map(front::Child::new);
        let recording = settings.record.map(|root| Recording::new(root, user, seed));
        let notes = settings.files.map(|root| FileSave::new(root, user, seed, &settings.directory, b"sign-in"));
        // Each optional file lane has one operation and room for its cancellation.
        let file_lanes = u32::from(notes.is_some()) + u32::from(front) + u32::from(recording.is_some());
        let operations = shell
            .operations()
            .checked_add(Terminal::operations(&terminal_settings).expect("checked terminal operations"))
            .and_then(|n| n.checked_add(io::operations(&limits).expect("run io operations")))
            .and_then(|n| n.checked_add(3 + 2 * file_lanes))
            .and_then(|n| n.checked_add(if settings.attachment_root.is_some() { attachment::OPERATIONS } else { 0 }))
            .expect("combined operations");
        let capacity = operations.checked_mul(2).expect("completion and submission room");
        Ok(Self {
            plain: settings.plain,
            version: settings.version,
            host,
            shell,
            terminal,
            kept: None,
            lending: lending::Lending::new(input, output),
            close_after_lending: false,
            io,
            loopback: loopback::Loopback::new(),
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            signals: Some(signals),
            root,
            opener: settings.opener,
            opens: Queue::uncapped(),
            opening: false,
            child: None,
            opened: None,
            complete: Queue::with_capacity(capacity),
            submit: Queue::with_capacity(capacity),
            raw: Queue::with_capacity(ROOM),
            told: Queue::uncapped(),
            operations,
            start: Some((settings.scheme, settings.address.clone())),
            loaded: None,
            boxed: settings.boxed,
            front,
            box_child,
            spawn_root,
            origin_start: if front { OriginStart::Waiting } else { OriginStart::Ready },
            local_wait: false,
            held: Queue::uncapped(),
            link_file: settings.link_file,
            local: LocalFile::new(root, user),
            attachment: attachment::Attachment::new(settings.attachment_root, settings.download_directory, seed),
            note: settings.note,
            project: settings.project,
            preferences: settings.preferences,
            preferences_writing: false,
            notes,
            address: settings.address,
            handshake: None,
            size: None,
            signed_in: None,
            visited: None,
            closing: false,
            refused: false,
            handoff_refusal: None,
            terminated: false,
            recording,
        })
    }

    /// The address the host gave the binary to keep.
    #[must_use]
    pub fn signed_in(&self) -> Option<&Origin> {
        self.signed_in.as_ref()
    }

    /// The origin and the startup project against which visits are compared.
    pub(crate) fn project_file(&self) -> (&Origin, Option<u32>) {
        (&self.address, self.project)
    }

    pub(crate) const fn visited_project(&self) -> Option<u32> {
        self.visited
    }

    /// Read the filename of `path` beneath its parent descriptor `root`, before
    /// the first iteration. The run owns `root` and closes it on shutdown.
    #[must_use]
    pub fn with_local_link(mut self, root: Fd, path: &[u8]) -> Self {
        assert!(self.start.is_some(), "local link supplied before starting");
        assert!(self.local.owned.is_none(), "one local link root");
        self = self.with_local_path(root, path.rsplit(|byte| *byte == b'/').next().expect("link filename"));
        self
    }

    pub(crate) fn with_local_path(mut self, root: Fd, path: &[u8]) -> Self {
        self.local.owned = Some(self.local.io.adopt_root(root).expect("local link root room"));
        self.local.root = root;
        self.link_file = Some(path.into());
        self
    }

    /// The run's recording filename and whether its last save stored it.
    #[must_use]
    pub fn recording_save(&self) -> Option<(&[u8], bool)> {
        self.recording.as_ref().map(|recording| (recording.save.path.as_ref(), recording.save.stored))
    }

    /// The native shell's files refused the directory.
    #[must_use]
    pub const fn refused(&self) -> bool {
        self.refused
    }

    /// A different origin needs preparation before its files or engine are used.
    #[must_use]
    pub fn handed_origin(&self) -> Option<&Origin> {
        match &self.origin_start {
            OriginStart::Preparing(handed) if !self.closing => Some(&handed.address),
            OriginStart::Waiting | OriginStart::Preparing(_) | OriginStart::Loading(_) | OriginStart::Ready => None,
        }
    }

    /// Answer the front's startup preparation, before the next run iteration.
    pub fn prepared_origin(&mut self, result: Result<PreparedOrigin, Refused>) {
        let OriginStart::Preparing(handed) = std::mem::replace(&mut self.origin_start, OriginStart::Waiting) else {
            unreachable!("preparation answers a handed origin");
        };
        match result {
            Ok(prepared) => {
                if let Some(notes) = &mut self.notes {
                    assert!(notes.private.is_none(), "the note directory is chosen before writes");
                    notes.directory.clone_from(&prepared.directory);
                }
                self.shell.use_directory(prepared.directory);
                self.preferences = prepared.preferences;
                self.note = prepared.note;
                self.project = prepared.project;
                self.load_origin(handed);
            }
            Err(why) => {
                self.handoff_refusal = Some(why);
                self.refused = true;
                self.close();
            }
        }
    }

    pub(crate) fn handoff_refusal(&mut self) -> Option<Refused> {
        self.handoff_refusal.take()
    }

    fn load_origin(&mut self, handed: Handed) {
        self.shell.point(handed.engine);
        self.origin_start = OriginStart::Loading(handed);
    }

    fn front_ready(&self) -> bool {
        matches!(self.origin_start, OriginStart::Ready)
    }

    fn shell_running(&self) -> bool {
        self.closing || matches!(self.origin_start, OriginStart::Loading(_) | OriginStart::Ready)
    }

    fn complete(&mut self, mut complete: Complete) {
        if complete.op == lending::LINE {
            self.lending.written(complete);
            return;
        }
        let lane = complete.op.tag();
        if matches!(lane, 3 | 4 | 5 | attachment::LANE) {
            complete.op = Token::new(complete.op.untagged());
            if let Op::Cancel { target } = &mut complete.kind {
                *target = Token::new(target.untagged());
            }
            if lane == 3 {
                self.notes.as_mut().expect("note completion").complete(self.env.now, complete);
            } else if lane == 4 {
                self.local.complete(self.env.now, complete);
            } else if lane == 5 {
                self.spawn_root.as_mut().expect("spawn root completion").complete(self.env.now, complete);
            } else {
                self.attachment.complete(self.env.now, complete);
            }
            return;
        }
        if Terminal::owns(complete.op) {
            self.terminal.completions().push(complete);
        } else if complete.op.raw() & TAG == 0 {
            self.shell.completions().push(complete);
        } else {
            complete.op = Token::new(complete.op.raw() & !TAG);
            if let Op::Cancel { target } = &mut complete.kind {
                *target = Token::new(target.raw() & !TAG);
            }
            if io::file_layer::owns(complete.op) {
                self.recording.as_mut().expect("recording file completion").save.complete(self.env.now, complete);
                return;
            }
            io::up(&mut self.io, &self.env, complete, &mut self.told, &mut self.raw);
        }
    }

    fn event(&mut self, event: io::Event) {
        if self.loopback.owns(&event) {
            self.loopback.event(self.env.now, self.env.wall, event);
            return;
        }
        let event = &event;
        if self.lending.event(event) {
            return;
        }
        if self.box_child.as_mut().is_some_and(|front| front.event(event)) {
            return;
        }
        match event {
            io::Event::Shutdown { .. } => {
                self.terminated = true;
                self.close();
            }
            io::Event::Failed { owner, .. } => {
                if *owner == OPENER {
                    self.opened = Some(false);
                    if let Some(entity) = self.child {
                        self.down(io::Request::Abort { entity });
                    }
                } else {
                    self.close();
                }
            }
            io::Event::Spawned { owner, child, pipes } => {
                assert_eq!(*owner, OPENER);
                assert!(pipes.is_empty(), "the opener has null descriptors");
                self.child = Some(*child);
                if self.closing || !self.opens.is_empty() {
                    self.down(io::Request::Abort { entity: *child });
                }
            }
            io::Event::Exited { owner, exit } => {
                assert_eq!(*owner, OPENER);
                self.opened = Some(*exit == Exit::Code(0));
                self.down(io::Request::Abort { entity: self.child.expect("spawned opener") });
            }
            io::Event::Closed { owner } => {
                if self.signals == Some(*owner) {
                    self.signals = None;
                } else if self.child == Some(*owner) || *owner == OPENER {
                    self.child = None;
                    self.opening = false;
                }
            }
            io::Event::Resized => self.terminal.resized(),
            io::Event::Stream { .. }
            | io::Event::Output { .. }
            | io::Event::Listening { .. }
            | io::Event::Accepted { .. }
            | io::Event::Connecting { .. }
            | io::Event::Connected { .. }
            | io::Event::ChildUsage { .. }
            | io::Event::Usage { .. }
            | io::Event::Window { .. } => unreachable!("the run's io owns signals, the box's lines and an opener"),
        }
    }

    fn front_progress(&mut self) {
        if let Some(front) = &mut self.box_child {
            front.progress();
        }
        while self.io.takes() && self.raw.room() >= io::MAX_OUT_DOWN.submissions {
            let Some(request) = self.box_child.as_mut().and_then(|front| front.requests.pop()) else { break };
            self.down(request);
        }
    }

    /// A termination signal leaves after the TUI's own shutdown, without waiting on the box.
    #[must_use]
    pub fn terminated(&self) -> bool {
        self.terminated && !self.lending.busy() && self.terminal.closed()
    }

    /// The box's exit words, printed only after leaving the terminal.
    #[must_use]
    pub fn box_exit(&self) -> Option<(u8, Box<[u8]>)> {
        self.box_child.as_ref().map(front::Child::exit)
    }

    fn close(&mut self) {
        if self.lending.busy() {
            self.close_after_lending = true;
            if self.terminated {
                self.lending.stop();
            }
            return;
        }
        if self.closing {
            return;
        }
        self.closing = true;
        self.loopback.close(self.env.now, self.env.wall);
        self.local.closing = true;
        if let Some(root) = &mut self.spawn_root {
            root.closing = true;
        }
        let saving = self.recording.is_some();
        if !saving && self.notes.is_none() && self.local.closed() && self.attachment.closed() {
            self.terminal.close();
        }
        self.shell.close();
        self.held.clear();
        if let Some(front) = &mut self.box_child {
            if self.terminated {
                front.leave();
            } else {
                front.close();
            }
        }
        self.opens.clear();
        if let Some(entity) = self.child {
            self.down(io::Request::Abort { entity });
        }
        if let Some(entity) = self.signals.take() {
            self.down(io::Request::Abort { entity });
        }
    }

    fn report(&mut self, report: host::Report) {
        self.carry(report, None);
    }

    fn carry(&mut self, report: host::Report, returning: Option<Token>) {
        let duties = if let Some(recorder) = self.recording.as_mut().and_then(|recording| recording.recorder.as_mut()) {
            recorder.report(&mut self.host, report)
        } else {
            self.host.report(report)
        };
        for request in duties.asked {
            if self.front_ready() {
                self.shell.down(request);
            } else {
                self.held.push(request);
            }
        }
        if self.front_ready()
            && let Some(credential) = duties.keep
        {
            self.shell.keep(credential);
        }
        if self.front_ready()
            && let Some(note) = duties.note
            && let Some(notes) = &mut self.notes
        {
            notes.noted = Some(note.print(&self.address));
        }
        if let Some(address) = duties.address {
            self.signed_in = Some(address);
        }
        if let Some(project) = duties.visited {
            self.visited = Some(project);
        }
        if let Some(address) = duties.open.filter(|_| !self.closing) {
            if self.opener.is_some() {
                self.opens.push(address);
                if let Some(entity) = self.child {
                    self.down(io::Request::Abort { entity });
                }
            } else {
                self.report(host::Report::Opened { opened: false });
            }
        }
        if duties.listen
            && !self.closing
            && let Some(report) = self.loopback.listen(self.opener.is_some())
        {
            self.report(report);
        }
        if duties.unlisten {
            self.loopback.unlisten(self.env.now, self.env.wall);
        }
        if let Some(owner) = returning {
            self.loopback.answer(self.env.now, self.env.wall, owner, duties.answer);
        }
        if let Some(stop) = duties.stop
            && let Some(front) = &mut self.box_child
        {
            front.stop(stop);
        }
        if let Some(lend) = duties.lend {
            assert!(!self.lending.busy(), "one terminal loan at a time");
            self.lending.begin(lend);
            self.terminal.lend();
        }
        if duties.unlend {
            self.lending.stop();
        }
        if duties.close {
            self.close();
        }
        if let Some(path) = duties.read {
            self.attachment.read(path);
        }
        if let Some(save) = duties.save {
            self.attachment.save(save);
        }
        if duties.local {
            if !self.front_ready() {
                self.local_wait = true;
            } else if let Some(path) = &self.link_file {
                self.local.pending = Some(path.clone());
            } else {
                self.report(host::Report::Local { link: None });
            }
        }
    }

    fn down(&mut self, request: io::Request) {
        assert!(self.io.takes() && self.raw.room() >= io::MAX_OUT_DOWN.submissions, "run io request room");
        io::down(&mut self.io, &self.env, request, &mut self.raw);
    }

    fn open(&mut self) {
        if self.closing || self.opening || !self.io.takes() || self.raw.room() < io::MAX_OUT_DOWN.submissions {
            return;
        }
        if let Some(address) = self.opens.pop() {
            let spawn = opener::spawn(self.opener.as_ref().expect("configured opener"), &address, self.root);
            self.opening = true;
            self.down(io::Request::SpawnAlone { owner: OPENER, spawn });
        }
    }

    fn carry_preferences(&mut self, kept: &mut Vec<jig_client::Record>) {
        let mut records =
            skein_lib::List::with_capacity(u32::try_from(self.preferences.len()).expect("bounded preferences"));
        for preference in self.preferences.drain(..) {
            if !kept.iter().any(|record| record.key == preference.key) {
                records.push(preference.clone()).expect("preferences counted");
                kept.push(preference);
            }
        }
        if !records.is_empty() {
            // Queue this write before the host can ask for any writes of its own.
            self.shell.down(jig_client::Request::Save { records });
            self.preferences_writing = true;
        }
    }

    fn started(&mut self, credential: Option<Secret>, kept: Vec<jig_client::Record>) {
        let (scheme, address) = self.start.take().expect("the host starts once");
        let background = match self.terminal.background() {
            Background::Answered(rgb) => Some(rgb),
            Background::Waiting | Background::Unanswered => None,
        };
        let scheme = scheme.or_else(|| background.map(Scheme::of_background));
        let size = self.terminal.size();
        self.size = Some(size);
        let start = host::Start {
            size,
            scheme,
            background,
            plain: self.plain,
            version: std::mem::take(&mut self.version),
            boxed: self.boxed,
            address,
            local: self.front || self.link_file.is_some(),
            kept,
            credential,
            note: if self.front { None } else { self.note },
            project: if self.front { None } else { self.project },
            front: self.front,
            set_up: self.box_child.as_ref().is_some_and(front::Child::set_up),
            box_log: self.box_child.as_ref().map_or_else(Box::default, front::Child::box_log),
            site: self.box_child.as_ref().map_or_else(Box::default, front::Child::site),
            working: self.attachment.working_directory().into(),
        };
        if let Some(recording) = &mut self.recording {
            let mut recorder = journey::Recorder::new(&journey::Facts {
                seed: recording.seed,
                now: Time::ZERO,
                wall: Wall::EPOCH,
                size: start.size,
                scheme: start.scheme,
                background: start.background,
                plain: start.plain,
                version: start.version.clone(),
                boxed: start.boxed,
                address: start.address.clone(),
                local: start.local,
                front: start.front,
                set_up: start.set_up,
                box_log: start.box_log.clone(),
                site: start.site.clone(),
                note: start.note,
                project: start.project,
                working: start.working.clone(),
                download_directory: self.attachment.download_directory(),
                kept: start.kept.clone(),
                credential: start.credential.clone(),
            });
            recorder.turn(self.env.now, self.env.wall);
            recording.recorder = Some(recorder);
        }
        self.report(host::Report::Start(start));
    }

    fn finish_handoff(&mut self, credential: Option<Secret>, mut kept: Vec<jig_client::Record>) {
        let OriginStart::Loading(handed) = std::mem::replace(&mut self.origin_start, OriginStart::Ready) else {
            unreachable!("loaded the handed origin's files");
        };
        self.carry_preferences(&mut kept);
        let files =
            host::OriginFiles { address: handed.address, kept, credential, note: self.note, project: self.project };
        self.address.clone_from(&files.address);
        if let Some(recorder) = self.recording.as_mut().and_then(|recording| recording.recorder.as_mut()) {
            recorder.front_files(&files);
        }
        self.host.front_files(files);
        while let Some(request) = self.held.pop() {
            self.shell.down(request);
        }
        if self.local_wait {
            self.local_wait = false;
            self.report(host::Report::Local { link: Some(handed.link) });
        }
    }

    fn loopback_reports(&mut self) -> bool {
        let mut reported = false;
        while let Some((owner, report)) = self.loopback.reports.pop() {
            self.carry(report, owner);
            reported = true;
        }
        reported
    }

    fn start_reports(&mut self) -> bool {
        if let Some(loaded) = self.shell.loaded() {
            self.loaded = Some(loaded);
        }
        if self.closing {
            return false;
        }
        if self.start.is_some() && self.terminal.background() != Background::Waiting {
            if self.front {
                self.started(None, Vec::new());
                return true;
            }
            if let Some((credential, mut kept)) = self.loaded.take() {
                self.carry_preferences(&mut kept);
                self.started(credential, kept);
                return true;
            }
        }
        if matches!(self.origin_start, OriginStart::Loading(_))
            && let Some((credential, kept)) = self.loaded.take()
        {
            self.finish_handoff(credential, kept);
            return true;
        }
        false
    }

    fn reports(&mut self) {
        let woke = self.host.sample_clocks(self.env.now, self.env.wall) && self.size.is_some() && !self.closing;
        if let Some(recorder) = self.recording.as_mut().and_then(|recording| recording.recorder.as_mut()) {
            recorder.turn(self.env.now, self.env.wall);
        }
        let mut reported = self.start_reports();
        if self.size.is_some() {
            if woke {
                self.report(host::Report::Wake);
                reported = true;
            }
            reported |= self.loopback_reports();
            if let Some(link) = self.local.result.take() {
                self.report(host::Report::Local { link });
                reported = true;
            }
            if let Some(report) = self.attachment.result() {
                self.report(report);
                reported = true;
            }
            if let Some(opened) = self.opened.take() {
                self.report(host::Report::Opened { opened });
                reported = true;
            }
            if let Some(written) = self.shell.kept() {
                self.report(host::Report::Kept { written });
                reported = true;
            }
            while let Some(report) = self.box_child.as_mut().and_then(|front| front.reports.pop()) {
                match report {
                    front::Report::Stage(stage) => self.report(host::Report::Stage(stage)),
                    front::Report::Line(line) => self.report(host::Report::Front(line)),
                    front::Report::Link { engine, address, link } if !self.closing => {
                        let same = address == self.address;
                        let handed = Handed { engine, address, link };
                        if same {
                            self.load_origin(handed);
                        } else {
                            self.origin_start = OriginStart::Preparing(handed);
                        }
                    }
                    front::Report::Link { .. } => {}
                }
                reported = true;
            }
            while let Some(event) = self.shell.events().pop() {
                // The native shell has not iterated the replacement yet.
                if woke && matches!(&event, jig_client::Event::Streamed { .. } | jig_client::Event::StreamGone) {
                    continue;
                }
                if self.preferences_writing
                    && matches!(&event, jig_client::Event::Stored | jig_client::Event::NotStored)
                {
                    self.preferences_writing = false;
                    continue;
                }
                self.report(host::Report::Heard(event));
                reported = true;
            }
            if let Some(report) = handshake_report(&self.address, &mut self.handshake, self.shell.refused()) {
                self.report(report);
                reported = true;
            }
            if !self.closing && self.size != Some(self.terminal.size()) {
                let size = self.terminal.size();
                self.size = Some(size);
                self.report(host::Report::Resize(size));
                reported = true;
            }
            reported |= self.lending_progress();
            while !self.closing && !self.lending.busy() {
                let Some(key) = self.terminal.keys().pop() else { break };
                if self.record_key(&key) {
                    continue;
                }
                self.report(host::Report::Key(key));
                reported = true;
            }
            if !self.closing && self.host.deadline().is_some_and(|at| self.env.now >= at) {
                self.report(host::Report::Due);
                reported = true;
            }
        }
        if let Some(recorder) = self.recording.as_mut().and_then(|recording| recording.recorder.as_mut()) {
            recorder.deadline(self.host.deadline());
        }
        if reported && !self.closing && !self.lending.busy() {
            self.terminal.draw(self.host.frame());
        }
        if !self.closing
            && ((!self.front && self.size.is_none()) || matches!(self.origin_start, OriginStart::Loading(_)))
            && self.loaded.is_none()
            && !self.shell.work_pending(self.env.now)
            && self.shell.next_deadline().is_none()
            && self.shell.submissions().is_empty()
            && self.shell.completions().is_empty()
        {
            self.refused = true;
            self.close();
        }
    }

    fn record_key(&mut self, key: &Key) -> bool {
        if let Some(recording) = &mut self.recording
            && let Some(recorder) = &mut recording.recorder
        {
            match key {
                Key::Alt('M' | 'm') => {
                    recorder.deadline(self.host.deadline());
                    recorder.turn(self.env.now, self.env.wall);
                    recorder.mark(&mut self.host);
                    recorder.deadline(self.host.deadline());
                    recorder.turn(self.env.now, self.env.wall);
                    return true;
                }
                Key::Alt('S' | 's') => {
                    recorder.deadline(self.host.deadline());
                    recording.save.pending = Some(recorder.save(&mut self.host));
                    recorder.turn(self.env.now, self.env.wall);
                    return true;
                }
                Key::Alt(_)
                | Key::Char(_)
                | Key::Control(_)
                | Key::ControlAlt(_)
                | Key::ControlUnderscore
                | Key::Paste(_)
                | Key::PasteTooLong
                | Key::Enter
                | Key::Tab
                | Key::BackTab
                | Key::Backspace
                | Key::AltBackspace
                | Key::Delete
                | Key::Up
                | Key::Down
                | Key::Left
                | Key::Right
                | Key::ControlLeft
                | Key::ControlRight
                | Key::AltLeft
                | Key::AltRight
                | Key::Home
                | Key::End
                | Key::PageUp
                | Key::PageDown
                | Key::AltPageUp
                | Key::AltPageDown
                | Key::Escape => {}
            }
        }
        false
    }

    fn publish(&mut self) {
        if let Some(notes) = &mut self.notes {
            publish_files(&mut notes.submissions, &mut self.submit, 3);
        }
        publish_files(&mut self.local.submissions, &mut self.submit, 4);
        publish_files(&mut self.attachment.submissions, &mut self.submit, attachment::LANE);
        if let Some(root) = &mut self.spawn_root {
            publish_files(&mut root.submissions, &mut self.submit, 5);
        }
        if let Some(recording) = &mut self.recording {
            publish_files(&mut recording.save.submissions, &mut self.submit, 2);
        }
        while self.submit.room() > 0 {
            let Some(mut submit) = self.raw.pop() else { break };
            assert!(submit.op.raw() & TAG == 0, "signal token namespace");
            submit.op = Token::new(submit.op.raw() | TAG);
            if let Op::Cancel { target } = &mut submit.kind {
                *target = Token::new(target.raw() | TAG);
            }
            self.submit.push(submit);
        }
        while self.submit.room() > 0 {
            let Some(submit) = self.terminal.submissions().pop() else { break };
            self.submit.push(submit);
        }
        while self.submit.room() > 0 {
            let Some(submit) = self.shell.submissions().pop() else { break };
            self.submit.push(submit);
        }
    }
}

impl Host for Run {
    fn iterate(&mut self, now: Time, wall: Wall) {
        if let Some(recording) = &mut self.recording {
            recording.start(wall);
        }
        self.env.now = now;
        self.env.wall = wall;
        while self.io.is_ready() && self.raw.room() >= io::MAX_OUT_RESUME.submissions {
            io::resume(&mut self.io, &self.env, &mut self.told, &mut self.raw);
        }
        while !self.io.is_ready() && self.raw.room() >= io::MAX_OUT_UP.submissions {
            let Some(complete) = self.complete.pop() else { break };
            self.complete(complete);
        }
        while self.io.is_due(now) && self.raw.room() >= io::MAX_OUT_FIRE.submissions {
            io::fire(&mut self.io, &self.env, &mut self.told, &mut self.raw);
        }
        while let Some(event) = self.told.pop() {
            self.event(event);
        }
        if self.shell_running() {
            self.shell.iterate(now, wall);
        }
        self.terminal.iterate(now);
        if self.terminal.ended() {
            self.close();
        }
        self.loopback.fire(now, wall);
        self.reports();
        if let Some(recording) = &mut self.recording {
            if self.closing && self.shell.is_empty() && self.attachment.effects_done() && !recording.closing {
                recording.save.pending = recording.recorder.as_ref().map(|recorder| recorder.save(&mut self.host));
                recording.closing = true;
                recording.save.closing = true;
            }
            recording.save.progress(now);
        }
        self.local.progress(now);
        self.attachment.progress(now, self.closing);
        if let Some(root) = &mut self.spawn_root {
            root.progress(now);
        }
        if let Some(notes) = &mut self.notes {
            notes.closing = self.closing && self.shell.is_empty();
            notes.progress(now);
        }
        let recorded = self.recording.as_ref().is_none_or(|recording| recording.save.closed());
        if self.closing
            && recorded
            && self.notes.as_ref().is_none_or(FileSave::closed)
            && self.local.closed()
            && self.attachment.closed()
        {
            self.terminal.close();
        }
        self.io.reclaim();
        self.open();
        self.front_progress();
        while self.io.takes() && self.raw.room() >= io::MAX_OUT_DOWN.submissions {
            let Some(request) = self.loopback.requests.pop() else { break };
            self.down(request);
        }
        self.publish();
    }

    fn completions(&mut self) -> &mut Queue<Complete> {
        &mut self.complete
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        &mut self.submit
    }
    fn work_pending(&self, now: Time) -> bool {
        if self.recording.as_ref().is_some_and(|recording| recording.save.pending() || recording.save.io.is_due(now)) {
            return true;
        }
        self.lending.pending(self.terminal.lent())
            || self
                .box_child
                .as_ref()
                .is_some_and(|front| front.pending() || (!front.reports.is_empty() && self.size.is_some()))
            || self.spawn_root.as_ref().is_some_and(|root| root.pending() || root.io.is_due(now))
            || self.local.pending()
            || self.local.io.is_due(now)
            || self.attachment.pending(now)
            || self.notes.as_ref().is_some_and(|notes| notes.pending() || notes.io.is_due(now))
            || !self.loopback.requests.is_empty()
            || (!self.loopback.reports.is_empty() && self.size.is_some())
            || !self.complete.is_empty()
            || !self.raw.is_empty()
            || !self.submit.is_empty()
            || !self.told.is_empty()
            || (!self.opens.is_empty() && !self.opening)
            || self.io.is_ready()
            || self.io.is_due(now)
            || (self.shell_running() && self.shell.work_pending(now))
            || self.handed_origin().is_some()
            || self.terminal.work_pending(now)
            || self.next_policy_deadline().is_some_and(|at| now >= at)
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        let recording = self.recording.as_ref().and_then(|recording| recording.save.io.next_deadline());
        [
            self.shell.next_deadline(),
            self.terminal.next_deadline(),
            self.io.next_deadline(),
            recording,
            self.local.io.next_deadline(),
            self.attachment.deadline(),
            self.spawn_root.as_ref().and_then(|root| root.io.next_deadline()),
            self.notes.as_ref().and_then(|notes| notes.io.next_deadline()),
        ]
        .into_iter()
        .flatten()
        .min()
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        [
            self.shell.next_policy_deadline(),
            self.loopback.deadline(),
            if self.closing || self.size.is_none() { None } else { self.host.deadline() },
        ]
        .into_iter()
        .flatten()
        .min()
    }
    fn is_empty(&self) -> bool {
        if self.recording.as_ref().is_some_and(|recording| !recording.save.closed()) {
            return false;
        }
        self.closing
            && !self.lending.busy()
            && self.local.closed()
            && self.attachment.closed()
            && self.spawn_root.as_ref().is_none_or(LocalFile::closed)
            && self.notes.as_ref().is_none_or(FileSave::closed)
            && self.terminal.closed()
            && self.shell.is_empty()
            && self.io.is_empty()
            && self.complete.is_empty()
            && self.submit.is_empty()
            && self.raw.is_empty()
            && self.told.is_empty()
    }
    fn exit(&self) -> Option<Exit> {
        self.is_empty().then(|| {
            Exit::Code(if self.refused || self.terminated { 1 } else { self.box_exit().map_or(0, |(code, _)| code) })
        })
    }
    fn operations(&self) -> u32 {
        self.operations
    }
}

struct Recording {
    save: FileSave,
    recorder: Option<journey::Recorder>,
    seed: u64,
    closing: bool,
}

impl Recording {
    fn new(root: Fd, user: u32, seed: u64) -> Self {
        Self { save: FileSave::new(root, user, seed, b"tui", b""), recorder: None, seed, closing: false }
    }

    fn start(&mut self, wall: Wall) {
        if self.save.path.is_empty() {
            let mut name = skein_lib::Writer::new(26);
            name.put(b"recording-").expect("recording prefix");
            wall.write_basic_utc(&mut name).expect("sixteen UTC bytes");
            self.save.path = name.finish();
            self.save.retain = true;
        }
    }
}

// Each private writer owns its file lane (skein/docs/design/runtime/io/files.md).
#[derive(Clone, Copy, PartialEq, Eq)]
enum SaveStage {
    Ready,
    Opening,
    Listing,
    Removing,
    Writing { recording: bool },
    ClosingPrivate,
    ClosingRoot,
    Closed,
}

struct SavedFile {
    path: Box<[u8]>,
    bytes: Box<[u8]>,
}

/// A private replace, serialized with later saves and drained before LEAVE.
/// temper/docs/design/client/tui/journeys.md, 3.1; skein/docs/design/runtime/io/files.md, 11.
struct FileSave {
    io: io::file_layer::FileIo,
    env: Env<io::file_layer::Limits>,
    root: Option<Token>,
    private: Option<Token>,
    stage: SaveStage,
    events: Queue<io::file::Event>,
    pending: Option<Box<[u8]>>,
    active: Option<SavedFile>,
    noted: Option<Box<[u8]>>,
    path: Box<[u8]>,
    directory: Box<[u8]>,
    retain: bool,
    removals: Vec<Box<[u8]>>,
    stored: bool,
    submissions: Queue<Submit>,
    closing: bool,
}

impl FileSave {
    fn new(root: Fd, user: u32, seed: u64, directory: &[u8], path: &[u8]) -> Self {
        // Four descriptors cover the parent, private directory, target and temporary.
        let limits = io::file_layer::Limits {
            files: 4,
            read: 1,
            entries: u32::MAX,
            whole: u32::MAX,
            timeout: Duration::from_secs(30),
        };
        let mut io = io::file_layer::FileIo::with_limits(&limits).with_effective_user(user);
        io.seed_randomness(seed);
        let root = io.adopt_root(root).expect("private save root room");
        Self {
            io,
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            root: Some(root),
            private: None,
            stage: SaveStage::Ready,
            events: Queue::uncapped(),
            pending: None,
            active: None,
            noted: None,
            path: path.into(),
            directory: directory.into(),
            retain: false,
            removals: Vec::new(),
            stored: false,
            submissions: Queue::with_capacity(4),
            closing: false,
        }
    }

    fn complete(&mut self, now: Time, complete: Complete) {
        self.env.now = now;
        io::file_layer::step::up(&mut self.io, &self.env, complete, &mut self.events, &mut self.submissions);
    }

    fn request(&mut self, stage: SaveStage, request: io::file::Request) {
        self.stage = stage;
        io::file_layer::step::down(&mut self.io, &self.env, request, &mut self.events, &mut self.submissions);
    }

    fn progress(&mut self, now: Time) {
        use io::file::{Event, Expect, Request};
        self.env.now = now;
        if self.io.is_due(now) {
            io::file_layer::step::expire(&mut self.io, &self.env, &mut self.submissions);
        }
        while let Some(event) = self.events.pop() {
            match self.stage {
                SaveStage::Opening => {
                    if let Event::Opened { file, .. } = event {
                        self.private = Some(file);
                    } else {
                        self.active = None;
                        self.retain = false;
                    }
                    self.stage = SaveStage::Ready;
                }
                SaveStage::Listing => {
                    self.retain = false;
                    if let Event::Listed { entries, .. } = event {
                        self.removals = entries
                            .into_vec()
                            .into_iter()
                            .filter(|entry| entry.kind == io::kernel::Kind::File && recording_name(&entry.name))
                            .map(|entry| entry.name)
                            .collect();
                        self.removals.sort();
                        self.removals.truncate(self.removals.len().saturating_sub(9));
                        self.removals.reverse();
                    }
                    self.stage = SaveStage::Ready;
                }
                SaveStage::Removing => self.stage = SaveStage::Ready,
                SaveStage::Writing { recording } => {
                    if recording {
                        self.stored = matches!(event, Event::Stored { .. });
                    }
                    self.stage = SaveStage::Ready;
                }
                SaveStage::ClosingPrivate => {
                    assert!(matches!(event, Event::Closed { .. }), "private save directory closed");
                    self.private = None;
                    self.stage = SaveStage::Ready;
                }
                SaveStage::ClosingRoot => {
                    assert!(matches!(event, Event::Closed { .. }), "private save parent closed");
                    self.root = None;
                    self.stage = SaveStage::Closed;
                }
                SaveStage::Ready | SaveStage::Closed => unreachable!("private save request in flight"),
            }
        }
        if self.stage != SaveStage::Ready || !self.io.takes() || self.submissions.room() < 2 {
            return;
        }
        let owner = Token::new(1);
        if self.retain
            || !self.removals.is_empty()
            || self.active.is_some()
            || self.pending.is_some()
            || self.noted.is_some()
        {
            if let Some(root) = self.private {
                if self.retain {
                    let root = self.io.descriptor(root).expect("open private directory");
                    self.request(SaveStage::Listing, Request::List { owner, root });
                } else if let Some(name) = self.removals.pop() {
                    let root = self.io.descriptor(root).expect("open private directory");
                    self.request(SaveStage::Removing, Request::Remove { owner, root, name, directory: false });
                } else {
                    let SavedFile { path, bytes } = self.active.take().or_else(|| self.next()).expect("queued save");
                    self.request(
                        SaveStage::Writing { recording: path == self.path },
                        Request::Store { owner, root, path, bytes, expected: Expect::Any, no_follow: true },
                    );
                }
            } else {
                self.active = self.next();
                self.request(
                    SaveStage::Opening,
                    Request::OpenPrivate {
                        owner,
                        root: self.root.expect("private save parent"),
                        path: self.directory.clone(),
                    },
                );
            }
        } else if self.closing {
            if let Some(file) = self.private {
                self.request(SaveStage::ClosingPrivate, Request::Close { owner, file });
            } else {
                self.request(
                    SaveStage::ClosingRoot,
                    Request::Close { owner, file: self.root.expect("private save parent") },
                );
            }
        }
    }

    fn next(&mut self) -> Option<SavedFile> {
        if let Some(bytes) = self.noted.take() {
            Some(SavedFile { path: b"sign-in".as_slice().into(), bytes })
        } else {
            self.pending.take().map(|bytes| {
                self.stored = false;
                SavedFile { path: self.path.clone(), bytes }
            })
        }
    }

    fn pending(&self) -> bool {
        !self.submissions.is_empty()
            || !self.events.is_empty()
            || (self.stage == SaveStage::Ready
                && (self.retain
                    || !self.removals.is_empty()
                    || self.active.is_some()
                    || self.pending.is_some()
                    || self.noted.is_some()
                    || self.closing))
    }

    fn closed(&self) -> bool {
        self.submissions.is_empty() && self.stage == SaveStage::Closed && self.io.open_files() == 0 && self.io.takes()
    }
}

// Only exact UTC basic timestamps name recordings, never a temporary or another TUI file.
fn recording_name(name: &[u8]) -> bool {
    let Some(time) = name.strip_prefix(b"recording-") else { return false };
    if time.len() != 16 || time.get(8) != Some(&b'T') || time.get(15) != Some(&b'Z') {
        return false;
    }
    let number = |range| {
        let text = core::str::from_utf8(time.get(range)?).ok()?;
        text.bytes().all(|byte| byte.is_ascii_digit()).then(|| text.parse::<u32>().ok()).flatten()
    };
    let date = number(0..4).zip(number(4..6)).zip(number(6..8));
    let clock = number(9..11).zip(number(11..13)).zip(number(13..15));
    let (Some(((year, month), day)), Some(((hour, minute), second))) = (date, clock) else { return false };
    skein_lib::Civil {
        year,
        month: u8::try_from(month).expect("two decimal digits"),
        day: u8::try_from(day).expect("two decimal digits"),
    }
    .valid()
        && hour < 24
        && minute < 60
        && second < 60
}

// The namespace includes cancellation targets as well as file operations.
fn publish_files(source: &mut Queue<Submit>, target: &mut Queue<Submit>, lane: u8) {
    while target.room() > 0 {
        let Some(mut submit) = source.pop() else { break };
        submit.op = Token::tagged(lane, submit.op.raw()).expect("file namespace");
        if let Op::Cancel { target } = &mut submit.kind {
            *target = Token::tagged(lane, target.raw()).expect("file cancel namespace");
        }
        target.push(submit);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LocalStage {
    Ready,
    Opening,
    Stating,
    Reading,
    Closing,
    ClosingRoot,
}

/// A bounded private read on the loop, with the checks of skein-shell's
/// `read_private_file` (temper/docs/design/client/tui/directory.md, 1).
struct LocalFile {
    io: io::file_layer::FileIo,
    env: Env<io::file_layer::Limits>,
    root: Fd,
    owned: Option<Token>,
    closing: bool,
    user: u32,
    stage: LocalStage,
    file: Option<Token>,
    events: Queue<io::file::Event>,
    submissions: Queue<Submit>,
    pending: Option<Box<[u8]>>,
    link: Option<Secret>,
    #[expect(clippy::option_option, reason = "a completed read can find no private file")]
    result: Option<Option<Secret>>,
}

impl LocalFile {
    fn new(root: Fd, user: u32) -> Self {
        let limits =
            io::file_layer::Limits { files: 2, read: 4097, entries: 1, whole: 4097, timeout: Duration::from_secs(30) };
        Self {
            io: io::file_layer::FileIo::with_limits(&limits),
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            root,
            owned: None,
            closing: false,
            user,
            stage: LocalStage::Ready,
            file: None,
            events: Queue::uncapped(),
            submissions: Queue::with_capacity(4),
            pending: None,
            link: None,
            result: None,
        }
    }

    fn complete(&mut self, now: Time, complete: Complete) {
        self.env.now = now;
        io::file_layer::step::up(&mut self.io, &self.env, complete, &mut self.events, &mut self.submissions);
    }

    fn request(&mut self, stage: LocalStage, request: io::file::Request) {
        self.stage = stage;
        io::file_layer::step::down(&mut self.io, &self.env, request, &mut self.events, &mut self.submissions);
    }

    fn finish(&mut self) {
        if let Some(file) = self.file {
            self.request(LocalStage::Closing, io::file::Request::Close { owner: Token::new(1), file });
        } else {
            self.stage = LocalStage::Ready;
            self.result = Some(self.link.take());
        }
    }

    fn event(&mut self, event: io::file::Event) {
        use io::file::{Event, Request};
        match self.stage {
            LocalStage::Opening => {
                if let Event::Opened { file, .. } = event {
                    self.file = Some(file);
                    self.request(LocalStage::Stating, Request::Stat { owner: Token::new(1), file });
                } else {
                    self.finish();
                }
            }
            LocalStage::Stating => {
                if let Event::Stated { stat, .. } = event
                    && self.private(&stat)
                {
                    self.request(
                        LocalStage::Reading,
                        Request::ReadAt {
                            owner: Token::new(1),
                            file: self.file.expect("opened link"),
                            offset: 0,
                            max: 4097,
                        },
                    );
                } else {
                    self.finish();
                }
            }
            LocalStage::Reading => {
                if let Event::Read { bytes, .. } = event
                    && bytes.len() <= 4096
                {
                    self.link = Some(Secret::new(bytes.strip_suffix(b"\n").unwrap_or(&bytes).into()));
                }
                self.finish();
            }
            LocalStage::Closing => {
                self.file = None;
                self.stage = LocalStage::Ready;
                self.result = Some(self.link.take());
            }
            LocalStage::ClosingRoot => {
                self.owned = None;
                self.stage = LocalStage::Ready;
            }
            LocalStage::Ready => unreachable!("local request in flight"),
        }
    }

    #[expect(clippy::verbose_bit_mask, reason = "the private-file rule names the group and other permission bits")]
    fn private(&self, stat: &io::kernel::Stat) -> bool {
        stat.kind == io::kernel::Kind::File
            && stat.owner == self.user
            && stat.mode & 0o077 == 0
            && stat.links == 1
            && stat.size <= 4096
    }

    fn progress(&mut self, now: Time) {
        use io::file::Request;
        self.env.now = now;
        if self.io.is_due(now) {
            io::file_layer::step::expire(&mut self.io, &self.env, &mut self.submissions);
        }
        while let Some(event) = self.events.pop() {
            self.event(event);
        }
        if self.stage != LocalStage::Ready || !self.io.takes() || self.submissions.room() < 2 {
            return;
        }
        if let Some(name) = self.pending.take() {
            self.request(
                LocalStage::Opening,
                Request::OpenReadNoFollow { owner: Token::new(1), root: self.root, name },
            );
        } else if self.closing
            && let Some(file) = self.owned
        {
            self.request(LocalStage::ClosingRoot, Request::Close { owner: Token::new(1), file });
        }
    }

    fn pending(&self) -> bool {
        !self.events.is_empty()
            || !self.submissions.is_empty()
            || self.pending.is_some()
            || self.result.is_some()
            || (self.closing && self.owned.is_some() && self.stage == LocalStage::Ready)
    }

    fn closed(&self) -> bool {
        self.stage == LocalStage::Ready
            && self.owned.is_none()
            && self.io.open_files() == 0
            && self.io.takes()
            && self.pending.is_none()
            && self.submissions.is_empty()
    }
}

pub(crate) mod testing {
    use super::{Run, host};

    /// Give the simulated run a save duty without adding a terminal gesture.
    pub fn save(run: &mut Run, save: host::Save) {
        run.attachment.save(save);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tls_errors_have_the_handshakes_words() {
        use skein_tls::client::{Certificate, Error};
        use temper_client_tui::Handshake;
        for (error, expected) in [
            (Error::Certificate(Certificate::Issuer), Handshake::Untrusted),
            (Error::Certificate(Certificate::Invalid), Handshake::Untrusted),
            (Error::Certificate(Certificate::Expired), Handshake::Expired),
            (Error::Certificate(Certificate::NotYetValid), Handshake::NotYetValid),
            (Error::Certificate(Certificate::Name), Handshake::OtherName),
            (Error::Protocol, Handshake::Failed),
            (Error::Decrypt, Handshake::Failed),
            (Error::Alert(42), Handshake::Failed),
            (Error::TooLong, Handshake::Failed),
            (Error::FlightTooLong, Handshake::Failed),
            (Error::Truncated, Handshake::Failed),
            (Error::Stream(skein_lib::stream::Fault::Reset), Handshake::Failed),
            (Error::Other, Handshake::Failed),
        ] {
            assert_eq!(handshake(error), expected, "{error:?}");
        }
    }

    #[test]
    fn handshake_reports_only_changes_and_never_at_http() {
        use skein_tls::client::{Certificate, Error};
        let https = Origin::parse(b"https://dev.fabrig.ai").expect("origin");
        let mut previous = None;
        assert!(handshake_report(&https, &mut previous, None).is_none());
        for failed in [
            Some(Error::Certificate(Certificate::Issuer)),
            Some(Error::Certificate(Certificate::Invalid)),
            Some(Error::Certificate(Certificate::Expired)),
            None,
        ] {
            let report = handshake_report(&https, &mut previous, failed).expect("changed failure");
            let host::Report::Handshake { failed: reported } = report else { panic!("handshake report") };
            assert_eq!(reported, failed.map(handshake));
            assert!(handshake_report(&https, &mut previous, failed).is_none(), "unchanged error");
        }
        let http = Origin::parse(b"http://127.0.0.1:8367").expect("origin");
        assert!(handshake_report(&http, &mut previous, Some(Error::Other)).is_none());
        assert_eq!(previous, None);
    }

    fn settings() -> Settings {
        use crate::start::testing::{origin, run_settings};
        let address = origin();
        let Origin::Http(socket) = address else { panic!("plain origin") };
        run_settings(jig_client_shell_native::Engine::Plain(io::Addr::Ip(socket)), address)
    }

    #[test]
    fn the_run_gives_the_host_the_words_its_stock_limits_were_checked_with() {
        let mut settings = settings();
        let zone = 90;
        settings.limits = limits::Checked::stock_with_zone(zone);
        let run =
            Run::new(settings, Fd::new(3), 1000, 7, Fd::new(0), Fd::new(1), Fd::new(4)).expect("synthetic descriptors");
        assert_eq!(run.host.view_words().zone_minutes, zone);
    }

    #[test]
    fn the_run_hands_the_terminal_and_build_to_start() {
        let mut settings = settings();
        settings.plain = true;
        settings.version = b"0.0.0 (b948f40d6df1)".as_slice().into();
        settings.link_file = Some(b"link".as_slice().into());
        settings.record = Some(Fd::new(8));
        let mut run =
            Run::new(settings, Fd::new(3), 1000, 7, Fd::new(0), Fd::new(1), Fd::new(4)).expect("synthetic descriptors");
        run.started(None, Vec::new());
        let frame = String::from_utf8(run.host.frame().print().into_vec()).unwrap();
        let mut rows = frame.lines();
        assert_eq!(rows.next().unwrap().trim_end(), "");
        assert_eq!(rows.next().unwrap().trim_end(), " temper 0.0.0 (b948f40d6df1)");
        let recorder = run.recording.as_ref().unwrap().recorder.as_ref().unwrap();
        let lines = journey::lines(&recorder.save(&mut run.host)).expect("recorded Start");
        assert!(lines.contains(&journey::Line::Plain));
        assert!(lines.contains(&journey::Line::Version(b"0.0.0 (b948f40d6df1)".as_slice().into())));
    }

    #[test]
    fn the_run_reports_and_records_a_wake_even_without_input() {
        const AWAKE: Duration = Duration::from_secs(1);
        const SLEPT: Duration = Duration::from_secs(2 * 60 * 60);
        for ended_while_asleep in [false, true] {
            let mut settings = settings();
            settings.record = Some(Fd::new(8));
            let mut run = Run::new(settings, Fd::new(3), 1000, 7, Fd::new(0), Fd::new(1), Fd::new(4))
                .expect("synthetic descriptors");
            run.started(Some(Secret::new(Box::new([7; 40]))), Vec::new());
            run.recording.as_mut().unwrap().recorder.as_mut().unwrap().deadline(run.host.deadline());
            run.shell.events().push(jig_client::Event::Streamed {
                message: jig_client::Streamed::Record(crate::host::tests::hello_bytes()),
            });
            run.reports();
            if ended_while_asleep {
                run.shell.events().push(jig_client::Event::StreamGone);
            }
            run.env.now = run.env.now.saturating_add(AWAKE);
            run.env.wall = Wall::from_nanos(SLEPT.as_nanos());
            run.reports();
            let frame = String::from_utf8(run.host.frame().text().into_vec()).unwrap();
            assert!(frame.lines().last().unwrap().trim_start().starts_with("● Offline"), "{frame}");
            let recorder = run.recording.as_ref().unwrap().recorder.as_ref().unwrap();
            let saved = recorder.save(&mut run.host);
            let lines = journey::lines(&saved).expect("recorded wake");
            let at = lines.iter().position(|line| *line == journey::Line::Wake).expect("wake report");
            assert!(matches!(&lines[at + 1..], [journey::Line::Unstream, journey::Line::Replacing { .. }, ..]));
            assert!(!lines.contains(&journey::Line::Gone), "a queued end belongs to the old stream");
            assert!(journey::prove(&saved).is_ok(), "a wake replays its duties and frame");
        }
    }

    #[test]
    fn recording_keys_pass_to_the_host_without_a_root() {
        let mut run = Run::new(settings(), Fd::new(3), 1000, 7, Fd::new(0), Fd::new(1), Fd::new(4))
            .expect("adopt synthetic descriptors without kernel calls");
        for key in [Key::Alt('M'), Key::Alt('S'), Key::Alt('m'), Key::Alt('s')] {
            assert!(!run.record_key(&key), "no interception without a root: {key:?}");
        }
    }

    #[test]
    fn the_runs_start_carries_the_captured_box_facts_only_in_front() {
        for setup in [None, Some(false), Some(true)] {
            let mut settings = settings();
            settings.front = setup.map(|set_up| Front {
                executable: b"/bin/temper".as_slice().into(),
                directories: temper_shell::directories::Directories {
                    config: b"/config".as_slice().into(),
                    data: b"/data".as_slice().into(),
                    cache: b"/cache".as_slice().into(),
                    origins: [skein_shell::Origin::Flag; 3],
                },
                set_up,
                arguments: Box::new([]),
                environment: Box::new([]),
                directory: Fd::new(5),
                log: b"/data/box/logs/box.log".as_slice().into(),
                site: b"localhost:9443".as_slice().into(),
            });
            settings.record = Some(Fd::new(8));
            let mut run = Run::new(settings, Fd::new(3), 1000, 7, Fd::new(0), Fd::new(1), Fd::new(4))
                .expect("synthetic descriptors");
            run.started(None, Vec::new());
            let log = if setup.is_some() { b"/data/box/logs/box.log".as_slice() } else { b"" };
            let saved = run
                .recording
                .as_ref()
                .expect("recording")
                .recorder
                .as_ref()
                .expect("started recorder")
                .save(&mut run.host);
            let records = journey::lines(&saved).expect("start records");
            assert_eq!(records.contains(&journey::Line::SetUp), setup == Some(true));
            assert_eq!(records.contains(&journey::Line::BoxLog(log.into())), setup.is_some());
            assert_eq!(records.contains(&journey::Line::Site(b"localhost:9443".as_slice().into())), setup.is_some());
            assert!(run.box_child.as_ref().is_none_or(|child| child.requests.is_empty()), "facts precede fetching");
        }
    }

    #[test]
    fn the_tuis_closing_also_closes_its_listener() {
        let mut run = Run::new(settings(), Fd::new(3), 1000, 7, Fd::new(0), Fd::new(1), Fd::new(4))
            .expect("synthetic descriptors");
        assert!(run.loopback.listen(true).is_none());
        let Some(io::Request::Listen { owner, .. }) = run.loopback.requests.pop() else { panic!("listen request") };
        let listener = Token::new(10);
        run.event(io::Event::Listening { owner, listener, addr: io::Addr::Ip(([127, 0, 0, 1], 43210).into()) });
        run.close();
        assert_eq!(run.loopback.requests.pop(), Some(io::Request::Abort { entity: listener }));
        assert!(run.loopback.requests.is_empty());
        assert!(run.loopback.reports.is_empty(), "no queued listener report after shutdown");
    }

    #[test]
    fn a_signal_drops_a_link_already_waiting_to_be_reported() {
        let mut settings = settings();
        settings.front = Some(Front {
            set_up: false,
            executable: b"/bin/temper".as_slice().into(),
            directories: temper_shell::directories::Directories {
                config: b"/config".as_slice().into(),
                data: b"/data".as_slice().into(),
                cache: b"/cache".as_slice().into(),
                origins: [skein_shell::Origin::Flag; 3],
            },
            arguments: Box::new([]),
            environment: Box::new([]),
            directory: Fd::new(5),
            log: b"/data/box/logs/box.log".as_slice().into(),
            site: b"localhost:9443".as_slice().into(),
        });
        let mut run =
            Run::new(settings, Fd::new(3), 1000, 7, Fd::new(0), Fd::new(1), Fd::new(4)).expect("synthetic descriptors");
        run.started(None, Vec::new());
        run.box_child.as_mut().expect("front").reports.push(front::Report::Link {
            engine: io::Addr::Ip("[::1]:9400".parse().expect("handed engine")),
            address: temper_client_tui::Origin::Http("[::1]:9400".parse().expect("fixture socket")),
            link: Secret::new(
                b"http://[::1]:9400/sign-in?secret=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".as_slice().into(),
            ),
        });
        run.event(io::Event::Shutdown { signal: io::kernel::ServiceSignal::Terminate, from: None });
        run.reports();
        assert!(run.closing);
        assert!(!run.front_ready(), "no point or connection while closing");
        assert!(run.held.is_empty());
    }
}
