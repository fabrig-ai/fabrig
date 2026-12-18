//! A goal held while main moves under it: the project's own ways for it, and the word that plays it.
//!
//! A catch-up follows a landing into the goal's base, not an owner's push to main, and only where the goal's
//! recipe asks `catch_up = "after-each-landing"`: the stock goal way does not. The world plays "main moves
//! under a held goal" as a change landing in main while the goal's own change waits in the queue behind it.
use crate::{Ask, D, Way, deploy};

/// A goal that holds its branch and is caught up after each landing into main.
pub const HELD: Way = Way::project("held");
/// A change straight into main.
pub const PLAIN: Way = Way::project("plain");

const WAYS: &[u8] = b"offer = ['held', 'plain']\n";
const HELD_WAY: &[u8] = br#"headline = "Held goal"
start = "goal"
[tasks.goal]
executor = { agent = "goal" }
contract = "report"
holds = ["branch"]
lands = "whole"
into = "base"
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
const PLAIN_WAY: &[u8] = br#"headline = "Plain change"
start = "change"
[tasks.change]
executor = "change"
producer = "build"
landing = { ci = false, up_to_date = false }
[tasks.build]
executor = { agent = "implementer" }
contract = "change"
"#;
const CHAT_WORDS: &[u8] = b"+++\nsettings = 'chat'\n+++\nTalk it through, then offer the work.\n";
const GOAL_WORDS: &[u8] = b"+++\nsettings = 'goal'\n+++\nCoordinate this project's goals.\n";
const BUILD_WORDS: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild what is asked.\n";

/// A deployment whose project offers `HELD` and `PLAIN`.
#[must_use]
pub fn deploy_catching_up() -> D {
    let mut d = deploy();
    d.add_way(&[
        (b".temper/ways.toml", WAYS),
        (b".temper/ways/held.toml", HELD_WAY),
        (b".temper/ways/plain.toml", PLAIN_WAY),
        (b".temper/charters/goal.md", GOAL_WORDS),
        (b".temper/charters/implementer.md", BUILD_WORDS),
    ]);
    d
}

/// A deployment whose chats may offer `HELD`: a goal that takes the offered branch, words and all.
#[must_use]
pub fn deploy_catching_up_offered() -> D {
    let mut d = deploy_catching_up();
    let held = [b"takes = ['words', 'branch']\n".as_slice(), HELD_WAY].concat();
    d.add_way(&[(b".temper/ways/held.toml", &held), (b".temper/charters/chat.md", CHAT_WORDS)]);
    d
}

impl D {
    /// Main moves under a held goal: a `PLAIN` change `main` and a `HELD` goal `goal` are both ready to land,
    /// the change first in the queue. Landings are then released, so the change lands in main while the goal's
    /// change is still to land in its branch. Returns the goal and the change. The deployment is not yet quiet
    /// again: tell more with `next` before `run_until_quiet`.
    pub fn goal_held_while_main_moves(&mut self, goal: Ask, main: Ask) -> (u64, u64) {
        self.hold_landings(true);
        let change = self.work(&PLAIN, main);
        let goal = self.work(&HELD, goal);
        self.run_until_quiet();
        self.hold_landings(false);
        (goal, change)
    }
}
