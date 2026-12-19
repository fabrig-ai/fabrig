//! A person's trial through the root, without a project or a real host: what a restart and a worker's stop do to it.
//! The trial's states, waits and keys are `temper-engine-domain-trials`' and the root's `route/trials.rs`' unit tests;
//! what a person sees of one is the kit's stories.

use jig_domain_accounts as accounts;
use jig_domain_core as core;
use jig_domain_host as host;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, ReplyTo, Token};
use temper_engine_domain::{self as engine, Delivery};
use temper_engine_domain_trials as trials;
use temper_engine_domain_world::{direct::Driver, protocol, store::Store, walking};

fn config() -> engine::Config {
    let mut config = walking::config(106);
    config.core.seed_projects = Box::new([]);
    config.core.workers_in_process = true;
    config.core.owners[0].project = people::DEPLOYMENT;
    let mut trial = walking::charter();
    trial.number = 10;
    trial.policy.inspect = false;
    trial.policy.modify = false;
    trial.policy.shell = false;
    trial.policy.agents = false;
    trial.policy.tools = tasks::Tools(0);
    config.core.settings.models = Box::new([trial.policy.model.clone()]);
    config.core.defaults.charters = Box::new([walking::charter(), trial]);
    config.core.defaults.providers = jig_test_profile::fixtures::provider_references(&config.core.settings);
    config
}

fn driver() -> Driver {
    let config = config();
    let mut limits = walking::limits();
    limits.tasks.charters = 2;
    limits.people.sign_in_lifetime = Duration::from_secs(180);
    limits.people.requests = 8;
    limits.accounts.accounts = 4;
    limits.accounts.holder_accounts = 3;
    limits.authority.accounts = 4;
    limits.accounts.credentials = 4;
    limits.fleet.grants = 8;
    let mut driver = Driver::cold(Store::new(), config, &limits);
    driver.broken("trial restart cancels live tasks and drops rows; these stories check that projection explicitly");
    driver.period_sent = true;
    driver.settle();
    driver.sign_in();
    driver.settle();
    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(95)),
                sign_in: driver.session(),
                key: [95; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::AccountChange {
                holder: people::AccountHolder::Own,
                change: people::AccountChange::AddKey { provider: 1, join: None, digest: [8; 32] },
            },
        )),
        carrying: Some(jig_domain_core::Carrying::Key(core::Carried { number: 1_u64 << 63, digest: [8; 32] })),
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    driver.hello(Token::new(7));
    driver.settle();
    driver
}

fn account(driver: &Driver) -> u32 {
    driver
        .store
        .rows
        .values()
        .find_map(|row| {
            if let engine::Record::Core(core::Record::Accounts(accounts::Stored::Account {
                number,
                holder: accounts::Holder::Party(_),
                ..
            })) = row
            {
                Some(*number)
            } else {
                None
            }
        })
        .expect("the person's fake key account")
}

fn ask(driver: &mut Driver, account: u32, again: bool, key: u8) {
    driver.send(engine::Event::Party(engine::PartyInput::Application {
        scope: people::ApplicationScope::Own,
        reply_to: ReplyTo::new(Token::new(u64::from(key))),
        sign_in: driver.session(),
        key: [key; 16],
        digest: [key; 32],
        carried: None,
        request: engine::Application::Try { account, again },
    }));
    driver.pump();
    acknowledge(driver);
}

const CHANNEL: Token = Token::new(7);

const WATCHER: Token = Token::new(401);

fn watch(driver: &mut Driver, watcher: Token, sign_in: u64) {
    driver.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher,
        sign_in,
        subject: core::documents::Watched::Application {
            scope: people::ApplicationScope::Own,
            connector: 0,
            subject: Token::new(engine::TRIALS_SUBJECT),
        },
        window: core::documents::Window { rows: 64, after: None },
    }));
    driver.settle();
}

fn rows(driver: &Driver) -> &[engine::TrialRow] {
    driver
        .delivered
        .iter()
        .rev()
        .find_map(
            |delivery| {
                if let Delivery::Trials { watcher: WATCHER, rows } = delivery { Some(rows.as_ref()) } else { None }
            },
        )
        .expect("the family's own trials document")
}

fn row(driver: &Driver) -> &engine::TrialRow {
    let rows = rows(driver);
    assert_eq!(rows.len(), 1);
    &rows[0]
}

