//! The forge's part of a playground seed (temper/docs/design/protocol/setup/playground-laying.md, 3.4).

mod playground;
pub use playground::{Layer, Playground, adoption as playground_adoption, is_widget, playground, playground_from};

use alloc::boxed::Box;
use core::cmp::Reverse;
use jig_protocol_config::Path;
use skein_fake_forge_domain::{Config, Domain, Tree, api, commit_bytes, lay};
use skein_lib::{Decimal, Duration, Env, List, Map, Time, bytes};
use temper_engine_domain_forge_vocabulary::{
    DotTemperFile,
    playground_story::{ChatKind, Name, PieceState, Requester, Seed, SeedCheck, SeedFile, SeedPiece, SeedResult},
};
use temper_engine_domain_settings::playground::laying::{Forged, ForgedChange, Numbers};

use crate::{Refusal, forge::OWNER, read};

/// Lay on the repository seeded by the forge document. A refusal stops at
/// the first failed call; the composition can discard that forge.
pub fn forge(
    domain: &mut Domain,
    env: &Env<Config>,
    repository: &[u8],
    seed: &Seed,
    numbers: &Numbers,
) -> Result<Forged, Refusal> {
    let path = Path::root().member(b"forge").member(repository);
    let Ok(metadata) = domain.metadata(repository) else {
        return Err(read::why(&path, b"missing seed repository"));
    };
    let main = metadata.default_branch;
    let Some(home) = domain.branch(repository, &main) else {
        return Err(read::why(&path, b"seed repository has no home commit"));
    };
    let contexts = domain.check_contexts(repository).expect("the named repository was found").len();
    let mut laying = Laying {
        repository: bytes::copy_of(repository),
        main,
        contexts,
        last_item: last_item(domain, env, repository, &path)?,
        goals: Map::uncapped(),
        copies: Map::uncapped(),
        changes: List::uncapped(),
    };

    // Seed order is the task numbering order (parents before children),
    // not the landing order. At a tie, land a goal's change before the goal.
    let mut landed = Map::uncapped();
    for (index, piece) in seed.pieces.iter().enumerate() {
        match &piece.state {
            PieceState::Landed { .. } => {
                landed
                    .insert((Reverse(piece.times.activity), piece.way.as_ref() == b"goal", index), index)
                    .expect("one landing per numbered entry");
            }
            PieceState::Checking { .. }
            | PieceState::Asking { .. }
            | PieceState::Waiting
            | PieceState::Running
            | PieceState::Ended { .. } => {}
        }
    }
    for (_, &index) in &landed {
        let piece = seed.pieces.get(index).expect("a numbered landing");
        let PieceState::Landed { files, .. } = &piece.state else { unreachable!("landed entries only") };
        if piece.way.as_ref() == b"goal" {
            laying.land_goal(domain, env, numbers, piece)?;
        } else {
            let head = laying.head(domain, env, numbers, piece, files, pushed(seed, piece))?;
            let tree = whole_tree(&object(domain, head.commit).tree);
            laying.land(domain, env, piece, head, tree)?;
        }
    }
    for piece in &seed.pieces {
        match &piece.state {
            PieceState::Asking { .. } | PieceState::Running if piece.way.as_ref() == b"goal" => {
                laying.goal_branch(domain, numbers, &piece.name, &piece.name)?;
            }
            PieceState::Checking { files, checks } => {
                let head = laying.head(domain, env, numbers, piece, files, piece.times.activity)?;
                laying.checking(domain, env, piece, head, checks)?;
            }
            PieceState::Landed { .. }
            | PieceState::Asking { .. }
            | PieceState::Waiting
            | PieceState::Running
            | PieceState::Ended { .. } => {}
        }
    }
    for chat in &seed.chats {
        if chat.kind == ChatKind::Copy {
            let commit = laying.copies.get(chat.name.as_ref()).copied().unwrap_or(home);
            for marker in *b"po" {
                let branch = numbers.workspace_branch(seed, &chat.name, marker);
                if lay::branch(domain, repository, &branch, commit).is_err() {
                    return Err(read::why(
                        &Path::root().member(b"chats").member(&chat.name),
                        b"forge refused the copy branch",
                    ));
                }
            }
        }
    }
    let landing = domain.branch(repository, &laying.main).expect("laying retained the home branch");
    Ok(Forged {
        home: commit_bytes(home),
        landing: commit_bytes(landing),
        method_files: method_files(domain, landing),
        changes: laying.changes.into_boxed(),
    })
}

