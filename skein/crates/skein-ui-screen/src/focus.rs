//! The shell's focus and caret (skein/docs/design/ui/screen.md, 5.4).

/// A keyed body's item and the row shown within it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Anchor {
    pub(crate) key: skein_ui::Key,
    pub(crate) offset: u32,
    // A changed scroll is a new request, not the place from the last frame.
    pub(crate) scroll: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Focus {
    pub node: Option<skein_ui::NodeId>,
    /// A byte offset at a character's boundary in the focused field's value.
    pub caret: u32,
    /// The body's first content row shown, below the pinned row when present.
    pub scroll: u32,
    /// The place held by the last frame while not following the end.
    pub anchor: Option<Anchor>,
    /// The last focus request honoured.
    pub honoured: u64,
    /// The options menu's active item while its field keeps the focus.
    pub active: Option<skein_ui::NodeId>,
    /// Whether the body follows its end as it grows.
    pub follow: bool,
    /// The last log end request honoured.
    pub ended: u64,
    /// The body's available rows in the last frame.
    pub rows: u16,
    /// The side region's first content row shown.
    pub side_scroll: u32,
    /// The side region's available rows in the last frame, or zero when absent.
    pub side_rows: u16,
}
