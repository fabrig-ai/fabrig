//! A branch handed to the stock `land` way lands once CI passes, with no review asked: by the stock's own landing
//! and with a home landing file that lands by queue.
//! A port of `landing_file.rs`'s `stock_land_lands_after_ci_without_a_review`.
//!
//! The port drops the change row's gates, verdicts and CI head, and the counts of the world's assignments and
//! tasks. It keeps what a person sees: the change ends done, its file is in main, and it has no delegate, no
//! producer and no reviewer.
use temper_engine_kit::{Ask, LAND, deploy};

const BY_QUEUE: &[u8] = b"[landing]\nby = 'queue'\n";

#[test]
fn stock_land_lands_after_ci_without_a_review() {
    for file in [None, Some(BY_QUEUE)] {
        let mut d = deploy();
        if let Some(body) = file {
            d.add_way(&[(b".temper/landing.toml", body)]);
        }
        let task = d.work(&LAND, Ask::words("Land the docs").branch("docs/handed").file("docs/example.md", "Handed"));
        d.run_until_quiet();
        let view = d.task(task);
        assert!(view.done, "the landing ended done with {file:?}: {:?}", view.result);
        assert_eq!(d.file(b"main", b"docs/example.md").as_deref(), Some(b"Handed".as_slice()));
        assert!(d.children(task).is_empty(), "no review was asked with {file:?}");
        assert_eq!(d.runs(task), 0, "no run of the change was made with {file:?}");
        d.close();
    }
}
