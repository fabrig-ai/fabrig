//! An independent fake forge beneath the direct root fixture.
use skein_fake_forge_domain::{self as fake, api as raw};
use skein_forge::api;
use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};
use temper_engine_domain as engine;
use temper_engine_forge_world::translate;

pub struct ForgeStand {
    forge: u16,
    domain: fake::Domain,
    env: Env<fake::Config>,
    out: Queue<fake::Request>,
    pending: std::collections::BTreeMap<Token, api::Op>,
    limits: skein_forge_client::Limits,
    repositories: std::collections::BTreeMap<u32, Box<[u8]>>,
    hooks: bool,
    pub calls: u32,
    pub writes: u32,
}

fn checked_content(passing: bool) -> &'static [u8] {
    if passing { b"repaired" } else { b"needs repair" }
}

impl Default for ForgeStand {
    fn default() -> Self {
        Self::new()
    }
}

impl ForgeStand {
    /// This independent peer stands for one configured forge, defaulting to one.
    #[must_use]
    pub fn at_forge(mut self, forge: u16) -> Self {
        self.forge = forge;
        self
    }
    /// Forward Forgejo deliveries as ordinary hints, letting the connector read the facts.
    #[must_use]
    pub fn with_hooks(mut self) -> Self {
        self.hooks = true;
        self
    }

    #[must_use]
    pub fn quiescent(&self) -> bool {
        self.pending.is_empty() && self.out.is_empty() && (!self.hooks || !self.domain.is_due(self.env.now))
    }
    #[must_use]
    pub fn new() -> ForgeStand {
        Self::with(&[(b"org", b"repo", 2), (b"org", b"private", 3)])
    }
    #[must_use]
    pub fn with(repositories: &[(&[u8], &[u8], u32)]) -> ForgeStand {
        Self::with_checks(repositories, &[])
    }

    /// Repositories with the named required CI contexts, all passing.
    #[must_use]
    pub fn with_checks(repositories: &[(&[u8], &[u8], u32)], contexts: &[&[u8]]) -> ForgeStand {
        Self::with_checks_and_files(repositories, contexts, &[])
    }

    /// Repositories with passing CI and initial files by repository number, path and content.
    #[must_use]
    pub fn with_checks_and_files(
        repositories: &[(&[u8], &[u8], u32)],
        contexts: &[&[u8]],
        files: &[(u32, &[u8], &[u8])],
    ) -> ForgeStand {
        Self::with_files(repositories, contexts, files, temper_engine_forge_world::fake_config().limits.branches)
    }

    /// A stand whose capacity also admits branches that already exist at arrival.
    #[must_use]
    pub fn with_branch_room(repositories: &[(&[u8], &[u8], u32)], branches: u32) -> ForgeStand {
        Self::with_files(repositories, &[], &[], branches)
    }

    fn with_files(
        repositories: &[(&[u8], &[u8], u32)],
        contexts: &[&[u8]],
        files: &[(u32, &[u8], &[u8])],
        branches: u32,
    ) -> ForgeStand {
        Self::with_setup_and_branches(
            repositories
                .iter()
                .map(|(owner, repository, id)| {
                    let mut name = owner.to_vec();
                    name.push(b'/');
                    name.extend_from_slice(repository);
                    raw::Setup {
                        workflows: Box::new([]),
                        id: *id,
                        name: name.into(),
                        default: b"main".as_slice().into(),
                        tree: files
                            .iter()
                            .filter(|(repository, _, _)| repository == id)
                            .map(|(_, path, content)| raw::File { path: (*path).into(), content: (*content).into() })
                            .collect(),
                        labels: Box::new([]),
                        checks: raw::Checks {
                            sequence: None,
                            head_pace: Box::new([]),
                            cues: Box::new([]),
                            contexts: contexts.iter().map(|context| Box::from(*context)).collect(),
                            latency_min: skein_lib::Duration::ZERO,
                            latency_max: skein_lib::Duration::ZERO,
                            silent: 0,
                            passes: 1000,
                            reruns: 0,
                            cue: None,
                        },
                        protection: None,
                        hooked: false,
                    }
                })
                .collect(),
            branches,
        )
    }

    /// Repository contents and CI supplied by the story, including silent CI.
    /// Calls remain synchronous; delayed required reads use the forge route world.
    #[must_use]
    pub fn with_setup(setups: Box<[raw::Setup]>) -> ForgeStand {
        Self::with_setup_and_branches(setups, temper_engine_forge_world::fake_config().limits.branches)
    }

