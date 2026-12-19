//! Omitted choices follow current accounts; a successful claim keeps its provider.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "stories build fixtures and inspect child decisions"
)]
use super::run_choice::{account, granted, host_with_endpoints, inventory, login, placement_fleet};
use crate::tests::*;
use jig_domain_link::{Bounds, EndpointBound, Hello, Hosting, LoginState, Phase, SourceName};

const TASK: u64 = 1;
const HOST: Token = Token::new(7);
const OPENAI: u32 = 1;
const CLAUDE: u32 = 2;
const THIRD: u32 = 3;
const PROGRAM_ENDPOINT: u32 = 17;
const NAMES: [&[u8]; 4] = [b"openai-first", b"openai-second", b"anthropic", b"third"];
const FUNDER: tasks::Funder = tasks::Funder::Period { project: 1, period: 1 };
const EMPTY: RunWait = RunWait::Account { account: None, source: None, why: accounts::WaitWhy::Empty };

pub(super) fn fixture(named: bool) -> (Core, Limits) {
    fixture_with_models(named, tasks::Models::ALL, true)
}
fn fixture_with_models(named: bool, allowed: tasks::Models, resolve: bool) -> (Core, Limits) {
    let mut configuration = config(41);
    let models: Vec<_> = NAMES
        .iter()
        .enumerate()
        .map(|(at, name)| {
            let mut model = scripted_model();
            model.name = (*name).into();
            model.provider = match at {
                0 | 1 => OPENAI,
                2 => CLAUDE,
                3 => THIRD,
                _ => unreachable!("fixture models"),
            };
            if at == 2 {
                model.program = Some(b"claude_code".as_slice().into());
                model.endpoint = PROGRAM_ENDPOINT;
            }
            model
        })
        .collect();
    configuration.settings.models = models.clone().into();
    configuration.defaults.charters[0].policy.model = models[0].clone();
    configuration.defaults.charters[0].policy.alternatives = models[1..].into();
    configuration.settings.llm_providers.providers =
        [(OPENAI, &NAMES[..2]), (CLAUDE, &NAMES[2..3]), (THIRD, &NAMES[3..])]
            .into_iter()
            .map(|(number, names)| accounts::Provider {
                list: None,
                number,
                name: names[0].into(),
                signed_in_plan: false,
                manage_usage: None,
                offers: accounts::Offers {
                    sign_in: false,
                    key: number != CLAUDE,
                    programs: if number == CLAUDE {
                        Box::new([b"claude_code".as_slice().into()])
                    } else {
                        Box::new([])
                    },
                },
            })
            .collect();
    let (mut core, limits) = placed_fixture(configuration);
    let mut row = new_row(&core, TASK, FUNDER, None);
    row.authority.models = allowed;
    if named {
        row.llm = Some(named_choice());
    }
    let batch = [row];
    if resolve {
        core.resolve_llm(&limits, &batch, &[]).unwrap();
    }
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), batch.into());
    host_with_endpoints(&mut core, &limits, HOST, &NAMES, Box::new([]), Box::new([PROGRAM_ENDPOINT]));
    (core, limits)
}

pub(super) fn placed_fixture(configuration: Config) -> (Core, Limits) {
    let (base, mut limits) = tree_core();
    limits.fleet.workers = 2;
    limits.accounts.accounts = 4;
    limits.accounts.holder_accounts = 4;
    limits.accounts.credentials = 3;
    limits.run_bytes = 4096;
    let mut core = seeded_core(configuration, &limits).unwrap();
    core.people = base.people;
    send_task(&mut core, &limits, tasks::Event::Check);
    send_task(&mut core, &limits, tasks::Event::Restored);
    send_task(
        &mut core,
        &limits,
        tasks::Event::OpenPeriod { reply_to: ReplyTo::new(HOST), project: 1, period: 1, budget: 1000 },
    );
    core.fleet = placement_fleet(&core, &limits);
    (core, limits)
}

