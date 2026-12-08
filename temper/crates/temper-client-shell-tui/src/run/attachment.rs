//! The chat's local file effects (temper/docs/design/client/tui/host.md, 1, A chat's files).
use crate::host::{Report, Save};
use skein_io::{
    file::{Event, Expect, Request},
    file_layer::{FileIo, Limits, step},
    kernel::{Complete, Fd, Submit},
};
use skein_lib::{Duration, Env, Queue, Time, Token, Wall, bytes::concat};
use temper_client_domain::{Given, pages::chat::files::FILE_BYTES};

const OWNER: Token = Token::new(1);
const CHUNK: u32 = 65_536;
pub(super) const LANE: u8 = 6;
// One file operation and its cancellation.
pub(super) const OPERATIONS: u32 = 2;

/// The filesystem root and the absolute working directory captured at startup.
pub struct AttachmentRoot {
    pub root: Fd,
    pub working: Box<[u8]>,
}

enum Phase {
    Ready,
    Reading { name: Box<[u8]> },
    FinishedRead(Given),
    Writing { task: u64, number: u64, path: Box<[u8]> },
    FinishedWrite { task: u64, number: u64, written: Result<Box<[u8]>, Box<[u8]>> },
    ClosingRoot,
}

pub(super) struct Attachment {
    io: FileIo,
    env: Env<Limits>,
    root: Option<(Token, Box<[u8]>)>,
    phase: Phase,
    directory: Option<Box<[u8]>>,
    read: Option<Box<[u8]>>,
    saves: Queue<Save>,
    events: Queue<Event>,
    pub(super) submissions: Queue<Submit>,
}

impl Attachment {
    pub(super) fn new(root: Option<AttachmentRoot>, directory: Option<Box<[u8]>>, seed: u64) -> Self {
        let limits = Limits { files: 1, read: CHUNK, entries: 1, whole: FILE_BYTES, timeout: Duration::from_secs(30) };
        let mut io = FileIo::with_limits(&limits);
        io.seed_randomness(seed);
        let root = root.map(|root| {
            let file = io.adopt_root(root.root).expect("attachment root room");
            (file, root.working)
        });
        Self {
            io,
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            root,
            phase: Phase::Ready,
            directory,
            read: None,
            saves: Queue::uncapped(),
            events: Queue::uncapped(),
            submissions: Queue::with_capacity(OPERATIONS),
        }
    }

    pub(super) fn read(&mut self, path: Box<[u8]>) {
        assert!(self.read.is_none(), "one attachment read at a time");
        self.read = Some(path);
    }

    pub(super) fn save(&mut self, save: Save) {
        self.saves.push(save);
    }

    pub(super) fn working_directory(&self) -> &[u8] {
        self.root.as_ref().map_or(b"", |(_, working)| working)
    }

    pub(super) fn download_directory(&self) -> bool {
        self.directory.is_some()
    }

    fn read_file(&mut self, path: Box<[u8]>) {
        let name: Box<[u8]> = path.rsplit(|&byte| byte == b'/').next().unwrap_or_default().into();
        if !name.is_empty()
            && let Some((root, working)) = &self.root
            && let Some(path) = beneath(path, working)
        {
            self.request(
                Phase::Reading { name },
                Request::Load { owner: OWNER, root: *root, path, max: FILE_BYTES, no_follow: false },
            );
        } else {
            self.phase = Phase::FinishedRead(Given::Unread { name });
        }
    }

    fn write_file(&mut self, Save { task, number, name, bytes }: Save) {
        let why: &[u8] =
            if name.is_empty() || &*name == b"." || &*name == b".." || name.contains(&b'/') || name.contains(&0) {
                b"download name must be one path part"
            } else if let Some(directory) = &self.directory
                && !directory.is_empty()
                && let Some((root, working)) = &self.root
            {
                let path = join(directory, &name);
                if let Some(relative) = beneath(path.clone(), working) {
                    self.request(
                        Phase::Writing { task, number, path },
                        Request::Store {
                            owner: OWNER,
                            root: *root,
                            path: relative,
                            bytes,
                            expected: Expect::Absent,
                            no_follow: true,
                        },
                    );
                    return;
                }
                b"cannot resolve the download directory"
            } else {
                b"cannot open the download directory"
            };
        self.phase = Phase::FinishedWrite { task, number, written: Err(why.into()) };
    }

    pub(super) fn complete(&mut self, now: Time, complete: Complete) {
        self.env.now = now;
        step::up(&mut self.io, &self.env, complete, &mut self.events, &mut self.submissions);
    }

