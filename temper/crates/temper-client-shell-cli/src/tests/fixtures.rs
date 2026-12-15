use crate::{
    arguments,
    host::{Invocation, OneShot, Startup},
};
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use skein_io::kernel::{Complete, Done, Error, Exit, Fd, Kind, Op, OpenHow, ServiceSignal, Signalled, Stat, Submit};
use skein_lib::{Duration, Queue, Time, Wall};
use skein_shell::Host;
use std::collections::{BTreeMap, VecDeque};
macro_rules! encode {
    ($value:expr) => {{
        let value = &$value;
        let mut writer = skein_lib::Writer::new(
            usize::try_from(value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
                .expect("record size"),
        );
        value.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("record fits");
        writer.finish()
    }};
}
pub mod activity;
mod batch;
pub mod box_call;
pub mod box_session;
pub mod changes;
pub mod charter;
pub mod chat;
pub mod chat_files;
pub mod local;
pub mod mcp;
pub mod moves;
pub mod playground;
pub mod recovery;
pub mod service;
pub mod setup;
pub mod skill;
pub mod values;
pub mod waits;
pub use recovery::{dropped, kept_chat, other_party, small_store};
pub const LINK: &[u8] = b"http://127.0.0.1:4000/jig/v1/sign-in/link?secret=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
const LINK_FILE: Fd = Fd::new(23);
pub const FILE_PARENT: Fd = Fd::new(6);
pub const CHAT: &[&[u8]] =
    &[b"chat", b"start", b"--template", b"ask-temper", b"hello", b"--project", b"shop", b"--key", b"start-chat"];
const DIRECTORY: i32 = 20;
const ADDRESS: i32 = 21;
const TOKEN: i32 = 22;
const STORE: i32 = 24;
const PARTY: i32 = 25;
const CALL_PARENT: i32 = 18;
const NATIVE_ROOT: i32 = 19;
const PRIVATE_PARENT: i32 = 26;
const NATIVE_PARENT: i32 = 27;
const NATIVE_DIRECTORY: i32 = 28;
const STDERR: Fd = Fd::new(3);
const USER: u32 = 7;
pub const TOKEN_BYTES: &[u8] = b"0123456789012345678901234567890123456789";
pub const PARTIAL: usize = 3; // More than one short write is needed for every host diagnostic.
pub const FULL_STREAMS: u32 = 2; // A small engine bound shared by the full-stream stories.

fn startup(parent: Option<Fd>, file_parent: Option<Fd>) -> Startup {
    Startup {
        parent,
        file_parent,
        stdin: Fd::new(2),
        stdout: Fd::new(4),
        stderr: STDERR,
        signals: Fd::new(5),
        user: USER,
        seed: 1,
    }
}
#[expect(clippy::struct_excessive_bools, reason = "independent scripted file and network facts")]
pub struct Frame {
    pub charter: Option<charter::Case>,
    pub asked_answers: VecDeque<w::LinkAskAnswer>,
    pub asked_attempts: Vec<Time>,
    pub asked_bearers: Vec<Box<[u8]>>,
    pub service_mode: bool,
    pub service_credential: &'static [u8],
    pub hold_service_erase: bool,
    pub made_services: u32,
    pub move_answers: VecDeque<moves::Answer>,
    pub move_requests: Vec<(w::AskAccountHolder, w::AccountChange)>,
    pub file_steps: Vec<&'static str>,
    pub record_exists: bool,
    pub record_existing_kind: Option<Kind>,
    pub hold_record_create: bool,
    pub race_record_create: bool,
    pub store_history: Vec<Vec<u8>>,
    pub record_error: Option<Error>,
    pub record_fault: Option<&'static str>,
    pub record_removed: bool,
    pub record_data: Vec<u8>,
    pub record_how: Option<OpenHow>,
    pub record_root: Option<Fd>,
    move_mode: bool,
    record_fd: Option<Fd>,
    pub host: OneShot,
    pub link: &'static [u8],
    pub input: &'static [u8],
    pub call_input: VecDeque<u8>,
    pub link_root: Option<Fd>,
    pub link_leaf: Option<Box<[u8]>>,
    pub input_stat: Option<Stat>,
    pub input_reads: u32,
    pub linked_leaf: Option<Error>,
    pub carried_keys: Vec<skein_lib::Secret>,
    pub refuse_link: Option<()>,
    pub link_refusal: Option<w::SignInAnswer>,
    pub party: Option<&'static [u8]>,
    pub party_error: Option<Error>,
    pub party_reads: u32,
    pub fail_party: bool,
    pub stored_modes: BTreeMap<Box<[u8]>, u32>,
    file_modes: BTreeMap<Fd, u32>,
    pub refuse_token: bool,
    pub sign_out_answer: w::SignOutAnswer,
    pub keep_link: Option<()>,
    pub link_bearers: Vec<Option<Box<[u8]>>>,
    pub first_connect: Option<std::net::SocketAddr>,
    pub again_links: u32,
    pub busy_links: u32,
    pub full_link: Option<(u32, Wall, Wall)>,
    pub streams_full: Option<(w::StreamBound, u32)>,
    pub busy_watches: bool,
    pub link_posts: Vec<Box<[u8]>>,
    pub hold_stores: Option<()>,
    hold_store_after: Option<u32>,
    pub hold_connect: bool,
    pub quiet: Vec<&'static [u8]>,
    pub heartbeat: Duration,
    pub me_retention: Option<Duration>,
    pub me_party: Option<u64>,
    box_me: Option<w::Me>,
    box_opening: box_session::Opening,
    box_exchange_party: Option<u64>,
    store: Option<Box<[u8]>>,
    box_store_root: Option<Fd>,
    offers: Option<recovery::Offers>,
    answer_kept: Option<()>,
    answer_new: Option<()>,
    acts: Vec<[u8; 16]>,
    fail_store: Option<()>,
    store_writes: u32,
    files: BTreeMap<Fd, Vec<u8>>,
    names: BTreeMap<Box<[u8]>, Fd>,
    stored: BTreeMap<Box<[u8]>, Vec<u8>>,
    sockets: BTreeMap<Fd, Socket>,
    held: Vec<Submit>,
    ready: Queue<Complete>,
    descriptor_base: i32,
    opened: Vec<Box<[u8]>>,
    requests: Vec<Box<[u8]>>,
    pub first_request_locked: Option<bool>,
    pub refuse_reads: bool,
    pub file_mutations: u32,
    deliver: Option<()>,
    watch: Option<u64>,
    wait_task: Option<u64>,
    stopping: Option<()>,
    change: bool,
    pub task_changed: bool,
    pub task_offer: Option<w::ActKind>,
    pub finding: Option<temper_client_protocol_wire::v1::FindingDetail>,
    playground: Option<playground::Restart>,
    activity: Option<activity::Read>,
    chat: Option<chat::Read>,
    pub download: Option<chat_files::Download>,
    read_unreachable: bool,
    stream: Option<Fd>,
    opening: Option<w::Hello>,
    stdout: Vec<u8>,
    next_socket: i32,
    now: Time,
    start: Time,
    signal: Option<Submit>,
    pub act_retry: Option<w::KeyedAnswer>,
    replay: Option<mcp::Replay>,
    pub complete_acts: bool,
    pub me_busy: bool,
    pub act_attempts: Vec<Time>,
    pub me_attempts: Vec<Time>,
    pub busy: bool,
    pub absent: bool,
    pub refused: bool,
    pub refuse_connections: bool,
    pub refused_connections: u32,
    pub address: &'static [u8],
    pub token: &'static [u8],
    pub address_error: Option<Error>,
    pub token_error: Option<Error>,
    pub locks: u32,
    locked: Option<Fd>,
    pub released_after: Option<u32>,
    pub token_reads: u32,
    pub private_opens: u32,
    stderr: Vec<u8>,
    pub write_size: usize,
    pub writes: u32,
    probe: Option<skein_lib::Token>,
    probe_replies: Vec<(u64, Time, Box<[u8]>)>,
}
impl Frame {
    pub fn act(words: &[&[u8]]) -> Self {
        let parsed = arguments::parse(words).expect("fixture call");
        let move_mode = matches!(&parsed, temper_client_tools::jig::call::Parsed::Call { call, .. } if call.tool == temper_client_tools::jig::rows::EXPORT_AT || call.tool == temper_client_tools::jig::rows::IMPORT_AT);
        let service_mode = matches!(&parsed, temper_client_tools::jig::call::Parsed::Call { call, .. } if matches!(call.tool, temper_client_tools::jig::rows::PARTY_MAKE_AT | temper_client_tools::jig::rows::PARTY_REISSUE_AT) || arguments::class(call) == crate::arguments::Class::Link);
        let offline = matches!(&parsed, temper_client_tools::jig::call::Parsed::Call { call, .. } if arguments::class(call) == arguments::Class::SettingsUpgrade);
        let file_parent = arguments::file_root(&parsed).map(|_| FILE_PARENT);
        let files = arguments::text_files(&parsed)
            .into_iter()
            .map(|(index, _)| (index, Fd::new(30 + i32::from(index))))
            .collect();
        let directory = service::GIVEN_DIRECTORY.rsplit(|&byte| byte == b'/').next().expect("directory leaf");
        let host = OneShot::with_text_files(
            Invocation { directory: Some(directory.into()), parsed },
            startup((!offline).then_some(Fd::new(1)), file_parent),
            files,
        )
        .expect("native limits");
        Self::with_host(host, move_mode, service_mode)
    }
    #[expect(clippy::too_many_lines, reason = "initializes the scripted file and network facts together")]
    pub(crate) fn with_host(host: OneShot, move_mode: bool, service_mode: bool) -> Self {
        Self {
            charter: None,
            asked_answers: VecDeque::new(),
            asked_attempts: Vec::new(),
            asked_bearers: Vec::new(),
            service_mode,
            service_credential: &service::CREDENTIAL,
            hold_service_erase: false,
            made_services: 0,
            move_answers: VecDeque::new(),
            move_requests: Vec::new(),
            file_steps: Vec::new(),
            record_exists: false,
            record_existing_kind: None,
            hold_record_create: false,
            race_record_create: false,
            store_history: Vec::new(),
            record_error: None,
            record_fault: None,
            record_removed: false,
            record_data: Vec::new(),
            record_how: None,
            record_root: None,
            move_mode,
            record_fd: None,
            host,
            link: LINK,
            input: b"",
            call_input: VecDeque::new(),
            link_root: None,
            link_leaf: None,
            input_stat: None,
            input_reads: 0,
            linked_leaf: None,
            carried_keys: Vec::new(),
            refuse_link: None,
            link_refusal: None,
            party: None,
            party_error: None,
            party_reads: 0,
            fail_party: false,
            stored_modes: BTreeMap::new(),
            file_modes: BTreeMap::new(),
            refuse_token: false,
            sign_out_answer: w::SignOutAnswer::SignedOut,
            keep_link: None,
            link_bearers: Vec::new(),
            first_connect: None,
            again_links: 0,
            busy_links: 0,
            full_link: None,
            streams_full: None,
            busy_watches: false,
            link_posts: Vec::new(),
            hold_stores: None,
            hold_store_after: None,
            hold_connect: false,
            quiet: Vec::new(),
            heartbeat: Duration::from_secs(60),
            me_retention: None,
            me_party: None,
            box_me: None,
            box_opening: box_session::Opening::Live,
            box_exchange_party: None,
            store: None,
            box_store_root: None,
            offers: None,
            answer_kept: None,
            answer_new: None,
            acts: Vec::new(),
            fail_store: None,
            store_writes: 0,
            files: BTreeMap::new(),
            names: BTreeMap::new(),
            stored: BTreeMap::new(),
            sockets: BTreeMap::new(),
            held: Vec::new(),
            ready: Queue::uncapped(),
            descriptor_base: 0,
            opened: Vec::new(),
            requests: Vec::new(),
            first_request_locked: None,
            refuse_reads: false,
            file_mutations: 0,
            deliver: None,
            watch: None,
            wait_task: None,
            stopping: None,
            change: false,
            task_changed: false,
            task_offer: None,
            finding: None,
            playground: None,
            activity: None,
            chat: None,
            download: None,
            read_unreachable: false,
            stream: None,
            opening: None,
            stdout: Vec::new(),
            next_socket: 100,
            now: Time::ZERO,
            start: Time::ZERO,
            signal: None,
            act_retry: None,
            replay: None,
            complete_acts: false,
            me_busy: false,
            act_attempts: Vec::new(),
            me_attempts: Vec::new(),
            busy: false,
            absent: false,
            refused: false,
            refuse_connections: false,
            refused_connections: 0,
            address: b"http://127.0.0.1:4000\n",
            token: TOKEN_BYTES,
            address_error: None,
            token_error: None,
            locks: 0,
            locked: None,
            released_after: None,
            token_reads: 0,
            private_opens: 0,
            stderr: Vec::new(),
            write_size: usize::MAX,
            writes: 0,
            probe: None,
            probe_replies: Vec::new(),
        }
    }
    pub fn sign_in(link: &'static [u8]) -> Self {
        let mut frame = Self::act(&[b"sign-in", b"link-file"]);
        frame.link = link;
        frame.token = b"";
        frame.hold_stores = Some(());
        frame
    }
    pub fn answer_sign_in_then_me(&mut self) {
        self.sign_in_then_deliver_me();
    }
    pub fn store_token_with_address(&mut self) {
        self.hold_stores = None;
        self.run();
    }
    pub fn stored(&self, name: &[u8]) -> Option<&[u8]> {
        self.stored.get(name).map(Vec::as_slice)
    }
    pub fn requests(&self) -> usize {
        self.requests.len()
    }
    pub fn routes(&self) -> &[Box<[u8]>] {
        &self.requests
    }
    pub fn read_requests(&self) -> usize {
        self.requests.iter().filter(|path| path.as_ref() == b"/jig/v1/read").count()
    }
    pub fn read(words: &[&str]) -> Self {
        Self::act(&words.iter().map(|word| word.as_bytes()).collect::<Vec<_>>())
    }
    pub fn full_streams(words: &[&str], bound: w::StreamBound, size: u32) -> Self {
        let mut frame = Self::read(words);
        frame.streams_full = Some((bound, size));
        frame.drain();
        frame
    }
    pub fn busy_watches(words: &[&str]) -> Self {
        let mut frame = Self::read(words);
        frame.busy_watches = true;
        frame.sign_in_then_deliver_me();
        frame
    }
    pub fn sign_in_then_deliver_me(&mut self) {
        self.deliver = Some(());
        if self.watch.is_some() {
            self.deliver_me();
        }
        self.run();
    }
    pub fn drain(&mut self) {
        self.run();
    }
    pub fn opened(&self, path: &[u8]) -> bool {
        self.opened.iter().any(|name| name.as_ref() == path)
    }
    pub fn stdout(&self) -> &[u8] {
        &self.stdout
    }
    pub fn sent_stream_gone(&self) -> bool {
        self.requests.iter().any(|path| path.as_ref() == b"/jig/v1/stream-gone")
    }
    pub fn started(&self) -> Time {
        self.start
    }
    pub fn next_deadline(&self) -> Option<Time> {
        self.host.next_policy_deadline()
    }
    pub fn lock_busy(&mut self) {
        self.busy = true;
        self.run();
    }
    pub fn advance_past(&mut self, duration: Duration) {
        self.now = self.now.saturating_add(duration);
        self.run();
    }
    pub fn stderr(&self) -> &[u8] {
        &self.stderr
    }
    pub fn exit(&self) -> Option<Exit> {
        self.host.exit()
    }
    pub fn signal(&mut self, signal: ServiceSignal) {
        self.run();
        let Submit { op, kind } = self.signal.take().expect("armed signal read");
        self.host.completions().push(Complete {
            op,
            kind,
            result: Ok(Done::Signalled(Signalled::Termination { signal, sender: None })),
        });
        self.run();
    }
    pub fn run(&mut self) {
        for _ in 0..2000 {
            self.reap_held();
            while let Some(complete) = self.ready.pop() {
                self.host.completions().push(complete);
            }
            self.host.iterate(self.now, Wall::EPOCH);
            self.probe_reply();
            while let Some(submit) = self.host.submissions().pop() {
                self.submit(submit);
            }
            if self.ready.is_empty() && !self.host.work_pending(self.now) {
                return;
            }
        }
        panic!("host did not settle");
    }
    fn reap_held(&mut self) {
        for mut submit in std::mem::take(&mut self.held) {
            if matches!(submit.kind, Op::Sync { .. }) && self.hold_stores.is_none()
                || matches!(&submit.kind, Op::Recv { fd, .. } if self.sockets.get(fd).is_some_and(|s| !s.reply.is_empty() || s.eof.is_some()))
            {
                let result = self.answer(&mut submit.kind);
                self.ready.push(Complete { op: submit.op, kind: submit.kind, result });
            } else {
                self.held.push(submit);
            }
        }
    }
    fn submit(&mut self, mut submit: Submit) {
        if self.hold_store_after == Some(self.store_writes)
            && matches!(submit.kind, Op::Sync { fd } if self.files.contains_key(&fd))
        {
            self.hold_store_after = None;
            self.hold_stores = Some(());
        }
        if matches!(submit.kind, Op::ReadSignal { .. }) {
            self.signal = Some(submit);
        } else if self.hold_connect && matches!(submit.kind, Op::Connect { .. })
            || self.hold_record_create
                && matches!(&submit.kind, Op::Open { path, how: OpenHow::CreateNoFollow { .. }, .. } if path.as_ref() == b"record")
            || self.hold_stores.is_some() && matches!(submit.kind, Op::Sync { .. })
            || matches!(&submit.kind, Op::Recv { fd, .. } if self.sockets.get(fd).is_some_and(|s| s.reply.is_empty() && s.eof.is_none()))
        {
            self.held.push(submit);
        } else {
            let result = self.answer(&mut submit.kind);
            self.ready.push(Complete { op: submit.op, kind: submit.kind, result });
        }
    }
    fn fd(&self, local: i32) -> Fd {
        Fd::new(self.descriptor_base + local)
    }
    fn stat(&self, fd: Fd) -> Done {
        if fd == LINK_FILE
            && let Some(stat) = self.input_stat
        {
            return Done::Stat(stat);
        }
        let (kind, size, mode, links) =
            if fd == self.fd(DIRECTORY) || self.descriptor_base != 0 && fd == self.fd(NATIVE_DIRECTORY) {
                (Kind::Directory, 0, if self.refused { 0o777 } else { 0o700 }, 2)
            } else {
                (Kind::File, skein_lib::len_u64(self.contents(fd).len()), 0o600, 1)
            };
        let owner =
            if self.box_store_root.is_some() && fd == self.fd(STORE) { skein_shell::effective_user() } else { USER };
        Done::Stat(Stat { kind, size, mode, owner, links })
    }
    fn party_bytes(&self) -> Option<&[u8]> {
        self.stored(b"party").or(self.party)
    }
    fn contents(&self, fd: Fd) -> &[u8] {
        if fd == self.fd(ADDRESS) {
            self.address
        } else if fd == self.fd(TOKEN) {
            self.token
        } else if fd == self.fd(PARTY) {
            self.party_bytes().expect("party file")
        } else if fd == LINK_FILE {
            self.link
        } else if fd == self.fd(STORE) {
            self.store.as_deref().expect("existing store")
        } else {
            self.files.get(&fd).expect("fixture file")
        }
    }
    fn read_file(&self, fd: Fd, buf: &mut [u8], at: u64) -> Done {
        let bytes = self.contents(fd);
        let start = usize::try_from(at).expect("fixture offset").min(bytes.len());
        let count = buf.len().min(bytes.len() - start);
        buf[..count].copy_from_slice(&bytes[start..start + count]);
        Done::Count(u32::try_from(count).expect("fixture count"))
    }
    fn open_file(&mut self, root: Fd, path: &[u8], how: OpenHow) -> Result<Done, Error> {
        if root == values::PARENT {
            assert_eq!((path, how), (b".".as_slice(), OpenHow::DirectoryNoFollow));
            return Ok(Done::Fd(self.fd(CALL_PARENT)));
        }
        self.opened.push(path.into());
        if let Some(opened) = self.open_charter(root, path, how) {
            return opened;
        }
        if let Some(opened) = self.open_download(path, how) {
            return opened;
        }
        if self.service_mode && path == b"record" && how == OpenHow::ReadNoFollow && !self.record_exists {
            return Err(Error::NotFound);
        }
        if path == b"record" && matches!(how, OpenHow::CreateNoFollow { .. }) {
            self.record_how = Some(how);
            self.record_root = Some(root);
            if self.record_exists || self.record_existing_kind.is_some() {
                return Err(Error::Exists);
            }
            if let Some(error) = self.record_error {
                return Err(error);
            }
            self.file_steps.push("create");
            let fd = Fd::new(self.next_socket);
            self.next_socket += 1;
            self.files.insert(fd, Vec::new());
            self.record_fd = Some(fd);
            self.record_exists = true;
            return Ok(Done::Fd(fd));
        }
        if matches!(how, OpenHow::Create { .. } | OpenHow::CreateNoFollow { .. }) {
            let fd = Fd::new(self.next_socket);
            self.next_socket += 1;
            self.files.insert(fd, Vec::new());
            self.names.insert(path.into(), fd);
            let mode = match how {
                OpenHow::Create { mode } | OpenHow::CreateNoFollow { mode } => mode.expect("private file mode"),
                OpenHow::PathNoFollow
                | OpenHow::PathSiblingFile
                | OpenHow::Read
                | OpenHow::ReadNoFollow
                | OpenHow::Directory
                | OpenHow::DirectoryNoFollow
                | OpenHow::Write
                | OpenHow::WriteNoFollow => unreachable!("create"),
            };
            self.file_modes.insert(fd, mode);
            return Ok(Done::Fd(fd));
        }
        if path == b"call.json" || path == b"link-file" || path == b"link" || path == b"record" {
            assert_eq!(how, OpenHow::ReadNoFollow, "check the file at its name");
            if let Some(error) = self.linked_leaf {
                return Err(error);
            }
            self.link_root = Some(root);
            self.link_leaf = Some(path.into());
            return Ok(Done::Fd(LINK_FILE));
        }
        if path == b"box-store" {
            let _ = self.box_store_root.get_or_insert(root);
        }
        if matches!(path, b"store" | b"box-store") {
            return self.store.as_ref().map_or(Err(Error::NotFound), |_| Ok(Done::Fd(self.fd(STORE))));
        }
        if path == b"directory" {
            if how == OpenHow::ReadNoFollow {
                self.private_opens += 1;
            }
            if self.absent {
                return Err(Error::NotFound);
            }
            let local = if root == self.fd(NATIVE_PARENT) { NATIVE_DIRECTORY } else { DIRECTORY };
            Ok(Done::Fd(self.fd(local)))
        } else if path == b"address" {
            self.address_error.map_or(Ok(Done::Fd(self.fd(ADDRESS))), Err)
        } else if path == b"party" {
            self.party_error
                .map_or_else(|| self.party_bytes().map_or(Err(Error::NotFound), |_| Ok(Done::Fd(self.fd(PARTY)))), Err)
        } else if path == b"token" {
            self.token_reads += 1;
            self.token_error.map_or(Ok(Done::Fd(self.fd(TOKEN))), Err)
        } else {
            assert_eq!(path, b".");
            let local = if self.descriptor_base != 0 && root == self.fd(NATIVE_ROOT) {
                NATIVE_PARENT
            } else if self.descriptor_base != 0 && how == OpenHow::DirectoryNoFollow {
                PRIVATE_PARENT
            } else {
                NATIVE_ROOT
            };
            Ok(Done::Fd(self.fd(local)))
        }
    }
    fn rename_file(&mut self, from: &[u8], to: &[u8]) -> Result<Done, Error> {
        if self.fail_party && to == b"party" {
            return Err(Error::Permission);
        }
        let fd = self.names.remove(from).expect("temporary name");
        self.stored_modes.insert(to.into(), *self.file_modes.get(&fd).expect("created mode"));
        self.stored.insert(to.into(), self.files.get(&fd).expect("temporary contents").clone());
        self.store_history.push(self.files.get(&fd).expect("stored contents").clone());
        if matches!(to, b"store" | b"box-store") {
            self.store_writes += 1;
        }
        Ok(Done::Nothing)
    }
    fn lock_directory(&mut self, fd: Fd) -> Result<Done, Error> {
        if self.charter.as_ref().and_then(|case| case.skill_directory(fd)).is_none() {
            assert_eq!(fd, self.fd(DIRECTORY));
        }
        self.locks += 1;
        if self.busy || self.locked.is_some() {
            Err(Error::Busy)
        } else {
            self.locked = Some(fd);
            Ok(Done::Nothing)
        }
    }
    fn connect(&mut self) -> Result<Done, Error> {
        if self.refuse_connections {
            self.refused_connections += 1;
            Err(Error::Refused)
        } else {
            Ok(Done::Nothing)
        }
    }
    fn sync_file(&mut self, fd: Fd) -> Result<Done, Error> {
        if Some(fd) == self.record_fd || fd == FILE_PARENT {
            return self.record_sync(fd);
        }
        if let Some(case) = &self.charter
            && let Some(path) = case.skill_directory(fd)
        {
            assert_eq!(self.locked.and_then(|fd| case.skill_directory(fd)), Some(path));
            if case.fail_skill_directory_sync {
                return Err(Error::Permission);
            }
        }
        if self.fail_store.is_some() { Err(Error::Permission) } else { Ok(Done::Nothing) }
    }
    fn answer(&mut self, kind: &mut Op) -> Result<Done, Error> {
        self.file_mutations += u32::from(mutates_file(kind));
        match kind {
            Op::Open { root, path, how } => self.open_file(*root, path, *how),
            Op::Write { fd, bytes, from, at } => {
                self.record_write(*fd, bytes, *from, *at)?;
                let start = usize::try_from(*from).expect("write offset");
                let at = usize::try_from(*at).expect("file offset");
                let bytes = &bytes[start..];
                let file = self.files.get_mut(fd).expect("temporary file");
                file.resize(at + bytes.len(), 0);
                file[at..].copy_from_slice(bytes);
                Ok(Done::Count(u32::try_from(bytes.len()).expect("written size")))
            }
            Op::Rename { from, from_dir, to, to_dir, no_replace } => {
                self.publish_file(from, *from_dir, to, *to_dir, *no_replace)
            }
            Op::Stat { fd } => Ok(self.stat(*fd)),
            Op::Read { fd, buf, at } => {
                if *fd == self.fd(PARTY) {
                    self.party_reads += 1;
                }
                if *fd == LINK_FILE {
                    self.input_reads += 1;
                }
                Ok(self.read_file(*fd, buf, *at))
            }
            Op::Lock { fd } => self.lock_directory(*fd),
            Op::PipeWrite { fd, bytes, from } => {
                assert!([STDERR, Fd::new(4)].contains(fd));
                let start = usize::try_from(*from).expect("fixture offset");
                let count = (bytes.len() - start).min(self.write_size);
                if *fd == STDERR {
                    self.stderr.extend_from_slice(&bytes[start..start + count]);
                } else {
                    self.stdout.extend_from_slice(&bytes[start..start + count]);
                }
                self.writes += 1;
                Ok(Done::Count(u32::try_from(count).expect("fixture count")))
            }
            Op::Socket { .. } => {
                let fd = Fd::new(self.next_socket);
                self.next_socket += 1;
                self.sockets.insert(fd, Socket::default());
                Ok(Done::Fd(fd))
            }
            Op::Sync { fd } => self.sync_file(*fd),
            Op::Remove { name, dir, .. } if name.as_ref() == b"record" => self.record_remove(*dir),
            Op::Remove { name, .. } if self.download.is_some() => Ok(self.remove_download_temp(name)),
            Op::Connect { addr, .. } => {
                self.first_connect = self.first_connect.or(Some(*addr));
                self.connect()
            }
            Op::Close { fd } if self.locked == Some(*fd) => {
                self.locked = None;
                self.released_after = Some(self.store_count());
                Ok(Done::Nothing)
            }
            Op::Close { fd } if self.sockets.contains_key(fd) => {
                self.sockets.get_mut(fd).expect("closing socket").closed = true;
                Ok(Done::Nothing)
            }
            Op::Remove { .. } | Op::Shutdown { .. } | Op::Close { .. } => Ok(Done::Nothing),
            Op::Send { fd, bytes, from } => {
                let start = usize::try_from(*from).expect("send offset");
                self.sockets.get_mut(fd).expect("socket").request.extend_from_slice(&bytes[start..]);
                let count = bytes.len() - start;
                self.http_request(*fd);
                Ok(Done::Count(u32::try_from(count).expect("send count")))
            }
            Op::Recv { fd, buf } => {
                let reply = &mut self.sockets.get_mut(fd).expect("socket").reply;
                let count = buf.len().min(reply.len());
                for byte in &mut buf[..count] {
                    *byte = reply.pop_front().expect("response byte");
                }
                Ok(Done::Count(u32::try_from(count).expect("recv count")))
            }
            Op::Cancel { target } => self.cancel(*target),
            Op::PipeRead { buf, .. } => Ok(self.pipe_read(buf)),
            Op::MakeDirectory { dir, name, .. } => self.make_charter_directory(*dir, name),
            Op::HardLink { .. }
            | Op::ReadLink { .. }
            | Op::Bind { .. }
            | Op::Listen { .. }
            | Op::Accept { .. }
            | Op::Append { .. }
            | Op::Truncate { .. }
            | Op::List { .. }
            | Op::Spawn { .. }
            | Op::Wait { .. }
            | Op::ReapWithUsage { .. }
            | Op::Signal { .. }
            | Op::Usage
            | Op::Window { .. }
            | Op::ReadSignal { .. } => panic!("unexpected kernel operation"),
        }
    }
    fn pipe_read(&mut self, buf: &mut [u8]) -> Done {
        let count = if self.call_input.is_empty() {
            let count = buf.len().min(self.input.len());
            buf[..count].copy_from_slice(&self.input[..count]);
            self.input = &self.input[count..];
            count
        } else {
            let count = self.call_input.len().min(buf.len());
            for (byte, input) in buf.iter_mut().zip(self.call_input.drain(..count)) {
                *byte = input;
            }
            count
        };
        Done::Count(u32::try_from(count).expect("input count"))
    }
    fn cancel(&mut self, target: skein_lib::Token) -> Result<Done, Error> {
        if let Some(index) = self.held.iter().position(|submit| submit.op == target) {
            let Submit { op, kind } = self.held.remove(index);
            let mut kind = kind;
            let result =
                if self.race_record_create && matches!(&kind, Op::Open { path, .. } if path.as_ref() == b"record") {
                    self.answer(&mut kind)
                } else {
                    Err(Error::Cancelled)
                };
            self.ready.push(Complete { op, kind, result });
            return Ok(Done::Nothing);
        }
        if self.signal.as_ref().is_none_or(|signal| signal.op != target) {
            return Err(Error::TooLate);
        }
        let Submit { op, kind } = self.signal.take().expect("signal stays in flight");
        self.ready.push(Complete { op, kind, result: Err(Error::Cancelled) });
        Ok(Done::Nothing)
    }
}

#[derive(Default)]
struct Socket {
    request: Vec<u8>,
    reply: VecDeque<u8>,
    answered: bool,
    eof: Option<()>,
    closed: bool,
}
pub type Engine = Frame;
pub type Disk = Frame;
impl Frame {
    #[expect(clippy::too_many_lines, reason = "one HTTP fake keeps the native routes and their answers together")]
    fn http_request(&mut self, fd: Fd) {
        let socket = self.sockets.get_mut(&fd).expect("socket");
        if socket.answered {
            return;
        }
        let Some(end) = socket.request.windows(4).position(|b| b == b"\r\n\r\n") else { return };
        let head = std::str::from_utf8(&socket.request[..end]).expect("HTTP head");
        let length = head
            .lines()
            .find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length: ").map(str::to_owned))
            .map_or(0, |number| number.parse::<usize>().expect("content length"));
        if socket.request.len() < end + 4 + length {
            return;
        }
        let path = head.split_whitespace().nth(1).expect("request path").as_bytes().to_vec();
        if self.first_request_locked.is_none() {
            self.first_request_locked = Some(self.locked.is_some());
        }
        self.requests.push(path.clone().into_boxed_slice());
        if self.stopping.is_some() || self.quiet.contains(&path.as_slice()) {
            return;
        }
        socket.answered = true;
        let route = path.split(|byte| *byte == b'?').next().expect("route");
        match route {
            b"/jig/v1/sign-in/link" | b"/jig/v1/sign-in/deployment" => {
                self.link_posts.push(socket.request[end + 4..].into());
                self.link_bearers.push(head.lines().find_map(|line| {
                    line.strip_prefix("Authorization: Bearer ").map(|value| {
                        skein_lib::base64::decode(skein_lib::base64::Alphabet::Url, value.as_bytes(), 40)
                            .expect("native bearer encoding")
                    })
                }));
                let answer = if self.again_links > 0 {
                    self.again_links -= 1;
                    w::SignInAnswer::NotReady
                } else if self.busy_links > 0 {
                    self.busy_links -= 1;
                    w::SignInAnswer::Busy
                } else if let Some((sign_ins, earliest, link_until)) = self.full_link {
                    w::SignInAnswer::Full(w::SignInsFull {
                        sign_ins,
                        earliest: earliest.as_nanos(),
                        link_until: link_until.as_nanos(),
                    })
                } else if let Some(answer) = self.link_refusal.take() {
                    answer
                } else if self.refuse_link.is_some() {
                    w::SignInAnswer::Refused
                } else {
                    w::SignInAnswer::SignedIn(w::SignedIn {
                        token: self.keep_link.is_none().then(|| skein_lib::Secret::new(TOKEN_BYTES.into())),
                        party: self.box_exchange_party.or(self.me_party).unwrap_or(7),
                        expires: u64::MAX,
                    })
                };
                let mut writer = skein_lib::Writer::new(
                    usize::try_from(answer.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
                        .expect("answer size"),
                );
                answer.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("answer fits");
                let body = writer.finish();
                socket.reply.extend(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()).bytes());
                socket.reply.extend(body.iter().copied());
            }
            b"/jig/v1/batch" => self.batch(fd),
            b"/jig/v1/stream" => self.hello(fd),
            b"/jig/v1/link/ask" => {
                w::LinkAsk::decode(&w::CEILINGS, &mut skein_lib::Reader::new(&socket.request[end + 4..]))
                    .expect("link ask record");
                let bearer = head
                    .lines()
                    .find_map(|line| line.strip_prefix("Authorization: Bearer "))
                    .expect("asked link uses the held credential");
                self.asked_bearers.push(
                    skein_lib::base64::decode(skein_lib::base64::Alphabet::Url, bearer.as_bytes(), 40)
                        .expect("native bearer encoding"),
                );
                self.asked_attempts.push(self.now);
                let answer = self.asked_answers.pop_front().unwrap_or_else(|| {
                    w::LinkAskAnswer::Asked(w::LinkAsked {
                        secret: skein_lib::Secret::new(Box::new([255; 32])),
                        expires: 951_827_696_999_999_999,
                    })
                });
                self.reply(fd, &encode!(answer));
            }
            b"/jig/v1/watch" => {
                let open = w::Open::decode(&w::CEILINGS, &mut skein_lib::Reader::new(&socket.request[end + 4..]))
                    .expect("watch record");
                if self.busy_watches || self.refuse_reads {
                    let why = if self.refuse_reads { w::WatchRefusal::NotAllowed } else { w::WatchRefusal::Busy };
                    let answer = w::OpenAnswer::Refused(w::OpenAnswerRefused { why });
                    self.reply(fd, &encode!(answer));
                    return;
                }
                if matches!(&open.subject.owner, w::Owner::Family(_)) {
                    self.wait_task = Some(open.watch);
                    self.reply(fd, &encode!(w::OpenAnswer::Admitted));
                    if self.change {
                        self.deliver_change();
                    } else {
                        self.deliver_setup(false);
                    }
                    return;
                }
                let subject =
                    w::Subject::decode(&w::CEILINGS, &mut skein_lib::Reader::new(open.subject.record.as_ref()))
                        .expect("watch subject");
                assert_ne!(subject, w::Subject::Me, "me comes with the stream");
                self.wait_task = Some(open.watch);
                let answer = w::OpenAnswer::Admitted;
                let mut writer = skein_lib::Writer::new(
                    usize::try_from(answer.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
                        .expect("answer size"),
                );
                answer.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("answer fits");
                let body = writer.finish();
                socket.reply.extend(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()).bytes());
                socket.reply.extend(body.iter().copied());
                if self.deliver.is_some() {
                    if self.move_mode {
                        self.deliver_move_accounts(open.watch, &subject);
                    } else if self.chat.is_some() {
                        self.deliver_chat_run(open.watch, &subject);
                    } else {
                        self.deliver_task(self.task_changed);
                    }
                }
            }
            b"/jig/v1/request" => {
                let body = socket.request[end + 4..].to_vec();
                self.act_attempts.push(self.now);
                if let Some(answer) = &self.act_retry {
                    let body = encode!(answer);
                    self.reply(fd, &body);
                } else if self.replay.is_some() {
                    self.replay_reply(fd, &body);
                } else if self.service_mode {
                    self.service_reply(fd, &body);
                } else {
                    if self.complete_acts {
                        self.answer_new = Some(());
                    }
                    self.act_reply(fd, &body);
                    if self.complete_acts {
                        self.hold_stores = None;
                    }
                }
            }
            b"/jig/v1/read" => self.read_reply(fd, end + 4),
            b"/jig/v1/sign-out" => {
                self.hold_stores = Some(());
                self.reply(fd, &encode!(self.sign_out_answer));
            }
            b"/jig/v1/stream-gone" => self.reply(fd, &[]),
            b"/jig/v1/unwatch" => self.reply(fd, &encode!(w::CloseAnswer::Closed)),
            _ => panic!("unexpected HTTP route"),
        }
    }
    fn read_reply(&mut self, fd: Fd, body_at: usize) {
        let request = &self.sockets.get(&fd).expect("read socket").request;
        let read =
            w::Owned::decode(&w::CEILINGS, &mut skein_lib::Reader::new(&request[body_at..])).expect("owned read");
        if self.refuse_reads {
            self.reply(fd, &encode!(w::ReadAnswer::None(w::ReadAnswerNone { value: w::ReadNone::Unknown })));
            return;
        }
        match read.owner {
            w::Owner::Family(_) => self.read_forge(fd, read),
            w::Owner::Jig if self.activity.is_some() => self.read_activity(fd, &read.record),
            w::Owner::Jig if self.chat.is_some() => self.read_chat(fd, &read.record),
            w::Owner::Jig if self.charter.is_some() => self.read_charter_setting(fd, &read.record),
            w::Owner::Jig => self.read_setup_or_task(fd, &read.record),
        }
    }
    fn deliver_me(&mut self) {
        let mut me = match self.offers {
            Some(recovery::Offers::Chat) => recovery::chat_me(),
            Some(recovery::Offers::Projects(count)) => recovery::project_me(count),
            None if self.move_mode => recovery::chat_me(),
            None => jig_client_test_records::frame_record(),
        };
        if let Some(override_me) = &self.box_me {
            me = override_me.clone();
        }
        if let Some(retention) = self.me_retention {
            me.retention = retention;
        }
        if let Some(party) = self.me_party {
            me.party.number = party;
        }
        if let Some(hello) = self.opening.take()
            && self.box_opening != box_session::Opening::Missing
        {
            let mut event = jig_client_test_records::opened_with_layouts(
                hello,
                me,
                &[jig_client_test_records::family_layout(
                    temper_client_protocol_wire::FORGE,
                    temper_client_protocol_wire::CLIENT_LAYOUT,
                )],
            );
            if self.box_opening == box_session::Opening::WrongLayout
                && let w::StreamEvent::Opened(opened) = &mut event
            {
                opened.layouts.get_mut(0).expect("Jig layout").layout[0] ^= 1;
            }
            self.sockets.get_mut(&self.stream.expect("open stream")).expect("stream socket").reply.extend(sse(&event));
            return;
        }
        let value = w::DeliveryValue::Me(me);
        let mut writer = skein_lib::Writer::new(
            usize::try_from(value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
                .expect("delivery size"),
        );
        value.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("delivery fits");
        let document = w::Owned { owner: w::Owner::Jig, version: w::VERSION, record: writer.finish() };
        let event = w::StreamEvent::Delivery(w::Delivery {
            watch: self.watch.expect("opened watch"),
            document,
            digest: [0; 32],
        });
        self.sockets.get_mut(&self.stream.expect("open stream")).expect("stream socket").reply.extend(sse(&event));
    }
}
fn mutates_file(op: &Op) -> bool {
    matches!(
        op,
        Op::Open { how: OpenHow::Create { .. } | OpenHow::CreateNoFollow { .. }, .. }
            | Op::Write { .. }
            | Op::Append { .. }
            | Op::Truncate { .. }
            | Op::Rename { .. }
            | Op::Remove { .. }
            | Op::HardLink { .. }
            | Op::ReadLink { .. }
            | Op::MakeDirectory { .. }
    )
}
fn sse(event: &w::StreamEvent) -> Vec<u8> {
    use skein_lib::base64::{self, Alphabet};
    let mut writer = skein_lib::Writer::new(
        usize::try_from(event.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            .expect("event size"),
    );
    event.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("event fits");
    let bytes = writer.finish();
    let length =
        base64::encoded_len(Alphabet::Standard, u32::try_from(bytes.len()).expect("event size")).expect("base64 size");
    let mut writer = skein_lib::Writer::new(usize::try_from(length).expect("base64 size"));
    base64::encode(Alphabet::Standard, &bytes, &mut writer).expect("base64 fits");
    let mut frame = b"data: ".to_vec();
    frame.extend_from_slice(&writer.finish());
    frame.extend_from_slice(b"\n\n");
    frame
}