    #[must_use]
    pub fn with_setup_and_branches(setups: Box<[raw::Setup]>, branches: u32) -> ForgeStand {
        let mut config = temper_engine_forge_world::fake_config();
        config.limits.branches = branches;
        Self::with_setup_and_config(setups, config)
    }

    fn setup_config(setups: &[raw::Setup], mut config: fake::Config) -> fake::Config {
        config.limits.repositories = u32::try_from(setups.len()).expect("bounded repositories");
        // The fake holds owner/repository as one name; callers can supply long
        // names to exercise the real root's independent field admission limits.
        for setup in setups {
            config.limits.name_bytes =
                config.limits.name_bytes.max(u32::try_from(setup.name.len()).expect("fixture name"));
        }
        for setup in setups {
            // A story can seed a method and still push one additional file.
            let files = u32::try_from(setup.tree.len()).expect("bounded fixture tree");
            config.limits.files = config.limits.files.max(files.saturating_add(1));
            for file in &setup.tree {
                config.limits.content_bytes =
                    config.limits.content_bytes.max(u32::try_from(file.content.len()).expect("fixture file"));
            }
        }
        config.latency_min = skein_lib::Duration::ZERO;
        config.latency_max = skein_lib::Duration::ZERO;
        config
    }

    /// Use the fake's configuration for a fixture that keeps a whole history.
    #[must_use]
    pub fn with_setup_and_config(setups: Box<[raw::Setup]>, config: fake::Config) -> ForgeStand {
        let config = Self::setup_config(&setups, config);
        let mut domain = fake::Domain::new(&config, 71);
        let mut names = std::collections::BTreeMap::new();
        for setup in setups {
            let id = setup.id;
            let name = setup.name.clone();
            fake::repository(&mut domain, &config, setup);
            if name.as_ref() != b"org/private" {
                for (user, permission) in
                    [(1, raw::Permission::Admin), (2, raw::Permission::Write), (7, raw::Permission::Read)]
                {
                    fake::grant(&mut domain, &name, user, permission);
                }
            }
            assert!(names.insert(id, name).is_none());
        }
        Self::over(domain, config, names, Wall::EPOCH)
    }

    /// Open a fixture's forge image under the same stand bounds as its laying.
    pub fn from_image(
        setups: &[raw::Setup],
        config: fake::Config,
        wall: Wall,
        bytes: &[u8],
    ) -> Result<ForgeStand, fake::image::Refusal> {
        let config = Self::setup_config(setups, config);
        let domain = fake::Domain::from_image(&config, bytes)?;
        let names = setups.iter().map(|setup| (setup.id, setup.name.clone())).collect();
        Ok(Self::over(domain, config, names, wall))
    }

    fn over(
        domain: fake::Domain,
        config: fake::Config,
        repositories: std::collections::BTreeMap<u32, Box<[u8]>>,
        wall: Wall,
    ) -> ForgeStand {
        ForgeStand {
            forge: 1,
            domain,
            env: Env { now: Time::ZERO, wall, limits: config },
            out: Queue::uncapped(),
            pending: std::collections::BTreeMap::new(),
            limits: crate::fixtures::forge_limits().forge.client,
            repositories,
            hooks: false,
            calls: 0,
            writes: 0,
        }
    }

    /// Lay a settled story directly on the fake, before opening its engine.
    #[track_caller]
    pub fn laying(&mut self) -> (&mut fake::Domain, &mut Env<fake::Config>) {
        assert!(self.quiescent(), "lay between stand calls");
        (&mut self.domain, &mut self.env)
    }

    /// Push one commit on a new branch, as `forge_routes.rs`'s `check_gate_landing` does.
    /// Set one fake collaborator's permission between settled calls.
    pub fn grant(&mut self, repository: &[u8], user: u64, permission: raw::Permission) {
        assert!(self.quiescent(), "change collaborators between stand calls");
        fake::grant(&mut self.domain, repository, user, permission);
    }

    pub fn push_branch(&mut self, repository: u32, branch: &[u8]) {
        self.push_branch_with_file(repository, branch, b"file", b"review this diff");
    }

