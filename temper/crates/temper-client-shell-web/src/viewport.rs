//! Navigation effects before and after the DOM patches (temper/docs/design/client/web/addresses.md, 1).
use crate::host::Viewport;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Show { path: Box<[u8]>, replace: bool, keep: bool },
    Checkpoint,
}

pub(crate) fn entry(show: Option<(Box<[u8]>, bool)>, viewport: Option<Viewport>) -> Option<Entry> {
    let keep = viewport == Some(Viewport::Keep);
    match show {
        Some((path, replace)) => Some(Entry::Show { path, replace, keep }),
        None if keep => Some(Entry::Checkpoint),
        None => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    Top,
    Heading { new_page: bool },
    CancelHeading,
    Restore,
}

impl Viewport {
    pub(crate) const fn after_patches(self) -> &'static [Effect] {
        match self {
            Self::Top => &[Effect::Top, Effect::Heading { new_page: true }, Effect::Restore],
            Self::Restore => &[Effect::Heading { new_page: false }, Effect::Restore],
            Self::Keep => &[Effect::CancelHeading],
        }
    }
}
