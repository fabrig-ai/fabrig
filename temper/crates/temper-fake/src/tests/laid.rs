//! Lay the forge from the typed seed, then read the ordinary forge state.

use core::net::{Ipv4Addr, SocketAddr};
use jig_domain_contract::settings::Budgets;
use jig_domain_core_vocabulary::numbers::Counters;
use skein_fake_forge_domain::{self as fake, api as f};
use skein_fake_peers::forge::Forge;
use skein_lib::{Duration, Env, Queue, Time, Wall, bytes::copy_of};
use temper_engine_domain_forge_vocabulary::playground_story::{
    ChatKind, PieceState, Requester, Seed, SeedChat, SeedCheck, SeedFile, SeedOffer, SeedPiece, SeedResult, SeedTimes,
};
use temper_engine_domain_settings::playground::laying::{self, Forged, ForgedChange, Numbers};

use crate::{laid, whiteboard};

const REPO: &[u8] = b"playground/whiteboard";
const MAIN: &[u8] = b"main";
const FIRST: &[u8] = b"readme";
const PRODUCER: &[u8] = b"readme/build";
const GOAL: &[u8] = b"svg";
const GOAL_CHANGE: &[u8] = b"svg/change";
const SECOND: &[u8] = b"viewers";
const CHECKING: &[u8] = b"cursor";
const CHAT: &[u8] = b"translations-chat";
const LAND: &[u8] = b"translations";
const ASKING: &[u8] = b"conflict";
const HOME_FILE: &[u8] = b"LICENSE";
const FIRST_FILE: (&[u8], &[u8]) = (b"README.md", b"Draw in a shared board.\n");
const GOAL_FILE: (&[u8], &[u8]) = (b"client/src/svg.ts", b"// Export the board.\n");
const SECOND_FILE: (&[u8], &[u8]) = (b"client/src/viewers.ts", b"// List the viewers.\n");
const CURSOR_FILE: (&[u8], &[u8]) = (b"client/src/ui/cursors.ts", b"// Repair the cursor at high zoom.\n");
const LAND_FILE: (&[u8], &[u8]) = (b"client/src/i18n/ja.json", b"{}\n");
const FIRST_LANDED_AGO: u64 = 80;
const FIRST_PUSHED_AGO: u64 = 85;
const GOAL_CHANGE_LANDED_AGO: u64 = 70;
const GOAL_LANDED_AGO: u64 = 60;
const SECOND_LANDED_AGO: u64 = 50;
const LINT_PASSED_AGO: u64 = 15;
const CURSOR_LEFT: Duration = Duration::from_secs(8);
const LAND_LEFT: Duration = Duration::from_secs(40);
// Whiteboard seeds issues 12 through 14; this fixture lays six PRs after them.
const FIRST_PULL: u64 = 15;
const CHANGE_COUNT: usize = 6;

fn file((path, content): (&[u8], &[u8])) -> Box<[SeedFile]> {
    Box::new([SeedFile { path: copy_of(path), content: copy_of(content) }])
}

fn times(created: u64, activity: u64) -> SeedTimes {
    SeedTimes { created: Duration::from_secs(created), activity: Duration::from_secs(activity) }
}

fn piece(name: &[u8], way: &[u8], requester: Requester, times: SeedTimes, state: PieceState) -> SeedPiece {
    SeedPiece {
        name: copy_of(name),
        way: copy_of(way),
        title: copy_of(name),
        words: copy_of(b"Work on the board"),
        requester,
        after: Box::new([]),
        spend: None,
        conversation: Box::new([]),
        times,
        state,
    }
}

fn landed(files: (&[u8], &[u8])) -> PieceState {
    PieceState::Landed { files: file(files), report: None }
}

fn checking(files: (&[u8], &[u8]), left: Duration) -> PieceState {
    PieceState::Checking {
        files: file(files),
        checks: Box::new([
            SeedCheck::Passed { ago: Duration::from_secs(LINT_PASSED_AGO) },
            SeedCheck::Running { left },
            SeedCheck::Blocked,
        ]),
    }
}