fn named_choice() -> tasks::LlmChoice {
    tasks::LlmChoice {
        later: None,
        account: None,
        main: Some(tasks::ModelEffort { model: 0, effort: Some(0), speed: None }),
        subagents: Some(Box::new([])),
    }
}
pub(super) fn key(core: &mut Core, limits: &Limits, provider: u32) {
    account(core, limits, accounts::Event::Want);
    let mut out = Queue::uncapped();
    accounts::step(
        &mut core.accounts,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.accounts },
        accounts::Event::Change {
            request: HOST,
            holder: accounts::Holder::Deployment,
            change: accounts::Change::AddKey { provider, join: None, carried: u64::from(provider) },
        },
        &mut out,
    );
    let source = out
        .iter()
        .find_map(|request| {
            if let accounts::Request::Signing(accounts::Signing::Keep { source, .. }) = request {
                Some(*source)
            } else {
                None
            }
        })
        .expect("key accepted for keeping");
    granted(core, limits, source);
}
struct LoginAccount {
    number: u32,
    source: u32,
}
fn claude(core: &mut Core, limits: &Limits, state: LoginState) -> LoginAccount {
    account(core, limits, accounts::Event::Want);
    let mut out = Queue::uncapped();
    let source = accounts::programs::declare(
        &mut core.accounts,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.accounts },
        accounts::Holder::Party(1),
        CLAUDE,
        None,
        b"claude-login".as_slice().into(),
        &mut out,
    )
    .unwrap();
    let number = core.accounts.source(source).unwrap().account;
    let mut out = Queue::uncapped();
    fleet::step(
        &mut core.fleet,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet },
        fleet::Event::Sources { sources: Box::new([SourceName::new(b"claude-login").unwrap()]) },
        &mut out,
    );
    inventory(core, limits, HOST, Box::new([login(b"claude-login", state)]));
    LoginAccount { number, source }
}
fn claim(core: &mut Core, limits: &Limits) {
    let choice = core.run_choice(TASK).unwrap();
    send_task(core, limits, tasks::Event::Prepare { reply_to: ReplyTo::new(HOST), task: TASK });
    send_task(
        core,
        limits,
        tasks::Event::Claim {
            sources: None,
            fresh: None,
            session_end: None,
            offered: jig_domain_tasks::Reasons::ALL,
            reasons: jig_domain_tasks::Reasons::FIRST,
            reply_to: ReplyTo::new(HOST),
            task: TASK,
            attempt: 1,
            resumed: false,
            budget: 1,
            account: Some(choice.accounts[0].account),
            writes: Box::new([]),
        },
    );
}
fn document(core: &Core, limits: &Limits) -> Task {
    task_from_row(core, limits, 1, core.tasks.task(TASK).unwrap(), Wall::EPOCH).unwrap()
}

/// Keep each key account at its place in its holder's order, usable, as a restart restores them.
fn ranked(core: &mut Core, limits: &Limits, rows: &[(u32, u32, u32)]) {
    core.accounts = accounts::Domain::new(&limits.accounts, core.settings.configured().llm_providers.clone());
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.accounts };
    let mut out = Queue::uncapped();
    for &(number, source, place) in rows {
        for record in [
            accounts::Stored::Account {
                number,
                provider: OPENAI,
                holder: accounts::Holder::Deployment,
                place,
                uses: None,
                subject: Box::new([]),
                display: Box::new([]),
                list: None,
            },
            accounts::Stored::Source {
                account: number,
                number: source,
                place: 0,
                kind: accounts::Kind::Key,
                name: Box::new([]),
                held: None,
            },
        ] {
            accounts::step(&mut core.accounts, &env, accounts::Event::Restore { record }, &mut out);
        }
    }
    account(core, limits, accounts::Event::Want);
    for &(_, source, _) in rows {
        granted(core, limits, source);
    }
}

#[test]
fn the_first_ranked_account_is_the_next_runs_and_a_kept_account_stays_the_claimers() {
    const OLD: (u32, u32) = (10, 11);
    const NEW: (u32, u32) = (20, 21);
    let chosen = |core: &Core| core.run_choice(TASK).unwrap().accounts[0].account;
    let (mut core, limits) = fixture(false);
    // The older account is ranked first, as it is when nothing moved it.
    ranked(&mut core, &limits, &[(OLD.0, OLD.1, 0), (NEW.0, NEW.1, 1)]);
    assert_eq!(chosen(&core), OLD.0);
    claim(&mut core, &limits);
    assert_eq!(core.tasks.task(TASK).unwrap().kept_account(), Some(OLD.0));
    // The newer account moves to the first place: the claimer keeps its own, and the next task is given the newer.
    ranked(&mut core, &limits, &[(OLD.0, OLD.1, 1), (NEW.0, NEW.1, 0)]);
    assert_eq!(chosen(&core), OLD.0, "the kept account is the claimer's, whatever the order now");
    assert_eq!(core.tasks.task(TASK).unwrap().kept_account(), Some(OLD.0));
    let (mut next, limits) = fixture(false);
    ranked(&mut next, &limits, &[(OLD.0, OLD.1, 1), (NEW.0, NEW.1, 0)]);
    assert_eq!(chosen(&next), NEW.0, "a task not yet claimed takes the first ranked");
}

