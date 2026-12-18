//! Client stories start tracked work through the project's ways (temper/docs/design/domain/ways/README.md, 2).
use super::{Driver, Joint, REPOSITORIES, Token, add_gathering_shape, engine, work_recipe_limits};
use jig_domain_people as people;
use skein_lib::ReplyTo;
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::{forge_stand::ForgeStand, protocol::Protocol};
use temper_protocol_worker_wire::v1::{self as worker, Record};

pub(super) const REPORT_WAY: &[u8] = br"headline = 'Goal'
start = 'goal'
takes = ['words']
[tasks.goal]
executor = { agent = 'scripted' }
contract = 'report'
tracked = true
delegates = { report = {} }
[tasks.report]
executor = { agent = 'scripted' }
contract = 'report'
";

pub(super) const COPY_CATALOG: &[u8] = br"offer = ['goal', 'change']
[chat]
executor = { agent = 'scripted' }
contract = 'report'
conversation = true
holds = ['copy']
";

pub(super) const GOAL_EXIT_CATALOG: &[u8] = br"offer = ['goal']
[chat]
executor = { agent = 'scripted' }
contract = 'report'
conversation = true
holds = ['copy']
";

pub(super) const LANDING_CATALOG: &[u8] = br"offer = ['change']
[chat]
executor = { agent = 'scripted' }
contract = 'report'
conversation = true
holds = ['copy']
";

pub(super) const LANDING_WAY: &[u8] = br"headline = 'Change'
start = 'change'
takes = ['diff']
[tasks.change]
executor = 'change'
producer = 'handed'
into = 'base'
";

pub(super) const PANEL_WAY: &[u8] = br"headline = 'Change'
start = 'change'
[tasks.change]
executor = 'change'
producer = 'build'
gates = []
[tasks.build]
executor = { agent = 'scripted' }
contract = 'change'
";

pub(super) const PRODUCED_WAY: &[u8] = br"headline = 'Change'
start = 'change'
takes = ['words']
[tasks.change]
executor = 'change'
producer = 'build'
[tasks.build]
executor = { agent = 'scripted' }
contract = 'change'
";

/// A worker's report batch uses the same named edge as the adopted goal.
pub(super) fn work_report_delegate(
    driver: &Driver,
    goal: u64,
    words: &[u8],
    dependencies: Box<[engine::Dependency]>,
) -> engine::Delegate {
    use jig_domain_tasks as tasks;
    let key = engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Work(goal)));
    let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Work(work)))) =
        driver.store.rows.get(&key)
    else {
        panic!("goal {goal} has no work recipes");
    };
    let leaf = work.recipes.named(b"report").expect("goal's report recipe");
    let mut member = temper_engine_domain_world::fixtures::report_delegate(words, dependencies);
    member.recipe = Some(leaf.name.clone());
    member.charter = leaf.charter_ref(&work.recipes.name);
    member.contract = leaf.template.contract.clone();
    member.flags = leaf.template.flags;
    member.label = leaf.template.label;
    member
}

pub(super) const SCRIPTED: &[u8] = b"+++\nsettings = 'scripted'\n+++\nComplete the task within its authority.\n";

/// The fixture charter backs project recipes. The resolver also needs the gathering shape.
pub fn configure_work_ways(config: &mut engine::Config, limits: &mut engine::Limits) {
    config.core.defaults.charters[0].name = Some(b"scripted".as_slice().into());
    if !config.core.defaults.templates.iter().any(|template| template.number == 8) {
        add_gathering_shape(config);
    }
    let goal = config.core.defaults.templates.iter_mut().find(|template| template.number == 2).expect("goal shape");
    goal.contract = jig_domain_tasks::Contract::Report { words: limits.tasks.result_bytes };
    work_recipe_limits(limits);
}

