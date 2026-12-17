//! Merge scenarios against the real checkout child, fake disk and fake forge.
//! The referee predicts complete trees, parent pairs and remote refs from
//! the scenario; it never reads the domain's private state.
pub mod counts;

use crate::{forge::Forge, translate};
use skein_lib::{Duration, Env, Queue, Time, Token, Wall};
use temper_fake_checkout::{Checkout, git::Remote};
use temper_worker_domain_checkout::{
    CandidateMember, CandidateSpec, Conflicts, Domain, Event, Failure, Landing, Limits, Message, Outcome, Prepared,
    Repository, Request, Spec, Start, step,
};
use temper_worker_domain_checkout::{
    git::{Commit, Done, Fault, Op},
    goal_plan::Why,
};

pub mod chat;
pub mod claims;
pub mod documents;

#[derive(Clone, Copy, Debug)]
pub enum Case {
    Clean,
    Resumed,
    Contained,
    Conflict,
    PastTheBound,
    Unchanged,
    Moved,
    Ambiguous,
    Saved,
}

#[derive(PartialEq, Eq, Debug)]
pub struct Report {
    trace: Vec<String>,
    tree: temper_fake_checkout::git::Tree,
    parents: (u64, u64),
    pub dropped: Vec<Vec<u8>>,
}

struct World {
    domain: Domain,
    env: Env<Limits>,
    out: Queue<Request>,
    forge: Forge,
    disk: Checkout,
    document_ops: Vec<temper_worker_domain_checkout::documents::Operation>,
    hold: Option<Token>,
    trace: Vec<String>,
    commits: Vec<(Commit, Commit, u32, Vec<u8>)>,
    pins: usize,
    branch_fetches: Vec<Vec<u8>>,
    push_races: usize,
    push_attempts: usize,
    expected: temper_fake_checkout::git::Tree,
    ours: u64,
    base: u64,
}

impl World {
    fn new(seed: u64, case: Case, facts: u32) -> Self {
        Self::with_extra_conflicts(seed, case, facts, 1)
    }

    fn with_extra_conflicts(seed: u64, case: Case, facts: u32, extra_conflicts: u32) -> Self {
        Self::with_forge(Forge::new(seed), seed, case, facts, extra_conflicts, 128)
    }

    fn with_forge(mut forge: Forge, seed: u64, case: Case, facts: u32, extra_conflicts: u32, path_bytes: u32) -> Self {
        let limits = Limits {
            workspaces: 1,
            preparations: 1,
            repositories: 1,
            name_bytes: 64,
            message_bytes: 128,
            conflicts: 4,
            path_bytes,
            remote_timeout: Duration::from_secs(10),
            reds_read_ms: 5_000,
            rerun_processes: 4,
            local_timeout: Duration::from_secs(5),
            facts,
        };
        let paths = 0..limits.conflicts + extra_conflicts;
        let initial = if matches!(case, Case::PastTheBound) {
            paths.clone().map(|n| (format!("code{n}").into_bytes(), b"original\n".to_vec())).collect()
        } else {
            [(b"code".to_vec(), b"original\n".to_vec())].into()
        };
        let first = forge.repository(b"forge/temper", b"main", initial);
        forge.create_branch(b"forge/temper", b"topic", first).expect("topic created");
        let left = format!("ours {seed}\n");
        let right = format!("base {seed}\n");
        let (ours, base, expected) = match case {
            Case::Contained => {
                let ours = forge.advance(b"forge/temper", b"topic", b"ours", left.as_bytes());
                (ours, first, forge.tree(ours))
            }
            Case::Unchanged | Case::Moved => {
                let base = forge.advance(b"forge/temper", b"main", b"code", right.as_bytes());
                (first, base, [(b"code".to_vec(), right.into_bytes())].into())
            }
            Case::PastTheBound => {
                let mut ours = first;
                let mut base = first;
                let mut expected = temper_fake_checkout::git::Tree::new();
                for n in paths {
                    let path = format!("code{n}").into_bytes();
                    ours = forge.advance(b"forge/temper", b"topic", &path, left.as_bytes());
                    base = forge.advance(b"forge/temper", b"main", &path, right.as_bytes());
                    expected.insert(path, b"resolved\n".to_vec());
                }
                (ours, base, expected)
            }
            Case::Conflict => {
                let ours = forge.advance(b"forge/temper", b"topic", b"code", left.as_bytes());
                let base = forge.advance(b"forge/temper", b"main", b"code", right.as_bytes());
                (ours, base, [(b"code".to_vec(), b"resolved\n".to_vec())].into())
            }
            Case::Clean | Case::Resumed | Case::Ambiguous | Case::Saved => {
                let ours = forge.advance(b"forge/temper", b"topic", b"ours", left.as_bytes());
                let base = forge.advance(b"forge/temper", b"main", b"theirs", right.as_bytes());
                (
                    ours,
                    base,
                    [
                        (b"code".to_vec(), b"original\n".to_vec()),
                        (b"ours".to_vec(), left.into_bytes()),
                        (b"theirs".to_vec(), right.into_bytes()),
                    ]
                    .into(),
                )
            }
        };
        Self {
            domain: Domain::new(&limits),
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            out: Queue::uncapped(),
            forge,
            disk: Checkout::new(),
            document_ops: Vec::new(),
            hold: None,
            trace: Vec::new(),
            commits: Vec::new(),
            pins: 0,
            branch_fetches: Vec::new(),
            push_races: 0,
            push_attempts: 0,
            expected,
            ours,
            base,
        }
    }

    fn finish(&mut self, event: Event, ambiguous: bool) -> Request {
        self.finish_with(event, ambiguous, |_, _| {})
    }

    #[expect(clippy::too_many_lines, reason = "the world's IO loop retains its answer through trailing held marks")]
    fn finish_with(
        &mut self,
        mut event: Event,
        mut ambiguous: bool,
        mut before_io: impl FnMut(&mut Self, &Op),
    ) -> Request {
        let merge_starts: Vec<_> = if let Event::Prepare { spec, .. } = &event {
            spec.repositories.iter().map(|repo| matches!(repo.start, Start::Merge { .. })).collect()
        } else {
            Vec::new()
        };
        let mut terminal = None;
        for _ in 0..64 {
            let preparing = matches!(event, Event::Prepare { .. });
            step(&mut self.domain, &self.env, event, &mut self.out);
            let mut pending = None;
            let mut held = false;
            while let Some(request) = self.out.pop() {
                if matches!(&request, Request::Io { op: Op::ChatFiles { .. }, .. } | Request::AskFiles { .. }) {
                    self.trace.push("chat files".to_owned());
                } else {
                    self.trace.push(format!("{request:?}"));
                }
                match request {
                    Request::Held { hold, .. } => {
                        assert!(!held, "one hold per prepare");
                        held = true;
                        assert!(self.hold.replace(hold).is_none());
                    }
                    Request::Io { owner, op, deadline } => {
                        assert_eq!(Some(owner), self.hold);
                        let timeout =
                            if op.is_remote() { self.env.limits.remote_timeout } else { self.env.limits.local_timeout };
                        assert_eq!(deadline, self.env.now.saturating_add(timeout));
                        assert!(pending.replace((owner, op)).is_none(), "one IO operation per hold");
                    }
                    answer @ (Request::DependencyLanded { .. }
                    | Request::CheckOfferWay { .. }
                    | Request::AdmitPush { .. }
                    | Request::WithdrawAdmission { .. }
                    | Request::AskFiles { .. }
                    | Request::FilesHanded { .. }
                    | Request::TellDocuments { .. }
                    | Request::Prepared { .. }
                    | Request::Pushed { .. }
                    | Request::Saved { .. }
                    | Request::Released { .. }) => {
                        assert!(terminal.replace(answer).is_none(), "one terminal per caller operation");
                    }
                    Request::Warmed { .. } | Request::Placed { .. } => panic!("merge stories run no base updates"),
                    Request::PreMerge { .. } | Request::PreMergeNote { .. } | Request::CopyFailed { .. } => {
                        panic!("ordinary prepares never probe a hook")
                    }
                    Request::Results { .. } | Request::ResultsEnd { .. } | Request::Cancel { .. } => {
                        panic!("these scenarios have no outstanding cancellation")
                    }
                }
            }
            assert_eq!(held, preparing, "only a prepare emits a new hold");
            while self.domain.pop_fact().is_some() {}
            self.domain.reclaim();
            if let Some((_, op)) = &pending
                && terminal.is_some()
            {
                assert!(matches!(op, Op::Keep { .. }), "only a held mark outlives its answer");
            }
            if pending.is_none()
                && let Some(terminal) = terminal.take()
            {
                if let Request::Prepared {
                    prepared: Prepared::Failed { failure: Failure::Conflicted { repository, .. }, .. },
                    ..
                } = &terminal
                {
                    assert!(
                        !merge_starts[usize::try_from(*repository).expect("bounded repository")],
                        "a Start::Merge prepare never ends Failure::Conflicted"
                    );
                }
                if matches!(terminal, Request::Released { .. }) {
                    self.hold = None;
                }
                return terminal;
            }
            let (owner, op) = pending.expect("caller waits for one IO operation");
            if let Op::Commit { parent, merging: Some(second), identity, title, .. } = &op {
                self.commits.push((*parent, *second, *identity, title.to_vec()));
            }
            if matches!(
                op,
                Op::Fetch { into: temper_worker_domain_checkout::git::Into::Landing, .. }
                    | Op::Point { into: temper_worker_domain_checkout::git::Into::Landing, .. }
            ) {
                self.pins += 1;
            }
            if let Op::Fetch { want: temper_worker_domain_checkout::git::Want::Branch { branch }, .. } = &op {
                self.branch_fetches.push(branch.to_vec());
            }
            let pushing = matches!(op, Op::Push { .. });
            if pushing {
                if let Op::Push { branch, expected, commit, .. } = &op
                    && branch.as_ref() == b"g"
                {
                    let tip = self.forge.branch(b"forge/temper", b"g").expect("goal exists");
                    assert_eq!(*expected, Some(translate::commit(tip)), "each design push leases the fetched tip");
                    assert!(
                        self.forge.is_ancestor(tip, translate::fake(*commit)),
                        "every design push is a fast-forward"
                    );
                }
                self.push_attempts += 1;
                if self.push_races > 0 {
                    self.push_races -= 1;
                    self.forge.advance(b"forge/temper", b"g", b"src/race.rs", self.push_races.to_string().as_bytes());
                }
            }
            if let Op::Documents { operation, .. } = &op {
                self.document_ops.push(operation.as_ref().clone());
            }
            before_io(self, &op);
            let mut done = translate::perform_within(&mut self.forge, &mut self.disk, op, self.env.limits.conflicts);
            if ambiguous && pushing {
                assert_eq!(done, Done::Succeeded, "the timed-out push actually landed");
                done = Done::Failed { fault: Fault::TimedOut };
                ambiguous = false;
            }
            event = Event::Done { owner, done };
        }
        panic!("bounded scenario settles");
    }

    fn push(&mut self, saved: bool, ambiguous: bool) -> Box<[Landing]> {
        let hold = self.hold.expect("prepared");
        let message =
            Message { title: b"Merge checked tree".as_slice().into(), body: b"Keep both parents.".as_slice().into() };
        let event = if saved { Event::Save { hold, message } } else { Event::Push { way: None, hold, message } };
        match self.finish(event, ambiguous) {
            Request::Pushed { outcome: Outcome::Pushed { landings, .. }, .. } if !saved => landings,
            Request::Saved { outcome: Outcome::Pushed { landings, .. }, .. } if saved => landings,
            other @ (Request::DependencyLanded { .. }
            | Request::CheckOfferWay { .. }
            | Request::AdmitPush { .. }
            | Request::WithdrawAdmission { .. }
            | Request::AskFiles { .. }
            | Request::FilesHanded { .. }
            | Request::TellDocuments { .. }
            | Request::Results { .. }
            | Request::ResultsEnd { .. }
            | Request::Held { .. }
            | Request::Prepared { .. }
            | Request::Pushed { .. }
            | Request::Saved { .. }
            | Request::Released { .. }
            | Request::PreMerge { .. }
            | Request::PreMergeNote { .. }
            | Request::CopyFailed { .. }
            | Request::Warmed { .. }
            | Request::Placed { .. }
            | Request::Io { .. }
            | Request::Cancel { .. }) => panic!("push/save terminal: {other:?}"),
        }
    }
}

fn merge_spec(world: &World, case: Case) -> Spec {
    Spec {
        files: None,
        documents: None,
        rerun: None,
        bases: false,
        key: b"merge".as_slice().into(),
        repositories: Box::new([Repository {
            copy: false,
            offer: None,
            admit: false,
            prefixes: Box::new([]),
            save: Some(b"saved".as_slice().into()),
            git: None,
            name: b"temper".as_slice().into(),
            remote: b"forge/temper".as_slice().into(),
            start: Start::Merge { branch: b"topic".as_slice().into(), base: translate::commit(world.base) },
            identity: 0,
            account: None,
            push: Some(b"topic".as_slice().into()),
            expected: Some(translate::commit(world.ours)),
            delivered: None,
            pin: None,
            landing: if matches!(case, Case::Contained | Case::Resumed | Case::Conflict) {
                Some(b"main".as_slice().into())
            } else {
                None
            },
        }]),
    }
}