#[test]
fn only_a_claude_login_runs_without_recording_a_choice() {
    let (mut core, limits) = fixture(false);
    claude(&mut core, &limits, LoginState::Usable);
    let choice = core.run_choice(TASK).unwrap();
    assert_eq!(choice.policy.model.name.as_ref(), NAMES[2]);
    assert!(choice.policy.alternatives.is_empty(), "no other provider binds yet");
    assert_eq!(core.tasks.task(TASK).unwrap().llm(), None);
    claim(&mut core, &limits);
    key(&mut core, &limits, OPENAI);
    key(&mut core, &limits, THIRD);
    // A claimed provider remains main; the other providers bind in charter order.
    assert_eq!(
        core.run_choice(TASK).unwrap().policy.alternatives.iter().map(|model| model.name.as_ref()).collect::<Vec<_>>(),
        [NAMES[0], NAMES[1], NAMES[3]]
    );
}

#[test]
fn only_an_openai_key_takes_the_first_charter_model() {
    let (mut core, limits) = fixture(false);
    key(&mut core, &limits, OPENAI);
    assert_eq!(core.run_choice(TASK).unwrap().policy.model.name.as_ref(), NAMES[0]);
    assert_eq!(core.tasks.task(TASK).unwrap().llm(), None);
}

#[test]
#[expect(clippy::disallowed_macros, reason = "ordinary unit-test rows build account records")]
fn lists_narrow_only_unclaimed_implicit_choices_and_their_previews() {
    use fixtures::list_record;
    const OWN: u32 = 20;
    const SOURCE: u32 = 21;
    const SECOND: u32 = 30;
    const SECOND_SOURCE: u32 = 31;
    // The two OpenAI models are catalogue settings 1 and 2, bits 0 and 1.
    const FIRST: u64 = 0b01;
    const NEXT: u64 = 0b10;
    for (label, named, kept, records, limited, expected, preview) in [
        ("no list", false, false, vec![(OWN, SOURCE, None)], None, Ok((0, OWN)), Some(0)),
        (
            "first name missing",
            false,
            false,
            vec![(OWN, SOURCE, Some(list_record(NEXT, true, None)))],
            None,
            Ok((1, OWN)),
            Some(1),
        ),
        (
            "failed read retains names",
            false,
            false,
            vec![(OWN, SOURCE, Some(list_record(NEXT, true, Some(accounts::ReadFailure::Deadline))))],
            None,
            Ok((1, OWN)),
            Some(1),
        ),
        (
            "only failures use stock",
            false,
            false,
            vec![(OWN, SOURCE, Some(list_record(0, false, Some(accounts::ReadFailure::Unreachable))))],
            None,
            Ok((0, OWN)),
            Some(0),
        ),
        (
            "no allowed model",
            false,
            false,
            vec![(OWN, SOURCE, Some(list_record(0, true, None)))],
            None,
            Err(EMPTY),
            None,
        ),
        (
            "skip a disallowing account for the same model",
            false,
            false,
            vec![
                (OWN, SOURCE, Some(list_record(NEXT, true, None))),
                (SECOND, SECOND_SOURCE, Some(list_record(FIRST, true, None))),
            ],
            None,
            Ok((0, SECOND)),
            Some(0),
        ),
        (
            "only an unusable account allows the first model",
            false,
            false,
            vec![
                (OWN, SOURCE, Some(list_record(FIRST, true, None))),
                (SECOND, SECOND_SOURCE, Some(list_record(NEXT, true, None))),
            ],
            Some(SOURCE),
            Ok((1, SECOND)),
            Some(1),
        ),
        (
            "explicit choice survives a lost name",
            true,
            false,
            vec![(OWN, SOURCE, Some(list_record(NEXT, true, None)))],
            None,
            Ok((0, OWN)),
            Some(1),
        ),
        (
            "kept account survives a lost name",
            false,
            true,
            vec![(OWN, SOURCE, Some(list_record(NEXT, true, None)))],
            None,
            Ok((0, OWN)),
            Some(1),
        ),
    ] {
        let (mut core, limits) = fixture(named);
        if kept {
            fixtures::listed_accounts(&mut core, &limits, OPENAI, &[(OWN, SOURCE, None)]);
            claim(&mut core, &limits);
        }
        fixtures::listed_accounts(&mut core, &limits, OPENAI, &records);
        if let Some(source) = limited {
            account(&mut core, &limits, accounts::Event::Limited { account: source, reset: None });
        }
        assert_eq!(
            core.run_choice(TASK).map(|choice| {
                (
                    NAMES.iter().position(|name| *name == choice.policy.model.name.as_ref()).unwrap(),
                    choice.accounts[0].account,
                )
            }),
            expected,
            "{label}"
        );
        let offer = core.offer(tasks::Payer::Project(1), 1, tasks::Models::ALL);
        assert_eq!(
            core.preview_llm(Some(1), core.settings.current().newest(), tasks::Models::ALL, offer.as_slice(), None)
                .map(|choice| choice.main.unwrap().model),
            preview,
            "{label}: a template without a choice previews current availability"
        );
        if !named && !kept {
            assert_eq!(
                document(&core, &limits).llm.map(|choice| choice.first.main.model),
                preview,
                "{label}: task and preview agree"
            );
        }
    }
}

