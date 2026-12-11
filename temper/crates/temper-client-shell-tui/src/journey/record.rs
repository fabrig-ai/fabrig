//! Keep the host's seam (temper/docs/design/client/tui/journeys.md, 3.1–3.4).
use super::{FileRead, Line, Sent, Streamed};
use crate::{
    host::{Duties, Host, Report, Settings, Start},
    limits,
};
use jig_client::{Event, Request};
use skein_lib::{Secret, Time, Wall};
use skein_ui_screen::{Rgb, Size};
use skein_ui_screen_terminal::Key;
use temper_client_domain::Given;
use temper_client_tui::{Note, Origin, Scheme};

/// The start's facts, in the file's order.
#[expect(
    clippy::struct_excessive_bools,
    reason = "recording keeps the seam's independent terminal capability, local, box, front and setup facts"
)]
pub struct Facts {
    pub seed: u64,
    pub now: Time,
    pub wall: Wall,
    pub size: Size,
    pub scheme: Option<Scheme>,
    pub background: Option<Rgb>,
    pub plain: bool,
    pub version: Box<[u8]>,
    pub address: Origin,
    pub local: bool,
    pub download_directory: bool,
    pub working: Box<[u8]>,
    pub front: bool,
    pub set_up: bool,
    pub box_log: Box<[u8]>,
    pub site: Box<[u8]>,
    pub boxed: bool,
    pub note: Option<Note>,
    pub project: Option<u32>,
    pub kept: Vec<jig_client::Record>,
    pub credential: Option<Secret>,
}
impl Facts {
    /// Make the host as `Run::new` does, leaving Start to its first turn.
    #[must_use]
    pub fn start(&self) -> (Host, Report) {
        let (limits, words) = limits::checked_tui();
        let host = Host::with_checked_words(
            &Settings { limits, download_directory: self.download_directory },
            words,
            self.seed,
            self.now,
            self.wall,
        );
        let report = Report::Start(Start {
            size: self.size,
            scheme: self.scheme,
            background: self.background,
            plain: self.plain,
            version: self.version.clone(),
            boxed: self.boxed,
            address: self.address.clone(),
            local: self.local,
            note: self.note,
            project: self.project,
            front: self.front,
            set_up: self.set_up,
            box_log: self.box_log.clone(),
            site: self.site.clone(),
            kept: self.kept.clone(),
            credential: self.credential.clone(),
            working: self.working.clone(),
        });
        (host, report)
    }
}

/// The view's event before giving the host its key, in compact Debug form.
#[must_use]
pub fn event(host: &Host, key: &Key) -> Option<Box<[u8]>> {
    host.event_of(key).map(|event| format!("{event:?}").into_bytes().into())
}

pub struct Recorder {
    file: Vec<u8>,
    front_header: Option<(std::ops::Range<usize>, std::ops::Range<usize>)>,
    turn: Option<(Time, Wall)>,
    kept: bool,
}
impl Recorder {
    #[must_use]
    pub fn new(facts: &Facts) -> Self {
        let mut this = Self { file: Vec::new(), front_header: None, turn: None, kept: false };
        for line in [
            Line::Journey { version: 4 },
            Line::Seed(facts.seed),
            Line::Clocks { now: facts.now, wall: facts.wall },
            Line::Screen { size: facts.size, scheme: facts.scheme },
        ] {
            this.keep(&line);
        }
        if let Some(background) = facts.background {
            this.keep(&Line::Background(background));
        }
        if facts.plain {
            this.keep(&Line::Plain);
        }
        if !facts.version.is_empty() {
            this.keep(&Line::Version(facts.version.clone()));
        }
        let address_at = this.file.len();
        this.keep(&Line::Address(facts.address.print()));
        let address = address_at..this.file.len();
        if facts.local {
            this.keep(&Line::Local);
        }
        if facts.download_directory {
            this.keep(&Line::DownloadDirectory);
        }
        if !facts.working.is_empty() {
            this.keep(&Line::WorkingDirectory(facts.working.clone()));
        }
        if facts.boxed {
            this.keep(&Line::Box);
        }
        if facts.front {
            this.keep(&Line::Front);
        }
        if facts.set_up {
            this.keep(&Line::SetUp);
        }
        if !facts.box_log.is_empty() {
            this.keep(&Line::BoxLog(facts.box_log.clone()));
        }
        if facts.front && !facts.site.is_empty() {
            this.keep(&Line::Site(facts.site.clone()));
        }
        let files_at = this.file.len();
        write_origin_files(&mut this.file, &facts.kept, facts.credential.as_ref(), facts.note, facts.project);
        if facts.front {
            this.front_header = Some((address, files_at..this.file.len()));
        }
        this
    }

