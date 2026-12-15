//! In-work changes and named forge reads (temper/docs/design/domain/ways/README.md, 6).
use super::*;
use temper_engine_domain_world::forge_routes::{ChangeOwner, change_method, host_change_owner, start_change_owner};

fn owner_world(world: World, kind: ChangeOwner, words: &[u8], cap: Option<u64>) -> (World, engine::Assignment) {
    let bound = world.env.limits.tasks.result_bytes;
    let mut world = change_method(world, kind, false, bound);
    host_change_owner(&mut world);
    let owner = start_change_owner(&mut world, 92, words, tasks::TemplateBudget::AsAllowed { cap });
    (world, owner)
}

fn chat_world(adopt: bool) -> (World, engine::Assignment) {
    chat_world_with_words(adopt, &[b'x'; 128])
}

pub(super) fn chat_world_with_words(adopt: bool, words: &[u8]) -> (World, engine::Assignment) {
    chat_world_in(World::configured(true, true), adopt, words)
}

fn chat_world_in(mut world: World, adopt: bool, words: &[u8]) -> (World, engine::Assignment) {
    if adopt {
        world.adopt();
    } else {
        world.sign_in();
    }
    world.send(protocol::hello_slots(Token::new(7), 2, Box::new([])));
    let intent = adoption_chat(&world);
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("create")
    };
    batch[0].words = words.into();
    let chat = assigned_chat(
        &mut world,
        92,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        ),
    );
    (world, chat)
}

/// A fixture way whose coordinator still owns the changes and their news.
pub(super) fn coordinated(world: World) -> World {
    let bound = world.env.limits.tasks.result_bytes;
    change_method(world, ChangeOwner::Untracked, false, bound)
}

pub(super) fn coordinator(world: &mut World, key: u8, budget: u64) -> engine::Assignment {
    start_change_owner(world, key, b"Coordinate the fixes", tasks::TemplateBudget::AsAllowed { cap: Some(budget) })
}

/// A small project's direct change and handover exit, using the scripted worker's charters.
pub(super) const CHANGE_FILES: &[(&[u8], &[u8])] = &[
    (
        b".temper/ways.toml",
        br"offer = ['change']
[chat]
executor = { agent = 'goal' }
holds = ['copy']
conversation = true
wakes = ['results', 'words']
",
    ),
    temper_engine_domain_world::starting::MAIN_GOAL[1],
    temper_engine_domain_world::starting::MAIN_GOAL[2],
    (
        b".temper/ways/change.toml",
        br"headline = 'Change'
takes = ['words']
start = 'change'
[tasks.change]
executor = 'change'
into = 'base'
producer = 'build'
gates = []
[tasks.build]
executor = { agent = 'build' }
contract = 'change'
",
    ),
];

pub(super) fn accept_change_offer(world: &mut World, words: &[u8]) -> (engine::Assignment, u64) {
    use temper_engine_domain_world::starting::{application, assigned, begin_chat, started};

    world.work_answers.get_or_insert_with(Vec::new);
    let answer = begin_chat(
        world,
        92,
        engine::StartChat {
            project: 1,
            words: words.into(),
            // The chat and the accepted offer are funded separately from the person's pool.
            budget: Some(tasks::TemplateBudget::AsAllowed { cap: Some(100) }),
            deadline: None,
            llm: None,
            after: Box::new([]),
        },
    );
    let (chat, _, _) = started(answer, b"chat");
    let run = assigned(world, chat);
    let offer = work::offer_for_test(world, &run, b"change", words);
    let answer = application(
        world,
        93,
        93,
        engine::Application::AcceptOffer(forge_top::AcceptOffer {
            project: 1,
            task: chat,
            offer,
            budget: forge_top::OpenBudget::Amount(100),
        }),
    );
    let engine::ApplicationAnswer::Adopt(forge_top::ApplicationOutcome::OfferStarted { task, after, goals }) = answer
    else {
        panic!("the handover starts its way: {answer:?}");
    };
    assert!(after.is_none() && goals.is_empty(), "one change started");
    (run, task)
}

pub(crate) fn change(
    world: &mut World,
    chat: &engine::Assignment,
    name: u64,
    repository: Option<&[u8]>,
    words: &[u8],
) -> engine::CallAnswer {
    change_landing(world, chat, name, repository, words, None)
}

pub(crate) fn change_landing(
    world: &mut World,
    chat: &engine::Assignment,
    name: u64,
    repository: Option<&[u8]>,
    words: &[u8],
    landing: Option<engine::ChangeLanding>,
) -> engine::CallAnswer {
    let mut change = engine::ChangeCall::words(words.into(), repository.map(Box::from));
    change.landing = landing;
    let before = world.answers.len();
    let event = world.protocol.call(
        Token::new(7),
        chat.task,
        chat.attempt,
        name,
        engine::Call {
            completion: u32::try_from(name).expect("bounded call name"),
            position: 1,
            tool: engine::Tool::Change { changes: Box::new([change]) },
        },
    );
    world.send(event);
    for _ in 0..200 {
        world.tick();
        if world.answers.len() > before {
            return world.answers[before].clone();
        }
    }
    panic!("change was not answered: {:?}", world.call_errors);
}

fn live(world: &World, task: u64) -> &tasks::TaskRecord {
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) =
        world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(task))))
    else {
        panic!("live task {task}")
    };
    row
}

