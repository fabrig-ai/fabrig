//! A laid forge across peer images (skein/docs/design/testing/fakes/forge-laid.md, 4 and 5).
use super::fixtures::{REPOSITORY, SEED, USER, World, boxed};
use skein_fake_forge_domain::api::{
    Answer, Check, Conclusion, File, JobWait, Kind, Order, Permission, Read, RunState, State, StepStatus,
};
use skein_fake_forge_domain::{self as domain, Config, Domain, Limits, lay};
use skein_fake_forge_forgejo::{delivery, routes};
use skein_fake_peers::forge::{Delivery, Forge};
use skein_forge::forgejo::{
    id,
    request::{Grant, HookSpec},
};
use skein_lib::{Duration, Env, Secret, Time, Wall, bytes, usize_of};
use std::{cell::RefCell, rc::Rc};

const MAIN: &[u8] = b"main";
const BOT: u64 = 2;
const BOT_LOGIN: &[u8] = b"bot";
const REPO_ID: u32 = 2;
const HOOK_PATH: &str = "/hooks/laid";
const HOOK_SECRET: &[u8] = b"laid-fixture-hook";
const SUCCESS_EVENT: &[u8] = b"workflow_job_success";
const UNIT_LEFT: Duration = Duration::from_secs(60);
const JOB_LATENCY: Duration = Duration::from_secs(10);

fn world(limits: Limits) -> World {
    let config = Config { limits, ..Config::test() };
    let mut domain = Domain::new(&config, SEED);
    domain::unborn_repository(
        &mut domain,
        &config,
        skein_fake_forge_domain::api::Setup {
            id: REPO_ID,
            name: boxed(REPOSITORY),
            default: boxed(MAIN),
            tree: Box::new([]),
            labels: Box::new([]),
            checks: skein_fake_forge_domain::api::Checks {
                sequence: Some(Box::new([None, None, None])),
                contexts: Box::new([boxed(b"lint"), boxed(b"unit"), boxed(b"e2e")]),
                latency_min: JOB_LATENCY,
                latency_max: JOB_LATENCY,
                passes: 1000,
                ..config.made_checks.clone()
            },
            workflows: Box::new([]),
            protection: None,
            hooked: true,
        },
    );
    domain::grant(&mut domain, REPOSITORY, USER, Permission::Admin);
    let mut protocol = super::fixtures::config();
    let (id, login) = protocol.users.get_mut(1).expect("the fixture's second user");
    assert_eq!(*id, BOT);
    *login = boxed(BOT_LOGIN);
    let mut wire = super::fixtures::protocol_limits();
    // The Forgejo git face must admit one whole tree.
    wire.documents.inner = wire.documents.inner.max(limits.files);
    World::with_forgejo(SEED, Rc::new(RefCell::new(Forge::new(domain, config))), protocol, wire)
}

fn seed_setup(world: &mut World, url: &[u8]) -> u64 {
    domain::grant(&mut world.forge.borrow_mut().domain, REPOSITORY, BOT, Permission::Write);
    let store = world.peer.setup_mut();
    store.grant(REPO_ID, BOT_LOGIN, Grant::Write).expect("room for the bot grant");
    store
        .seed_repository_hook(
            REPO_ID,
            HookSpec {
                url: boxed(url),
                secret: Secret::new(boxed(HOOK_SECRET)),
                events: Box::new([boxed(SUCCESS_EVENT)]),
                active: true,
            },
        )
        .expect("room for the laid hook")
}

fn assert_setup(world: &mut World, id: u64, url: &[u8]) {
    assert_eq!(world.forge.borrow().domain.permission(REPOSITORY, BOT), Ok(Permission::Write));
    let store = world.peer.setup_mut();
    assert_eq!(store.collaborator(REPO_ID, BOT_LOGIN), Some(Grant::Write));
    let mut hooks = store.repository_hooks(REPO_ID);
    let hook = hooks.next().expect("laid repository hook");
    assert_eq!((hook.id, hook.repository, hook.url.as_ref()), (id, REPO_ID, url));
    assert_eq!(hook.secret.expose(), HOOK_SECRET);
    assert_eq!(hook.events.as_ref(), [boxed(SUCCESS_EVENT)]);
    assert!(hook.active);
    assert!(hooks.next().is_none());
}

