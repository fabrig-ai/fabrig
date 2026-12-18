//! A person reading back sees the past stay still: the log says it continues, live text waits at the end, and
//! Latest is offered only while the end is away.
use super::fixtures::{
    self,
    chat::{provisional, tree},
};
use jig_client::thread::window::Edge;
use skein_ui::{Role, State};

fn node(tree: &skein_ui::Tree, role: Role) -> &skein_ui::Node {
    for node in tree.nodes() {
        if node.role == role {
            return node;
        }
    }
    panic!("no {role:?} node");
}

const END: &[u8] = "▍".as_bytes();

#[test]
fn the_past_stays_still_and_latest_is_offered_while_the_end_is_away() {
    for (before, away) in [(Edge::End, false), (Edge::Dropped, true)] {
        let mut thread = provisional();
        thread.lines.edges.before = before.clone();
        let drawn = tree(&thread);
        let log = node(&drawn, Role::Log);
        assert_eq!(log.states.as_slice().contains(&State::Continues), away, "{before:?}: the log continues");
        assert_eq!(fixtures::find(&drawn, Role::Status, END).is_none(), away, "{before:?}: live text waits");

        let mut b = skein_ui::Builder::new(&fixtures::tree_limits());
        let mut bindings = crate::bindings::Bindings::new(fixtures::tree_limits().bindings);
        crate::pages::chat::latest(&mut b, &thread, &fixtures::browser_words(), &mut bindings);
        let button = b.finish();
        let latest = node(&button, Role::Button);
        assert_eq!(latest.binding.is_some(), away, "{before:?}: Latest is pressable");
    }
}