    fn request(&mut self, phase: Phase, request: Request) {
        self.phase = phase;
        step::down(&mut self.io, &self.env, request, &mut self.events, &mut self.submissions);
    }

    fn event(&mut self, event: Event) {
        match core::mem::replace(&mut self.phase, Phase::Ready) {
            Phase::Reading { name } => {
                let file = if let Event::Loaded { bytes, .. } = event {
                    Given::Whole { name, bytes }
                } else if let Event::TooLarge { size, .. } = event {
                    Given::Past { name, size }
                } else {
                    Given::Unread { name }
                };
                self.phase = Phase::FinishedRead(file);
            }
            Phase::Writing { task, number, path } => {
                let written = if let Event::Stored { .. } = event {
                    Ok(path)
                } else if let Event::Conflict { .. } = event {
                    Err(b"a file with that name already exists".as_slice().into())
                } else if let Event::Failed { error, committed, .. } = event {
                    if committed {
                        Err(concat(&[
                            b"file written at ",
                            &path,
                            format!(" but could not be synced: {error:?}").as_bytes(),
                        ]))
                    } else {
                        Err(format!("could not write the download: {error:?}").into_bytes().into())
                    }
                } else if let Event::Cancelled { .. } = event {
                    Err(b"the write was cancelled".as_slice().into())
                } else {
                    unreachable!("store completes with a write, conflict, failure or cancellation")
                };
                self.phase = Phase::FinishedWrite { task, number, written };
            }
            Phase::ClosingRoot => {}
            Phase::Ready | Phase::FinishedRead(_) | Phase::FinishedWrite { .. } => {
                unreachable!("a chat file operation in flight")
            }
        }
    }

    pub(super) fn progress(&mut self, now: Time, closing: bool) {
        self.env.now = now;
        if self.io.is_due(now) {
            step::expire(&mut self.io, &self.env, &mut self.submissions);
        }
        while let Some(event) = self.events.pop() {
            self.event(event);
        }
        if self.io.takes() && matches!(self.phase, Phase::Ready) {
            if let Some(save) = self.saves.pop() {
                self.write_file(save);
            } else if let Some(path) = self.read.take() {
                self.read_file(path);
            } else if closing && let Some((file, _)) = self.root.take() {
                self.request(Phase::ClosingRoot, Request::Close { owner: OWNER, file });
            }
        }
    }

    pub(super) fn result(&mut self) -> Option<Report> {
        if !self.has_result() {
            return None;
        }
        match core::mem::replace(&mut self.phase, Phase::Ready) {
            Phase::FinishedRead(file) => Some(Report::Read(file)),
            Phase::FinishedWrite { task, number, written } => Some(Report::Written { task, number, written }),
            Phase::Ready | Phase::Reading { .. } | Phase::Writing { .. } | Phase::ClosingRoot => {
                unreachable!("a finished chat file operation")
            }
        }
    }

    pub(super) fn pending(&self, now: Time) -> bool {
        !self.events.is_empty()
            || !self.submissions.is_empty()
            || self.has_result()
            || (self.io.takes()
                && matches!(self.phase, Phase::Ready)
                && (self.read.is_some() || !self.saves.is_empty()))
            || self.io.is_due(now)
    }

    fn has_result(&self) -> bool {
        self.io.takes() && matches!(self.phase, Phase::FinishedRead(_) | Phase::FinishedWrite { .. })
    }

    pub(super) fn deadline(&self) -> Option<Time> {
        self.io.next_deadline()
    }

    pub(super) fn effects_done(&self) -> bool {
        self.read.is_none() && self.saves.is_empty() && matches!(self.phase, Phase::Ready | Phase::ClosingRoot)
    }

    pub(super) fn closed(&self) -> bool {
        self.root.is_none()
            && self.effects_done()
            && matches!(self.phase, Phase::Ready)
            && self.io.takes()
            && self.submissions.is_empty()
    }
}

fn join(directory: &[u8], name: &[u8]) -> Box<[u8]> {
    if directory.ends_with(b"/") { concat(&[directory, name]) } else { concat(&[directory, b"/", name]) }
}

fn beneath(path: Box<[u8]>, working: &[u8]) -> Option<Box<[u8]>> {
    if path.starts_with(b"/") {
        let start = path.iter().position(|&byte| byte != b'/')?;
        return Some(path.get(start..)?.into());
    }
    let working = working.strip_prefix(b"/")?;
    if working.is_empty() { Some(path) } else { Some(concat(&[working, b"/", &path])) }
}
