//! A task's next run and document follow its activation (jig/docs/design/domain/tasks/README.md, 3).
#![expect(clippy::disallowed_methods, reason = "the fixture inspects provider and document selections")]
use super::first_usable::{fixture, install_charter, key, with_later};
use crate::tests::*;
use tasks::{LlmChoice, LlmLater, ModelEffort, Reasons};

fn first() -> LlmChoice {
    LlmChoice {
        account: Some(0),
        main: ModelEffort { model: 0, effort: Some(1), speed: None },
        subagents: Box::new([]),
        later: None,
    }
}

fn later() -> LlmChoice {
    LlmChoice {
        later: Some(LlmLater {
            main: ModelEffort { model: 0, effort: Some(0), speed: None },
            subagents: Box::new([ModelEffort { model: 0, effort: Some(1), speed: None }]),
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
        ("now resuming", later(), Reasons::EMPTY, true, b"high".as_slice(), None, true),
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
        main: people::ModelEffort { model: 0, effort: Some(1), speed: fast },
        subagents: Box::new([]),
        later: Some(people::LlmLater {
            main: people::ModelEffort { model: 0, effort: Some(0), speed: None },
            subagents: Box::new([people::ModelEffort { model: 1, effort: None, speed: standard }]),
        }),
    };
    let mut expected = later();
    expected.main.speed = fast;
    expected.later.as_mut().unwrap().subagents = Box::new([ModelEffort { model: 1, effort: None, speed: standard }]);
    assert_eq!(crate::runs::llm::choice(Some(&given)), Some(expected));
}
