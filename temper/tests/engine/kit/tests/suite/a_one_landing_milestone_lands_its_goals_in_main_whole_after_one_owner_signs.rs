//! A one-landing milestone gathers its goals on the milestone's own branch and lands them in main whole, once the
//! person concludes it and an owner approves the landing.
//!
//! A port of `gallery/milestones.rs`'s `one_landing_milestone_lands_its_branch_whole`. The port drops the unrelated
//! change, the catch-up of the milestone's branch to it, the closer's report and the milestone row's totals; it
//! also takes the way by `add_way`, not as a fixture of the gallery world. It keeps what a person sees: main has
//! none of the goals' files until the conclusion and the owner's approval, and then has them all.
use temper_engine_kit::{Ask, GOAL, LinkAccountAnswer, Way, deploy};

const FORGE: u16 = 1;
const WAY: &[u8] = br#"
format = 1
headline = "One big landing: goals gather on the milestone's branch"
start = "milestone"

[tasks.milestone]
executor = "gathering"
gathers = "goal"
holds = ["branch"]
lands = "whole"
into = "base"
gates = []
catch_up = "after-each-landing"
landing = { ci = true, up_to_date = true, approvals = [{ role = "owner", people = 1, freshness = "clean" }] }

[tasks.goal]
executor = { agent = "goal" }
contract = "report"
holds = ["branch"]
lands = "whole"
into = "parent"
gates = ["review"]
landing = { ci = true, up_to_date = true }
delegates = { change = { at_most = 40 } }

[tasks.change]
executor = "change"
into = "parent"
producer = "build"
gates = []
landing = { ci = false, up_to_date = false }

[tasks.build]
executor = { agent = "implementer" }
contract = "change"

[tasks.review]
executor = { agent = "reviewer" }
contract = "verdict"
"#;
const OFFER: &[u8] = b"offer = [\"one-landing-milestone\"]\ndefault = \"one-landing-milestone\"\n";
const BUILD: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild what is asked.\n";
const REVIEW: &[u8] = b"+++\nsettings = 'reviewer'\n+++\nReview what is built.\n";
const GOAL_CHARTER: &[u8] = b"+++\nsettings = 'goal'\n+++\nCoordinate the goal.\n";

#[test]
fn a_one_landing_milestone_lands_its_goals_in_main_whole_after_one_owner_signs() {
    let mut d = deploy();
    let _bot = d.forgejo_user("bot", false);
    let ada = d.forgejo_user("ada", false);
    d.forge_web(FORGE, "https://forgejo.test");
    assert_eq!(d.keep_link_client(FORGE, "link-client"), LinkAccountAnswer::ClientKept);
    let owner = d.owner();
    assert!(matches!(d.link_forge_account(owner, FORGE, ada), LinkAccountAnswer::Linked { .. }));
    d.add_way(&[
        (b".temper/ways.toml", OFFER),
        (b".temper/ways/one-landing-milestone.toml", WAY),
        (b".temper/charters/implementer.md", BUILD),
        (b".temper/charters/reviewer.md", REVIEW),
        (b".temper/charters/goal.md", GOAL_CHARTER),
    ]);
    let milestone = d.work(&Way::project("one-landing-milestone"), Ask::words("Ship the examples together"));
    let first =
        d.work(&GOAL, Ask::words("Add the first example").file("examples/first.md", "First.\n").into(milestone));
    let second =
        d.work(&GOAL, Ask::words("Add the second example").file("examples/second.md", "Second.\n").into(milestone));
    d.run_until_quiet();
    assert!(d.task(first).done && d.task(second).done, "both goals landed on the milestone's branch");
    assert_eq!(d.file(b"main", b"examples/first.md"), None, "main has none of the goals' files yet");
    d.conclude(milestone);
    d.run_until_quiet();
    assert!(!d.task(milestone).done, "the milestone's landing waits for an owner: {:?}", d.task(milestone).phase);
    assert_eq!(d.file(b"main", b"examples/first.md"), None);
    let pull = d.pulls().last().expect("the milestone's pull").number;
    d.approve(pull, ada);
    d.run_until_quiet();
    assert!(d.task(milestone).done, "the owner's approval lands the milestone: {:?}", d.task(milestone).phase);
    for (path, words) in [("examples/first.md", "First.\n"), ("examples/second.md", "Second.\n")] {
        assert_eq!(d.file(b"main", path.as_bytes()).as_deref(), Some(words.as_bytes()), "{path} is in main");
    }
    d.close();
}