/// Run one complete scenario, checking every promised terminal and observable
/// tree/ref against its independent prediction. Seed changes file content.
#[must_use]
pub fn run(seed: u64, case: Case, facts: u32) -> Report {
    run_merge(seed, case, facts, false)
}

/// Exercise a refusal and retry with a base addition deliberately removed.
#[must_use]
pub fn dropped_base_addition(seed: u64, facts: u32) -> Report {
    run_merge(seed, Case::Clean, facts, true)
}

fn run_merge(seed: u64, case: Case, facts: u32, drops_base: bool) -> Report {
    let mut world = World::new(seed, case, facts);
    let spec = merge_spec(&world, case);
    world.forge.moves();
    let Request::Prepared { prepared: Prepared::Ready { replayed: _, workspace, conflicts }, .. } =
        world.finish(Event::Prepare { client: Token::new(9), spec }, false)
    else {
        panic!("prepared")
    };
    assert!(world.forge.moves().is_empty(), "preparation moves no remote refs");
    let at = translate::path(&temper_worker_domain_checkout::git::Place {
        git: None,
        workspace,
        repository: b"temper".as_slice().into(),
    });
    if matches!(case, Case::Contained | Case::Resumed | Case::Conflict) {
        assert_eq!(world.pins, 1, "one pin during prepare, contained starts included");
        assert_eq!(
            world.disk.content(&[at.as_slice(), b"/.git/refs/temper/landing"].concat()),
            Some(world.base.to_le_bytes().as_slice()),
            "prepare pins the landing tip"
        );
    } else {
        assert_eq!(world.pins, 1, "a resolution pins its replaced head once");
        assert_eq!(
            world.disk.content(&[at.as_slice(), b"/.git/refs/temper/landing"].concat()),
            Some(world.ours.to_le_bytes().as_slice()),
            "a resolution pins its branch before the merge"
        );
    }
    if matches!(case, Case::Conflict) {
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].repository, 0);
        assert_eq!(&*conflicts[0].files, &[Box::<[u8]>::from(&b"code"[..])]);
        assert_eq!(&*world.push(false, false), &[Landing::Conflicted { files: Box::new([b"code".as_slice().into()]) }]);
        assert!(world.forge.moves().is_empty(), "remaining markers make no remote effect");
        world.disk.write(&[&at[..], b"/code"].concat(), b"resolved\n");
    } else if matches!(case, Case::PastTheBound) {
        settle_past_the_bound(&mut world, &at, &conflicts, seed);
    } else {
        assert!(conflicts.is_empty());
    }
    let prepared_merge = if matches!(case, Case::Resumed) { Some(resumed_merge(&mut world, &at)) } else { None };
    if matches!(case, Case::Moved) {
        assert_eq!(
            world.forge.push(b"forge/temper", b"topic", world.base, None).expect("peer fast-forward"),
            temper_fake_checkout::git::Pushed::Pushed
        );
    }
    if matches!(case, Case::Saved) {
        let saved = world.push(true, false);
        let Landing::Landed { commit } = saved[0] else { panic!("saved") };
        assert_eq!(world.forge.branch(b"forge/temper", b"saved"), Some(translate::fake(commit)));
        assert_eq!(world.forge.branch(b"forge/temper", b"topic"), Some(world.ours));
    }
    if drops_base {
        restore_base_after_refusal(&mut world, &at);
    }
    let landed = world.push(false, matches!(case, Case::Ambiguous));
    assert_eq!(world.pins, 1, "pushes and verification never move the pin");
    let commit = if matches!(case, Case::Moved) {
        assert_eq!(&*landed, &[Landing::Moved]);
        assert_eq!(world.forge.branch(b"forge/temper", b"topic"), Some(world.base));
        None
    } else {
        let Landing::Landed { commit } = landed[0] else { panic!("landed: {landed:?}") };
        Some(translate::fake(commit))
    };
    if let Some(commit) = commit {
        if let Some(prepared) = prepared_merge {
            assert_eq!(commit, prepared, "finish delivers the merge prepared before the run, without another commit");
        }
        if matches!(case, Case::Contained) {
            assert_eq!(commit, world.ours, "resume with nothing new keeps the reported head");
            assert_eq!(world.forge.merge_parent(commit), None, "resume adds no merge parent");
        } else {
            assert_eq!(world.forge.parent(commit), Some(world.ours));
            assert_eq!(world.forge.merge_parent(commit), Some(world.base));
        }
        assert_eq!(world.forge.tree(commit), world.expected);
        assert_eq!(world.forge.branch(b"forge/temper", b"topic"), Some(commit));
        let again = world.push(false, false);
        assert_eq!(again, landed, "a repeat is the same landing");
        assert_eq!(world.forge.branch(b"forge/temper", b"topic"), Some(commit), "repeat creates no new commit or push");
    }
    if matches!(case, Case::Contained) {
        resume_saved_work(&mut world, workspace);
    }
    if let Some(merge) = prepared_merge {
        new_work_on_merge(&mut world, &at, merge);
    }
    let hold = world.hold.expect("held");
    assert!(matches!(world.finish(Event::Release { hold }, false), Request::Released { .. }));
    assert_eq!(world.domain.holds(), 0);
    let dropped = dropped_paths(&mut world.forge);
    Report { trace: world.trace, tree: world.expected, parents: (world.ours, world.base), dropped }
}

fn restore_base_after_refusal(world: &mut World, at: &[u8]) {
    let path = [at, b"/theirs"].concat();
    world.disk.remove(&path);
    let answer = world.push(false, false);
    assert!(
        matches!(
            answer.as_ref(),
            [Landing::Explained { fault: temper_worker_domain_checkout::git::Fault::Refused, .. }]
        ),
        "missing base addition refuses: {answer:?}"
    );
    assert!(world.forge.moves().is_empty(), "refusal never pushes");
    world.disk.write(&path, &world.expected[b"theirs".as_slice()]);
}

fn dropped_paths(forge: &mut Forge) -> Vec<Vec<u8>> {
    let mut dropped = Vec::new();
    for pushed in forge.moves() {
        if let (Some(first), Some(second)) = (forge.parent(pushed.to), forge.merge_parent(pushed.to))
            && let Some(base) = temper_fake_git::merge_kept::one_base(forge, first, second)
        {
            let base = forge.tree(base);
            let proposed = forge.tree(pushed.to);
            let theirs = forge.tree(second);
            for path in theirs.keys().chain(base.keys()) {
                if theirs.get(path) != base.get(path) && proposed.get(path) == base.get(path) {
                    dropped.push(path.clone());
                }
            }
        }
    }
    dropped
}

#[derive(Clone, Copy, Debug)]
pub enum PinCase {
    Repair,
    Named,
    Saved,
    Resolution,
    NewBranch,
    ReadOnly,
}

/// Reuse a producer's checkout, then check the replacement pin through two deliveries.
#[expect(clippy::too_many_lines, reason = "one shared scenario checks the pin through prepare and delivery")]
pub fn replaced_pin(case: PinCase) {
    let mut world = World::new(73, Case::Clean, 64);
    let repository = || Repository {
        copy: false,
        offer: None,
        admit: false,
        prefixes: Box::new([]),
        name: b"temper".as_slice().into(),
        remote: b"forge/temper".as_slice().into(),
        git: None,
        start: Start::Branch { branch: b"topic".as_slice().into() },
        identity: 0,
        account: None,
        push: Some(b"topic".as_slice().into()),
        expected: None,
        delivered: None,
        pin: None,
        landing: Some(b"main".as_slice().into()),
        save: Some(b"saved".as_slice().into()),
    };
    let spec = |repository| Spec {
        files: None,
        documents: None,
        rerun: None,
        bases: false,
        key: b"merge".as_slice().into(),
        repositories: Box::new([repository]),
    };
    let Request::Prepared { prepared: Prepared::Ready { workspace, .. }, .. } =
        world.finish(Event::Prepare { client: Token::new(1), spec: spec(repository()) }, false)
    else {
        panic!("producer ready")
    };
    let at = translate::path(&temper_worker_domain_checkout::git::Place {
        git: None,
        workspace,
        repository: b"temper".as_slice().into(),
    });
    let pin = [at.as_slice(), b"/.git/refs/temper/landing"].concat();
    assert_eq!(world.disk.content(&pin), Some(world.base.to_le_bytes().as_slice()));
    let hold = world.hold.expect("producer held");
    world.finish(Event::Release { hold }, false);
    world.pins = 0;
    world.branch_fetches.clear();
    let mut repository = repository();
    repository.landing = None;
    let mut expected = world.ours;
    match case {
        PinCase::Repair => {}
        PinCase::Named => {
            world.forge.create_branch(b"forge/temper", b"saved", world.ours).expect("saved branch");
            let saved = world.forge.advance(b"forge/temper", b"saved", b"saved-only", b"unfinished\n");
            world.forge.create_branch(b"forge/temper", b"pin", world.base).expect("pin branch");
            let named = world.forge.advance(b"forge/temper", b"pin", b"pin-only", b"landing base\n");
            assert_ne!(saved, world.ours, "start differs from push head");
            assert_ne!(named, saved, "pin differs from start");
            assert_ne!(named, world.ours, "pin differs from push head");
            assert_ne!(named, world.base, "cached pin is different");
            repository.start = Start::Saved { branch: b"saved".as_slice().into() };
            repository.pin = Some(translate::commit(named));
            expected = named;
        }
        PinCase::Saved => {
            world.forge.create_branch(b"forge/temper", b"saved", world.ours).expect("saved branch");
            let saved = world.forge.advance(b"forge/temper", b"saved", b"saved-only", b"unfinished\n");
            assert_ne!(saved, expected);
            repository.start = Start::Saved { branch: b"saved".as_slice().into() };
        }
        PinCase::Resolution => {
            repository.start = Start::Merge { branch: b"topic".as_slice().into(), base: translate::commit(world.base) };
        }
        PinCase::NewBranch => {
            repository.start = Start::Commit { commit: translate::commit(world.ours) };
            repository.push = Some(b"new".as_slice().into());
        }
        PinCase::ReadOnly => {
            repository.push = None;
            repository.landing = Some(b"main".as_slice().into());
            expected = world.base;
        }
    }
    let Request::Prepared { prepared: Prepared::Ready { workspace: reused, .. }, .. } =
        world.finish(Event::Prepare { client: Token::new(2), spec: spec(repository) }, false)
    else {
        panic!("replacement ready")
    };
    assert_eq!(reused, workspace, "the producer's cached checkout is reused");
    if matches!(case, PinCase::Repair) {
        assert_eq!(world.branch_fetches, [b"topic".to_vec()], "one fetch serves start, baseline and pin");
    }
    assert_eq!(world.pins, usize::from(!matches!(case, PinCase::ReadOnly)), "one pin per writable hold");
    assert_eq!(
        world.disk.content(&pin),
        Some(expected.to_le_bytes().as_slice()),
        "prepare replaces the cached producer pin, not the saved start"
    );
    if !matches!(case, PinCase::ReadOnly) {
        for content in [b"first\n".as_slice(), b"second\n".as_slice()] {
            world.disk.write(&[at.as_slice(), b"/repair"].concat(), content);
            let landings = world.push(false, false);
            assert!(matches!(landings.as_ref(), [Landing::Landed { .. }]));
            assert_eq!(
                world.disk.content(&pin),
                Some(expected.to_le_bytes().as_slice()),
                "deliveries keep the prepare pin"
            );
            assert_eq!(world.pins, 1, "deliveries never fetch a new pin");
        }
    }
    let hold = world.hold.expect("replacement held");
    world.finish(Event::Release { hold }, false);
}

