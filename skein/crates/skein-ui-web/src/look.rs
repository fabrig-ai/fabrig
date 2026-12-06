//! Plain data supplied by the application (ui/web/README.md, 3.2).

use skein_ui::{Owner, look::Names, scene::Draw};

#[derive(Clone, Copy)]
pub struct Look<'a> {
    pub names: &'a [Names<'a>],
    /// Each owner's picture files, indexed by the picture's number.
    pub pictures: &'a [(Owner, &'a [&'a [u8]])],
    pub draw: Draw,
    /// Native hosts delegated to constructors in the same order on the web.
    pub components: &'a [(Owner, skein_ui::Role, skein_ui::Style)],
    pub elements: &'a [(Owner, skein_ui::Role, skein_ui::Style, &'static str)],
    /// Empty text markers whose meaning is already said by nearby words.
    pub decorative_text: &'a [skein_ui::Style],
    /// Buttons whose visible words are built as children rather than printed from their name.
    pub button_labels: &'a [skein_ui::Style],
    /// Disclosure styles that wrap the name and put the hint on the summary.
    pub wrapped_disclosure_names: &'a [skein_ui::Style],
}
