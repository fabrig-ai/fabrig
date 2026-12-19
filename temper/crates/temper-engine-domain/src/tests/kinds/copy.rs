use super::*;
use crate::tests::projection_settled::{funded_task, start_task};
use jig_domain_contract::{recipes as r, settings::Budgets};
use jig_domain_core::test_access;
use jig_domain_people::{ApplicationScope, Role};
use jig_domain_tasks as tasks;
use temper_engine_domain_ways::{RECIPE_CHANGE, RECIPE_OFFERS};

#[path = "copy/started.rs"]
mod started;
#[path = "copy/ways.rs"]
mod way_views;

const PAIR: &[u8] = b"pair";
const LAND: &[u8] = b"reviewed-land";
const HEAD: [u8; 32] = [4; 32];
const BASE: [u8; 32] = [5; 32];
const TURN_FROM: [u8; 32] = [9; 32];
const DOCUMENTS: [u8; 32] = [6; 32];
const IDLE: &[u8] = b"Idle: release it to keep it";
const CHANGE_TEXT: &[u8] = b"into = 'base'\nquestions = 'none'\nhanded = true\ngates = []\nrules = []\n";
const IMMEDIATE: &[u8] = b"landing = { ci = false, up_to_date = false, approvals = [] }";
const REPAIR: &[u8] = b"2 checks failed: the holder repairs it";
const NO_COPY: Delivery = Delivery::ForgeRead { reply: READ_REPLY, answer: crate::ForgeReadAnswer::Copy(None) };

#[test]
fn a_copy_read_joins_the_named_landing_recipe_and_both_current_holds_for_project_readers() {
    for (text, waits) in [
        (IMMEDIATE, b"It lands at once.".as_slice()),
        (
            b"landing = { ci = true, up_to_date = true, approvals = [{ role = 1, people = 2 }, { role = 2, people = 3 }] }",
            b"It lands after CI, once up to date, after 2 approvals, after 3 approvals.",
        ),
    ] {
        let (mut domain, env, holder, change) = paired(Some(Role::Observer), text);
        let query = crate::ForgeRead::Copy { task: holder };
        let scope = ApplicationScope::Project(PROJECT);
        let Delivery::ForgeRead { reply: READ_REPLY, answer: crate::ForgeReadAnswer::Copy(Some(copy)) } =
            read_forge(&mut domain, &env, READ_SIGN_IN, scope, query)
        else {
            panic!("an observer can read the copy of a task in their project");
        };
        let n = skein_lib::Decimal::of(holder);
        assert_eq!(copy.branch, skein_lib::bytes::concat(&[b"temper/", n.as_bytes(), b"/p", n.as_bytes()]));
        assert_eq!((copy.head, copy.base), (HEAD, BASE));
        assert_eq!(copy.conflicts.as_ref(), &[Box::from(b"src/button.rs".as_slice())]);
        assert_eq!(copy.saved, Some(forge::CopySaveView { at: env.wall, outcome: forge::CopySaveOutcome::Failed }));
        let offer = copy.offer.as_ref().expect("copy has a standing offer");
        assert_eq!(offer.way.as_deref(), Some(LAND));
        assert_eq!((offer.prompt.as_deref(), offer.documents), (Some(waits), Some(DOCUMENTS)));
        let kept = domain.forge.copy(holder).unwrap().offer(offer.number).expect("kept offer");
        assert_eq!(kept.way.as_deref(), Some(LAND));
        assert_eq!(kept.recipe.as_ref(), skein_lib::bytes::concat(&[CHANGE_TEXT, text]).as_ref());
        assert_eq!(kept.prompt.as_ref(), waits);
        assert_eq!(copy.change.expect("copy has a linked change"), forge::CopyChangeView { task: change, state: b"landing".as_slice().into(), applying_repair: None });
        assert_eq!(copy.state, forge::CopyState::AsksYou);
        assert_eq!(copy.asks.len(), 2);
        for (ask, (task, words)) in copy.asks.iter().zip([(holder, IDLE), (change, REPAIR)]) {
            assert_eq!((ask.task, ask.revision, ask.words.as_ref()), (task, test_access::core(&domain.engine).tasks.task(task).expect("live held task").revisions.hold, words));
        }

        for (task, sign_in, scope) in [
            (change, READ_SIGN_IN, scope), // An ordinary task, even one that has a hold.
            (holder, READ_SIGN_IN, ApplicationScope::Project(PROJECT + 1)),
            (holder, READ_SIGN_IN + 1, scope),
        ] {
            assert_eq!(
                read_forge(&mut domain, &env, sign_in, scope, crate::ForgeRead::Copy { task }),
                NO_COPY,
            );
        }
    }
    let (mut domain, env, holder, _change) = paired(None, IMMEDIATE);
    let query = crate::ForgeRead::Copy { task: holder };
    assert_eq!(read_forge(&mut domain, &env, READ_SIGN_IN, ApplicationScope::Deployment, query), NO_COPY);
}

const COPY_WATCH: Token = Token::new(93);

fn watch_copy(domain: &mut Domain, env: &Env<RootLimits>, task: u64, scope: ApplicationScope) -> Box<[crate::Request]> {
    use jig_domain_core::documents::{Watched, Window};
    let connector = domain.config.forge_connector;
    crate::try_step(
        domain,
        env,
        crate::Event::Party(crate::PartyInput::Watch {
            watcher: COPY_WATCH,
            sign_in: READ_SIGN_IN,
            subject: Watched::Application { scope, connector, subject: Token::new(forge::copy_subject(task)) },
            window: Window { rows: 1, after: None },
        }),
    )
    .unwrap();
    documents::settle_documents(domain, env)
}

fn copy_delivery(copy: Option<Box<forge::CopyView>>) -> crate::Request {
    crate::Request::Party(crate::PartyRequest::Deliver(Delivery::ForgeDocument {
        watcher: COPY_WATCH,
        document: Box::new(forge::Document::Copy(copy)),
    }))
}