    // The preview does not consume these facts. Replay takes them at the first found link,
    // just as the live front does. They still occupy the same places in the header.
    pub(crate) fn front_files(&mut self, files: &crate::host::OriginFiles) {
        let (address_at, files_at) = self.front_header.take().expect("one front handoff");
        let mut bytes = Vec::new();
        write_origin_files(&mut bytes, &files.kept, files.credential.as_ref(), files.note, files.project);
        drop(self.file.splice(files_at, bytes));
        let mut bytes = Vec::new();
        Line::Address(files.address.print()).write(&mut bytes);
        drop(self.file.splice(address_at, bytes));
    }

    pub fn turn(&mut self, now: Time, wall: Wall) {
        assert!(!self.kept, "a kept turn ends with its deadline");
        self.turn = Some((now, wall));
    }

    pub fn report(&mut self, host: &mut Host, report: Report) -> Duties {
        let line = match &report {
            Report::Lent { number, exit } => Line::Lent { number: *number, exit: *exit },
            Report::Front(line) => Line::BoxLine(line.print()),
            Report::Stage(stage) => Line::BoxStage(stage.print()),
            Report::Handshake { failed } => Line::Handshake(*failed),
            Report::Listening { port } => Line::Listening(*port),
            Report::Returned(returned) => Line::Returned(returned.clone()),
            Report::Local { link } => Line::Found(link.as_ref().map(|link| link.expose().into())),
            Report::Read(file) => match file {
                Given::Whole { name, bytes } => {
                    Line::FileRead { name: name.clone(), contents: FileRead::Whole(bytes.clone()) }
                }
                Given::Past { name, size } => Line::FileRead { name: name.clone(), contents: FileRead::Past(*size) },
                Given::Unread { name } => Line::FileRead { name: name.clone(), contents: FileRead::Unread },
            },
            Report::Written { task, number, written } => {
                Line::FileWritten { task: *task, number: *number, written: written.clone() }
            }
            Report::Start(_) => Line::Start,
            Report::Due => Line::Due,
            Report::Wake => Line::Wake,
            Report::Key(key) => {
                let event = super::event(host, key);
                if host.event_of(key).is_some_and(|event| !matches!(event, temper_client_tui::Event::Typed { .. })) {
                    self.mark(host);
                }
                Line::Key { key: key.clone(), event }
            }
            Report::Resize(size) => Line::Resize(*size),
            Report::Heard(event) => heard(event),
            Report::Kept { written } => Line::Kept { written: *written },
            Report::Opened { opened } => Line::Opened { opened: *opened },
        };
        self.keep(&line);
        let duties = host.report(report);
        for line in asked(&duties) {
            self.keep(&line);
        }
        duties
    }

    pub fn deadline(&mut self, deadline: Option<Time>) {
        if self.kept {
            Line::Deadline(deadline).write(&mut self.file);
            self.kept = false;
        }
        self.turn = None;
    }

    pub fn mark(&mut self, host: &mut Host) {
        self.keep(&Line::Mark(Some(host.frame().print())));
    }

    #[must_use]
    pub fn save(&self, host: &mut Host) -> Box<[u8]> {
        let mut file = self.file.clone();
        Line::End(Some(host.frame().print())).write(&mut file);
        file.into()
    }