    /// Push a new branch whose one changed file is supplied by the story.
    pub fn push_branch_with_file(&mut self, repository: u32, branch: &[u8], path: &[u8], content: &[u8]) {
        assert!(self.quiescent(), "push between stand calls");
        let name = self.repositories.get(&repository).expect("configured repository").clone();
        // Finish setup's CI before making the push's synchronous calls.
        while self.domain.is_due(self.env.now) {
            fake::fire(&mut self.domain, &self.env, &mut self.out);
        }
        assert!(self.out.is_empty(), "setup emits no replies or hooks");
        // Read this repository's base: commit ids depend on repository creation order.
        fake::step(
            &mut self.domain,
            &self.env,
            fake::Event::Call {
                reply_to: ReplyTo::new(Token::new(10_000)),
                user: 1,
                repository: name.clone(),
                op: raw::Op::Git(raw::Git::Fetch { want: raw::Want::Default }),
            },
            &mut self.out,
        );
        fake::fire(&mut self.domain, &self.env, &mut self.out);
        let Some(fake::Request::Reply { result: Ok(raw::Answer::Commit(commit)), .. }) = self.out.pop() else {
            panic!("repository's main head");
        };
        fake::step(
            &mut self.domain,
            &self.env,
            fake::Event::Call {
                reply_to: ReplyTo::new(Token::new(10_001)),
                user: 1,
                repository: name.clone(),
                op: raw::Op::Git(raw::Git::Create { branch: branch.into(), commit }),
            },
            &mut self.out,
        );
        fake::fire(&mut self.domain, &self.env, &mut self.out);
        assert!(matches!(
            self.out.pop(),
            Some(fake::Request::Reply { result: Ok(raw::Answer::Branch(raw::Created::Created)), .. })
        ));
        fake::advance(&mut self.domain, &self.env, &name, branch, path, content, 1).expect("pushed change head");
        // The push's zero-latency CI is complete before the engine starts.
        while self.domain.is_due(self.env.now) {
            fake::fire(&mut self.domain, &self.env, &mut self.out);
        }
        assert!(self.quiescent(), "push emits no unrelated replies or hooks");
        self.domain.reclaim();
    }

    /// Move a branch outside the engine with a new version of one file.
    pub fn advance_file(&mut self, repository: u32, branch: &[u8], path: &[u8], words: &[u8]) -> api::Commit {
        assert!(self.quiescent(), "external push between forge calls");
        let name = self.repositories.get(&repository).expect("repository").clone();
        let bytes = u32::try_from(words.len()).expect("fixture file bytes");
        self.env.limits.limits.content_bytes = self.env.limits.limits.content_bytes.max(bytes);
        self.next_push();
        let head = fake::advance(&mut self.domain, &self.env, &name, branch, path, words, 1)
            .expect("external push moves the branch");
        while self.domain.is_due(self.env.now) {
            fake::fire(&mut self.domain, &self.env, &mut self.out);
        }
        assert!(self.quiescent(), "push emits no unrelated replies or hooks");
        self.domain.reclaim();
        fake::commit_bytes(head)
    }

    /// Move a branch outside the engine, then publish its CI status.
    pub fn push_checked(&mut self, repository: u32, branch: &[u8], first: bool, passing: bool) {
        if first {
            self.push_branch(repository, branch);
        }
        assert!(self.quiescent(), "external push between forge calls");
        let name = self.repositories.get(&repository).expect("repository").clone();
        self.next_push();
        let head = fake::advance(&mut self.domain, &self.env, &name, branch, b"file", checked_content(passing), 1)
            .expect("external push moved the head");
        self.publish_check(name, head, passing);
    }

    /// Prepare the scripted worker's commit without moving its destination before admission.
    pub fn prepare_checked_push(&mut self, repository: u32, branch: &[u8], passing: bool) -> (Option<u64>, u64) {
        self.prepare_file_push(repository, branch, b"file", checked_content(passing))
    }

    /// Prepare a scripted edit of a named file without pushing before admission.
    pub fn prepare_file_push(
        &mut self,
        repository: u32,
        branch: &[u8],
        path: &[u8],
        content: &[u8],
    ) -> (Option<u64>, u64) {
        assert!(self.quiescent(), "prepare between forge calls");
        let name = self.repositories.get(&repository).expect("worker repository");
        let expected = self.domain.branch(name, branch);
        let parent = expected.unwrap_or_else(|| self.domain.branch(name, b"main").expect("repository's main head"));
        // A worker changes one file; the rest of the checkout, including the
        // project's way and charter files, stays in the commit.
        let source = self.domain.object(parent).expect("worker's parent commit");
        let mut files: Vec<_> = source
            .tree
            .iter()
            .filter(|(name, _)| name.as_ref() != path)
            .map(|(path, content)| raw::File { path: path.clone(), content: content.clone() })
            .collect();
        files.push(raw::File { path: path.into(), content: content.into() });
        let commit =
            fake::commit_tree(&mut self.domain, &self.env.limits, Some(parent), None, files.into_boxed_slice(), b"")
                .expect("scripted worker commit fits");
        (expected, commit)
    }