fn producer(words: &[u8], bound: u32) -> (World, tasks::TaskRecord) {
    let world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits { spec_bytes: Some(bound), ..StoryLimits::default() },
    );
    let (mut world, chat) = owner_world(world, ChangeOwner::Untracked, &[b'x'; 128], None);
    let member = temper_engine_domain_world::forge_routes::scripted_change(
        &world,
        &chat,
        words,
        40,
        world.env.limits.tasks.result_bytes,
    );
    let answer = world.scripted_call(&chat, 93, engine::Tool::Delegate { batch: Box::new([member]) });
    assert!(matches!(answer, engine::CallAnswer::Delegated(_)), "change delegated: {answer:?}");
    world.until(Until::SecondAssignment);
    let row = live(&world, world.assigned[1].task).clone();
    (world, row)
}

#[test]
fn the_producer_hears_the_change_task_lands_what_it_delivers_when_its_bound_has_room() {
    let (_, row) = producer(b"Small fix", 4096);
    assert!(
        row.spec.words.starts_with(
            b"Small fix\n\nFinishing with your change checks it and the host pushes it; the change task opens the pull request, \
waits for CI and merges it. Finish with your change once it is done; only the change task reports landing after merge."
                .as_slice()
        ),
        "the change's words, then the producer's scope"
    );
    assert!(row.spec.words.ends_with(b"Its current spec is your spec's words above."));
    // Words that leave no room for the scope beside the branches go alone.
    let bound = 512_usize;
    let words = vec![b'x'; bound - b"main".len() - 64];
    let (_, row) = producer(&words, u32::try_from(bound).expect("small spec"));
    let branch = row
        .spec
        .parameters
        .iter()
        .find_map(|parameter| match parameter {
            tasks::Parameter::Bytes { name: 3, value } => Some(value.len()),
            _ => None,
        })
        .expect("the producer's branch");
    assert!(branch <= 64, "the branch fits beside the words: {branch}");
    assert_eq!(row.spec.words.as_ref(), words.as_slice(), "the words alone");
}

#[test]
fn a_goal_under_the_run_cap_funds_a_change_while_its_agent_runs() {
    let (mut world, goal) = owner_world(
        World::configured(true, true).with_budgets_on(),
        ChangeOwner::Goal,
        b"Make a small fix on my branch",
        Some(40),
    );
    assert_eq!(live(&world, goal.task).numbers.budget, 40);
    let answer = change(&mut world, &goal, 93, None, b"Small fix");
    let engine::CallAnswer::Delegated(made) = answer else { panic!("change admitted: {answer:?}") };
    assert_eq!(goal.run.budget, 20);
    assert_eq!(made.len(), 1);
    let row = live(&world, made[0].task);
    assert_eq!(row.requester, tasks::Party::Task(goal.task));
    assert_eq!(row.numbers.budget, 10, "half of the twenty left after the live run's reservation");
    assert_eq!(row.authority.budget.spend, 10);
    assert_eq!(live(&world, goal.task).numbers.reserved, 30);
}

pub(super) fn short_running_goal() -> (World, engine::Assignment) {
    let (mut world, goal) = owner_world(
        World::configured(true, true).with_budgets_on(),
        ChangeOwner::GoalWithReport,
        b"Make a small fix on my branch",
        Some(40),
    );
    let numbers = live(&world, goal.task).numbers;
    let left = numbers.budget - numbers.reserved - numbers.spent - numbers.spent_below;
    reserve_with_report(&mut world, &goal, 90, left);
    let parent = &live(&world, goal.task).numbers;
    assert_eq!(parent.budget, parent.reserved + parent.spent + parent.spent_below, "nothing left to share");
    (world, goal)
}

pub(super) fn reserve_with_report(world: &mut World, goal: &engine::Assignment, call: u64, spend: u64) {
    let row = live(world, goal.task);
    let mut delegate = temper_engine_domain_world::fixtures::report_delegate(b"Inspect the small fix", Box::new([]));
    let recipes = jig_domain_core::test_access::core(world.root.test_engine()).work(goal.task).expect("goal recipes");
    let recipe = recipes.named(b"report").expect("inspection recipe");
    delegate.recipe = Some(recipe.name.clone());
    delegate.charter = recipe.charter_ref(&recipes.name);
    delegate.contract = recipe.template.contract.clone();
    delegate.flags = recipe.template.flags;
    delegate.label = recipe.template.label;
    delegate.wake = recipe.template.wake;
    delegate.authority.tools = row.authority.tools;
    delegate.authority.budget.spend = spend;
    let answer = world.scripted_call(goal, call, engine::Tool::Delegate { batch: Box::new([delegate]) });
    assert!(matches!(answer, engine::CallAnswer::Delegated(ref rows) if rows.len() == 1), "{answer:?}");
}

#[test]
fn a_running_goal_can_make_a_change_with_nothing_to_share_when_budgets_are_off() {
    let (mut world, goal) = short_running_goal();
    let answer = change(&mut world, &goal, 93, None, b"Small fix");
    assert!(
        matches!(answer, engine::CallAnswer::DelegationRefused(ref problem) if problem.why == tasks::Refusal::Funding),
        "{answer:?}"
    );

    budgets_off(&mut world, 94);
    let answer = change(&mut world, &goal, 95, None, b"Small fix");
    let engine::CallAnswer::Delegated(made) = answer else { panic!("change admitted: {answer:?}") };
    assert_eq!(made.len(), 1);
    let row = live(&world, made[0].task);
    assert_eq!(row.requester, tasks::Party::Task(goal.task));
    assert_eq!(row.numbers.budget, 0);
    assert_eq!(row.authority.budget.spend, 0);
    let change = row.number;
    world.until(Until::Ready);
    let (producer, _) = world.store.change(change).expect("registered change").delegate.expect("producer made");
    assert_eq!(live(&world, producer).requester, tasks::Party::Task(change));
    world.close();
}