#[test]
fn a_copy_watch_delivers_the_same_view_as_its_read() {
    let (mut domain, env, holder, _) = paired(Some(Role::Observer), IMMEDIATE);
    let scope = ApplicationScope::Project(PROJECT);
    let Delivery::ForgeRead { answer: crate::ForgeReadAnswer::Copy(Some(copy)), .. } =
        read_forge(&mut domain, &env, READ_SIGN_IN, scope, crate::ForgeRead::Copy { task: holder })
    else {
        panic!("project observer reads the copy");
    };
    assert_eq!(&*watch_copy(&mut domain, &env, holder, scope), &[copy_delivery(Some(copy))]);
}

#[test]
fn a_visible_task_without_a_copy_delivers_no_copy() {
    let (mut domain, env, _, without_copy) = paired(Some(Role::Observer), IMMEDIATE);
    assert_eq!(&*watch_copy(&mut domain, &env, without_copy, ApplicationScope::Own), &[copy_delivery(None)]);
}

#[test]
fn a_copy_watch_refuses_a_party_without_project_visibility() {
    let (mut domain, env, holder, _) = paired(None, IMMEDIATE);
    assert_copy_watch_refused(&mut domain, &env, holder, ApplicationScope::Own);
}

#[test]
fn a_copy_watch_refuses_a_scope_naming_another_project() {
    const OTHER_PROJECT: u32 = 2;
    let mut config = resume_fixture::config_with_project_room(7, 2);
    let first = config.core.seed_projects.first().expect("holder's project").clone();
    let other =
        jig_domain_core::SeedProject { number: OTHER_PROJECT, name: "Other".into(), policy: first.policy.clone() };
    config.core.seed_projects = Box::new([first, other]);
    let mut limits = copy_limits(IMMEDIATE);
    limits.authority.projects = 2;
    limits.people.projects = 3;
    let (mut domain, env, holder, _) =
        paired_in(root_with_config(copy_roles(config), limits), Some(Role::Observer), IMMEDIATE, None);
    jig_domain_people::step(
        &mut test_access::core_mut(&mut domain.engine).people,
        &env.with(env.limits.people),
        jig_domain_people::Event::Roles {
            project: OTHER_PROJECT,
            holdings: Box::new([jig_domain_people::Holding { person: 1, role: Role::Observer }]),
        },
        &mut Queue::uncapped(),
    );
    assert_copy_watch_refused(&mut domain, &env, holder, ApplicationScope::Project(OTHER_PROJECT));
}

fn assert_copy_watch_refused(domain: &mut Domain, env: &Env<RootLimits>, task: u64, scope: ApplicationScope) {
    assert_eq!(
        &*watch_copy(domain, env, task, scope),
        &[crate::Request::Party(crate::PartyRequest::Deliver(Delivery::WatchEnded {
            watcher: COPY_WATCH,
            why: jig_domain_views::End::NotAllowed,
        }))],
    );
}

fn copy_limits(text: &[u8]) -> RootLimits {
    let mut limits = resume_fixture::limits();
    limits.authority.roles = limits.authority.roles.max(3);
    limits.documents.roles = limits.documents.roles.max(limits.authority.roles);
    let recipe_bytes = CHANGE_TEXT.len().checked_add(text.len()).expect("fixture text length");
    limits.tasks.spec_bytes = limits.tasks.spec_bytes.max(u32::try_from(recipe_bytes).expect("fixture text length"));
    limits
}

fn paired(role: Option<Role>, text: &[u8]) -> (Domain, Env<RootLimits>, u64, u64) {
    paired_in(root_with_config(copy_roles(resume_fixture::config(7)), copy_limits(text)), role, text, None)
}

fn copy_roles(mut config: crate::Config) -> crate::Config {
    for seed in &mut config.core.seed_projects {
        let mut roles = List::uncapped();
        let mut has_observer = false;
        for role in &seed.policy.policy.roles {
            has_observer |= role.number == Role::Observer.number();
            roles.push(role.clone()).unwrap();
        }
        if !has_observer {
            let mut observer = roles.as_slice().first().expect("configured copy project").clone();
            observer.number = Role::Observer.number();
            roles.push(observer).unwrap();
            seed.policy.policy.roles = roles.into_boxed();
        }
    }
    config
}

fn paired_in(
    root: (Domain, Env<RootLimits>),
    role: Option<Role>,
    text: &[u8],
    turn_from: Option<[u8; 32]>,
) -> (Domain, Env<RootLimits>, u64, u64) {
    let text = skein_lib::bytes::concat(&[CHANGE_TEXT, text]);
    let landing = temper_protocol_temper_dir::read_change(&text).expect("resolved change text fixture");
    let (mut domain, env) = ready_reader(
        root,
        role,
        PROJECT,
        jig_domain_people::IdentityKey { provider: 0, subject: b"copy reader".as_slice().into() },
    );
    let holder = make_pair(&mut domain, &env);
    let change = make_task(
        &mut domain,
        &env,
        None,
        tasks::Executor::Procedure { connector: 1, code: 1 },
        tasks::Party::Deployment { project: PROJECT },
    );
    for (task, why, words) in [(holder, tasks::Hold::Waited, IDLE), (change, tasks::Hold::Procedure, REPAIR)] {
        tasks::step(
            &mut test_access::core_mut(&mut domain.engine).tasks,
            &env.with(env.limits.tasks),
            tasks::Event::HoldFrom {
                task,
                why,
                source: Box::new(tasks::HoldSource::Account { connector: 1, entry: None, words: words.into() }),
            },
            &mut Queue::uncapped(),
        );
    }
    let context = test_access::core(&domain.engine).tasks.run_context(holder).unwrap();
    domain.forge.resource_claimed(
        jig_domain_contract::resources::Name { connector: 1, path: Box::new([Box::from(b"copy-branch".as_slice())]) },
        context,
    );
    let mut repository = owned_repository(1);
    repository.project = PROJECT;
    let tag = forge::tag(repository.provider.forge, repository.provider.repository);
    let mut row = forge::CopyRecord::new(holder, tag, BASE);
    row.copy_head = HEAD;
    row.turn_from = turn_from;
    row.saved = Some(forge::CopySave { at: env.wall, outcome: forge::CopyLanding::Failed });
    row.next_offer = 3;
    row.offer = Some(forge::CopyOffer {
        wake: false,
        landing: None,
        kept_at: Wall::EPOCH,
        goals: Box::default(),
        documents: Some(DOCUMENTS),
        number: 2,
        commit: HEAD,
        base: BASE,
        finish: forge::FinishHook::Same,
        title: b"A checked offer".as_slice().into(),
        body: Box::new([]),
        repairs: None,
        state: forge::CopyOfferState::Standing,
        way: Some(LAND.into()),
        revision: 1,
        recipe: text,
        spend: None,
        prompt: temper_engine_domain_ways::landing_offer_prompt(&landing, None, Budgets::On),
        hook: None,
        recipe_digest: None,
    });
    row.change =
        Some(forge::CopyChange { wake: None, task: change, offer: 1, landed: false, onto: None, commit: Some(BASE) });
    row.conflicts = Box::new([b"src/button.rs".as_slice().into()]);
    domain.forge.restore_begin(env.wall);
    let forge_env = crate::translate::environment_forge(&env);
    restore_forge(&mut domain, &forge_env, forge::Stored::Repository(repository));
    restore_forge(&mut domain, &forge_env, forge::Stored::Copy(Box::new(row)));
    (domain, env, holder, change)
}