    /// Make the worker's admitted, leased push and publish its CI status.
    pub fn push_prepared(&mut self, repository: u32, branch: &[u8], expected: Option<u64>, head: u64, passing: bool) {
        assert!(self.quiescent(), "worker push between forge calls");
        let name = self.repositories.get(&repository).expect("worker repository").clone();
        self.next_push();
        let op = if expected.is_some() {
            raw::Git::Push { branch: branch.into(), commit: head, expected }
        } else {
            raw::Git::PushNew { branch: branch.into(), commit: head }
        };
        fake::step(
            &mut self.domain,
            &self.env,
            fake::Event::Call {
                reply_to: ReplyTo::new(Token::new(10_001)),
                user: 1,
                repository: name.clone(),
                op: raw::Op::Git(op),
            },
            &mut self.out,
        );
        fake::fire(&mut self.domain, &self.env, &mut self.out);
        let Some(fake::Request::Reply { result: Ok(answer), .. }) = self.out.pop() else { panic!("worker push") };
        assert_eq!(
            answer,
            if expected.is_some() {
                raw::Answer::Pushed(raw::Pushed::Pushed)
            } else {
                raw::Answer::PushNew { existing: None }
            }
        );
        self.publish_check(name, head, passing);
    }

    fn next_push(&mut self) {
        // Distinct pushes must have distinct forge update times for incremental polls.
        self.env.now = self.env.now.saturating_add(skein_lib::Duration::from_secs(1));
        self.env.wall = Wall::from_nanos(self.env.now.as_nanos());
    }

    fn publish_check(&mut self, name: Box<[u8]>, head: u64, passing: bool) {
        // The fake recomputes pull mergeability two seconds after a push.
        self.env.now = self.env.now.saturating_add(skein_lib::Duration::from_secs(2));
        self.env.wall = Wall::from_nanos(self.env.now.as_nanos());
        while self.domain.is_due(self.env.now) {
            fake::fire(&mut self.domain, &self.env, &mut self.out);
        }
        assert!(self.out.is_empty());
        fake::step(
            &mut self.domain,
            &self.env,
            fake::Event::Call {
                reply_to: ReplyTo::new(Token::new(10_002)),
                user: 1,
                repository: name,
                op: raw::Op::Write(raw::Write::Status {
                    commit: head,
                    context: b"build".as_slice().into(),
                    description: Box::default(),
                    link: Box::default(),
                    state: if passing { raw::Check::Passed } else { raw::Check::Failed },
                }),
            },
            &mut self.out,
        );
        fake::fire(&mut self.domain, &self.env, &mut self.out);
        assert!(matches!(self.out.pop(), Some(fake::Request::Reply { result: Ok(raw::Answer::Done), .. })));
        assert!(self.quiescent());
        self.domain.reclaim();
    }

    /// domain/forge/change/gates.md, 2: a person reviews the pull's current head outside temper's writer.
    pub fn review(&mut self, repository: u32, number: u64, user: u64, verdict: api::Verdict, commit: api::Commit) {
        let repository = api::Repository { forge: self.forge, repository };
        let api::Answer::Pull(pull) = self.read(repository, api::Read::Pull { number, ci: false }) else {
            panic!("pull to review");
        };
        assert_eq!(pull.commit, commit, "review at the named head");
        let name = self.repositories.get(&repository.repository).expect("configured repository").clone();
        let verdict = match verdict {
            api::Verdict::Approve => raw::Verdict::Approve,
            api::Verdict::RequestChanges => raw::Verdict::RequestChanges,
            api::Verdict::Comment => raw::Verdict::Comment,
        };
        let review = Token::new(90_002);
        fake::step(
            &mut self.domain,
            &self.env,
            fake::Event::Call {
                reply_to: ReplyTo::new(review),
                user,
                repository: name,
                op: raw::Op::Write(raw::Write::Review {
                    number,
                    verdict: Some(verdict),
                    body: b"Looks good.".as_slice().into(),
                }),
            },
            &mut self.out,
        );
        fake::fire(&mut self.domain, &self.env, &mut self.out);
        let Some(fake::Request::Reply { to, result: Ok(raw::Answer::Reviewed(_)) }) = self.out.pop() else {
            panic!("person's review posted");
        };
        assert_eq!(to.into_token(), review);
        self.domain.reclaim();
        assert!(self.quiescent());
    }

