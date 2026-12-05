//! The guide points into ordinary project views (temper/docs/design/client/pages/welcome.md, 2).
use crate::words::{Shell, Words};
use temper_client_domain::{Domain, forge::TourFocus};

pub(super) fn shown<'a>(root: &'a Domain, words: &Words) -> Option<&'a TourFocus> {
    if words.shell != Shell::Browser
        || root.client().link().state != jig_client::Link::Live
        || root.playground_guide_open()
    {
        return None;
    }
    root.playground_tour()?.reached.as_ref()?.focus.as_ref()
}