/// A coordinator whose project has two owned readable adoptions.
pub(super) fn several_repositories() -> (World, engine::Assignment) {
    several_repositories_for(true)
}

fn several_repositories_for(work: bool) -> (World, engine::Assignment) {
    let mut world = World::configured(true, true);
    if work {
        let bound = world.env.limits.tasks.result_bytes;
        world = change_method(world, ChangeOwner::Untracked, false, bound);
    } else {
        world.adopt();
    }
    world.until(Until::Ready);
    fake::repository(
        &mut world.fake,
        &world.fake_env.limits,
        raw::Setup {
            workflows: Box::new([]),
            id: 3,
            name: Box::from(&b"org/extra"[..]),
            default: Box::from(&b"main"[..]),
            tree: Box::new([]),
            labels: Box::new([]),
            checks: raw::Checks {
                sequence: None,
                head_pace: Box::new([]),
                cues: Box::new([]),
                contexts: Box::new([]),
                latency_min: Duration::ZERO,
                latency_max: Duration::ZERO,
                silent: 0,
                passes: 1000,
                reruns: 0,
                cue: None,
            },
            protection: None,
            hooked: false,
        },
    );
    fake::grant(&mut world.fake, b"org/extra", 1, raw::Permission::Admin);
    world.send(engine::Event::Party(engine::PartyInput::Application {
        scope: people::ApplicationScope::Project(1),
        reply_to: ReplyTo::new(Token::new(95)),
        sign_in: world.signed_in.expect("owner session"),
        key: [95; 16],
        digest: [6; 32],
        carried: None,
        request: engine::Application::Forge(forge_top::Ask::Adopt(forge_top::Adoption {
            project: 1,
            home: false,
            forge: forge_world::REPO.forge,
            host: Box::from(&b"forge.example"[..]),
            owner: Box::from(&b"org"[..]),
            name: Box::from(&b"extra"[..]),
            prefix: Box::from(&b"temper/"[..]),
            role: forge_top::Role::Owned,
            landing: Box::from(&b"main"[..]),
            ci: true,
            checks: Box::new([]),
        })),
    }));
    for _ in 0..200 {
        world.tick();
        if world.adopted.len() == 2 {
            break;
        }
    }
    assert_eq!(world.adopted.len(), 2, "second adoption: {:?}", world.adopted);
    assert!(matches!(world.adopted[1], forge_top::ApplicationOutcome::Adopted(_)), "{:?}", world.adopted);
    let run = if work {
        host_change_owner(&mut world);
        start_change_owner(&mut world, 92, b"Inspect both repositories", tasks::TemplateBudget::AsAllowed { cap: None })
    } else {
        world.send(protocol::hello_slots(Token::new(7), 2, Box::new([])));
        let ask = adoption_chat(&world);
        assigned_chat(&mut world, 92, ask)
    };
    (world, run)
}

pub(super) fn named_read(
    world: &mut World,
    chat: &engine::Assignment,
    completion: u32,
    tool: &[u8],
    input: &[u8],
) -> engine::CallAnswer {
    let before = world.answers.len();
    let input = smith_domain_run::HostInput::attested(input.into()).expect("bounded input");
    let temper_engine_smith::Decoded::Call(body) = temper_engine_smith::call(
        smith_domain_run::CallName { activation: chat.attempt, completion, position: 1 },
        tool,
        &input,
    )
    .expect("flat read") else {
        panic!("root read");
    };
    let event = world.protocol.call(Token::new(7), chat.task, chat.attempt, u64::from(completion), body);
    world.send(event);
    for _ in 0..200 {
        world.tick();
        if world.answers.len() > before {
            return world.answers[before].clone();
        }
    }
    panic!("read was not answered");
}

