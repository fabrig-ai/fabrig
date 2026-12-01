use super::*;
use crate::tests::projection_settled::{funded_task, start_task};
use jig_domain_contract::recipes as r;
use jig_domain_core::test_access;
use jig_domain_people::{ApplicationScope, Role};
use jig_domain_tasks as tasks;
use temper_engine_domain_ways::{RECIPE_CHANGE, RECIPE_OFFERS};

const PAIR: &[u8] = b"pair";
const LAND: &[u8] = b"a-landing-recipe";
const HEAD: [u8; 32] = [4; 32];
const BASE: [u8; 32] = [5; 32];
const DOCUMENTS: [u8; 32] = [6; 32];
const IDLE: &[u8] = b"Idle: release it to keep it";
const CHANGE_TEXT: &[u8] = b"into = 'base'\nquestions = 'none'\nhanded = true\ngates = []\nrules = []\n";
const IMMEDIATE: &[u8] = b"landing = { ci = false, up_to_date = false, approvals = [] }";
const REPAIR: &[u8] = b"2 checks failed: the holder repairs it";
const NO_COPY: Delivery = Delivery::ForgeRead { reply: READ_REPLY, answer: crate::ForgeReadAnswer::Copy(None) };

#[test]
fn a_copy_read_joins_the_named_landing_recipe_and_both_current_holds_for_project_readers() {
    for (text, waits) in [
        (IMMEDIATE, b"lands at once".as_slice()),
        (
            b"landing = { ci = true, up_to_date = true, approvals = [{ role = 1, people = 2 }, { role = 2, people = 3 }] }",
            b"lands after CI, once up to date, after 2 approvals, after 3 approvals",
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
        assert_eq!((offer.prompt.as_deref(), offer.documents), (Some(waits), Some(DOCUMENTS)));
        assert_eq!(copy.change.expect("copy has a linked change"), forge::CopyChangeView { task: change, state: b"landing".as_slice().into() });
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
        paired_in(root_with_config(copy_roles(config), limits), Some(Role::Observer), IMMEDIATE);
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
    paired_in(root_with_config(copy_roles(resume_fixture::config(7)), copy_limits(text)), role, text)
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

fn paired_in(root: (Domain, Env<RootLimits>), role: Option<Role>, text: &[u8]) -> (Domain, Env<RootLimits>, u64, u64) {
    let text = skein_lib::bytes::concat(&[CHANGE_TEXT, text]);
    assert!(temper_protocol_temper_dir::read_change(&text).is_ok(), "resolved change text fixture");
    let (mut domain, env) = ready_reader(
        root,
        role,
        PROJECT,
        jig_domain_people::IdentityKey { provider: 0, subject: b"copy reader".as_slice().into() },
    );
    let holder = make_pair(&mut domain, &env, &text);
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
    row.saved = Some(forge::CopySave { at: env.wall, outcome: forge::CopyLanding::Failed });
    row.next_offer = 3;
    row.offer = Some(forge::CopyOffer {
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
        way: None,
        revision: 0,
        recipe: Box::new([]),
        spend: None,
        prompt: Box::new([]),
        hook: None,
        recipe_digest: None,
    });
    row.change = Some(forge::CopyChange { task: change, offer: 1, landed: false, onto: None, commit: Some(BASE) });
    row.conflicts = Box::new([b"src/button.rs".as_slice().into()]);
    domain.forge.restore_begin(env.wall);
    let forge_env = crate::translate::environment_forge(&env);
    for record in [forge::Stored::Repository(repository), forge::Stored::Copy(Box::new(row))] {
        forge::step(&mut domain.forge, &forge_env, forge::Event::Restore { record }, &mut Queue::uncapped());
    }
    (domain, env, holder, change)
}

fn make_pair(domain: &mut Domain, env: &Env<RootLimits>, text: &[u8]) -> u64 {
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
        parameters: Box::new([tasks::Parameter::Bytes { name: key, value: value.into() }]),
    };
    let recipes = r::Recipes {
        name: PAIR.into(),
        source: b"fixture".as_slice().into(),
        revision: 1,
        parameters: Box::new([]),
        recipes: Box::new([
            recipe(PAIR, RECIPE_OFFERS, LAND),
            recipe(b"land", RECIPE_CHANGE, &skein_lib::bytes::concat(&[CHANGE_TEXT, IMMEDIATE])), // The copy's recipe, not this default-looking name, decides.
            recipe(LAND, RECIPE_CHANGE, text),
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
