//! Files given to a page, read whole within its bound (skein/docs/design/ui/web/effects.md, section 2).
#[cfg(target_arch = "wasm32")]
pub mod web;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bound {
    pub files: u32,
    pub bytes: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Report {
    Picked { token: u32, files: Box<[File]>, more: u32 },
    Refused { token: u32 },
    Dropped { files: Box<[File]>, more: u32 },
    Pasted { files: Box<[File]>, more: u32 },
}

#[derive(Debug, PartialEq, Eq)]
pub struct File {
    pub name: Box<[u8]>,
    pub kind: Box<[u8]>,
    pub size: u64,
    pub read: Read,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Read {
    Whole(Box<[u8]>),
    Past,
    Unread,
}

#[cfg(any(test, target_arch = "wasm32"))]
mod batch {
    use super::{Bound, File, Read, Report};
    use std::{cell::Cell, collections::VecDeque};

    #[derive(Clone, Copy)]
    pub(crate) enum Gesture {
        Drop,
        Paste,
    }

    impl Gesture {
        pub(crate) fn takes(self, types: impl IntoIterator<Item = impl AsRef<str>>) -> bool {
            let mut files = false;
            for kind in types {
                match (self, kind.as_ref()) {
                    (Self::Paste, "text/plain") => return false,
                    (_, "Files") => files = true,
                    (_, _) => {}
                }
            }
            files
        }
    }

    pub(crate) enum Source {
        Pick(u32),
        Gesture(Gesture),
    }

    pub(crate) struct Batch<T> {
        source: Source,
        files: Box<[File]>,
        more: u32,
        queued: VecDeque<(usize, T)>,
    }

    impl<T> Batch<T> {
        /// Snapshot only the admitted entries while their list is available in the event.
        pub(crate) fn new(source: Source, count: u32, bound: Bound, mut at: impl FnMut(u32) -> (File, T)) -> Self {
            let mut queued = VecDeque::new();
            let files = (0..count.min(bound.files))
                .enumerate()
                .map(|(index, number)| {
                    let (mut file, handle) = at(number);
                    file.read = if file.size <= u64::from(bound.bytes) {
                        queued.push_back((index, handle));
                        Read::Unread
                    } else {
                        Read::Past
                    };
                    file
                })
                .collect();
            Self { source, files, more: count.saturating_sub(bound.files), queued }
        }

        pub(crate) fn next(&mut self) -> Option<(usize, T)> {
            self.queued.pop_front()
        }

        /// A failed read leaves the file unread; never copy a buffer of the wrong length.
        pub(crate) fn whole(&mut self, index: usize, size: u64, bytes: impl FnOnce() -> Box<[u8]>) {
            let file = &mut self.files[index];
            if file.size == size {
                file.read = Read::Whole(bytes());
            }
        }

        pub(crate) fn report(self) -> Report {
            let Self { source, files, more, queued } = self;
            assert!(queued.is_empty(), "a batch reports after its reads settle");
            match source {
                Source::Pick(token) => Report::Picked { token, files, more },
                Source::Gesture(Gesture::Drop) => Report::Dropped { files, more },
                Source::Gesture(Gesture::Paste) => Report::Pasted { files, more },
            }
        }
    }

    #[derive(Default)]
    pub(crate) struct Picker {
        open: Cell<Option<Pick>>,
    }

    #[derive(Clone, Copy)]
    pub(crate) struct Pick {
        pub(crate) token: u32,
        pub(crate) bound: Bound,
    }

    impl Picker {
        pub(crate) fn request(&self, token: u32, bound: Bound, active: bool) -> Result<(), Report> {
            if self.open.get().is_some() || !active {
                return Err(Report::Refused { token });
            }
            self.open.set(Some(Pick { token, bound }));
            Ok(())
        }

        pub(crate) fn take(&self) -> Option<Pick> {
            self.open.take()
        }

        pub(crate) fn cancel(&self) -> Option<Report> {
            self.take().map(|pick| Report::Refused { token: pick.token })
        }
    }
}

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use batch::{Batch, Gesture, Picker, Source};