    fn keep(&mut self, line: &Line) {
        if let Some((now, wall)) = self.turn.take() {
            Line::Turn { now, wall }.write(&mut self.file);
            self.kept = true;
        }
        line.write(&mut self.file);
    }
}

fn write_origin_files(
    out: &mut Vec<u8>,
    kept: &[jig_client::Record],
    credential: Option<&Secret>,
    note: Option<Note>,
    project: Option<u32>,
) {
    for record in kept {
        Line::Stored { key: record.key.clone(), bytes: record.bytes.clone() }.write(out);
    }
    if let Some(credential) = credential {
        Line::Credential(credential.expose().into()).write(out);
    }
    if let Some(note) = note {
        Line::Noted(note).write(out);
    }
    if let Some(project) = project {
        Line::Project(project).write(out);
    }
}

fn heard(event: &Event) -> Line {
    match event {
        Event::Part { exchange, message } => Line::Part { exchange: exchange.raw(), bytes: message.clone() },
        Event::Done { exchange } => Line::Done(exchange.raw()),
        Event::Reply { exchange, message } => Line::Reply { exchange: exchange.raw(), bytes: message.clone() },
        Event::Lost { exchange } => Line::Unanswered(exchange.raw()),
        Event::StreamGone => Line::Gone,
        Event::Stored => Line::Saved,
        Event::NotStored => Line::Unsaved,
        Event::Streamed { message } => Line::Streamed(match message {
            jig_client::Streamed::Record(bytes) => Streamed::Record(bytes.clone()),
            jig_client::Streamed::Heartbeat => Streamed::Heartbeat,
            jig_client::Streamed::Full(full) => {
                Streamed::Full { transport: full.bound == jig_client::StreamBound::Transport, size: full.size }
            }
            jig_client::Streamed::SignedOut => Streamed::SignedOut,
        }),
        Event::Start { .. }
        | Event::StartUnlinked { .. }
        | Event::SignIn { .. }
        | Event::SignOut
        | Event::Authorize { .. }
        | Event::AskLink
        | Event::AskApproval { .. }
        | Event::ReadApproval { .. }
        | Event::DecideApproval { .. }
        | Event::ApprovalAnswer { .. }
        | Event::SignOutLost
        | Event::Watch { .. }
        | Event::Unwatch { .. }
        | Event::Read { .. }
        | Event::Send { .. }
        | Event::Carry { .. }
        | Event::StreamLetGo
        | Event::StreamResume
        | Event::Up { .. } => {
            panic!("a report outside the native shell's seam")
        }
    }
}

