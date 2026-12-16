//! A task's next run and document follow its activation (jig/docs/design/domain/tasks/README.md, 3).
#![expect(clippy::disallowed_methods, reason = "the fixture inspects provider and document selections")]
use super::first_usable::{fixture, install_charter, key, placed_fixture, with_later};
use super::run_choice::{account, granted, host};
use crate::tests::*;
use tasks::{LlmChoice, LlmLater, ModelEffort, Reasons};

const CHARTER: u32 = 1;
const GOAL: u64 = 1;
const PROJECT: u32 = 1;
const MAKER: tasks::Party = tasks::Party::Person(1);
const HOST: Token = Token::new(7);
const OPUS: &[u8] = b"opus";
const ASTRA: &[u8] = b"astra";
const CLAUDE_PROVIDER: u32 = 2;
const OPENAI_PROVIDER: u32 = 1;
const CLAUDE: u32 = 0;
const OPENAI: u32 = 1;
const CLAUDE_SOURCE: u32 = 1;
const OPENAI_SOURCE: u32 = 2;
const OPUS_MODEL: u8 = 0;
const ASTRA_MODEL: u8 = 1;
const HIGH: u8 = 0;
const XHIGH: u8 = 1;
const FUNDER: tasks::Funder = tasks::Funder::Period { project: PROJECT, period: 1 };

enum LaterOrder {
    Both,
    OpusOnly,
    Absent,
}

fn goal_fixture(later: LaterOrder) -> (Core, Limits) {
    let mut config = config(41);
    let mut opus = scripted_model();
    opus.name = OPUS.into();
    opus.provider = CLAUDE_PROVIDER;
    opus.efforts = Box::new([b"high".as_slice().into(), b"xhigh".as_slice().into()]);
    let astra = Model { name: ASTRA.into(), provider: OPENAI_PROVIDER, ..opus.clone() };
    config.settings.models = Box::new([opus.clone(), astra.clone()]);
    let mut openai = config.settings.llm_providers.providers[0].clone();
    openai.offers.key = true;
    let claude = accounts::Provider { name: b"claude".as_slice().into(), number: CLAUDE_PROVIDER, ..openai.clone() };
    config.settings.llm_providers.providers = Box::new([openai, claude]);
    let policy = &mut config.defaults.charters[0].policy;
    policy.resume = false;
    policy.model = Model { effort: Some(b"xhigh".as_slice().into()), ..opus.clone() };
    policy.alternatives = Box::new([Model { effort: Some(b"xhigh".as_slice().into()), ..astra.clone() }]);
    policy.later = match later {
        LaterOrder::Absent => None,
        LaterOrder::Both | LaterOrder::OpusOnly => Some(Box::new(charters::CharterLater {
            model: Model { effort: Some(b"high".as_slice().into()), ..opus },
            alternatives: if let LaterOrder::Both = later {
                Box::new([Model { effort: Some(b"high".as_slice().into()), ..astra }])
            } else {
                Box::new([])
            },
            subagents: None,
        })),
    };
    let (mut core, limits) = placed_fixture(config);
    host(&mut core, &limits, HOST, &[OPUS, ASTRA]);
    (core, limits)
}

fn goal_accounts(core: &mut Core, limits: &Limits) {
    restore_key_account(core, limits, CLAUDE, CLAUDE_SOURCE, CLAUDE_PROVIDER);
    restore_key_account(core, limits, OPENAI, OPENAI_SOURCE, OPENAI_PROVIDER);
    account(core, limits, accounts::Event::Want);
    granted(core, limits, CLAUDE_SOURCE);
    granted(core, limits, OPENAI_SOURCE);
}

fn gave(main: Option<ModelEffort>, subagents: Option<Box<[ModelEffort]>>, later: Option<LlmLater>) -> LlmChoice {
    LlmChoice { account: None, main, subagents, later }
}

fn held_to(account: u32) -> LlmChoice {
    LlmChoice { account: Some(account), ..gave(None, None, None) }
}

fn pick(model: u8, effort: u8) -> ModelEffort {
    ModelEffort { model, effort: Some(effort), speed: None }
}