struct Laying {
    repository: Box<[u8]>,
    main: Box<[u8]>,
    contexts: usize,
    last_item: u64,
    goals: Map<Name, Goal>,
    copies: Map<Name, u64>,
    changes: List<ForgedChange>,
}

#[derive(Debug)]
struct Goal {
    fork: u64,
    activity: Duration,
}

struct Head {
    branch: Box<[u8]>,
    base_branch: Box<[u8]>,
    base: u64,
    commit: u64,
    pushed: Duration,
}

impl Laying {
    fn main_tip(&self, domain: &Domain) -> u64 {
        domain.branch(&self.repository, &self.main).expect("the repository keeps its main branch")
    }

    fn goal_branch(
        &mut self,
        domain: &mut Domain,
        numbers: &Numbers,
        goal: &[u8],
        entry: &[u8],
    ) -> Result<Box<[u8]>, Refusal> {
        let branch = numbered_branch(numbers, goal)?;
        if !self.goals.contains_key(goal) {
            let fork = self.main_tip(domain);
            place(domain, &self.repository, &branch, fork, entry)?;
            self.goals
                .insert(bytes::copy_of(goal), Goal { fork, activity: Duration::ZERO })
                .expect("one fork per goal");
        }
        Ok(branch)
    }

    fn head(
        &mut self,
        domain: &mut Domain,
        env: &Env<Config>,
        numbers: &Numbers,
        piece: &SeedPiece,
        files: &[SeedFile],
        pushed: Duration,
    ) -> Result<Head, Refusal> {
        let branch = numbered_branch(numbers, &piece.name)?;
        let base_branch = match &piece.requester {
            Requester::Piece(goal) => self.goal_branch(domain, numbers, goal, &piece.name)?,
            Requester::Person | Requester::Chat(_) | Requester::Triager => self.main.clone(),
        };
        let base = domain.branch(&self.repository, &base_branch).expect("the base branch was placed");
        let mut tree = object(domain, base).tree.clone();
        for file in files {
            if tree.insert(file.path.clone(), file.content.clone()).is_err() {
                return Err(piece_refusal(&piece.name, b"files do not fit the repository tree"));
            }
        }
        let commit = make_commit(
            domain,
            env,
            &piece.name,
            lay::Commit {
                parent: Some(base),
                merge_parent: None,
                tree: whole_tree(&tree),
                message: piece.title.clone(),
                ago: pushed,
            },
        )?;
        if let Requester::Chat(chat) = &piece.requester
            && piece.way.as_ref() == b"land"
        {
            self.copies.insert(chat.clone(), commit).expect("one shared head per land offer");
        }
        Ok(Head { branch, base_branch, base, commit, pushed })
    }

    fn land_goal(
        &mut self,
        domain: &mut Domain,
        env: &Env<Config>,
        numbers: &Numbers,
        piece: &SeedPiece,
    ) -> Result<(), Refusal> {
        let branch = numbered_branch(numbers, &piece.name)?;
        let Some(goal) = self.goals.remove(piece.name.as_ref()) else {
            return Err(piece_refusal(&piece.name, b"the landed goal has no landed change"));
        };
        let commit = domain.branch(&self.repository, &branch).expect("the landed change placed its goal branch");
        let base = self.main_tip(domain);
        let tree = goal_tree(domain, &piece.name, goal.fork, base, commit)?;
        let head = Head { branch: branch.clone(), base_branch: self.main.clone(), base, commit, pushed: goal.activity };
        self.land(domain, env, piece, head, tree)?;
        checked(
            lay::drop_branch(domain, &self.repository, &branch),
            &piece.name,
            b"forge refused to drop the landed goal branch",
        )
    }