#[test]
fn a_claimed_login_stays_main_when_an_earlier_provider_arrives() {
    let (mut core, limits) = fixture(false);
    let login = claude(&mut core, &limits, LoginState::Usable);
    claim(&mut core, &limits);
    key(&mut core, &limits, OPENAI);
    assert_eq!(core.run_choice(TASK).unwrap().policy.model.name.as_ref(), NAMES[2]);
    assert_eq!(core.tasks.task(TASK).unwrap().kept_account(), Some(login.number));
}

#[test]
fn an_empty_wait_uses_a_login_added_later() {
    let (mut core, limits) = fixture(false);
    assert_eq!(core.run_choice(TASK), Err(EMPTY));
    claude(&mut core, &limits, LoginState::Usable);
    assert_eq!(core.run_choice(TASK).unwrap().policy.model.name.as_ref(), NAMES[2]);
}

#[test]
fn a_named_task_waits_for_its_provider() {
    let (mut core, limits) = fixture(true);
    claude(&mut core, &limits, LoginState::Usable);
    assert_eq!(core.run_choice(TASK), Err(EMPTY));
    key(&mut core, &limits, THIRD);
    assert_eq!(core.run_choice(TASK), Err(EMPTY));
    assert_eq!(core.tasks.task(TASK).unwrap().llm().cloned(), Some(named_choice()));
    let shown = document(&core, &limits).llm.unwrap();
    assert_eq!(shown.first.main.model, named_choice().main.unwrap().model);
    assert_eq!(shown.first.main.effort.unwrap().as_bytes(), b"low");
}

#[test]
fn a_removed_or_ineligible_kept_account_chooses_again() {
    for remove in [true, false] {
        let (mut core, limits) = fixture(false);
        let login = claude(&mut core, &limits, LoginState::Usable);
        claim(&mut core, &limits);
        key(&mut core, &limits, OPENAI);
        let change = if remove {
            accounts::Change::Remove { account: login.number }
        } else {
            accounts::Change::SetUses { account: login.number, uses: Some(Box::new([])) }
        };
        account(
            &mut core,
            &limits,
            accounts::Event::Change { request: HOST, holder: accounts::Holder::Party(1), change },
        );
        assert_eq!(core.run_choice(TASK).unwrap().policy.model.name.as_ref(), NAMES[0]);
    }
}

#[test]
fn a_limited_kept_account_waits_for_its_own_provider() {
    let (mut core, limits) = fixture(false);
    let login = claude(&mut core, &limits, LoginState::Usable);
    claim(&mut core, &limits);
    key(&mut core, &limits, OPENAI);
    account(&mut core, &limits, accounts::Event::Limited { account: login.source, reset: None });
    assert_eq!(
        core.run_choice(TASK),
        Err(RunWait::Account {
            account: Some(login.number),
            source: Some(login.source),
            why: accounts::WaitWhy::Source(accounts::State::Limited { until: None }),
        })
    );
}

#[test]
fn an_unsigned_login_wait_names_its_account_and_source() {
    let (mut core, limits) = fixture(false);
    let login = claude(&mut core, &limits, LoginState::NotSignedIn);
    assert_eq!(
        core.run_choice(TASK),
        Err(RunWait::Account { account: Some(login.number), source: Some(login.source), why: accounts::WaitWhy::Host })
    );
    assert_eq!(
        document(&core, &limits).run_wait,
        Some(TaskRunWait::Account { account: Some(login.number), source: Some(login.source), why: TaskWaitWhy::Host })
    );
}

