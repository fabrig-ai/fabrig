//! The composer's ordered upload (temper/docs/design/client/pages/chat/files.md, 2.2).
use super::{Attachment, AttachmentNotice, AttachmentState, Chat, PIECE, Sending};
use crate::{Limits, forge, owner::Owner, pages::Request};
use alloc::boxed::Box;
use jig_client::{Client, Key, Outcome, contract as c};
use skein_lib::{Env, Queue, RequestKey, Wall, sha256, usize_of};
use temper_client_protocol_wire::v1 as w;

#[derive(Debug)]
pub(super) struct Upload {
    serial: u64,
    began: Wall,
    key: Key,
    index: u32,
    count: u32,
    stage: Stage,
    words: Box<[u8]>,
}

#[derive(Debug)]
enum Stage {
    Start,
    Piece { number: u64, offset: u32 },
}

impl Upload {
    pub(super) const fn count(&self) -> u32 {
        self.count
    }

    pub(super) const fn key(&self) -> Key {
        self.key
    }

    fn accepts(&self, task: u64, size: u32, ack: &w::FileSent) -> bool {
        let expected = match self.stage {
            Stage::Start => ack.received == 0,
            Stage::Piece { number, offset } => ack.number == number && ack.received == piece_end(offset, size),
        };
        ack.task == task && ack.number != 0 && expected && ack.admitted == (ack.received == size)
    }

    fn request(&self, task: u64, file: &Attachment) -> w::Request {
        match self.stage {
            Stage::Start => w::Request::SendFile(w::SendFile {
                task,
                name: file.name.clone(),
                size: file.size,
                sha256: file.sha256,
            }),
            Stage::Piece { number, offset } => {
                let end = piece_end(offset, file.size);
                let bytes = file.bytes.get(usize_of(offset)..usize_of(end)).expect("the next piece fits the file");
                w::Request::FilePiece(w::FilePiece { task, number, offset, bytes: bytes.into() })
            }
        }
    }

    // Jig retains this name with the request across a lost link. The time and file
    // identity distinguish sends whose local serials start over in another root.
    fn name(&self, task: u64, file: &Attachment) -> RequestKey {
        let mut hash = sha256::Sha256::new();
        hash.update(b"temper pages chat file\0");
        hash.update(&task.to_be_bytes());
        hash.update(&self.serial.to_be_bytes());
        hash.update(&self.began.as_nanos().to_be_bytes());
        hash.update(&self.index.to_be_bytes());
        match self.stage {
            Stage::Start => hash.update(&[0]),
            Stage::Piece { number, offset } => {
                hash.update(&[1]);
                hash.update(&number.to_be_bytes());
                hash.update(&offset.to_be_bytes());
            }
        }
        hash.update(&file.sha256);
        hash.update(&file.name);
        let digest = hash.finish();
        let mut name = [0; 16];
        for (byte, digest) in name.iter_mut().zip(digest) {
            *byte = digest;
        }
        name
    }
}

impl Chat {
    pub(in crate::pages::chat) fn send_composer(
        &mut self,
        env: &Env<Limits>,
        client: &Client,
        serial: &mut u64,
        out: &mut Queue<Request>,
    ) {
        if self.sending_files() {
            return;
        }
        self.files.notice.clear();
        if self.files.attached.is_empty() {
            self.send(env, client, Sending::Message, None, serial, out);
            self.composer_focus = self.composer_focus.checked_add(1).expect("focus count fits");
            return;
        }
        if !self.takes_files(client) || self.sending(Sending::Message) {
            return;
        }
        if !self.words.is_empty() || self.beyond != 0 {
            let Some(jig_client::Latest::Jig(c::Delivery::Me(me))) =
                super::super::latest(client, crate::pages::me_handle())
            else {
                return;
            };
            if crate::pages::composer::over(&self.words, self.beyond, me.words_bytes) != 0
                || !skein_lib::bytes::is_utf8(&self.words)
            {
                return;
            }
        }
        let key = next_key(serial);
        let upload = Upload {
            serial: key.number,
            began: env.wall,
            key,
            index: 0,
            count: self.files.attached.len(),
            stage: Stage::Start,
            words: self.words.clone(),
        };
        self.ask_upload(env.limits.forge, upload, out);
    }