    fn land(
        &mut self,
        domain: &mut Domain,
        env: &Env<Config>,
        piece: &SeedPiece,
        head: Head,
        tree: Box<[api::File]>,
    ) -> Result<(), Refusal> {
        let number = self.next_pull(piece)?;
        let ago = piece.times.activity;
        let message = bytes::concat(&[b"Land #", Decimal::of(number).as_bytes(), b": ", &piece.title]);
        let merge = make_commit(
            domain,
            env,
            &piece.name,
            lay::Commit { parent: Some(head.base), merge_parent: Some(head.commit), tree, message, ago },
        )?;
        place(domain, &self.repository, &head.base_branch, merge, &piece.name)?;
        if let Requester::Piece(parent) = &piece.requester
            && piece.way.as_ref() == b"change"
        {
            self.goals.get_mut(parent.as_ref()).expect("the goal's branch was placed").activity = ago;
        }
        let mut passed = List::uncapped();
        for _ in 0..self.contexts {
            passed
                .push(lay::Job::Ended { verdict: api::Check::Passed, ago: head.pushed })
                .expect("one passed job per context");
        }
        self.pull(domain, env, piece, head, Some(lay::Merged { commit: merge, ago }), passed.into_boxed())
    }

    fn checking(
        &mut self,
        domain: &mut Domain,
        env: &Env<Config>,
        piece: &SeedPiece,
        head: Head,
        checks: &[SeedCheck],
    ) -> Result<(), Refusal> {
        place(domain, &self.repository, &head.branch, head.commit, &piece.name)?;
        self.next_pull(piece)?;
        let mut jobs = List::uncapped();
        for check in checks {
            let job = match *check {
                SeedCheck::Passed { ago } => lay::Job::Ended { verdict: api::Check::Passed, ago },
                SeedCheck::Running { left } => lay::Job::Running { left },
                SeedCheck::Blocked => lay::Job::Blocked,
            };
            jobs.push(job).expect("one job per seeded check");
        }
        self.pull(domain, env, piece, head, None, jobs.into_boxed())
    }

    fn next_pull(&mut self, piece: &SeedPiece) -> Result<u64, Refusal> {
        let Some(number) = self.last_item.checked_add(1) else {
            return Err(piece_refusal(&piece.name, b"forge pull numbers exhausted"));
        };
        self.last_item = number;
        Ok(number)
    }

    #[expect(clippy::manual_map, reason = "step code spells the optional commit conversion with match")]
    fn pull(
        &mut self,
        domain: &mut Domain,
        env: &Env<Config>,
        piece: &SeedPiece,
        head: Head,
        merged: Option<lay::Merged>,
        jobs: Box<[lay::Job]>,
    ) -> Result<(), Refusal> {
        let merge = match &merged {
            Some(merge) => Some(commit_bytes(merge.commit)),
            None => None,
        };
        let pull = lay::Pull { head: head.branch, base: head.base_branch, commit: head.commit, merged };
        let item = lay::Item {
            number: self.last_item,
            author: OWNER,
            title: piece.title.clone(),
            body: piece.words.clone(),
            ago: head.pushed,
            pull: Some(pull),
        };
        checked(lay::item(domain, env, &self.repository, item), &piece.name, b"forge refused the pull request")?;
        let checks = lay::Head { commit: head.commit, by: OWNER, ago: head.pushed, jobs };
        checked(lay::checks(domain, env, &self.repository, checks), &piece.name, b"forge refused the head's checks")?;
        self.changes
            .push(ForgedChange {
                name: piece.name.clone(),
                head: commit_bytes(head.commit),
                pull: self.last_item,
                base: commit_bytes(head.base),
                merge,
            })
            .expect("one forge answer per change");
        Ok(())
    }
}

fn last_item(domain: &Domain, env: &Env<Config>, repository: &[u8], path: &Path) -> Result<u64, Refusal> {
    let read = api::Read::Items {
        state: None,
        kind: None,
        labels: Box::new([]),
        author: None,
        order: api::Order::NewestCreated,
        since: Time::ZERO,
        page: 1,
        limit: 1,
    };
    let Ok(api::Answer::Items { items, .. }) = domain.inspect(&env.limits, repository, &read) else {
        return Err(read::why(path, b"could not read the last seeded item"));
    };
    Ok(match items.first() {
        Some(item) => item.number,
        None => 0,
    })
}

