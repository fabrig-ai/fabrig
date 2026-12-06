//! The composer's ordered upload (temper/docs/design/client/pages/chat/files.md, 2.2).
use super::{Attachment, AttachmentNotice, AttachmentState, Chat, Sending};
use crate::{
    Limits,
    forge::{
        self,
        files::{Reply, Step},
    },
    owner::Owner,
    pages::Request,
};
use alloc::boxed::Box;
use jig_client::{Client, Key, Outcome, contract as c};
use skein_lib::{Env, Queue, RequestKey, Wall, sha256};

const UNKNOWN: &[u8] = b"the engine no longer knows this request";
const UNEXPECTED_ACK: &[u8] = b"unexpected file acknowledgement";

#[derive(Debug)]
pub(super) struct Upload {
    serial: u64,
    began: Wall,
    key: Key,
    index: u32,
    count: u32,
    step: Step,
}

impl Upload {
    pub(super) const fn count(&self) -> u32 {
        self.count
    }

    pub(super) const fn key(&self) -> Key {
        self.key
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
        match self.step {
            Step::Start => hash.update(&[0]),
            Step::Piece { number, offset } => {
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
            self.send_composer_words(env, client, serial, out);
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
            step: Step::Start,
        };
        self.ask_upload(env.limits.forge, upload, 0, out);
    }

    fn ask_upload(&mut self, limits: forge::Limits, upload: Upload, received: u32, out: &mut Queue<Request>) {
        let file = self.files.attached.get_mut(upload.index).expect("file of this send");
        let request = upload.step.request(self.task, &file.name, &file.bytes, file.sha256);
        let Some(request) = forge::family::scoped_request(c::Scope::Deployment, request, &limits) else {
            self.fail_upload(upload.index, b"the file request doesn't fit the wire's bounds".as_slice().into());
            return;
        };
        let name = upload.name(self.task, file);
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
        let file = self.files.attached.get_mut(upload.index).expect("file of this send");
        let reply = match forge::wire_limits(&env.limits.forge) {
            Some(limits) => upload.step.reply(self.task, file.size, outcome, &limits),
            None => Reply::Other,
        };
        let received = match reply {
            Reply::Admitted { number } => {
                file.state = AttachmentState::Admitted { number };
                file.bytes = Box::default();
                upload.index = upload.index.checked_add(1).expect("bounded attachment count");
                if upload.index == upload.count {
                    self.files.sent();
                    if !self.words.is_empty() {
                        self.send_composer_words(env, client, serial, out);
                    }
                    return;
                }
                upload.step = Step::Start;
                0
            }
            Reply::Next(step) => {
                let received = upload.step.reaches(file.size);
                upload.step = step;
                received
            }
            Reply::Refused { words } => {
                self.fail_upload(upload.index, words);
                return;
            }
            Reply::Unknown => {
                self.fail_upload(upload.index, UNKNOWN.into());
                return;
            }
            Reply::Unexpected => {
                self.fail_upload(upload.index, UNEXPECTED_ACK.into());
                return;
            }
            Reply::Other => {
                self.fail_upload(upload.index, upload_failure(outcome).into());
                return;
            }
        };
        upload.key = next_key(serial);
        self.ask_upload(env.limits.forge, upload, received, out);
    }

    fn fail_upload(&mut self, index: u32, why: Box<[u8]>) {
        let name = self.files.attached.get(index).expect("file of this send").name.clone();
        self.files.say(AttachmentNotice::NotSent { name, why });
        self.files.sent();
    }

    fn send_composer_words(&mut self, env: &Env<Limits>, client: &Client, serial: &mut u64, out: &mut Queue<Request>) {
        self.send(env, client, Sending::Message, None, serial, out);
        self.composer_focus = self.composer_focus.checked_add(1).expect("focus count fits");
    }
}

fn next_key(serial: &mut u64) -> Key {
    *serial = serial.checked_add(1).expect("page keys fit");
    Key { asker: Owner::Pages.asker(), number: *serial }
}

fn upload_failure(outcome: &Outcome) -> &'static [u8] {
    match outcome {
        Outcome::Unknown => UNKNOWN,
        Outcome::Lost | Outcome::Unconfirmed | Outcome::Unsent => b"the engine didn't answer",
        Outcome::Answered(_) => UNEXPECTED_ACK,
        Outcome::Full { .. } | Outcome::Limit => b"too many requests are pending",
        Outcome::NotKept => b"the client couldn't keep the request",
        Outcome::Held => b"the client is already sending this request",
    }
}