fn make_pair(domain: &mut Domain, env: &Env<RootLimits>) -> u64 {
    let template = r::RecipeTemplate {
        executor: r::RecipeExecutor::Agent(r::RecipeCharter::Deployment(1)),
        contract: tasks::Contract::Report { words: 1 },
        shallower: 0,
        budget: r::TemplateBudget::Amount(1),
        deadline: r::TemplateDeadline::None,
        tracked: None,
        flags: tasks::Flags::PLAIN,
        label: 0,
        grace: None,
        llm: None,
        resources: Box::new([]),
        wake: None,
    };
    let recipe = |name: &[u8], key, value: &[u8]| r::Recipe {
        name: name.into(),
        template: template.clone(),
        delegates: Box::new([]),
        gathers: None,
        kinds: Box::new([]),
        parameters: Box::new([tasks::Parameter::Bytes { name: key, value: value.into() }]),
    };
    let recipes = r::Recipes {
        origin: None,
        name: PAIR.into(),
        shown: Box::new([]),
        source: b"fixture".as_slice().into(),
        revision: 1,
        parameters: Box::new([]),
        recipes: Box::new([
            // The chat's own recipe cannot supply a different offer's stored prompt.
            recipe(PAIR, RECIPE_OFFERS, b"land"),
            recipe(b"land", RECIPE_CHANGE, &skein_lib::bytes::concat(&[CHANGE_TEXT, IMMEDIATE])),
        ]),
    };
    let task = crate::fresh(&mut test_access::core_mut(&mut domain.engine).counters, Family::Task)
        .expect("fixture task number");
    let mut new = funded_task(task, PROJECT, tasks::Executor::Agent { charter: 1 }, held_assignment().run.authority);
    new.recipe = Some(PAIR.into());
    new.recipes = Some(Box::new(recipes));
    new.contract = template.contract;
    start_task(domain, env, tasks::Party::Deployment { project: PROJECT }, [READ_REPLY, READ_REPLY], true, new);
    assert!(test_access::core(&domain.engine).tasks.task(task).is_some(), "copy holder fixture starts");
    task
}

fn copy_changes_read(task: u64, since: crate::CopySince) -> crate::ForgeRead {
    crate::ForgeRead::CopyChanges { task, query: crate::CopyChangesQuery { since, path: None, diff: true } }
}

#[test]
fn copy_changes_refuses_as_documents_show_before_reading_the_forge() {
    for (role, scope) in [
        (None, ApplicationScope::Deployment),
        (Some(Role::Observer), ApplicationScope::Project(PROJECT + 1)),
        (Some(Role::Observer), ApplicationScope::Own),
    ] {
        let (mut domain, env, holder, _) = paired(role, IMMEDIATE);
        let documents = read_forge(
            &mut domain,
            &env,
            READ_SIGN_IN,
            scope,
            crate::ForgeRead::Documents { task: holder, query: crate::DocumentsRead::Show { at: None } },
        );
        let Delivery::Read { reply: READ_REPLY, answer: jig_domain_core::reads::Answer::None(_) } = &documents else {
            panic!("documents refusal: {documents:?}");
        };
        assert_eq!(
            read_forge(&mut domain, &env, READ_SIGN_IN, scope, copy_changes_read(holder, crate::CopySince::Turn)),
            documents,
        );
        assert!(domain.task_forge_reading.is_empty());
    }
}

#[test]
fn copy_changes_refuses_no_copy_before_unknown_turn() {
    let (mut domain, env, holder, no_copy) = paired(Some(Role::Observer), IMMEDIATE);
    for (task, suffix) in [(no_copy, b" holds no copy".as_slice()), (holder, b"'s last turn is not known yet")] {
        let words = skein_lib::bytes::concat(&[b"task ", skein_lib::Decimal::of(task).as_bytes(), suffix]);
        assert_eq!(
            read_forge(
                &mut domain,
                &env,
                READ_SIGN_IN,
                ApplicationScope::Project(PROJECT),
                copy_changes_read(task, crate::CopySince::Turn)
            ),
            Delivery::ForgeRead { reply: READ_REPLY, answer: crate::ForgeReadAnswer::CopyChanges(Err(words)) },
        );
        assert!(domain.task_forge_reading.is_empty());
    }
}

fn changes_chat(limits: &RootLimits, turn_from: Option<[u8; 32]>) -> (Domain, Env<RootLimits>, u64) {
    let (mut domain, env) = root_with_config(copy_roles(resume_fixture::config(7)), *limits);
    // Put the connector into runtime before seeding the adopted repository and copy.
    domain.forge.restore_begin(env.wall);
    let forge_env = crate::translate::environment_forge(&env);
    forge_event(
        &mut domain,
        &forge_env,
        forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
    );
    forge_event(&mut domain, &forge_env, forge::Event::CatchUp);
    let (domain, env, task, _) = paired_in((domain, env), Some(Role::Observer), IMMEDIATE, turn_from);
    (domain, env, task)
}

