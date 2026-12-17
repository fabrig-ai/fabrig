//! A turn landing's prepare job through both domains (temper/docs/design/domain/landing-prepare.md, 1.4).
use super::{Duration, Key, VecDeque, World, engine, host, link, merge_job, tasks, worker};
use temper_engine_domain_forge::{LandingRow, Stored, commit_text, history::What};
use temper_engine_domain_forge_change::State;
use temper_engine_domain_forge_landing::Member;
use temper_fake_checkout::git::Remote;
use temper_worker_checkout_world::translate::{fake, path};
use worker::checkout::{HookKind, Left, PreMerge, PreMergeAnswer, PreMergeNote};

const REMOTE: &[u8] = b"org/repo";
const FILE: &[u8] = b"FILE";
const CONFIG_PATH: &[u8] = b".temper/hooks/config.toml";
const CONFIG: &[u8] = b"[merge]\ntimeout_seconds = 60\n";
const HOOK_SECONDS: u32 = 60;
// The opens and the turn can wait on the forge client's background reads.
const FORGE_PATIENCE: Duration = Duration::from_secs(60);

#[derive(Clone, Copy)]
pub enum MergeExit {
    Settled,
    Left,
}

pub(super) struct Story {
    exit: MergeExit,
    prefixes: Option<[Vec<u8>; 2]>,
    request: Option<serde_json::Value>,
}

#[derive(Debug)]
pub struct PreparedRound {
    pub members: [Member; 2],
    pub prefixes: [Option<Prefix>; 2],
    pub request: serde_json::Value,
    pub history: Vec<What>,
    pub words: Box<[u8]>,
}

#[derive(Debug)]
pub struct Prefix {
    pub commit: u64,
    pub parents: [Option<u64>; 2],
    pub file: Option<Vec<u8>>,
}

fn config(seed: u64) -> engine::Config {
    let mut config = super::agreement::config(seed);
    config.core.jobs = Box::new([temper_service_core::limits::prepare_bound()]);
    config.landing_held = true;
    let rule = engine::LandingRule {
        sets: Box::default(),
        connector: 1,
        kind: 4,
        enforce: true,
        ci: false,
        up_to_date: false,
        pull_request: true,
        pattern: jig_domain_authority::Pattern {
            segments: Box::new([b"forge".as_slice().into()]),
            last: jig_domain_authority::Last::Open(Box::default()),
        },
        gates: Box::default(),
        approvals: Box::default(),
    };
    config.kinds_stock = engine::landing_stock(&[rule], &skein_lib::Map::with_capacity(0), 2, 4);
    config
}

impl World {
    /// A turn landing whose two independent producers write the same file differently.
    #[must_use]
    pub fn prepare_job(seed: u64, exit: MergeExit) -> Self {
        use super::work_start as ways;
        let files = [FILE.to_vec()];
        let first = merge_job::producer(&files, "first\n");
        let mut world = Self::configured_limits(seed, first.clone(), true, config, |limits| limits.fleet.slots = 1);
        world.work_start.entry = Some(ways::work(b"change", b"Write the first FILE", 200));
        let change =
            ways::unreviewed_change().replace("ci = true, up_to_date = true", "ci = false, up_to_date = false");
        ways::project_ways(
            &mut world,
            b"offer = ['change']\n[defaults]\ncombine = { other = 'merge' }\n",
            &[("change", &change)],
        );
        world.forge.advance(REMOTE, b"main", HookKind::Merge.path(), merge_job::COMMAND);
        world.forge.advance(REMOTE, b"main", b".temper/landing.toml", b"[[rules]]\npattern = { segments = ['branch'], last = 'exact', value = 'fixture-uncovered' }\nenforce = false\nci = false\nup_to_date = false\n[landing]\nby = 'turn'\nbatch = 2\n");
        world.forge.advance(REMOTE, b"main", CONFIG_PATH, CONFIG);
        world.scripts = VecDeque::from([first, merge_job::producer(&files, "second\n")]);
        world.prepare_job = Some(Story { exit, prefixes: None, request: None });
        world
    }

