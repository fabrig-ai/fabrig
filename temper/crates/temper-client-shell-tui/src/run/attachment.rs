//! A composer's file read (temper/docs/design/client/tui/host.md, 1, Given).
use skein_io::{
    file::{Event, Request},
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
    Finished(Given),
    ClosingRoot,
}

pub(super) struct Attachment {
    io: FileIo,
    env: Env<Limits>,
    root: Option<(Token, Box<[u8]>)>,
    phase: Phase,
    events: Queue<Event>,
    pub(super) submissions: Queue<Submit>,
}

impl Attachment {
    pub(super) fn new(root: Option<AttachmentRoot>) -> Self {
        let limits = Limits { files: 1, read: CHUNK, entries: 1, whole: FILE_BYTES, timeout: Duration::from_secs(30) };
        let mut io = FileIo::with_limits(&limits);
        let root = root.map(|root| {
            let file = io.adopt_root(root.root).expect("attachment root room");
            (file, root.working)
        });
        Self {
            io,
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            root,
            phase: Phase::Ready,
            events: Queue::uncapped(),
            submissions: Queue::with_capacity(OPERATIONS),
        }
    }

    pub(super) fn begin(&mut self, now: Time, path: Box<[u8]>) {
        assert!(matches!(self.phase, Phase::Ready), "one attachment read at a time");
        self.env.now = now;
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
            self.phase = Phase::Finished(Given::Unread { name });
        }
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
                self.phase = Phase::Finished(file);
            }
            Phase::ClosingRoot => {}
            Phase::Ready | Phase::Finished(_) => unreachable!("an attachment operation in flight"),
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
        if closing
            && self.io.takes()
            && matches!(self.phase, Phase::Ready)
            && let Some((file, _)) = self.root.take()
        {
            self.request(Phase::ClosingRoot, Request::Close { owner: OWNER, file });
        }
    }

    pub(super) fn result(&mut self) -> Option<Given> {
        if self.has_result()
            && let Phase::Finished(file) = core::mem::replace(&mut self.phase, Phase::Ready)
        {
            return Some(file);
        }
        None
    }

    pub(super) fn pending(&self, now: Time) -> bool {
        !self.events.is_empty() || !self.submissions.is_empty() || self.has_result() || self.io.is_due(now)
    }

    fn has_result(&self) -> bool {
        self.io.takes() && matches!(self.phase, Phase::Finished(_))
    }

    pub(super) fn deadline(&self) -> Option<Time> {
        self.io.next_deadline()
    }

    pub(super) fn read_done(&self) -> bool {
        matches!(self.phase, Phase::Ready | Phase::ClosingRoot)
    }

    pub(super) fn closed(&self) -> bool {
        self.root.is_none() && matches!(self.phase, Phase::Ready) && self.io.takes() && self.submissions.is_empty()
    }
}

fn beneath(path: Box<[u8]>, working: &[u8]) -> Option<Box<[u8]>> {
    if path.starts_with(b"/") {
        let start = path.iter().position(|&byte| byte != b'/')?;
        return Some(path.get(start..)?.into());
    }
    let working = working.strip_prefix(b"/")?;
    if working.is_empty() { Some(path) } else { Some(concat(&[working, b"/", &path])) }
}