/// A resolution receives the conflict whether or not its change has pushed a head.
pub fn resolution_conflict(pushed: bool) {
    let mut world = World::new(73, Case::Conflict, 64);
    let (branch, push, ours, base) = if pushed {
        (b"topic".as_slice(), b"topic".as_slice(), world.ours, world.base)
    } else {
        // The base branch is one side of the conflict; the incoming base is the other.
        (b"main".as_slice(), b"resolution".as_slice(), world.base, world.ours)
    };
    let expected = if pushed { Some(translate::commit(ours)) } else { None };
    assert_eq!(world.forge.branch(b"forge/temper", push), expected.map(translate::fake));
    let spec = Spec {
        files: None,
        documents: None,
        rerun: None,
        bases: false,
        key: b"resolution".as_slice().into(),
        repositories: Box::new([Repository {
            copy: false,
            offer: None,
            admit: false,
            save: None,
            git: None,
            name: b"temper".as_slice().into(),
            remote: b"forge/temper".as_slice().into(),
            start: Start::Merge { branch: branch.into(), base: translate::commit(base) },
            identity: 0,
            account: None,
            push: Some(push.into()),
            prefixes: Box::new([]),
            expected,
            delivered: None,
            pin: None,
            landing: None,
        }]),
    };
    world.forge.moves();
    let ready = world.finish(Event::Prepare { client: Token::new(9), spec }, false);
    let Request::Prepared { prepared: Prepared::Ready { replayed: _, workspace, conflicts }, .. } = ready else {
        panic!("resolution ready with conflicts: {ready:?}")
    };
    assert_eq!(&*conflicts, &[Conflicts { repository: 0, files: Box::new([b"code".as_slice().into()]), cut: false }]);
    let at = translate::path(&temper_worker_domain_checkout::git::Place {
        git: None,
        workspace,
        repository: b"temper".as_slice().into(),
    });
    let pin = [at.as_slice(), b"/.git/refs/temper/landing"].concat();
    assert_eq!(world.pins, 1, "one replaced-head pin per hold");
    assert_eq!(world.disk.content(&pin), Some(ours.to_le_bytes().as_slice()));
    assert_eq!(
        world.disk.content(&[at.as_slice(), b"/.git/temper-head"].concat()),
        Some(ours.to_le_bytes().as_slice())
    );
    assert_eq!(world.disk.content(&[at.as_slice(), b"/.git/MERGE_HEAD"].concat()), Some(base.to_le_bytes().as_slice()));
    assert!(world.commits.is_empty(), "prepare leaves the merge in progress");
    assert_eq!(&*world.push(false, false), &[Landing::Conflicted { files: Box::new([b"code".as_slice().into()]) }]);
    assert!(world.forge.moves().is_empty(), "unsettled files neither move nor create a branch");
    world.disk.write(&[at.as_slice(), b"/code"].concat(), b"resolved\n");
    let landings = world.push(false, false);
    let [Landing::Landed { commit }] = landings.as_ref() else { panic!("resolved merge lands: {landings:?}") };
    let landed = translate::fake(*commit);
    assert_eq!(world.forge.parent(landed), Some(ours));
    assert_eq!(world.forge.merge_parent(landed), Some(base));
    assert_eq!(world.forge.tree(landed), world.expected);
    assert_eq!(world.forge.branch(b"forge/temper", push), Some(landed));
    assert_eq!(world.forge.moves().len(), 1, "one push creates or replaces the change's branch");
    assert_eq!(world.commits.len(), 2, "the refused commit and the single settled merge commit");
    assert_eq!(world.pins, 1, "push does not move the pin");
    assert_eq!(world.disk.content(&pin), Some(ours.to_le_bytes().as_slice()));
    let hold = world.hold.expect("resolution held");
    assert!(matches!(world.finish(Event::Release { hold }, false), Request::Released { .. }));
    assert_eq!(world.domain.holds(), 0);
}

/// The named prefix leaves every conflicted file and the merge state on disk.
fn settle_past_the_bound(world: &mut World, at: &[u8], conflicts: &[Conflicts], seed: u64) {
    let named: Box<[Box<[u8]>]> =
        (0..world.env.limits.conflicts).map(|n| format!("code{n}").into_bytes().into()).collect();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].repository, 0);
    assert_eq!(conflicts[0].files, named);
    assert_eq!(
        world.disk.content(&[at, b"/.git/MERGE_HEAD"].concat()),
        Some(world.base.to_le_bytes().as_slice()),
        "the merge remains in progress at the base"
    );
    let marked = format!("<<<<<<< ours\nours {seed}\n=======\nbase {seed}\n>>>>>>> theirs\n");
    let unmerged = world.disk.tree(&[at, b"/.git/temper-conflicts"].concat());
    assert_eq!(unmerged.into_values().collect::<Vec<_>>(), world.expected.keys().cloned().collect::<Vec<_>>());
    for file in world.expected.keys() {
        assert_eq!(world.disk.content(&[at, b"/", file].concat()), Some(marked.as_bytes()));
    }
    let last = world.expected.last_key_value().expect("paths past the bound").0.clone();
    for (file, content) in &world.expected {
        if *file != last {
            world.disk.write(&[at, b"/", file].concat(), content);
        }
    }
    assert_eq!(
        world.push(false, false).as_ref(),
        &[Landing::Conflicted { files: Box::new([last.clone().into_boxed_slice()]) }],
        "delivery scans the path beyond the prepare's named prefix"
    );
    assert!(world.forge.moves().is_empty(), "a last-page marker never pushes");
    let unmerged = world.disk.tree(&[at, b"/.git/temper-conflicts"].concat());
    assert_eq!(unmerged.into_values().collect::<Vec<_>>(), world.expected.keys().cloned().collect::<Vec<_>>());
    world.disk.write(&[at, b"/", &last].concat(), &world.expected[&last]);
}

/// A four-path prepare prefix cannot hide the sixth path from checked delivery.
pub fn refuse_past_the_bound() {
    const EXTRA_CONFLICTS: u32 = 2;
    const SEED: u64 = 73;
    const CLIENT: Token = Token::new(9);
    let case = Case::PastTheBound;
    let mut world = World::with_extra_conflicts(SEED, case, 64, EXTRA_CONFLICTS);
    let spec = merge_spec(&world, case);
    let prepared = world.finish(Event::Prepare { client: CLIENT, spec }, false);
    let Request::Prepared { client, prepared: Prepared::Ready { replayed: _, workspace, conflicts } } = prepared else {
        panic!("merge ready: {prepared:?}")
    };
    assert_eq!(client, CLIENT);
    let named = [b"code0", b"code1", b"code2", b"code3"].map(|path| path.as_slice().into());
    assert_eq!(conflicts.as_ref(), &[Conflicts { repository: 0, files: Box::new(named), cut: true }]);

    let at = translate::path(&temper_worker_domain_checkout::git::Place {
        git: None,
        workspace,
        repository: b"temper".as_slice().into(),
    });
    let prefix = [at.as_slice(), b"/"].concat();
    let index = [prefix.as_slice(), b".git/temper-conflicts"].concat();
    let head = [prefix.as_slice(), b".git/temper-head"].concat();
    let merge_head = [prefix.as_slice(), b".git/MERGE_HEAD"].concat();
    let paths = [b"code0", b"code1", b"code2", b"code3", b"code4", b"code5"].map(|name| name.to_vec());
    let last = b"code5";
    let topic = b"topic";
    let remote = b"forge/temper";
    let ours = world.ours.to_le_bytes();
    let base = world.base.to_le_bytes();
    let check_index = |disk: &Checkout| {
        assert_eq!(disk.tree(&index).into_values().collect::<Vec<_>>(), paths);
        assert_eq!(disk.content(&head), Some(ours.as_slice()));
        assert_eq!(disk.content(&merge_head), Some(base.as_slice()));
    };
    check_index(&world.disk);
    for path in paths.iter().filter(|path| path.as_slice() != last) {
        world.disk.write(&[prefix.as_slice(), path].concat(), b"resolved\n");
    }
    let before = translate::disk_snapshot(&world.disk);
    world.forge.moves();
    assert_eq!(world.push(false, false).as_ref(), &[Landing::Conflicted { files: Box::new([last.as_slice().into()]) }]);
    assert_eq!(translate::disk_snapshot(&world.disk), before, "refusal makes no disk writes");
    check_index(&world.disk);
    assert_eq!(world.push_attempts, 0);
    assert_eq!(world.forge.moves(), []);
    assert_eq!(world.forge.branch(remote, topic), Some(world.ours));
    let hold = world.hold.expect("refused delivery still holds the checkout");
    assert!(matches!(world.finish(Event::Release { hold }, false), Request::Released { client: CLIENT }));
    assert_eq!(world.domain.holds(), 0);
}

/// Read the fake's checkout and merge metadata before the run edits anything.
/// Saving must compare with the producer's original head, so this merge lands.
fn resumed_merge(world: &mut World, at: &[u8]) -> u64 {
    let [(ours, base, identity, title)] = world.commits.as_slice() else {
        panic!("prepare commits exactly one merge before ready")
    };
    assert_eq!((*ours, *base, *identity), (translate::commit(world.ours), translate::commit(world.base), 0));
    assert_eq!(title, expected_merge_message(world.base).as_bytes());
    let trace: Vec<_> =
        world.trace.iter().filter(|line| !line.contains("op: Reds {") && !line.contains("op: Keep {")).collect();
    assert!(
        trace.windows(3).any(|steps| {
            steps[0].contains("op: Commit {") && steps[1].contains("op: CheckOut {") && steps[2].contains("Ready {")
        }),
        "the trace commits and checks out before ready"
    );
    assert!(!world.disk.exists(&[at, b"/.git/MERGE_HEAD"].concat()), "no merge is left in progress");
    let head = world.disk.content(&[at, b"/.git/temper-head"].concat()).expect("checked-out head");
    let head = u64::from_le_bytes(head.try_into().expect("fake head spelling"));
    assert_eq!(world.forge.parent(head), Some(world.ours));
    assert_eq!(world.forge.merge_parent(head), Some(world.base));
    assert_eq!(world.forge.tree(head), world.expected);
    let mut tree = world.disk.tree(at);
    tree.retain(|path, _| !path.starts_with(b".git/"));
    assert_eq!(tree, world.expected, "the run sees the committed merge tree");
    assert_eq!(world.forge.branch(b"forge/temper", b"topic"), Some(world.ours));
    assert_eq!(world.forge.branch(b"forge/temper", b"main"), Some(world.base));
    assert_eq!(world.forge.branch(b"forge/temper", b"saved"), None);
    assert_eq!(&*world.push(true, false), &[Landing::Landed { commit: translate::commit(head) }]);
    assert_eq!(world.forge.branch(b"forge/temper", b"saved"), Some(head));
    assert_eq!(world.forge.branch(b"forge/temper", b"topic"), Some(world.ours));
    head
}

fn new_work_on_merge(world: &mut World, at: &[u8], merge: u64) {
    world.disk.write(&[at, b"/new-work"].concat(), b"after the clean merge\n");
    let landed = world.push(false, false);
    let [Landing::Landed { commit }] = &*landed else { panic!("new work delivered") };
    let head = translate::fake(*commit);
    assert_ne!(head, merge);
    assert_eq!(world.forge.parent(head), Some(merge));
    assert_eq!(world.forge.merge_parent(head), None, "new work has one parent");
    let mut expected = world.expected.clone();
    expected.insert(b"new-work".to_vec(), b"after the clean merge\n".to_vec());
    assert_eq!(world.forge.tree(head), expected);
}

/// A contained producer resumes the saved tree, then delivers a new ordinary commit.
fn resume_saved_work(world: &mut World, workspace: Token) {
    let at = translate::path(&temper_worker_domain_checkout::git::Place {
        git: None,
        workspace,
        repository: b"temper".as_slice().into(),
    });
    world.disk.write(&[at.as_slice(), b"/saved-only"].concat(), b"unfinished work\n");
    let saved = world.push(true, false);
    let Landing::Landed { commit: saved } = saved[0] else { panic!("saved tree") };
    let saved_head = translate::fake(saved);
    let expected = world.forge.tree(saved_head);
    assert_eq!(world.forge.parent(saved_head), Some(world.ours));
    assert_eq!(world.forge.merge_parent(saved_head), None);
    let hold = world.hold.expect("first held");
    world.finish(Event::Release { hold }, false);
    let spec = Spec {
        files: None,
        documents: None,
        rerun: None,
        bases: false,
        key: b"merge".as_slice().into(),
        repositories: Box::new([Repository {
            copy: false,
            offer: None,
            admit: false,
            prefixes: Box::new([]),
            name: b"temper".as_slice().into(),
            remote: b"forge/temper".as_slice().into(),
            git: None,
            start: Start::Merge { branch: b"saved".as_slice().into(), base: translate::commit(world.base) },
            identity: 0,
            account: None,
            push: Some(b"topic".as_slice().into()),
            expected: None,
            delivered: None,
            pin: None,
            landing: Some(b"main".as_slice().into()),
            save: Some(b"saved".as_slice().into()),
        }]),
    };
    let ready = world.finish(Event::Prepare { client: Token::new(10), spec }, false);
    assert!(matches!(ready, Request::Prepared { prepared: Prepared::Ready { .. }, .. }));
    assert_eq!(&*world.push(false, false), &[Landing::Landed { commit: saved }]);
    assert_eq!(world.forge.branch(b"forge/temper", b"topic"), Some(saved_head));
    assert_eq!(world.forge.tree(saved_head), expected, "saved tree survives the resume");
    assert_eq!(world.forge.merge_parent(saved_head), None);
    world.disk.write(&[at.as_slice(), b"/new-work"].concat(), b"after resume\n");
    let edited = world.push(false, false);
    let Landing::Landed { commit: edited } = edited[0] else { panic!("new work delivered") };
    let edited = translate::fake(edited);
    assert_ne!(edited, saved_head);
    assert_eq!(world.forge.parent(edited), Some(saved_head));
    assert_eq!(world.forge.merge_parent(edited), None, "new work has one parent");
    assert_eq!(world.forge.tree(edited).get(b"saved-only".as_slice()), Some(&b"unfinished work\n".to_vec()));
}