    /// Give the train both ready changes, observe the prepared round, then read the landing's report and history.
    pub fn run_prepare_job(&mut self) -> PreparedRound {
        for _ in 0..super::STEPS {
            if self.party.last_task.is_some() {
                break;
            }
            self.wait_tick();
        }
        assert_eq!(self.party.last_task, Some(1));
        let sign_in = self.party.sign_in.expect("signed in");
        self.start_application(sign_in, [44; 16], super::work_start::work(b"change", b"Write the second FILE", 200));
        self.wait_for_ready_producers();
        self.root.hold_landings(false);
        let until = self.landing_patience();
        let (landing, members) = loop {
            if let Some(row) = self.prepared_round() {
                let [first, second] = row.landing.members.as_ref() else {
                    panic!("expected a two-member round: {row:?}")
                };
                break (row.landing.task, [first.clone(), second.clone()]);
            }
            assert!(self.landing_tick(until), "the worker's result reached the round: {:?}", self.observed);
        };
        let story = self.prepare_job.as_ref().expect("prepare story");
        let request = story.request.clone().expect("the prepare job ran the merge hook");
        let prefixes = story.prefixes.as_ref().expect("two requested prefix branches").each_ref().map(|branch| {
            self.forge.branch(REMOTE, branch).map(|commit| Prefix {
                commit,
                parents: [self.forge.parent(commit), self.forge.merge_parent(commit)],
                file: self.forge.tree(commit).remove(FILE),
            })
        });
        let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(landing)));
        let until = self.env.now.saturating_add(FORGE_PATIENCE);
        let words = loop {
            if let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) =
                self.store.rows.get(&key)
            {
                let tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words, .. })) = &row.phase
                else {
                    panic!("landing completed with a report: {:?}", row.phase);
                };
                break words.clone();
            }
            assert!(self.landing_tick(until), "the prepared landing ended: {:?}", self.prepared_round());
        };
        let history = self
            .store
            .rows
            .values()
            .filter_map(|record| match record {
                engine::Record::Forge { row } => match row.as_ref() {
                    Stored::HistoryEvent(event)
                        if event.change == members[1].change
                            && event.landing.is_some_and(|round| round.task == landing) =>
                    {
                        Some(event.what.clone())
                    }
                    _ => None,
                },
                engine::Record::Core(_) => None,
            })
            .collect();
        PreparedRound { members, prefixes, request, history, words }
    }

    fn wait_for_ready_producers(&mut self) {
        let until = self.env.now.saturating_add(FORGE_PATIENCE);
        loop {
            let states: Vec<_> = self
                .store
                .rows
                .values()
                .filter_map(|record| {
                    let engine::Record::Forge { row } = record else { return None };
                    let Stored::ChangeHot(row) = row.as_ref() else { return None };
                    Some(&row.change.state)
                })
                .collect();
            if matches!(states.as_slice(), [State::Ready { .. }, State::Ready { .. }]) {
                return;
            }
            assert!(self.env.now < until, "both producers should be ready at the held train: {states:?}");
            assert!(self.landing_tick(until));
        }
    }

    fn prepared_round(&self) -> Option<&LandingRow> {
        self.store.rows.values().find_map(|record| {
            let engine::Record::Forge { row } = record else { return None };
            let Stored::Landing(row) = row.as_ref() else { return None };
            let [first, second] = row.landing.members.as_ref() else { return None };
            (first.candidate.is_some() && (second.candidate.is_some() || second.left.is_some())).then_some(row)
        })
    }

    pub(super) fn assign_prepare_job(
        &mut self,
        channel: super::Token,
        job: host::JobAssignment,
        workspace: Option<&engine::ForgeWorkspace>,
    ) {
        assert_eq!(channel, super::CHANNEL);
        let limits = temper_worker_service::worker_settings::payload_limits(
            &temper_worker_service::worker_settings::Limits::shared(temper_service_core::limits::stock()),
        )
        .expect("worker payload limits");
        let event = link::job(job, workspace, &limits);
        let worker::Event::AssignJob { spec: Ok(spec), .. } = &event else { panic!("prepare job decodes") };
        assert!(spec.command.is_empty(), "temper's own prepare");
        let request: serde_json::Value = serde_json::from_slice(&spec.request).expect("engine's prepare request");
        let members = request["members"].as_array().expect("requested members");
        if members.len() == 1 && self.prepare_job.as_ref().expect("prepare story").prefixes.is_some() {
            // A member left by the tested round can enter another round before its report is read.
            self.lanes[0].worker_events.push_back(event);
            return;
        }
        let [first, second] = members.as_slice() else { panic!("the prepare has two members: {members:?}") };
        let prefixes =
            [first, second].map(|member| member["prefix"].as_str().expect("prefix branch").as_bytes().to_vec());
        assert!(self.prepare_job.as_mut().expect("prepare story").prefixes.replace(prefixes).is_none());
        self.lanes[0].worker_events.push_back(event);
    }

    pub(super) fn prepare_hook(&mut self, at: usize, job: worker::PreMergeJob, op: PreMerge) {
        let disk = &mut self.lanes[at].disk;
        let story = self.prepare_job.as_mut().expect("prepare story");
        let answer = match op {
            PreMerge::Check { at, kind, conflicted } => {
                assert!(!conflicted, "only FILE is in conflict");
                let repository = path(&at);
                if disk.content(&[repository.as_slice(), b"/", kind.path()].concat()).is_none() {
                    PreMergeAnswer::Absent
                } else {
                    assert_eq!(kind, HookKind::Merge);
                    assert_eq!(disk.content(&[repository.as_slice(), b"/", CONFIG_PATH].concat()), Some(CONFIG));
                    PreMergeAnswer::Found { seconds: Some(HOOK_SECONDS) }
                }
            }
            PreMerge::Run { at, kind, head, base, seconds, budget, .. } => {
                assert_eq!(kind, HookKind::Merge);
                assert_eq!(seconds, Some(HOOK_SECONDS));
                assert!(
                    budget
                        .expect("prepare's remaining time")
                        .allows(self.env.now, Duration::from_secs(u64::from(HOOK_SECONDS)))
                );
                let repository = path(&at);
                let gitdir = temper_fake_checkout::git::directory(disk, &repository);
                assert_eq!(
                    disk.content(&[repository.as_slice(), b"/", kind.path()].concat()),
                    Some(merge_job::COMMAND)
                );
                assert_eq!(
                    disk.content(&[gitdir.as_slice(), b"/temper-head"].concat()),
                    Some(fake(head).to_le_bytes().as_slice())
                );
                assert_eq!(
                    disk.content(&[gitdir.as_slice(), b"/MERGE_HEAD"].concat()),
                    Some(fake(base).to_le_bytes().as_slice())
                );
                // The service spells the domain's hook invocation as request.json (protocol/tooling.md, 4.1).
                let head = commit_text(&head.raw());
                let base = commit_text(&base.raw());
                let request = serde_json::json!({"version":1,"head":core::str::from_utf8(&head).expect("head hex"),"base":core::str::from_utf8(&base).expect("base hex")});
                if story.request.is_none() {
                    story.request = Some(request);
                }
                let conflicts = disk.tree(&[gitdir.as_slice(), b"/temper-conflicts"].concat());
                assert_eq!(conflicts.values().map(Vec::as_slice).collect::<Vec<_>>(), [FILE]);
                let exit = match story.exit {
                    MergeExit::Settled => {
                        merge_job::stage_settlement(disk, &repository, &gitdir, &conflicts);
                        0
                    }
                    MergeExit::Left => 3,
                };
                let left = if exit == 3 { Some(Left::Left) } else { None };
                PreMergeAnswer::MergeRan {
                    left,
                    note: PreMergeNote::Said { text: Box::default(), stderr: Box::default() },
                }
            }
            PreMerge::Stop => panic!("the scripted hook finishes immediately"),
        };
        self.lanes[at].worker_events.push_back(worker::Event::PreMerge { hold: job.hold, answer });
    }
}
