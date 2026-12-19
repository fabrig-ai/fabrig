//! A project's after-landing tier: the slow checks main runs once a change has landed, and the runs the forge
//! shows for them. A landing is verifying until a run clears it; a run whose tests fail blames the landings that
//! own them, and a later run that passes repairs the red.
//!
//! The tier's workflow is the domain world's (`tier_runs`): a run takes ninety fake seconds, fails the test ids
//! the `failures` file of its commit lists, and passes when the file lists none. The kit plays the runs to their
//! end as it plays everything else.
use crate::{D, Duration, OnceLock, Ready, open, ready_with, timing};
use skein_fake_forge_domain::api as raw;
use temper_engine_domain_forge::{self as forge_top, PanelStep};
use temper_engine_domain_world::forge_routes::StoryLimits;
use temper_engine_domain_world::tier_runs::{self, Tier};

/// The file whose content makes the tier's tests fail: a change that commits it as the file `failures` introduces two
/// failing tests.
pub const FAILING: &str = "suite.alpha\nsuite.beta\n";
/// The file whose content makes the tier's tests pass: a change that commits it as the file `failures` repairs them.
pub const PASSING: &str = "";

static TIERED: OnceLock<Ready> = OnceLock::new();

/// What the forge shows of one of the tier's runs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TierRun {
    /// The run's number on the forge.
    pub number: u64,
    /// The commit the run was dispatched at: a landing's merge, as its pull shows it.
    pub commit: u64,
    /// `None` while the run goes on; whether it passed once it ended.
    pub passed: Option<bool>,
    /// The test ids the run was asked to run alone, as a rerun of a red or a probe of one landing is.
    pub only: Option<String>,
}

fn tiered(tier: Tier) -> StoryLimits {
    let mut limits = timing();
    limits.tier = Some(tier);
    limits
}

/// A deployment of its own, from a ready one built once per process, whose project has one after-landing tier:
/// `slow`, judged over main, its landings cleared by the run that covers them. Its baseline run has ended.
#[must_use]
pub fn deploy_tiered() -> D {
    let mut d = open(TIERED.get_or_init(|| ready_with(tiered(Tier::default()))));
    // The tier judges main as it stands once it is set up: its baseline, which a landing is then judged against.
    d.pass(BASELINE);
    d
}

/// A deployment of its own, from the ready one `deploy_tiered` takes, whose project ends a change at its landing
/// and leaves the judging of main to the tier after landing. Its baseline run has not ended.
#[must_use]
pub fn deploy_ending_at_landing() -> D {
    let mut d = open(TIERED.get_or_init(|| ready_with(tiered(Tier::default()))));
    // The kit's home has no landing file of its own: where a change ends is the project's to say.
    d.add_way(&[(b".temper/landing.toml", b"[landing]\nwait = 'landed'\n")]);
    d
}

/// The time the tier's baseline run takes, with room for the forge to tell of it.
const BASELINE: Duration = Duration::from_secs(120);

/// A deployment like `deploy_tiered` whose runner never reports, and whose landings are given up as not cleared
/// once `bound_ms` fake milliseconds have passed. Not cached: only a test about the bound needs one.
#[must_use]
pub fn deploy_silent_tier(bound_ms: u64) -> D {
    let mut d = open(&ready_with(tiered(Tier { silent: true, ..Tier::default() })));
    // The kit's home has no landing file of its own: the bound is the project's to say.
    let file = format!("[landing]\nverification_bound_ms = {bound_ms}\n");
    d.add_way(&[(b".temper/landing.toml", file.as_bytes())]);
    d
}

/// How long the forge is given between looks at its runs, and how many looks before the kit gives up.
const LOOK: Duration = Duration::from_secs(30);
const LOOKS: u32 = 120;

impl D {
    /// Let the tier's runs play to their end: time passes, half a minute at a time, until a run has been made at the
    /// last landing, every run has ended, and two looks in a row found no new one. The deployment's own work goes
    /// on as time passes; call `run_until_quiet` first to have the landings made.
    pub fn play_tier_runs(&mut self) {
        let landed = self.pulls().iter().filter_map(|pull| pull.merged).max().unwrap_or(0);
        let mut calm = 0;
        for _ in 0..LOOKS {
            let before = self.tier_runs().len();
            self.pass(LOOK);
            let runs = self.tier_runs();
            let still = runs.len() == before
                && runs.iter().any(|run| run.commit >= landed)
                && runs.iter().all(|run| run.passed.is_some());
            calm = if still { calm + 1 } else { 0 };
            if calm == 2 {
                return;
            }
        }
        panic!("{}", self.waiting("the tier's runs did not end"));
    }

    /// The tier's runs as the forge shows them, oldest first.
    #[must_use]
    pub fn tier_runs(&self) -> Vec<TierRun> {
        tier_runs::runs(&self.world)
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

    /// The statuses the forge shows at the commit `commit` (a landing's merge, as its pull shows it), as the tier
    /// and its parts posted them, oldest first.
    #[must_use]
    pub fn statuses_at(&self, commit: u64) -> Vec<raw::Status> {
        match self.world.fake.inspect(&self.world.fake_env.limits, b"org/repo", &raw::Read::Statuses { commit }) {
            Ok(raw::Answer::Statuses(statuses)) => statuses.into_vec(),
            other => panic!("no statuses at {commit}: {other:?}"),
        }
    }

    /// The comments the forge shows on the home repository's pull `pull`, oldest first.
    #[must_use]
    pub fn comments_on(&self, pull: u64) -> Vec<raw::Comment> {
        match self.world.fake.inspect(
            &self.world.fake_env.limits,
            b"org/repo",
            &raw::Read::Comments { number: pull, since: None },
        ) {
            Ok(raw::Answer::Comments(comments)) => comments.into_vec(),
            other => panic!("no comments on {pull}: {other:?}"),
        }
    }

    /// What the change's page says of its landing's tier, one line for each tier that judges it: the run, and the
    /// tests that run owns while the landing is red. Empty before the change has landed or when no tier judges it.
    pub fn tier_lines(&mut self, change: u64) -> Vec<String> {
        let sign_in = self.world.signed_in.expect("deployment owner signed in");
        let project = crate::palette::HOME;
        let Some(forge_top::Document::Change(panel)) = self.world.oracle_document(sign_in, project, change) else {
            return Vec::new();
        };
        match panel.step {
            PanelStep::Verifying { tiers, .. } | PanelStep::Red { tiers, .. } | PanelStep::Cleared { tiers, .. } => {
                tiers.iter().map(|line| String::from_utf8_lossy(line).into_owned()).collect()
            }
            _ => Vec::new(),
        }
    }
}