fn ask_changes(domain: &mut Domain, env: &Env<RootLimits>, task: u64, since: crate::CopySince) {
    ask_changes_query(domain, env, copy_changes_read(task, since));
}

fn ask_changes_query(domain: &mut Domain, env: &Env<RootLimits>, query: crate::ForgeRead) {
    enqueue_forge_read(domain, env, READ_SIGN_IN, ApplicationScope::Project(PROJECT), query);
}

fn begin_changes_walk(
    limits: &RootLimits,
    since: crate::CopySince,
    turn_from: Option<[u8; 32]>,
) -> (Domain, Env<RootLimits>, u64) {
    let (mut domain, env, task) = changes_chat(limits, turn_from);
    ask_changes(&mut domain, &env, task, since);
    (domain, env, task)
}

#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "the fixture only services commits and released handoffs; the caller checks the next output"
)]
fn changes_output(domain: &mut Domain, env: &Env<RootLimits>) -> crate::Request {
    let mut out = Queue::uncapped();
    for _ in 0_u32..32 {
        crate::release(domain, env, &mut out);
        crate::release(domain, env, &mut out);
        if out.is_empty() {
            crate::try_step(domain, env, crate::Event::Resume).unwrap();
        }
        while let Some(request) = out.pop() {
            let event = match request {
                crate::Request::Store(crate::StoreRequest::Commit { number, .. }) => {
                    crate::Event::Store(crate::StoreInput::Committed { number, fill: 0 })
                }
                crate::Request::ToChild(released) => crate::Event::Released(released),
                other => {
                    assert!(out.is_empty(), "one read or delivery at a time: {out:?}");
                    return other;
                }
            };
            crate::try_step(domain, env, event).unwrap();
        }
    }
    panic!("the copy changes route did not advance");
}

fn changes_tree(domain: &mut Domain, env: &Env<RootLimits>, head: [u8; 32]) -> Token {
    use skein_forge::api::{Op, Read};
    let request = changes_output(domain, env);
    let crate::Request::Forge { call, repository, op } = request else {
        panic!("expected a tree read, got {request:?}")
    };
    assert_eq!(repository, owned_repository(1).provider);
    assert_eq!(op, Op::Read(Read::Tree { object: head, page: 1 }));
    call
}

fn answer_forge_read(
    domain: &mut Domain,
    env: &Env<RootLimits>,
    call: Token,
    result: Result<skein_forge::api::Answer, skein_forge::api::Error>,
) {
    crate::try_step(
        domain,
        env,
        crate::Event::Forge(Box::new(forge::Event::Client(skein_forge_client::Event::Answered {
            call,
            result,
            cost: 1,
            free: 0,
            rate: None,
        }))),
    )
    .unwrap();
    domain.reclaim();
}

fn answer_empty_page(domain: &mut Domain, env: &Env<RootLimits>, call: Token) {
    let page = skein_forge::api::Answer::Tree { entries: Box::new([]), more: false };
    answer_forge_read(domain, env, call, Ok(page));
}

fn assert_changes_answer(
    domain: &mut Domain,
    env: &Env<RootLimits>,
    answer: Result<Box<crate::CopyChanges>, Box<[u8]>>,
) {
    assert_eq!(
        changes_output(domain, env),
        read_delivery(Delivery::ForgeRead { reply: READ_REPLY, answer: crate::ForgeReadAnswer::CopyChanges(answer) })
    );
    assert!(domain.task_forge_reading.is_empty());
}

fn assert_changes_span(since: crate::CopySince, from: [u8; 32]) {
    let (mut domain, env, _) = begin_changes_walk(&copy_limits(IMMEDIATE), since, Some(TURN_FROM));
    for head in [from, HEAD] {
        let call = changes_tree(&mut domain, &env, head);
        answer_empty_page(&mut domain, &env, call);
    }
    let changes =
        crate::CopyChanges { from, to: HEAD, files: Box::new([]), cut: None, diff: Box::new([]), diff_cut: None };
    assert_changes_answer(&mut domain, &env, Ok(Box::new(changes)));
}

#[test]
fn copy_changes_for_a_visible_copy_reads_its_recorded_base_and_head() {
    assert_changes_span(crate::CopySince::Base, BASE);
}

#[test]
fn copy_changes_since_turn_reads_its_recorded_turn_start_and_head() {
    assert_changes_span(crate::CopySince::Turn, TURN_FROM);
}

fn competing_read(domain: &mut Domain, env: &Env<RootLimits>) -> Token {
    use skein_forge::api::Read;

    const COMPETING_READ: Token = Token::new(700);
    let forge_env = crate::translate::environment_forge(env);
    let mut competing = Queue::uncapped();
    forge::step(
        &mut domain.forge,
        &forge_env,
        forge::Event::Client(skein_forge_client::Event::Read {
            owner: COMPETING_READ,
            repository: owned_repository(1).provider,
            read: Read::Settings,
        }),
        &mut competing,
    );
    forge::resume(&mut domain.forge, &forge_env, &mut competing);
    let Some(forge::Request::Call { call, .. }) = competing.pop() else { panic!("the competing read is in flight") };
    call
}

#[test]
fn copy_changes_ends_busy_when_forge_admission_is_full() {
    const ONE_CALL: u32 = 1; // The competing read holds the only slot.
    let mut limits = copy_limits(IMMEDIATE);
    limits.forge.client.calls = ONE_CALL;
    limits.forge.client.pending = ONE_CALL;
    let (mut domain, env, task) = changes_chat(&limits, None);
    let call = competing_read(&mut domain, &env);
    ask_changes(&mut domain, &env, task, crate::CopySince::Base);
    assert_changes_busy(&mut domain, &env);
    answer_forge_read(&mut domain, &env, call, Err(skein_forge::api::Error::Forbidden));
}

#[test]
fn copy_changes_ends_busy_when_the_forge_budget_is_held() {
    const ONE_CALL: u32 = 1; // The competing read spends the whole window.
    let mut limits = copy_limits(IMMEDIATE);
    limits.forge.client.rate = ONE_CALL;
    limits.forge.client.reserve = 0;
    let (mut domain, env, task) = changes_chat(&limits, None);
    let competing = competing_read(&mut domain, &env);
    answer_forge_read(&mut domain, &env, competing, Err(skein_forge::api::Error::Forbidden));

    ask_changes(&mut domain, &env, task, crate::CopySince::Base);
    assert_changes_busy(&mut domain, &env);
}