fn laying_env(forge: &Forge) -> Env<Config> {
    let now = Duration::from_secs(600).as_nanos();
    Env { now: Time::from_nanos(now), wall: Wall::from_nanos(now), limits: forge.config.clone() }
}

fn commit(
    domain: &mut Domain,
    env: &Env<Config>,
    parents: (Option<u64>, Option<u64>),
    tree: Box<[File]>,
    message: &[u8],
) -> u64 {
    lay::commit(
        domain,
        env,
        lay::Commit {
            parent: parents.0,
            merge_parent: parents.1,
            tree,
            message: boxed(message),
            ago: Duration::from_secs(300),
        },
    )
    .expect("valid laid fact")
}

fn item(domain: &mut Domain, env: &Env<Config>, number: u64, title: &[u8], pull: Option<lay::Pull>) {
    lay::item(
        domain,
        env,
        REPOSITORY,
        lay::Item {
            number,
            author: USER,
            title: boxed(title),
            body: boxed(b"Laid from repository facts."),
            ago: Duration::from_secs(180),
            pull,
        },
    )
    .expect("valid laid fact");
}

fn pull(head: &[u8], commit: u64, merge: Option<u64>) -> lay::Pull {
    lay::Pull {
        head: boxed(head),
        base: boxed(MAIN),
        commit,
        merged: merge.map(|commit| lay::Merged { commit, ago: Duration::from_secs(120) }),
    }
}

fn comment(domain: &mut Domain, env: &Env<Config>, number: u64) -> u64 {
    lay::comment(
        domain,
        env,
        REPOSITORY,
        lay::Comment { number, author: BOT, body: boxed(b"I've checked the branch."), ago: Duration::from_secs(90) },
    )
    .expect("valid laid fact")
}

fn checks(domain: &mut Domain, env: &Env<Config>, commit: u64, running: bool) {
    let passed = |seconds| lay::Job::Ended { verdict: Check::Passed, ago: Duration::from_secs(seconds) };
    let (unit, e2e) =
        if running { (lay::Job::Running { left: UNIT_LEFT }, lay::Job::Blocked) } else { (passed(30), passed(20)) };
    lay::checks(
        domain,
        env,
        REPOSITORY,
        lay::Head { commit, by: BOT, ago: Duration::from_secs(50), jobs: Box::new([passed(40), unit, e2e]) },
    )
    .expect("valid laid fact");
}

fn inspect(forge: &Forge, read: &Read) -> Answer {
    forge.domain.inspect(&forge.config, REPOSITORY, read).expect("laid repository read")
}

fn runs(commit: Option<u64>, limit: u32) -> Read {
    Read::Runs { workflow: None, commit, number: None, page: 1, limit }
}

fn lay_handover(world: &World) -> (u64, u64) {
    let mut forge = world.forge.borrow_mut();
    let env = laying_env(&forge);
    let domain = &mut forge.domain;
    let tree = |content| Box::new([File { path: boxed(b"readme"), content: boxed(content) }]);
    let root = commit(domain, &env, (None, None), tree(b"root"), b"Set up main");
    let topic = commit(domain, &env, (Some(root), None), tree(b"guide"), b"Write a guide");
    let main = commit(domain, &env, (Some(root), Some(topic)), tree(b"guide"), b"Merge the guide");
    let draft = commit(domain, &env, (Some(main), None), tree(b"guide and draft"), b"Add an example");
    let head = commit(domain, &env, (Some(draft), None), tree(b"guide and example"), b"Polish the example");
    lay::branch(domain, REPOSITORY, MAIN, main).expect("laid main tip");
    lay::branch(domain, REPOSITORY, b"example", head).expect("laid example tip");
    item(domain, &env, 1, b"Write a guide", Some(pull(b"guide", topic, Some(main))));
    item(domain, &env, 2, b"Give an example", Some(pull(b"example", head, None)));
    item(domain, &env, 3, b"The guide needs a link", None);
    let comment = comment(domain, &env, 3);
    checks(domain, &env, head, true);
    (head, comment)
}

