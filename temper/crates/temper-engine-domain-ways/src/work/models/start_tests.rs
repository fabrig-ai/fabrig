//! A work start's flags over its recipe's models.
use super::{Offers, WorkLlm, core, start_account, start_recipe_choice, tasks};
use tasks::{LlmChoice, LlmLater, ModelEffort, Models};
use temper_protocol_temper_dir::{WayLlm, WayModel};

const FIRST: u8 = 0;
const SECOND: u8 = 1;
const LOW: u8 = 0;
const MEDIUM: u8 = 1;
const HIGH: u8 = 2;

fn model(name: &[u8]) -> core::Model {
    let mut model = jig_test_profile::start_values::charter().policy.model;
    model.name = name.into();
    model.efforts = Box::new([b"low".as_slice().into(), b"medium".as_slice().into(), b"high".as_slice().into()]);
    model.effort = Some(b"high".as_slice().into());
    model
}

/// A charter offering both models of the catalogue, or the first alone.
fn charter(resume: bool, both: bool) -> (core::Charter, [core::Model; 2]) {
    let catalogue = [model(b"first"), model(b"second")];
    let mut charter = jig_test_profile::start_values::charter();
    charter.name = Some(b"implementer".as_slice().into());
    charter.policy.resume = resume;
    charter.policy.model = catalogue[0].clone();
    charter.policy.alternatives = if both { Box::new([catalogue[1].clone()]) } else { Box::new([]) };
    (charter, catalogue)
}

fn at(model: u8, effort: u8) -> ModelEffort {
    ModelEffort { model, effort: Some(effort), speed: None }
}

fn recipe(model: &[u8], effort: &str) -> WayLlm {
    WayLlm {
        model: Some(model.into()),
        effort: Some(effort.as_bytes().into()),
        speed: None,
        sub_agents: None,
        later: None,
    }
}

fn flags(model: Option<&str>, effort: Option<&str>, speed: Option<&str>) -> WorkLlm {
    let name = |text: &str| Box::from(text.as_bytes());
    WorkLlm { model: model.map(name), effort: effort.map(name), speed: speed.map(name), account: None }
}

fn choose(
    (charter, catalogue): &(core::Charter, [core::Model; 2]),
    models: Models,
    named: Option<WayLlm>,
    flags: Option<&WorkLlm>,
) -> (Option<LlmChoice>, Vec<String>) {
    let mut offers = Offers::new();
    offers.push(charter);
    let offer = offers.view().get(charter.number).expect("the pushed charter");
    let (choice, ignored) = start_recipe_choice(catalogue, offer, models, named, flags);
    (choice, ignored.iter().map(|line| String::from_utf8_lossy(line).into_owned()).collect())
}

#[test]
fn a_start_layers_its_flags_over_the_recipe_models() {
    let world = charter(false, true);
    let named = WayLlm {
        speed: Some(b"standard".as_slice().into()),
        sub_agents: Some(Box::new([WayModel {
            model: b"first".as_slice().into(),
            effort: Some(b"low".as_slice().into()),
            speed: None,
        }])),
        later: Some(Box::new(recipe(b"second", "high"))),
        ..recipe(b"second", "medium")
    };
    let kept = LlmChoice {
        account: None,
        main: Some(ModelEffort {
            speed: Some(skein_lib::Name::from_checked(b"standard").expect("a speed")),
            ..at(SECOND, MEDIUM)
        }),
        subagents: Some(Box::new([at(FIRST, LOW)])),
        later: Some(LlmLater { main: Some(at(SECOND, HIGH)), subagents: None }),
    };
    let with_main = |main| LlmChoice { main: Some(main), ..kept.clone() };
    let standard = |main: ModelEffort| ModelEffort { speed: kept.main.and_then(|kept| kept.speed), ..main };
    for (flag, expected, notices) in [
        (None, kept.clone(), vec![]),
        // A model flag restarts the recipe's effort and speed on the new model.
        (Some(flags(Some("first"), None, None)), with_main(at(FIRST, HIGH)), vec![]),
        (Some(flags(None, Some("low"), None)), with_main(standard(at(SECOND, LOW))), vec![]),
        (Some(flags(Some("first"), None, Some("standard"))), with_main(standard(at(FIRST, HIGH))), vec![]),
        (
            Some(flags(Some("unoffered"), None, None)),
            kept.clone(),
            vec!["--model unoffered: charter implementer's settings offer no such model".to_owned()],
        ),
        (
            Some(flags(None, Some("unoffered"), Some("unoffered"))),
            kept.clone(),
            vec![
                "--effort unoffered: charter implementer's settings offer no such effort".to_owned(),
                "--speed unoffered: charter implementer's settings offer no such speed".to_owned(),
            ],
        ),
    ] {
        let (choice, ignored) = choose(&world, Models::ALL, Some(named.clone()), flag.as_ref());
        assert_eq!((choice, ignored), (Some(expected), notices), "{flag:?}");
    }
}

