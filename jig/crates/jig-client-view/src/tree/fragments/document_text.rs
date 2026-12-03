//! Present each supplied text loss fact (client/domain/contract/documents.md, 2; view.md, 10).
use crate::words::{Words, phrases::jig::JigPhrase};
use skein_ui::{Builder, Run};

use jig_client::contract::{DocumentText, Text};

/// Show the exact supplied bytes and that value's own loss marker.
pub fn plain(b: &mut Builder, value: &DocumentText, words: &Words) {
    b.text(Run::Plain, value.bytes());
    loss(b, value, words);
}
/// Show structured words and that value's own loss marker.
pub fn markdown(b: &mut Builder, value: &DocumentText, words: &Words) {
    skein_ui::markdown::read(value.bytes(), 2, b);
    loss(b, value, words);
}
/// A display prefix leaves the retained text unchanged.
pub(super) fn preview(value: &Text, limit: u32) -> &[u8] {
    skein_lib::bytes::utf8_prefix(value.bytes(), skein_lib::length::usize_of(limit))
}

/// The omission mark describes the view's cut, not lost source text.
pub(super) fn preview_loss(b: &mut Builder, value: &Text, shown: &[u8], words: &Words) {
    if shown.len() < value.bytes().len() {
        let phrase = crate::words::authority_words::AuthorityPhrase::OmittedSegments;
        let mark = words.book().say(words.language(), phrase.id(), &[]).expect("checked omission mark");
        b.text(Run::Plain, &mark.text);
    }
}

/// Show only the independently supplied loss fact next to existing content.
pub fn loss(b: &mut Builder, value: &DocumentText, words: &Words) {
    if value.cut {
        words.text(b, JigPhrase::DocumentTextCut, &[]);
    }
}