fn assert_changes_busy(domain: &mut Domain, env: &Env<RootLimits>) {
    let busy = task_read_refused(jig_domain_core::reads::Why::Busy);
    assert_eq!(changes_output(domain, env), read_delivery(busy));
    assert!(domain.task_forge_reading.is_empty());
}

#[test]
fn copy_changes_names_a_forge_error_during_the_walk() {
    let (mut domain, env, _) = begin_changes_walk(&copy_limits(IMMEDIATE), crate::CopySince::Base, None);
    let call = changes_tree(&mut domain, &env, BASE);
    answer_forge_read(&mut domain, &env, call, Err(skein_forge::api::Error::Forbidden));
    assert_changes_answer(&mut domain, &env, Err(b"forge refused permission".as_slice().into()));
}

const ROOT_READS: u32 = 2; // One page per root, no subtrees.
const BASE_PAGE_READS: u32 = 1; // One page for the base root.
const ADDED_SIDE_READS: u32 = 1; // The added file has only a head side.
const ADDED_PATH: &[u8] = b"note";
const ADDED_TEXT: &[u8] = b"a line\n";
const ADDED_DIFF: &[u8] = b"--- /dev/null\n+++ b/note\n@@ -0,0 +1,1 @@\n+a line\n";

fn scripted_changes(
    domain: &mut Domain,
    env: &Env<RootLimits>,
    to: [u8; 32],
    added_file: bool,
) -> ((u32, u32), Box<crate::CopyChanges>) {
    remaining_changes(domain, env, to, added_file, 0)
}

#[expect(clippy::wildcard_enum_match_arm, reason = "the fixture scripts only the reads of this comparison")]
fn remaining_changes(
    domain: &mut Domain,
    env: &Env<RootLimits>,
    to: [u8; 32],
    added_file: bool,
    mut trees: u32,
) -> ((u32, u32), Box<crate::CopyChanges>) {
    use skein_forge::api::{Answer, Op, Read, TreeEntry, TreeEntryKind};

    let mut sides = 0_u32;
    for _ in 0..=ROOT_READS + ADDED_SIDE_READS {
        let output = changes_output(domain, env);
        let (call, repository, op) = match output {
            crate::Request::Forge { call, repository, op } => (call, repository, op),
            crate::Request::Party(crate::PartyRequest::Deliver(Delivery::ForgeRead {
                reply: READ_REPLY,
                answer: crate::ForgeReadAnswer::CopyChanges(Ok(changes)),
            })) => {
                assert_eq!((changes.from, changes.to), (BASE, to));
                assert!(domain.task_forge_reading.is_empty());
                return ((trees, sides), changes);
            }
            other => panic!("expected a forge read or successful changes, got {other:?}"),
        };
        assert_eq!(repository, owned_repository(1).provider);
        let answer = match op {
            Op::Read(Read::Tree { object, page: 1 }) => {
                assert_eq!(object, if trees == 0 { BASE } else { to });
                trees = trees.saturating_add(1);
                let entries: Box<[TreeEntry]> = if added_file && object == to {
                    Box::new([TreeEntry {
                        name: ADDED_PATH.into(),
                        object: [3; 32],
                        kind: TreeEntryKind::Blob,
                        mode: 0o100_644,
                    }])
                } else {
                    Box::new([])
                };
                Answer::Tree { entries, more: false }
            }
            Op::Read(Read::File { head, path, .. }) if added_file => {
                assert_eq!((head, path.as_ref()), (to, ADDED_PATH));
                sides = sides.saturating_add(1);
                Answer::File { head, path, bytes: ADDED_TEXT.into(), truncated: false }
            }
            other => panic!("unexpected forge read: {other:?}"),
        };
        answer_forge_read(domain, env, call, Ok(answer));
    }
    panic!("scripted comparison did not finish in its read bound");
}

#[test]
fn copy_changes_reuses_the_counts_walk_for_its_diff() {
    let (mut domain, env, task) = changes_chat(&copy_limits(IMMEDIATE), None);
    ask_changes_query(
        &mut domain,
        &env,
        crate::ForgeRead::CopyChanges {
            task,
            query: crate::CopyChangesQuery { since: crate::CopySince::Base, path: None, diff: false },
        },
    );
    let (reads, counts) = scripted_changes(&mut domain, &env, HEAD, true);

    ask_changes(&mut domain, &env, task, crate::CopySince::Base);
    let (kept_reads, diff) = scripted_changes(&mut domain, &env, HEAD, true);
    assert_eq!(reads, (ROOT_READS, ADDED_SIDE_READS));
    assert_eq!(kept_reads, (0, ADDED_SIDE_READS));
    assert!(counts.diff.is_empty());
    assert_eq!(diff.files, counts.files);
    assert_eq!(diff.diff.as_ref(), ADDED_DIFF);
}

fn empty_changes_at(domain: &mut Domain, env: &Env<RootLimits>, task: u64, head: [u8; 32]) -> (u32, u32) {
    // Replace the recorded head without exercising how a worker's save settles.
    let mut record = domain.forge.copy(task).expect("the chat's copy").clone();
    record.copy_head = head;
    restore_forge(domain, &crate::translate::environment_forge(env), forge::Stored::Copy(Box::new(record)));
    ask_changes(domain, env, task, crate::CopySince::Base);
    scripted_changes(domain, env, head, false).0
}

#[test]
fn copy_changes_walks_again_after_the_copy_head_moves() {
    const MOVED: [u8; 32] = [7; 32];
    let (mut domain, env, task) = begin_changes_walk(&copy_limits(IMMEDIATE), crate::CopySince::Base, None);
    let (first, _) = scripted_changes(&mut domain, &env, HEAD, false);
    let moved = empty_changes_at(&mut domain, &env, task, MOVED);
    assert_eq!(first, (ROOT_READS, 0));
    assert_eq!(moved, (ROOT_READS, 0));
}

