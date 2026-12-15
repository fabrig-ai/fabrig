//! Completed history and the copy handoff, laid in one commit and opened by restart.
//! temper/docs/design/protocol/setup/playground-laying.md, 3.3 and 6.
use super::{Driver, ForgeStand, laid};
use jig_domain_core::{self as core, documents, reads, tasks as t};
use skein_fake_forge_domain::{self as fake, lay};
use skein_forge::api;
use skein_lib::{Duration, List, ReplyTo, Time, Token, Wall};
use std::{cmp::Reverse, collections::BTreeMap};
use temper_engine_domain::{self as engine, Key, Record};
use temper_engine_domain_forge::{self as forge, playground_story::*};
use temper_engine_domain_forge_change::State;
use temper_engine_domain_settings::playground::laying::{Forged, ForgedChange, Numbers, Site};

use laid::{MAIN, PERSON, PROJECT, START, past, piece, task};

const REPO: &[u8] = b"org/repo";
const CURSOR: &[u8] = b"cursor";
const CURSOR_TITLE: &[u8] = b"Keep the cursor stable";
const GOAL: &[u8] = b"snap";
const GOAL_TITLE: &[u8] = b"Snap shapes to the board";
const REPORT: &[u8] = b"Shapes snap to the board. The layout tests passed.";
const MILESTONE: &[u8] = b"offline";
const ASKING: &[u8] = b"merge";
const WAITING: &[u8] = b"presence";
const COPY: &[u8] = b"translations-chat";
const LAND: &[u8] = b"translations";
const TRANSLATIONS: &[u8] = b"Board labels in two languages";
const BUILD_TURN: &[u8] = b"producer's opaque turn";
const REVIEW_TURN: &[u8] = b"reviewer's opaque turn";
const APPROVED: &[u8] = b"The cursor stays on its shape.";
const ALLOTMENT: u64 = 20;
const CHECK_LEFT: Duration = Duration::from_secs(120);
// Fake forge chances are in parts per thousand.
const ALL_CHECKS_PASS: u32 = 1000;
const NO_CHECKS_PASS: u32 = 0;

fn seed(pieces: Vec<SeedPiece>) -> Seed {
    Seed { chats: Box::new([]), pieces: pieces.into_boxed_slice(), triager: None, brief: None }
}

fn file(name: &[u8]) -> Box<[SeedFile]> {
    Box::new([SeedFile { path: name.into(), content: b"A better board\n".as_slice().into() }])
}

fn ended_agent(name: &[u8], way: &[u8], parent: &[u8], result: SeedResult, turn: &[u8], ago: u64) -> SeedPiece {
    let mut entry = piece(name, way, CURSOR_TITLE, Requester::Piece(parent.into()), PieceState::Ended { result });
    entry.conversation = Box::new([turn.into()]);
    entry.times = past(160, ago);
    entry
}

fn cursor() -> Vec<SeedPiece> {
    let mut change = piece(
        CURSOR,
        b"change",
        CURSOR_TITLE,
        Requester::Person,
        PieceState::Landed { files: file(CURSOR), report: None },
    );
    change.times = past(160, 100);
    vec![
        change,
        ended_agent(b"cursor/build", b"build", CURSOR, SeedResult::Change, BUILD_TURN, 120),
        ended_agent(
            b"cursor/review",
            b"review",
            CURSOR,
            SeedResult::Approved { words: APPROVED.into() },
            REVIEW_TURN,
            110,
        ),
    ]
}

fn goal(name: &[u8], title: &[u8], requester: Requester, ago: u64) -> Vec<SeedPiece> {
    let mut goal =
        piece(name, b"goal", title, requester, PieceState::Landed { files: Box::new([]), report: Some(REPORT.into()) });
    goal.times = past(160, ago);
    goal.spend = Some(ALLOTMENT);
    let change_name = [name, b"/change"].concat();
    let build_name = [change_name.as_slice(), b"/build"].concat();
    let mut change = piece(
        &change_name,
        b"change",
        b"Snap the coordinates",
        Requester::Piece(name.into()),
        PieceState::Landed { files: file(name), report: None },
    );
    change.times = past(160, ago + 8);
    vec![goal, change, ended_agent(&build_name, b"build", &change_name, SeedResult::Change, BUILD_TURN, ago + 16)]
}

fn translations(landed: bool) -> Seed {
    let files = file(LAND);
    let state = if landed {
        PieceState::Landed { files, report: None }
    } else {
        PieceState::Checking { files, checks: Box::new([SeedCheck::Running { left: CHECK_LEFT }]) }
    };
    let mut land = piece(LAND, b"land", TRANSLATIONS, Requester::Chat(COPY.into()), state);
    land.times = past(100, if landed { 20 } else { 1 });
    let mut seed = seed(vec![land]);
    seed.chats = Box::new([SeedChat {
        name: COPY.into(),
        kind: ChatKind::Copy,
        words: b"Translate the board labels".as_slice().into(),
        offer: Some(SeedOffer {
            way: b"land".as_slice().into(),
            title: TRANSLATIONS.into(),
            words: Box::new([]),
            accepted: true,
        }),
        conversation: Box::new([]),
        times: past(120, 25),
    }]);
    seed
}