    /// Observe between engine steps, with no pending calls or due fake work.
    ///
    /// Reads leave the fake as the engine sees it: rate limiting and faults
    /// are disabled, latencies and CI outcomes are fixed, and this never moves
    /// time or fires another event. Internally the fake advances its RNG,
    /// answered tally and reclaimed call-slot generation; none of those changes
    /// repository ids, CI ids, quotas or future event times in this stand.
    /// The engine's `calls`, `pending` and translation limits stay untouched.
    pub fn read(&mut self, repository: api::Repository, read: api::Read) -> api::Answer {
        self.try_read(repository, read).expect("stand observation")
    }

    pub fn try_read(&mut self, repository: api::Repository, read: api::Read) -> Result<api::Answer, api::Error> {
        assert!(self.quiescent(), "read between stand calls");
        assert!(!self.domain.is_due(self.env.now), "finish fake work before observing");
        assert_eq!(repository.forge, self.forge);
        let op = api::Op::Read(read);
        let name = translate::locate_name(&op)
            .unwrap_or_else(|| self.repositories.get(&repository.repository).expect("configured repository").clone());
        let observation = Token::new(90_001);
        fake::step(
            &mut self.domain,
            &self.env,
            fake::Event::Call {
                reply_to: ReplyTo::new(observation),
                user: 1,
                repository: name,
                op: translate::op(&op, &self.limits),
            },
            &mut self.out,
        );
        fake::fire(&mut self.domain, &self.env, &mut self.out);
        let Some(fake::Request::Reply { to, result }) = self.out.pop() else {
            panic!("one synchronous observation reply");
        };
        assert_eq!(to.into_token(), observation);
        let answer = match result {
            Ok(answer) => translate::answer(&op, answer, &self.limits),
            Err(error) => Err(translate::error(error, self.env.now)),
        };
        self.domain.reclaim();
        assert!(self.quiescent());
        assert!(!self.domain.is_due(self.env.now));
        answer
    }

    pub fn call(&mut self, call: Token, repository: api::Repository, op: api::Op, limits: &skein_forge_client::Limits) {
        if matches!(&op, api::Op::Write(_)) {
            self.writes += 1;
        }
        self.limits = *limits;
        self.calls = self.calls.checked_add(1).expect("stand calls bound");
        assert_eq!(repository.forge, self.forge);
        let name: Box<[u8]> = if let Some(name) = translate::locate_name(&op) {
            name
        } else {
            self.repositories.get(&repository.repository).expect("stand repository is configured").clone()
        };
        let raw = translate::op(&op, limits);
        assert!(self.pending.insert(call, op).is_none());
        fake::step(
            &mut self.domain,
            &self.env,
            fake::Event::Call { reply_to: ReplyTo::new(call), user: 1, repository: name, op: raw },
            &mut self.out,
        );
    }

    /// Translate a delivery from either a connector call or an external Git push.
    #[must_use]
    pub fn hint(&self, hook: &fake::Request) -> Option<engine::Event> {
        let fake::Request::Hook { repository, .. } = hook else { return None };
        if !self.hooks {
            return None;
        }
        let (&number, _) = self.repositories.iter().find(|(_, name)| *name == repository).expect("hook's repository");
        let repository = api::Repository { forge: self.forge, repository: number };
        let hint = translate::hint(repository, hook)?;
        Some(engine::Event::Forge(Box::new(temper_engine_domain_forge::Event::Hint { hint })))
    }

    pub fn replies(&mut self) -> Vec<engine::Event> {
        let mut replies = Vec::new();
        for _ in 0..8 {
            if !self.domain.is_due(self.env.now) {
                break;
            }
            fake::fire(&mut self.domain, &self.env, &mut self.out);
        }
        for _ in 0..self.out.len() {
            match self.out.pop().expect("stand output") {
                fake::Request::Reply { to, result } => {
                    let call = to.into_token();
                    let op = self.pending.remove(&call).expect("one stand terminal");
                    let result = match result {
                        Ok(answer) => translate::answer(&op, answer, &self.limits),
                        Err(error) => Err(translate::error(error, self.env.now)),
                    };
                    replies.push(engine::Event::Forge(Box::new(temper_engine_domain_forge::Event::Client(
                        skein_forge_client::Event::Answered { free: 0, rate: None, call, cost: 1, result },
                    ))));
                }
                ref hook @ fake::Request::Hook { .. } => replies.extend(self.hint(hook)),
            }
        }
        self.domain.reclaim();
        replies
    }
}