/// A separate activation starts from the pushed topic, without editing it.
/// Move is applied after preparation: an advance or an ancestor rewind.
pub fn retry_existing_change(movement: Option<bool>, ambiguous: bool) {
    let mut world = World::new(91, Case::Unchanged, 64);
    let base = world.forge.advance(b"forge/temper", b"main", b"README.md", b"# app\n");
    let spec = |retry| Spec {
        files: None,
        documents: None,
        rerun: None,
        bases: false,
        key: b"retry".as_slice().into(),
        repositories: Box::new([Repository {
            copy: false,
            offer: None,
            admit: false,
            prefixes: Box::new([]),
            save: Some(b"saved".as_slice().into()),
            git: None,
            name: b"temper".as_slice().into(),
            remote: b"forge/temper".as_slice().into(),
            start: Start::Branch { branch: if retry { b"topic".as_slice().into() } else { b"main".as_slice().into() } },
            identity: 0,
            account: None,
            push: Some(b"topic".as_slice().into()),
            expected: None,
            delivered: None,
            pin: None,
            landing: if retry { Some(b"main".as_slice().into()) } else { None },
        }]),
    };
    let Request::Prepared { prepared: Prepared::Ready { workspace, .. }, .. } =
        world.finish(Event::Prepare { client: Token::new(1), spec: spec(false) }, false)
    else {
        panic!("first ready")
    };
    let path = translate::path(&temper_worker_domain_checkout::git::Place {
        git: None,
        workspace,
        repository: b"temper".as_slice().into(),
    });
    world.disk.write(&[path.as_slice(), b"/README.md"].concat(), b"# app\nChanged by temper.\n");
    let first = world.push(false, false);
    let Landing::Landed { commit: head } = first[0] else { panic!("first landed") };
    let first_hold = world.hold.expect("first held");
    world.finish(Event::Release { hold: first_hold }, false);
    assert!(matches!(
        world.finish(Event::Prepare { client: Token::new(2), spec: spec(true) }, false),
        Request::Prepared { prepared: Prepared::Ready { .. }, .. }
    ));
    assert_ne!(world.hold, Some(first_hold));
    let fake = translate::fake(head);
    assert_eq!(world.forge.parent(fake), Some(base));
    assert_eq!(world.forge.merge_parent(fake), None);
    assert_eq!(
        world.forge.tree(fake).get(b"README.md".as_slice()).expect("preserved README"),
        b"# app\nChanged by temper.\n"
    );
    let remote = match movement {
        Some(true) => world.forge.advance(b"forge/temper", b"topic", b"peer", b"advanced\n"),
        Some(false) => {
            use skein_fake_forge_domain::api as raw;
            world
                .forge
                .api(
                    b"forge/temper",
                    2,
                    raw::Op::Write(raw::Write::DeleteBranch { branch: b"topic".as_slice().into() }),
                )
                .expect("peer deletes topic");
            world.forge.create_branch(b"forge/temper", b"topic", base).expect("peer rewinds topic");
            base
        }
        None => fake,
    };
    let retry = world.push(false, ambiguous);
    assert_eq!(&*retry, if movement.is_some() { &[Landing::Moved][..] } else { &*first });
    assert_eq!(world.forge.branch(b"forge/temper", b"topic"), Some(remote));
    if movement.is_none() {
        assert_eq!(world.forge.parent(remote), Some(base), "retry created no extra commit");
        assert_eq!(world.forge.merge_parent(remote), None);
        assert_eq!(&*world.push(true, false), &[Landing::Unchanged], "save still compares actual start");
    }
    let hold = world.hold.expect("second held");
    world.finish(Event::Release { hold }, false);
    assert_eq!(world.domain.holds(), 0);
}

fn heads_spec(heads: &[u64]) -> Spec {
    Spec {
        files: None,
        documents: None,
        rerun: None,
        bases: false,
        key: b"heads".as_slice().into(),
        repositories: Box::new([Repository {
            copy: false,
            offer: None,
            admit: false,
            prefixes: Box::new([]),
            name: b"temper".as_slice().into(),
            remote: b"forge/temper".as_slice().into(),
            git: None,
            start: Start::Merged {
                branch: b"main".as_slice().into(),
                heads: heads.iter().copied().map(translate::commit).collect(),
            },
            identity: 17,
            account: None,
            push: Some(b"early".as_slice().into()),
            expected: None,
            delivered: None,
            pin: None,
            landing: None,
            save: Some(b"saved".as_slice().into()),
        }]),
    }
}

fn prepare_heads(world: &mut World, heads: &[u64]) -> (Token, Vec<u8>) {
    prepare_single(world, heads_spec(heads))
}

fn prepare_single(world: &mut World, spec: Spec) -> (Token, Vec<u8>) {
    prepare_single_with(world, spec, |_, _| {})
}

fn prepare_single_with(world: &mut World, spec: Spec, before_io: impl FnMut(&mut World, &Op)) -> (Token, Vec<u8>) {
    let Request::Prepared { prepared: Prepared::Ready { replayed: _, workspace, conflicts }, .. } =
        world.finish_with(Event::Prepare { client: Token::new(9), spec }, false, before_io)
    else {
        panic!("single repository prepared")
    };
    assert!(conflicts.is_empty());
    let at = translate::path(&temper_worker_domain_checkout::git::Place {
        workspace,
        repository: b"temper".as_slice().into(),
        git: None,
    });
    (workspace, at)
}

fn release_heads(world: &mut World) {
    let hold = world.hold.expect("held until release");
    assert!(matches!(world.finish(Event::Release { hold }, false), Request::Released { .. }));
    assert_eq!(world.domain.holds(), 0);
}

/// Each prepare merge commits locally; delivery creates one branch holding all heads.
pub fn merged_heads() {
    let mut world = World::new(73, Case::Clean, 64);
    let root = world.forge.parent(world.ours).expect("fork point");
    world.forge.create_branch(b"forge/temper", b"second", root).expect("second head");
    let second = world.forge.advance(b"forge/temper", b"second", b"second", b"head two\n");
    world.expected.insert(b"second".to_vec(), b"head two\n".to_vec());
    world.forge.moves();
    let heads = [world.ours, second];
    prepare_heads(&mut world, &heads);
    assert!(world.forge.moves().is_empty(), "prepare moves no remote branch");
    assert_eq!(&*world.push(true, false), &[Landing::Unchanged], "merged tree is the save baseline");
    let pushed = world.push(false, false);
    let Landing::Landed { commit } = pushed[0] else { panic!("first delivery lands") };
    let last = translate::fake(commit);
    let first = world.forge.parent(last).expect("first merge");
    assert_eq!(world.forge.parent(first), Some(world.base));
    assert_eq!(world.forge.merge_parent(first), Some(world.ours));
    assert_eq!(world.forge.merge_parent(last), Some(second));
    assert_eq!(world.forge.tree(last), world.expected);
    assert_eq!(world.forge.branch(b"forge/temper", b"early"), Some(last));
    assert_eq!(world.forge.branch(b"forge/temper", b"saved"), None);
    // The fake store records full messages and both parents; the operation names its author.
    let expected_first = expected_merge_message(world.ours);
    let expected_second = expected_merge_message(second);
    assert_eq!(world.forge.message(first), expected_first.as_bytes());
    assert_eq!(world.forge.message(last), expected_second.as_bytes());
    assert_eq!(
        world.commits,
        vec![
            (translate::commit(world.base), translate::commit(world.ours), 17, expected_first.into_bytes()),
            (translate::commit(first), translate::commit(second), 17, expected_second.into_bytes()),
        ]
    );
    release_heads(&mut world);
}

/// A second head conflicts; release and retry discard every partial merge and marker.
pub fn conflicting_head() {
    let mut world = World::new(79, Case::Clean, 64);
    let root = world.forge.parent(world.ours).expect("fork point");
    world.base = world.forge.advance(b"forge/temper", b"main", b"code", b"base edit\n");
    world.forge.create_branch(b"forge/temper", b"second", root).expect("second head");
    let second = world.forge.advance(b"forge/temper", b"second", b"code", b"conflicting edit\n");
    world.forge.create_branch(b"forge/temper", b"early/base", world.base).expect("early base branch");
    world.forge.moves();
    let mut spec = heads_spec(&[world.ours, second]);
    let Start::Merged { branch, .. } = &mut spec.repositories[0].start else { panic!("merged start") };
    *branch = b"early/base".as_slice().into();
    let failed = world.finish(Event::Prepare { client: Token::new(9), spec }, false);
    let Request::Prepared { prepared: Prepared::Failed { failure, detail }, .. } = failed else {
        panic!("a conflicting merged head fails: {failed:?}")
    };
    assert_eq!(failure, Failure::Conflicted { repository: 0, head: translate::commit(second) });
    let title = expected_merge_message(second);
    let hex = title.strip_prefix("Merge ").expect("merge title prefix");
    assert_eq!(detail.as_ref(), format!("merge: Conflicted (workspace 0, repository 0 temper, command none, operation 0 ms of 10000 ms, prepare 0 ms, queued 0 ms): head {hex} does not merge into early/base").as_bytes());
    assert_eq!(world.domain.holds(), 1);
    let hold = world.hold.expect("failed hold stays");
    for event in [
        Event::Push { way: None, hold, message: Message { title: b"push".as_slice().into(), body: Box::new([]) } },
        Event::Save { hold, message: Message { title: b"save".as_slice().into(), body: Box::new([]) } },
    ] {
        assert!(matches!(
            world.finish(event, false),
            Request::Pushed { outcome: Outcome::Refused { .. }, .. }
                | Request::Saved { outcome: Outcome::Refused { .. }, .. }
        ));
    }
    assert!(world.forge.moves().is_empty(), "failed preparation neither pushes nor saves");
    assert_eq!(world.forge.branch(b"forge/temper", b"early"), None);
    assert_eq!(world.forge.branch(b"forge/temper", b"saved"), None);
    release_heads(&mut world);
    let heads = [world.base];
    let (_, at) = prepare_heads(&mut world, &heads);
    let mut expected = world.forge.tree(world.base);
    expected.insert(b"code".to_vec(), b"base edit\n".to_vec());
    let mut tree = world.disk.tree(&at);
    tree.retain(|path, _| !path.starts_with(b".git/"));
    assert_eq!(tree, expected, "next prepare resets partial merges and markers");
    assert_eq!(&*world.push(true, false), &[Landing::Unchanged]);
    assert_eq!(&*world.push(false, false), &[Landing::Unchanged]);
    assert_eq!(world.forge.moves().len(), 0);
    release_heads(&mut world);
}

fn expected_merge_message(head: u64) -> String {
    use std::fmt::Write as _;
    let mut message = String::from("Merge ");
    for byte in skein_fake_forge_domain::object_bytes(head) {
        write!(&mut message, "{byte:02x}").expect("write to string");
    }
    message
}

