use super::*;

pub const TASK: u64 = 7; // The chip in jig_client_test_records::task_record().

pub(super) struct Read {
    activity: w::ActivityPage,
    run: w::RunState,
    words: &'static [u8],
}

impl Frame {
    pub fn script_chat_read(&mut self, activity: w::ActivityPage, run: w::RunState, words: &'static [u8]) {
        assert_eq!(run.task, TASK);
        self.chat = Some(Read { activity, run, words });
    }

    pub(super) fn read_chat(&mut self, fd: Fd, record: &[u8]) {
        let chat = self.chat.as_ref().expect("scripted chat");
        let read = w::Read::decode(&w::CEILINGS, &mut skein_lib::Reader::new(record)).expect("chat read");
        let value = if let w::Read::Task(read) = read {
            assert_eq!(read.task, chat.run.task);
            let mut task = jig_client_test_records::task_record();
            task.spec.specification.words.bytes = chat.words.into();
            w::ReadValue::Task(task)
        } else {
            assert_eq!(read, w::Read::Activity(w::ReadActivity { task: chat.run.task, before: None }));
            w::ReadValue::Activity(chat.activity.clone())
        };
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