fn seed() -> Seed {
    let chat = SeedChat {
        name: copy_of(CHAT),
        kind: ChatKind::Copy,
        words: copy_of(b"Translate board labels."),
        conversation: Box::new([]),
        offer: Some(SeedOffer {
            way: copy_of(b"land"),
            title: copy_of(LAND),
            words: copy_of(b"Land the labels."),
            accepted: true,
        }),
        times: times(38, 22),
    };
    Seed {
        chats: Box::new([chat]),
        // Numbered with the parent goal first and the second main landing out of chronological order.
        pieces: Box::new([
            piece(SECOND, b"change", Requester::Person, times(90, SECOND_LANDED_AGO), landed(SECOND_FILE)),
            piece(
                GOAL,
                b"goal",
                Requester::Person,
                times(100, GOAL_LANDED_AGO),
                PieceState::Landed { files: Box::new([]), report: Some(copy_of(b"SVG export landed.")) },
            ),
            piece(
                GOAL_CHANGE,
                b"change",
                Requester::Piece(copy_of(GOAL)),
                times(94, GOAL_CHANGE_LANDED_AGO),
                landed(GOAL_FILE),
            ),
            piece(FIRST, b"change", Requester::Person, times(110, FIRST_LANDED_AGO), landed(FIRST_FILE)),
            piece(
                PRODUCER,
                b"build",
                Requester::Piece(copy_of(FIRST)),
                times(105, FIRST_PUSHED_AGO),
                PieceState::Ended { result: SeedResult::Change },
            ),
            piece(CHECKING, b"change", Requester::Person, times(45, 19), checking(CURSOR_FILE, CURSOR_LEFT)),
            piece(LAND, b"land", Requester::Chat(copy_of(CHAT)), times(21, 20), checking(LAND_FILE, LAND_LEFT)),
            piece(
                ASKING,
                b"goal",
                Requester::Person,
                times(41, 12),
                PieceState::Asking {
                    question: copy_of(b"Which conflict policy?"),
                    choices: Box::new([copy_of(b"Keep both")]),
                    card_question: Box::new([]),
                    why: Box::new([]),
                },
            ),
        ]),
        triager: None,
        brief: None,
    }
}

struct World {
    forge: Forge,
    env: Env<fake::Config>,
    seed: Seed,
    numbers: Numbers,
}

impl World {
    fn new() -> Self {
        let screenplay = whiteboard::load().expect("Whiteboard screenplay");
        let doc = screenplay
            .forge(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), b"/whiteboard/admin-token")
            .expect("forge document");
        let (forge, _) = doc.seed(13);
        let env = Env {
            now: Time::from_nanos(Duration::from_secs(6_000).as_nanos()),
            wall: Wall::from_nanos(Duration::from_secs(700_000).as_nanos()),
            limits: forge.config.clone(),
        };
        let seed = seed();
        let deployment = Counters::bootstrap([1; 16], Budgets::Off).deployment();
        let numbers = laying::number(&seed, &deployment);
        Self { forge, env, seed, numbers }
    }

    fn lay(&mut self) -> Result<Forged, crate::Refusal> {
        laid::forge(&mut self.forge.domain, &self.env, REPO, &self.seed, &self.numbers)
    }

    fn ready() -> (Self, Forged) {
        let mut world = Self::new();
        let forged = world.lay().expect("numbered seed lays on Whiteboard");
        (world, forged)
    }

    fn read(&self, read: f::Read) -> Result<f::Answer, f::Error> {
        self.forge.domain.inspect(&self.env.limits, REPO, &read)
    }

    fn branch(&self, name: &[u8]) -> Option<u64> {
        self.forge.domain.branch(REPO, name)
    }

    fn named_branch(&self, piece: &[u8]) -> &[u8] {
        self.numbers.branch(piece).expect("numbered branch")
    }

    fn object(&self, id: u64) -> &fake::Object {
        self.forge.domain.object(id).expect("kept commit")
    }

    fn jobs(&self, head: u64) -> Box<[f::Job]> {
        let unit = self.forge.domain.check_run(REPO, head, b"unit").expect("unit has a run");
        let f::Answer::Jobs(jobs) = self.read(f::Read::Jobs { run: unit.run }).expect("run jobs") else {
            unreachable!("job rows")
        };
        jobs
    }
}