#[test]
fn copy_changes_drops_the_walk_used_longest_ago() {
    const KEPT: u8 = 16;
    const FIRST: u8 = 20;
    const SECOND: u8 = FIRST + 1;
    const EXTRA: u8 = FIRST + KEPT;
    let (mut domain, env, task) = changes_chat(&copy_limits(IMMEDIATE), None);
    for byte in FIRST..EXTRA {
        assert_eq!(empty_changes_at(&mut domain, &env, task, [byte; 32]), (ROOT_READS, 0));
    }
    assert_eq!(empty_changes_at(&mut domain, &env, task, [FIRST; 32]), (0, 0));
    assert_eq!(empty_changes_at(&mut domain, &env, task, [EXTRA; 32]), (ROOT_READS, 0));
    assert_eq!(empty_changes_at(&mut domain, &env, task, [FIRST; 32]), (0, 0));
    assert_eq!(empty_changes_at(&mut domain, &env, task, [SECOND; 32]), (ROOT_READS, 0));
}

#[test]
fn copy_changes_rewalks_after_a_tree_read_fails() {
    use skein_forge::api::Error;

    let (mut domain, env, task) = begin_changes_walk(&copy_limits(IMMEDIATE), crate::CopySince::Base, None);
    let call = changes_tree(&mut domain, &env, BASE);
    answer_empty_page(&mut domain, &env, call);
    let call = changes_tree(&mut domain, &env, HEAD);
    answer_forge_read(&mut domain, &env, call, Err(Error::Forbidden));
    let output = changes_output(&mut domain, &env);
    let crate::Request::Party(crate::PartyRequest::Deliver(Delivery::ForgeRead {
        reply: READ_REPLY,
        answer: crate::ForgeReadAnswer::CopyChanges(Err(_)),
    })) = output
    else {
        panic!("expected a refusal for the failed walk, got {output:?}");
    };

    ask_changes(&mut domain, &env, task, crate::CopySince::Base);
    assert_eq!(scripted_changes(&mut domain, &env, HEAD, false).0, (ROOT_READS, 0));
}

fn full_changes_walk() -> (Domain, Env<RootLimits>, Token, Token) {
    const TWO_CALLS: u32 = 2; // The first page and a competing read take both slots.
    let mut limits = copy_limits(IMMEDIATE);
    limits.forge.client.calls = TWO_CALLS;
    limits.forge.client.pending = TWO_CALLS;
    let (mut domain, env, _) = begin_changes_walk(&limits, crate::CopySince::Base, None);
    let first = changes_tree(&mut domain, &env, BASE);
    let competing = competing_read(&mut domain, &env);
    (domain, env, first, competing)
}

fn finish_full_changes_walk(domain: &mut Domain, env: &Env<RootLimits>, first: Token) {
    answer_empty_page(domain, env, first);
    let (reads, changes) = remaining_changes(domain, env, HEAD, true, BASE_PAGE_READS);
    assert_eq!(reads, (ROOT_READS, ADDED_SIDE_READS));
    assert_eq!(changes.diff.as_ref(), ADDED_DIFF);
}

#[test]
fn copy_changes_keeps_its_place_in_a_full_forge_client() {
    let (mut domain, env, first, competing) = full_changes_walk();
    finish_full_changes_walk(&mut domain, &env, first);
    answer_forge_read(&mut domain, &env, competing, Err(skein_forge::api::Error::Forbidden));
}

#[test]
fn copy_changes_keeps_its_place_ahead_of_the_read_line() {
    use skein_forge::api::{Op, Read};

    const WAITING_GOAL: u64 = 12;
    const TAKING: u64 = 21;
    const GOAL_BRANCH: &[u8] = b"temper/1/g12";
    let (mut domain, env, first, competing) = full_changes_walk();
    let repository = owned_repository(1).provider;
    let resource = forge::Name {
        forge: repository.forge,
        repository: repository.repository,
        what: forge::routing::branch_what(GOAL_BRANCH, env.limits.forge.name_bytes).unwrap(),
    };
    let mut out = Queue::uncapped();
    forge::step(
        &mut domain.forge,
        &crate::translate::environment_forge(&env),
        forge::Event::Hold { entry: TAKING, task: WAITING_GOAL, resource, from: None },
        &mut out,
    );
    let mut joined = false;
    for request in &out {
        if let forge::Request::FullTableFact { words } = request
            && words.starts_with(b"task 12's goal branch making waits for the forge's read admission")
        {
            joined = true;
            break;
        }
    }
    assert!(joined, "the branch read joined the line");

    finish_full_changes_walk(&mut domain, &env, first);
    let request = changes_output(&mut domain, &env);
    let crate::Request::Forge { op, .. } = request else { panic!("the line takes the place when the walk ends") };
    assert_eq!(op, Op::Read(Read::Branch { branch: GOAL_BRANCH.into() }));
    answer_forge_read(&mut domain, &env, competing, Err(skein_forge::api::Error::Forbidden));
}

fn keep_during_changes(domain: &mut Domain, env: &Env<RootLimits>, watches: Box<[skein_forge_client::Watch]>) {
    const KEEPER: Token = Token::new(701);
    forge_event(
        domain,
        &crate::translate::environment_forge(env),
        forge::Event::Client(skein_forge_client::Event::Keep { owner: KEEPER, watches }),
    );
}

#[test]
fn copy_changes_rewalks_after_a_tree_read_is_busy() {
    use skein_forge_client::{Resource, Watch, What};

    const RATE: u32 = 4; // One call before the reserve, then a two-page rewalk once no poll is due.
    const RESERVE: u32 = RATE - 1;
    let mut limits = copy_limits(IMMEDIATE);
    limits.forge.client.rate = RATE;
    limits.forge.client.reserve = RESERVE;
    let (mut domain, env, task) = begin_changes_walk(&limits, crate::CopySince::Base, None);
    let first = changes_tree(&mut domain, &env, BASE);
    let resource = Resource { repository: owned_repository(1).provider, what: What::Branch(b"kept".as_slice().into()) };
    keep_during_changes(&mut domain, &env, Box::new([Watch { resource, participating: false }]));
    answer_empty_page(&mut domain, &env, first);
    assert_changes_busy(&mut domain, &env);

    keep_during_changes(&mut domain, &env, Box::new([]));
    ask_changes(&mut domain, &env, task, crate::CopySince::Base);
    assert_eq!(scripted_changes(&mut domain, &env, HEAD, false).0, (ROOT_READS, 0));
}