fn milestone() -> Seed {
    let mut entry = piece(MILESTONE, b"milestone", b"Offline mode", Requester::Person, PieceState::Running);
    entry.times = past(180, 1);
    let requester = || Requester::Piece(MILESTONE.into());
    let mut pieces = vec![entry];
    // The later landing is deliberately earlier in seed order.
    pieces.extend(goal(GOAL, GOAL_TITLE, requester(), 30));
    pieces.extend(goal(b"tiles", b"Keep tiles offline", requester(), 60));
    let mut asking = piece(
        ASKING,
        b"goal",
        b"Merge offline edits",
        requester(),
        PieceState::Asking {
            question: b"Keep both edits?".as_slice().into(),
            choices: Box::new([b"Keep both".as_slice().into(), b"Keep the last".as_slice().into()]),
            card_question: b"How should the board merge concurrent edits?".as_slice().into(),
            why: b"Keeping both preserves the edits.".as_slice().into(),
        },
    );
    asking.times = past(24, 4);
    asking.spend = Some(ALLOTMENT);
    pieces.push(asking);
    let mut waiting = piece(WAITING, b"goal", b"Show who was offline", requester(), PieceState::Waiting);
    waiting.after = Box::new([GOAL.into(), ASKING.into(), b"tiles".as_slice().into()]);
    waiting.spend = Some(ALLOTMENT);
    waiting.times = past(24, 1);
    pieces.push(waiting);
    seed(pieces)
}

fn brief() -> SeedBrief {
    SeedBrief {
        points: b"- Shapes snap to the board.\n- The translated labels are being checked.".as_slice().into(),
        at: Duration::from_secs(2),
    }
}

pub(super) fn timing_seed() -> Seed {
    let mut seed = milestone();
    let landed = translations(true);
    let mut pending = translations(false);
    pending.chats[0].name = b"pending-copy".as_slice().into();
    pending.pieces[0].name = b"pending-land".as_slice().into();
    pending.pieces[0].requester = Requester::Chat(pending.chats[0].name.clone());
    if let PieceState::Checking { files, .. } = &mut pending.pieces[0].state {
        *files = file(b"pending-land");
    }
    seed.chats = [landed.chats.into_vec(), pending.chats.into_vec()].concat().into_boxed_slice();
    seed.pieces = [seed.pieces.into_vec(), cursor(), landed.pieces.into_vec(), pending.pieces.into_vec()]
        .concat()
        .into_boxed_slice();
    seed.brief = Some(brief());
    seed
}

pub(super) fn world(seed: &Seed) -> laid::World {
    world_with_check_passes(seed, ALL_CHECKS_PASS)
}

fn world_with_check_passes(seed: &Seed, passes: u32) -> laid::World {
    // Main, four copy/offer branches, one checking change and one asking goal.
    const BRANCHES: u32 = 7;
    let checks = fake::api::Checks {
        sequence: None,
        head_pace: Box::new([]),
        cues: Box::new([]),
        contexts: Box::new([b"build".as_slice().into()]),
        latency_min: Duration::ZERO,
        latency_max: Duration::ZERO,
        silent: 0,
        passes,
        reruns: 0,
        cue: None,
    };
    let mut config = temper_engine_forge_world::fake_config();
    let mut heads = 1; // The current main plus each kept pull head.
    let mut files = 0;
    for piece in &seed.pieces {
        if let PieceState::Landed { files: edit, .. } | PieceState::Checking { files: edit, .. } = &piece.state {
            heads += 1;
            files += u32::try_from(edit.len()).expect("fixture file count fits");
        }
    }
    config.limits.branches = BRANCHES;
    config.limits.statuses = config.limits.statuses.max(heads);
    config.limits.files = config.limits.files.max(files);
    let stand = ForgeStand::with_setup_and_config(
        Box::new([fake::api::Setup {
            id: 2,
            name: REPO.into(),
            default: MAIN.into(),
            tree: Box::new([]),
            workflows: Box::new([]),
            labels: Box::new([]),
            protection: None,
            hooked: false,
            checks,
        }]),
        config,
    );
    laid::world_with_forge(stand, seed)
}

fn opened(seed: &Seed) -> (Driver, Numbers) {
    open_world(world(seed), seed)
}

fn open_world(world: laid::World, seed: &Seed) -> (Driver, Numbers) {
    let (mut driver, numbers) = laid::lay_fixture(world, seed, forge_part);
    assert!(driver.root.ready(), "restart opened the laid records");
    driver.sign_in();
    driver.settle();
    (driver, numbers)
}

#[derive(Clone)]
struct Tip {
    id: u64,
    tree: BTreeMap<Box<[u8]>, Box<[u8]>>,
}

impl Tip {
    fn edit(
        &self,
        domain: &mut fake::Domain,
        env: &skein_lib::Env<fake::Config>,
        files: &[SeedFile],
        ago: Duration,
    ) -> Tip {
        let mut tree = self.tree.clone();
        tree.extend(files.iter().map(|file| (file.path.clone(), file.content.clone())));
        Self::commit(domain, env, self.id, None, tree, ago)
    }

    fn merge(&self, domain: &mut fake::Domain, env: &skein_lib::Env<fake::Config>, head: &Tip, ago: Duration) -> Tip {
        let mut tree = self.tree.clone();
        tree.extend(head.tree.clone());
        Self::commit(domain, env, self.id, Some(head.id), tree, ago)
    }

    fn commit(
        domain: &mut fake::Domain,
        env: &skein_lib::Env<fake::Config>,
        parent: u64,
        merge_parent: Option<u64>,
        tree: BTreeMap<Box<[u8]>, Box<[u8]>>,
        ago: Duration,
    ) -> Tip {
        let id = lay::commit(
            domain,
            env,
            lay::Commit {
                parent: Some(parent),
                merge_parent,
                ago,
                message: b"Board work".as_slice().into(),
                tree: tree
                    .iter()
                    .map(|(path, content)| fake::api::File { path: path.clone(), content: content.clone() })
                    .collect(),
            },
        )
        .expect("lay a tree with its ancestry");
        Tip { id, tree }
    }
}