/// A copy's initial refs and offer push use the project's normal forge grants.
pub fn configure_copy_work(config: &mut engine::Config, limits: &mut engine::Limits) {
    use jig_domain_authority as a;
    configure_work_ways(config, limits);
    limits.tasks.holdings = limits.tasks.holdings.max(3);
    limits.authority.writes = limits.authority.writes.max(2); // Copy and offer refs are checked together.
    let connector = config.core.connectors[0];
    let extend = |authority: &mut a::Authority| {
        let mut grants = authority.grants.to_vec();
        for kind in [1, 2, 9] {
            if !grants.iter().any(|grant| grant.connector == connector && grant.kind == kind) {
                grants.push(a::Grant {
                    connector,
                    kind,
                    pattern: a::Pattern {
                        segments: [b"forge".as_slice(), super::FORGE_HOST, b"acme"].map(Box::from).into(),
                        last: a::Last::Open(b"shop".as_slice().into()),
                    },
                });
            }
        }
        authority.grants = grants.into_boxed_slice();
    };
    extend(&mut config.core.defaults.rules.ceiling);
    let policy = &mut config.core.seed_projects[0].policy.policy;
    extend(&mut policy.ceiling);
    extend(&mut policy.roles[0].authority);
    let grants = u32::try_from(config.core.defaults.rules.ceiling.grants.len()).expect("fixture grants");
    limits.authority.grants = limits.authority.grants.max(grants);
    limits.authority.segments = limits.authority.segments.max(8);
    limits.authority.segment_bytes = limits.authority.segment_bytes.max(64);
    limits.tasks.authority_grants = limits.tasks.authority_grants.max(grants + 1);
    limits.tasks.authority_segments = limits.tasks.authority_segments.max(8);
    limits.tasks.authority_bytes = limits.tasks.authority_bytes.max(512);
    limits.documents.grants = limits.documents.grants.max(grants);
    limits.notes.scopes = limits.notes.scopes.max(3 + grants);
}

/// Install the files before adoption, so the first read of the home sees the ways.
pub(super) fn work_forge(checks: &[&[u8]], ways: &[(u32, &[u8], &[u8])]) -> ForgeStand {
    let mut files = ways.to_vec();
    for &(_, _, repository) in REPOSITORIES {
        files.push((repository, b".temper/charters/scripted.md", SCRIPTED));
    }
    ForgeStand::with_checks_and_files(REPOSITORIES, checks, &files)
}

/// Sign in only when the story has no committed session yet.
pub(super) fn existing_work_session(driver: &Driver) -> Option<u64> {
    driver.store.rows.values().find_map(|record| {
        if let engine::Record::Core(jig_domain_core::Record::People(people::Stored::SignIn {
            number,
            person: super::PARTY,
            ..
        })) = record
        {
            Some(*number)
        } else {
            None
        }
    })
}

pub(super) fn work_session(driver: &mut Driver) -> u64 {
    if let Some(sign_in) = existing_work_session(driver) {
        sign_in
    } else {
        driver.sign_in();
        driver.settle();
        driver.session()
    }
}

pub(crate) fn send_application(
    driver: &mut Driver,
    project: u32,
    sign_in: u64,
    reply: Token,
    key: [u8; 16],
    digest: [u8; 32],
    request: engine::Application,
) {
    driver.send(engine::Event::Party(engine::PartyInput::Application {
        scope: people::ApplicationScope::Project(project),
        reply_to: ReplyTo::new(reply),
        sign_in,
        key,
        digest,
        carried: None,
        request,
    }));
}

pub(crate) fn application_answer(driver: &Driver, reply: Token) -> Option<&engine::ApplicationAnswer> {
    driver.delivered.iter().rev().find_map(|delivery| {
        if let engine::Delivery::Application { to, outcome } = delivery
            && *to == ReplyTo::new(reply)
        {
            outcome.as_ref()
        } else {
            None
        }
    })
}

pub(super) fn send_start(driver: &mut Driver, reply: Token, key: [u8; 16], start: engine::StartWork) {
    let sign_in = work_session(driver);
    let digest = skein_lib::sha256::digest(&key);
    send_application(
        driver,
        start.project,
        sign_in,
        reply,
        key,
        digest,
        engine::Application::StartWork(Box::new(start)),
    );
}

pub(super) fn start_request(project: u32, way: &[u8], words: &[u8]) -> engine::StartWork {
    engine::StartWork {
        project,
        way: Some(way.into()),
        words: words.into(),
        repository: None,
        into: None,
        from: None,
        after: Box::new([]),
        values: engine::ways::WorkValues::EMPTY,
        llm: None,
    }
}