#[test]
fn copy_changes_under_way_waits_for_the_forge_budget() {
    const ONE_CALL: u32 = 1; // Each root page uses one window.
    let mut limits = copy_limits(IMMEDIATE);
    limits.forge.client.rate = ONE_CALL;
    limits.forge.client.reserve = 0;
    let (mut domain, mut env, _) = begin_changes_walk(&limits, crate::CopySince::Base, None);
    let first = changes_tree(&mut domain, &env, BASE);
    answer_empty_page(&mut domain, &env, first);

    let mut out = Queue::uncapped();
    crate::try_step(&mut domain, &env, crate::Event::Resume).unwrap();
    crate::try_step(&mut domain, &env, crate::Event::Resume).unwrap();
    crate::release(&mut domain, &env, &mut out);
    assert!(out.is_empty(), "the next page waits without sending or answering: {out:?}");

    env.now = env.now.saturating_add(limits.forge.client.window);
    crate::fire(&mut domain, &env);
    assert_eq!(remaining_changes(&mut domain, &env, HEAD, false, BASE_PAGE_READS).0, (ROOT_READS, 0));
}

fn handed_file_read(task: u64) -> crate::ForgeRead {
    const NUMBER: u64 = 7;
    const FROM: u32 = 32;
    crate::ForgeRead::HandedFile { task, number: NUMBER, from: FROM }
}

#[test]
fn handed_file_reads_refuse_as_task_show_does() {
    for (role, scope) in
        [(None, ApplicationScope::Deployment), (Some(Role::Observer), ApplicationScope::Project(PROJECT + 1))]
    {
        let (mut domain, env, holder, _) = paired(role, IMMEDIATE);
        let refusal = read_forge(&mut domain, &env, READ_SIGN_IN, scope, handed_file_read(holder));
        assert_eq!(
            refusal,
            Delivery::Read {
                reply: READ_REPLY,
                answer: jig_domain_core::reads::Answer::None(jig_domain_core::reads::Why::Unknown)
            }
        );
    }
}

#[test]
fn a_visible_task_with_no_handed_file_answers_unknown() {
    let (mut domain, env, holder, _) = paired(Some(Role::Observer), IMMEDIATE);
    let reply =
        read_forge(&mut domain, &env, READ_SIGN_IN, ApplicationScope::Project(PROJECT), handed_file_read(holder));
    assert_eq!(
        reply,
        Delivery::ForgeRead {
            reply: READ_REPLY,
            answer: crate::ForgeReadAnswer::HandedFile(crate::HandedFileResult::Unknown)
        }
    );
}

/// Keep file 1 of the holder, of which two files were handed: it has two pieces, the second 9 bytes, as a restart
/// keeps it, and file 2 is long dropped.
fn keep_two_piece_file(domain: &mut Domain, env: &Env<RootLimits>, holder: u64) {
    let forge_env = crate::translate::environment_forge(env);
    let mut copy = domain.forge.copy(holder).expect("the holder's copy").clone();
    copy.handed_files = 2;
    restore_forge(domain, &forge_env, forge::Stored::Copy(Box::new(copy)));
    restore_forge(
        domain,
        &forge_env,
        forge::Stored::HandedFile(forge::HandedFileRecord {
            task: holder,
            number: 1,
            name: b"a.bin".as_slice().into(),
            size: PIECE.saturating_add(9),
            sha256: [8; 32],
            attempt: 1,
            at: 0,
            received: PIECE.saturating_add(9),
        }),
    );
}

const PIECE: u32 = forge::HANDED_PIECE_BYTES;

fn piece_bytes(index: u32) -> Box<[u8]> {
    let length = if index == 0 { PIECE } else { 9 };
    let mut bytes = List::with_capacity(length);
    for _ in 0..length {
        bytes.push(0xc3_u8.saturating_add(u8::try_from(index).expect("two pieces"))).expect("room for the piece");
    }
    bytes.into_boxed()
}

fn piece_read(domain: &mut Domain, env: &Env<RootLimits>, holder: u64, reply: skein_lib::ReplyTo, from: u32) {
    let query = crate::ForgeRead::HandedFile { task: holder, number: 1, from };
    let scope = ApplicationScope::Project(PROJECT);
    crate::try_step(
        domain,
        env,
        crate::Event::Party(crate::PartyInput::ForgeRead { reply, sign_in: READ_SIGN_IN, scope, query }),
    )
    .unwrap();
}

/// Release what the domain has to say, acknowledging its commits, until it says nothing more: its piece loads
/// and deliveries.
#[expect(clippy::wildcard_enum_match_arm, reason = "the fixture acknowledges commits and keeps the rest")]
fn settle_reads(domain: &mut Domain, env: &Env<RootLimits>) -> Box<[crate::Request]> {
    let mut said = List::with_capacity(8);
    let mut out = Queue::uncapped();
    for _ in 0_u32..32 {
        crate::release(domain, env, &mut out);
        while let Some(request) = out.pop() {
            match request {
                crate::Request::Store(crate::StoreRequest::Commit { number, .. }) => {
                    crate::try_step(domain, env, crate::Event::Store(crate::StoreInput::Committed { number, fill: 0 }))
                        .unwrap();
                }
                crate::Request::ToChild(released) => {
                    crate::try_step(domain, env, crate::Event::Released(released)).unwrap();
                }
                other => said.push(other).expect("room for what is said"),
            }
        }
    }
    said.into_boxed()
}

fn piece_reply(number: u32) -> skein_lib::ReplyTo {
    skein_lib::ReplyTo::new(Token::new(u64::from(number).saturating_add(900)))
}