fn goal_task(core: &mut Core, limits: &Limits, choice: LlmChoice) {
    let mut new = new_row(core, GOAL, FUNDER, None);
    new.llm = Some(choice);
    fixtures::make_batch(core, limits, MAKER, Box::new([new]));
}

fn first() -> LlmChoice {
    LlmChoice {
        account: Some(0),
        main: Some(ModelEffort { model: 0, effort: Some(1), speed: None }),
        subagents: Some(Box::new([])),
        later: None,
    }
}

fn later() -> LlmChoice {
    LlmChoice {
        later: Some(LlmLater {
            main: Some(ModelEffort { model: 0, effort: Some(0), speed: None }),
            subagents: Some(Box::new([ModelEffort { model: 0, effort: Some(1), speed: None }])),
        }),
        ..first()
    }
}

#[test]
fn next_run_and_document_take_later_after_the_first_activation() {
    for (name, given, reasons, resumes, main, subagent, shows_later) in [
        ("first", later(), Reasons::FIRST, false, b"high".as_slice(), None, true),
        ("later", later(), Reasons::EMPTY, false, b"low".as_slice(), Some(b"high".as_slice()), false),
        ("without later", first(), Reasons::EMPTY, false, b"high".as_slice(), None, false),
        ("now resuming", later(), Reasons::EMPTY, true, b"high".as_slice(), None, false),
    ] {
        let (mut core, limits) = tree_core();
        core.settings.current_mut().test_charter_mut(1).policy.resume = false;
        let settings = core.settings.configured();
        let charter = charters::one_models(core.charter(1).unwrap(), 1, settings);
        let catalogue = charters::catalogue(settings);
        send_task(&mut core, &limits, tasks::Event::Charters { newest: 1, charters: Box::new([charter]), catalogue });
        let mut new = new_row(&core, 1, tasks::Funder::Period { project: 1, period: 1 }, None);
        new.llm = Some(given);
        fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([new]));
        let mut row = core.tasks.task(1).unwrap().clone();
        let ledger = *core.tasks.funding(row.funder).unwrap();
        row.run_mut().unwrap().reasons = reasons;

        let mut current = core.settings.configured().models[0].clone();
        current.efforts = Box::new([b"low".as_slice().into()]);
        core.settings.configured_mut().models[0] = current;
        // Keep the bound row and its projected charter; only today's catalogue lacks high.
        fixtures::restore(&mut core, &limits, Box::new([row]));
        send_task(&mut core, &limits, tasks::Event::Restore { record: tasks::Stored::Ledger(ledger) });
        send_task(&mut core, &limits, tasks::Event::Check);
        send_task(&mut core, &limits, tasks::Event::Restored);
        core.settings.current_mut().test_charter_mut(1).policy.resume = resumes;
        let row = core.tasks.task(1).unwrap();
        let selected = core.chosen_policy(1);
        assert_eq!(selected.model.effort.as_deref(), Some(main), "{name}: provider main");
        assert_eq!(
            selected.alternatives.first().and_then(|item| item.effort.as_deref()),
            subagent,
            "{name}: provider subagent"
        );
        let shown = core.document_llm(row).unwrap();
        assert_eq!(shown.account, Some(0), "{name}: creator preference");
        assert_eq!(shown.first.main.effort.unwrap().as_bytes(), main, "{name}: document");
        assert_eq!(
            shown.first.subagents.first().and_then(|item| item.effort).as_ref().map(skein_lib::Name::as_bytes),
            subagent
        );
        assert_eq!(shown.later.is_some(), shows_later, "{name}: document later");
        if let Some(later) = shown.later {
            assert_eq!(later.subagents[0].effort.unwrap().as_bytes(), b"high");
        }
    }
}

