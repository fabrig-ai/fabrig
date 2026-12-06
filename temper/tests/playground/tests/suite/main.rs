mod driver;
mod set_up;
mod tui;
mod walk;
mod world;

// A reconnect publishes Running before the ordinary read of .temper returns.
fn wait_for_home_ways(page: &mut temper_client_walk_world::web::Page, within: skein_lib::Duration) {
    page.wait_for_playground_ways(within).expect("the connected repository's ways have been read");
}
