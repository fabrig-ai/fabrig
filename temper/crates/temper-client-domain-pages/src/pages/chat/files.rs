//! The chat's composer and file transfers (temper/docs/design/client/pages/chat/files.md, 2, 3 and 5).
mod download;
mod upload;
pub(super) use upload::AfterUpload;

use super::{Chat, Copy, Sending, allowed};
use crate::{Limits, forge::files, pages::Request};
use alloc::boxed::Box;
pub use download::{DownloadBackoff, DownloadFailure, DownloadNotice, DownloadProgress};
use jig_client::{Client, Told, contract as c};
use skein_lib::{Env, List, Queue, len_u64, sha256};
use temper_client_protocol_wire::v1 as w;

pub const COMPOSER_FILES: u32 = 4;
pub const FILE_BYTES: u32 = 1_048_576;

#[derive(Debug)]
pub enum Given {
    Whole { name: Box<[u8]>, bytes: Box<[u8]> },
    Past { name: Box<[u8]>, size: u64 },
    Unread { name: Box<[u8]> },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Saved {
    Handed,
    Written { path: Box<[u8]> },
    Failed { why: Box<[u8]> },
}

#[derive(Debug, PartialEq, Eq)]
pub enum AttachmentNotice {
    /// A name the engine would refuse, with the words of [`files::NAME_RULE`].
    Name {
        name: Box<[u8]>,
    },
    Past {
        name: Box<[u8]>,
        size: u64,
    },
    Unread {
        name: Box<[u8]>,
    },
    Full {
        name: Box<[u8]>,
    },
    More {
        count: u32,
    },
    NotSent {
        name: Box<[u8]>,
        why: Box<[u8]>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachmentState {
    Standing,
    Sending { received: u32 },
    Admitted { number: u64 },
}

#[derive(Debug)]
pub struct Attachment {
    name: Box<[u8]>,
    size: u32,
    state: AttachmentState,
    bytes: Box<[u8]>,
    sha256: [u8; 32],
}

impl Attachment {
    #[must_use]
    pub fn name(&self) -> &[u8] {
        &self.name
    }

    #[must_use]
    pub const fn size(&self) -> u32 {
        self.size
    }

    #[must_use]
    pub const fn state(&self) -> AttachmentState {
        self.state
    }
}

#[derive(Debug)]
pub(super) struct Files {
    attached: List<Attachment>,
    notice: List<AttachmentNotice>,
    upload: Option<upload::Upload>,
    pub(super) download: download::Download,
    // Some even if nothing was waiting, so a later copy answer cannot rewrite it.
    never_reached: Option<List<Box<[u8]>>>,
}

impl Files {
    pub(super) fn new() -> Self {
        Self {
            attached: List::with_capacity(COMPOSER_FILES),
            notice: List::uncapped(),
            upload: None,
            download: download::Download::new(),
            never_reached: None,
        }
    }

    pub(super) fn remember_never_reached(&mut self, held: Option<&w::CopyAnswer>) {
        if self.never_reached.is_some() {
            return;
        }
        let mut waiting = List::uncapped();
        if let Some(copy) = held {
            for file in &copy.sent_files {
                match file.state {
                    w::SentFileState::Incoming(_) | w::SentFileState::Waiting => {
                        waiting.push(file.name.clone()).expect("one name per sent file");
                    }
                    w::SentFileState::Sent(_) => {}
                }
            }
        }
        self.never_reached = Some(waiting);
    }

    fn given(&mut self, files: List<Given>, more: u32) {
        self.notice.clear();
        let first = match &self.upload {
            Some(upload) => upload.count(),
            None => 0,
        };
        for file in files.into_boxed() {
            match file {
                Given::Whole { name, .. } | Given::Past { name, .. } | Given::Unread { name }
                    if !files::named(&name) =>
                {
                    self.say(AttachmentNotice::Name { name });
                }
                Given::Whole { name, bytes } => self.attach(first, name, bytes),
                Given::Past { name, size } => self.say(AttachmentNotice::Past { name, size }),
                Given::Unread { name } => self.say(AttachmentNotice::Unread { name }),
            }
        }
        if more != 0 {
            self.say(AttachmentNotice::More { count: more });
        }
    }

    fn attach(&mut self, first: u32, name: Box<[u8]>, bytes: Box<[u8]>) {
        let size = len_u64(bytes.len());
        if size > u64::from(FILE_BYTES) {
            self.say(AttachmentNotice::Past { name, size });
            return;
        }
        let index = attachment_index(&self.attached, first, &name);
        if index.is_none() && self.attached.room() == 0 {
            self.say(AttachmentNotice::Full { name });
            return;
        }
        let file = Attachment {
            name,
            size: u32::try_from(size).expect("attachment byte bound checked"),
            state: AttachmentState::Standing,
            sha256: sha256::digest(&bytes),
            bytes,
        };
        if let Some(index) = index {
            *self.attached.get_mut(index).expect("attached file at index") = file;
        } else {
            self.attached.push(file).expect("room for the attachment checked");
        }
    }

    fn say(&mut self, notice: AttachmentNotice) {
        self.notice.push(notice).expect("one notice per result");
    }

    fn sent(&mut self) {
        let attached = core::mem::replace(&mut self.attached, List::with_capacity(COMPOSER_FILES));
        for mut file in attached.into_boxed() {
            match file.state {
                AttachmentState::Admitted { .. } => continue,
                AttachmentState::Standing | AttachmentState::Sending { .. } => {}
            }
            file.state = AttachmentState::Standing;
            if let Some(index) = attachment_index(&self.attached, 0, &file.name) {
                // A fresh attachment of a name in flight supersedes what was left after the send.
                *self.attached.get_mut(index).expect("attached file at index") = file;
            } else {
                self.attached.push(file).expect("only retained attachments");
            }
        }
    }
}

impl Chat {
    /// Whether this open chat's composer can take files.
    #[must_use]
    pub fn takes_files(&self, client: &Client) -> bool {
        let Copy::Held(_) = self.copy() else { return false };
        let Some(task) = self.task(client) else { return false };
        self.talking.is_none() && !chat_closing(task) && allowed(task, c::ActKind::Message)
    }

    #[must_use]
    pub fn attachments(&self) -> &[Attachment] {
        self.files.attached.as_slice()
    }

    #[must_use]
    pub const fn sending_files(&self) -> bool {
        self.files.upload.is_some()
    }

    /// Notices from the latest file input or send, in order.
    #[must_use]
    pub fn attachment_notices(&self) -> &[AttachmentNotice] {
        self.files.notice.as_slice()
    }

    #[must_use]
    pub fn download_in_flight(&self) -> Option<DownloadProgress> {
        self.files.download.progress()
    }

    /// The listed name while a verified download is being read or written.
    #[must_use]
    pub fn download_name(&self) -> Option<&[u8]> {
        self.files.download.name()
    }

    #[must_use]
    pub fn download_notice(&self) -> Option<&DownloadNotice> {
        self.files.download.notice()
    }

    #[must_use]
    pub fn never_reached(&self) -> &[Box<[u8]>] {
        match &self.files.never_reached {
            Some(names) => names.as_slice(),
            None => &[],
        }
    }

    pub(in crate::pages) fn given_files(&mut self, client: &Client, files: List<Given>, more: u32) -> bool {
        if !self.takes_files(client) {
            return false;
        }
        self.files.given(files, more);
        true
    }

    pub(super) fn pick_files(&self, client: &Client, out: &mut Queue<Request>) {
        if self.takes_files(client) {
            out.push(Request::Pick { files: COMPOSER_FILES, bytes: FILE_BYTES });
        }
    }

    pub(super) fn detach_file(&mut self, client: &Client, name: &[u8]) {
        if self.sending_files() || !self.takes_files(client) {
            return;
        }
        let attached = core::mem::replace(&mut self.files.attached, List::with_capacity(COMPOSER_FILES));
        for file in attached.into_boxed() {
            if file.name.as_ref() != name {
                self.files.attached.push(file).expect("only retained attachments");
            }
        }
    }

    pub(super) fn observe_file_close(&mut self, client: &Client) {
        if let Some(task) = self.task(client)
            && chat_closing(task)
        {
            self.remember_never_reached();
        }
    }

    pub(super) fn remember_never_reached(&mut self) {
        let held = match &self.copy {
            Some(copy) => copy.held(),
            None => None,
        };
        self.files.remember_never_reached(held);
    }
    pub(in crate::pages) fn files_told(
        &mut self,
        env: &Env<Limits>,
        client: &Client,
        told: &Told,
        serial: &mut u64,
        out: &mut Queue<Request>,
    ) -> bool {
        if let Told::Answered { key, outcome } = told
            && let Some(upload) = &self.files.upload
            && upload.key() == *key
        {
            self.upload_answer(env, client, outcome, serial, out);
            return true;
        }
        if let Told::Page { handle, page } = told
            && self.files.download.waits_for(*handle)
        {
            self.files.download.page(self.task, env, page, out);
            return true;
        }
        false
    }

    pub(super) fn download_file(&mut self, number: u64, out: &mut Queue<Request>) {
        let Some(copy) = &self.copy else { return };
        let Some(held) = copy.held() else { return };
        for file in &held.handed_files {
            if file.number == number {
                self.files.download.start(self.task, file, &mut self.next, out);
                return;
            }
        }
    }

    pub(in crate::pages) fn file_saved(&mut self, number: u64, saved: Saved) -> bool {
        self.files.download.saved(number, saved)
    }
}

fn attachment_index(files: &List<Attachment>, first: u32, name: &[u8]) -> Option<u32> {
    for index in first..files.len() {
        let file = files.get(index).expect("attachment index in range");
        if file.name.as_ref() == name {
            return Some(index);
        }
    }
    None
}

fn chat_closing(task: &c::Task) -> bool {
    task.result.is_some()
        || super::super::chats::ended(&task.chip)
        || match task.chip.details.phase {
            c::ChipPhase::Closing(_) => true,
            c::ChipPhase::Waiting { .. }
            | c::ChipPhase::Active(_)
            | c::ChipPhase::Person { .. }
            | c::ChipPhase::Held { .. }
            | c::ChipPhase::Ended => false,
        }
}
