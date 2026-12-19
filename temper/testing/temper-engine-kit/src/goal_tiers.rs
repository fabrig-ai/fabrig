//! A goal's tier: the check the project runs on a goal's own branch while the goal's changes keep landing in it,
//! and the red it tells the goal. Its workflow is the tier's (`tiers`): it takes ninety fake seconds, fails the
//! test ids the `failures` file of the commit it ran at lists, and passes when the file lists none. The goal's
//! branch is checked as its first change lands, and then once its span of twenty fake minutes has passed.
use crate::agents::live;
use crate::{D, Duration, Ready, TierRun, open, ready_with, timing};
use jig_domain_tasks as tasks;
use skein_fake_forge_domain::api as raw;
use std::sync::OnceLock;
use temper_engine_domain_world::tier_runs::{self, Tier};
use temper_engine_forge_world::translate;

static GOAL_TIERED: OnceLock<Ready> = OnceLock::new();

/// A deployment of its own whose project has a goal tier and no tier for main beyond its baseline, and whose
/// goals close once their work lands: a close job and a closer for each goal. Its baseline run has ended.
#[must_use]
pub fn deploy_goal_tiered() -> D {
    let mut d = open(GOAL_TIERED.get_or_init(|| {
        let mut limits = timing();
        limits.tier =
            Some(Tier { goals: true, wait: temper_engine_domain_forge_change::Wait::Landed, ..Tier::default() });
        limits.close_kind = Some(true);
        limits.goal_closer = true;
        ready_with(limits)
    }));
    d.pass(BASELINE);
    d
}

/// The time the tier's baseline run takes, with room for the forge to tell of it.
const BASELINE: Duration = Duration::from_secs(120);

/// How long the forge is given between looks at the tier's runs, and how many looks before the kit gives up.
const LOOK: Duration = Duration::from_secs(30);
const LOOKS: u32 = 120;

impl D {
    /// The goal tier's runs as the forge shows them, oldest first.
    #[must_use]
    pub fn goal_tier_runs(&self) -> Vec<TierRun> {
        tier_runs::workflow_runs(&self.world, b"goal.yml")
            .into_iter()
            .map(|run| TierRun {
                number: run.number,
                commit: run.commit,
                passed: run.conclusion.map(|conclusion| conclusion == raw::Conclusion::Success),
                only: run
                    .inputs
                    .iter()
                    .find(|(name, _)| name.as_ref() == b"temper_tests")
                    .map(|(_, tests)| String::from_utf8_lossy(tests).into_owned()),
            })
            .collect()
    }

    /// Let fake time pass, half a minute at a time, until the goal's tier has told the goal a red: the news it
    /// has heard so far, oldest first. Panics, saying what the deployment waits for, if none comes.
    pub fn pass_until_goal_tier_is_red(&mut self, goal: u64) -> Vec<String> {
        for _ in 0..LOOKS {
            let heard = self.red_heard(goal);
            if !heard.is_empty() {
                return heard;
            }
            self.pass(LOOK);
        }
        panic!("{}", self.waiting("the goal's tier told no red"));
    }

    /// A commit as the tier's news names it: its first twelve digits.
    #[must_use]
    pub fn short_commit(&self, commit: u64) -> String {
        let digits = temper_engine_domain_forge::commit_text(&translate::commit(commit));
        String::from_utf8_lossy(&digits[..12]).into_owned()
    }

    /// The red the goal's tier has told the goal so far, as news the goal heard, oldest first: its words.
    #[must_use]
    pub fn red_heard(&self, goal: u64) -> Vec<String> {
        live(&self.world, goal)
            .inbox
            .iter()
            .filter(|word| matches!(word.kind, tasks::MessageKind::News { .. }) && word.words.starts_with(b"Red on "))
            .map(|word| String::from_utf8_lossy(&word.words).into_owned())
            .collect()
    }
}