fn watched() -> (Driver, engine::Assignment) {
    let mut driver = driver();
    let session = driver.session();
    watch(&mut driver, WATCHER, session);
    assert_eq!(rows(&driver), []);
    let account = account(&driver);
    driver.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: WATCHER }));
    ask(&mut driver, account, false, 96);
    assert_eq!(row(&driver).state, trials::State::Running);
    let assignment = driver.last_assignment();
    (driver, assignment)
}

fn acknowledge(driver: &mut Driver) {
    for _ in 0..4 {
        let before = driver.delivered.len();
        driver.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: WATCHER }));
        driver.pump();
        if driver.delivered.len() == before {
            return;
        }
    }
    panic!("the trials watch drained its coalesced updates");
}

fn claims(driver: &Driver) -> usize {
    driver.delivered.iter().filter(|delivery| matches!(delivery, Delivery::Assigned { .. })).count()
}

fn tasks_made(driver: &Driver) -> usize {
    driver
        .store
        .rows
        .values()
        .filter(|record| {
            matches!(
                record,
                engine::Record::Core(core::Record::Tasks(tasks::Stored::Live(_) | tasks::Stored::Ended(_)))
            )
        })
        .count()
}

#[test]
fn a_suspended_trial_is_not_a_failed_run_and_can_answer_after_its_worker_returns() {
    let (mut driver, run) = watched();
    acknowledge(&mut driver);
    driver.send(protocol::up(CHANNEL, host::LinkUp::Draining, engine::Parts::none()));
    driver.send(protocol::shutdown(CHANNEL, run.task, run.attempt, 0));
    driver.pump();
    acknowledge(&mut driver);
    assert_eq!(row(&driver).state, trials::State::Running, "a worker stop is not a trial failure");
    assert!(driver.task(run.task).expect("suspended trial stays live").suspension().is_some());
    assert_eq!(driver.task(run.task).expect("trial stays live").tries(), tasks::Tries::NONE);
    let returned = Token::new(8);
    driver.send(protocol::lost(CHANNEL));
    driver.send(protocol::hello(returned, Box::new([])));
    driver.pump();
    let retry = driver.last_assignment();
    assert_eq!(retry.task, run.task);
    assert!(retry.attempt > run.attempt);
    driver.send(protocol::turn(returned, retry.task, retry.attempt, 1, 1, None, b"Word"));
    driver.pump();
    acknowledge(&mut driver);
    assert!(matches!(row(&driver).state, trials::State::Answered { .. }));
    driver.answer(returned, retry.task, retry.attempt, 1, tasks::End::Refused, engine::Parts::none());
    driver.settle();
}

fn restart(driver: &mut Driver) {
    driver.reopen(config());
    driver.hello(CHANNEL);
    driver.settle();
    driver.sign_in();
    driver.settle();
    let session = driver.session();
    watch(driver, WATCHER, session);
}

#[test]
fn a_restart_cancels_it_and_claims_no_run() {
    let (mut driver, run) = watched();
    // In-process workers die with the engine; startup settles their attempt before Open.
    assert!(driver.task(run.task).is_some());
    restart(&mut driver);
    assert_eq!(rows(&driver), []);
    assert_eq!(claims(&driver), 0, "cancel sits after Open and before any due task can claim");
    assert!(driver.task(run.task).is_none());
}

#[test]
fn a_restart_starts_nothing() {
    let (mut driver, run) = watched();
    driver.answer(
        CHANNEL,
        run.task,
        run.attempt,
        1,
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: b"Word".as_slice().into() },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    driver.settle();
    assert!(driver.task(run.task).is_none());
    acknowledge(&mut driver);
    assert_eq!(row(&driver).state, trials::State::Answered { seconds: 1 });
    let before = tasks_made(&driver);
    restart(&mut driver);
    assert_eq!(rows(&driver), []);
    assert_eq!(claims(&driver), 0);
    assert_eq!(tasks_made(&driver), before);
    let account = account(&driver);
    ask(&mut driver, account, false, 96);
    assert!(
        driver
            .delivered
            .iter()
            .rev()
            .find_map(|delivery| {
                if let Delivery::Application { outcome, .. } = delivery { Some(outcome) } else { None }
            })
            .unwrap()
            .is_none(),
        "the cold root has no volatile outcome for the retained key"
    );
    assert_eq!(claims(&driver), 0);
    assert_eq!(tasks_made(&driver), before);
}