fn assert_handover(source: &World, restored: &World, head: u64, comment: u64) -> u64 {
    let source = source.forge.borrow();
    let restored = restored.forge.borrow();
    assert!(restored.domain.branches(REPOSITORY).iter().eq(source.domain.branches(REPOSITORY).iter()));
    let runs = runs(Some(head), 2);
    let Answer::Runs(rows) = inspect(&source, &runs) else { panic!("head's run") };
    let [run] = rows.as_ref() else { panic!("one run for the head") };
    let jobs = Read::Jobs { run: run.id };
    for read in [
        Read::Item { number: 1, after: 0, since: None },
        Read::Item { number: 2, after: 0, since: None },
        Read::Item { number: 3, after: 0, since: None },
        Read::Pull { number: 1 },
        Read::Pull { number: 2 },
        Read::Comment { id: comment },
        Read::History { head },
        Read::Statuses { commit: head },
        Read::Checks { commit: head },
        runs,
        jobs.clone(),
    ] {
        assert_eq!(inspect(&restored, &read), inspect(&source, &read), "{read:?}");
    }
    let Answer::Jobs(jobs) = inspect(&restored, &jobs) else { panic!("run's jobs") };
    assert_eq!(jobs[0].conclusion, Some(Conclusion::Success), "lint already passed");
    assert_eq!(jobs[2].wait, Some(JobWait::Needs), "e2e waits on unit");
    run.id
}

#[test]
fn a_laid_forge_goes_on_at_the_restored_peers_clock() {
    let mut source = world(Limits::TEST);
    let mut restored = world(Limits::TEST);
    let listener = restored.bind_setup_receiver();
    let url = format!("http://{listener}{HOOK_PATH}");
    let hook = seed_setup(&mut source, url.as_bytes());
    let (head, comment) = lay_handover(&source);
    assert_setup(&mut source, hook, url.as_bytes());
    let image = source.peer.image().expect("image of a laid peer");
    restored.peer.restore(&image).expect("restore before the first pass");
    assert_setup(&mut restored, hook, url.as_bytes());
    let run = assert_handover(&source, &restored, head, comment);

    let start = Time::from_nanos(Duration::from_secs(1_000_000).as_nanos());
    restored.sim.advance_to(start);
    restored.pass_now();
    for (left, expected) in [(Duration::from_secs(59), Check::Pending), (UNIT_LEFT, Check::Passed)] {
        restored.sim.advance_to(start.saturating_add(left));
        restored.pass_now();
        let forge = restored.forge.borrow();
        let Answer::Statuses(statuses) = inspect(&forge, &Read::Statuses { commit: head }) else {
            panic!("head's statuses")
        };
        let unit = statuses.iter().find(|status| status.context.as_ref() == b"unit").expect("unit status");
        assert_eq!(unit.state, expected, "unit after {left:?}");
        let Answer::Jobs(jobs) = inspect(&forge, &Read::Jobs { run }) else { panic!("run's jobs") };
        let e2e = &jobs[2];
        if expected == Check::Pending {
            assert_eq!(e2e.wait, Some(JobWait::Needs));
            assert_eq!(restored.connects, 0, "no verdict yet to deliver");
        } else {
            assert_eq!(jobs[1].conclusion, Some(Conclusion::Success));
            assert_eq!(e2e.wait, None);
            assert_eq!(e2e.steps[1].status, StepStatus::Running, "e2e starts when unit passes");
        }
    }

    // Drain the first POST at this instant in calm Sim, without advancing to e2e's end.
    while restored.delivery_outcomes().is_empty() {
        restored.pass_now();
    }
    assert_eq!(restored.delivery_outcomes(), [&Delivery::Written]);
    restored.settle_hooks();
    assert_eq!(restored.delivery_outcomes(), [&Delivery::Written, &Delivery::Written]);
    let wire = &restored.wire_posts()[0];
    let split = bytes::find(wire, b"\r\n\r\n").expect("HTTP head ends") + 4;
    let (headers, body) = wire.split_at(split);
    assert!(headers.starts_with(format!("POST {HOOK_PATH} HTTP/1.1\r\nHost: {listener}\r\n").as_bytes()));
    assert!(bytes::find(headers, b"\r\nX-Forgejo-Event: workflow_job_success\r\n").is_some());
    let signature = delivery::sign(&Secret::new(boxed(HOOK_SECRET)), body);
    let signature = std::str::from_utf8(&signature).expect("hex signature");
    assert!(bytes::find(headers, format!("\r\nX-Forgejo-Signature: {signature}\r\n").as_bytes()).is_some());
    assert!(bytes::find(body, &id::write(&routes::object(head))).is_some(), "verdict names the laid head");
}