struct History {
    main: Tip,
    goals: BTreeMap<Box<[u8]>, Tip>,
    changes: Vec<ForgedChange>,
    copies: BTreeMap<Box<[u8]>, u64>,
}

impl History {
    fn land(
        &mut self,
        peer: &mut ForgeStand,
        site: &Site,
        seed: &Seed,
        numbers: &Numbers,
        piece: &SeedPiece,
        limits: &engine::Limits,
    ) {
        let PieceState::Landed { files, .. } = &piece.state else { unreachable!("landed entry") };
        let age = piece.times.activity;
        let branch = numbers.branch(&piece.name).expect("owned head branch");
        let parent = goal_parent(seed, piece);
        let base_branch = parent.map_or(MAIN, |goal| numbers.branch(goal).expect("goal destination"));
        let (domain, env) = peer.laying();
        let base = parent.and_then(|goal| self.goals.get(goal)).unwrap_or(&self.main);
        let head = if piece.way.as_ref() == b"goal" {
            self.goals.get(&piece.name).expect("the goal's change landed first").clone()
        } else {
            base.edit(domain, env, files, age)
        };
        let merge = base.merge(domain, env, &head, age);
        lay::branch(domain, REPO, base_branch, merge.id).expect("lay the landing tip");
        let pull = add_pull(
            domain,
            env,
            &self.changes,
            piece,
            lay::Pull {
                head: branch.into(),
                base: base_branch.into(),
                commit: head.id,
                merged: Some(lay::Merged { commit: merge.id, ago: age }),
            },
        );
        checks(domain, env, head.id, age, vec![lay::Job::Ended { verdict: fake::api::Check::Passed, ago: age }]);
        if piece.way.as_ref() == b"goal" {
            assert_eq!(
                laid::write(peer, site.repository, api::Write::DeleteBranch { branch: branch.into() }, limits),
                api::Answer::Done
            );
        }
        self.changes.push(ForgedChange {
            name: piece.name.clone(),
            head: fake::commit_bytes(head.id),
            pull,
            base: fake::commit_bytes(base.id),
            merge: Some(fake::commit_bytes(merge.id)),
        });
        if let Some(goal) = parent {
            self.goals.insert(goal.into(), merge);
        } else {
            self.main = merge;
        }
        if let Requester::Chat(chat) = &piece.requester {
            self.copies.insert(chat.clone(), head.id);
        }
    }

    fn checking(
        &mut self,
        peer: &mut ForgeStand,
        seed: &Seed,
        numbers: &Numbers,
        piece: &SeedPiece,
        limits: &engine::Limits,
    ) {
        let PieceState::Checking { files, checks: seeded } = &piece.state else { unreachable!("checking entry") };
        let branch = numbers.branch(&piece.name).expect("change branch");
        let age = piece.times.activity;
        let (domain, env) = peer.laying();
        let head = self.main.edit(domain, env, files, age);
        lay::branch(domain, REPO, branch, head.id).expect("lay the authored head");
        let pull = add_pull(
            domain,
            env,
            &self.changes,
            piece,
            lay::Pull { head: branch.into(), base: MAIN.into(), commit: head.id, merged: None },
        );
        let jobs = seeded
            .iter()
            .map(|check| match *check {
                SeedCheck::Passed { ago } => lay::Job::Ended { verdict: fake::api::Check::Passed, ago },
                SeedCheck::Running { left } => {
                    assert!(age.saturating_add(left) < limits.forge.change_policy.stall);
                    lay::Job::Running { left }
                }
                SeedCheck::Blocked => lay::Job::Blocked,
            })
            .collect();
        checks(domain, env, head.id, age, jobs);
        self.changes.push(ForgedChange {
            name: piece.name.clone(),
            head: fake::commit_bytes(head.id),
            pull,
            base: fake::commit_bytes(self.main.id),
            merge: None,
        });
        if let Requester::Chat(chat) = &piece.requester {
            for marker in *b"po" {
                lay::branch(domain, REPO, &numbers.workspace_branch(seed, chat, marker), head.id)
                    .expect("lay the authored head");
            }
        }
    }
}

fn goal_parent<'a>(seed: &Seed, piece: &'a SeedPiece) -> Option<&'a [u8]> {
    if let Requester::Piece(parent) = &piece.requester
        && seed.pieces.iter().any(|entry| entry.name == *parent && entry.way.as_ref() == b"goal")
    {
        Some(parent)
    } else {
        None
    }
}

fn add_pull(
    domain: &mut fake::Domain,
    env: &skein_lib::Env<fake::Config>,
    changes: &[ForgedChange],
    piece: &SeedPiece,
    pull: lay::Pull,
) -> u64 {
    let number = u64::try_from(changes.len()).expect("fixture pull count fits") + 1;
    lay::item(
        domain,
        env,
        REPO,
        lay::Item {
            number,
            author: 2,
            title: piece.title.clone(),
            body: piece.words.clone(),
            ago: piece.times.activity,
            pull: Some(pull),
        },
    )
    .expect("the numbered pull agrees with its branches and commits");
    number
}

fn checks(
    domain: &mut fake::Domain,
    env: &skein_lib::Env<fake::Config>,
    head: u64,
    ago: Duration,
    jobs: Vec<lay::Job>,
) {
    lay::checks(domain, env, REPO, lay::Head { commit: head, by: 2, ago, jobs: jobs.into_boxed_slice() })
        .expect("checks at their head");
}

