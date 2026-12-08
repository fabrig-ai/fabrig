//! The terminal's local file interactions (temper/docs/design/client/tui/host.md, 1, A chat's files).
use super::{Command, Duties, Event, Focus, Given, Host, Key, List, Told, command, tui};
use tui::{FileInput, PathPhase};

#[derive(Default)]
pub(super) struct Files {
    session: Option<Session>,
    // The run answers exactly one Read. Esc abandons the session, not this slot.
    pending: bool,
    restore: Option<(jig_client::Handle, u32)>,
}

struct Session {
    document: jig_client::Handle,
    caret: u32,
    deleted: Box<[u8]>,
}

impl Host {
    pub(super) fn file_menu(&mut self) {
        if let Some(document) = self.menu_chat() {
            self.begin_file_input(document);
            self.tell(Told::FileInput { input: Some(FileInput::Commands) });
        }
    }

    pub(super) fn file_menu_key(&self, key: &Key) -> Option<tui::Event> {
        if *key == Key::Alt('/') && !self.view.waiting_focused() && self.menu_chat().is_some() {
            Some(tui::Event::FileCommands)
        } else {
            None
        }
    }

    pub(super) fn typed_file_command(&mut self, duties: &mut Duties) -> bool {
        let value = self.words();
        if value == tui::Own::Files.name() || value.starts_with(b"/files ") {
            self.consume_file_command();
            self.choose_downloads();
            return true;
        }
        let path = if value == tui::Own::Send.name() {
            b"".as_slice()
        } else if let Some(path) = value.strip_prefix(b"/send ") {
            path
        } else {
            return false;
        };
        if self.file_chat().is_none() {
            self.consume_file_command();
            self.notice(tui::Notice::FileUnavailable);
            return true;
        }
        // Do not turn a message paste placeholder into a filesystem path.
        if !self.state().pastes().is_empty() {
            self.consume_file_command();
            self.file_path(Box::default());
            return true;
        }
        if path.len() > skein_lib::usize_of(tui::limits::FILE_PATH_BYTES) || self.beyond() != 0 {
            self.notice(tui::Notice::FilePathTooLong);
            return true;
        }
        let path: Box<[u8]> = path.into();
        self.consume_file_command();
        let read = !path.is_empty();
        self.file_path(path);
        if read {
            self.submit_file_path(duties);
        }
        true
    }

    pub(super) fn choose_send_file(&mut self) {
        // From the slash menu the command token is in the box. From Alt-/
        // it was never put there, even if the draft itself starts with a slash.
        if self.files.session.is_none() {
            self.pressed(tui::Own::Send.name());
        }
        self.file_path(Box::default());
    }

    pub(super) fn choose_downloads(&mut self) {
        let Some(document) = self.download_chat() else {
            self.notice(tui::Notice::DownloadsUnavailable);
            return;
        };
        if self.files.session.is_none() {
            self.pressed(tui::Own::Files.name());
        }
        self.begin_file_input(document);
        self.tell(Told::FileInput { input: Some(FileInput::Downloads { selected: None }) });
    }

    pub(super) fn select_download(&mut self, number: u64) {
        self.tell(Told::FileInput { input: Some(FileInput::Downloads { selected: Some(number) }) });
    }

    fn consume_file_command(&mut self) {
        self.composer_words(Box::default());
        self.tell(Told::ReplacedBox);
    }

    fn file_path(&mut self, value: Box<[u8]>) {
        let Some(document) = self.file_chat() else {
            self.notice(tui::Notice::FileUnavailable);
            return;
        };
        self.begin_file_input(document);
        self.set_file_path(value, PathPhase::Editing);
        self.tell(Told::ReplacedBox);
    }

    fn set_file_path(&mut self, value: Box<[u8]>, phase: PathPhase) {
        self.tell(Told::FileInput { input: Some(FileInput::Path { value, phase }) });
    }

    fn file_chat(&self) -> Option<jig_client::Handle> {
        if self.closed || self.stopping || !tui::can_send_file(&self.root, self.state()) {
            return None;
        }
        Some(self.root.pages().chat()?.document)
    }

    fn download_chat(&self) -> Option<jig_client::Handle> {
        if self.closed || self.stopping || !tui::can_save_file(&self.root, self.state()) {
            return None;
        }
        Some(self.root.pages().chat()?.document)
    }

    fn menu_chat(&self) -> Option<jig_client::Handle> {
        self.file_chat().or_else(|| self.download_chat())
    }

    fn begin_file_input(&mut self, document: jig_client::Handle) {
        if self.files.session.is_none() {
            let end = u32::try_from(self.words().len()).expect("box text fits");
            let caret = if self.focus.node.is_some() && self.focus.node == self.view.box_node() {
                self.focus.caret.min(end)
            } else {
                end
            };
            self.files.session = Some(Session { document, caret, deleted: Box::default() });
            self.focus.active = None;
        }
    }

    pub(super) fn dismiss_file_input(&mut self) {
        if let Some(session) = self.files.session.take() {
            self.tell(Told::FileInput { input: None });
            self.focus.active = None;
            self.files.restore = Some((session.document, session.caret));
        }
    }

    pub(super) fn sync_file_input(&mut self) {
        let Some(session) = &self.files.session else { return };
        let input = self.state().file_input().expect("file sessions have an input");
        let document = match input {
            FileInput::Commands => self.menu_chat(),
            FileInput::Path { .. } => self.file_chat(),
            FileInput::Downloads { .. } => self.download_chat(),
        };
        if Some(session.document) != document {
            self.dismiss_file_input();
        } else if let FileInput::Downloads { selected: None } = input
            && let Some(chat) = self.root.pages().chat()
            && let super::root::pages::chat::Copy::Held(copy) = chat.copy()
            && let Some(file) = copy.handed_files.get(0)
        {
            self.select_download(file.number);
        }
    }

