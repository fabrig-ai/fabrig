//! A goal that holds its branch and asks for main's changes by the `change` tool's `merge`.
use crate::{D, Way, deploy};
use temper_engine_domain as engine;
use temper_engine_forge_world::translate;

/// A goal that holds its branch.
pub const TRAIN: Way = Way::project("train");

const WAYS: &[u8] = b"offer = ['train']\n";
const TRAIN_WAY: &[u8] = br#"headline = "Goal with a train"
start = "goal"
[tasks.goal]
executor = { agent = "goal" }
contract = "report"
holds = ["branch"]
lands = "whole"
into = "base"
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

/// A deployment whose project offers `TRAIN`.
#[must_use]
pub fn deploy_train() -> D {
    let mut d = deploy();
    d.add_way(&[
        (b".temper/ways.toml", WAYS),
        (b".temper/ways/train.toml", TRAIN_WAY),
        (b".temper/charters/goal.md", GOAL_WORDS),
        (b".temper/charters/implementer.md", BUILD_WORDS),
    ]);
    d
}

/// The goal asks for a change that takes main's changes at `commit` into its branch.
#[must_use]
pub fn catch_up_call(words: &str, commit: u64) -> engine::Tool {
    let call = engine::ChangeCall {
        landing: Some(engine::ChangeLanding::Goal),
        merge: Some(translate::commit(commit)),
        ..engine::ChangeCall::words(words.as_bytes().into(), None)
    };
    engine::Tool::Change { changes: Box::new([call]) }
}