pub(super) fn forge_part(
    peer: &mut ForgeStand,
    site: &Site,
    seed: &Seed,
    numbers: &Numbers,
    limits: &engine::Limits,
) -> Forged {
    let api::Answer::Commit(home) = peer.read(site.repository, api::Read::Branch { branch: MAIN.into() }) else {
        panic!("initial main")
    };
    let initial = fake::commit_count(&home).expect("fake commit");
    peer.laying().1.wall = START;
    let mut history = History {
        main: Tip { id: initial, tree: BTreeMap::new() },
        goals: BTreeMap::new(),
        changes: Vec::new(),
        copies: BTreeMap::new(),
    };
    let mut landed: Vec<_> =
        seed.pieces.iter().filter(|piece| matches!(piece.state, PieceState::Landed { .. })).collect();
    landed.sort_by_key(|piece| (Reverse(piece.times.activity), piece.way.as_ref() == b"goal"));
    for piece in landed {
        history.land(peer, site, seed, numbers, piece, limits);
    }
    for chat in &seed.chats {
        // A checking land places its own chat refs at its authored head below.
        if chat.kind == ChatKind::Copy
            && let Some(&head) = history.copies.get(&chat.name)
        {
            let (domain, _) = peer.laying();
            for marker in *b"po" {
                lay::branch(domain, REPO, &numbers.workspace_branch(seed, &chat.name, marker), head)
                    .expect("lay the copy tip");
            }
        }
    }
    for piece in &seed.pieces {
        match piece.state {
            PieceState::Checking { .. } => history.checking(peer, seed, numbers, piece, limits),
            PieceState::Asking { .. } => {
                lay::branch(
                    peer.laying().0,
                    REPO,
                    numbers.branch(&piece.name).expect("an asking goal branch"),
                    history.main.id,
                )
                .expect("lay the asking goal branch at main's tip");
            }
            PieceState::Running | PieceState::Waiting | PieceState::Landed { .. } | PieceState::Ended { .. } => {}
        }
    }
    if !history.changes.is_empty() {
        let (domain, env) = peer.laying();
        checks(
            domain,
            env,
            history.main.id,
            Duration::ZERO,
            vec![lay::Job::Ended { verdict: fake::api::Check::Passed, ago: Duration::ZERO }],
        );
    }
    Forged {
        home,
        landing: fake::commit_bytes(history.main.id),
        method_files: Box::new([]),
        changes: history.changes.into_boxed_slice(),
    }
}

fn archived(driver: &Driver, number: u64) -> &t::TaskRecord {
    assert!(driver.task(number).is_none(), "ended task must not be live");
    assert!(!driver.store.rows.contains_key(&Key::Core(core::Key::Tasks(t::Key::LiveCold(number)))));
    let Some(Record::Core(core::Record::Tasks(t::Stored::Ended(row)))) =
        driver.store.rows.get(&Key::Core(core::Key::Tasks(t::Key::Ended(number))))
    else {
        panic!("missing ended row for {number}");
    };
    assert!(driver.store.rows.contains_key(&Key::Core(core::Key::Tasks(t::Key::Summary(number)))));
    row
}

pub(super) fn ending(driver: &Driver, number: u64) -> &t::TaskResult {
    let row = archived(driver, number);
    let t::Phase::Ended(t::Ending::Done(result)) = &row.phase else { panic!("a successful end: {:?}", row.phase) };
    result
}

fn edges(driver: &mut Driver, parent: u64) -> Vec<u64> {
    let answer = laid::read(driver, reads::Read::EndedDelegates { task: parent, from: None });
    let reads::Answer::Page(page) = answer else { panic!("ended delegates: {answer:?}") };
    page.rows
        .iter()
        .map(|row| {
            let reads::PageRow::EndedDelegate(line) = row else { panic!("ended edge: {row:?}") };
            line.chip.number
        })
        .collect()
}

fn transcript(driver: &Driver, number: u64, expected: &[u8]) {
    let attempt = archived(driver, number).attempt;
    let key = |key| Key::Core(core::Key::Core(key));
    assert!(!driver.store.rows.contains_key(&key(core::CoreKey::RunProof(number))), "ended runs have no proof");
    let turn = driver.store.rows.get(&key(core::CoreKey::Turn { task: number, attempt, turn: 1 }));
    assert!(
        matches!(turn, Some(Record::Core(core::Record::Core(core::CoreRecord::Turn(turn)))) if turn.transcript.as_ref() == expected)
    );
    let terminal = driver.store.rows.get(&key(core::CoreKey::Terminal { task: number, attempt }));
    assert!(
        matches!(terminal, Some(Record::Core(core::Record::Core(core::CoreRecord::Terminal(end))))
        if end.end == t::End::Finished { result: ending(driver, number).clone(), cancel_delegates: false }),
        "kept finished terminal"
    );
}