#[test]
fn an_unoffered_flag_with_no_recipe_models_leaves_the_task_on_its_charters_default() {
    let world = charter(false, false);
    for (flag, notices) in [
        (flags(Some("unoffered"), None, None), "--model unoffered: charter implementer's settings offer no such model"),
        (
            flags(None, Some("unoffered"), None),
            "--effort unoffered: charter implementer's settings offer no such effort",
        ),
    ] {
        let (choice, ignored) = choose(&world, Models::ALL, None, Some(&flag));
        assert_eq!((choice, ignored), (None, vec![notices.to_owned()]), "{flag:?}");
    }
}

#[test]
fn a_start_with_no_recipe_models_and_no_flags_chooses_nothing() {
    let (choice, ignored) = choose(&charter(false, true), Models::ALL, None, None);
    assert_eq!((choice, ignored), (None, vec![]));
}

#[test]
fn a_start_naming_only_sub_agents_leaves_its_main_to_the_charter() {
    let named = WayLlm {
        model: None,
        effort: None,
        speed: None,
        sub_agents: Some(Box::new([WayModel {
            model: b"second".as_slice().into(),
            effort: Some(b"low".as_slice().into()),
            speed: None,
        }])),
        later: None,
    };
    let (choice, ignored) = choose(&charter(false, true), Models::ALL, Some(named), None);
    let expected = LlmChoice { account: None, main: None, subagents: Some(Box::new([at(SECOND, LOW)])), later: None };
    assert_eq!((choice, ignored), (Some(expected), vec![]));
}

#[test]
fn a_start_silently_drops_only_unusable_recipe_parts() {
    let sub_agent = |model: &[u8]| -> Option<Box<[WayModel]>> {
        Some(Box::new([WayModel { model: model.into(), effort: None, speed: None }]))
    };
    let resuming = charter(true, true);
    let cases = [
        ("a model the catalogue lacks", charter(false, true), Models::ALL, recipe(b"unlisted", "medium"), None),
        ("a model the authority bars", charter(false, true), Models::Named(0b01), recipe(b"second", "medium"), None),
        (
            "a later phase of a charter that resumes",
            resuming,
            Models::ALL,
            WayLlm { later: Some(Box::new(recipe(b"first", "low"))), ..recipe(b"second", "medium") },
            Some(LlmChoice { account: None, main: Some(at(SECOND, MEDIUM)), subagents: None, later: None }),
        ),
        (
            "a sub-agent the charter does not offer",
            charter(false, false),
            Models::ALL,
            WayLlm { sub_agents: sub_agent(b"second"), ..recipe(b"first", "medium") },
            Some(LlmChoice { account: None, main: Some(at(FIRST, MEDIUM)), subagents: None, later: None }),
        ),
    ];
    for (what, world, models, named, expected) in cases {
        let (choice, ignored) = choose(&world, models, Some(named), None);
        assert_eq!((choice, ignored), (expected, vec![]), "{what}");
    }
}

#[test]
fn a_start_checks_its_account_against_its_resolved_model() {
    use jig_domain_core_vocabulary::documents::Offered;
    const FIRST_ACCOUNT: u32 = 0;
    const SECOND_ACCOUNT: u32 = 4;
    let notice = |account: &str| format!("account {account}: not offered for the starting model");
    let world = charter(false, true);
    let offer = [
        Offered { model: FIRST, accounts: skein_lib::List::from_boxed(Box::new([FIRST_ACCOUNT])) },
        Offered { model: SECOND, accounts: skein_lib::List::from_boxed(Box::new([3, SECOND_ACCOUNT])) },
    ];
    let named_second = LlmChoice { account: None, main: Some(at(SECOND, HIGH)), subagents: None, later: None };
    let with_account = |choice: Option<LlmChoice>, account: u32| {
        let blank = LlmChoice { account: None, main: None, subagents: None, later: None };
        Some(LlmChoice { account: Some(account), ..choice.unwrap_or(blank) })
    };
    // (what, the model the start resolved, the account named, the choice kept, the notice)
    let cases = [
        (
            "an account of the named model",
            Some(named_second.clone()),
            SECOND_ACCOUNT,
            with_account(Some(named_second.clone()), SECOND_ACCOUNT),
            None,
        ),
        ("an account of the charter's own model", None, FIRST_ACCOUNT, with_account(None, FIRST_ACCOUNT), None),
        (
            "an account of a model the charter offers beside its own",
            None,
            SECOND_ACCOUNT,
            with_account(None, SECOND_ACCOUNT),
            None,
        ),
        (
            "an account of another model than the named",
            Some(named_second.clone()),
            FIRST_ACCOUNT,
            Some(named_second),
            Some(notice("0")),
        ),
        ("an account no model offers", None, 99, None, Some(notice("99"))),
    ];
    let (charter, catalogue) = &world;
    let mut offers = Offers::new();
    offers.push(charter);
    let view = offers.view().get(charter.number).expect("the pushed charter");
    for (what, choice, account, kept, said) in cases {
        let (got, ignored) = start_account((choice, Box::new([])), Some(view), catalogue, Models::ALL, &offer, account);
        let ignored: Vec<_> = ignored.iter().map(|line| String::from_utf8_lossy(line).into_owned()).collect();
        assert_eq!((got, ignored), (kept, said.into_iter().collect::<Vec<_>>()), "{what}");
    }
}