#[test]
fn no_connected_host_waits_for_a_host() {
    let (mut core, limits) = fixture(false);
    claude(&mut core, &limits, LoginState::Usable);
    core.fleet = placement_fleet(&core, &limits);
    assert_eq!(core.run_choice(TASK), Err(RunWait::Host));
}

#[test]
fn a_busy_login_host_is_a_host_wait() {
    const BUSY: Token = Token::new(9);
    const SPARE: Token = Token::new(11);
    let (mut core, limits) = fixture(false);
    claude(&mut core, &limits, LoginState::Usable);
    core.fleet = placement_fleet(&core, &limits);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.fleet };
    let mut out = Queue::uncapped();
    fleet::step(
        &mut core.fleet,
        &env,
        fleet::Event::Sources { sources: Box::new([SourceName::new(b"claude-login").unwrap()]) },
        &mut out,
    );
    fleet::step(
        &mut core.fleet,
        &env,
        fleet::Event::Hello {
            worker: 0,
            channel: HOST,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                bounds: Bounds {
                    program_endpoints: Box::new([PROGRAM_ENDPOINT]),
                    endpoints: NAMES
                        .iter()
                        .filter_map(|name| {
                            core.settings.configured().models.iter().find(|model| model.name.as_ref() == *name)
                        })
                        .map(|model| EndpointBound { endpoint: model.endpoint, window: 8192, output: 1024 })
                        .collect(),
                    ..fixtures::bounds()
                },
                stop_bound: Duration::ZERO,
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([Hosting { run: BUSY, attempt: BUSY, phase: Phase::Active }]),
            },
        },
        &mut out,
    );
    fleet::step(
        &mut core.fleet,
        &env,
        fleet::Event::Adopt {
            kept_part: 0,
            job: None,
            kept_output: 0,
            worker: None,
            reply_to: ReplyTo::new(HOST),
            run: BUSY,
            attempt: BUSY,
            kept: 0,
            kind: fleet::HostKind::Worker,
            worked: false,
            holds: Box::new([]),
            grants: Box::new([]),
        },
        &mut out,
    );
    inventory(&mut core, &limits, HOST, Box::new([login(b"claude-login", LoginState::Usable)]));
    // A free host lacks the login, but the host holding it will have room again.
    host_with_endpoints(
        &mut core,
        &limits,
        SPARE,
        &NAMES,
        Box::new([login(b"claude-login", LoginState::NotSignedIn)]),
        Box::new([PROGRAM_ENDPOINT]),
    );
    assert_eq!(core.run_choice(TASK), Err(RunWait::Host));
}

#[test]
fn an_unnamed_document_shows_the_current_run_choice() {
    let (mut core, limits) = fixture(false);
    claude(&mut core, &limits, LoginState::Usable);
    let policy = core.run_choice(TASK).unwrap().policy;
    let shown = document(&core, &limits).llm.unwrap().first;
    assert_eq!(shown.main.model, 2);
    assert_eq!(Some(shown.main.effort.unwrap().as_bytes()), policy.model.effort.as_deref());
    assert_eq!(shown.subagents.iter().map(|model| model.model).collect::<Vec<_>>(), [0, 1, 3]);
}

#[test]
fn create_and_amend_refuse_an_authority_with_no_charter_model() {
    let (mut core, limits) = fixture_with_models(false, tasks::Models::ALL, false);
    let mut row = new_row(&core, 2, FUNDER, None);
    row.authority.models = tasks::Models::NONE;
    assert_eq!(
        core.resolve_llm(&limits, &[row], &[]),
        Err(tasks::Problem::new(Some(2), tasks::Refusal::Llm { model: 0, why: tasks::LlmFault::Authority }))
    );
    let mut authority = core.tasks.task(TASK).unwrap().authority.clone();
    authority.models = tasks::Models::NONE;
    let mut out = Queue::uncapped();
    tasks::step(
        &mut core.tasks,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.tasks },
        tasks::Event::Amend {
            reads_project: false,
            reply_to: ReplyTo::new(HOST),
            by: tasks::Party::Person(1),
            places: Box::new([]),
            operation: tasks::Amend {
                funder: None,
                task: TASK,
                message: 1,
                stop_run: false,
                amendment: Box::new(tasks::Amendment {
                    authority: Some(authority),
                    ..fixtures::unchanged(b"narrow models")
                }),
            },
        },
        &mut out,
    );
    let refusal = out.iter().find_map(|request| {
        if let tasks::Request::Refused { problem, .. } = request { Some(problem.why) } else { None }
    });
    assert_eq!(refusal, Some(tasks::Refusal::Llm { model: 0, why: tasks::LlmFault::Authority }));
}

