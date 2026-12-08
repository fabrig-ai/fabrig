//! DIRECTORY's private files and its engine address (client/ctl/command-line.md, 1.1).
use crate::{arguments::Class, calls::Pin, host::CallStartup, limits};
use skein_io::{
    Addr, file,
    file_layer::{self, FileIo, Limits, step},
    kernel::{Complete, Error, Fd, Submit},
};
use skein_lib::{Duration, Env, Queue, Time, Token, Wall};
use std::net::SocketAddr;
use temper_client_tools::jig::FileEnd;
pub(crate) mod copy;
mod overlays;
const OWNER: Token = Token::new(1);
// The existing five slots plus the two amendment text parents.
pub(crate) const FILE_SLOTS: u32 = 7;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Overlay,
    Copy,
    CopyCheck,
    Start,
    Exists,
    Checked,
    Private,
    Lock,
    Address,
    Token,
    Link,
    RecordCheck,
    Download,
    RecordCreate,
    RecordWrite,
    RecordSync,
    RecordDirectory,
    RecordRemove,
    KeyOpen,
    KeyStat,
    KeyRead,
    KeyClose,
    Store,
    PartyRead,
    PartyStore,
    Ready,
    Closing,
}
pub(crate) enum Identity {
    Check,
    Pinned(Pin),
}