    fn ask_upload(&mut self, limits: forge::Limits, upload: Upload, out: &mut Queue<Request>) {
        let file = self.files.attached.get_mut(upload.index).expect("file of this send");
        let request = upload.request(self.task, file);
        let Some(request) = forge::family::scoped_request(c::Scope::Deployment, request, &limits) else {
            self.fail_upload(upload.index, b"the file request doesn't fit the wire's bounds");
            return;
        };
        let name = upload.name(self.task, file);
        let received = match upload.stage {
            Stage::Start => 0,
            Stage::Piece { offset, .. } => offset,
        };
        file.state = AttachmentState::Sending { received };
        out.push(Request::Client(jig_client::Event::Send { key: upload.key, name: Some(name), request }));
        self.files.upload = Some(upload);
    }

    pub(super) fn upload_answer(
        &mut self,
        env: &Env<Limits>,
        client: &Client,
        outcome: &Outcome,
        serial: &mut u64,
        out: &mut Queue<Request>,
    ) {
        let mut upload = self.files.upload.take().expect("answer for this upload");
        let ack = forge::family::outcome(outcome, env.limits.forge);
        if let Some(w::Outcome::FileRefused(refused)) = ack {
            self.fail_upload(upload.index, &refused.words);
            return;
        }
        let Some(w::Outcome::FileSent(ack)) = ack else {
            self.fail_upload(upload.index, upload_failure(outcome));
            return;
        };
        let file = self.files.attached.get_mut(upload.index).expect("file of this send");
        if !upload.accepts(self.task, file.size, &ack) {
            self.fail_upload(upload.index, b"unexpected file acknowledgement");
            return;
        }
        if ack.admitted {
            file.state = AttachmentState::Admitted { number: ack.number };
            file.bytes = Box::default();
            upload.index = upload.index.checked_add(1).expect("bounded attachment count");
            if upload.index == upload.count {
                self.files.sent();
                self.send_uploaded_words(env, client, upload.words, serial, out);
                return;
            }
            upload.stage = Stage::Start;
        } else {
            upload.stage = Stage::Piece { number: ack.number, offset: ack.received };
        }
        upload.key = next_key(serial);
        self.ask_upload(env.limits.forge, upload, out);
    }

    fn fail_upload(&mut self, index: u32, why: &[u8]) {
        let name = self.files.attached.get(index).expect("file of this send").name.clone();
        self.files.say(AttachmentNotice::NotSent { name, why: why.into() });
        self.files.sent();
    }

    fn send_uploaded_words(
        &mut self,
        env: &Env<Limits>,
        client: &Client,
        words: Box<[u8]>,
        serial: &mut u64,
        out: &mut Queue<Request>,
    ) {
        if words.is_empty() {
            return;
        }
        // Send the draft as it stood at Send, without clearing edits made meanwhile.
        if self.words == words && self.beyond == 0 {
            self.send(env, client, Sending::Message, None, serial, out);
        } else {
            let edited = core::mem::replace(&mut self.words, words);
            let beyond = core::mem::replace(&mut self.beyond, 0);
            self.send(env, client, Sending::Message, None, serial, out);
            self.words = edited;
            self.beyond = beyond;
        }
        self.composer_focus = self.composer_focus.checked_add(1).expect("focus count fits");
    }
}

fn next_key(serial: &mut u64) -> Key {
    *serial = serial.checked_add(1).expect("page keys fit");
    Key { asker: Owner::Pages.asker(), number: *serial }
}

fn piece_end(offset: u32, size: u32) -> u32 {
    offset.saturating_add(PIECE).min(size)
}

fn upload_failure(outcome: &Outcome) -> &'static [u8] {
    match outcome {
        Outcome::Lost | Outcome::Unknown | Outcome::Unconfirmed | Outcome::Unsent => b"the engine didn't answer",
        Outcome::Answered(_) => b"unexpected file acknowledgement",
        Outcome::Full { .. } | Outcome::Limit => b"too many requests are pending",
        Outcome::NotKept => b"the client couldn't keep the request",
        Outcome::Held => b"the client is already sending this request",
    }
}