    pub(super) fn restore_file_caret(&mut self) {
        if let Some((document, caret)) = self.files.restore.take()
            && self.root.pages().chat().is_some_and(|chat| chat.document == document)
            && let Some(node) = self.view.box_node()
        {
            if let Some(request) = self.view.tree().find(node).and_then(|node| node.focus) {
                self.focus.honoured = self.focus.honoured.max(request);
            }
            self.focus.node = Some(node);
            self.focus.caret = caret.min(u32::try_from(self.words().len()).expect("box text fits"));
        }
    }

    fn submit_file_path(&mut self, duties: &mut Duties) {
        let Some(FileInput::Path { value, phase }) = self.state().file_input() else { return };
        if value.is_empty() || self.files.pending || *phase == PathPhase::Reading {
            return;
        }
        let path = value.clone();
        self.set_file_path(path.clone(), PathPhase::Reading);
        self.files.pending = true;
        duties.read = Some(path);
    }

    pub(super) fn attachment_read(&mut self, file: Given) {
        if !core::mem::take(&mut self.files.pending) {
            return;
        }
        self.sync_file_input();
        let Some(FileInput::Path { value, phase: PathPhase::Reading }) = self.state().file_input() else { return };
        let path = value.clone();
        self.step(Event::Files { files: List::from_boxed(Box::new([file])), more: 0 });
        // Admission can refuse even a successful read (e.g. the name or count).
        if self.root.pages().chat().is_some_and(|chat| !chat.attachment_notices().is_empty()) {
            self.set_file_path(path, PathPhase::Refused);
        } else {
            self.dismiss_file_input();
        }
    }

    pub(super) fn file_key_event(&self, key: &Key) -> Option<tui::Event> {
        let input = self.state().file_input()?;
        let mut focus = self.focus;
        let mut deleted = self.files.session.as_ref()?.deleted.clone();
        match file_key(input, &self.view, key, &mut focus, &mut deleted, &self.bounds) {
            FileKey::Event(event) => Some(event),
            FileKey::Close | FileKey::TooLong | FileKey::None => None,
        }
    }

    pub(super) fn file_key(&mut self, key: &Key, duties: &mut Duties) {
        let state = self.state.as_ref().expect("started TUI");
        let input = state.file_input().expect("the file box takes this key");
        let session = self.files.session.as_mut().expect("the file box has a session");
        match file_key(input, &self.view, key, &mut self.focus, &mut session.deleted, &self.bounds) {
            FileKey::Event(tui::Event::Typed { value }) => self.set_file_path(value, PathPhase::Editing),
            FileKey::Event(tui::Event::Send) => self.submit_file_path(duties),
            FileKey::Event(event) => self.event(event, duties),
            FileKey::Close => {
                self.dismiss_file_input();
                self.quit(duties);
            }
            FileKey::TooLong => self.notice(tui::Notice::FilePathTooLong),
            FileKey::None => {}
        }
    }
}

enum FileKey {
    Event(tui::Event),
    Close,
    TooLong,
    None,
}

fn file_key(
    input: &FileInput,
    view: &tui::View,
    key: &Key,
    focus: &mut Focus,
    deleted: &mut Box<[u8]>,
    bounds: &skein_ui::Limits,
) -> FileKey {
    if *key == Key::Escape {
        return FileKey::Event(tui::Event::DismissFiles);
    }
    if *key == Key::Control(b'c') {
        return FileKey::Close;
    }
    let mut bounds = *bounds;
    match input {
        FileInput::Downloads { .. } => {
            let arrow = if matches!(key, Key::Up | Key::Control(b'p')) {
                tui::Arrow::Up
            } else if matches!(key, Key::Down | Key::Control(b'n')) {
                tui::Arrow::Down
            } else if *key == Key::Enter {
                tui::Arrow::Open
            } else {
                return FileKey::None;
            };
            return match tui::arrow(view, arrow) {
                Some(event) => FileKey::Event(event),
                None => FileKey::None,
            };
        }
        FileInput::Commands => {
            if !matches!(key, Key::Enter | Key::Up | Key::Down | Key::Control(b'p' | b'n')) {
                return FileKey::None;
            }
        }
        FileInput::Path { phase: PathPhase::Reading, .. } => return FileKey::None,
        FileInput::Path { value, phase: PathPhase::Editing | PathPhase::Refused } => {
            if matches!(key, Key::Tab | Key::BackTab | Key::Up | Key::Down | Key::PageUp | Key::PageDown) {
                return FileKey::None;
            }
            let inserted = if let Key::Paste(bytes) = key {
                bytes.len()
            } else if let Key::Char(character) = key {
                character.len_utf8()
            } else if *key == Key::Control(b'y') {
                deleted.len()
            } else if *key == Key::PasteTooLong {
                return FileKey::TooLong;
            } else {
                0
            };
            if value.len().saturating_add(inserted) > skein_lib::usize_of(tui::limits::FILE_PATH_BYTES) {
                return FileKey::TooLong;
            }
            let Some(node) = view.box_node().and_then(|id| view.tree().find(id)) else { return FileKey::None };
            focus.node = Some(node.id);
            let labels = node.text_bytes().saturating_sub(u32::try_from(value.len()).expect("path fits"));
            bounds.text_per_node = labels.saturating_add(tui::limits::FILE_PATH_BYTES).min(bounds.text_per_node);
        }
    }
    if let Command::Act { node, act } = command(key, view.tree(), focus, deleted, &bounds)
        && let Some(event) = tui::event(view, node, act)
    {
        return FileKey::Event(event);
    }
    FileKey::None
}
