//! One call, hosted with process streams or with a byte result (temper/docs/design/client/ctl/mcp.md, 5 and 8).
use crate::{
    arguments::{self, Class},
    calls::Pin,
    directory::{Directory, Identity, copy::Copy as FileCopy},
    limits,
    output::{self, Output},
    recovery::Recovery,
    signing::{Credential, Signing},
    transport::Memory,
    waited::{self, Act},
};
use jig_client_shell_native::Shell;
use skein_io::{
    self as io,
    kernel::{Complete, Exit, Fd, Op, ServiceSignal, Submit},
};
use skein_lib::{
    Duration, Env, Queue, Time, Token, Wall,
    stream::{Down, Read, Up},
};
use skein_shell::Host;
use temper_client_tools::{jig::call::Parsed, root};
mod box_call;
mod chat_files;
mod input;
mod link;
mod service;
mod settings_input;
mod sign_in;
mod way;
const TAG: u64 = 1 << 61;
const FILES: u64 = 1 << 62;
const ROOM: u32 = (limits::EXCHANGES + 1) * 128; // Two bounded socket bursts plus pipe and file completions.
/// Descriptors opened by the entry point; parent belongs to this host.
#[derive(Clone, Copy)]
pub struct Startup {
    pub parent: Option<Fd>,
    pub file_parent: Option<Fd>,
    pub stdin: Fd,
    pub stdout: Fd,
    pub stderr: Fd,
    pub signals: Fd,
    pub user: u32,
    pub seed: u64,
}
impl Startup {
    pub(crate) fn call_startup(self) -> CallStartup {
        CallStartup { parent: self.parent, file_parent: self.file_parent, user: self.user, seed: self.seed }
    }
}
#[derive(Clone, Copy)]
pub(crate) struct CallStartup {
    pub(crate) parent: Option<Fd>,
    pub(crate) file_parent: Option<Fd>,
    pub(crate) user: u32,
    pub(crate) seed: u64,
}
/// One parsed call, with DIRECTORY's leaf, absent for help.
pub struct Invocation {
    pub directory: Option<Box<[u8]>>,
    pub parsed: Parsed,
}
/// Whether the invocation awaits its act's answer or a condition on its watch.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Waiting {
    Answer,
    Condition,
}
/// The one-call runner. The process shell supplies pipes and signals; a hosted call supplies neither.
pub struct OneShot {
    directory: Directory,
    call: Option<Parsed>,
    class: Class,
    bound: Option<Box<crate::box_session::Call>>,
    box_selection: Option<Box<box_call::Selection>>,
    box_signing_out: Option<()>,
    waiting: Waiting,
    pub(crate) root: root::Root,
    root_env: Env<root::Limits>,
    connections: jig_client_shell_native::Limits,
    requests: Queue<root::Request>,
    gathered: Queue<jig_client::Request>,
    pub(crate) transport: Option<Memory>,
    #[cfg(test)]
    pub(crate) test_connections: Option<jig_client_shell_native::Limits>,
    signing: Option<Signing>,
    service_sign_in_file: Option<()>,
    service_file: Option<service::ServiceFile>,
    link_file: Option<link::LinkFile>,
    recovery: Recovery,
    startup: CallStartup,
    until: Option<Time>,
    link: jig_client::Link,
    heard: Option<()>,
    connected: Option<()>,
    act: Act,
    connection_refused: Option<()>,
    io: io::Io,
    env: Env<io::Limits>,
    output: Output,
    signals: Option<Token>,
    stdin: Option<Token>,
    input: Option<Vec<u8>>,
    settings_input: Option<settings_input::SettingsInput>,
    way: Option<way::WayCopy>,
    attachments: Vec<Box<[u8]>>,
    download_print: Option<Box<[u8]>>,
    settings_notices: Vec<u8>,
    stdin_ended: Option<()>,
    value: Option<skein_lib::Secret>,
    preparing: bool,
    complete: Queue<Complete>,
    submit: Queue<Submit>,
    raw: Queue<Submit>,
    told: Queue<io::Event>,
    status: Option<u8>,
    closed: bool,
    cut: Option<Cut>,
    move_file: Option<Box<[u8]>>,
    exporting: bool,
    file_end: Option<temper_client_tools::jig::FileEnd>,
    recording: Option<u32>,
}
enum Cut {
    Terminated,
    PublicationChanged,
}

impl OneShot {
    /// # Errors
    /// Returns unusable client limits; the shipped preset is representable.
    pub fn new(call: Invocation, startup: Startup) -> Result<Self, jig_client::Unusable> {
        Self::with_text_files(call, startup, Vec::new())
    }
    /// Construct with each amendment text file's parent opened before the loop.
    /// # Errors
    /// Returns unusable client limits.
    pub fn with_text_files(
        call: Invocation,
        startup: Startup,
        files: Vec<(u8, Fd)>,
    ) -> Result<Self, jig_client::Unusable> {
        let mut host = Self::build(Some(call), startup.call_startup(), Some(startup), files, root::CallStyle::Shell)?;
        host.prepare_start();
        Ok(host)
    }

    pub(crate) fn skill(startup: Startup, text: Box<[u8]>) -> Result<Self, jig_client::Unusable> {
        let mut host = Self::build(None, startup.call_startup(), Some(startup), Vec::new(), root::CallStyle::Shell)?;
        host.output.push(false, text);
        host.finish(0, false);
        Ok(host)
    }

