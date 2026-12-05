use super::*;

pub(super) struct Read {
    page: w::ActivityPage,
    record: Option<Box<[u8]>>,
}

impl Frame {
    pub fn script_activity(&mut self, page: w::ActivityPage) {
        self.activity = Some(Read { page, record: None });
    }

    pub fn activity_request(&self) -> &[u8] {
        self.activity.as_ref().and_then(|read| read.record.as_deref()).expect("activity request")
    }

    pub(super) fn read_activity(&mut self, fd: Fd, record: &[u8]) {
        let scripted = self.activity.as_mut().expect("scripted activity");
        assert!(scripted.record.is_none(), "one activity read");
        scripted.record = Some(record.into());
        let value = w::ReadValue::Activity(scripted.page.clone());
        let document = w::Owned { owner: w::Owner::Jig, version: w::VERSION, record: encode!(value) };
        self.reply(fd, &encode!(w::ReadAnswer::Value(document)));
    }
}