#[test]
fn a_default_document_shows_the_available_charter_phases() {
    for (name, reason, later_main, expected_main, expected_agents, expected_later) in [
        ("first", Reasons::FIRST, 1, Some(0), &[0, 1][..], Some((1, 0))),
        ("later", Reasons::EMPTY, 1, Some(1), &[0][..], None),
        ("later has no account", Reasons::FIRST, 2, Some(0), &[0, 1][..], None),
        ("next phase has no account", Reasons::EMPTY, 2, None, &[][..], None),
    ] {
        let (mut core, limits) = fixture(false);
        let mut charter = with_later(&core, later_main);
        let rows = &core.settings.configured().models;
        let mut subagent = rows[0].clone();
        subagent.effort = Some(b"high".as_slice().into());
        charter.policy.subagents = Some(Box::new([subagent, rows[1].clone()]));
        charter.policy.later.as_mut().unwrap().subagents = Some(Box::new([rows[0].clone()]));
        install_charter(&mut core, &limits, charter);
        key(&mut core, &limits, 1);
        let mut row = core.tasks.task(1).unwrap().clone();
        row.run_mut().unwrap().reasons = reason;
        let shown = core.document_llm(&row);
        assert_eq!(shown.as_ref().map(|shown| shown.first.main.model), expected_main, "{name}");
        if let Some(shown) = shown {
            assert_eq!(shown.first.main.effort.unwrap().as_bytes(), b"low", "{name}");
            assert_eq!(
                shown.first.subagents.iter().map(|model| model.model).collect::<Box<[_]>>().as_ref(),
                expected_agents,
                "{name}"
            );
            let agent_effort: &[u8] = if reason == Reasons::FIRST { b"high" } else { b"low" };
            assert_eq!(shown.first.subagents[0].effort.unwrap().as_bytes(), agent_effort, "{name}");
            assert_eq!(shown.later.map(|later| (later.main.model, later.subagents[0].model)), expected_later, "{name}");
        }
    }
}

fn at_later_wake(core: &mut Core, limits: &Limits, task: u64) {
    let mut row = core.tasks.task(task).unwrap().clone();
    let ledger = *core.tasks.funding(row.funder).unwrap();
    row.run_mut().unwrap().reasons = Reasons::EMPTY;
    fixtures::restore(core, limits, Box::new([row]));
    send_task(core, limits, tasks::Event::Restore { record: tasks::Stored::Ledger(ledger) });
    send_task(core, limits, tasks::Event::Check);
    send_task(core, limits, tasks::Event::Restored);
}

#[test]
fn a_named_account_holds_the_main_of_each_phase() {
    for (number, main, subagent) in [(OPENAI, ASTRA, OPUS), (CLAUDE, OPUS, ASTRA)] {
        let (mut core, limits) = goal_fixture(LaterOrder::Both);
        goal_accounts(&mut core, &limits);
        goal_task(&mut core, &limits, held_to(number));
        for (is_later, effort) in [(false, b"xhigh".as_slice()), (true, b"high".as_slice())] {
            if is_later {
                at_later_wake(&mut core, &limits, GOAL);
            }
            let run = core.run_choice(GOAL).unwrap();
            assert_eq!(run.accounts.first().unwrap().account, number);
            assert_eq!(run.policy.model.name.as_ref(), main);
            assert_eq!(run.policy.model.effort.as_deref(), Some(effort));
            let alternatives =
                run.policy.alternatives.iter().map(|model| (model.name.as_ref(), model.effort.as_deref()));
            assert_eq!(alternatives.collect::<Box<[_]>>().as_ref(), &[(subagent, Some(effort))]);
        }
    }
}

#[test]
fn a_phase_without_the_pinned_provider_waits_for_it() {
    use crate::documents::{TaskRunWait, TaskWaitWhy};
    let (mut core, limits) = goal_fixture(LaterOrder::OpusOnly);
    goal_accounts(&mut core, &limits);
    goal_task(&mut core, &limits, held_to(OPENAI));
    let row = core.tasks.task(GOAL).unwrap();
    assert!(core.document_llm(row).unwrap().later.is_none());
    at_later_wake(&mut core, &limits, GOAL);
    let why = tasks::AccountWhy::Provider;
    assert_eq!(core.run_choice(GOAL), Err(RunWait::InvalidAccount { account: OPENAI, why }));
    let document = task_from_row(&core, &limits, 1, core.tasks.task(GOAL).unwrap(), Wall::EPOCH).unwrap();
    assert_eq!(
        document.run_wait,
        Some(TaskRunWait::Account { account: Some(OPENAI), source: None, why: TaskWaitWhy::Invalid(why) })
    );
    assert!(document.llm.is_none());
}

