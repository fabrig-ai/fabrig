//! The TUI's checked bounds (temper/docs/design/client/tui/README.md, 4).
use skein_lib::Duration;
use skein_ui_screen::Size;
use temper_client_shell_terminal::limits as native;
use temper_client_tui::words::Words;
use temper_client_view::words::Words as ViewWords;

pub const MOST: Size = Size { rows: 200, columns: 500 };
pub const LINK: u32 = 512;
pub const BACKGROUND: Duration = Duration::from_millis(200);
pub const INTERVAL: Duration = Duration::from_millis(20);
pub const RETURNS: usize = 4;
pub const RETURN_HEAD: u32 = 16 * 1024;
pub const RETURN_WAIT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug)]
pub struct Limits {
    pub native: native::Limits,
    pub view: skein_ui::Limits,
    pub most: Size,
    pub paste: u32,
    pub interval: Duration,
}

#[must_use]
pub fn tui() -> Limits {
    let native = native::native();
    let tree = native::view(&native).expect("native view capacities are checked").0.tree;
    stock(&native, &tree)
}

fn stock(native: &native::Limits, tree: &skein_ui::Limits) -> Limits {
    let view = view_room(native, tree, MOST).expect("TUI view capacities are checked");
    Limits { native: *native, view, most: MOST, paste: native.client.client.domain.long_text, interval: INTERVAL }
}

/// Run bounds paired with the English words used to check them.
#[derive(Clone)]
pub struct Checked {
    limits: Limits,
    words: Words,
}

impl Checked {
    /// Prepare configured bounds, or refuse them before the run starts.
    #[must_use]
    pub fn new(limits: Limits) -> Option<Self> {
        let words = checked(&limits)?;
        Some(Self { limits, words })
    }

    /// Prepare the shipped bounds without reloading the view words to build the host.
    #[must_use]
    pub fn stock() -> Self {
        let native = native::native();
        let (view, words) = native::checked(&native).expect("native capacities are checked");
        Self::stock_with_words(&native, &view.tree, words)
    }

    fn stock_with_words(native: &native::Limits, tree: &skein_ui::Limits, words: ViewWords) -> Self {
        let limits = stock(native, tree);
        let words = checked_words(&limits, &limits.view, words).expect("TUI capacities are checked");
        Self { limits, words }
    }

    #[must_use]
    pub const fn limits(&self) -> &Limits {
        &self.limits
    }

    pub(crate) fn into_parts(self) -> (Limits, Words) {
        (self.limits, self.words)
    }

    #[cfg(test)]
    pub(crate) fn stock_with_zone(zone_minutes: i32) -> Self {
        let native = native::native();
        let (view, mut words) = native::checked(&native).expect("native capacities are checked");
        words.zone_minutes = zone_minutes;
        Self::stock_with_words(&native, &view.tree, words)
    }
}

#[must_use]
pub fn valid(limits: &Limits) -> bool {
    checked(limits).is_some()
}
/// Validate once and keep the words for the host's view.
pub(crate) fn checked(limits: &Limits) -> Option<Words> {
    let (view, words) = native::checked(&limits.native)?;
    let required = view_room(&limits.native, &view.tree, limits.most)?;
    checked_words(limits, &required, words)
}

fn view_room(native: &native::Limits, tree: &skein_ui::Limits, most: Size) -> Option<skein_ui::Limits> {
    let mut view = temper_client_tui::limits::for_columns(&native.client, tree, LINK, most.columns)?;
    // The short conversation can pad up to the whole frame (pages/chat.md, 1).
    let blanks = u32::from(most.rows).checked_mul(2)?;
    view.nodes = view.nodes.checked_add(blanks)?;
    view.patches = view.patches.checked_add(blanks.checked_mul(4)?)?;
    Some(view)
}

fn checked_words(limits: &Limits, required: &skein_ui::Limits, words: ViewWords) -> Option<Words> {
    let usable = skein_ui::valid(&limits.view)
        && limits.view.nodes >= required.nodes
        && limits.view.depth >= required.depth
        && limits.view.text_per_node >= required.text_per_node
        && limits.view.text_bytes >= required.text_bytes
        && limits.view.styles_per_node >= required.styles_per_node
        && limits.view.patches >= required.patches
        && limits.view.bindings >= required.bindings
        && limits.most.rows > 0
        && limits.most.columns > 0
        && limits.paste == limits.native.client.client.domain.long_text
        && limits.interval > Duration::ZERO
        && skein_ui_screen_terminal::Terminal::operations(&terminal(
            limits,
            skein_ui_screen_terminal::Depth::True,
            true,
        ))
        .is_some();
    if !usable {
        return None;
    }
    Words::english(words, &limits.native.client).ok()
}

#[must_use]
pub fn terminal(
    limits: &Limits,
    depth: skein_ui_screen_terminal::Depth,
    _scheme: bool,
) -> skein_ui_screen_terminal::Settings {
    skein_ui_screen_terminal::Settings {
        interval: limits.interval,
        depth,
        most: limits.most,
        paste: limits.paste,
        background: Some(BACKGROUND),
    }
}