pub(super) fn started(driver: &Driver, reply: Token, expected: &[u8]) -> u64 {
    let answer = application_answer(driver, reply);
    let Some(engine::ApplicationAnswer::Work(forge::WorkOutcome::Started { task, way, ignored, .. })) = answer else {
        panic!("start of {}: {answer:?}", String::from_utf8_lossy(expected));
    };
    assert_eq!(way.as_ref(), expected);
    assert!(ignored.is_empty(), "fixture's values were ignored: {ignored:?}");
    *task
}

/// Start a report in the adopted goal way and commit its start.
pub fn start_report_work(front: &mut Joint, project: u32, key: u8, words: &[u8], budget: Option<u64>) -> u64 {
    start_report_work_after(front, project, key, words, budget, Box::new([]))
}

/// Start the same report behind a live predecessor.
pub fn start_report_work_after(
    front: &mut Joint,
    project: u32,
    key: u8,
    words: &[u8],
    budget: Option<u64>,
    after: Box<[u64]>,
) -> u64 {
    let mut start = start_request(project, b"goal", words);
    start.values.budget = budget.map(people::TemplateBudget::Amount);
    start.after = after;
    let reply = Token::new(u64::from(key));
    send_start(&mut front.engine, reply, [key; 16], start);
    front.engine.settle();
    started(&front.engine, reply, b"goal")
}

pub(super) fn start_copy(driver: &mut Driver, project: u32, key: u8, words: &[u8], budget: u64) -> u64 {
    let reply = Token::new(u64::from(key));
    let sign_in = work_session(driver);
    send_application(
        driver,
        project,
        sign_in,
        reply,
        [key; 16],
        [key; 32],
        engine::Application::StartChat(Box::new(engine::StartChat {
            project,
            words: words.into(),
            budget: Some(people::TemplateBudget::Amount(budget)),
            deadline: None,
            llm: None,
            after: Box::new([]),
        })),
    );
    driver.settle();
    let chat = started(driver, reply, b"chat");
    assert!(
        driver.delivered.iter().any(|delivery| matches!(delivery,
            engine::Delivery::Assigned { assignment, .. } if assignment.task == chat
        )),
        "copy assignment: {:?}",
        driver.task(chat).map(|row| &row.phase)
    );
    chat
}

/// The stand's worker publishes the chosen commit with the same admission and
/// readback as a delivery from a copy (temper/docs/design/domain/copies/offers.md, 2).
pub(super) fn publish_offer(
    driver: &mut Driver,
    run: &engine::Assignment,
    way: &[u8],
    title: &[u8],
    source: Option<&[u8]>,
) -> u32 {
    use skein_fake_forge_domain::{commit_bytes, commit_count};
    use skein_forge::api::{Answer, Read};
    let item = &run.workspace.repositories[0];
    let repository = item.provider;
    let stand = driver.forge.as_mut().expect("copy's forge");
    let push = item.push.as_deref().expect("copy ref");
    let offer = &item.copy.as_ref().expect("copy assignment").offer;
    let Answer::Commit(expected) = stand.read(repository, Read::Branch { branch: offer.clone() }) else {
        panic!("copy's offer ref")
    };
    let Answer::Commit(parent) = stand.read(repository, Read::Branch { branch: push.into() }) else {
        panic!("copy's push ref")
    };
    let head = if let Some(source) = source {
        let Answer::Commit(head) = stand.read(repository, Read::Branch { branch: source.into() }) else {
            panic!("handed branch")
        };
        commit_count(&head).expect("stand commit")
    } else {
        stand.prepare_checked_push(repository.repository, push, true).1
    };
    let commit = commit_bytes(head);
    let answer = admit_push(
        driver,
        run,
        worker::Admit {
            merge_base: None,
            finish_hook: false,
            tag: item.tag,
            branch: push.into(),
            expected: Some(parent),
            commit,
            offer: None,
            rewind: false,
            documents: None,
            documents_parent: None,
            claims: None,
        },
    );
    assert!(matches!(answer, worker::Answer::Admitted), "admit copy push: {answer:?}");
    driver.forge.as_mut().expect("copy's forge").push_prepared(
        repository.repository,
        push,
        commit_count(&parent),
        head,
        true,
    );
    let answer = admit_push(
        driver,
        run,
        worker::Admit {
            merge_base: None,
            finish_hook: false,
            tag: item.tag,
            branch: offer.clone(),
            expected: Some(expected),
            commit,
            offer: Some(worker::OfferFacts {
                wake: false,
                title: title.into(),
                body: Box::new([]),
                finish: worker::FinishHook::None,
                way: Some(way.into()),
                hook: None,
                goals: worker::DeliveryGoals::NotRead,
            }),
            rewind: false,
            documents: None,
            documents_parent: None,
            claims: None,
        },
    );
    let worker::Answer::Offered(offered) = answer else { panic!("admit offer: {answer:?}") };
    assert!(!offered.standing, "first offer of this way");
    driver.forge.as_mut().expect("copy's forge").push_prepared(
        repository.repository,
        offer,
        commit_count(&expected),
        head,
        true,
    );
    park_with_offer(driver, run, Protocol::pushed_part(item.tag, commit));
    let key = engine::Key::Forge(forge::Key::Copy(run.task));
    let Some(engine::Record::Forge { row }) = driver.store.rows.get(&key) else { panic!("copy record") };
    let forge::Stored::Copy(copy) = row.as_ref() else { panic!("copy record") };
    assert_eq!(copy.offer(offered.number).expect("offer read back from its ref").commit, commit);
    offered.number
}