#[test]
fn admission_checks_uses_and_only_the_named_main_provider() {
    let (mut core, limits) = goal_fixture(LaterOrder::Both);
    goal_accounts(&mut core, &limits);
    goal_task(&mut core, &limits, held_to(CLAUDE));
    for (named, model, why) in [
        (CLAUDE, None, None),
        (OPENAI, None, None),
        (OPENAI, Some(pick(OPUS_MODEL, XHIGH)), Some(tasks::AccountWhy::Provider)),
        (OPENAI, Some(pick(ASTRA_MODEL, XHIGH)), None),
    ] {
        check_account_admission(&core, named, model, why);
    }
    account(
        &mut core,
        &limits,
        accounts::Event::Change {
            request: HOST,
            holder: accounts::Holder::Deployment,
            change: accounts::Change::SetUses { account: OPENAI, uses: Some(Box::new([])) },
        },
    );
    check_account_admission(&core, OPENAI, None, Some(tasks::AccountWhy::Uses));
}

fn check_account_admission(core: &Core, number: u32, main: Option<ModelEffort>, why: Option<tasks::AccountWhy>) {
    let choice = LlmChoice { main, ..held_to(number) };
    let mut new = new_row(core, GOAL, FUNDER, None);
    new.llm = Some(choice.clone());
    let mut amend = fixtures::unchanged(b"hold to this account");
    amend.llm = Some(choice);
    let refusal = why.map(|why| tasks::Refusal::Account { account: number, why });
    assert_eq!(core.batch_accounts(&[new]).err(), refusal.map(|why| tasks::Problem::new(Some(GOAL), why)));
    assert_eq!(core.amendment_account(GOAL, &amend, None), refusal.map_or(Ok(()), Err));
}

#[test]
fn a_choice_only_later_is_shown_before_the_later_run() {
    let (mut core, limits) = goal_fixture(LaterOrder::Absent);
    goal_accounts(&mut core, &limits);
    let later = LlmLater { main: Some(pick(ASTRA_MODEL, HIGH)), subagents: None };
    goal_task(&mut core, &limits, gave(None, None, Some(later)));
    let shown = core.document_llm(core.tasks.task(GOAL).unwrap()).unwrap();
    assert_eq!(shown_members(&shown.first), (OPUS_MODEL, ASTRA_MODEL));
    let later = shown.later.unwrap();
    assert_eq!(shown_members(&later), (ASTRA_MODEL, OPUS_MODEL));
    assert!(!later.charter_main);
    assert!(later.charter_subagents);
    at_later_wake(&mut core, &limits, GOAL);
    let shown = core.document_llm(core.tasks.task(GOAL).unwrap()).unwrap();
    assert_eq!(shown.first, later);
    assert!(shown.later.is_none());
}

#[test]
fn a_partial_template_previews_just_the_members_it_leaves() {
    let (mut core, limits) = goal_fixture(LaterOrder::Both);
    let subagents: Box<[_]> = Box::new([pick(ASTRA_MODEL, HIGH)]);
    let partial = gave(None, Some(subagents.clone()), None);
    let named = gave(Some(pick(ASTRA_MODEL, HIGH)), Some(subagents.clone()), None);
    let payer = tasks::Payer::Project(PROJECT);
    let allowed = tasks::Models::ALL;
    let revision = core.settings.current().newest();
    let offer = core.offer(payer, PROJECT, allowed);
    assert_eq!(core.preview_llm(Some(CHARTER), revision, allowed, offer.as_slice(), Some(&partial)), None);
    assert_eq!(core.preview_llm(Some(CHARTER), revision, allowed, offer.as_slice(), Some(&named)), Some(named));
    goal_accounts(&mut core, &limits);
    let offer = core.offer(payer, PROJECT, allowed);
    let omitted = core.preview_llm(Some(CHARTER), revision, allowed, offer.as_slice(), None).unwrap();
    let preview = core.preview_llm(Some(CHARTER), revision, allowed, offer.as_slice(), Some(&partial));
    assert_eq!(omitted.main, Some(pick(OPUS_MODEL, XHIGH)));
    assert_eq!(preview, Some(gave(omitted.main, Some(subagents), None)));
}

