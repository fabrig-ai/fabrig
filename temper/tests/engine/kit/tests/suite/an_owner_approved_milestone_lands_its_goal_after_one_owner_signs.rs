//! A milestone way whose goals land only after an owner approves them: the goal's landing waits on its pull until
//! the owner's approval, and then the goal's file is in main.
//!
//! A port of `gallery/milestones.rs`'s `owner_approved_milestone_lands_after_one_owner_signs`. The port drops the
//! landing's drawn path, its approval counts and the closer's tasks, and takes the way by `add_way`, not as a
//! fixture of the gallery world. It keeps what a person sees: the goal ended only after the approval, and the file
//! in main. `milestone_started_with_owner_two_waits_for_both_owners` stays in the world: the kit has no word to
//! start work with a count of owners asked, and its two-owner rule is told by the sensitive-paths story.
use temper_engine_kit::{Ask, GOAL, LinkAccountAnswer, Way, deploy};

const FORGE: u16 = 1;
const WAY: &[u8] = br#"
format = 1
headline = "Design first; each goal lands when an owner approves it"
start = "milestone"

[tasks.milestone]
executor = "gathering"
gathers = "goal"

[tasks.goal]
contract = "report"
holds = ["branch"]
lands = "whole"
into = "base"
gates = []
landing = { ci = true, up_to_date = true, approvals = [{ role = "owner", people = 1, freshness = "clean" }] }
delegates = { change = { at_most = 40 } }

[tasks.goal.executor]
agent = "goal"                      # the goal charter whole: designer on its first run, coordinator after
model = "claude-opus-5-5"
effort = "xhigh"

[tasks.change]
executor = "change"
into = "parent"
producer = "build"
gates = ["review"]
landing = { ci = false, up_to_date = false }

[tasks.build]
executor = { agent = "implementer", model = "gpt-6.2-sol", effort = "high" }
contract = "change"

[tasks.review]
executor = { agent = "reviewer" }
contract = "verdict"
"#;
const OFFER: &[u8] = b"offer = [\"owner-approved-milestone\"]\ndefault = \"owner-approved-milestone\"\n";
const BUILD: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild what is asked.\n";
const REVIEW: &[u8] = b"+++\nsettings = 'reviewer'\n+++\nReview what is built.\n";
const GOAL_CHARTER: &[u8] = b"+++\nsettings = 'goal'\n+++\nCoordinate the goal.\n";

#[test]
fn an_owner_approved_milestone_lands_its_goal_after_one_owner_signs() {
    let mut d = deploy();
    let _bot = d.forgejo_user("bot", false);
    let ada = d.forgejo_user("ada", false);
    d.forge_web(FORGE, "https://forgejo.test");
    assert_eq!(d.keep_link_client(FORGE, "link-client"), LinkAccountAnswer::ClientKept);
    let owner = d.owner();
    assert!(matches!(d.link_forge_account(owner, FORGE, ada), LinkAccountAnswer::Linked { .. }));
    d.add_way(&[
        (b".temper/ways.toml", OFFER),
        (b".temper/ways/owner-approved-milestone.toml", WAY),
        (b".temper/charters/implementer.md", BUILD),
        (b".temper/charters/reviewer.md", REVIEW),
        (b".temper/charters/goal.md", GOAL_CHARTER),
    ]);
    let milestone = d.work(&Way::project("owner-approved-milestone"), Ask::words("Ship the examples"));
    let goal = d.work(
        &GOAL,
        Ask::words("Add a second example").file("examples/second.md", "A second clear example.\n").into(milestone),
    );
    d.run_until_quiet();
    assert!(!d.task(goal).done, "the goal waits for an owner: {:?}", d.task(goal).phase);
    assert_eq!(d.file(b"main", b"examples/second.md"), None);
    let pull = d.pulls().last().expect("the goal's pull").number;
    d.approve(pull, ada);
    d.run_until_quiet();
    assert!(d.task(goal).done, "the owner's approval lands the goal: {:?}", d.task(goal).phase);
    assert_eq!(d.file(b"main", b"examples/second.md").as_deref(), Some(b"A second clear example.\n".as_slice()));
    d.close();
}