/// A goal starts on main (g), brings its run head in, and writes only topic (r)
/// (temper/docs/design/domain/worker/checkouts.md).
#[expect(clippy::too_many_lines, reason = "one scenario holds the goal start, its pin and delivery together")]
pub fn goal_later_run(case: Case) {
    let mut world = World::new(73, case, 64);
    assert!(matches!(case, Case::Contained | Case::Resumed | Case::Conflict));
    if matches!(case, Case::Contained) {
        assert_eq!(
            world.forge.push(b"forge/temper", b"main", world.ours, None).expect("g holds r"),
            temper_fake_checkout::git::Pushed::Pushed
        );
        world.base = world.forge.advance(b"forge/temper", b"main", b"goal-only", b"landed in g\n");
        world.expected = world.forge.tree(world.base);
    }
    world.forge.moves();
    let spec = Spec {
        files: None,
        documents: None,
        rerun: None,
        bases: false,
        key: b"goal".as_slice().into(),
        repositories: Box::new([Repository {
            copy: false,
            offer: None,
            admit: false,
            prefixes: Box::new([]),
            name: b"temper".as_slice().into(),
            remote: b"forge/temper".as_slice().into(),
            git: None,
            start: Start::Merge { branch: b"main".as_slice().into(), base: translate::commit(world.ours) },
            identity: 17,
            account: None,
            push: Some(b"topic".as_slice().into()),
            expected: None,
            delivered: None,
            pin: None,
            landing: Some(b"main".as_slice().into()),
            save: Some(b"saved".as_slice().into()),
        }]),
    };
    let Request::Prepared { prepared: Prepared::Ready { replayed: _, workspace, conflicts }, .. } =
        world.finish(Event::Prepare { client: Token::new(9), spec }, false)
    else {
        panic!("goal start prepared")
    };
    let at = translate::path(&temper_worker_domain_checkout::git::Place {
        git: None,
        workspace,
        repository: b"temper".as_slice().into(),
    });
    assert!(world.forge.moves().is_empty(), "prepare moves neither g nor r");
    assert_eq!(
        world.branch_fetches.iter().filter(|branch| branch.as_slice() == b"main").count(),
        1,
        "g is fetched once"
    );
    assert_eq!(
        world.disk.content(&[at.as_slice(), b"/.git/refs/temper/landing"].concat()),
        Some(world.base.to_le_bytes().as_slice()),
        "the pin stays at g's tip"
    );
    let prepared = match case {
        Case::Contained => {
            assert!(conflicts.is_empty());
            assert!(world.commits.is_empty(), "g already contains r: prepare adds no merge");
            assert!(!world.disk.exists(&[at.as_slice(), b"/.git/MERGE_HEAD"].concat()));
            Some(world.base)
        }
        Case::Resumed => {
            assert!(conflicts.is_empty());
            assert_eq!(
                world.commits,
                vec![(
                    translate::commit(world.base),
                    translate::commit(world.ours),
                    17,
                    expected_merge_message(world.ours).into_bytes(),
                )],
                "the clean merge into g is committed before the run"
            );
            assert!(!world.disk.exists(&[at.as_slice(), b"/.git/MERGE_HEAD"].concat()));
            let head = world.disk.content(&[at.as_slice(), b"/.git/temper-head"].concat()).expect("prepared head");
            Some(u64::from_le_bytes(head.try_into().expect("fake head spelling")))
        }
        Case::Conflict => {
            assert_eq!(conflicts.len(), 1);
            assert_eq!(conflicts[0].repository, 0);
            assert_eq!(&*conflicts[0].files, &[Box::<[u8]>::from(b"code".as_slice())]);
            assert!(world.commits.is_empty(), "the conflicting merge stays in progress");
            assert!(world.disk.exists(&[at.as_slice(), b"/.git/MERGE_HEAD"].concat()));
            assert_eq!(
                &*world.push(false, false),
                &[Landing::Conflicted { files: Box::new([b"code".as_slice().into()]) }]
            );
            assert!(world.forge.moves().is_empty(), "markers prevent delivery");
            world.disk.write(&[at.as_slice(), b"/code"].concat(), b"resolved\n");
            None
        }
        Case::Clean | Case::PastTheBound | Case::Unchanged | Case::Moved | Case::Ambiguous | Case::Saved => {
            unreachable!("goal cases")
        }
    };
    let mut tree = world.disk.tree(&at);
    tree.retain(|path, _| !path.starts_with(b".git/"));
    assert_eq!(tree, world.expected, "the run sees g with r's work");
    assert_eq!(world.forge.branch(b"forge/temper", b"topic"), Some(world.ours));
    let pushed = world.push(false, false);
    let [Landing::Landed { commit }] = &*pushed else { panic!("delivery fast-forwards r: {pushed:?}") };
    let head = translate::fake(*commit);
    if let Some(prepared) = prepared {
        assert_eq!(head, prepared, "empty delivery pushes the prepared head without another commit");
    }
    if matches!(case, Case::Contained) {
        assert_eq!(world.forge.parent(head), Some(world.ours));
        assert_eq!(world.forge.merge_parent(head), None);
    } else {
        assert_eq!(world.forge.parent(head), Some(world.base));
        assert_eq!(world.forge.merge_parent(head), Some(world.ours));
    }
    assert_eq!(world.forge.tree(head), world.expected);
    assert_eq!(world.forge.branch(b"forge/temper", b"topic"), Some(head));
    assert_eq!(world.forge.branch(b"forge/temper", b"main"), Some(world.base), "g is never pushed");
    assert_eq!(world.push(false, false), pushed, "a repeated delivery keeps the same head");
    release_heads(&mut world);
}

fn design_world() -> World {
    let seed = 73;
    let forge =
        Forge::with_limits(seed, skein_fake_forge_domain::Limits { content_bytes: 65_537, ..crate::forge::LIMITS });
    let mut world = World::with_forge(forge, seed, Case::Clean, 64, 1, 255);
    world.forge.create_branch(b"forge/temper", b"g", world.ours).expect("g created");
    world
}

fn design_spec(tip: u64) -> Spec {
    Spec {
        files: None,
        documents: None,
        rerun: None,
        bases: false,
        key: b"design".as_slice().into(),
        repositories: Box::new([Repository {
            copy: false,
            offer: None,
            admit: false,
            prefixes: Box::new([]),
            name: b"temper".as_slice().into(),
            remote: b"forge/temper".as_slice().into(),
            git: None,
            start: Start::Branch { branch: b"g".as_slice().into() },
            identity: 17,
            account: None,
            push: Some(b"g".as_slice().into()),
            expected: Some(translate::commit(tip)),
            delivered: None,
            pin: None,
            landing: Some(b"g".as_slice().into()),
            save: Some(b"saved".as_slice().into()),
        }]),
    }
}

fn design_start() -> (World, Vec<u8>, u64) {
    let mut world = design_world();
    let tip = world.ours;
    let at = prepare_design(&mut world, tip);
    (world, at, tip)
}

fn prepare_design(world: &mut World, tip: u64) -> Vec<u8> {
    let (_, at) = prepare_single(world, design_spec(tip));
    assert_eq!(world.branch_fetches, [b"g".to_vec()], "g is fetched once during prepare");
    assert_eq!(
        world.disk.content(&[at.as_slice(), b"/.git/refs/temper/landing"].concat()),
        Some(tip.to_le_bytes().as_slice())
    );
    let mut tree = world.disk.tree(&at);
    tree.retain(|path, _| !path.starts_with(b".git/"));
    assert_eq!(tree, world.forge.tree(tip), "the run starts on g's tree");
    world.forge.moves();
    at
}

const PASS_MOVES: [(&[u8], &[u8], &[u8]); 2] = [
    (b"pass/milestone-held/README.md", b"pass/held/README.md", b"# Held milestone\n"),
    (b"pass/milestone-held/recipe", b"pass/held/recipe", b"run the checks\n"),
];
const PASS_OTHER: &[u8] = b"pass/other.md";
const CHANGE: &[u8] = b"change";

fn pass_merge(world: &mut World, files: &[(&[u8], &[u8])]) -> (u64, u64) {
    let base = world.ours;
    let mut tree = world.forge.tree(base);
    for (path, contents) in files {
        tree.insert(path.to_vec(), contents.to_vec());
    }
    let added = world.forge.store(base, None, false, tree.clone(), b"Add pass files").expect("new files");
    let merge = world.forge.store(base, Some(added), true, tree, b"Merge pass files").expect("merge of pass files");
    (added, merge)
}

pub fn deletes_and_moves_from_a_pushed_merge() {
    let files: Vec<_> = PASS_MOVES
        .iter()
        .map(|&(from, _, bytes)| (from, bytes))
        .chain([(PASS_OTHER, b"# Other pass\n".as_slice())])
        .collect();
    for unchecked in [false, true] {
        let mut world = design_world();
        let (_, merge) = pass_merge(&mut world, &files);
        world.forge.push(b"forge/temper", b"g", merge, Some(world.ours)).expect("push goal merge");
        let mut spec = design_spec(merge);
        spec.repositories[0].push = Some(CHANGE.into());
        spec.repositories[0].expected = None;
        let (_, at) = prepare_single(&mut world, spec);

        world.disk.remove(&[at.as_slice(), b"/", PASS_OTHER].concat());
        for (from, to, _) in PASS_MOVES {
            let old = [at.as_slice(), b"/", from].concat();
            let contents = world.disk.content(&old).expect("file from the merge").to_vec();
            world.disk.remove(&old);
            world.disk.write(&[at.as_slice(), b"/", to].concat(), &contents);
        }
        let response = start_delivery(&mut world, unchecked);
        let Request::Pushed { outcome: Outcome::Pushed { landings, .. }, .. } = response else {
            panic!("the delivery or unchecked save finishes: {response:?}");
        };
        let [Landing::Landed { commit }] = landings.as_ref() else { panic!("edits land: {landings:?}") };
        let head = translate::fake(*commit);
        assert_eq!(world.forge.branch(b"forge/temper", CHANGE), Some(head));
        assert_eq!(world.forge.parent(head), Some(merge));
        assert_eq!(world.forge.merge_parent(head), None);
        let tree = world.forge.tree(head);
        assert!(!tree.contains_key(PASS_OTHER));
        for (from, to, contents) in PASS_MOVES {
            assert!(!tree.contains_key(from));
            assert_eq!(tree.get(to).map(Vec::as_slice), Some(contents));
        }
        release_heads(&mut world);
    }
}

pub fn deleting_a_saved_merges_addition_refuses_delivery() {
    let mut world = design_world();
    let base = world.ours;
    let (added, saved) = pass_merge(&mut world, &[(PASS_OTHER, b"# Other pass\n")]);
    world.forge.create_branch(b"forge/temper", b"saved", base).expect("saved branch");
    world.forge.push(b"forge/temper", b"saved", saved, Some(base)).expect("push saved merge");
    world.forge.create_branch(b"forge/temper", CHANGE, base).expect("delivery branch without the merge");
    let mut spec = design_spec(base);
    let repository = &mut spec.repositories[0];
    repository.start = Start::Saved { branch: b"saved".as_slice().into() };
    repository.push = Some(CHANGE.into());
    repository.expected = None;
    repository.landing = None;
    let (_, at) = prepare_single(&mut world, spec);
    world.disk.remove(&[at.as_slice(), b"/", PASS_OTHER].concat());

    let refused = world.push(false, false);
    let [Landing::Explained { fault: Fault::Refused, diagnostic }] = refused.as_ref() else {
        panic!("dropping a saved merge's addition refuses: {refused:?}");
    };
    let second = temper_fake_git::id::id(added);
    let base_id = temper_fake_git::id::id(base);
    let second = std::str::from_utf8(&second).expect("hex commit id");
    let base_id = std::str::from_utf8(&base_id).expect("hex commit id");
    assert_eq!(diagnostic.output(), format!(
        "delivery drops what merging {second} brings: pass/other.md is as their merge base {base_id} has it; take {second}'s side of each and deliver again"
    ).as_bytes());
    assert_eq!(world.forge.branch(b"forge/temper", CHANGE), Some(base));
    assert_eq!(checkout_head(&world, &at), saved, "refusal leaves the saved merge checked out");
    release_heads(&mut world);
}

pub fn design_fast_forward() {
    let (mut world, at, tip) = design_start();
    world.disk.write(&[at.as_slice(), b"/docs/a.md"].concat(), b"design\n");
    let landed = world.push(false, false);
    let [Landing::Landed { commit }] = &*landed else { panic!("design landed: {landed:?}") };
    let head = translate::fake(*commit);
    assert_eq!(world.forge.branch(b"forge/temper", b"g"), Some(head));
    assert_eq!(world.forge.parent(head), Some(tip));
    assert_eq!(world.forge.merge_parent(head), None);
    assert_eq!(
        world.disk.content(&[at.as_slice(), b"/.git/temper-head"].concat()),
        Some(head.to_le_bytes().as_slice())
    );
    release_heads(&mut world);
}

pub fn design_clean_move() {
    let (mut world, at, tip) = design_start();
    let moved = world.forge.advance(b"forge/temper", b"g", b"src/x.rs", b"landed code\n");
    world.disk.write(&[at.as_slice(), b"/docs/a.md"].concat(), b"design\n");
    let landed = world.push(false, false);
    let head = world.forge.branch(b"forge/temper", b"g").expect("g exists");
    assert_ne!(head, moved, "delivery merges the moved tip and pushes");
    assert_eq!(&*landed, &[Landing::DesignMerged { commit: translate::commit(head), tip: translate::commit(moved) }]);
    let delivered = world.forge.parent(head).expect("delivery parent");
    assert_eq!(world.forge.parent(delivered), Some(tip));
    assert_eq!(world.forge.merge_parent(head), Some(moved));
    assert_eq!(world.forge.message(head), b"Merge g");
    assert_eq!(world.commits, vec![(translate::commit(delivered), translate::commit(moved), 17, b"Merge g".to_vec())]);
    assert_eq!(
        world.disk.content(&[at.as_slice(), b"/.git/temper-head"].concat()),
        Some(head.to_le_bytes().as_slice())
    );
    assert!(!world.disk.exists(&[at.as_slice(), b"/.git/MERGE_HEAD"].concat()));
    assert_eq!(world.disk.content(&[at.as_slice(), b"/src/x.rs"].concat()), Some(b"landed code\n".as_slice()));
    assert_eq!(world.push(false, false), landed, "repeat keeps the landing");
    world.disk.write(&[at.as_slice(), b"/docs/b.md"].concat(), b"next\n");
    world.push(false, false);
    let next = world.forge.branch(b"forge/temper", b"g").expect("g exists");
    assert_eq!(world.forge.parent(next), Some(head), "next delivery builds on pushed merge");
    assert_eq!(world.pins, 1, "design deliveries never move the prepare pin");
    assert_eq!(
        world.disk.content(&[at.as_slice(), b"/.git/refs/temper/landing"].concat()),
        Some(tip.to_le_bytes().as_slice())
    );
    release_heads(&mut world);
}