    pub(crate) fn install_skill(
        startup: CallStartup,
        process: Option<Startup>,
        copy: FileCopy,
    ) -> Result<Self, jig_client::Unusable> {
        let mut host = Self::build(None, startup, process, Vec::new(), root::CallStyle::Shell)?;
        host.directory.write_copy(copy, false);
        Ok(host)
    }

    pub(crate) fn capture(
        call: Invocation,
        startup: CallStartup,
        pin: Option<Pin>,
        wait_most: Option<Duration>,
        style: root::CallStyle,
    ) -> Self {
        let mut host = Self::build(Some(call), startup, None, Vec::new(), style).expect("shipped client limits");
        host.prepare_start();
        if let Some(pin) = pin {
            host.directory.require_identity(Identity::Pinned(pin));
        }
        if let Some(most) = wait_most {
            host.root_env.limits.tools.wait = host.root_env.limits.tools.wait.min(most);
        }
        host
    }
    fn build(
        invocation: Option<Invocation>,
        startup: CallStartup,
        process: Option<Startup>,
        files: Vec<(u8, Fd)>,
        style: root::CallStyle,
    ) -> Result<Self, jig_client::Unusable> {
        let limits = limits::native();
        let (directory, parsed) = invocation.map_or((None, None), |call| (call.directory, Some(call.parsed)));
        let class = match &parsed {
            Some(Parsed::Call { call, .. }) => arguments::class(call),
            Some(Parsed::File { .. }) | None => Class::Help,
        };
        let mut root = root::Root::with_call_style(&limits.root, startup.seed, style)?;
        // Only direct argv selects this projection; a hosted call is a decoded --call.
        if process.is_some() && parsed.as_ref().is_some_and(arguments::activity_thinking) {
            root.show_activity_thinking();
        }
        let mut io = io::Io::new(&limits.io);
        let (output, stdin, signals) = streams(&mut io, process, limits.io.output);
        assert!(limits::valid(&limits), "native transport limits are checked");
        let (exporting, move_file) = match &parsed {
            Some(Parsed::Call { call, .. })
                if call.tool == temper_client_tools::jig::rows::EXPORT_AT
                    || call.tool == temper_client_tools::jig::rows::IMPORT_AT =>
            {
                let index = usize::from(call.tool == temper_client_tools::jig::rows::EXPORT_AT);
                let Some(Some(temper_client_tools::jig::call::Values::One(
                    temper_client_tools::jig::call::Value::File(file),
                ))) = call.values.get(index)
                else {
                    unreachable!("move file")
                };
                (call.tool == temper_client_tools::jig::rows::EXPORT_AT, Some(file.clone()))
            }
            Some(Parsed::Call { .. } | Parsed::File { .. }) | None => (false, None),
        };
        let download = match &parsed {
            Some(Parsed::Call { call, .. }) => temper_client_tools::chat_files::destination(call).is_some(),
            Some(Parsed::File { .. }) | None => false,
        };
        let service_file = parsed.as_ref().and_then(service::ServiceFile::for_call);
        let link_file = parsed.as_ref().and_then(link::LinkFile::for_call);
        let preparing = parsed.is_some();
        Ok(Self {
            exporting,
            move_file,
            file_end: None,
            recording: None,
            directory: Directory::new(
                startup,
                directory.unwrap_or_default(),
                class,
                files,
                u32::try_from(limits.root.tools.ask_bytes).expect("call bound"),
                download,
            ),
            call: parsed,
            class,
            bound: None,
            box_selection: None,
            box_signing_out: None,
            waiting: if class == Class::Wait { Waiting::Condition } else { Waiting::Answer },
            root,
            connections: limits.connections,
            root_env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.root },
            requests: Queue::uncapped(),
            gathered: Queue::uncapped(),
            transport: None,
            #[cfg(test)]
            test_connections: None,
            signing: None,
            service_sign_in_file: None,
            service_file,
            link_file,
            recovery: Recovery::new(),
            startup,
            until: None,
            link: jig_client::Link::SignedOut,
            heard: None,
            connected: None,
            act: if class == Class::Act { Act::NotSent } else { Act::None },
            connection_refused: None,
            io,
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.io },
            output,
            signals,
            stdin,
            input: None,
            settings_input: None,
            way: None,
            attachments: Vec::new(),
            download_print: None,
            settings_notices: Vec::new(),
            stdin_ended: None,
            value: None,
            preparing,
            complete: Queue::with_capacity(ROOM),
            submit: Queue::with_capacity(ROOM),
            raw: Queue::with_capacity(ROOM),
            told: Queue::uncapped(),
            status: None,
            closed: false,
            cut: None,
        })
    }
    #[cfg(test)]
    pub(crate) fn test_document_bytes(&mut self, bytes: u32) {
        self.root_env.limits.domain.client.domain.document_bytes = u64::from(bytes);
        self.root_env.limits.domain.client.domain.long_text = bytes;
        self.root = root::Root::new(&self.root_env.limits, self.startup.seed).expect("fixture root limits");
    }
    pub(crate) fn cancel(&mut self) {
        self.cut = Some(Cut::Terminated);
    }
    pub(crate) fn publication_changed(&mut self) {
        self.cut = Some(Cut::PublicationChanged);
    }
    pub(crate) fn take_value(&mut self) -> crate::calls::Value {
        assert!(self.is_empty(), "the call has settled");
        let [stdout, stderr] = self.output.take();
        crate::calls::Value { status: self.status.expect("terminal status"), stdout, stderr }
    }
    fn request(&mut self, request: io::Request) {
        assert!(self.io.takes() && self.raw.room() >= io::MAX_OUT_DOWN.submissions, "host request room");
        io::down(&mut self.io, &self.env, request, &mut self.raw);
    }
    fn fail(&mut self, text: &[u8]) {
        if self.status.is_some() {
            return;
        }
        self.output.push(true, output::error_line(text));
        self.finish(1, false);
    }
    fn print(&mut self, printed: temper_client_tools::jig::Printed) {
        use temper_client_tools::jig::FileEnd;
        match printed.file {
            FileEnd::WriteNew { file } => {
                self.until = None;
                self.directory.write_charter(*file);
                return;
            }
            FileEnd::Download { path, bytes } => {
                self.until = None;
                self.download_print = Some(printed.stdout);
                self.directory.save_download(&path, bytes);
                return;
            }
            end @ (FileEnd::Keep | FileEnd::Remove | FileEnd::Service { .. }) => self.file_end = Some(end),
        }
        self.output.push(false, printed.stdout);
        if printed.status == 1 && !printed.stderr.is_empty() {
            self.fail(printed.stderr.strip_suffix(b"\n").unwrap_or(&printed.stderr));
        } else {
            self.output.push(true, printed.stderr);
            self.finish(printed.status, false);
        }
    }
    fn finish(&mut self, status: u8, signal: bool) {
        if self.status.is_some() {
            return;
        }
        if self.move_file.is_some() {
            let end = self.file_end.take().unwrap_or_else(|| {
                if self.exporting { self.root.file_end(1) } else { temper_client_tools::jig::FileEnd::Keep }
            });
            self.directory.end_record(end);
        }
        self.output.push(true, self.root.unanswered());
        self.status = Some(status);
        self.value = None;
        self.attachments.clear();
        self.until = None;
        if let Some(transport) = &mut self.transport {
            transport.close(self.env.now);
        }
        if let Some(signing) = &mut self.signing {
            signing.close();
        }
        if self.signing.is_none() {
            self.directory.close();
        }
        if signal {
            for request in self.output.close(true) {
                self.request(request);
            }
            self.closed = true;
        }
        for entity in [self.stdin.take(), self.signals.take()].into_iter().flatten() {
            self.request(io::Request::Abort { entity });
        }
    }
    fn root_event(&mut self, event: jig_client::Event) {
        root::step(&mut self.root, &self.root_env, root::Event::Client { event }, &mut self.requests);
    }

    fn local_start(&mut self) {
        if self.bound.is_some()
            || !matches!(self.class, Class::Pending | Class::SignOut)
            || !self.directory.ready()
            || self.recovery.loaded
        {
            return;
        }
        if self.signing.is_none() {
            let engine =
                self.directory.engine.unwrap_or_else(|| skein_io::Addr::Ip("127.0.0.1:0".parse().expect("loopback")));
            self.signing = Some(Signing::held(
                engine,
                self.directory.parent(),
                self.directory.leaf(),
                self.startup,
                &mut self.submit,
                self.connections,
                self.env.limits,
            ));
            return;
        }
        let signing = self.signing.as_mut().expect("local shell");
        let Some(shell) = &mut signing.shell else {
            self.fail(b"DIRECTORY's store cannot be read");
            return;
        };
        if let Some((token, records)) = shell.loaded() {
            self.recovery.loaded = true;
            if self.class == Class::Pending {
                let json = matches!(self.call, Some(Parsed::Call { json: true, .. }));
                let printed = crate::pending::print(records, json);
                self.output.push(false, printed.stdout);
                self.finish(printed.status, false);
            } else if let Some(token) = token {
                signing.credential = Credential::New;
                self.root_event(jig_client::Event::Start { kept: skein_lib::List::with_capacity(0) });
                self.root_event(jig_client::Event::SignIn { with: jig_client::With::Held(token) });
                self.until = Some(self.env.now.saturating_add(limits::DEADLINE));
            } else {
                self.fail(b"DIRECTORY is not signed in");
            }
        } else if self.recovery.unreadable(signing.opening, shell, self.env.now) {
            self.fail(b"DIRECTORY's store cannot be read");
        }
    }
    fn sign_out_keep(&mut self) {
        if self.class != Class::SignOut {
            return;
        }
        if self.bound.is_some() {
            self.box_sign_out_keep();
            return;
        }
        if !self.recovery.loaded {
            return;
        }
        let signing = self.signing.as_mut().expect("sign-out shell");
        let shell = signing.shell.as_mut().expect("loaded shell");
        if signing.credential == Credential::New && self.root.client().link().state == jig_client::Link::SignedOut {
            self.call = None;
            shell.keep(None);
            signing.credential = Credential::Writing;
        }
        if let Some(kept) = shell.kept() {
            if kept {
                self.finish(0, false);
            } else {
                self.fail(b"the sign-out token could not be kept");
            }
        }
    }
    fn client_events(&mut self) {
        loop {
            let event = if let Some(transport) = &mut self.transport {
                transport.events.pop()
            } else {
                self.signing.as_mut().and_then(|s| s.shell.as_mut()).and_then(|s| s.events().pop())
            };
            let Some(event) = event else { break };
            if matches!(&event, jig_client::Event::Reply { .. } | jig_client::Event::Streamed { .. }) {
                self.heard = Some(());
            }
            if self.class == Class::Act && !self.recovery.event(&event) {
                self.fail(b"not kept (DIRECTORY's store not written)");
                return;
            }
            let signed = self.signing.as_mut().is_some_and(|s| {
                if matches!(&event, jig_client::Event::Reply { exchange, .. } | jig_client::Event::Lost { exchange } if Some(*exchange) == s.exchange) {
                    s.exchange = None;
                    matches!(&event, jig_client::Event::Reply { .. })
                } else { false }
            });
            self.root_event(event);
            if signed && self.root.client().link().credential.is_none() {
                use jig_client::NotSignedIn;
                match self.root.client().link().not_signed_in {
                    Some(reason @ (NotSignedIn::NotReady | NotSignedIn::Busy)) => {
                        let signing = self.signing.as_mut().expect("link sign-in");
                        signing.last = Some(reason);
                        signing.again(self.env.now, self.until.expect("sign-in deadline"));
                    }
                    Some(NotSignedIn::Full { sign_ins, earliest, link_until }) => {
                        self.output.push(
                            true,
                            temper_client_domain_forge::sign_in::full_line(
                                "temper ctl",
                                sign_ins,
                                earliest,
                                link_until,
                            ),
                        );
                        self.finish(1, false);
                        return;
                    }
                    reason @ (Some(
                        NotSignedIn::Approval(_)
                        | NotSignedIn::LinkUsed
                        | NotSignedIn::LinkExpired
                        | NotSignedIn::LinkUnknown,
                    )
                    | None) => {
                        self.fail(if self.service_sign_in_file.is_some() {
                            b"the service credential was refused"
                        } else if self.signing.as_ref().is_some_and(|signing| signing.service.is_some()) {
                            b"the service link was refused: its credential was reissued since, or the service is unknown; an owner reissues it with temper ctl DIRECTORY party reissue PARTY --out FILE"
                        } else {
                            match reason {
                                Some(NotSignedIn::LinkUsed) => b"the sign-in link was refused: it was already used; temper-box serve prints a fresh one, and a signed-in client asks one with temper ctl DIRECTORY link --out FILE",
                                Some(NotSignedIn::LinkExpired) => b"the sign-in link was refused: it has expired; temper-box serve prints a fresh one, and a signed-in client asks one with temper ctl DIRECTORY link --out FILE",
                                Some(NotSignedIn::LinkUnknown) => b"the sign-in link was refused: temper does not know it, as another deployment's link or one it no longer remembers; temper-box serve prints a fresh one, and a signed-in client asks one with temper ctl DIRECTORY link --out FILE",
                                Some(NotSignedIn::Approval(_)) | None => b"the sign-in link was refused",
                                Some(NotSignedIn::Busy | NotSignedIn::NotReady | NotSignedIn::Full { .. }) => unreachable!("transient sign-in answer handled"),
                            }
                        });
                        return;
                    }
                }
            }
        }
    }
    fn client_progress(&mut self) {
        if self.status.is_some() {
            return;
        }
        if self.transport.is_none()
            && (matches!(self.class, Class::Read | Class::Wait | Class::Link)
                || self.class == Class::SignOut && self.bound.is_some())
            && self.directory.ready()
            && let Some(token) = self.directory.token.take()
        {
            let connections = self.connections;
            #[cfg(test)]
            let connections = self.test_connections.unwrap_or(connections);
            self.transport = Some(Memory::new(self.directory.engine.expect("loaded engine"), &connections));
            self.until = Some(self.env.now.saturating_add(limits::DEADLINE));
            self.root_event(jig_client::Event::Start { kept: skein_lib::List::with_capacity(0) });
            self.root_event(jig_client::Event::SignIn { with: jig_client::With::Held(token) });
        }
        self.signing_start();
        self.recovery_start();
        self.local_start();
        if self.class == Class::Pending {
            return;
        }
        if self.status.is_some() {
            return;
        }
        if self.signing.as_ref().is_some_and(|s| s.with.is_some()) {
            return;
        }
        if self.class == Class::Act && !self.recovery.loaded {
            return;
        }
        if self.transport.is_none() && self.signing.is_none() {
            return;
        }
        self.client_events();
        if self.status.is_some() {
            return;
        }
        if root::next_deadline(&self.root).is_some_and(|at| self.env.now >= at) {
            root::fire(&mut self.root, &self.root_env, &mut self.requests);
        }
        self.signing_retry();
        self.link_retry();
        self.root_requests();
        if self.status.is_some() {
            return;
        }
        if self.class == Class::Act {
            if let Some(shell) = self.signing.as_mut().and_then(|s| s.shell.as_mut()) {
                self.recovery.pump(shell);
            }
            if self.recovery.admits()
                && self.root.replayed()
                && self.recovery.sending == 0
                && self
                    .signing
                    .as_ref()
                    .and_then(|s| s.shell.as_ref())
                    .is_some_and(|shell| !shell.work_pending(self.env.now))
                && let Some(Parsed::Call { call, json }) = self.call.take()
            {
                self.until = Some(self.env.now.saturating_add(temper_client_tools::limits::call_deadline(&call)));
                let named = call.key.is_some();
                self.act =
                    if self.value.is_some() || self.exporting { Act::Once { named } } else { Act::Kept { named } };
                let event = if self.attachments.is_empty() {
                    root::Event::Call { number: 1, call, json, value: self.value.take() }
                } else {
                    let files = std::mem::take(&mut self.attachments).into_boxed_slice();
                    root::Event::MessageFiles { number: 1, call, json, files }
                };
                root::step(&mut self.root, &self.root_env, event, &mut self.requests);
            }
        }
        // The Call generated by Ready, and an Act admitted above, belong to this iteration.
        self.root_requests();
        root::settle(&mut self.root, &self.root_env, &mut self.requests);
        self.root_requests();
        self.carry();
        if self.class == Class::Act
            && self.recovery.admits()
            && let Some(printed) = self.recovery.printed.take()
        {
            self.service_print(printed);
        }
        self.sign_out_keep();
        self.signing_keep();
        if self.status.is_some() || self.directory.writing_copy() || self.download_print.is_some() {
            return;
        }
        self.client_link();
    }

    fn client_link(&mut self) {
        let link = self.root.client().link().state;
        let reading = self.root.change_read_pending();
        if self.waiting == Waiting::Condition && self.call.is_none() {
            if reading && self.until.is_none() {
                self.until = Some(self.env.now.saturating_add(limits::DEADLINE));
            } else if !reading && link == jig_client::Link::Live {
                self.until = None;
            }
        }
        if link != self.link {
            if self.waiting == Waiting::Condition && self.call.is_none() && link == jig_client::Link::Live && !reading {
                self.until = None;
            } else if self.link == jig_client::Link::Live && self.until.is_none() {
                self.until = Some(self.env.now.saturating_add(limits::DEADLINE));
            }
            self.link = link;
        }
        match link {
            jig_client::Link::SignedOut
                if (self.class == Class::SignOut && (self.bound.is_none() || self.box_signing_out.is_some()))
                    || self.signing.as_ref().is_some_and(|s| s.credential == Credential::New) => {}
            jig_client::Link::SignedOut => {
                self.fail(if self.bound.is_some() { crate::box_session::SIGNED_OUT.as_bytes() } else { b"signed out" });
            }
            jig_client::Link::OutOfDate => self.fail(b"client is out of date"),
            jig_client::Link::Starting | jig_client::Link::Live | jig_client::Link::Offline => {}
        }
    }
    fn carry(&mut self) {
        while let Some(request) = self.gathered.pop() {
            if let Some(transport) = &mut self.transport {
                transport.down(self.env.now, request);
            } else if let Some(shell) = self.signing.as_mut().and_then(|s| s.shell.as_mut()) {
                if self.class == Class::Act {
                    self.recovery.down(shell, request);
                } else {
                    shell.down(request);
                }
            }
        }
    }
    fn waiting_for_ways(&mut self, until: Time, line: Box<[u8]>) {
        // The root ends this wait at `until`; an act after it gets its usual allowance.
        self.until = Some(until.saturating_add(limits::DEADLINE));
        self.output.push(true, line);
    }
    fn root_requests(&mut self) {
        while let Some(request) = self.requests.pop() {
            match request {
                root::Request::Client { request } => {
                    if let Some(signing) = &mut self.signing
                        && let jig_client::Request::Exchange {
                            exchange,
                            message: jig_client::Message::SignInLink(_) | jig_client::Message::SignInService,
                            ..
                        } = &request
                    {
                        signing.exchange = Some(*exchange);
                    }
                    if let jig_client::Request::AskedLink(answer) = request {
                        self.link_answer(answer);
                        continue;
                    }
                    if let jig_client::Request::ServiceCredential { party, credential } = request {
                        if self.call.is_none()
                            && let Some(service) = &mut self.service_file
                        {
                            service.credentials.insert(party, credential);
                        }
                        continue;
                    }
                    self.gathered.push(request);
                }
                root::Request::Unlinked { .. } => {
                    unreachable!(
                        "a linked root asks no unlinked request (jig's client/domain/client/vocabulary.md, 1.4)"
                    )
                }
                root::Request::Ready => self.ready(),
                root::Request::Record { number, record } => {
                    self.recording = Some(number);
                    self.directory.write_record(&record);
                }
                root::Request::Printed { printed, .. } => {
                    if self.way.is_some() {
                        self.way_charter_words(printed);
                        continue;
                    }
                    if self.class == Class::Act {
                        self.file_end = Some(printed.file.clone());
                        self.recovery.printed = Some(printed);
                        continue;
                    }
                    if self.class == Class::SignIn
                        && let Some(signing) = &mut self.signing
                        && printed.status == 0
                    {
                        signing.printed = Some(printed.stdout);
                        continue;
                    }
                    self.print(printed);
                }
                root::Request::WaitingForWays { until, line } => self.waiting_for_ways(until, line),
                root::Request::Kept { line } => self.output.push(true, line),
                root::Request::Progress { line } => {
                    // The first-repository act has answered and now owns a bounded
                    // watch. Keep its allowance while the engine link is live.
                    self.act = Act::None;
                    self.waiting = Waiting::Condition;
                    if self.root.client().link().state == jig_client::Link::Live {
                        self.until = None;
                    }
                    self.output.push(false, line);
                }
                root::Request::Fact { .. } => {}
            }
        }
    }
    fn ready(&mut self) {
        self.recovery.ready = true;
        if self.class == Class::Act {
            return;
        }
        if self.class == Class::Link {
            if self.call.take().is_some() {
                self.until = Some(self.env.now.saturating_add(limits::DEADLINE));
                self.root_event(jig_client::Event::AskLink);
            }
            return;
        }
        if self.class == Class::SignOut {
            self.call = None;
            if self.bound.is_some() {
                self.box_signing_out = Some(());
            } else {
                self.signing.as_mut().expect("sign-out shell").credential = Credential::New;
            }
            self.root_event(jig_client::Event::SignOut);
            return;
        }
        if self.way.is_some() {
            self.way_ready();
            return;
        }
        if let Some(Parsed::Call { call, json }) = self.call.take() {
            self.until = (self.class == Class::Read).then(|| self.env.now.saturating_add(limits::DEADLINE));
            root::step(
                &mut self.root,
                &self.root_env,
                root::Event::Call { number: 1, call, json, value: self.value.take() },
                &mut self.requests,
            );
        }
    }
    fn recovery_start(&mut self) {
        if self.class != Class::Act || !self.directory.ready() || self.recovery.loaded {
            return;
        }
        if self.signing.is_none() {
            let engine = self.directory.engine.expect("loaded engine");
            self.signing = if let Some(bound) = &self.bound {
                match Signing::for_box(engine, bound.directory(), self.startup, self.connections, self.env.limits) {
                    Ok(signing) => Some(signing),
                    Err(why) => {
                        self.fail(why.as_bytes());
                        return;
                    }
                }
            } else {
                Some(Signing::held(
                    engine,
                    self.directory.parent(),
                    self.directory.leaf(),
                    self.startup,
                    &mut self.submit,
                    self.connections,
                    self.env.limits,
                ))
            };
            self.until = Some(self.env.now.saturating_add(limits::DEADLINE));
            return;
        }
        let signing = self.signing.as_mut().expect("act shell");
        let Some(shell) = &mut signing.shell else {
            self.fail(b"DIRECTORY's store cannot be read");
            return;
        };
        if let Some((token, records)) = shell.loaded() {
            let token = if self.bound.is_some() { self.directory.token.take() } else { token };
            let Some(token) = token else {
                self.fail(b"DIRECTORY is not signed in");
                return;
            };
            self.recovery.loaded = true;
            self.root.kept_json(matches!(self.call, Some(Parsed::Call { json: true, .. })));
            let mut kept = skein_lib::List::with_capacity(u32::try_from(records.len()).expect("bounded store"));
            for record in records {
                kept.push(record).expect("loaded record room");
            }
            self.root_event(jig_client::Event::Start { kept });
            self.root_event(jig_client::Event::SignIn { with: jig_client::With::Held(token) });
        } else if self.recovery.unreadable(signing.opening, shell, self.env.now) {
            self.fail(b"DIRECTORY's store cannot be read");
        }
    }
    fn link_progress(&mut self, now: Time, wall: Wall) {
        // The call's deadline names its wait before a simultaneous transport
        // timeout can turn a sent-once act into a lost answer (client/ctl/results.md, 3).
        let deadline = self.status.is_none() && self.class == Class::Act && self.until.is_some_and(|at| now >= at);
        if !deadline && let Some(shell) = self.signing.as_mut().and_then(|s| s.shell.as_mut()) {
            shell.iterate(now, wall);
            while self.submit.room() > 0 {
                let Some(submit) = shell.submissions().pop() else { break };
                if matches!(submit.kind, Op::Connect { .. } | Op::Send { .. }) {
                    self.recovery.sending += 1;
                }
                self.submit.push(submit);
            }
        }
        self.client_progress();
        if self.status.is_some() && self.signing.as_ref().is_some_and(Signing::is_empty) {
            self.directory.close();
        }
        let refused = self.heard.is_none()
            && (self.connection_refused.is_some() || self.transport.as_ref().is_some_and(Memory::refused));
        if self.status.is_none() && (refused || self.until.is_some_and(|at| now >= at)) {
            let address = std::str::from_utf8(self.directory.address.as_deref().expect("loaded address"))
                .expect("numeric address");
            if refused {
                self.fail(format!("nothing listens at {address}; is temper running?").as_bytes());
                return;
            }
            if let Some(line) = self.link_deadline() {
                self.fail(line);
                return;
            }
            if self.signing.as_ref().is_some_and(|signing| signing.last == Some(jig_client::NotSignedIn::Busy)) {
                self.fail(b"temper is busy; this link stays usable until it expires");
                return;
            }
            if self.signing.as_ref().is_some_and(|signing| signing.last == Some(jig_client::NotSignedIn::NotReady)) {
                self.fail(b"temper is not ready: it is starting, or its core is not answering, and temper serve's log says why; this link stays usable until it expires");
                return;
            }
            if let Some(full) = self.root.client().link().streams_full {
                self.fail(format!("the engine's {} streams are all in use, by waits and open clients; end one, or wait and call again", full.size).as_bytes());
                return;
            }
            if self.root.client().link().watches_full {
                self.fail(
                    b"all the engine's watches are in use, by open pages and waits; close one, or wait and call again",
                );
                return;
            }
            let line = if matches!(self.class, Class::SignIn | Class::SignOut) {
                format!("the engine at {address} did not answer within 30 s")
            } else {
                let connected = self.connected.is_some() || self.transport.as_ref().is_some_and(Memory::connected);
                let playground_read = self.root.playground_read_pending();
                let waited = waited::waited(
                    self.root.client().link().state,
                    connected,
                    self.heard.is_some(),
                    self.class == Class::Act && self.waiting == Waiting::Answer && !playground_read,
                    self.root.last_retry(),
                );
                let act = if playground_read {
                    Act::None
                } else {
                    match self.act {
                        Act::Kept { .. } if self.recovery.saving() => Act::NotSent,
                        Act::None | Act::NotSent | Act::Kept { .. } | Act::Once { .. } => self.act,
                    }
                };
                waited::line(address, waited, act)
            };
            self.fail(line.as_bytes());
        }
    }
    fn events(&mut self, now: Time) {
        while let Some(event) = self.told.pop() {
            let owner = match &event {
                io::Event::Connecting { owner, .. }
                | io::Event::Connected { owner }
                | io::Event::Stream { owner, .. }
                | io::Event::Closed { owner }
                | io::Event::Failed { owner, .. } => Some(*owner),
                io::Event::Output { .. }
                | io::Event::Listening { .. }
                | io::Event::Accepted { .. }
                | io::Event::Spawned { .. }
                | io::Event::Exited { .. }
                | io::Event::ChildUsage { .. }
                | io::Event::Usage { .. }
                | io::Event::Resized
                | io::Event::Window { .. }
                | io::Event::Shutdown { .. } => None,
            };
            if owner.is_some_and(|owner| self.transport.as_ref().is_some_and(|memory| memory.owns(owner))) {
                self.transport.as_mut().expect("memory socket").event(now, event);
                continue;
            }
            match event {
                io::Event::Shutdown { signal, .. } => self.finish(
                    match signal {
                        ServiceSignal::Interrupt => limits::INTERRUPTED,
                        ServiceSignal::Terminate | ServiceSignal::Hangup => limits::TERMINATED,
                    },
                    true,
                ),
                io::Event::Stream { owner, up } => {
                    if Some(owner) == self.stdin {
                        if self.input.is_some() {
                            self.input_event(up);
                        } else if matches!(up, Up::End) {
                            self.stdin_ended = Some(());
                        }
                        continue;
                    }
                    if !self.closed
                        && let Some(request) = self.output.event(owner, &up)
                    {
                        self.request(request);
                    }
                }
                io::Event::Closed { .. } | io::Event::Resized => {}
                io::Event::Failed { .. } => self.fail(b"output failed"),
                io::Event::Output { .. }
                | io::Event::Listening { .. }
                | io::Event::Accepted { .. }
                | io::Event::Connecting { .. }
                | io::Event::Connected { .. }
                | io::Event::Spawned { .. }
                | io::Event::Exited { .. }
                | io::Event::ChildUsage { .. }
                | io::Event::Usage { .. }
                | io::Event::Window { .. } => panic!("host owns only pipes and signals"),
            }
        }
    }
    fn admit_and_prepare(&mut self, now: Time, wall: Wall) {
        // As with Shutdown, apply the cut after reaping and before progressing the call.
        match self.cut.take() {
            Some(Cut::Terminated) => self.finish(limits::TERMINATED, true),
            // The guard reports the reason after settlement. Keep any warning
            // about an unanswered act from the normal call teardown.
            Some(Cut::PublicationChanged) => self.finish(1, false),
            None => {}
        }
        self.events(now);
        self.prepare_progress();
        self.box_progress(now, wall);
    }
    fn complete(&mut self, mut complete: Complete) {
        if box_call::is_probe(&complete) {
            self.box_complete(complete);
            return;
        }
        if complete.op.raw() & (TAG | FILES) == 0 {
            // The native shell owns the act and sign-in sockets (client/ctl/results.md, 3).
            if matches!(complete.kind, Op::Connect { .. }) && complete.result.is_ok() {
                self.connected = Some(());
            }
            if matches!(complete.kind, Op::Connect { .. }) && complete.result == Err(io::kernel::Error::Refused) {
                self.connection_refused = Some(());
            }
            if matches!(complete.kind, Op::Connect { .. } | Op::Send { .. }) {
                self.recovery.sending -= 1;
            }
            self.signing.as_mut().expect("native completion").complete(complete);
            return;
        }
        let tag = if complete.op.raw() & FILES != 0 { FILES } else { TAG };
        complete.op = Token::new(complete.op.raw() & !tag);
        if let Op::Cancel { target } = &mut complete.kind {
            *target = Token::new(target.raw() & !tag);
        }
        if tag == FILES {
            self.directory.complete(complete);
        } else {
            io::up(&mut self.io, &self.env, complete, &mut self.told, &mut self.raw);
        }
    }
    fn publish(queue: &mut Queue<Submit>, tag: u64, out: &mut Queue<Submit>) {
        while out.room() > 0 {
            let Some(mut submit) = queue.pop() else {
                break;
            };
            assert!(submit.op.raw() & (TAG | FILES) == 0, "host token namespace");
            submit.op = Token::new(submit.op.raw() | tag);
            if let Op::Cancel { target } = &mut submit.kind {
                *target = Token::new(target.raw() | tag);
            }
            out.push(submit);
        }
    }
}
impl Host for OneShot {
    fn iterate(&mut self, now: Time, wall: Wall) {
        self.env.now = now;
        self.env.wall = wall;
        self.root_env.now = now;
        self.root_env.wall = wall;
        while self.io.is_ready() && self.raw.room() >= io::MAX_OUT_RESUME.submissions {
            io::resume(&mut self.io, &self.env, &mut self.told, &mut self.raw);
        }
        while !self.io.is_ready() && self.raw.room() >= io::MAX_OUT_UP.submissions {
            let Some(complete) = self.complete.pop() else {
                break;
            };
            self.complete(complete);
        }
        while self.io.is_due(now) && self.raw.room() >= io::MAX_OUT_FIRE.submissions {
            io::fire(&mut self.io, &self.env, &mut self.told, &mut self.raw);
        }
        self.admit_and_prepare(now, wall);
        if !self.preparing || self.status.is_some() {
            self.directory.progress(now);
        }
        if let Some(written) = self.directory.copy_written.take() {
            if self.way.is_some() {
                self.way_written(written);
            } else {
                self.print(written.printed());
            }
        }
        if let Some(result) = self.directory.recorded.take() {
            if let Some(line) = self.download_print.take() {
                if self.status.is_none() {
                    result.expect("only a successful download reports recorded");
                    self.output.push(false, line);
                    self.finish(0, false);
                }
            } else if self.link_file.is_some() {
                if self.status.is_none() {
                    self.link_recorded(result);
                }
            } else if self.service_file.is_some() {
                if self.status.is_none() {
                    self.service_recorded(&result);
                }
            } else {
                let number = self.recording.take().expect("record acknowledgment");
                if self.status.is_none() {
                    self.root.recorded(&self.root_env, number, result, &mut self.requests);
                }
            }
        }
        if let Some(why) = self.directory.not_removed.take()
            && !self.exporting
        {
            let mut line = b"temper ctl: ".to_vec();
            line.extend_from_slice(self.move_file.as_deref().expect("import file"));
            line.extend_from_slice(b" not removed: ");
            line.extend_from_slice(&why);
            line.extend_from_slice(b"; its record is spent\n");
            self.output.push(true, line.into_boxed_slice());
            self.status = Some(1);
        }
        if let Some(error) = self.directory.error.take() {
            if let Some(Parsed::Call { call, json }) = self.call.take() {
                if arguments::key_file(&call).is_some() {
                    self.key_file_fail(&call, &error);
                } else {
                    self.fail(&error);
                }
                self.call = Some(Parsed::Call { call, json });
            } else {
                self.fail(&error);
            }
        }
        if !self.preparing || self.status.is_some() {
            self.link_progress(now, wall);
        }
        if let Some(transport) = &mut self.transport {
            transport.progress(now);
        }
        while self.io.takes() && self.raw.room() >= io::MAX_OUT_DOWN.submissions {
            let Some(request) = self.transport.as_mut().and_then(Memory::request) else { break };
            self.request(request);
        }
        self.box_release_directory();
        for request in self.output.requests() {
            self.request(request);
        }
        if self.status.is_some() && self.output.drained() && self.directory.is_empty() && !self.closed {
            for request in self.output.close(false) {
                self.request(request);
            }
            self.closed = true;
        }
        Self::publish(&mut self.raw, TAG, &mut self.submit);
        Self::publish(&mut self.directory.submissions, FILES, &mut self.submit);
        self.io.reclaim();
    }
    fn completions(&mut self) -> &mut Queue<Complete> {
        &mut self.complete
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        &mut self.submit
    }
    fn work_pending(&self, now: Time) -> bool {
        self.cut.is_some()
            || !self.complete.is_empty()
            || !self.raw.is_empty()
            || !self.submit.is_empty()
            || self.io.is_ready()
            || self.io.is_due(now)
            || self.preparation_pending(now)
            || self.box_work_pending(now)
            || (!self.preparing || self.status.is_some()) && self.directory.pending(now)
            || self.transport.as_ref().is_some_and(|memory| memory.pending(now))
            || self.signing.as_ref().and_then(|s| s.shell.as_ref()).is_some_and(|s| s.work_pending(now))
            || self.status.is_none()
                && (!self.requests.is_empty()
                    || self.signing.as_ref().and_then(|s| s.retry).is_some_and(|at| now >= at)
                    || self.link_file.as_ref().and_then(|s| s.retry).is_some_and(|at| now >= at)
                    || self.until.is_some_and(|at| now >= at)
                    || root::next_deadline(&self.root).is_some_and(|at| now >= at))
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        [
            self.io.next_deadline(),
            self.directory.deadline(),
            self.box_mechanism_deadline(),
            self.transport.as_ref().and_then(Memory::next_deadline),
            self.signing.as_ref().and_then(|s| s.shell.as_ref()).and_then(Shell::next_deadline),
        ]
        .into_iter()
        .flatten()
        .min()
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        [
            self.directory.retry(),
            self.box_policy_deadline(),
            self.until,
            self.signing.as_ref().and_then(|s| s.retry),
            self.link_file.as_ref().and_then(|s| s.retry),
            self.status.is_none().then(|| root::next_deadline(&self.root)).flatten(),
        ]
        .into_iter()
        .flatten()
        .min()
    }
    fn is_empty(&self) -> bool {
        self.status.is_some()
            && self.closed
            && self.io.is_empty()
            && self.directory.is_empty()
            && self.bound.as_ref().is_none_or(|bound| bound.probe().is_none())
            && self.transport.as_ref().is_none_or(Memory::is_empty)
            && self.signing.as_ref().is_none_or(Signing::is_empty)
            && self.complete.is_empty()
            && self.raw.is_empty()
            && self.submit.is_empty()
            && self.told.is_empty()
    }
    fn exit(&self) -> Option<Exit> {
        self.is_empty().then(|| Exit::Code(self.status.expect("terminal status")))
    }
    fn operations(&self) -> u32 {
        operations(&self.env.limits)
    }
}

fn streams(io: &mut io::Io, startup: Option<Startup>, room: u32) -> (Output, Option<Token>, Option<Token>) {
    match startup {
        Some(process) => (
            Output::pipes(io, process.stdout, process.stderr, room),
            Some(io.adopt_read_pipe(process.stdin).expect("stdin slot")),
            Some(io.adopt_signals(process.signals).expect("signal slot")),
        ),
        None => (Output::bytes(), None, None),
    }
}

pub(crate) fn operations(limits: &io::Limits) -> u32 {
    io::operations(limits).expect("io operations") * 2 + 5
}
