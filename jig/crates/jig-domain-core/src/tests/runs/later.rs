//! A task's next run and document follow its activation (jig/docs/design/domain/tasks/README.md, 3).
#![expect(clippy::disallowed_methods, reason = "the fixture inspects provider and document selections")]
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