#[test]
fn a_handed_file_piece_read_needs_a_free_piece_load_slot_and_answers_once_loaded() {
    // A page of piece bytes fits the load bounds, as the stock limits have it.
    let mut limits = copy_limits(IMMEDIATE);
    limits.loads.bytes = limits.loads.bytes.max(PIECE * 4);
    limits.loads.reply_bytes = limits.loads.reply_bytes.max(PIECE * 4);
    limits.loads.transcript_bytes = limits.loads.transcript_bytes.max(PIECE * 4);
    limits.loads.read_bytes = limits.loads.read_bytes.max(u64::from(PIECE) * 8);
    let root = root_with_config(copy_roles(resume_fixture::config(7)), limits);
    let (mut domain, env, holder, _) = paired_in(root, Some(Role::Observer), IMMEDIATE, None);
    keep_two_piece_file(&mut domain, &env, holder);
    let slots = env.limits.loads.loads;
    let mut loading = List::with_capacity(slots);
    // Each read of a stored piece takes a slot until its rows arrive.
    for number in 0..slots {
        let index = number % 2;
        piece_read(&mut domain, &env, holder, piece_reply(number), index * PIECE);
        let said = settle_reads(&mut domain, &env);
        let [crate::Request::Store(crate::StoreRequest::Load { owner, range, .. })] = said.as_ref() else {
            panic!("the read waits on its piece load: {said:?}")
        };
        assert_eq!(*range, crate::Range::HandedPiece { task: holder, number: 1, index });
        loading.push((*owner, index)).expect("room");
    }
    // Every slot is taken: the next read is told to come back.
    piece_read(&mut domain, &env, holder, piece_reply(slots), 0);
    let busy = Delivery::Read {
        reply: piece_reply(slots),
        answer: jig_domain_core::reads::Answer::None(jig_domain_core::reads::Why::Busy),
    };
    assert_eq!(*settle_reads(&mut domain, &env), [read_delivery(busy)]);
    // The loaded pieces answer their readers, each from its offset's piece.
    for (number, (owner, index)) in loading.as_slice().iter().enumerate() {
        let bytes = piece_bytes(*index);
        let row = forge::Stored::HandedPiece {
            task: holder,
            number: 1,
            index: *index,
            piece: forge::ChatFilePiece { bytes: bytes.clone() },
        };
        let rows = Box::new([Record::Forge { row: Box::new(row) }]);
        crate::try_step(
            &mut domain,
            &env,
            crate::Event::Store(crate::StoreInput::Loaded { owner: *owner, rows, next: None }),
        )
        .unwrap();
        let expected = Delivery::ForgeRead {
            reply: piece_reply(u32::try_from(number).expect("a few slots")),
            answer: crate::ForgeReadAnswer::HandedFile(crate::HandedFileResult::Piece(crate::HandedFilePiece {
                name: b"a.bin".as_slice().into(),
                size: PIECE.saturating_add(9),
                sha256: [8; 32],
                from: index.saturating_mul(PIECE),
                bytes,
            })),
        };
        assert_eq!(*settle_reads(&mut domain, &env), [read_delivery(expected)]);
        domain.reclaim();
    }
    // A slot is free again.
    piece_read(&mut domain, &env, holder, piece_reply(slots), 0);
    let said = settle_reads(&mut domain, &env);
    let [crate::Request::Store(crate::StoreRequest::Load { .. })] = said.as_ref() else {
        panic!("a freed slot loads the piece: {said:?}")
    };
}

#[test]
fn a_handed_file_read_answers_from_what_the_chat_kept_and_was_numbered() {
    use crate::HandedFileResult::{Dropped, Piece, Unknown};
    let (mut domain, env, holder, _) = paired(Some(Role::Observer), IMMEDIATE);
    keep_two_piece_file(&mut domain, &env, holder);
    let size = PIECE.saturating_add(9);
    let read = |number, from| crate::ForgeRead::HandedFile { task: holder, number, from };
    let end = Piece(crate::HandedFilePiece {
        name: b"a.bin".as_slice().into(),
        size,
        sha256: [8; 32],
        from: size,
        bytes: Box::new([]),
    });
    let rows: [(&str, crate::ForgeRead, crate::HandedFileResult); 5] = [
        ("the end of a kept file is an empty piece", read(1, size), end),
        ("past the end of a kept file is unknown", read(1, size.saturating_add(1)), Unknown),
        ("a number the chat was given and lost is dropped", read(2, 0), Dropped),
        ("a number the chat was never given is unknown", read(3, 0), Unknown),
        ("number zero is unknown", read(0, 0), Unknown),
    ];
    for (what, query, expected) in rows {
        let reply = read_forge(&mut domain, &env, READ_SIGN_IN, ApplicationScope::Project(PROJECT), query);
        let answer = crate::ForgeReadAnswer::HandedFile(expected);
        assert_eq!(reply, Delivery::ForgeRead { reply: READ_REPLY, answer }, "{what}");
    }
}

#[test]
fn a_copy_read_lists_the_files_its_chat_handed_and_kept() {
    let (mut domain, env, holder, _) = paired(Some(Role::Observer), IMMEDIATE);
    let query = crate::ForgeRead::Copy { task: holder };
    let scope = ApplicationScope::Project(PROJECT);
    let reply = read_forge(&mut domain, &env, READ_SIGN_IN, scope, query.clone());
    let Delivery::ForgeRead { answer: crate::ForgeReadAnswer::Copy(Some(copy)), .. } = reply else {
        panic!("an observer reads the copy: {reply:?}")
    };
    assert!(copy.handed_files.is_empty(), "nothing handed yet");
    keep_two_piece_file(&mut domain, &env, holder);
    let reply = read_forge(&mut domain, &env, READ_SIGN_IN, scope, query);
    let Delivery::ForgeRead { answer: crate::ForgeReadAnswer::Copy(Some(copy)), .. } = reply else {
        panic!("an observer reads the copy: {reply:?}")
    };
    let line = forge::HandedFileLine {
        number: 1,
        name: b"a.bin".as_slice().into(),
        size: PIECE.saturating_add(9),
        sha256: [8; 32],
        run: 1,
        at: Wall::from_nanos(0),
    };
    assert_eq!(copy.handed_files.as_ref(), [line]);
}
