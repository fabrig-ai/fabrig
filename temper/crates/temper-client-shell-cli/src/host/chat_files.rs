//! Local preparation for chat transfers (temper/docs/design/domain/copies/files.md, 5.2 and 5.3).
use super::{OneShot, Parsed};
use temper_client_tools::{
    chat_files,
    jig::call::{Call, Value},
};

pub(super) fn next_attachment(call: &Call, loaded: usize) -> Option<(u8, &[u8])> {
    let Value::Text(path) = chat_files::paths(call)?.get(loaded)? else { unreachable!("checked --file path") };
    Some((u8::try_from(loaded).expect("bounded file arguments"), path))
}

impl OneShot {
    /// Nothing goes to the engine until every input has been loaded, or the destination checked.
    pub(super) fn finish_chat_file_input(&mut self) -> bool {
        let Some(Parsed::Call { call, .. }) = &self.call else { return false };
        if chat_files::destination(call).is_some() {
            if self.directory.checked_output.is_some() && self.directory.ready() {
                self.preparing = false;
                self.directory.start(self.class);
            }
            return true;
        }
        if next_attachment(call, self.attachments.len()).is_none() {
            return false;
        }
        if let Some(bytes) = self.directory.link.take() {
            self.attachments.push(bytes);
            self.prepare_start();
            if !self.preparing {
                self.directory.start(self.class);
            }
        }
        true
    }
}