pub(super) fn asked(duties: &Duties) -> Vec<Line> {
    let mut lines = Vec::new();
    for request in &duties.asked {
        match request {
            Request::Exchange { exchange, credential, message } => lines.push(Line::Send {
                exchange: exchange.raw(),
                message: Sent::of(message),
                credential: credential.as_ref().map(|secret| secret.expose().into()),
            }),
            Request::OpenStream { credential, replaces, .. } => {
                let credential = credential.as_ref().map(|secret| secret.expose().into());
                lines.push(match replaces {
                    Some(stream) => Line::Replacing { credential, stream: Box::from(*stream) },
                    None => Line::Stream(credential),
                });
            }
            Request::CloseStream => lines.push(Line::Unstream),
            Request::Save { records } => {
                for record in records {
                    lines.push(Line::Save { key: record.key.clone(), bytes: record.bytes.clone() });
                }
            }
            Request::Erase { records } => {
                for key in records {
                    lines.push(Line::Erase(key.clone()));
                }
            }
            Request::Told { .. }
            | Request::Authorized(_)
            | Request::AskedLink(_)
            | Request::Approval(_)
            | Request::ServiceCredential { .. } => {
                panic!("a duty outside the native shell's seam")
            }
        }
    }
    if let Some(credential) = &duties.keep {
        lines.push(Line::Keep(credential.as_ref().map(|secret| secret.expose().into())));
    }
    if let Some(note) = duties.note {
        lines.push(Line::Note(note));
    }
    if let Some(address) = &duties.address {
        lines.push(Line::Signed(address.print()));
    }
    if let Some(project) = duties.visited {
        lines.push(Line::Visited(project));
    }
    if duties.local {
        lines.push(Line::Read);
    }
    if let Some(path) = &duties.read {
        lines.push(Line::ReadFile(path.clone()));
    }
    if let Some(save) = &duties.save {
        lines.push(Line::WriteFile {
            task: save.task,
            number: save.number,
            name: save.name.clone(),
            bytes: save.bytes.clone(),
        });
    }
    if let Some(address) = &duties.open {
        lines.push(Line::Browse(address.clone()));
    }
    if duties.listen {
        lines.push(Line::Listen);
    }
    if duties.unlisten {
        lines.push(Line::Unlisten);
    }
    if let Some(answer) = &duties.answer {
        lines.push(Line::Answer(answer.clone()));
    }
    if let Some(stop) = duties.stop {
        lines.push(match stop {
            crate::host::Stop::First => Line::StopBox,
            crate::host::Stop::Second => Line::StopBoxAgain,
        });
    }
    if let Some(lend) = &duties.lend {
        lines.push(Line::Lend { number: lend.number, name: lend.name.clone() });
    }
    if duties.unlend {
        lines.push(Line::Unlend);
    }
    if duties.close {
        lines.push(Line::Quit);
    }
    lines
}

pub(super) fn is_ask(line: &Line) -> bool {
    duty_order(line).is_some()
}

pub(super) fn duty_order(line: &Line) -> Option<u8> {
    match line {
        Line::Send { .. }
        | Line::Stream(_)
        | Line::Replacing { .. }
        | Line::Unstream
        | Line::Save { .. }
        | Line::Erase(_) => Some(0),
        Line::Keep(_) => Some(1),
        Line::Note(_) => Some(2),
        Line::Signed(_) => Some(3),
        Line::Visited(_) => Some(4),
        Line::Read | Line::ReadFile(_) | Line::WriteFile { .. } => Some(5),
        Line::Browse(_) => Some(6),
        Line::Listen => Some(7),
        Line::Unlisten => Some(8),
        Line::Answer(_) => Some(9),
        Line::StopBox | Line::StopBoxAgain => Some(10),
        Line::Lend { .. } => Some(11),
        Line::Unlend => Some(12),
        Line::Quit => Some(13),
        Line::Journey { .. }
        | Line::Seed(_)
        | Line::Clocks { .. }
        | Line::Screen { .. }
        | Line::Background(_)
        | Line::Plain
        | Line::Version(_)
        | Line::Box
        | Line::Address(_)
        | Line::Front
        | Line::SetUp
        | Line::BoxLog(_)
        | Line::Site(_)
        | Line::BoxLine(_)
        | Line::BoxStage(_)
        | Line::Lent { .. }
        | Line::Local
        | Line::DownloadDirectory
        | Line::WorkingDirectory(_)
        | Line::Stored { .. }
        | Line::Credential(_)
        | Line::Noted(_)
        | Line::Project(_)
        | Line::Turn { .. }
        | Line::Start
        | Line::Due
        | Line::Key { .. }
        | Line::Resize(_)
        | Line::Reply { .. }
        | Line::Part { .. }
        | Line::Done(_)
        | Line::Unanswered(_)
        | Line::Streamed(_)
        | Line::Gone
        | Line::Wake
        | Line::Saved
        | Line::Unsaved
        | Line::Kept { .. }
        | Line::Opened { .. }
        | Line::Handshake(_)
        | Line::Listening(_)
        | Line::Returned(_)
        | Line::Found(_)
        | Line::FileRead { .. }
        | Line::FileWritten { .. }
        | Line::Deadline(_)
        | Line::Mark(_)
        | Line::End(_) => None,
    }
}

#[cfg(test)]
#[path = "record/tests.rs"]
mod tests;