pub fn design_conflicting_move() {
    let (mut world, at, _) = design_start();
    let moved = world.forge.advance(b"forge/temper", b"g", b"docs/a.md", b"other design\n");
    world.disk.write(&[at.as_slice(), b"/docs/a.md"].concat(), b"our design\n");
    let refused = world.push(false, false);
    assert_eq!(
        &*refused,
        &[Landing::DesignConflict { files: Box::new([b"docs/a.md".as_slice().into()]) }],
        "design conflicts never end stale"
    );
    assert_eq!(world.forge.branch(b"forge/temper", b"g"), Some(moved));
    assert_eq!(
        world.disk.content(&[at.as_slice(), b"/.git/MERGE_HEAD"].concat()),
        Some(moved.to_le_bytes().as_slice())
    );
    let ours = world.disk.content(&[at.as_slice(), b"/.git/temper-head"].concat()).expect("delivery head");
    let ours = u64::from_le_bytes(ours.try_into().expect("fake id"));
    assert!(
        world.disk.content(&[at.as_slice(), b"/docs/a.md"].concat()).expect("conflicted file").starts_with(b"<<<<<<< ")
    );
    assert_eq!(
        &*world.push(false, false),
        &[Landing::Conflicted { files: Box::new([b"docs/a.md".as_slice().into()]) }]
    );
    world.disk.write(&[at.as_slice(), b"/docs/a.md"].concat(), b"resolved\n");
    world.push(false, false);
    let head = world.forge.branch(b"forge/temper", b"g").expect("g exists");
    assert_eq!(world.forge.parent(head), Some(ours));
    assert_eq!(world.forge.merge_parent(head), Some(moved));
    release_heads(&mut world);
}

pub fn design_markdown_only() {
    for deletion in [false, true] {
        let (mut world, at, tip) = design_start();
        world.disk.write(&[at.as_slice(), b"/docs/a.md"].concat(), b"design\n");
        if deletion {
            world.disk.remove(&[at.as_slice(), b"/code"].concat());
        } else {
            world.disk.write(&[at.as_slice(), b"/src/z.rs"].concat(), b"more code\n");
            world.disk.write(&[at.as_slice(), b"/src/lib.rs"].concat(), b"code\n");
        }
        let landings = world.push(false, false);
        let path = if deletion { b"code".as_slice() } else { b"src/lib.rs".as_slice() };
        assert_eq!(
            &*landings,
            &[Landing::DesignCode { path: path.into(), goal_plan: None }],
            "first non-Markdown path, in git order"
        );
        assert_eq!(world.forge.branch(b"forge/temper", b"g"), Some(tip), "code additions and deletions are refused");
        assert_eq!(world.push_attempts, 0);
        release_heads(&mut world);
    }
}

pub fn design_takes_goal_plans() {
    let (mut world, at, _) = design_start();
    let place = |name: &[u8]| [at.as_slice(), b"/", name].concat();
    let plan = b"plan\n";
    world.disk.write(&place(b".goal/plan.md"), plan);
    let [Landing::Landed { commit }] = &*world.push(false, false) else { panic!("small plan lands as before") };
    assert_eq!(world.forge.branch(b"forge/temper", b"g"), Some(translate::fake(*commit)));
    assert_eq!(world.forge.tree(translate::fake(*commit))[b".goal/plan.md".as_slice()], plan);

    let max_blob = vec![b'x'; 65_536];
    let longest = goal_name(128);
    world.disk.write(&place(&longest), &max_blob);
    for number in 1..=30 {
        let size = match number {
            1 | 2 => max_blob.len(),
            3 => max_blob.len() - plan.len(),
            _ => 0,
        };
        world.disk.write(&place(format!(".goal/{number:02}.md").as_bytes()), &max_blob[..size]);
    }
    let [Landing::Landed { commit }] = &*world.push(false, false) else { panic!("all exact bounds are inclusive") };
    let head = translate::fake(*commit);
    assert_eq!(world.forge.branch(b"forge/temper", b"g"), Some(head));
    let tree = world.forge.tree(head);
    let sizes: Vec<_> =
        tree.iter().filter(|(name, _)| name.starts_with(b".goal/")).map(|(_, bytes)| bytes.len()).collect();
    assert_eq!(sizes.len(), 32);
    assert_eq!(sizes.iter().sum::<usize>(), 262_144);
    assert_eq!(tree[&longest].len(), 65_536);
    release_heads(&mut world);
}

fn goal_name(length: usize) -> Vec<u8> {
    [b".goal/".as_slice(), &vec![b'n'; length - b".md".len()], b".md"].concat()
}

pub fn design_refuses_a_goal_link() {
    let (mut world, at, tip) = design_start();
    let link = b".goal/link.md";
    // The fake's byte-only trees hold a link's target as its blob. Supply the
    // mode on the local commit, just as a previously committed link would read.
    world.disk.write(&[at.as_slice(), b"/", link].concat(), b"../ours");
    let head = temper_fake_checkout::git::commit(&mut world.forge, &mut world.disk, &at, tip, b"Add a link")
        .expect("local parent")
        .expect("local commit");
    temper_fake_git::tree::mark_link(&mut world.disk, &at, head, link);
    plan_refused(&mut world, tip, link, Why::Link);
    release_heads(&mut world);
}

pub fn design_refuses_out_of_bounds_goal_entries() {
    for (path, size, count, why) in [
        (b".goal/notes/a.md".to_vec(), 1, 0, Why::Directory),
        (goal_name(129), 1, 0, Why::Name),
        (b".goal/big.md".to_vec(), 65_537, 0, Why::FileBytes),
        (b".goal/33.md".to_vec(), 1, 33, Why::Files),
        (b".goal/05.md".to_vec(), 60_000, 5, Why::TotalBytes),
    ] {
        let (mut world, at, tip) = design_start();
        let content = vec![b'x'; size];
        if count == 0 {
            world.disk.write(&[at.as_slice(), b"/", &path].concat(), &content);
        } else {
            for number in (1..=count).rev() {
                let local = [at.as_slice(), format!("/.goal/{number:02}.md").as_bytes()].concat();
                world.disk.write(&local, &content);
            }
        }
        plan_refused(&mut world, tip, &path, why);
        release_heads(&mut world);
    }
}

fn plan_refused(world: &mut World, tip: u64, path: &[u8], why: Why) {
    assert_eq!(world.push(false, false).as_ref(), &[Landing::DesignCode { path: path.into(), goal_plan: Some(why) }]);
    assert_eq!(world.push_attempts, 0, "no push was attempted");
    assert_eq!(world.forge.branch(b"forge/temper", b"g"), Some(tip), "g did not move");
}

pub fn design_takes_untouched_and_delete_only_goal_plans() {
    let mut world = design_world();
    let big = vec![b'x'; 65_537];
    world.forge.advance(b"forge/temper", b"g", b".goal/big.md", &big);
    let tip = world.forge.advance(b"forge/temper", b"g", b".goal/remove.md", b"obsolete");
    let at = prepare_design(&mut world, tip);
    world.disk.write(&[at.as_slice(), b"/docs/a.md"].concat(), b"unrelated design");
    let [Landing::Landed { commit }] = &*world.push(false, false) else { panic!("unrelated design lands") };
    assert_eq!(world.forge.branch(b"forge/temper", b"g"), Some(translate::fake(*commit)));

    world.disk.remove(&[at.as_slice(), b"/.goal/remove.md"].concat());
    let [Landing::Landed { commit }] = &*world.push(false, false) else { panic!("deletion alone lands") };
    let head = translate::fake(*commit);
    assert_eq!(world.forge.branch(b"forge/temper", b"g"), Some(head));
    assert_eq!(world.forge.tree(head)[b".goal/big.md".as_slice()], big);
    assert!(!world.forge.tree(head).contains_key(b".goal/remove.md".as_slice()));
    release_heads(&mut world);
}

pub fn ordinary_delivery_does_not_bound_goal_plans() {
    let mut world = design_world();
    let mut spec = design_spec(world.ours);
    spec.repositories[0].landing = Some(b"main".as_slice().into());
    let (_, at) = prepare_single(&mut world, spec);
    let big = vec![b'x'; 65_537];
    world.disk.write(&[at.as_slice(), b"/.goal/notes/a.md"].concat(), &big);
    let [Landing::Landed { commit }] = &*world.push(false, false) else { panic!("ordinary delivery lands") };
    let head = translate::fake(*commit);
    assert_eq!(world.forge.branch(b"forge/temper", b"g"), Some(head));
    assert_eq!(world.forge.tree(head)[b".goal/notes/a.md".as_slice()], big);
    release_heads(&mut world);
}

pub fn design_checks_the_merged_goal_plan() {
    let (mut world, at, original) = design_start();
    let big = vec![b'x'; 65_537];
    let moved = world.forge.advance(b"forge/temper", b"g", b".goal/big.md", &big);
    world.disk.write(&[at.as_slice(), b"/.goal/plan.md"].concat(), b"plan\n");
    plan_refused(&mut world, moved, b".goal/big.md", Why::FileBytes);
    assert!(matches!(&world.commits[..], [(_, tip, 17, _)] if *tip == translate::commit(moved)), "g merged first");

    let local = [at.as_slice(), b"/.goal/big.md"].concat();
    world.disk.remove(&local);
    let refused = world.push(false, false);
    let [Landing::Explained { fault: Fault::Refused, diagnostic }] = refused.as_ref() else {
        panic!("deleting g's addition refuses: {refused:?}");
    };
    let second = temper_fake_git::id::id(moved);
    let base = temper_fake_git::id::id(original);
    let second = std::str::from_utf8(&second).expect("hex commit id");
    let base = std::str::from_utf8(&base).expect("hex commit id");
    assert_eq!(diagnostic.output(), format!(
        "delivery drops what merging {second} brings: .goal/big.md is as their merge base {base} has it; take {second}'s side of each and deliver again"
    ).as_bytes());
    assert_eq!(world.push_attempts, 0, "no push was attempted");
    assert_eq!(world.forge.branch(b"forge/temper", b"g"), Some(moved), "g did not move");

    world.disk.write(&local, b"small\n");
    let landed = world.push(false, false);
    let [Landing::Landed { commit }] = &*landed else { panic!("correct and deliver again: {landed:?}") };
    let head = translate::fake(*commit);
    assert_eq!(world.forge.branch(b"forge/temper", b"g"), Some(head));
    let tree = world.forge.tree(head);
    assert_eq!(tree[b".goal/plan.md".as_slice()], b"plan\n");
    assert_eq!(tree[b".goal/big.md".as_slice()], b"small\n");
    release_heads(&mut world);
}

pub fn design_moving_again(races: usize) {
    let (mut world, at, _) = design_start();
    world.disk.write(&[at.as_slice(), b"/docs/a.md"].concat(), b"design\n");
    world.push_races = races;
    let landed = world.push(false, false);
    assert_eq!(world.push_attempts, 3, "three leased tries in all");
    assert!(!matches!(&*landed, [Landing::Moved]), "design delivery is never stale");
    let head = world.forge.branch(b"forge/temper", b"g").expect("g exists");
    assert_eq!(world.forge.tree(head).contains_key(b"docs/a.md".as_slice()), races < 3);
    if races == 3 {
        assert_eq!(&*landed, &[Landing::DesignMoving]);
        world.push(false, false);
        let head = world.forge.branch(b"forge/temper", b"g").expect("g exists");
        assert!(
            world.forge.tree(head).contains_key(b"docs/a.md".as_slice()),
            "a refusal leaves the run able to deliver again"
        );
    }
    release_heads(&mut world);
}

pub fn design_no_unchecked_save() {
    let (mut world, at, tip) = design_start();
    world.disk.write(&[at.as_slice(), b"/docs/a.md"].concat(), b"design\n");
    let hold = world.hold.expect("prepared");
    let refused = world.finish(Event::PushUnchecked { hold, deadline: Time::from_nanos(u64::MAX) }, false);
    assert!(
        matches!(refused, Request::Pushed { outcome: Outcome::Pushed { ref landings, .. }, .. } if landings.as_ref() == [Landing::DesignUnchecked])
    );
    assert_eq!(world.forge.branch(b"forge/temper", b"g"), Some(tip), "unchecked save never touches g");
    assert_eq!(world.push_attempts, 0);
    assert_eq!(
        world.disk.content(&[at.as_slice(), b"/.git/temper-head"].concat()),
        Some(tip.to_le_bytes().as_slice()),
        "refused before committing"
    );
    let saved = world.push(true, false);
    assert!(matches!(&*saved, [Landing::Landed { .. }]), "saved-work branch remains writable");
    assert_eq!(world.forge.branch(b"forge/temper", b"g"), Some(tip));
    release_heads(&mut world);
}

fn catch_up_spec(world: &World) -> Spec {
    let mut spec = heads_spec(&[world.ours]);
    spec.repositories[0].landing = Some(b"main".as_slice().into());
    spec
}

fn catch_up_start() -> (World, Vec<u8>) {
    let mut world = World::new(83, Case::Clean, 64);
    let spec = catch_up_spec(&world);
    let (_, at) = prepare_single(&mut world, spec);
    world.forge.moves();
    (world, at)
}