#[test]
fn a_default_run_takes_its_phase_subagents_then_filters_unbound_providers() {
    for (name, own, phase, after, expected) in [
        ("first", &[1, 3][..], Some(&[0][..]), false, &[1][..]),
        ("later override", &[1, 3][..], Some(&[0][..]), true, &[0][..]),
        ("later inherits", &[0, 3][..], None, true, &[0][..]),
        ("later empty", &[0, 3][..], Some(&[][..]), true, &[][..]),
    ] {
        let (mut core, limits) = fixture(false);
        let mut charter = with_later(&core, 1);
        let rows = &core.settings.configured().models;
        let list = |indices: &[usize]| indices.iter().map(|&index| rows[index].clone()).collect();
        charter.policy.subagents = Some(list(own));
        charter.policy.later.as_mut().unwrap().subagents = phase.map(list);
        install_charter(&mut core, &limits, charter);
        key(&mut core, &limits, 1);
        if after {
            at_later_wake(&mut core, &limits, 1);
        }
        let policy = core.run_choice(1).unwrap().policy;
        let models = &core.settings.configured().models;
        let expected = expected.iter().map(|&index| models[index].name.as_ref()).collect::<Box<[_]>>();
        let chosen = policy.alternatives.iter().map(|model| model.name.as_ref()).collect::<Box<[_]>>();
        assert_eq!(chosen, expected, "{name}");
    }
}

#[test]
fn a_resuming_charter_never_checks_or_runs_its_later_phase() {
    let (mut core, limits) = fixture(false);
    let mut charter = with_later(&core, 1);
    charter.policy.resume = true;
    install_charter(&mut core, &limits, charter);
    key(&mut core, &limits, 1);
    let mut row = new_row(&core, 2, tasks::Funder::Period { project: 1, period: 1 }, None);
    row.authority.models = tasks::Models::Named(1);
    core.resolve_llm(&limits, core::slice::from_ref(&row), &[]).unwrap();
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([row]));
    for after in [false, true] {
        if after {
            at_later_wake(&mut core, &limits, 2);
        }
        let row = core.tasks.task(2).unwrap();
        assert_eq!(core.next_llm(row).unwrap().main.model, 0);
        assert_eq!(core.document_llm(row).unwrap().later, None);
        assert_eq!(core.run_choice(2).unwrap().policy.model.name, core.settings.configured().models[0].name);
    }
}

#[test]
fn a_partys_choice_carries_its_models_efforts_and_speeds() {
    let fast = Some(skein_lib::Name::from_checked(b"fast").unwrap());
    let standard = Some(skein_lib::Name::from_checked(tasks::STANDARD_SPEED).unwrap());
    let given = people::LlmChoice {
        account: Some(0),
        main: Some(people::ModelEffort { model: 0, effort: Some(1), speed: fast }),
        subagents: Some(Box::new([])),
        later: Some(people::LlmLater {
            main: Some(people::ModelEffort { model: 0, effort: Some(0), speed: None }),
            subagents: Some(Box::new([people::ModelEffort { model: 1, effort: None, speed: standard }])),
        }),
    };
    let mut expected = later();
    expected.main.as_mut().unwrap().speed = fast;
    expected.later.as_mut().unwrap().subagents =
        Some(Box::new([ModelEffort { model: 1, effort: None, speed: standard }]));
    assert_eq!(crate::runs::llm::choice(Some(&given)), Some(expected));
}