fn park_with_offer(driver: &mut Driver, run: &engine::Assignment, parts: engine::Parts) {
    let read = run.messages.last().map(|message| message.number);
    let turns = driver.task(run.task).expect("publishing chat").turn() + 1;
    let spent = driver.task(run.task).expect("publishing chat").run_spent();
    let words = b"The checked work is ready to accept";
    let mut turn = temper_worker_domain_world::protocol::session_turn(turns, spent, words.len(), turns == 1);
    turn.messages[0].content =
        Box::new([smith_domain_session::llm::Block::Text { text: words.as_slice().into(), replay: None }]);
    let body = smith_protocol_channel::encode_turn(
        &turn,
        &smith_transcript::CEILINGS,
        &temper_worker_domain_world::protocol::endpoints(),
    )
    .expect("the offer's scripted turn encodes");
    driver.send(temper_engine_domain_world::protocol::turn(
        super::QUESTION_WORKER,
        run.task,
        run.attempt,
        turns,
        spent,
        read,
        &body,
    ));
    let mut event =
        driver.answer_event(super::QUESTION_WORKER, run.task, run.attempt, spent, jig_domain_tasks::End::Parked, parts);
    let engine::Event::Worker(engine::WorkerInput::Link {
        link: engine::Link::Up { up: jig_domain_host::LinkUp::Answer { answer, .. }, .. },
        ..
    }) = &mut event
    else {
        unreachable!("worker answer")
    };
    answer.turns = turns;
    answer.read = read.map(Token::new);
    driver.send(event);
    driver.settle();
}

pub(super) fn is_producer(driver: &Driver, change: u64, run: &engine::Assignment) -> bool {
    use jig_domain_tasks as tasks;
    driver.task(run.task).is_some_and(|row| {
        row.requester == tasks::Party::Task(change) && matches!(row.contract, tasks::Contract::Change { .. })
    })
}

pub(super) fn finish_producer(driver: &mut Driver, change: u64, pending_ci: bool) -> u64 {
    driver.settle();
    let run = driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| match delivery {
            engine::Delivery::Assigned { assignment, .. } if is_producer(driver, change, assignment) => {
                Some(assignment.clone())
            }
            _ => None,
        })
        .expect("change's producer is assigned");
    finish_producer_run(driver, &run, pending_ci);
    run.task
}

pub(super) fn finish_producer_run(driver: &mut Driver, run: &engine::Assignment, pending_ci: bool) {
    finish_producer_edit(driver, run, pending_ci, None);
}