fn changes(driver: &mut Driver) -> forge::ChangesView {
    let watcher = Token::new(700);
    driver.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher,
        sign_in: driver.session(),
        subject: documents::Watched::Application {
            scope: jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            connector: driver.restart_configuration().core.connectors[0],
            subject: Token::new(forge::changes_subject(PROJECT)),
        },
        window: documents::Window { rows: 8, after: None },
    }));
    driver.settle();
    driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| match delivery {
            engine::Delivery::ForgeDocument { watcher: owner, document } if *owner == watcher => {
                match document.as_ref() {
                    forge::Document::Changes(view) => Some(view.clone()),
                    _ => None,
                }
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Changes document: {:?}", driver.immediate.last()))
}

fn landed_change(driver: &mut Driver, number: u64, branch: &[u8]) -> (forge::ChangeRow, api::Commit) {
    let row = driver.store.change(number).expect("retained change rows");
    let State::Landed { merge, since } = row.change.state else { panic!("landed state: {:?}", row.change.state) };
    assert_eq!(row.ending, Some(forge::Ending::Landed));
    let pull = row.pull.expect("retained pull");
    let Some(Record::Forge { row: stored }) = driver.store.rows.get(&Key::Forge(forge::Key::Landed(merge))) else {
        panic!("Landed index")
    };
    assert_eq!(stored.as_ref(), &forge::Stored::Landed { commit: merge, task: number });
    let answer =
        driver.forge.as_mut().expect("fixture forge").read(row.repository, api::Read::Pull { number: pull, ci: false });
    let api::Answer::Pull(pull) = answer else { panic!("merged pull: {answer:?}") };
    assert_eq!(pull.merged, Some(merge));
    assert_eq!(row.change.last_head, Some(pull.commit));
    assert_eq!(pull.base.as_ref(), branch);
    let log = driver.root.forge().landing_log(row.repository).expect("retained landing log");
    let landing = log.landings.iter().find(|landing| landing.commit == merge).expect("recorded merge");
    assert_eq!(landing.branch.as_ref(), branch);
    assert_eq!(landing.at, since);
    assert_eq!(landing.changes[0].task, number);
    (row, merge)
}

#[test]
fn a_laid_person_change_and_its_agents_are_ended() {
    let (mut driver, numbers) = opened(&seed(cursor()));
    let change = task(&numbers, CURSOR);
    let (row, merge) = landed_change(&mut driver, change, MAIN);
    let ended = archived(&driver, change);
    assert_eq!(ended.requester, t::Party::Person(PERSON));
    let t::TaskResult::Change { resource, title, .. } = ending(&driver, change) else { panic!("change result") };
    assert_eq!((*resource, title.words.as_ref()), (row.pull.unwrap(), CURSOR_TITLE));
    for key in [
        t::Key::Result { party: PERSON, position: ended.result_position },
        t::Update { party: PERSON, at: ended.ended_at.unwrap(), task: change, object: t::UpdateObject::Result }.key(),
    ] {
        assert!(
            driver.store.rows.contains_key(&Key::Core(core::Key::Tasks(key))),
            "result delivered to the person: {key:?}"
        );
    }
    let build = task(&numbers, b"cursor/build");
    let review = task(&numbers, b"cursor/review");
    assert_eq!(edges(&mut driver, change), [build, review]);
    assert!(matches!(ending(&driver, build), t::TaskResult::Change { .. }));
    assert_eq!(
        *ending(&driver, review),
        t::TaskResult::Verdict { raised: Box::new([]), code: 1, fields: Box::new([]), words: APPROVED.into() }
    );
    transcript(&driver, build, BUILD_TURN);
    transcript(&driver, review, REVIEW_TURN);
    let log = driver.root.forge().landing_log(row.repository).unwrap();
    let [recent] = log.recent_main.as_ref().unwrap().changes.as_ref() else { panic!("one recent landing") };
    assert_eq!((recent.task, recent.commit), (change, merge));
    let Some(Record::Forge { row }) = driver.store.rows.get(&Key::Forge(forge::Key::ProjectFacts { project: PROJECT }))
    else {
        panic!("project facts")
    };
    let forge::Stored::ProjectFacts(facts) = row.as_ref() else { panic!("project facts record") };
    assert_eq!((facts.landed, facts.main, &*facts.recent_main), (1, 1, &[recent.at][..]));
    assert!(changes(&mut driver).landed.iter().any(|line| line.task == change && line.title.as_ref() == CURSOR_TITLE));
    let answer = laid::read(
        &mut driver,
        reads::Read::Tasks {
            query: documents::TaskQuery {
                parts: List::uncapped(),
                project: Some(PROJECT),
                requester: None,
                root: None,
                parent: None,
                label: None,
                phase: Some(documents::PhaseClass::Ended),
                executor: None,
                tracked: None,
                work_roots: true,
                order: documents::QueryOrder::Activity,
            },
            live: None,
            ended: None,
        },
    );
    let reads::Answer::Tasks(page) = answer else { panic!("ended work: {answer:?}") };
    let reads::EndedGroup::Rows { rows, .. } = page.ended else { panic!("ended work rows") };
    assert_eq!(rows.iter().map(|row| row.chip.number).collect::<Vec<_>>(), [change]);
}

#[test]
fn a_laid_goal_keeps_its_report_and_closer_chain() {
    let (mut driver, numbers) = opened(&seed(goal(GOAL, GOAL_TITLE, Requester::Person, 30)));
    let goal = task(&numbers, GOAL);
    let change = task(&numbers, b"snap/change");
    let build = task(&numbers, b"snap/change/build");
    let branch = numbers.branch(GOAL).unwrap();
    let report = t::TaskResult::Report { raised: Box::new([]), words: REPORT.into() };
    assert_eq!(ending(&driver, goal), &report);
    let note = numbers.note(GOAL).unwrap();
    let scope = core::notes::Scope::Goal { project: PROJECT, goal };
    let Some(Record::Core(core::Record::Notes(core::notes::Record::Entry(entry)))) =
        driver.store.rows.get(&Key::Core(core::Key::Notes(core::notes::Key::Entry { name: note })))
    else {
        panic!("report note")
    };
    assert_eq!((&entry.scope, entry.body.as_ref()), (&scope, REPORT));
    assert!(driver.store.rows.contains_key(&Key::Core(core::Key::Notes(core::notes::Key::Line { scope, name: note }))));
    let (_, inner) = landed_change(&mut driver, change, branch);
    assert_eq!(edges(&mut driver, change), [build]);
    let [_, closer] = edges(&mut driver, goal).try_into().expect("inner change and closer under goal");
    assert_eq!(ending(&driver, closer), &report);
    assert!(!driver.store.rows.contains_key(&Key::Forge(forge::Key::Closer(closer))), "no live closer record");
    let [close, land] = edges(&mut driver, closer).try_into().expect("closer's two changes");
    assert!(matches!(ending(&driver, close), t::TaskResult::NoChange { .. }));
    assert!(matches!(ending(&driver, land), t::TaskResult::Change { .. }));
    let (landing, merge) = landed_change(&mut driver, land, MAIN);
    assert_eq!(landing.goal, Some(goal));
    let close = driver.store.change(close).expect("settled close row");
    assert_eq!(close.pull, None);
    assert_eq!(
        close.close_at,
        Some(temper_engine_domain_forge_change::CloseAt {
            branch: inner,
            landing: fake::commit_bytes(1),
            asked: true,
            refused: None,
            outdated: None,
        })
    );
    assert_eq!(laid::main_tip(&mut driver, landing.repository), merge);
    let view = changes(&mut driver);
    assert!(
        view.landed.iter().any(|line| line.task == land
            && line.title.as_ref() == GOAL_TITLE
            && line
                .work
                .as_ref()
                .is_some_and(|work| work.piece.task == goal && work.piece.title.as_ref() == GOAL_TITLE)),
        "goal work in the landed rows: {:?}",
        view.landed
    );
}

fn assert_copy(
    driver: &Driver,
    numbers: &Numbers,
    head: api::Commit,
    merge: Option<api::Commit>,
    offer_state: forge::CopyOfferState,
) {
    let chat = task(numbers, COPY);
    let land = task(numbers, LAND);
    let copy = driver.root.forge().copy(chat).expect("live copy");
    let offer = numbers.offer(COPY).expect("numbered copy offer");
    assert_eq!(
        copy.change,
        Some(forge::CopyChange {
            wake: None,
            task: land,
            offer,
            commit: Some(head),
            landed: merge.is_some(),
            onto: merge
        })
    );
    assert_eq!(copy.copy_head, head);
    assert_eq!(copy.offer_head, head);
    assert_eq!(copy.due, merge.map(|onto| forge::CopyDue::Replay { from: head, onto }));
    let kept = &copy.offers.iter().find(|entry| entry.offer.number == offer).expect("accepted offer").offer;
    assert_eq!((kept.state, kept.commit), (offer_state, head));
}

#[test]
fn a_laid_copy_landing_keeps_the_accepted_offer_and_replay() {
    let (mut driver, numbers) = opened(&translations(true));
    let land = task(&numbers, LAND);
    let (row, merge) = landed_change(&mut driver, land, MAIN);
    assert!(matches!(ending(&driver, land), t::TaskResult::Change { .. }));
    let archive = archived(&driver, land);
    assert_eq!((archive.requester, archive.work, archive.root), (t::Party::Person(PERSON), land, land));
    assert_eq!(row.person, Some(PERSON));
    assert_copy(&driver, &numbers, row.change.last_head.unwrap(), Some(merge), forge::CopyOfferState::Landed);
}

#[test]
fn a_laid_copy_landing_checks_and_lands_its_offer_commit() {
    let seed = translations(false);
    let (mut driver, numbers) = opened(&seed);
    let land = task(&numbers, LAND);
    let row = driver.store.change(land).expect("checking land");
    let State::Checking { head } = row.change.state else { panic!("checking at arrival") };
    let started = forge::CopyOfferState::Started { task: land };
    assert_copy(&driver, &numbers, head, None, started);
    let source = row.opened_source.expect("the land kept its selected offer branch");
    assert_eq!(source.branch, numbers.workspace_branch(&seed, COPY, b'o'));
    assert_eq!(source.at, Some(head));
    let task_record = driver.task(land).expect("land still live");
    assert_eq!((task_record.requester, task_record.work, task_record.root), (t::Party::Person(PERSON), land, land));
    let due = driver.env.now.saturating_add(CHECK_LEFT);
    let before = Time::from_nanos(due.as_nanos() - 1);
    let home = laid::main_tip(&mut driver, row.repository);
    advance_ci(&mut driver, before);
    assert_eq!(laid::main_tip(&mut driver, row.repository), home, "pending CI cannot move main");
    assert_eq!(driver.store.change_hot(land).unwrap().change.state, State::Checking { head });
    finish_checking_landing(&mut driver, land, due);
    let (landed, merge) = landed_change(&mut driver, land, MAIN);
    assert_eq!(landed.change.last_head, Some(head), "main landed the same head that the chat offered");
    assert_eq!(laid::main_tip(&mut driver, row.repository), merge);
    assert!(matches!(ending(&driver, land), t::TaskResult::Change { .. }));
    // A live continuation keeps the started offer's task link. The copy's
    // separate change record shows its merge and the replay owed to the chat.
    assert_copy(&driver, &numbers, head, Some(merge), started);
}

#[test]
fn releasing_a_laid_copy_landing_asks_its_chat_to_repair() {
    use jig_domain_contract::ops::Op;

    let seed = translations(false);
    let (mut driver, numbers) = open_world(world_with_check_passes(&seed, NO_CHECKS_PASS), &seed);
    let land = task(&numbers, LAND);
    let chat = task(&numbers, COPY);
    let due = driver.env.now.saturating_add(CHECK_LEFT);
    let latest = due.saturating_add(driver.env.limits.forge.client.poll_max);
    advance_ci(&mut driver, due);
    let head = loop {
        let state = &driver.store.change_hot(land).expect("continued land").change.state;
        if let State::Held { was, .. } = state
            && let State::WaitingCopy { holder, head, .. } = was.as_ref()
            && *holder == chat
        {
            break *head;
        }
        let next = driver
            .root
            .next_deadline(&driver.env)
            .filter(|next| *next <= latest)
            .unwrap_or_else(|| panic!("the failed check did not hold the change for its copy: {state:?}"));
        advance_ci(&mut driver, next);
    };
    super::history::connect_worker(&mut driver, 1);
    let revision = driver.task(land).expect("held land task").revisions.hold;
    laid::person_act(&mut driver, 81, Op::Release { task: land, revision, again: None });

    let subject = format!("repair of change {land}");
    let copy = driver.root.forge().copy(chat).expect("copy chat");
    assert!(copy.repair_holding.is_some(), "release must start the repair holding");
    assert!(
        driver
            .task(chat)
            .expect("live chat")
            .connector_holdings()
            .iter()
            .any(|entry| entry.subject.as_ref() == subject.as_bytes())
    );
    let run = super::arrival::assignment(&driver, |run| run.task == chat);
    let digits = forge::commit_text(&head);
    let head = std::str::from_utf8(&digits).expect("the commit prints as hexadecimal");
    let news = format!("Person {PERSON} asks you to repair change {land} at {head}: ");
    assert!(run.messages.iter().any(|entry| entry.words.starts_with(news.as_bytes())), "{news}");
}

fn finish_checking_landing(driver: &mut Driver, land: u64, due: Time) {
    super::history::connect_worker(driver, 1);
    advance_ci(driver, due);
    let mut reviewed = false;
    let poll_max = driver.env.limits.forge.client.poll_max;
    let latest = due.saturating_add(poll_max);
    loop {
        if !reviewed && driver.delivered.iter().any(|out| matches!(out, engine::Delivery::Assigned { .. })) {
            // The kept deployment's review floor applies even to the handed way.
            super::arrival::approve(driver, land);
            reviewed = true;
        }
        let state = &driver.store.change_hot(land).expect("continued land").change.state;
        if matches!(state, State::Landed { .. }) {
            break;
        }
        let next = driver
            .root
            .next_deadline(&driver.env)
            .filter(|next| *next <= latest)
            .unwrap_or_else(|| panic!("land did not finish in one poll: {state:?}"));
        advance_ci(driver, next);
    }
    assert!(reviewed, "the deployment review floor is retained");
}

#[test]
fn a_laid_brief_covers_the_project_until_the_next_landing() {
    use temper_engine_domain_world::kinds;

    const UNSEEN_MAIN: u64 = 0;
    let mut seed = translations(false);
    seed.pieces = [goal(GOAL, GOAL_TITLE, Requester::Person, 30), seed.pieces.into_vec()].concat().into_boxed_slice();
    seed.brief = Some(brief());
    let (mut driver, numbers) = opened(&seed);
    let look_key = Key::Forge(forge::Key::Looked { party: PERSON, project: PROJECT });
    let (_, deployment) = numbers.deployments();
    assert_eq!(driver.store.header().tasks, deployment.tasks, "opening did not create a status task");
    let sign_in = driver.session();
    let home = super::arrival::home_status(&mut driver, sign_in, PROJECT);
    assert!(!home.status_agent && !home.writing && !home.brief_deferred);
    assert_eq!(home.writing_since, None);
    let laid = home.brief.clone().expect("the status document keeps the laid brief even while off");
    assert_eq!(
        laid.points.as_ref(),
        [b"Shapes snap to the board.".as_slice().into(), b"The translated labels are being checked.".as_slice().into(),]
    );
    assert_eq!(laid.at.as_nanos(), START.as_nanos() - brief().at.as_nanos());
    assert_eq!((home.landed, home.main), (2, 1), "the goal branch and main both moved");
    assert_eq!((laid.landed, laid.main, laid.findings), (home.landed, home.main, None));
    // The visitor's first sitting has not seen the laid work.
    assert_eq!((home.previous, home.read, home.seen_main), (None, None, UNSEEN_MAIN));
    assert!(!home.unpaid);

    let revision = kinds::revision(&driver.store.rows);
    driver.send(kinds::change(sign_in, revision, 79, Box::new([kinds::status_agent_on(PROJECT)])));
    driver.settle();
    assert!(driver.root.forge().status_agent(PROJECT));

    look(&mut driver, 80, forge::LookAct::Look);
    let Some(Record::Forge { row }) = driver.store.rows.get(&look_key) else { panic!("the first look was saved") };
    assert!(matches!(row.as_ref(), forge::Stored::Looked(row)
        if row.previous.is_none() && row.seen_main == UNSEEN_MAIN && row.next_seen_main == laid.main));
    assert_eq!(driver.store.header().tasks, deployment.tasks, "the first look did not create a status task");

    // Refresh exercises the run decision without the first look's exemption or the hour's cooldown.
    look(&mut driver, 81, forge::LookAct::Read);
    look(&mut driver, 82, forge::LookAct::Refresh);
    assert_eq!(driver.store.header().tasks, deployment.tasks, "a current brief does not need a run");
    let row = driver.root.forge().person_brief(PERSON, PROJECT).expect("the person's restored brief");
    assert_eq!(row.brief.as_ref(), Some(&laid));
    assert!(row.running.is_none() && row.unpaid.is_none());

    let due = driver.env.now.saturating_add(CHECK_LEFT);
    // Connect the reviewer just before the check ends, inside the worker's lease.
    advance_ci(&mut driver, Time::from_nanos(due.as_nanos() - 1));
    finish_checking_landing(&mut driver, task(&numbers, LAND), due);
    assert_eq!(driver.root.forge().project_landing_totals(PROJECT), (3, 2));
    let row = driver.root.forge().person_brief(PERSON, PROJECT).expect("the person's brief after landing");
    assert_eq!(row.brief.as_ref(), Some(&laid), "a landing moves the facts, not the written brief");
}

fn look(driver: &mut Driver, key: u8, act: forge::LookAct) {
    let reply = Token::new(u64::from(key));
    driver.send(engine::Event::Party(engine::PartyInput::Application {
        scope: jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
        reply_to: ReplyTo::new(reply),
        sign_in: driver.session(),
        key: [key; 16],
        digest: [key; 32],
        carried: None,
        request: engine::Application::Looked { project: PROJECT, act },
    }));
    driver.settle();
    assert!(driver.delivered.iter().any(|out| matches!(out, engine::Delivery::Application {
        to, outcome: Some(engine::ApplicationAnswer::Looked(forge::LookedAnswer::Looked)), ..
    } if *to == ReplyTo::new(reply))));
}

#[test]
fn laid_stock_ways_are_kept_for_the_person() {
    use temper_client_domain_pages::pages::project_ways;

    let (mut driver, _) = opened(&seed(vec![]));
    let watcher = Token::new(700);
    driver.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher,
        sign_in: driver.session(),
        subject: documents::Watched::Application {
            scope: jig_domain_contract::requests::ApplicationScope::Own,
            connector: driver.restart_configuration().core.connectors[0],
            subject: Token::new(forge::DISMISSED_SUBJECT),
        },
        window: documents::Window { rows: 1, after: None },
    }));
    driver.settle();
    let dismissals = driver
        .delivered
        .iter()
        .find_map(|out| match out {
            engine::Delivery::ForgeDocument { watcher: owner, document } if *owner == watcher => {
                match document.as_ref() {
                    forge::Document::Dismissals(rows) => Some(rows.as_ref()),
                    _ => None,
                }
            }
            _ => None,
        })
        .expect("the person's dismissals document");
    let kept = dismissals.contains(&forge::PersonFact::Ways { project: PROJECT });
    assert_eq!(project_ways::configured_from(PROJECT, &project_ways::State::Loading, Some(kept)), Some(true));
    assert_eq!(dismissals, [forge::PersonFact::Ways { project: PROJECT }]);
}

