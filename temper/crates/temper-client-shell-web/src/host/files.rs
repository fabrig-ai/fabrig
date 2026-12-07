//! The browser's file effects at the host seam (temper/docs/design/client/pages/chat/files.md, 4.1).
use skein_lib::List;
use skein_ui_web::files::{self, Bound, File, Read};
use temper_client_domain::{Event, Given, Saved};

pub enum FileReport {
    Given(files::Report),
    Saved { task: u64, number: u64 },
}

impl FileReport {
    pub(super) fn event(self) -> Option<Event> {
        let (files, more) = match self {
            Self::Saved { task, number } => return Some(Event::Saved { task, number, saved: Saved::Handed }),
            // No page draws the composer's files yet, so a file dropped or pasted anywhere on it is
            // never sent unseen.
            Self::Given(
                files::Report::Refused { .. } | files::Report::Dropped { .. } | files::Report::Pasted { .. },
            ) => {
                return None;
            }
            Self::Given(files::Report::Picked { files, more, .. }) => (files, more),
        };
        let mut given = List::allocated(u32::try_from(files.len()).expect("bounded file report"));
        for File { name, size, read, kind: _ } in files {
            let file = match read {
                Read::Whole(bytes) => Given::Whole { name, bytes },
                Read::Past => Given::Past { name, size },
                Read::Unread => Given::Unread { name },
            };
            given.push(file).expect("one entry per reported file");
        }
        Some(Event::Files { files: given, more })
    }
}

#[derive(Debug)]
pub enum FileAct {
    Pick(Bound),
    Save { task: u64, number: u64, name: Box<[u8]>, bytes: Box<[u8]> },
}

#[cfg(any(test, target_arch = "wasm32"))]
impl super::Duties {
    /// Carry file duties synchronously, before handing the remaining duties to transport.
    #[must_use]
    pub(crate) fn carry_files(
        mut self,
        mut pick: impl FnMut(Bound),
        mut download: impl FnMut(&[u8], &[u8]),
        mut report: impl FnMut(FileReport),
    ) -> Self {
        for act in std::mem::take(&mut self.files) {
            match act {
                FileAct::Pick(bound) => pick(bound),
                FileAct::Save { task, number, name, bytes } => {
                    download(&name, &bytes);
                    report(FileReport::Saved { task, number });
                }
            }
        }
        self
    }
}

#[cfg(test)]
mod tests;