pub(crate) struct Directory {
    sets: Option<overlays::Sets>,
    copy: Option<copy::Writing>,
    pub(crate) copy_written: Option<copy::Written>,
    pub(crate) copy_checked: Option<file::Event>,
    pub(crate) loaded_sets: Option<skein_lib::List<settings_form::overlay::Directory>>,
    io: FileIo,
    limits: Limits,
    root: Option<Token>,
    file_root: Option<Token>,
    text_roots: Vec<(u8, Token)>,
    text_root: Option<Token>,
    private: Option<Token>,
    check: Option<Token>,
    leaf: Box<[u8]>,
    class: Class,
    bound: Option<()>,
    identity: Option<Identity>,
    stage: Stage,
    started: Option<Time>,
    retry: Option<Time>,
    closing: bool,
    link_path: Option<Box<[u8]>>,
    link_max: u32,
    ask_bytes: u32,
    settings_input: Option<()>,
    attachment_path: Option<Box<[u8]>>,
    key: Option<Token>,
    record: Option<Token>,
    record_path: Option<Box<[u8]>>,
    record_given: Option<Box<[u8]>>,
    record_bytes: Option<Box<[u8]>>,
    reissue_output: Option<()>,
    download: Option<()>,
    pub(crate) created: bool,
    pub(crate) checked_output: Option<()>,
    service_input: Option<()>,
    file_end: FileEnd,
    remove_only_created: Option<()>,
    pub(crate) recorded: Option<Result<(), Box<[u8]>>>,
    pub(crate) not_removed: Option<Box<[u8]>>,
    key_bytes: Vec<u8>,
    user: u32,
    pub(crate) link: Option<Box<[u8]>>,
    pub(crate) stored: bool,
    pub(crate) party: Option<u64>,
    pub(crate) party_loaded: Option<()>,
    pub(crate) party_stored: Option<()>,
    pub(crate) engine: Option<Addr>,
    pub(crate) address: Option<Box<[u8]>>,
    pub(crate) token: Option<skein_lib::Secret>,
    pub(crate) error: Option<Box<[u8]>>,
    pub(crate) events: Queue<file::Event>,
    pub(crate) submissions: Queue<Submit>,
}
impl Directory {
    pub(crate) fn new(
        startup: CallStartup,
        leaf: Box<[u8]>,
        class: Class,
        files: Vec<(u8, Fd)>,
        ask_bytes: u32,
        download: bool,
    ) -> Self {
        let CallStartup { parent, file_parent, user, seed } = startup;
        let timeout = Duration::from_secs(30);
        let limits = Limits {
            files: FILE_SLOTS + u32::try_from(files.len()).expect("input files"),
            read: ask_bytes,
            entries: 64,
            // A verified download can be as large as its wire size field.
            whole: if download { u32::MAX } else { ask_bytes },
            timeout,
        };
        let mut io = FileIo::with_limits(&limits).with_effective_user(user);
        io.seed_randomness(seed);
        let root = parent.map(|fd| io.adopt_root(fd).expect("parent slot"));
        let file_root = file_parent.map(|fd| io.adopt_root(fd).expect("file parent slot"));
        let mut text_roots = Vec::new();
        for (index, fd) in files {
            text_roots.push((index, io.adopt_root(fd).expect("text file parent slot")));
        }
        Self {
            sets: None,
            copy: None,
            copy_written: None,
            copy_checked: None,
            loaded_sets: None,
            io,
            limits,
            ask_bytes,
            text_roots,
            text_root: None,
            root,
            file_root,
            private: None,
            check: None,
            leaf,
            class,
            bound: None,
            identity: None,
            stage: Stage::Start,
            started: None,
            retry: None,
            closing: false,
            link_path: None,
            link_max: limits::LINK,
            settings_input: None,
            attachment_path: None,
            key: None,
            record: None,
            record_path: None,
            record_given: None,
            record_bytes: None,
            reissue_output: None,
            download: download.then_some(()),
            created: false,
            checked_output: None,
            service_input: None,
            file_end: FileEnd::Keep,
            remove_only_created: None,
            recorded: None,
            not_removed: None,
            key_bytes: Vec::new(),
            user,
            link: None,
            stored: false,
            party: None,
            party_loaded: None,
            party_stored: None,
            engine: None,
            address: None,
            token: None,
            error: None,
            events: Queue::uncapped(),
            submissions: Queue::with_capacity(16),
        }
    }
    pub(crate) fn complete(&mut self, complete: Complete) {
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: self.limits };
        step::up(&mut self.io, &env, complete, &mut self.events, &mut self.submissions);
    }
    pub(crate) fn close(&mut self) {
        if self.closing {
            return;
        }
        self.closing = true;
        self.retry = None;
        if !self.io.takes() {
            file_layer::cancel(&mut self.io, OWNER, &mut self.submissions);
        }
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.io.open_files() == 0 && self.io.takes() && self.submissions.is_empty()
    }
    pub(crate) fn deadline(&self) -> Option<Time> {
        [self.retry, self.io.next_deadline()].into_iter().flatten().min()
    }
    pub(crate) fn pending(&self, now: Time) -> bool {
        !self.events.is_empty()
            || self.io.is_due(now)
            || (self.io.takes()
                && (self.closing && self.io.open_files() > 0
                    || !self.closing
                        && (self.root.is_some() || matches!(self.stage, Stage::Link | Stage::CopyCheck | Stage::Copy))
                        && self.stage != Stage::Ready
                        && self.retry.is_none_or(|at| now >= at)))
    }
    pub(crate) fn retry(&self) -> Option<Time> {
        self.retry
    }
    fn fail(&mut self, text: &[u8]) {
        self.error = Some(if self.service_input.is_some() {
            match text.strip_prefix(b"key file") {
                Some(rest) => [b"service file".as_slice(), rest].concat().into_boxed_slice(),
                None => text.into(),
            }
        } else {
            text.into()
        });
        self.close();
    }
    fn answer(&mut self, now: Time, event: file::Event) {
        if self.stage == Stage::Copy {
            self.copy_answer(event);
            return;
        }
        if self.stage == Stage::CopyCheck {
            self.copy_checked = Some(event);
            self.stage = Stage::Ready;
            return;
        }
        if self.stage == Stage::Overlay && !self.closing {
            self.sets_answer(event);
            return;
        }
        if let file::Event::Opened { file, .. } = &event {
            if self.stage == Stage::RecordCreate {
                self.record = Some(*file);
                self.created = true;
            } else if self.stage == Stage::KeyOpen {
                self.key = Some(*file);
            } else if matches!(self.stage, Stage::Exists | Stage::RecordCheck) {
                self.check = Some(*file);
            } else {
                self.private = Some(*file);
            }
        }
        if self.stage == Stage::RecordCheck && !self.closing {
            self.output_checked(&event);
            return;
        }
        if self.stage == Stage::Download && !self.closing {
            self.download_answer(&event);
            return;
        }
        if self.stage == Stage::RecordRemove {
            self.file_end = FileEnd::Keep;
            if let file::Event::Failed { error, .. } = event {
                self.not_removed = Some(format!("{error:?}").into_bytes().into_boxed_slice());
            }
            self.stage = Stage::Ready;
            return;
        }
        if self.closing {
            return;
        }
        if matches!(self.stage, Stage::RecordCreate | Stage::RecordWrite | Stage::RecordSync | Stage::RecordDirectory) {
            self.answer_record(event);
            return;
        }
        if self.stage == Stage::PartyRead {
            self.answer_party(event);
            return;
        }
        if let file::Event::Refused { .. } = event
            && self.stage == Stage::PartyStore
        {
            self.fail(b"DIRECTORY could not be written: party: unexpected answer");
            return;
        }
        if let file::Event::Refused { found, .. } = event {
            let part = match self.stage {
                Stage::Copy | Stage::CopyCheck => unreachable!("copy answers have their own path"),
                Stage::Overlay => "overlay",
                Stage::Address | Stage::Store => "address",
                Stage::PartyRead | Stage::PartyStore => "party",
                Stage::Token => "token",
                Stage::KeyOpen | Stage::KeyStat | Stage::KeyRead | Stage::KeyClose => "key file",
                Stage::Link => "link",
                Stage::RecordCheck
                | Stage::Download
                | Stage::RecordCreate
                | Stage::RecordWrite
                | Stage::RecordSync
                | Stage::RecordDirectory
                | Stage::RecordRemove
                | Stage::Start
                | Stage::Exists
                | Stage::Checked
                | Stage::Private
                | Stage::Lock
                | Stage::Ready
                | Stage::Closing => "DIRECTORY",
            };
            self.fail(format!("{part} is not private: {found:?}").as_bytes());
            return;
        }
        self.answer_file(now, event);
    }
    fn answer_file(&mut self, now: Time, event: file::Event) {
        match (self.stage, event) {
            (Stage::KeyOpen | Stage::KeyStat | Stage::KeyRead | Stage::KeyClose, event) => self.answer_key(event),
            (Stage::Link, file::Event::Loaded { bytes, .. }) => {
                self.attachment_path = None;
                self.link = Some(bytes);
                self.stage = Stage::Ready;
            }
            (Stage::Link, event) if self.attachment_path.is_some() => {
                let mut message = self.attachment_path.take().expect("loading an attachment").into_vec();
                if matches!(event, file::Event::TooLarge { .. }) {
                    let bound = temper_client_tools::chat_files::UPLOAD_BYTES;
                    message.extend_from_slice(format!(": local file bound is {bound} bytes").as_bytes());
                } else {
                    message.extend_from_slice(b": not a readable regular file");
                }
                self.fail(&message);
            }
            (Stage::Link, file::Event::TooLarge { .. }) if self.settings_input.is_some() => {
                self.fail(format!("settings file: file bytes: bound {}", self.link_max).as_bytes());
            }
            (Stage::PartyStore, file::Event::Stored { .. }) => {
                self.party_stored = Some(());
                self.stage = Stage::Ready;
            }
            (Stage::Store, file::Event::Stored { .. }) => {
                self.stored = true;
                self.stage = Stage::Ready;
            }
            (Stage::Exists, file::Event::Opened { .. }) => self.stage = Stage::Checked,
            (Stage::Checked, file::Event::Closed { .. }) => {
                self.check = None;
                self.stage = Stage::Private;
            }
            (Stage::Private, file::Event::Opened { .. }) => {
                self.stage = if self.class.locks() { Stage::Lock } else { Stage::Address }
            }
            (Stage::Lock, file::Event::Locked { .. }) => {
                self.retry = None;
                self.stage = Stage::Address;
            }
            (Stage::Lock, file::Event::Busy { .. }) => self.retry = Some(now.saturating_add(limits::LOCK_TRY)),
            (Stage::Address, file::Event::Loaded { bytes, .. }) => self.answer_address(&bytes),
            (Stage::Token, file::Event::Loaded { bytes, .. }) if bytes.is_empty() => {
                self.fail(b"DIRECTORY is not signed in");
            }
            (Stage::Token, file::Event::Loaded { bytes, .. }) => {
                self.token = Some(skein_lib::Secret::new(bytes));
                self.stage = if self.identity.is_some() { Stage::PartyRead } else { Stage::Ready };
            }
            (Stage::Exists, file::Event::Failed { error: Error::NotFound, .. }) => {
                self.fail(b"DIRECTORY does not exist");
            }
            (Stage::Address | Stage::Token, file::Event::Failed { error: Error::NotFound, .. }) => {
                self.fail(b"DIRECTORY is not signed in");
            }
            (stage, event) => {
                let words = answer_words(&event);
                let message = match stage {
                    Stage::Copy | Stage::CopyCheck => unreachable!("copy answers have their own path"),
                    Stage::KeyOpen | Stage::KeyStat | Stage::KeyRead | Stage::KeyClose => {
                        self.answer_key(event);
                        return;
                    }
                    Stage::Link => {
                        let part = if self.text_root.is_some() { "text file" } else { "FILE" };
                        format!("{part} could not be read: {words}")
                    }
                    Stage::Overlay => unreachable!("overlay event handled"),
                    Stage::PartyRead => unreachable!("party read handled"),
                    Stage::PartyStore => format!("DIRECTORY could not be written: party: {words}"),
                    Stage::Store => format!("DIRECTORY could not be written: address: {words}"),
                    Stage::Lock => format!("DIRECTORY could not be read: lock: {words}"),
                    Stage::Address => format!("DIRECTORY could not be read: address: {words}"),
                    Stage::Token => format!("DIRECTORY could not be read: token: {words}"),
                    Stage::RecordCheck
                    | Stage::Download
                    | Stage::RecordCreate
                    | Stage::RecordWrite
                    | Stage::RecordSync
                    | Stage::RecordDirectory
                    | Stage::RecordRemove
                    | Stage::Start
                    | Stage::Exists
                    | Stage::Checked
                    | Stage::Private
                    | Stage::Ready
                    | Stage::Closing => format!("DIRECTORY could not be read: open: {words}"),
                };
                self.fail(message.as_bytes());
            }
        }
    }
    fn answer_key(&mut self, event: file::Event) {
        match event {
            file::Event::Failed { error, .. } => {
                if error == Error::NotFound {
                    self.fail(b"key file not found");
                } else if error == Error::TooManyLinks {
                    self.fail(b"key file must not be a link");
                } else {
                    self.fail(format!("key file could not be read: {error:?}").as_bytes());
                }
            }
            file::Event::Opened { .. } => self.stage = Stage::KeyStat,
            file::Event::Stated { stat, .. } => {
                if stat.mode & 0o077 != 0 {
                    self.fail(format!("key file mode {:#o} permits group or other access", stat.mode).as_bytes());
                } else if stat.kind != skein_io::kernel::Kind::File || stat.owner != self.user {
                    self.fail(b"key file must be a private regular file owned by this user");
                } else if stat.size > u64::from(self.link_max) {
                    self.fail(b"key file is too large");
                } else {
                    self.key_bytes = Vec::with_capacity(usize::try_from(self.link_max).expect("key bound"));
                    self.stage = Stage::KeyRead;
                }
            }
            file::Event::Read { bytes, .. } => {
                if self.key_bytes.len() + bytes.len() > usize::try_from(self.link_max).expect("key bound") {
                    self.fail(b"key file is too large");
                } else if bytes.is_empty() {
                    self.stage = Stage::KeyClose;
                } else {
                    self.key_bytes.extend_from_slice(&bytes);
                }
            }
            file::Event::Closed { .. } => {
                self.key = None;
                self.link = Some(std::mem::take(&mut self.key_bytes).into_boxed_slice());
                self.stage = Stage::Ready;
            }
            file::Event::Locked { .. }
            | file::Event::Busy { .. }
            | file::Event::Made { .. }
            | file::Event::Refused { .. }
            | file::Event::Loaded { .. }
            | file::Event::Scanned { .. }
            | file::Event::Stored { .. }
            | file::Event::Conflict { .. }
            | file::Event::TooLarge { .. }
            | file::Event::Written { .. }
            | file::Event::Cut { .. }
            | file::Event::Synced { .. }
            | file::Event::Linked { .. }
            | file::Event::Renamed { .. }
            | file::Event::Removed { .. }
            | file::Event::Listed { .. }
            | file::Event::Cancelled { .. } => self.fail(b"key file could not be read: unexpected answer"),
        }
    }
    #[expect(clippy::too_many_lines, reason = "one exhaustive file-stage projection includes the overlay input stage")]
    pub(crate) fn progress(&mut self, now: Time) {
        if self.io.is_due(now) {
            let env = Env { now, wall: Wall::EPOCH, limits: self.limits };
            step::expire(&mut self.io, &env, &mut self.submissions);
        }
        while let Some(event) = self.events.pop() {
            self.answer(now, event);
        }
        if !self.io.takes() {
            return;
        }
        if self.closing {
            self.progress_close(now);
            return;
        }
        if self.stage == Stage::Start {
            if self.root.is_none() {
                return;
            }
            self.stage = if self.class == Class::SignIn { Stage::Private } else { Stage::Exists };
        }
        let request = match self.stage {
            Stage::Copy => self.copy_request(),
            Stage::Overlay => {
                let Some(request) = self.sets_request() else { return };
                request
            }
            Stage::Exists => file::Request::OpenDirectory {
                owner: OWNER,
                root: self.parent(),
                name: self.leaf.clone(),
                no_follow: true,
            },
            Stage::Checked => file::Request::Close { owner: OWNER, file: self.check.expect("checked directory") },
            Stage::Private => {
                file::Request::OpenPrivate { owner: OWNER, root: self.root.expect("parent"), path: self.leaf.clone() }
            }
            Stage::Lock => {
                let started = *self.started.get_or_insert(now);
                if now >= started.saturating_add(limits::LOCK) {
                    self.fail(b"DIRECTORY is busy with another call");
                    return;
                }
                if self.retry.is_some_and(|at| now < at) {
                    return;
                }
                self.retry = None;
                file::Request::Lock { owner: OWNER, root: self.private.expect("private directory") }
            }
            Stage::Address
                if self.class == Class::SignIn || (self.class == Class::Pending && self.identity.is_none()) =>
            {
                self.stage = Stage::Ready;
                return;
            }
            Stage::RecordCheck => file::Request::OpenReadNoFollow {
                owner: OWNER,
                root: self.io.descriptor(self.file_root.expect("output parent")).expect("output descriptor"),
                name: self.record_path.as_ref().expect("output leaf").clone(),
            },
            Stage::Download => file::Request::Store {
                owner: OWNER,
                root: self.file_root.expect("download parent"),
                path: self.record_path.as_ref().expect("download leaf").clone(),
                bytes: self.record_bytes.take().expect("verified download"),
                expected: file::Expect::Absent,
                no_follow: true,
            },
            Stage::RecordCreate => file::Request::CreateNoFollow {
                owner: OWNER,
                root: self.io.descriptor(self.file_root.expect("record parent")).expect("record descriptor"),
                name: self.record_path.as_ref().expect("record leaf").clone(),
                mode: 0o600,
            },
            Stage::RecordWrite => file::Request::WriteAt {
                owner: OWNER,
                file: self.record.expect("record file"),
                offset: 0,
                bytes: self.record_bytes.take().expect("record bytes"),
            },
            Stage::RecordSync => file::Request::Sync { owner: OWNER, file: self.record.expect("record file") },
            Stage::RecordDirectory => file::Request::SyncDirectory {
                owner: OWNER,
                root: self.io.descriptor(self.file_root.expect("record parent")).expect("record descriptor"),
            },
            Stage::KeyOpen => file::Request::OpenReadNoFollow {
                owner: OWNER,
                root: self.io.descriptor(self.file_root.expect("key parent")).expect("file parent"),
                name: self.link_path.take().expect("key leaf"),
            },
            Stage::KeyStat => file::Request::Stat { owner: OWNER, file: self.key.expect("key file") },
            Stage::KeyRead => file::Request::ReadAt {
                owner: OWNER,
                file: self.key.expect("key file"),
                offset: skein_lib::len_u64(self.key_bytes.len()),
                max: self.link_max + 1 - u32::try_from(self.key_bytes.len()).expect("key length"),
            },
            Stage::KeyClose => file::Request::Close { owner: OWNER, file: self.key.expect("key file") },
            Stage::Link | Stage::CopyCheck => file::Request::Load {
                owner: OWNER,
                root: self.text_root.or(self.file_root).expect("FILE's parent"),
                path: self.link_path.take().expect("link file"),
                max: self.link_max,
                no_follow: true,
            },
            Stage::PartyRead => file::Request::Load {
                owner: OWNER,
                root: self.private.expect("private directory"),
                path: b"party".as_slice().into(),
                max: 21,
                no_follow: true,
            },
            Stage::Address | Stage::Token => {
                let (path, max) = if self.stage == Stage::Address {
                    (b"address".as_slice(), limits::ADDRESS)
                } else {
                    (b"token".as_slice(), 40)
                };
                file::Request::Load {
                    owner: OWNER,
                    root: self.private.expect("private directory"),
                    path: path.into(),
                    max,
                    no_follow: true,
                }
            }
            Stage::RecordRemove | Stage::Start | Stage::Ready | Stage::Store | Stage::PartyStore | Stage::Closing => {
                return;
            }
        };
        self.request(now, request);
    }
    fn progress_close(&mut self, now: Time) {
        if self.file_end == FileEnd::Remove && (self.remove_only_created.is_none() || self.created) {
            self.stage = Stage::RecordRemove;
            self.request(
                now,
                file::Request::Remove {
                    owner: OWNER,
                    root: self.io.descriptor(self.file_root.expect("record parent")).expect("record descriptor"),
                    name: self.record_path.as_ref().expect("record leaf").clone(),
                    directory: false,
                },
            );
            return;
        }
        if let Some(file) = self
            .record
            .take()
            .or_else(|| self.close_copy())
            .or_else(|| self.close_set())
            .or_else(|| self.key.take())
            .or_else(|| self.check.take())
            .or_else(|| self.private.take())
            .or_else(|| self.close_text_root())
            .or_else(|| self.file_root.take())
            .or_else(|| self.root.take())
        {
            self.stage = Stage::Closing;
            self.request(now, file::Request::Close { owner: OWNER, file });
        }
    }
    pub(crate) fn ready(&self) -> bool {
        self.stage == Stage::Ready && self.io.takes()
    }
    pub(crate) fn parent(&self) -> Fd {
        self.io.descriptor(self.root.expect("parent")).expect("parent descriptor")
    }
    pub(crate) fn leaf(&self) -> Box<[u8]> {
        self.leaf.clone()
    }
    pub(crate) fn select_box(&mut self) {
        self.bound = Some(());
        self.stage = Stage::Ready;
    }
    pub(crate) fn start(&mut self, class: Class) {
        self.class = class;
        self.stage = if self.bound.is_some() { Stage::Ready } else { Stage::Start };
    }
    pub(crate) fn load_key(&mut self, path: &[u8], max: u32) {
        if self.file_root.is_none() {
            self.fail(b"key file could not be read: file has no parent");
            return;
        }
        self.load_link(path);
        if self.closing {
            return;
        }
        self.link_max = max + 1;
        self.stage = Stage::KeyOpen;
    }
    pub(crate) fn load_service(&mut self, path: &[u8]) {
        self.service_input = Some(());
        self.load_key(path, limits::ADDRESS + 40);
    }
    pub(crate) fn check_output(&mut self, path: &[u8]) {
        if self.file_root.is_none() {
            let why = if self.download.is_some() { b"output path".as_slice() } else { b"service file" };
            self.fail(&[why, b" could not be checked: file has no parent"].concat());
            return;
        }
        self.record_path = Some(Self::file_leaf(path));
        self.record_given = Some(path.into());
        self.stage = Stage::RecordCheck;
    }
    fn output_checked(&mut self, event: &file::Event) {
        if let file::Event::Failed { error: Error::NotFound, .. } = event {
            self.checked_output = Some(());
            self.stage = Stage::Ready;
        } else {
            let path = self.record_given.as_deref().expect("output path");
            let words = if self.download.is_some()
                && matches!(
                    event,
                    file::Event::Opened { .. }
                        | file::Event::Failed { error: Error::TooManyLinks | Error::Exists | Error::IsADirectory, .. }
                ) {
                b" exists".as_slice()
            } else {
                b" exists or could not be checked"
            };
            self.fail(&[path, words].concat());
        }
    }
    pub(crate) fn save_download(&mut self, path: &[u8], bytes: Box<[u8]>) {
        assert!(self.download.is_some() && self.checked_output.is_some(), "destination prechecked before downloading");
        assert_eq!(self.record_given.as_deref(), Some(path), "same destination after download");
        self.record_bytes = Some(bytes);
        self.stage = Stage::Download;
    }
    fn download_answer(&mut self, event: &file::Event) {
        if let file::Event::Stored { .. } = event {
            self.stage = Stage::Ready;
            self.recorded = Some(Ok(()));
        } else {
            let path = self.record_given.as_deref().expect("download destination");
            if matches!(event, file::Event::Conflict { .. }) {
                self.fail(&[path, b" exists"].concat());
            } else {
                let why = answer_words(event);
                self.fail(&[path, b" could not be written: ", why.as_bytes()].concat());
            }
        }
    }
    pub(crate) fn store_service(&mut self, bytes: &skein_lib::Secret) {
        self.record_bytes = Some(bytes.expose().into());
        self.stage = Stage::RecordCreate;
    }
    pub(crate) fn store_service_link(&mut self, bytes: &skein_lib::Secret) {
        self.reissue_output = Some(());
        self.store_service(bytes);
    }
    pub(crate) fn create_record(&mut self, path: &[u8]) {
        if self.file_root.is_none() {
            self.fail(b"record file could not be created: file has no parent");
            return;
        }
        self.record_path = Some(Self::file_leaf(path));
        self.record_given = Some(path.into());
        self.remove_only_created = Some(());
        self.stage = Stage::RecordCreate;
    }
    pub(crate) fn record_path(&mut self, path: &[u8]) {
        self.record_path = Some(Self::file_leaf(path));
    }
    fn file_leaf(path: &[u8]) -> Box<[u8]> {
        let start = path.iter().rposition(|byte| *byte == b'/').map_or(0, |at| at + 1);
        path[start..].into()
    }
    pub(crate) fn write_record(&mut self, record: &skein_lib::Secret) {
        self.record_bytes = Some(record.expose().into());
        self.stage = Stage::RecordWrite;
    }
    pub(crate) fn end_record(&mut self, end: FileEnd) {
        if self.record_path.is_some() {
            self.file_end = end;
        }
    }
    fn answer_record(&mut self, event: file::Event) {
        match (self.stage, event) {
            (Stage::RecordCreate, file::Event::Opened { .. }) => {
                self.stage = if self.record_bytes.is_some() { Stage::RecordWrite } else { Stage::Ready };
            }
            (Stage::RecordCreate, file::Event::Failed { error, .. })
                if self.class != Class::Link && self.reissue_output.is_none() =>
            {
                let mut message = self.record_given.as_deref().expect("record path").to_vec();
                message.extend_from_slice(if matches!(error, Error::Exists | Error::TooManyLinks) {
                    b" exists"
                } else {
                    b" could not be created"
                });
                self.fail(&message);
            }
            (Stage::RecordWrite, file::Event::Written { .. }) => self.stage = Stage::RecordSync,
            (Stage::RecordSync, file::Event::Synced { .. }) => self.stage = Stage::RecordDirectory,
            (Stage::RecordDirectory, file::Event::Synced { .. }) => {
                self.stage = Stage::Ready;
                self.recorded = Some(Ok(()));
            }
            (_, file::Event::Failed { error, .. }) => {
                self.stage = Stage::Ready;
                self.recorded = Some(Err(format!("{error:?}").into_bytes().into_boxed_slice()));
            }
            _ => {
                self.stage = Stage::Ready;
                self.recorded = Some(Err(b"record file operation failed".as_slice().into()));
            }
        }
    }
    fn close_text_root(&mut self) -> Option<Token> {
        let (_, root) = self.text_roots.pop()?;
        Some(root)
    }
    pub(crate) fn load_attachment(&mut self, index: u8, path: &[u8]) {
        self.load_text(index, path, false);
        self.link_max = temper_client_tools::chat_files::UPLOAD_BYTES;
        self.attachment_path = Some(path.into());
    }
    pub(crate) fn load_text(&mut self, index: u8, path: &[u8], settings_input: bool) {
        self.settings_input = if settings_input { Some(()) } else { None };
        self.text_root = None;
        for (argument, root) in &self.text_roots {
            if *argument == index {
                self.text_root = Some(*root);
            }
        }
        if self.text_root.is_none() {
            self.fail(b"text file could not be read: file has no parent");
            return;
        }
        let start = path.iter().rposition(|byte| *byte == b'/').map_or(0, |at| at + 1);
        self.link_path = Some(path[start..].into());
        self.link_max = self.ask_bytes;
        self.stage = Stage::Link;
    }
    pub(crate) fn load_call(&mut self, path: &[u8]) {
        self.load_link(path);
        self.link_max = self.ask_bytes;
    }
    pub(crate) fn load_link(&mut self, path: &[u8]) {
        if self.file_root.is_none() {
            self.fail(b"FILE could not be read: file has no parent");
            return;
        }
        self.link_max = limits::LINK;
        let start = path.iter().rposition(|byte| *byte == b'/').map_or(0, |at| at + 1);
        self.link_path = Some(path[start..].into());
        self.stage = Stage::Link;
    }
    pub(crate) fn require_identity(&mut self, identity: Identity) {
        self.identity = Some(identity);
    }
    pub(crate) fn load_party(&mut self) {
        self.stage = Stage::PartyRead;
    }
    fn answer_address(&mut self, bytes: &[u8]) {
        match address(bytes) {
            Ok(engine) => self.engine = Some(engine),
            // Finish loading the identity so that an empty token still means signed out.
            Err(_) if matches!(self.identity, Some(Identity::Pinned(_))) => {}
            Err(error) => {
                self.fail(error);
                return;
            }
        }
        self.address = bytes.strip_suffix(b"\n").map(Into::into);
        self.stage = Stage::Token;
    }
    fn answer_party(&mut self, event: file::Event) {
        self.party = if let file::Event::Loaded { bytes, .. } = event { party(&bytes) } else { None };
        match &self.identity {
            Some(Identity::Check) if self.party.is_none() => {
                self.fail(b"DIRECTORY names no party; sign it in again to serve it over MCP");
            }
            Some(Identity::Pinned(pin))
                if self.engine.is_none()
                    || self.address.as_deref() != Some(&pin.address)
                    || self.party != Some(pin.party) =>
            {
                self.fail(b"DIRECTORY was signed in again since this server started; the person restarts it");
            }
            None | Some(Identity::Check | Identity::Pinned(_)) => {
                self.party_loaded = Some(());
                self.stage = Stage::Ready;
            }
        }
    }
    pub(crate) fn store_party(&mut self, now: Time, party: u64) {
        self.stage = Stage::PartyStore;
        self.request(
            now,
            file::Request::Store {
                owner: OWNER,
                root: self.private.expect("locked directory"),
                path: b"party".as_slice().into(),
                bytes: format!("{party}\n").into_bytes().into_boxed_slice(),
                expected: file::Expect::Any,
                no_follow: true,
            },
        );
    }
    pub(crate) fn store_address(&mut self, now: Time, bytes: Box<[u8]>) {
        self.stage = Stage::Store;
        self.request(
            now,
            file::Request::Store {
                owner: OWNER,
                root: self.private.expect("locked directory"),
                path: b"address".as_slice().into(),
                bytes,
                expected: file::Expect::Any,
                no_follow: true,
            },
        );
    }
    fn request(&mut self, now: Time, request: file::Request) {
        let env = Env { now, wall: Wall::EPOCH, limits: self.limits };
        step::down(&mut self.io, &env, request, &mut self.events, &mut self.submissions);
    }
}
fn party(bytes: &[u8]) -> Option<u64> {
    let line = bytes.strip_suffix(b"\n")?;
    if line.is_empty() || !line.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(line).ok()?.parse().ok()
}
/// What a failed or unexpected answer says (client/ctl/command-line.md, 1.1): the file layer's error
/// by name, `too large`, or `unexpected answer`; never an event's bytes.
fn answer_words(event: &file::Event) -> String {
    match event {
        file::Event::Failed { error, .. } => format!("{error:?}"),
        file::Event::TooLarge { .. } => "too large".into(),
        file::Event::Locked { .. }
        | file::Event::Busy { .. }
        | file::Event::Made { .. }
        | file::Event::Refused { .. }
        | file::Event::Opened { .. }
        | file::Event::Loaded { .. }
        | file::Event::Scanned { .. }
        | file::Event::Stored { .. }
        | file::Event::Conflict { .. }
        | file::Event::Stated { .. }
        | file::Event::Written { .. }
        | file::Event::Read { .. }
        | file::Event::Cut { .. }
        | file::Event::Synced { .. }
        | file::Event::Closed { .. }
        | file::Event::Linked { .. }
        | file::Event::Renamed { .. }
        | file::Event::Removed { .. }
        | file::Event::Listed { .. }
        | file::Event::Cancelled { .. } => "unexpected answer".into(),
    }
}
/// The address is numeric HTTP, one newline-terminated line, on loopback.
pub(crate) fn address(bytes: &[u8]) -> Result<Addr, &'static [u8]> {
    let bad = b"the engine's address must be on loopback".as_slice();
    let line = bytes.strip_suffix(b"\n").ok_or(bad)?;
    let host = line.strip_prefix(b"http://").ok_or(bad)?;
    let socket: SocketAddr = std::str::from_utf8(host).map_err(|_| bad)?.parse().map_err(|_| bad)?;
    if !socket.ip().is_loopback() {
        return Err(bad);
    }
    Ok(Addr::Ip(socket))
}
