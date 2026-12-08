//! A tour reached in the browser adds nothing to the terminal's ordinary project.
use super::{
    fixtures as f,
    launchpad::{self, CHAT, PROJECT},
};
use crate::{Tab, Told, Tui};
use temper_client_domain::Address;
use temper_client_protocol_wire::v1 as w;
use temper_client_view_kit::playground as story;

#[test]
fn a_browser_tour_leaves_the_terminal_project_and_chat_unchanged() {
    let mut before = story::answer(None, false);
    before.tours.clear();
    let after = story::answer(Some(w::TourReached { step: 2, revision: 1, focus: None, since: None }), false);
    for address in [Address::Home { project: PROJECT }, Address::Chat { task: CHAT }] {
        let plain = launchpad::home_at(None, &[], false, None, address.clone());
        let running = launchpad::home_at(None, &[], false, Some(before.clone()), address.clone());
        let toured = launchpad::home_at(None, &[], false, Some(after.clone()), address);
        for tab in [Tab::Chats, Tab::Needs, Tab::Team, Tab::Status, Tab::Config] {
            let mut tui = Tui::new(f::ADDRESS);
            tui.step(Told::Tab { tab });
            let plain = launchpad::build(&plain, &tui);
            let ordinary = temper_client_view_kit::nodes_text(plain.tree().nodes());
            for (name, root) in [("running", &running), ("tour reached", &toured)] {
                let view = launchpad::build(root, &tui);
                assert_eq!(temper_client_view_kit::nodes_text(view.tree().nodes()), ordinary, "{name}: {tab:?}");
            }
        }
    }
}
