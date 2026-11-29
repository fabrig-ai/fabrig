use super::*;
use jig_domain_contract::recipes as r;
use jig_domain_people::{ApplicationScope, Role};
use jig_domain_tasks as tasks;
use temper_engine_domain_ways::{RECIPE_CHANGE, RECIPE_OFFERS};

const PAIR: &[u8] = b"pair";
const LAND: &[u8] = b"a-landing-recipe";
const HEAD: [u8; 32] = [4; 32];
const BASE: [u8; 32] = [5; 32];
const IDLE: &[u8] = b"Idle: release it to keep it";
const CHANGE_TEXT: &[u8] = b"into = 'base'\nquestions = 'none'\nhanded = true\ngates = []\nrules = []\n";
const IMMEDIATE: &[u8] = b"landing = { ci = false, up_to_date = false, approvals = [] }";
const REPAIR: &[u8] = b"2 checks failed: the holder repairs it";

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
            read_forge(&mut domain, &env, READ_SIGN_IN, scope, query.clone())
        else {
            panic!("an observer can read the copy of a task in their project");
        };
        let n = skein_lib::Decimal::of(holder);
        assert_eq!(copy.branch, skein_lib::bytes::concat(&[b"temper/", n.as_bytes(), b"/p", n.as_bytes()]));
        assert_eq!((copy.head, copy.base), (HEAD, BASE));
        assert_eq!(copy.conflicts.as_ref(), &[Box::from(b"src/button.rs".as_slice())]);
        assert_eq!(copy.saved, Some(forge::CopySaveView { at: env.wall, outcome: forge::CopySaveOutcome::Failed }));
        assert_eq!(copy.offer.unwrap().waits.as_deref(), Some(waits));
        assert_eq!(copy.change.unwrap(), forge::CopyChangeView { task: change, state: b"landing".as_slice().into() });
        assert_eq!(copy.state, forge::CopyState::AsksYou);
        assert_eq!(copy.asks.len(), 2);
        for (ask, (task, words)) in copy.asks.iter().zip([(holder, IDLE), (change, REPAIR)]) {
            assert_eq!((ask.task, ask.revision, ask.words.as_ref()), (task, domain.tasks().task(task).unwrap().revisions.hold, words));
        }

        for (task, sign_in, scope) in [
            (change, READ_SIGN_IN, scope), // An ordinary task, even one that has a hold.
            (holder, READ_SIGN_IN, ApplicationScope::Project(PROJECT + 1)),
            (holder, READ_SIGN_IN + 1, scope),
        ] {
            assert_eq!(
                read_forge(&mut domain, &env, sign_in, scope, crate::ForgeRead::Copy { task }),
                Delivery::ForgeRead { reply: READ_REPLY, answer: crate::ForgeReadAnswer::Copy(None) },
            );
        }
    }
    let (mut domain, env, holder, _) = paired(None, IMMEDIATE);
    assert_eq!(
        read_forge(
            &mut domain,
            &env,
            READ_SIGN_IN,
            ApplicationScope::Deployment,
            crate::ForgeRead::Copy { task: holder }
        ),
        Delivery::ForgeRead { reply: READ_REPLY, answer: crate::ForgeReadAnswer::Copy(None) },
    );
}

fn paired(role: Option<Role>, text: &[u8]) -> (Domain, Env<RootLimits>, u64, u64) {
    let text = skein_lib::bytes::concat(&[CHANGE_TEXT, text]);
    assert!(temper_protocol_temper_dir::read_change(&text).is_ok(), "resolved change text fixture");
    let mut limits = resume_fixture::limits();
    limits.tasks.spec_bytes = limits.tasks.spec_bytes.max(u32::try_from(text.len()).unwrap());
    let (mut domain, env) = ready_reader(
        root_with_limits(limits),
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
            &mut domain.engine.core_mut().tasks,
            &env.with(env.limits.tasks),
            tasks::Event::HoldFrom {
                task,
                why,
                source: Box::new(tasks::HoldSource::Account { connector: 1, entry: None, words: words.into() }),
            },
            &mut Queue::uncapped(),
        );
    }
    let mut repository = owned_repository(1);
    repository.project = PROJECT;
    let tag = forge::tag(repository.provider.forge, repository.provider.repository);
    let mut row = forge::CopyRecord::new(holder, tag, BASE);
    row.copy_head = HEAD;
    row.saved = Some(forge::CopySave { at: env.wall, outcome: forge::CopyLanding::Failed });
    row.next_offer = 3;
    row.offer = Some(forge::CopyOffer {
        number: 2,
        commit: HEAD,
        base: BASE,
        finish: forge::FinishHook::Same,
        title: b"A checked offer".as_slice().into(),
        body: Box::new([]),
        repairs: None,
        state: forge::CopyOfferState::Standing,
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
    let task = crate::fresh(&mut domain.engine.core_mut().counters, Family::Task).unwrap();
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
    for event in [
        tasks::Event::Restored,
        tasks::Event::OpenPeriod { reply_to: READ_REPLY, project: PROJECT, period: 1, budget: 100 },
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: READ_REPLY,
            creator: tasks::Party::Deployment { project: PROJECT },
            batch: Box::new([tasks::New {
                recipe: Some(PAIR.into()),
                recipes: Some(Box::new(recipes)),
                symbols: Box::new([]),
                charter: None,
                charter_scope: tasks::CharterScope::Project,
                number: task,
                project: PROJECT,
                label: 0,
                flags: tasks::Flags::PLAIN,
                executor: tasks::Executor::Agent { charter: 1 },
                llm: None,
                spec: tasks::Spec {
                    job: None,
                    asks: false,
                    words: Box::new([]),
                    parameters: Box::new([]),
                    inputs: Box::new([]),
                },
                contract: template.contract,
                deadline: tasks::Deadline::Named,
                authority: held_assignment().run.authority,
                numbers: tasks::Numbers { budget: 1, spent: 0, spent_below: 0, reserved: 0 },
                funder: tasks::Funder::Period { project: PROJECT, period: 1 },
                dependencies: Box::new([]),
                holdings: Box::new([]),
                wake: tasks::WakePolicy::DEFAULT,
                recurring: None,
                tracked: None,
            }]),
        },
    ] {
        tasks::step(&mut domain.engine.core_mut().tasks, &env.with(env.limits.tasks), event, &mut Queue::uncapped());
    }
    assert!(domain.tasks().task(task).is_some(), "copy holder fixture starts");
    task
}