#[expect(clippy::disallowed_methods, reason = "the test looks up its facts by fixture name")]
fn change<'a>(forged: &'a Forged, name: &[u8]) -> &'a ForgedChange {
    forged.changes.iter().find(|row| row.name.as_ref() == name).expect("one forged answer by name")
}

fn count(commit: [u8; 32]) -> u64 {
    fake::commit_count(&commit).expect("fake commit id")
}

fn merge(change: &ForgedChange) -> u64 {
    count(change.merge.expect("landed merge"))
}

#[test]
fn laid_history_lands_goal_changes_before_their_goals() {
    let mut world = World::new();
    let home = world.branch(MAIN).expect("seed home");
    let forged = world.lay().expect("numbered seed lays on Whiteboard");
    let first = change(&forged, FIRST);
    let child = change(&forged, GOAL_CHANGE);
    let goal = change(&forged, GOAL);
    let second = change(&forged, SECOND);

    assert_eq!(count(forged.home), home);
    assert_eq!(world.object(home).parent, None);
    assert_eq!(world.branch(MAIN), Some(merge(second)));
    for (row, base, ago) in [
        (first, home, FIRST_LANDED_AGO),
        (child, merge(first), GOAL_CHANGE_LANDED_AGO),
        (goal, merge(first), GOAL_LANDED_AGO),
        (second, merge(goal), SECOND_LANDED_AGO),
    ] {
        assert_eq!(count(row.base), base);
        let object = world.object(merge(row));
        assert_eq!((object.parent, object.merge_parent), (Some(base), Some(count(row.head))));
        assert_eq!(object.time, world.env.wall.as_secs().saturating_sub(ago));
    }
    for (row, (path, content)) in [(first, FIRST_FILE), (child, GOAL_FILE), (second, SECOND_FILE)] {
        let object = world.object(count(row.head));
        assert_eq!((object.parent, object.merge_parent), (Some(count(row.base)), None));
        assert_eq!(object.tree.get(path).expect("head file").as_ref(), content);
    }
    assert_eq!(world.object(count(first.head)).time, world.env.wall.as_secs().saturating_sub(FIRST_PUSHED_AGO),);
    assert_eq!(count(goal.head), merge(child));
    let tree = &world.object(merge(second)).tree;
    for (path, content) in [FIRST_FILE, GOAL_FILE, SECOND_FILE] {
        assert_eq!(tree.get(path).expect("landed file").as_ref(), content);
    }
    assert_eq!(tree.get(HOME_FILE), world.object(home).tree.get(HOME_FILE));
    assert!(!tree.contains_key(LAND_FILE.0), "checking work is not on main");
}

#[test]
fn laid_pulls_keep_their_heads_bases_and_merge_commits() {
    let (world, forged) = World::ready();
    let entries = [
        (FIRST, MAIN, f::State::Closed),
        (GOAL_CHANGE, world.named_branch(GOAL), f::State::Closed),
        (GOAL, MAIN, f::State::Closed),
        (SECOND, MAIN, f::State::Closed),
        (CHECKING, MAIN, f::State::Open),
        (LAND, MAIN, f::State::Open),
    ];
    assert_eq!(forged.changes.len(), CHANGE_COUNT);
    for ((name, base, state), number) in entries.into_iter().zip(FIRST_PULL..) {
        let row = change(&forged, name);
        let f::Answer::Pull(pull) = world.read(f::Read::Pull { number }).expect("laid PR") else {
            unreachable!("pull")
        };
        let branch = world.named_branch(name);
        assert_eq!(row.pull, number);
        assert_eq!((&*pull.head, &*pull.base, pull.commit, pull.state), (branch, base, count(row.head), state));
        match state {
            f::State::Closed => {
                assert_eq!(pull.merged, Some(merge(row)));
                assert_eq!(world.branch(branch), None);
            }
            f::State::Open => {
                assert_eq!(pull.merged, None);
                assert_eq!(row.merge, None);
                assert_eq!(pull.base_commit, Some(count(row.base)));
                assert_eq!(world.branch(branch), Some(count(row.head)));
            }
        }
    }
}