fn pushed(seed: &Seed, piece: &SeedPiece) -> Duration {
    // A landed change only names its landing time. The ended producer gives
    // its delivery time when present; a land offer came from its copy chat.
    match &piece.requester {
        Requester::Chat(source) if piece.way.as_ref() == b"land" => {
            for chat in &seed.chats {
                if chat.name == *source {
                    return chat.times.activity;
                }
            }
        }
        Requester::Person | Requester::Triager | Requester::Piece(_) | Requester::Chat(_) => {}
    }
    for child in &seed.pieces {
        if let PieceState::Ended { result: SeedResult::Change } = child.state
            && let Requester::Piece(parent) = &child.requester
            && *parent == piece.name
        {
            return child.times.activity;
        }
    }
    piece.times.activity
}

fn numbered_branch(numbers: &Numbers, name: &[u8]) -> Result<Box<[u8]>, Refusal> {
    match numbers.branch(name) {
        Some(branch) => Ok(bytes::copy_of(branch)),
        None => Err(piece_refusal(name, b"missing numbered branch")),
    }
}

fn place(domain: &mut Domain, repository: &[u8], branch: &[u8], commit: u64, name: &[u8]) -> Result<(), Refusal> {
    checked(lay::branch(domain, repository, branch, commit), name, b"forge refused the branch")
}

fn make_commit(domain: &mut Domain, env: &Env<Config>, name: &[u8], fact: lay::Commit) -> Result<u64, Refusal> {
    match lay::commit(domain, env, fact) {
        Ok(commit) => Ok(commit),
        Err(_) => Err(piece_refusal(name, b"forge refused the commit")),
    }
}

fn checked(result: Result<(), api::Error>, name: &[u8], words: &'static [u8]) -> Result<(), Refusal> {
    match result {
        Ok(()) => Ok(()),
        Err(_) => Err(piece_refusal(name, words)),
    }
}

fn piece_refusal(name: &[u8], words: &'static [u8]) -> Refusal {
    read::why(&Path::root().member(b"pieces").member(name), words)
}

fn object(domain: &Domain, commit: u64) -> &skein_fake_forge_domain::Object {
    domain.object(commit).expect("a laid branch's commit is in the store")
}

/// Retain the method files that the revision reader takes from a laid tree.
#[doc(hidden)]
#[must_use]
pub fn method_files(domain: &Domain, head: u64) -> Box<[DotTemperFile]> {
    let mut files = List::uncapped();
    for (path, body) in &object(domain, head).tree {
        if path.starts_with(b".temper/") {
            files.push((path.as_ref(), body.as_ref())).expect("one per method entry in the tree");
        }
    }
    let reading = temper_protocol_temper_dir::Reading::from_files(files.as_slice());
    let method = reading.method_files();
    let mut retained = List::with_capacity(u32::try_from(method.len()).expect("bounded method tree"));
    for file in method {
        retained.push(DotTemperFile { path: file.path, bytes: file.bytes }).expect("one per retained file");
    }
    retained.into_boxed()
}

fn whole_tree(tree: &Tree) -> Box<[api::File]> {
    let mut files = List::with_capacity(tree.len());
    for (path, content) in tree {
        files.push(api::File { path: path.clone(), content: content.clone() }).expect("one file per tree entry");
    }
    files.into_boxed()
}

fn goal_tree(domain: &Domain, name: &[u8], fork: u64, main: u64, head: u64) -> Result<Box<[api::File]>, Refusal> {
    // Overlay the goal's changes, not its inherited files: main may have
    // landed other work since the goal branch forked.
    let fork = &object(domain, fork).tree;
    let mut tree = object(domain, main).tree.clone();
    for (path, content) in &object(domain, head).tree {
        if fork.get(path) != Some(content) && tree.insert(path.clone(), content.clone()).is_err() {
            return Err(piece_refusal(name, b"goal files do not fit the repository tree"));
        }
    }
    Ok(whole_tree(&tree))
}
