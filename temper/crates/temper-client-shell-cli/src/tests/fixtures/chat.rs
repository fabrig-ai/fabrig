use super::*;

pub(super) struct Read {
    activity: w::ActivityPage,
    run: w::RunState,
}

impl Frame {
    pub fn script_chat_read(&mut self, activity: w::ActivityPage, run: w::RunState) {
        self.chat = Some(Read { activity, run });
    }

    pub(super) fn read_chat_activity(&mut self, fd: Fd, record: &[u8]) {
        let chat = self.chat.as_ref().expect("scripted chat");
        let read = w::Read::decode(&w::CEILINGS, &mut skein_lib::Reader::new(record)).expect("activity read");
        assert_eq!(read, w::Read::Activity(w::ReadActivity { task: chat.run.task, before: None }));
        let value = w::ReadValue::Activity(chat.activity.clone());
        let document = w::Owned { owner: w::Owner::Jig, version: w::VERSION, record: encode!(value) };
        self.reply(fd, &encode!(w::ReadAnswer::Value(document)));
    }

    pub(super) fn deliver_chat_run(&mut self, watch: u64, subject: &w::Subject) {
        let run = &self.chat.as_ref().expect("scripted chat").run;
        assert_eq!(*subject, w::Subject::Run(w::SubjectRun { task: run.task, turn: None, offset: 0 }));
        let value = w::DeliveryValue::RunState(run.clone());
        let document = w::Owned { owner: w::Owner::Jig, version: w::VERSION, record: encode!(value) };
        let event = w::StreamEvent::Delivery(w::Delivery { watch, document, digest: [0; 32] });
        self.sockets.get_mut(&self.stream.expect("stream")).expect("stream socket").reply.extend(sse(&event));
    }
}