const FILES: u32 = 60;
const MAIN_COMMITS: u32 = 8;
const TOPICS: u32 = 12;
const TOPIC_COMMITS: u32 = 2;
const MERGED: u32 = 15;
const OPEN: u32 = 5;
const ISSUES: u32 = 3;
const COMMENTS: usize = 4;
const CHECK_HEADS: u32 = 25;
const RUNNING: u32 = 2;
const TOTAL_COMMITS: u32 = MAIN_COMMITS + TOPICS * TOPIC_COMMITS;
const PLAYGROUND_LIMITS: Limits = Limits {
    files: FILES,
    branches: TOPICS + 1,
    commits: TOTAL_COMMITS,
    statuses: CHECK_HEADS,
    // A whole tree at these per-file bounds fits the fixture's git HTTP body.
    name_bytes: 32,
    content_bytes: 64,
    page_size: CHECK_HEADS + 1,
    ..Limits::TEST
};

fn playground_tree(revision: &[u8]) -> Box<[File]> {
    (0..FILES)
        .map(|index| File {
            path: format!("note-{index:02}.md").into_bytes().into_boxed_slice(),
            content: boxed(if index == 0 { revision } else { b"A page of playground notes.\n" }),
        })
        .collect()
}

fn lay_playground(world: &mut World) -> u64 {
    seed_setup(world, b"http://127.0.0.1:7201/hooks/laid");
    let mut forge = world.forge.borrow_mut();
    let env = laying_env(&forge);
    let domain = &mut forge.domain;
    let mut main = Vec::new();
    for revision in 0..MAIN_COMMITS {
        let message = format!("Main revision {revision}");
        main.push(commit(
            domain,
            &env,
            (main.last().copied(), None),
            playground_tree(message.as_bytes()),
            message.as_bytes(),
        ));
    }
    let tip = *main.last().expect("main tip");
    lay::branch(domain, REPOSITORY, MAIN, tip).expect("playground main tip");
    let mut number = 1;
    for index in 0..TOPICS {
        let branch = format!("topic-{index:02}");
        let mut head = main[0];
        let mut commits = Vec::new();
        for revision in 0..TOPIC_COMMITS {
            let message = format!("{branch} revision {revision}");
            head = commit(domain, &env, (Some(head), None), playground_tree(message.as_bytes()), message.as_bytes());
            commits.push((head, message));
        }
        lay::branch(domain, REPOSITORY, branch.as_bytes(), head).expect("playground topic tip");
        let open = index >= TOPICS - OPEN;
        for (commit, message) in commits {
            // Squash merges can cover earlier versions of a branch; two historic pulls
            // on each of seven branches, and one on the first branch still in flight.
            let merged = !open || (index == TOPICS - OPEN && commit != head);
            if merged || commit == head {
                let squash = merged.then(|| main[1 + usize_of(index % (MAIN_COMMITS - 1))]);
                item(domain, &env, number, message.as_bytes(), Some(pull(branch.as_bytes(), commit, squash)));
                number += 1;
            }
            let running = open && index < TOPICS - OPEN + RUNNING && commit == head;
            checks(domain, &env, commit, running);
        }
    }
    let first_issue = number;
    for _ in 0..ISSUES {
        item(domain, &env, number, b"Follow up on the playground", None);
        number += 1;
        comment(domain, &env, number - 1);
    }
    comment(domain, &env, first_issue);
    checks(domain, &env, tip, false);
    tip
}