fn advance_ci(driver: &mut Driver, at: Time) {
    driver.advance_to(at);
    let (_, env) = driver.forge.as_mut().expect("fixture forge").laying();
    env.now = at;
    env.wall = driver.env.wall;
    driver.settle();
}

#[test]
fn a_laid_milestone_reserves_and_waits_only_on_live_goals() {
    let (mut driver, numbers) = opened(&milestone());
    let milestone = task(&numbers, MILESTONE);
    let asking = task(&numbers, ASKING);
    let waiting = task(&numbers, WAITING);
    let row = driver.task(milestone).expect("live milestone");
    assert_eq!(row.delegates.as_ref(), [asking, waiting]);
    assert_eq!(row.numbers.reserved, 2 * ALLOTMENT);
    assert_eq!(row.recipe_counts[0].made, 4, "ended goals count against the gathering's lifetime allotment");
    assert_eq!(row.ended_delegates.done, 2, "landed goals count as joined work");
    assert!(row.ended_below.done >= row.ended_delegates.done);
    let row = driver.task(waiting).expect("the dependent stays waiting");
    assert_eq!(row.phase, t::Phase::Waiting);
    assert_eq!(row.dependencies.as_ref(), [task(&numbers, GOAL), asking, task(&numbers, b"tiles")]);
    assert_eq!(row.waiting_on.as_ref(), [asking]);
    let Some(Record::Forge { row }) = driver.store.rows.get(&Key::Forge(forge::Key::Milestone(milestone))) else {
        panic!("milestone row")
    };
    let forge::Stored::Milestone(row) = row.as_ref() else { panic!("milestone record") };
    let last = row.last_landing.as_ref().expect("the milestone kept its latest landing");
    let goal = task(&numbers, GOAL);
    assert_eq!((last.goal, last.at), (goal, Wall::from_nanos(START.as_nanos() - Duration::from_secs(30).as_nanos())));
    let change = driver.store.change(last.change).expect("the milestone names its goal's landed change");
    assert_eq!((change.goal, change.milestone, change.base.as_ref()), (Some(goal), Some(milestone), MAIN));
    let main = laid::main_tip(&mut driver, change.repository);
    let name = forge::branch_name(change.repository, numbers.branch(ASKING).expect("asking goal branch"));
    let key = Key::Forge(forge::Key::BranchHead(name));
    let Some(Record::Forge { row }) = driver.store.rows.get(&key) else { panic!("the asking goal's head row") };
    assert!(matches!(row.as_ref(), forge::Stored::BranchHead(head) if head.commit == main));
}