fn checkout_head(world: &World, at: &[u8]) -> u64 {
    u64::from_le_bytes(
        world.disk.content(&[at, b"/.git/temper-head"].concat()).expect("HEAD").try_into().expect("fake id"),
    )
}

fn land_dependency(world: &mut World, ancestry: bool, conflict: bool) -> u64 {
    let mut tree = world.expected.clone();
    if conflict {
        tree.insert(b"work".to_vec(), b"landed edit\n".to_vec());
    }
    let tip = world
        .forge
        .store(world.base, ancestry.then_some(world.ours), false, tree, b"Dependency landed")
        .expect("a landing changes main");
    assert_eq!(
        world.forge.push(b"forge/temper", b"main", tip, Some(world.base)),
        Ok(temper_fake_checkout::git::Pushed::Pushed)
    );
    delete_branch(world, b"topic");
    assert_eq!(world.forge.branch(b"forge/temper", b"topic"), None);
    assert_eq!(world.forge.merge_parent(tip), ancestry.then_some(world.ours));
    world.forge.moves();
    tip
}

fn delete_branch(world: &mut World, branch: &[u8]) {
    world
        .forge
        .api(
            b"forge/temper",
            2,
            skein_fake_forge_domain::api::Op::Write(skein_fake_forge_domain::api::Write::DeleteBranch {
                branch: branch.into(),
            }),
        )
        .expect("branch deleted");
}

fn start_delivery(world: &mut World, unchecked: bool) -> Request {
    let hold = world.hold.expect("prepared");
    let event = if unchecked {
        Event::PushUnchecked { hold, deadline: Time::from_nanos(u64::MAX) }
    } else {
        Event::Push {
            way: None,
            hold,
            message: Message { title: b"Producer work".as_slice().into(), body: b"Checked tree".as_slice().into() },
        }
    };
    world.finish(event, false)
}

/// A save that reaches its deadline keeps earlier landings but asks nothing more.
pub fn save_runs_past_deadline() {
    const FIRST: &[u8] = b"first";
    const LAST: &[u8] = b"last";
    const REMOTE: &[u8] = b"forge/temper";
    let mut world = World::new(89, Case::Clean, 64);
    world.env.limits.repositories = 3;
    world.domain = Domain::new(&world.env.limits);
    let plain = |name: &[u8]| {
        let mut repository = heads_spec(&[]).repositories.into_vec().pop().expect("one repository");
        repository.name = name.into();
        repository.start = Start::Base { branch: b"main".as_slice().into() };
        repository.push = Some(name.into());
        repository.save = None; // No background marks obscure the save's IO boundary.
        repository
    };
    let mut spec = catch_up_spec(&world);
    let mut merged = spec.repositories.into_vec().pop().expect("one merged repository");
    merged.save = None;
    spec.repositories = Box::new([plain(FIRST), merged, plain(LAST)]);
    let (workspace, at) = prepare_single(&mut world, spec);
    let first =
        translate::path(&temper_worker_domain_checkout::git::Place { workspace, repository: FIRST.into(), git: None });
    world.disk.write(&[first.as_slice(), b"/code"].concat(), b"first edit\n");
    world.disk.write(&[at.as_slice(), b"/work"].concat(), b"producer work\n");
    land_dependency(&mut world, false, false);

    let hold = world.hold.expect("prepared");
    let deadline = world.env.now.saturating_add(Duration::from_secs(1));
    let answer = world.finish_with(Event::PushUnchecked { hold, deadline }, false, |world, op| {
        assert!(world.env.now < deadline, "no new save operation at or after the deadline: {op:?}");
        if matches!(op, Op::Commit { at, .. } if at.repository.as_ref() == b"temper") {
            world.env.now = deadline;
        }
    });
    let Request::Pushed { outcome: Outcome::Pushed { landings, .. }, .. } = answer else {
        panic!("the expired save is answered, not sent to the engine: {answer:?}");
    };
    let [Landing::Landed { commit }, Landing::Explained { fault: Fault::Refused, diagnostic }, Landing::Aborted] =
        landings.as_ref()
    else {
        panic!("the expired repository is refused after the first landed: {landings:?}");
    };
    assert_eq!(diagnostic.output(), b"the save ran past its deadline");
    assert_eq!(world.forge.branch(REMOTE, FIRST), Some(translate::fake(*commit)));
    assert_eq!(world.forge.branch(REMOTE, b"early"), None);
    assert_eq!(world.forge.branch(REMOTE, LAST), None);
    assert_eq!(dependency_questions(&world), 0);
    assert_eq!(world.push_attempts, 1);
    let next = world.finish(Event::PushUnchecked { hold, deadline }, false);
    assert!(matches!(next, Request::Pushed { outcome: Outcome::Pushed { landings, .. }, .. } if matches!(&*landings,
        [Landing::Explained { fault: Fault::Refused, .. }, Landing::Aborted, Landing::Aborted])));
    release_heads(&mut world);
}

fn ask_dependency(world: &mut World, unchecked: bool) {
    assert_eq!(
        start_delivery(world, unchecked),
        Request::DependencyLanded { client: Token::new(9), head: translate::commit(world.ours) }
    );
    assert_eq!(dependency_questions(world), 1, "exactly one question, no operation in flight");
    assert_eq!(world.push_attempts, 0);
}

fn dependency_questions(world: &World) -> usize {
    world.trace.iter().filter(|line| line.starts_with("DependencyLanded")).count()
}

fn answer_dependency(world: &mut World, landed: bool) -> Box<[Landing]> {
    answer_dependency_with(world, landed, |_, _| {})
}

fn answer_dependency_with(world: &mut World, landed: bool, before_io: impl FnMut(&mut World, &Op)) -> Box<[Landing]> {
    let hold = world.hold.expect("waiting");
    let answer = world.finish_with(Event::DependencyLanded { hold, landed }, false, before_io);
    let Request::Pushed { outcome: Outcome::Pushed { landings, .. }, .. } = answer else {
        panic!("push ends: {answer:?}")
    };
    landings
}

fn assert_pin(world: &World, at: &[u8], tip: u64) {
    assert_eq!(world.disk.content(&[at, b"/.git/refs/temper/landing"].concat()), Some(tip.to_le_bytes().as_slice()));
}

/// Squashed heads absent from the remote cause a local catch-up before another checked delivery.
pub fn dependency_caught_up(unchecked: bool) {
    for edited in [false, true] {
        let (mut world, at) = catch_up_start();
        let prepared = checkout_head(&world, &at);
        if edited {
            world.disk.write(&[at.as_slice(), b"/work"].concat(), b"producer work\n");
        }
        let tip = land_dependency(&mut world, false, false);
        world.forge.publish_counts(b"forge/temper", b"{\"checks\":1}\n");
        ask_dependency(&mut world, unchecked);
        let landings = answer_dependency(&mut world, true);
        counts::assert_ref(&world, &at, None);
        let merge = checkout_head(&world, &at);
        assert_pin(&world, &at, tip);
        assert_eq!(world.pins, 2, "only prepare and catch-up move the pin");
        assert_eq!(world.forge.merge_parent(merge), Some(tip));
        let work = world.forge.parent(merge).expect("work is first");
        if edited {
            assert_eq!(world.forge.parent(work), Some(prepared));
            assert_eq!(
                world.forge.message(work),
                if unchecked {
                    b"Unchecked: work in progress, saved before a question".as_slice()
                } else {
                    b"Producer work\n\nChecked tree".as_slice()
                }
            );
            assert_eq!(world.forge.tree(work).get(b"work".as_slice()), Some(&b"producer work\n".to_vec()));
        } else {
            assert_eq!(work, prepared, "an unchanged tree commits nothing before merging");
        }
        let mut expected = world.forge.tree(tip);
        if edited {
            expected.insert(b"work".to_vec(), b"producer work\n".to_vec());
        }
        assert_eq!(world.forge.tree(merge), expected);
        assert_eq!(world.forge.message(merge), b"Merge main");
        if unchecked {
            assert_eq!(
                &*landings,
                &[Landing::CaughtUpSaved { commit: translate::commit(merge), tip: translate::commit(tip) }]
            );
            assert_eq!(world.forge.branch(b"forge/temper", b"early"), Some(merge));
            let checked = world.push(false, false);
            let [Landing::Landed { commit }] = &*checked else { panic!("checked delivery lands") };
            assert_ne!(translate::fake(*commit), merge, "a checked delivery after a save makes a fresh commit");
            assert_eq!(world.forge.parent(translate::fake(*commit)), Some(merge));
        } else {
            assert_eq!(&*landings, &[Landing::CaughtUp { tip: translate::commit(tip) }]);
            assert_eq!(world.push_attempts, 0, "the checked tree preceded the merge: push nothing");
            assert_eq!(world.forge.moves(), Vec::new());
            assert_eq!(world.forge.branch(b"forge/temper", b"early"), None);
            assert_eq!(&*world.push(false, false), &[Landing::Landed { commit: translate::commit(merge) }]);
        }
        let pushed = world.forge.branch(b"forge/temper", b"early").expect("delivery lands");
        assert_eq!(world.forge.tree(pushed), expected);
        release_heads(&mut world);
    }
}

fn catch_up_from_held_mark() -> (World, Vec<u8>, u64) {
    use temper_worker_domain_checkout::git::Want;

    let mut world = World::new(83, Case::Clean, 64);
    let tip = land_dependency(&mut world, false, false);
    let spec = catch_up_spec(&world);
    let mut kept = None;
    prepare_single_with(&mut world, spec, |_, op| {
        if let Op::Keep { mark, .. } = op {
            kept.clone_from(mark);
        }
    });
    world.domain = Domain::new(&world.env.limits);
    world.domain.restore_workspaces(Box::new([kept.expect("prepare stored a held mark")]));
    world.hold = None;
    // The restarted worker saves the old checkout, but the ref vanishes before
    // it can take the save up. The prepare falls back to its assigned merged start.
    let spec = catch_up_spec(&world);
    let (_, at) = prepare_single_with(&mut world, spec, |world, op| {
        if let Op::Fetch { want: Want::Branch { branch }, .. } = op
            && branch.as_ref() == b"saved"
        {
            delete_branch(world, branch);
        }
    });
    world.forge.moves();
    world.push_attempts = 0;
    (world, at, tip)
}

fn assert_covered_head(world: &World, at: &[u8], merge: u64, message: &[u8]) -> u64 {
    let head = checkout_head(world, at);
    assert_eq!(world.forge.parent(head), Some(merge), "the single parent is the start's merge");
    assert_eq!(world.forge.merge_parent(head), None);
    assert_eq!(world.forge.tree(head), world.expected, "the cover does not change the tree");
    assert_eq!(world.forge.message(head), message);
    head
}

pub fn dependency_tip_already_contained_save() {
    let (mut world, at, _) = catch_up_from_held_mark();
    let merge = checkout_head(&world, &at);
    ask_dependency(&mut world, true);

    let landings = answer_dependency(&mut world, true);
    let [Landing::Landed { commit }] = landings.as_ref() else { panic!("a save without a merge lands: {landings:?}") };
    let head = assert_covered_head(&world, &at, merge, b"Unchecked: work in progress, saved before a question");
    assert_eq!(*commit, translate::commit(head));
    assert_eq!(world.forge.branch(b"forge/temper", b"early"), Some(head));
    assert_eq!(dependency_questions(&world), 1);
    release_heads(&mut world);
}

pub fn dependency_tip_already_contained_delivery() {
    let (mut world, at, tip) = catch_up_from_held_mark();
    let merge = checkout_head(&world, &at);
    ask_dependency(&mut world, false);

    assert_eq!(&*answer_dependency(&mut world, true), &[Landing::CaughtUp { tip: translate::commit(tip) }]);
    assert_eq!(world.push_attempts, 0, "even an unchanged tree must be checked again");
    let head = assert_covered_head(&world, &at, merge, b"Producer work\n\nChecked tree");
    assert_eq!(&*world.push(false, false), &[Landing::Landed { commit: translate::commit(head) }]);
    assert_eq!(world.forge.branch(b"forge/temper", b"early"), Some(head));
    assert_eq!(dependency_questions(&world), 1);
    release_heads(&mut world);
}

pub fn dependency_kept_ancestry() {
    let (mut world, at) = catch_up_start();
    world.disk.write(&[at.as_slice(), b"/work"].concat(), b"producer work\n");
    let tip = land_dependency(&mut world, true, false);
    let landings = world.push(false, false);
    let [Landing::Landed { commit }] = &*landings else { panic!("reachable second parent lands") };
    assert!(world.trace.iter().all(|line| !line.starts_with("DependencyLanded")));
    assert_eq!(world.forge.tree(translate::fake(*commit)).get(b"work".as_slice()), Some(&b"producer work\n".to_vec()));
    assert!(world.forge.is_ancestor(world.ours, tip));
    assert_pin(&world, &at, world.base);
    release_heads(&mut world);
}

