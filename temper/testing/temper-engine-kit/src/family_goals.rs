//! A held goal that makes a child goal and a change of its own, and a child that is caught up with the goal's
//! branch after each landing there.
//!
//! The scripted goal makes both by one `Act::Call` (`child_goal`, `own_change`): the child goal's run waits, and
//! the change's implementer delivers its files.
use crate::{D, Way, deploy};
use temper_engine_domain as engine;

/// A goal that holds its branch and makes a child goal and changes into it.
pub const FAMILY: Way = Way::project("family");

const WAYS: &[u8] = b"offer = ['family']\n";
const FAMILY_WAY: &[u8] = br#"headline = "Goal with a child goal"
start = "goal"
[tasks.goal]
executor = { agent = "goal" }
contract = "report"
holds = ["branch"]
lands = "whole"
into = "base"
gates = []
landing = { ci = false, up_to_date = false }
delegates = { change = {}, child = {} }
[tasks.child]
executor = { agent = "goal" }
contract = "report"
holds = ["branch"]
lands = "whole"
into = "parent"
catch_up = "after-each-landing"
gates = []
landing = { ci = false, up_to_date = false }
delegates = { change = {} }
[tasks.change]
executor = "change"
into = "parent"
producer = "build"
landing = { ci = false, up_to_date = false }
[tasks.build]
executor = { agent = "implementer" }
contract = "change"
"#;
const GOAL_WORDS: &[u8] = b"+++\nsettings = 'goal'\n+++\nCoordinate this project's goals.\n";
const BUILD_WORDS: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild what is asked.\n";

/// A deployment whose project offers `FAMILY`.
#[must_use]
pub fn deploy_family() -> D {
    let mut d = deploy();
    d.add_way(&[
        (b".temper/ways.toml", WAYS),
        (b".temper/ways/family.toml", FAMILY_WAY),
        (b".temper/charters/goal.md", GOAL_WORDS),
        (b".temper/charters/implementer.md", BUILD_WORDS),
    ]);
    d
}

/// The goal asks for a child goal, which is caught up with the goal's branch after each landing there.
#[must_use]
pub fn child_goal(words: &str) -> engine::Tool {
    engine::Tool::Goal {
        work: engine::RoleWork::default(),
        words: words.as_bytes().into(),
        recipe: Some(b"child".as_slice().into()),
        advisor: false,
        agree: false,
    }
}

/// The goal asks for a change of its own, landing in its branch.
#[must_use]
pub fn own_change(words: &str) -> engine::Tool {
    engine::Tool::Change { changes: Box::new([engine::ChangeCall::words(words.as_bytes().into(), None)]) }
}