#[test]
fn a_move_requires_an_authorized_model_and_counts_incompatibility() {
    // This unnamed task can use Claude only; a prospective charter has only OpenAI.
    let (mut core, limits) = fixture_with_models(false, tasks::Models::Named(1 << 2), false);
    let mut charter = core.charter(1).unwrap().clone();
    let settings = core.settings.configured();
    let held = charters::one_models(&charter, 1, settings);
    charter.policy.alternatives = charter.policy.alternatives[..1].into();
    let newest = charters::one_models(&charter, 2, settings);
    let catalogue = charters::catalogue(settings);
    assert_eq!(core.tasks.incompatible_charters(core::slice::from_ref(&newest), 1), (Box::<[u64]>::from([TASK]), 0));
    send_task(&mut core, &limits, tasks::Event::Charters { newest: 2, charters: Box::new([held, newest]), catalogue });
    assert!(!core.tasks.may_move(TASK));
    send_task(&mut core, &limits, tasks::Event::MoveToNewest { from: None });
    assert_eq!(core.tasks.task(TASK).unwrap().settings.task, 1);
}

/// Disjoint orders, with the first order's model at catalogue index 0.
pub(super) fn with_later(core: &Core, main: usize) -> Charter {
    let mut charter = core.charter(1).unwrap().clone();
    let rows = &core.settings.configured().models;
    charter.policy.resume = false;
    charter.policy.alternatives = Box::default();
    charter.policy.later = Some(Box::new(charters::CharterLater {
        model: rows[main].clone(),
        alternatives: Box::default(),
        subagents: None,
    }));
    charter
}

pub(super) fn install_charter(core: &mut Core, limits: &Limits, charter: Charter) {
    let settings = core.settings.configured();
    let models = charters::one_models(&charter, 1, settings);
    let catalogue = charters::catalogue(settings);
    *core.settings.current_mut().test_charter_mut(1) = charter;
    send_task(core, limits, tasks::Event::Charters { newest: 1, charters: Box::new([models]), catalogue });
}

#[test]
fn creation_and_amendment_name_the_first_model_of_the_denied_phase() {
    let (mut core, limits) = fixture(false);
    let charter = with_later(&core, 1);
    install_charter(&mut core, &limits, charter);
    let mut row = new_row(&core, 2, FUNDER, None);
    let only_first = tasks::Models::Named(1);
    row.authority.models = only_first;
    let denied = tasks::Refusal::Llm { model: 1, why: tasks::LlmFault::Authority };
    assert_eq!(core.resolve_llm(&limits, &[row], &[]), Err(tasks::Problem::new(Some(2), denied)));

    let mut authority = core.tasks.task(TASK).unwrap().authority.clone();
    authority.models = only_first;
    let mut out = Queue::uncapped();
    tasks::step(
        &mut core.tasks,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.tasks },
        tasks::Event::Amend {
            reads_project: false,
            reply_to: ReplyTo::new(HOST),
            by: tasks::Party::Person(1),
            places: Box::default(),
            operation: tasks::Amend {
                funder: None,
                task: TASK,
                message: 1,
                stop_run: false,
                amendment: Box::new(tasks::Amendment {
                    authority: Some(authority),
                    ..fixtures::unchanged(b"first only")
                }),
            },
        },
        &mut out,
    );
    let refusal = out.iter().find_map(|request| {
        if let tasks::Request::Refused { problem, .. } = request { Some(problem.why) } else { None }
    });
    assert_eq!(refusal, Some(denied));
}

#[test]
fn a_move_checks_the_new_charters_later_order() {
    let (mut core, limits) = fixture_with_models(false, tasks::Models::Named(1), true);
    let settings = core.settings.configured();
    let held = charters::one_models(core.charter(1).unwrap(), 1, settings);
    let newest = charters::one_models(&with_later(&core, 1), 2, settings);
    let catalogue = charters::catalogue(settings);
    assert_eq!(core.tasks.incompatible_charters(core::slice::from_ref(&newest), 1), (Box::<[u64]>::from([TASK]), 0));
    send_task(&mut core, &limits, tasks::Event::Charters { newest: 2, charters: Box::new([held, newest]), catalogue });
    send_task(&mut core, &limits, tasks::Event::MoveToNewest { from: None });
    assert_eq!(core.tasks.task(TASK).unwrap().settings.task, 1);
}
