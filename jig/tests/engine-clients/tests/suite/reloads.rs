//! A page's load gives back what the page before it held: its watches end and its stream's place is free.
use jig_engine_clients_world::fixtures::{self, Peer};

#[test]
fn repeated_loads_each_end_the_cut_streams_watches_and_free_its_place() {
    let small = jig_protocol_config_fixtures::small();
    let mut peer = Peer::signed_in(&fixtures::settings(), fixtures::FIRST_SIGN_IN);
    // The small profile holds two streams at once: more loads than it holds, and than the party's room, all open.
    let loads = small.core.views.watchers_per_party + 2;
    for _ in 0..loads {
        let stream = peer.open_stream();
        let watcher = peer.open_watch(stream, &fixtures::me_subject());
        peer.cut_stream(stream);
        assert!(peer.unwatched(watcher), "the cut stream's watch is ended for the engine");
        while peer.take_party().is_some() {}
    }
}