pub(super) fn finish_producer_edit(
    driver: &mut Driver,
    run: &engine::Assignment,
    pending_ci: bool,
    file: Option<(&[u8], &[u8])>,
) {
    use jig_domain_tasks as tasks;
    use skein_forge::api;
    let tasks::Contract::Change { connector, kind, .. } = driver.task(run.task).expect("producer").contract else {
        unreachable!("producer's contract")
    };
    let item = &run.workspace.repositories[0];
    let branch = item.push.as_deref().expect("producer's branch");
    let stand = driver.forge.as_mut().expect("producer's forge");
    let (parent, head) = match file {
        Some((path, bytes)) => stand.prepare_file_push(item.provider.repository, branch, path, bytes),
        None => stand.prepare_checked_push(item.provider.repository, branch, true),
    };
    let commit = skein_fake_forge_domain::commit_bytes(head);
    let answer = admit_push(
        driver,
        run,
        worker::Admit {
            merge_base: None,
            finish_hook: false,
            tag: item.tag,
            branch: branch.into(),
            expected: parent.map(skein_fake_forge_domain::commit_bytes),
            commit,
            offer: None,
            rewind: false,
            documents: None,
            documents_parent: None,
            claims: None,
        },
    );
    assert!(matches!(answer, worker::Answer::Admitted), "producer's push: {answer:?}");
    let stand = driver.forge.as_mut().expect("producer's forge");
    stand.push_prepared(item.provider.repository, branch, parent, head, true);
    if pending_ci {
        stand.call(
            Token::new(8702),
            item.provider,
            api::Op::Write(api::Write::Status {
                commit,
                context: b"build".as_slice().into(),
                check: api::Check::Pending,
                description: Box::new([]),
                link: Box::new([]),
            }),
            &driver.env.limits.forge.client,
        );
        assert_eq!(stand.replies().len(), 1, "the check has not finished");
    }
    driver.answer(
        super::QUESTION_WORKER,
        run.task,
        run.attempt,
        0,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: tasks::ChangeTitle::new(b"Update repository".as_slice().into()),
                connector,
                kind,
                resource: item.tag,
                words: b"The patch is ready".as_slice().into(),
            },
            cancel_delegates: false,
        },
        Protocol::pushed_part(item.tag, commit),
    );
}

fn admit_push(driver: &mut Driver, run: &engine::Assignment, ask: worker::Admit) -> worker::Answer {
    let (number, event) = driver.protocol.admit((super::QUESTION_WORKER, run.task, run.attempt), ask);
    driver.send(event);
    driver.settle();
    let admitted = driver.delivered.iter().rev().find_map(|delivery| {
        if let engine::Delivery::Link { down: jig_domain_host::LinkDown::Asked { number: at, answer, .. }, .. } =
            delivery
            && *at == number
        {
            Some(answer)
        } else {
            None
        }
    });
    let Some(jig_domain_host::AskAnswer::Bytes(bytes)) = admitted else { panic!("admit offer: {admitted:?}") };
    worker::Answer::decode(&worker::CEILINGS, &mut skein_lib::Reader::new(bytes)).expect("push answer")
}

pub(super) fn accept_offer(driver: &mut Driver, project: u32, key: u8, chat: u64, offer: u32, budget: u64) -> u64 {
    use temper_client_protocol_wire::{requesting, v1 as w};
    let reply = Token::new(u64::from(key));
    let sign_in = work_session(driver);
    let wire =
        w::AcceptOffer { project, task: chat, offer, budget: w::OpenBudget::Amount(w::OpenAmount { amount: budget }) };
    let digest = skein_lib::sha256::digest(&requesting(&w::Requesting { request: w::Request::AcceptOffer(wire) }));
    send_application(
        driver,
        project,
        sign_in,
        reply,
        [key; 16],
        digest,
        engine::Application::AcceptOffer(forge::AcceptOffer {
            project,
            task: chat,
            offer,
            budget: forge::OpenBudget::Amount(budget),
        }),
    );
    // Leave the work's subsequent procedure steps for the story to drive.
    for _ in 0..200 {
        driver.advance(true);
        if let Some(answer) = application_answer(driver, reply) {
            let engine::ApplicationAnswer::Adopt(
                forge::ApplicationOutcome::OfferStarted { task, .. } | forge::ApplicationOutcome::OfferLanding { task },
            ) = answer
            else {
                panic!("accept offer: {answer:?}")
            };
            return *task;
        }
    }
    panic!(
        "accept did not answer: phase {:?}, stopped {:?}, task {:?}, deliveries {:?}",
        driver.root.start_phase(),
        driver.root.start_stop(),
        driver.task(chat).map(|row| &row.phase),
        driver
            .delivered
            .iter()
            .rev()
            .filter(|delivery| matches!(
                delivery,
                engine::Delivery::Application { .. } | engine::Delivery::WebReply { .. }
            ))
            .take(5)
            .collect::<Vec<_>>()
    );
}