pub fn dependency_catch_up_conflict() {
    for unchecked in [false, true] {
        let (mut world, at) = catch_up_start();
        world.disk.write(&[at.as_slice(), b"/work"].concat(), b"producer work\n");
        let tip = land_dependency(&mut world, false, true);
        ask_dependency(&mut world, unchecked);
        assert_eq!(
            &*answer_dependency(&mut world, true),
            &[Landing::CaughtUpConflict { files: Box::new([b"work".as_slice().into()]) }]
        );
        assert_eq!(
            world.disk.content(&[at.as_slice(), b"/.git/MERGE_HEAD"].concat()),
            Some(tip.to_le_bytes().as_slice())
        );
        let work = checkout_head(&world, &at);
        assert_eq!(world.forge.branch(b"forge/temper", b"early"), None);
        let Request::Pushed { outcome: Outcome::Pushed { landings, .. }, .. } = start_delivery(&mut world, true) else {
            panic!("save refused")
        };
        assert_eq!(&*landings, &[Landing::Conflicted { files: Box::new([b"work".as_slice().into()]) }]);
        assert_eq!(world.push_attempts, 0);
        world.disk.write(&[at.as_slice(), b"/work"].concat(), b"settled\n");
        let landings = world.push(false, false);
        let [Landing::Landed { commit }] = &*landings else { panic!("settled merge lands") };
        let merge = translate::fake(*commit);
        assert_eq!(world.forge.parent(merge), Some(work));
        assert_eq!(world.forge.merge_parent(merge), Some(tip));
        assert_pin(&world, &at, tip);
        release_heads(&mut world);
    }
}

fn assert_parent_refused(landings: &[Landing]) {
    let [Landing::Explained { fault: Fault::Refused, diagnostic }] = landings else {
        panic!("parent refused: {landings:?}")
    };
    assert_eq!(diagnostic.output(), b"delivery second parent is not reachable from the branch's remote");
}

pub fn dependency_catches_up_only_once() {
    let (mut world, at, _) = catch_up_from_held_mark();
    let merge = checkout_head(&world, &at);
    ask_dependency(&mut world, true);
    let fetches = world.branch_fetches.len();
    let landings = answer_dependency_with(&mut world, true, |world, op| {
        if matches!(op, Op::Commit { snapshot: Some(_), .. }) {
            // Make the restarted snapshot read the same merge and unreachable
            // second parent, as if catch-up had kept the head without changing it.
            world.disk.write(&[at.as_slice(), b"/.git/temper-head"].concat(), &merge.to_le_bytes());
        }
    });
    assert_parent_refused(&landings);
    assert_eq!(dependency_questions(&world), 1);
    assert_eq!(&world.branch_fetches[fetches..], &[b"main".to_vec()]);
    assert_eq!(world.push_attempts, 0);
    release_heads(&mut world);
}

pub fn dependency_not_landed() {
    for unchecked in [false, true] {
        let (mut world, at) = catch_up_start();
        let head = checkout_head(&world, &at);
        world.disk.write(&[at.as_slice(), b"/work"].concat(), b"producer work\n");
        land_dependency(&mut world, false, false);
        ask_dependency(&mut world, unchecked);
        assert_parent_refused(&answer_dependency(&mut world, false));
        assert_eq!(checkout_head(&world, &at), head, "refusal commits nothing");
        assert_pin(&world, &at, world.base);
        assert_eq!(world.forge.moves(), Vec::new());
        assert_eq!(world.push_attempts, 0);
        release_heads(&mut world);
    }
}

pub fn non_starting_parent_refused() {
    use temper_fake_checkout::git;
    for committed in [false, true] {
        let (mut world, at) = catch_up_start();
        let head = checkout_head(&world, &at);
        world.disk.write(&[at.as_slice(), b"/local"].concat(), b"unpushed\n");
        let second = git::commit(&mut world.forge, &mut world.disk, &at, head, b"Unpushed")
            .expect("parent present")
            .expect("new tree");
        git::check_out(&world.forge, &mut world.disk, &at, head).expect("head present");
        git::merge(&world.forge, &mut world.disk, &at, second).expect("second present");
        if committed {
            git::commit_merging(&mut world.forge, &mut world.disk, &at, head, second, b"Local merge")
                .expect("local merge");
        }
        let before = checkout_head(&world, &at);
        assert_parent_refused(&world.push(false, false));
        assert_eq!(checkout_head(&world, &at), before);
        assert!(world.trace.iter().all(|line| !line.starts_with("DependencyLanded")));
        assert_pin(&world, &at, world.base);
        assert_eq!(world.forge.moves(), Vec::new());
        release_heads(&mut world);
    }
}

pub fn dependency_wait_interrupted() {
    for stop in 0..3 {
        let (mut world, at) = catch_up_start();
        let head = checkout_head(&world, &at);
        let hold = world.hold.expect("prepared");
        // A late answer when no question is outstanding is dropped.
        step(&mut world.domain, &world.env, Event::DependencyLanded { hold, landed: true }, &mut world.out);
        assert!(world.out.is_empty());
        world.disk.write(&[at.as_slice(), b"/work"].concat(), b"producer work\n");
        land_dependency(&mut world, false, false);
        ask_dependency(&mut world, false);
        let event = match stop {
            0 => Event::Abort { hold },
            1 => Event::Release { hold },
            2 => Event::Cut { hold },
            _ => unreachable!(),
        };
        step(&mut world.domain, &world.env, event, &mut world.out);
        assert_eq!(
            world.out.pop(),
            Some(Request::Pushed {
                client: Token::new(9),
                outcome: Outcome::Pushed { documents: None, landings: Box::new([Landing::Aborted]) }
            })
        );
        if stop == 1 {
            let Some(Request::Io { owner, op: op @ Op::Keep { mark: None, .. }, deadline }) = world.out.pop() else {
                panic!("release removes the held mark before reporting Released")
            };
            assert_eq!(Some(owner), world.hold);
            assert_eq!(deadline, world.env.now.saturating_add(world.env.limits.local_timeout));
            assert!(world.out.is_empty(), "only one held-mark removal, no git operation or cancellation");
            let done = translate::perform_within(&mut world.forge, &mut world.disk, op, world.env.limits.conflicts);
            step(&mut world.domain, &world.env, Event::Done { owner, done }, &mut world.out);
            assert_eq!(world.out.pop(), Some(Request::Released { client: Token::new(9) }));
            world.hold = None;
        }
        assert!(world.out.is_empty(), "no git operation or cancellation while waiting");
        step(&mut world.domain, &world.env, Event::DependencyLanded { hold, landed: true }, &mut world.out);
        assert!(world.out.is_empty(), "the interrupted answer is dropped too");
        assert_eq!(checkout_head(&world, &at), head);
        assert_pin(&world, &at, world.base);
        assert_eq!(world.forge.moves(), Vec::new());
        if stop != 1 {
            release_heads(&mut world);
        }
    }
}

pub fn dependency_in_progress() {
    use temper_fake_checkout::git;
    let (mut world, at) = catch_up_start();
    git::check_out(&world.forge, &mut world.disk, &at, world.base).expect("base present");
    git::merge(&world.forge, &mut world.disk, &at, world.ours).expect("starting head present");
    world.disk.write(&[at.as_slice(), b"/work"].concat(), b"producer work\n");
    let tip = land_dependency(&mut world, false, false);
    ask_dependency(&mut world, false);
    assert_eq!(&*answer_dependency(&mut world, true), &[Landing::CaughtUp { tip: translate::commit(tip) }]);
    let merge = checkout_head(&world, &at);
    let work = world.forge.parent(merge).expect("work first");
    assert_eq!(world.forge.parent(work), Some(world.base));
    assert_eq!(world.forge.merge_parent(work), Some(world.ours), "the snapshot's in-progress parent is kept");
    assert_eq!(world.forge.merge_parent(merge), Some(tip));
    world.push(false, false);
    assert_eq!(world.forge.branch(b"forge/temper", b"early"), Some(merge));
    release_heads(&mut world);
}

fn push_question(world: &mut World, hold: Token) -> Request {
    world.finish(
        Event::Push {
            way: None,
            hold,
            message: Message { title: b"Checked tree".as_slice().into(), body: Box::new([]) },
        },
        false,
    )
}

pub fn design_admits_each_leased_attempt() {
    let mut world = design_world();
    let old = world.ours;
    let mut spec = design_spec(old);
    spec.repositories[0].admit = true;
    let (hold, at) = prepare_single(&mut world, spec);
    world.disk.write(&[at.as_slice(), b"/docs/a.md"].concat(), b"design\n");
    world.push_races = 1;

    let Request::AdmitPush {
        hold: waiting,
        repository: 0,
        branch,
        expected: Some(tip),
        commit: first,
        admission: temper_worker_domain_checkout::Admission::Ordinary,
        ..
    } = push_question(&mut world, hold)
    else {
        panic!("the first push waits for admission")
    };
    assert_eq!((waiting, branch.as_ref(), translate::fake(tip)), (hold, b"g".as_slice(), old));
    assert_eq!(world.push_attempts, 0);
    assert_eq!(world.forge.branch(b"forge/temper", b"g"), Some(old));

    let second =
        world.finish(Event::PushAdmission { hold, answer: Ok(temper_worker_domain_checkout::Admitted::Push) }, false);
    let Request::AdmitPush { hold: waiting, repository: 0, branch, expected: Some(tip), commit: second, .. } = second
    else {
        panic!("the lease race starts a new admission: {second:?}")
    };
    let moved = world.forge.branch(b"forge/temper", b"g").expect("the peer moved g");
    assert_ne!(moved, old);
    assert_ne!(first, second);
    assert_eq!((waiting, branch.as_ref(), translate::fake(tip)), (hold, b"g".as_slice(), moved));
    assert_eq!(world.forge.parent(translate::fake(second)), Some(translate::fake(first)));
    assert_eq!(world.forge.merge_parent(translate::fake(second)), Some(moved));
    assert_eq!(world.push_attempts, 1);

    let result =
        world.finish(Event::PushAdmission { hold, answer: Ok(temper_worker_domain_checkout::Admitted::Push) }, false);
    let Request::Pushed { outcome: Outcome::Pushed { landings, .. }, .. } = result else {
        panic!("delivered: {result:?}")
    };
    assert_eq!(&*landings, &[Landing::DesignMerged { commit: second, tip }]);
    assert_eq!(world.forge.branch(b"forge/temper", b"g"), Some(translate::fake(second)));
    assert_eq!(world.push_attempts, 2);
    release_heads(&mut world);
}

pub fn a_refused_prefix_keeps_the_prefix_before_it() {
    const FIRST: &[u8] = b"prefix/1";
    const NEXT: &[u8] = b"prefix/2";
    const REMOTE: &[u8] = b"forge/temper";
    let mut world = World::new(73, Case::Clean, 64);
    let second = world.forge.advance(REMOTE, b"topic", b"next", b"next\n");
    let member = |number, head| CandidateMember {
        number,
        head: translate::commit(head),
        message: b"Combine".as_slice().into(),
        squash_message: b"Combine".as_slice().into(),
        squash: false,
        head_trailers: false,
    };
    let mut spec = merge_spec(&world, Case::Clean);
    let repository = &mut spec.repositories[0];
    repository.admit = true;
    repository.push = None;
    repository.save = None;
    repository.expected = None;
    repository.prefixes = Box::new([FIRST.into(), NEXT.into()]);
    let base = translate::commit(world.base);
    repository.start = Start::Prepare {
        request: Box::new(CandidateSpec {
            hooks: None,
            base,
            from: base,
            upstream: None,
            members: Box::new([member(1, world.ours), member(2, second)]),
        }),
    };
    let prepared = world.finish(Event::Prepare { client: Token::new(1), spec }, false);
    assert!(matches!(prepared, Request::Prepared { prepared: Prepared::Candidate { .. }, .. }), "{prepared:?}");
    let hold = world.hold.expect("prepared");
    let question = push_question(&mut world, hold);
    let Request::AdmitPush { repository: 0, branch, expected: None, commit: first, .. } = question else {
        panic!("first creation waits: {question:?}")
    };
    assert_eq!(&*branch, FIRST);
    assert_eq!(world.forge.branch(REMOTE, FIRST), None);
    let question =
        world.finish(Event::PushAdmission { hold, answer: Ok(temper_worker_domain_checkout::Admitted::Push) }, false);
    let Request::AdmitPush { repository: 0, branch, expected: None, commit: next, .. } = question else {
        panic!("next creation waits: {question:?}")
    };
    assert_eq!(&*branch, NEXT);
    assert_eq!(world.forge.parent(translate::fake(next)), Some(translate::fake(first)));
    let result = world.finish(Event::PushAdmission { hold, answer: Err(b"no room".as_slice().into()) }, false);
    let Request::Pushed { outcome: Outcome::Pushed { landings, .. }, .. } = result else {
        panic!("prefix refused: {result:?}")
    };
    assert_eq!(
        &*landings,
        &[Landing::Unadmitted { words: b"temper did not admit the push to prefix/2: no room".as_slice().into() }]
    );
    assert_eq!(world.forge.branch(REMOTE, FIRST), Some(translate::fake(first)));
    assert_eq!(world.forge.branch(REMOTE, NEXT), None);
    release_heads(&mut world);
}
