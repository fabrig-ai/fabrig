//! A goal whose three changes land together hears, for each, that it joined with its peers in their order, the
//! prefix it proves and the top it proves under, and where it landed: one line each, in that order.
//!
//! A port of `landing/news.rs`'s `a_members_goal_hears_joined_proving_and_landed_in_order`,
//! `every_batched_members_goal_hears_joined_with_its_ordered_peers` and the news half of
//! `a_batch_request_grants_every_prefix_and_each_goal_hears_its_own_prefix`.
//!
//! The port drops the words themselves, which the forge's `landing/news.rs` unit tests pin whole, the sealed
//! branches' names and holds (`forming` in the procedures' unit tests), the worker's request and the writer rows
//! the world keeps (`a_batch_request_grants_every_prefix_and_each_goal_hears_its_own_prefix`). It reads the goal's
//! activity, which is what the goal's person sees of the landing.
use temper_engine_kit::{Ask, GOAL, deploy_batching};

/// The number after `marker` in `line`.
fn number_after(line: &str, marker: &str) -> u64 {
    let rest = line.split_once(marker).unwrap_or_else(|| panic!("no {marker:?} in {line:?}")).1;
    rest.split(|c: char| !c.is_ascii_digit()).next().and_then(|digits| digits.parse().ok()).expect("a number")
}

/// The word after `marker` in `line`.
fn word_after<'a>(line: &'a str, marker: &str) -> &'a str {
    let rest = line.split_once(marker).unwrap_or_else(|| panic!("no {marker:?} in {line:?}")).1;
    rest.split([' ', ',']).next().expect("a word")
}

#[test]
fn a_goal_hears_each_change_of_its_batch_join_prove_and_land() {
    let mut d = deploy_batching();
    let goal = d.work(&GOAL, Ask::words("Make three fixes").file("a.md", "a").file("b.md", "b").file("c.md", "c"));
    d.hold_landings(true);
    d.run_until_quiet();
    d.hold_landings(false);
    d.run_until("the goal lands", |d| d.task(goal).done);
    let news = d.landing_news(goal);
    let [first, ..] = news.as_slice() else { panic!("the goal heard nothing") };
    let landing = number_after(first, "landing ");
    assert!(news.iter().all(|line| line.starts_with(&format!("landing {landing}: "))), "one landing: {news:#?}");
    let joined: Vec<&String> = news.iter().filter(|line| line.contains(" joined, into ")).collect();
    let changes: Vec<u64> = joined.iter().map(|line| number_after(line, "change ")).collect();
    assert_eq!(changes.len(), 3, "each change of the batch joined: {news:#?}");
    assert_eq!(news[..3], joined[..].iter().map(|line| (*line).clone()).collect::<Vec<_>>(), "joins come first");
    let mut prefixes = Vec::new();
    for (index, change) in changes.iter().enumerate() {
        let peers: Vec<String> = changes.iter().filter(|peer| *peer != change).map(ToString::to_string).collect();
        let expected = format!(
            "landing {landing}: change {change} joined, into org/repo main, round 1, with changes {}",
            peers.join(", ")
        );
        assert_eq!(news[index], expected, "a change joins with its peers in the batch's order");
        let proving = news
            .iter()
            .find(|line| line.starts_with(&format!("landing {landing}: change {change} proving at ")))
            .unwrap_or_else(|| panic!("change {change} proves: {news:#?}"));
        prefixes.push((*change, word_after(proving, "proving at ").to_owned(), proving.clone()));
    }
    let (_, top, _) = prefixes.last().expect("a top").clone();
    for (index, (change, prefix, proving)) in prefixes.iter().enumerate() {
        let base = word_after(proving, " on ");
        let under = if index + 1 == prefixes.len() { String::new() } else { format!(", under {top}") };
        let expected = format!("landing {landing}: change {change} proving at {prefix} on {base}{under}");
        assert_eq!(proving, &expected, "each proves at its own prefix, under the batch's top but the top itself");
        let landed = format!("landing {landing}: change {change} landed at {prefix}");
        assert_eq!(news.iter().filter(|line| **line == landed).count(), 1, "it lands at that prefix: {news:#?}");
        let at = |text: &str| news.iter().position(|line| line.contains(text)).expect("a line");
        assert!(at(" joined, ") < at(" proving at ") && at(" proving at ") < at(" landed at "), "in order");
    }
    for file in ["a.md", "b.md", "c.md"] {
        assert!(d.file(b"main", file.as_bytes()).is_some(), "{file} landed in main");
    }
}