#[test]
fn each_run_resolves_its_choice_member_by_member() {
    const A1: u8 = 0;
    const A2: u8 = 1;
    const B1: u8 = 3;
    const B2: u8 = 2;
    const S: u8 = A2;
    const M: u8 = A2;
    const T: u8 = A1;
    const L: u8 = B2;
    let high = |model| pick(model, 1);
    let choice = |main, subagents, later| LlmChoice { account: None, main, subagents, later };
    let later = || Some(LlmLater { main: Some(high(L)), subagents: None });
    let inherited = (true, true);
    let named_main = (false, true);
    let named_subagents = (true, false);
    let named_both = (false, false);
    for (name, given, first, after, first_marks, later_marks) in [
        ("nothing", None, (A1, A2), (B1, S), inherited, inherited),
        ("main", Some(choice(Some(high(M)), None, None)), (M, A1), (M, S), named_main, named_main),
        (
            "sub-agents",
            Some(choice(None, Some(Box::new([high(T)])), None)),
            (A1, T),
            (B1, T),
            named_subagents,
            named_subagents,
        ),
        ("later main", Some(choice(None, None, later())), (A1, A2), (L, S), inherited, named_main),
        ("both mains", Some(choice(Some(high(M)), None, later())), (M, A1), (L, S), named_main, named_main),
        (
            "names the charter's own first model and effort",
            Some(choice(Some(pick(A1, 0)), Some(Box::new([high(A2)])), None)),
            (A1, A2),
            (A1, A2),
            named_both,
            named_both,
        ),
        (
            "first main and later sub-agents",
            Some(choice(Some(high(M)), None, Some(LlmLater { main: None, subagents: Some(Box::new([high(T)])) }))),
            (M, A1),
            (M, T),
            named_main,
            named_both,
        ),
        (
            "first sub-agents and later main",
            Some(choice(None, Some(Box::new([high(T)])), later())),
            (A1, T),
            (L, T),
            named_subagents,
            named_both,
        ),
    ] {
        let (mut core, limits) = fixture(false);
        let mut charter = with_later(&core, usize::from(B1));
        let rows = &core.settings.configured().models;
        charter.policy.alternatives = Box::new([rows[usize::from(A2)].clone()]);
        let next = charter.policy.later.as_mut().unwrap();
        next.alternatives = Box::new([rows[usize::from(B2)].clone()]);
        next.subagents = Some(Box::new([rows[usize::from(S)].clone()]));
        install_charter(&mut core, &limits, charter);
        key(&mut core, &limits, 1);
        key(&mut core, &limits, 3);
        let mut new = new_row(&core, 2, tasks::Funder::Period { project: 1, period: 1 }, None);
        new.llm = given;
        core.resolve_llm(&limits, core::slice::from_ref(&new), &[]).unwrap();
        fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([new]));
        let first_view = core.document_llm(core.tasks.task(2).unwrap()).unwrap();
        assert_eq!(shown_members(&first_view.first), first, "{name}: first document");
        assert_eq!(marks(&first_view.first), first_marks, "{name}: first provenance");
        assert_eq!(first_view.later.as_ref().map(shown_members), Some(after), "{name}: later preview");
        assert_eq!(first_view.later.as_ref().map(marks), Some(later_marks), "{name}: later provenance");
        assert_eq!(chosen_members(&core, 2), first, "{name}: first run");
        at_later_wake(&mut core, &limits, 2);
        assert_eq!(chosen_members(&core, 2), after, "{name}: later run");
        let after_view = core.document_llm(core.tasks.task(2).unwrap()).unwrap();
        assert_eq!(shown_members(&after_view.first), after, "{name}: later document");
        assert_eq!(marks(&after_view.first), later_marks, "{name}: later document provenance");
        assert!(after_view.later.is_none(), "{name}: no later preview on a later run");
    }
}

fn marks(group: &task_tree::TaskLlmGroup) -> (bool, bool) {
    (group.charter_main, group.charter_subagents)
}

fn chosen_members(core: &Core, task: u64) -> (u8, u8) {
    let policy = core.chosen_policy(task);
    let models = &core.settings.configured().models;
    let position = |name| u8::try_from(models.iter().position(|model| model.name.as_ref() == name).unwrap()).unwrap();
    let [subagent] = policy.alternatives.as_ref() else { panic!("one sub-agent") };
    (position(policy.model.name.as_ref()), position(subagent.name.as_ref()))
}

fn shown_members(group: &task_tree::TaskLlmGroup) -> (u8, u8) {
    let [subagent] = group.subagents.as_ref() else { panic!("one sub-agent") };
    (group.main.model, subagent.model)
}