#[test]
fn a_chat_reads_its_only_repository_by_branch_without_a_repository_name() {
    let (mut world, chat) = chat_world(true);
    let answer = named_read(&mut world, &chat, 93, b"read_branch", br#"{"branch":"main"}"#);
    assert!(matches!(answer, engine::CallAnswer::ForgeRead(ref result) if result.is_ok()), "{answer:?}");
    assert!(world.store.pending.is_empty(), "a read needs no commit");
}

#[test]
fn an_unnamed_read_with_two_repositories_names_both() {
    let (mut world, chat) = several_repositories_for(false);
    let answer = named_read(&mut world, &chat, 93, b"read_branch", br#"{"branch":"main"}"#);
    assert!(
        matches!(answer, engine::CallAnswer::ReadRepositoryRefused { named: None, ref repositories }
        if repositories.as_ref() == [Box::from(b"org/repo".as_slice()), Box::from(b"org/extra".as_slice())]),
        "{answer:?}"
    );
}

#[test]
fn an_empty_repository_name_reads_the_only_repository_and_refuses_two() {
    let (mut world, chat) = chat_world(true);
    let answer = named_read(&mut world, &chat, 93, b"read_branch", br#"{"repository":"","branch":"main"}"#);
    assert!(matches!(answer, engine::CallAnswer::ForgeRead(ref result) if result.is_ok()), "{answer:?}");
    let (mut world, chat) = several_repositories_for(false);
    let answer = named_read(&mut world, &chat, 93, b"read_pull", br#"{"repository":"","number":1}"#);
    assert!(
        matches!(answer, engine::CallAnswer::ReadRepositoryRefused { named: None, ref repositories }
        if repositories.as_ref() == [Box::from(b"org/repo".as_slice()), Box::from(b"org/extra".as_slice())]),
        "{answer:?}"
    );
}

#[test]
fn a_read_with_an_unknown_name_names_the_project_repositories() {
    let (mut world, chat) = chat_world(true);
    let answer = named_read(&mut world, &chat, 93, b"read_branch", br#"{"repository":"org/missing","branch":"main"}"#);
    assert!(
        matches!(answer, engine::CallAnswer::ReadRepositoryRefused { named: Some(ref named), ref repositories }
        if named.as_ref() == b"org/missing" && repositories.as_ref() == [Box::from(b"org/repo".as_slice())]),
        "{answer:?}"
    );
    let facts: Vec<_> = std::iter::from_fn(|| world.root.pop_fact()).collect();
    assert!(facts.iter().any(|fact| matches!(fact,
        engine::Fact::ReadRefused { task, attempt, tool, layer: "forge-route", reason: "repository name unresolved", .. }
        if *task == chat.task && *attempt == chat.attempt && tool.as_ref() == b"engine"
    )), "repository resolution retains its diagnostic layer: {facts:?}");
}

#[test]
fn a_named_context_repository_is_readable() {
    let (mut world, chat) = several_repositories_for(false);
    world.send(engine::Event::Party(engine::PartyInput::Application {
        scope: people::ApplicationScope::Project(1),
        reply_to: ReplyTo::new(Token::new(96)),
        sign_in: world.signed_in.expect("owner session"),
        key: [96; 16],
        digest: [6; 32],
        carried: None,
        request: engine::Application::Forge(forge_top::Ask::Adopt(forge_top::Adoption {
            project: 1,
            home: true,
            forge: forge_world::REPO.forge,
            host: b"forge.example".as_slice().into(),
            owner: b"org".as_slice().into(),
            name: b"repo".as_slice().into(),
            prefix: b"temper/".as_slice().into(),
            role: forge_top::Role::Context,
            landing: b"main".as_slice().into(),
            ci: true,
            checks: Box::new([]),
        })),
    }));
    for _ in 0..200 {
        world.tick();
        if world.adopted.len() == 3 {
            break;
        }
    }
    assert_eq!(world.adopted.len(), 3);
    let answer = named_read(&mut world, &chat, 93, b"read_branch", br#"{"repository":"org/repo","branch":"main"}"#);
    assert!(matches!(answer, engine::CallAnswer::ForgeRead(ref result) if result.is_ok()), "{answer:?}");
}

#[test]
fn a_chat_read_pull_for_reaches_the_fake_forge_through_named_routing() {
    let (mut world, chat) = chat_world(true);
    assert!(matches!(
        world.external(2, raw::Op::Git(raw::Git::Create { branch: b"work".as_slice().into(), commit: 1 })),
        raw::Answer::Branch(_)
    ));
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"work", b"file", b"change", 1).expect("head");
    let raw::Answer::Created(_) = world.external(
        2,
        raw::Op::Write(raw::Write::OpenPull {
            opens_empty: false,
            title: b"Named read".as_slice().into(),
            body: Box::new([]),
            head: b"work".as_slice().into(),
            base: b"main".as_slice().into(),
        }),
    ) else {
        panic!("pull opened");
    };
    let before = world.forge_calls;
    let answer = named_read(
        &mut world,
        &chat,
        93,
        b"read_pull_for",
        br#"{"repository":"org/repo","head":"work","base":"main"}"#,
    );
    assert!(matches!(answer, engine::CallAnswer::ForgeRead(ref result) if result.is_ok()), "{answer:?}");
    assert!(world.forge_calls > before, "the read reached the fake forge");
    let rendered = temper_engine_smith::answer(&answer);
    assert!(!rendered.error());
    assert!(rendered.text().starts_with(b"Pull 1 head work commit "), "{:?}", rendered.text());
    let answer = named_read(&mut world, &chat, 94, b"read_pull", br#"{"repository":"","number":1}"#);
    assert!(matches!(answer, engine::CallAnswer::ForgeRead(ref result) if result.is_ok()), "{answer:?}");
    assert!(!temper_engine_smith::answer(&answer).error());
}

#[test]
fn a_chat_reads_its_landed_pulls_state_and_the_merge_the_fake_made() {
    let (mut world, chat, producer, branch) = change_world(false, 1000, None);
    assert!(matches!(
        world.external(2, raw::Op::Git(raw::Git::Create { branch: branch.clone(), commit: 1 })),
        raw::Answer::Branch(raw::Created::Created)
    ));
    let head = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"file", b"fixed", 1)
        .expect("producer pushed its branch");
    let event = world.protocol.answer(
        Token::new(7),
        producer.task,
        producer.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: jig_domain_tasks::ChangeTitle::new(b"Change".as_slice().into()),
                connector: 0,
                kind: 2,
                resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: b"pushed".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(event);
    for _ in 0..200 {
        world.tick();
        if world.merges == 1 {
            break;
        }
    }
    assert_eq!(world.merges, 1, "the chat's change landed");
    let raw::Answer::Pull(pull) = world.external(1, raw::Op::Read(raw::Read::Pull { number: 1 })) else {
        panic!("the fake's pull");
    };
    let merge = pull.merged.expect("the fake merged the pull");
    assert_ne!(merge, head, "the merge differs from the producer's head");
    let answer = named_read(&mut world, &chat, 94, b"read_pull", br#"{"repository":"org/repo","number":1}"#);
    let rendered = temper_engine_smith::answer(&answer);
    assert!(!rendered.error(), "{answer:?}");
    let mut expected = String::from("state closed merged commit ");
    for byte in fake::object_bytes(merge) {
        write!(&mut expected, "{byte:02x}").expect("merge digits");
    }
    assert!(rendered.text().windows(expected.len()).any(|part| part == expected.as_bytes()), "{:?}", rendered.text());
}

#[test]
fn an_omitted_file_limit_uses_the_engine_read_bound() {
    let (mut world, chat) = chat_world(true);
    let head = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"file", b"contents", 1)
        .expect("file head");
    let mut digits = String::new();
    for byte in translate::commit(head) {
        write!(&mut digits, "{byte:02x}").expect("commit hex");
    }
    let input = format!(r#"{{"head":"{digits}","path":"file"}}"#);
    let answer = named_read(&mut world, &chat, 93, b"read_file", input.as_bytes());
    assert!(matches!(answer, engine::CallAnswer::ForgeRead(ref result) if result.is_ok()), "{answer:?}");
    let rendered = temper_engine_smith::answer(&answer);
    assert!(rendered.text().windows(b"contents".len()).any(|part| part == b"contents"), "{:?}", rendered.text());
}

#[test]
fn a_chat_reads_the_job_attempt_printed_by_its_checks() {
    let mut world = World::configured_checks(true, true, false, 0);
    world.adopt();
    world.send(protocol::hello_slots(Token::new(7), 2, Box::new([])));
    let ask = adoption_chat(&world);
    let chat = assigned_chat(&mut world, 92, ask);
    let head = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"file", b"contents", 1)
        .expect("checked head");
    let digits = engine::commit_text(&translate::commit(head));
    let input = format!(r#"{{"commit":"{}"}}"#, std::str::from_utf8(&digits).expect("commit hex"));
    let checks = named_read(&mut world, &chat, 93, b"read_checks", input.as_bytes());
    let rendered = temper_engine_smith::answer(&checks);
    assert!(!rendered.error(), "{checks:?}");
    let text = std::str::from_utf8(rendered.text()).expect("check text");
    assert!(text.contains("/actions/runs/1/jobs/0\n"), "{text}");
    let line = text
        .lines()
        .find_map(|line| line.strip_prefix("read_ci what=job "))
        .unwrap_or_else(|| panic!("resolved job attempt: {text}"));
    let fields: Vec<_> = line.split_ascii_whitespace().collect();
    assert_eq!(fields.len(), 8, "{line}");
    assert_eq!([fields[0], fields[2], fields[4], fields[6]], ["commit", "run", "job", "attempt"]);
    assert_eq!(fields[5], "1", "the API job id differs from the link's index 0");
    let input =
        format!(r#"{{"head":"{}","run":{},"job":{},"attempt":{}}}"#, fields[1], fields[3], fields[5], fields[7]);
    let job = named_read(&mut world, &chat, 94, b"read_job", input.as_bytes());
    assert!(
        matches!(&job, engine::CallAnswer::ForgeRead(result) if matches!(result.as_ref(), Ok(skein_forge::api::Answer::Job { .. }))),
        "{job:?}"
    );
    let rendered = temper_engine_smith::answer(&job);
    assert!(!rendered.error(), "{job:?}");
    let text = std::str::from_utf8(rendered.text()).expect("job text");
    assert_eq!(
        text,
        "Job 1 run 1, failed step 1 Run build:\nfailing check build 0\nfailing check build 1\nfailing check build 2\nfailing check build 3\n"
    );
}

const PULL_DIAGNOSTIC: &[u8] = b"Missing changes/1.md with the line: opened 2026-11-02T14:01:43Z\n";

fn pull_repair_log() -> Box<[u8]> {
    let mut log = vec![b'\n'; 4_096 - PULL_DIAGNOSTIC.len()];
    log.extend_from_slice(PULL_DIAGNOSTIC);
    log.into_boxed_slice()
}

fn pull_request_ci_world() -> World {
    let small = temper_limits_fixtures::small();
    let mut brief = small.root.brief;
    // CI reserves one fifth per failed job: retain 4 KiB plus framing.
    brief.read_bytes = 5 * 4_608;
    brief.budgets.ci = brief.read_bytes;
    brief.brief_bytes = 32_768;
    let mut world = World::configured_limits(
        true,
        true,
        false,
        0,
        Gate::default(),
        None,
        StoryLimits {
            brief: Some(brief),
            forge_answer_bytes: Some(4_608),
            result_bytes: Some(512),
            ..StoryLimits::default()
        },
    );
    world.fake_env.limits.limits.content_bytes = 4_096;
    world.fake = fake::Domain::new(&world.fake_env.limits, 71);
    let checks = raw::Checks {
        sequence: None,
        head_pace: Box::new([]),
        contexts: Box::new([Box::from(*b"build")]),
        cues: Box::new([]),
        latency_min: Duration::ZERO,
        latency_max: Duration::ZERO,
        silent: 0,
        passes: 0,
        reruns: 0,
        cue: Some(raw::Cue::PullFile {
            path: Box::from(*b"changes/{pull}.md"),
            no_pull: raw::Check::Passed,
            step: Box::from(*b"changes"),
            log: pull_repair_log(),
        }),
    };
    let setup = raw::Setup {
        id: 2,
        name: Box::from(*b"org/repo"),
        default: Box::from(*b"main"),
        tree: Box::new([]),
        labels: Box::new([]),
        checks: checks.clone(),
        workflows: Box::new([]),
        protection: None,
        hooked: false,
    };
    fake::repository(&mut world.fake, &world.fake_env.limits, setup.clone());
    fake::grant(&mut world.fake, b"org/repo", 1, raw::Permission::Admin);
    fake::grant(&mut world.fake, b"org/repo", 2, raw::Permission::Write);
    fake::grant(&mut world.fake, b"org/repo", 7, raw::Permission::Read);
    fake::repository(
        &mut world.fake,
        &world.fake_env.limits,
        raw::Setup {
            id: 3,
            name: Box::from(*b"org/other"),
            checks: raw::Checks { contexts: Box::new([Box::from(*b"build"), Box::from(*b"fmt")]), ..checks },
            ..setup
        },
    );
    for n in 0..6 {
        fake::advance(&mut world.fake, &world.fake_env, b"org/other", b"main", b"file", &[n], 1).expect("other run");
    }
    world
}

pub(super) fn pull_request_ci_repair() -> (World, engine::Assignment, u64) {
    let (mut world, _chat, producer, branch) = change_world_in(pull_request_ci_world(), Change::default());
    world.external(2, raw::Op::Git(raw::Git::Create { branch: branch.clone(), commit: world.main_tip() }));
    let head = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"file", b"first", 1)
        .expect("producer head");
    let event = world.protocol.answer(
        Token::new(7),
        producer.task,
        producer.attempt,
        5,
        producer_terminal(b"Small fix", 0),
        engine::Parts::none(),
    );
    world.send(event);
    for _ in 0..1000 {
        world.tick();
        if world.assigned.len() == 3 {
            break;
        }
    }
    let repair = world.assigned.get(2).expect("CI repair assigned").clone();
    (world, repair, head)
}

pub(super) fn check_pull_repair_brief(repair: &engine::Assignment) {
    let brief = ci_words(repair);
    assert!(contains(brief, b"Failed step: 1 changes\nEnd of its log:\n"), "{}", String::from_utf8_lossy(brief));
    assert!(
        contains(brief, &pull_repair_log()),
        "the complete 4,096-byte diagnostic fits in the brief ({} bytes): {}",
        brief.len(),
        String::from_utf8_lossy(brief)
    );
}

#[test]
fn a_pull_request_ci_repair_carries_the_failed_step_and_reads_its_named_attempt() {
    let (mut world, repair, head) = pull_request_ci_repair();
    let raw::Answer::Runs(runs) = world.external(
        1,
        raw::Op::Read(raw::Read::Runs { workflow: None, commit: Some(head), number: None, page: 1, limit: 2 }),
    ) else {
        panic!("pull runs")
    };
    assert_eq!(runs.len(), 1, "{runs:?}");
    let run = &runs[0];
    assert_eq!((run.commit, run.event), (head, raw::RunEvent::PullRequest));
    assert_ne!(run.id, run.number);
    check_pull_repair_brief(&repair);
    let digits = engine::commit_text(&translate::commit(head));
    let digits = std::str::from_utf8(&digits).expect("head");
    let checks = named_read(&mut world, &repair, 195, b"read_checks", format!(r#"{{"commit":"{digits}"}}"#).as_bytes());
    let rendered = temper_engine_smith::answer(&checks);
    let text = std::str::from_utf8(rendered.text()).expect("checks text");
    let line = text
        .lines()
        .find_map(|line| line.strip_prefix("read_ci what=job "))
        .unwrap_or_else(|| panic!("resolved attempt: {checks:?}: {text}"));
    let fields: Vec<_> = line.split_ascii_whitespace().collect();
    assert_eq!(fields[1], digits);
    assert_eq!(fields[3], run.id.to_string());
    assert_ne!(fields[5], "0", "the link's index is not the job id");
    let input = format!(
        r#"{{"head":"{}","run":{},"job":{},"attempt":{},"max_bytes":4608}}"#,
        fields[1], fields[3], fields[5], fields[7]
    );
    let job = named_read(&mut world, &repair, 196, b"read_job", input.as_bytes());
    let rendered = temper_engine_smith::answer(&job);
    assert!(!rendered.error());
    assert!(contains(rendered.text(), &pull_repair_log()), "read_ci what=job returns the complete diagnostic");
    world.close();
}

#[test]
fn a_decoded_job_zero_read_reaches_the_fake_and_is_answered() {
    let (mut world, chat) = chat_world(true);
    world.protocol.defer_render = true;
    let input = smith_domain_run::HostInput::attested(br#"{"head":"0100000000000000000000000000000000000000","run":2,"job":0,"attempt":1,"max_bytes":32}"#.as_slice().into()).expect("bounded input");
    let temper_engine_smith::Decoded::Call(call) = temper_engine_smith::call(
        smith_domain_run::CallName { activation: chat.attempt, completion: 1, position: 1 },
        b"read_job",
        &input,
    )
    .expect("job zero decodes") else {
        panic!("read call")
    };
    let engine::Tool::ReadNamed { read: skein_forge::api::Read::Job { attempt, .. }, .. } = &call.tool else {
        panic!("job")
    };
    let pin = *attempt;
    assert_eq!((pin.run, pin.job, pin.attempt), (2, 0, 1));
    let before = world.forge_calls;
    let mut event = world.protocol.call(Token::new(7), chat.task, chat.attempt, 93, call);
    let engine::Event::Worker(engine::WorkerInput::Call { call, .. }) = &mut event else {
        panic!("decoded worker call")
    };
    call.tool = b"read_job".as_slice().into();
    world.send(event);
    for _ in 0..200 {
        world.tick();
        if !world.protocol.pending_renders.is_empty() {
            break;
        }
    }
    assert!(world.forge_calls > before, "read reaches the independent fake");
    let (to, name) = world.protocol.pending_renders.pop().expect("refusal to render");
    let answer = &world.protocol.answers.last().expect("typed answer").1;
    assert!(
        matches!(answer, engine::CallAnswer::ForgeRead(result) if result.as_ref() == &Err(skein_forge::api::Error::MissingJob))
    );
    assert_eq!(world.protocol.read_jobs.get(&name), Some(&pin));
    let event = temper_engine_service_vocabulary::tools::render_for_task(
        to,
        answer,
        b"read_job",
        1024,
        chat.task,
        1024,
        temper_engine_smith::ForgeReadBounds::STOCK,
        world.protocol.read_jobs.get(&name).copied(),
    );
    world.send(event);
    for _ in 0..200 {
        world.tick();
        if !world.call_errors.is_empty() {
            break;
        }
    }
    assert_eq!(world.call_errors.last().expect("host refusal").text.as_ref(), b"Forge read failed: job missing. No job attempt at head 0100000000000000000000000000000000000000, run 2, job 0, attempt 1, as asked: the forge no longer has it, or never had it. read_ci what=checks names each Actions job's run, job and attempt as read_ci what=job takes them, at the job's head or, for a tier's job, at a landing its run judged; a link's run number and its index of the job are not those ids.");
    let mut observed = false;
    while let Some(fact) = world.root.pop_fact() {
        if let engine::Fact::ReadRefused { task, attempt, tool, layer, error, job, .. } = fact {
            assert_eq!(
                (task, attempt, tool.as_ref(), layer, error),
                (
                    chat.task,
                    chat.attempt,
                    b"read_job".as_slice(),
                    "forge-client",
                    Some(skein_forge::api::Error::MissingJob)
                )
            );
            assert_eq!(job, Some(pin), "diagnostic names what was asked");
            observed = true;
        }
    }
    assert!(observed, "refused read diagnostic");
}

#[test]
fn a_coordinators_two_kib_change_lands_with_its_words_whole_in_the_producers_brief() {
    const WORD_BYTES: usize = 2048;
    let mut words = vec![b'x'; WORD_BYTES];
    words[..b"Export CSV\n".len()].copy_from_slice(b"Export CSV\n");
    let small = temper_limits_fixtures::small();
    let world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits { brief: Some(small.root.brief), spec_bytes: Some(4096), ..StoryLimits::default() },
    );
    let (mut world, chat) = owner_world(world, ChangeOwner::Untracked, b"Export CSV", None);
    let engine::CallAnswer::Delegated(made) = change(&mut world, &chat, 93, None, &words) else { panic!("delegated") };
    let change_task = made[0].task;
    world.until(Until::SecondAssignment);
    let producer = world.assigned[1].clone();
    assert!(task_brief(&producer).windows(words.len()).any(|part| part == words));
    let row = world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::ChangeHot(row) if row.task == change_task => Some(row),
                _ => None,
            },
            Record::Core(_) => None,
        })
        .expect("registered past the operation bound");
    let row = world.store.change(row.task).unwrap();
    assert_eq!(row.body.as_ref(), words.as_slice());
    let branch = row.branch.clone();
    land_change(&mut world, &producer, &branch);
    assert_eq!(world.merges, 1, "the long change lands on the independent fake forge");
}

pub(super) fn land_change(world: &mut World, producer: &engine::Assignment, branch: &[u8]) {
    land_titled_change(world, producer, branch, b"Small fix");
}

pub(crate) fn deliver_change(world: &mut World, producer: &engine::Assignment, branch: &[u8], title: &[u8]) {
    deliver_change_from(world, producer, branch, title, 1);
}

pub(crate) fn deliver_change_from(
    world: &mut World,
    producer: &engine::Assignment,
    branch: &[u8],
    title: &[u8],
    base: u64,
) {
    let head = if world.fake.branch(b"org/repo", branch).is_some() {
        world.run_push_edit(producer, branch, b"file", b"fixed", 1)
    } else {
        let head = world.worker_commit(base, b"file", b"fixed");
        world.run_push(producer, branch, head, 1);
        head
    };
    goal_landing::status(world, head, raw::Check::Passed);
    let tasks::Contract::Change { connector, .. } = live(world, producer.task).contract else {
        panic!("change contract")
    };
    let event = world.protocol.answer(
        Token::new(7),
        producer.task,
        producer.attempt,
        5,
        producer_terminal(title, connector),
        engine::Parts::none(),
    );
    world.send(event);
}

fn land_titled_change(world: &mut World, producer: &engine::Assignment, branch: &[u8], title: &[u8]) {
    deliver_change(world, producer, branch, title);
    wait_for_delivered_change(world, producer);
}

pub(super) fn wait_for_delivered_change(world: &mut World, producer: &engine::Assignment) {
    let tasks::Party::Task(change) = live(world, producer.task).requester else { panic!("change requester") };
    for _ in 0..1000 {
        if matches!(
            goal_landing::row(world, change).change.state,
            temper_engine_domain_forge_change::State::Landed { .. }
        ) {
            break;
        }
        world.tick();
    }
}

fn producer_terminal(title: &[u8], connector: u16) -> tasks::End {
    use smith_domain_run::{Answer, Spend, outcome};
    temper_engine_smith::result(
        Answer::Accepted {
            outcome: outcome::Declared::Change(outcome::Change {
                fields: Box::new([
                    outcome::Field { name: b"title".as_slice().into(), value: title.into() },
                    outcome::Field { name: b"body".as_slice().into(), value: b"pushed".as_slice().into() },
                ]),
            }),
            spent: Spend {
                input: None,
                output: None,
                cache_read: None,
                cache_write: None,
                reasoning: None,
                units: 5,
                turns: 1,
            },
            turns: 1,
        },
        Some(temper_engine_smith::ChangeResource {
            connector,
            kind: 2,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
        }),
    )
    .expect("producer result")
    .end
}

#[test]
fn producer_titles_name_changes_when_the_brief_opens_with_context() {
    for (words, title) in [
        (b"CSV has landed on main (PR #2, acd48a6). Add JSON export.".as_slice(), b"Add JSON export".as_slice()),
        (b"In src/main.rs (which has `const TABLE`), add CSV export.".as_slice(), b"Add CSV export".as_slice()),
        (b"Context. Add a versioned export.".as_slice(), b"Add v1.2. JSON export! Keep CSV.".as_slice()),
    ] {
        let (mut world, producer) = producer(words, 4096);
        let assigned = world.assigned[1].clone();
        let tasks::Party::Task(change) = producer.requester else { panic!("change requester") };
        let branch = world
            .store
            .rows
            .values()
            .find_map(|record| match record {
                Record::Forge { row } => match row.as_ref() {
                    forge_top::Stored::ChangeCold(row) if row.task == change => Some(row.branch.clone()),
                    _ => None,
                },
                Record::Core(_) => None,
            })
            .expect("change branch");
        land_titled_change(&mut world, &assigned, &branch, title);
        assert_eq!(world.merges, 1, "the titled change lands");
        let raw::Answer::Item { item: pull, .. } =
            world.external(1, raw::Op::Read(raw::Read::Item { number: 1, after: 0, since: None }))
        else {
            panic!("created pull")
        };
        assert_eq!(pull.title.as_ref(), title);
        assert!(task_brief(&assigned).windows(words.len()).any(|part| part == words));
    }
}

fn handed_title(title: &[u8]) -> Box<[u8]> {
    let (mut world, owner) =
        owner_world(World::configured(true, true), ChangeOwner::Untracked, b"Hand over a change", None);
    world.fake_env.limits.limits.title_bytes = 256;
    let branch = b"temper/handed".as_slice();
    push_change(&mut world, branch);
    let mut delegate =
        temper_engine_domain_world::fixtures::report_delegate(b"Context. The complete brief.", Box::new([]));
    delegate.recipe = Some(b"change".as_slice().into());
    delegate.wake = Some(tasks::WakePolicy::DEFAULT);
    delegate.executor = tasks::Executor::Procedure { connector: 0, code: 2 };
    delegate.contract = tasks::Contract::Change { connector: 0, kind: 1, words: 128, choices: Box::new([]) };
    delegate.authority = live(&world, owner.task).authority.clone();
    delegate.authority.budget.spend = 40;
    delegate.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    delegate.spec.parameters = Box::new([
        tasks::Parameter::Resource {
            name: 1,
            connector: 0,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
        },
        tasks::Parameter::Bytes { name: 2, value: b"main".as_slice().into() },
        tasks::Parameter::Bytes { name: 3, value: branch.into() },
        tasks::Parameter::Bytes { name: 10, value: title.into() },
    ]);
    let event = world.protocol.call(
        Token::new(7),
        owner.task,
        owner.attempt,
        93,
        engine::Call { completion: 1, position: 1, tool: engine::Tool::Delegate { batch: Box::new([delegate]) } },
    );
    world.send(event);
    for _ in 0..200 {
        world.tick();
        if world.merges == 1 {
            break;
        }
    }
    assert_eq!(world.merges, 1, "the handed branch lands: {:?}", world.answers);
    assert_eq!(world.assigned.len(), 1, "no producer is needed");
    let raw::Answer::Item { item, .. } =
        world.external(1, raw::Op::Read(raw::Read::Item { number: 1, after: 0, since: None }))
    else {
        panic!("handed pull")
    };
    assert_eq!(item.body.as_ref(), b"Context. The complete brief.");
    item.title
}

#[test]
fn handed_branches_keep_explicit_titles_and_fit_only_the_forge_bound() {
    let punctuation = b"Export v1.2. JSON! Keep CSV.";
    assert_eq!(handed_title(punctuation).as_ref(), punctuation);
    for length in [255, 256, 257] {
        let title = vec![b'x'; length];
        let expected =
            if length <= 256 { title.clone() } else { [vec![b'x'; 253], "…".as_bytes().to_vec()].concat() };
        assert_eq!(handed_title(&title).as_ref(), expected);
    }
    let title = "é".repeat(129);
    let expected = format!("{}…", "é".repeat(126));
    assert_eq!(handed_title(title.as_bytes()).as_ref(), expected.as_bytes());
}

fn push_change(world: &mut World, branch: &[u8]) {
    world.external(2, raw::Op::Git(raw::Git::Create { branch: branch.into(), commit: world.main_tip() }));
    let head = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", branch, b"file", b"fixed", 1)
        .expect("the handed branch's head");
    passed_build(world, head);
}

fn passed_build(world: &mut World, head: u64) {
    world.external(
        1,
        raw::Op::Write(raw::Write::Status {
            commit: head,
            context: b"build".as_slice().into(),
            state: raw::Check::Passed,
            description: Box::new([]),
            link: Box::new([]),
        }),
    );
}