#[test]
fn the_land_head_is_shared_with_its_copy_chat() {
    let (world, forged) = World::ready();
    let land = change(&forged, LAND);
    for marker in *b"po" {
        let branch = world.numbers.workspace_branch(&world.seed, CHAT, marker);
        assert_eq!(world.branch(&branch), Some(count(land.head)));
    }
    let tree = &world.object(count(land.head)).tree;
    assert_eq!(tree.get(LAND_FILE.0).expect("offered file").as_ref(), LAND_FILE.1);
    assert_eq!(world.branch(world.named_branch(ASKING)), world.branch(MAIN));
}

#[test]
fn checks_read_as_passed_running_or_waiting_as_seeded() {
    let (world, forged) = World::ready();
    for name in [FIRST, GOAL_CHANGE, GOAL, SECOND] {
        let head = count(change(&forged, name).head);
        let jobs = world.jobs(head);
        let [lint, unit, e2e] = jobs.as_ref() else { unreachable!("three Whiteboard CI contexts") };
        for (job, context) in [(lint, b"lint".as_slice()), (unit, b"unit"), (e2e, b"e2e")] {
            assert_eq!(job.name.as_ref(), context);
            assert_eq!(job.conclusion, Some(f::Conclusion::Success));
        }
    }
    let head = count(change(&forged, CHECKING).head);
    let jobs = world.jobs(head);
    let [lint, unit, e2e] = jobs.as_ref() else { unreachable!("three Whiteboard CI contexts") };
    assert_eq!(lint.conclusion, Some(f::Conclusion::Success));
    assert!(running(unit), "unit running");
    assert_eq!(e2e.wait, Some(f::JobWait::Needs));
    assert_eq!(world.forge.domain.next_deadline(), Some(world.env.now.saturating_add(CURSOR_LEFT)));
}

#[test]
fn the_laid_running_job_passes_and_starts_its_successor() {
    let (mut world, forged) = World::ready();
    world.env.now = world.env.now.saturating_add(CURSOR_LEFT).saturating_add(Duration::from_nanos(1));
    fake::fire(&mut world.forge.domain, &world.env, &mut Queue::uncapped());

    let jobs = world.jobs(count(change(&forged, CHECKING).head));
    let [_, unit, e2e] = jobs.as_ref() else { unreachable!("three Whiteboard CI contexts") };
    assert_eq!(unit.conclusion, Some(f::Conclusion::Success));
    assert_eq!(e2e.wait, None);
    assert!(running(e2e), "e2e started");
}

#[expect(clippy::disallowed_methods, reason = "the test breaks a fixture by name")]
#[test]
fn a_refused_lay_call_names_the_entry_and_stops() {
    let mut world = World::new();
    let broken = world.seed.pieces.iter_mut().find(|piece| piece.name.as_ref() == CHECKING).expect("checking fixture");
    broken.title = Box::new([]); // `lay::item` refuses an empty title; the preceding commit call permits it.
    let refusal = world.lay().expect_err("the broken pull must be refused");
    assert_eq!(refusal.line().as_ref(), b"pieces.cursor: forge refused the pull request\n");
    assert_eq!(world.branch(world.named_branch(LAND)), None, "no later checking head");
    assert_eq!(world.branch(world.named_branch(ASKING)), None, "no later goal branch");
}

#[expect(clippy::disallowed_methods, reason = "the test checks the workflow step among the ordinary job steps")]
fn running(job: &f::Job) -> bool {
    job.steps.iter().any(|step| step.status == f::StepStatus::Running)
}

#[test]
#[ignore = "wall timing diagnostic"]
#[expect(
    clippy::print_stderr,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "the ignored diagnostic reports only its wall timing"
)]
fn forge_timing() {
    let mut world = World::new();
    let start = std::time::Instant::now();
    let forged = world.lay();
    let elapsed = start.elapsed().as_nanos();
    eprintln!("timing forge: wall_ns={elapsed}");
    forged.expect("timed laying completes");
}
