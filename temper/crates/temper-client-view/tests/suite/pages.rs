//! Pages built once in either shell for the step-driven view tests.
use skein_lib::Queue;
use temper_client_domain::Domain;
use temper_client_view::{Limits, View, words::Words};
use temper_client_view_kit as f;

fn view_of(root: &Domain, words: Words) -> View {
    let limits = Limits { tree: f::tree_limits() };
    let mut view = View::new(&limits, &f::domain_limits(), words, f::FORGE);
    temper_client_view::build(&mut view, root, f::NOW, &mut Queue::with_capacity(limits.tree.patches));
    view
}
pub fn page_view(root: &Domain) -> View {
    view_of(root, f::words())
}
pub fn browser_page_view(root: &Domain) -> View {
    view_of(root, f::browser_words())
}
