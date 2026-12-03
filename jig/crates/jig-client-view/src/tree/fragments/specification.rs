//! Whole specification presentation (client/domain/contract/documents.md, 2; view.md, 10).
use super::document_text::{preview, preview_loss};
use crate::words::Words;
use crate::words::phrases::jig::JigPhrase;
use skein_ui::phrases::Hole;
use skein_ui::{Builder, Run};

use crate::Config;
use jig_client::contract::{Parameter, ParameterDocument, Specification, SpecificationDocument};

/// Show every parameter and input, with text within the view's preview budget.
pub fn specification(b: &mut Builder, value: &Specification, words: &Words, text_limit: u32) {
    let shown = preview(&value.words, text_limit);
    skein_ui::markdown::read(shown, 2, b);
    preview_loss(b, &value.words, shown, words);
    for parameter in &value.parameters {
        match parameter {
            Parameter::Number { name, value } => {
                words.text(b, JigPhrase::SpecificationNumber, &[Hole::Number(u64::from(*name)), Hole::Number(*value)]);
            }
            Parameter::Bytes { name, value } => {
                words.text(b, JigPhrase::SpecificationBytes, &[Hole::Number(u64::from(*name))]);
                let shown = preview(value, text_limit);
                b.text(Run::Plain, shown);
                preview_loss(b, value, shown, words);
            }
            Parameter::Resource { name, connector, resource } => words.text(
                b,
                JigPhrase::SpecificationResource,
                &[Hole::Number(u64::from(*name)), Hole::Number(u64::from(*connector)), Hole::Number(*resource)],
            ),
        }
    }
    for task in &value.inputs {
        words.text(b, JigPhrase::SpecificationInput, &[Hole::Number(*task)]);
    }
}
/// Retain the owner's loss marker separately from the supplied values.
pub fn document(b: &mut Builder, value: &SpecificationDocument, words: &Words) {
    crate::tree::fragments::document_text::markdown(b, &value.specification.words, words);
    for parameter in &value.specification.parameters {
        match parameter {
            ParameterDocument::Number { name, value } => {
                words.text(b, JigPhrase::SpecificationNumber, &[Hole::Number(u64::from(*name)), Hole::Number(*value)]);
            }
            ParameterDocument::Bytes { name, value } => {
                words.text(b, JigPhrase::SpecificationBytes, &[Hole::Number(u64::from(*name))]);
                crate::tree::fragments::document_text::plain(b, value, words);
            }
            ParameterDocument::Resource { name, connector, resource } => words.text(
                b,
                JigPhrase::SpecificationResource,
                &[Hole::Number(u64::from(*name)), Hole::Number(u64::from(*connector)), Hole::Number(*resource)],
            ),
        }
    }
    for task in &value.specification.inputs {
        words.text(b, JigPhrase::SpecificationInput, &[Hole::Number(*task)]);
    }
    if value.cut {
        words.text(b, JigPhrase::SpecificationCut, &[]);
    }
}
/// Maximum nodes for whole words, all parameter variants, input rows and loss marker.
#[must_use]
pub fn nodes(_limits: &Config, client: &jig_client::DomainLimits) -> Option<u32> {
    skein_ui::markdown::max_nodes(client.text)?.checked_add(client.rows.checked_mul(4)?)?.checked_add(2)
}