#[test]
fn lays_playground_size_on_a_peer() {
    let mut world = world(PLAYGROUND_LIMITS);
    let tip = lay_playground(&mut world);
    let forge = world.forge.borrow();
    let Answer::Commits { commits } = inspect(&forge, &Read::History { head: tip }) else { panic!("main history") };
    assert_eq!(commits.len(), usize_of(MAIN_COMMITS));
    let root = commits.last().expect("main root").id;
    let Answer::Tree(files) = inspect(&forge, &Read::Tree { commit: root }) else { panic!("root tree") };
    assert_eq!(files.len(), usize_of(FILES));
    assert_eq!(forge.domain.has(REPOSITORY).len(), TOTAL_COMMITS);
    let branches = forge.domain.branches(REPOSITORY);
    assert_eq!(branches.len(), TOPICS + 1);
    for (name, &head) in branches {
        if name.as_ref() == MAIN {
            assert_eq!(head, tip);
        } else {
            let Answer::Commits { commits } = inspect(&forge, &Read::History { head }) else { panic!("topic history") };
            assert_eq!(commits.len(), usize_of(TOPIC_COMMITS + 1));
            assert_eq!(commits.last().expect("topic root").id, root);
        }
    }

    let Answer::Items { items, more, .. } = inspect(
        &forge,
        &Read::Items {
            state: None,
            kind: None,
            labels: Box::new([]),
            author: None,
            order: Order::NewestCreated,
            since: Time::ZERO,
            page: 1,
            limit: MERGED + OPEN + ISSUES + 1,
        },
    ) else {
        panic!("repository items")
    };
    assert!(!more);
    assert_eq!(items.len(), usize_of(MERGED + OPEN + ISSUES));
    assert_eq!(items.iter().filter(|item| item.merged).count(), usize_of(MERGED));
    assert_eq!(
        items.iter().filter(|item| item.kind == Kind::Pull && item.state == State::Open).count(),
        usize_of(OPEN)
    );
    assert_eq!(items.iter().filter(|item| item.kind == Kind::Issue).count(), usize_of(ISSUES));
    let comments: usize = items
        .iter()
        .map(|item| {
            let Answer::Comments(rows) = inspect(&forge, &Read::Comments { number: item.number, since: None }) else {
                panic!("item's comments")
            };
            rows.len()
        })
        .sum();
    assert_eq!(comments, COMMENTS);

    let Answer::Runs(rows) = inspect(&forge, &runs(None, CHECK_HEADS + 1)) else { panic!("repository runs") };
    assert_eq!(rows.len(), usize_of(CHECK_HEADS));
    assert_eq!(rows.iter().filter(|run| run.state == RunState::Running).count(), usize_of(RUNNING));
    for run in &rows {
        let Answer::Statuses(rows) = inspect(&forge, &Read::Statuses { commit: run.commit }) else {
            panic!("head's statuses")
        };
        assert_eq!(rows.len(), 3);
    }
}

#[test]
fn lays_images_and_restores_playground_size_on_a_peer() {
    let mut source = world(PLAYGROUND_LIMITS);
    let tip = lay_playground(&mut source);
    let image = source.peer.image().expect("image of the playground forge");
    println!("Playground peer image: {} bytes", image.len());
    let mut restored = world(PLAYGROUND_LIMITS);
    restored.peer.restore(&image).expect("restore the playground forge");
    let forge = restored.forge.borrow();
    assert_eq!(forge.domain.branch(REPOSITORY, MAIN), Some(tip));
    assert_eq!(forge.domain.has(REPOSITORY).len(), TOTAL_COMMITS);
}
