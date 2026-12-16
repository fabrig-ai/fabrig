use super::*;
use crate::tests::fixtures::{RETURN_OWN, RETURN_OWN_POSITION, RETURN_STOCK, STOCK_POSITION, omitted_stock};
use jig_domain_authority as authority;
use jig_domain_contract::ops::{LlmChoice, LlmLater, ModelEffort, Models};
use skein_lib::Name;

const OWN: Setting = Setting::Model(RETURN_OWN);
const STOCK: Setting = Setting::Model(RETURN_STOCK);
const TEMPLATE: Setting = Setting::Template(2);
const POLICY: Setting = Setting::Policy(1);
const CHOSEN: ModelEffort = ModelEffort { model: RETURN_OWN_POSITION, effort: Some(1), speed: None };
const STOCK_CHOICE: ModelEffort = ModelEffort { model: STOCK_POSITION, effort: Some(0), speed: None };
const OWN_BIT: u64 = 1 << RETURN_OWN_POSITION;
const STOCK_BIT: u64 = 1 << STOCK_POSITION;

fn held() -> (Current, CatalogueModel) {
    let (mut current, settings, _, _) = numbered_defaults();
    let mut model = settings.models[0].clone();
    model.efforts = Box::new([b"high".as_slice().into(), b"medium".as_slice().into()]);
    model.effort = Some(b"medium".as_slice().into());
    model.speeds = Box::new([crate::Speed {
        name: b"fast".as_slice().into(),
        also: Box::default(),
        input_price: model.input_price,
        cached_price: model.cached_price,
        cache_write_price: model.cache_write_price,
        output_price: model.output_price,
    }]);
    let stock = omitted_stock(&mut current, model, RETURN_OWN);
    let Some(Value::Model(own)) = &mut current.changes.get_mut(&OWN).unwrap().value else { panic!("own model") };
    own.model.efforts = Box::new([b"low".as_slice().into(), b"high".as_slice().into()]);
    own.model.effort = Some(b"low".as_slice().into());
    (current, stock)
}

fn model_item(setting: Setting, edit: Edit) -> Item {
    Item { setting, edit }
}

fn choice(model: ModelEffort) -> LlmChoice {
    LlmChoice {
        account: None,
        main: Some(model),
        subagents: Some(Box::new([model])),
        later: Some(LlmLater { main: Some(model), subagents: Some(Box::new([model])) }),
    }
}

#[test]
fn completion_rewrites_masks_and_choices_at_their_item_positions() {
    const RETURN_WRITES: u32 = 5; // The erase, the default save and three completed sets.
    let (mut current, _) = held();
    let rules = current.defaults.get_mut(&Setting::Rules).unwrap();
    let Value::Rules(rules) = &mut rules.value else { panic!("rules default") };
    rules.ceiling.models = authority::Models::Named(OWN_BIT);
    let policy = current.defaults.get_mut(&POLICY).unwrap();
    let Value::Policy(policy) = &mut policy.value else { panic!("policy default") };
    policy.policy.ceiling.models = authority::Models::Named(OWN_BIT | 1);
    let mut template = current.template(2).unwrap().clone();
    template.llm = Some(choice(CHOSEN));
    let asked = model_item(OWN, Edit::Removed);
    let items = returns::complete(
        &current,
        Box::new([asked.clone(), Item { setting: TEMPLATE, edit: Edit::Set(Value::Template(Box::new(template))) }]),
    );
    let [own, template, stock, policy, rules] = items.as_ref() else { panic!("completed items: {items:?}") };
    assert_eq!(
        [own.setting, template.setting, stock.setting, policy.setting, rules.setting],
        [OWN, TEMPLATE, STOCK, POLICY, Setting::Rules]
    );
    let (writes, moves) = apply(&mut current, &items, 2);
    let mapping = moves.unwrap();
    let [entry] = mapping.moves.as_ref() else { panic!("one number moved: {mapping:?}") };
    assert_eq!((entry.from, entry.to), (RETURN_OWN_POSITION, STOCK_POSITION));
    assert_eq!(current.template(2).unwrap().llm, Some(choice(STOCK_CHOICE)));
    assert_eq!(current.policy(1).unwrap().policy.ceiling.models, authority::Models::Named(STOCK_BIT | 1));
    assert_eq!(current.rules().ceiling.models, authority::Models::Named(STOCK_BIT));
    assert_eq!(writes.len(), RETURN_WRITES);
}

#[test]
fn completing_an_explicit_stock_reset_twice_is_idempotent() {
    let (mut current, _) = held();
    let template = current.defaults.get_mut(&TEMPLATE).unwrap();
    let Value::Template(template) = &mut template.value else { panic!("template default") };
    template.llm = Some(choice(CHOSEN));
    let reset = model_item(STOCK, Edit::Reset);
    let holder = model_item(OWN, Edit::Reset);
    let completed = returns::complete(&current, Box::new([reset.clone(), holder.clone()]));
    let [first, second, Item { setting: TEMPLATE, edit: Edit::Set(Value::Template(mapped)) }] = completed.as_ref()
    else {
        panic!("one appended template set: {completed:?}");
    };
    assert_eq!((first, second), (&reset, &holder));
    assert_eq!(mapped.llm, Some(choice(STOCK_CHOICE)));
    assert_eq!(returns::complete(&current, completed.clone()), completed);
}

#[test]
fn stock_moves_preserve_unmoved_bits_and_remap_effort_and_speed() {
    let (current, _) = held();
    let items = returns::complete(&current, Box::new([model_item(OWN, Edit::Removed)]));
    let mapping = returns::model_moves(&current, &items).unwrap();
    let name = |bytes: &[u8]| Name::from_checked(bytes).unwrap();
    let (fast, standard, unknown) = (name(b"fast"), name(b"standard"), name(b"faster"));
    for (from, to) in [
        (Models::Named(OWN_BIT | 1), Models::Named(STOCK_BIT | 1)),
        (Models::Named(1), Models::Named(1)),
        (Models::All, Models::All),
    ] {
        assert_eq!(mapping.models(from), to);
    }
    for (from, to) in [
        (ModelEffort { speed: Some(fast), ..CHOSEN }, ModelEffort { speed: Some(fast), ..STOCK_CHOICE }),
        (
            ModelEffort { effort: Some(0), speed: Some(standard), ..CHOSEN },
            ModelEffort { effort: Some(1), speed: Some(standard), ..STOCK_CHOICE },
        ),
        (ModelEffort { effort: None, speed: Some(unknown), ..CHOSEN }, ModelEffort { effort: Some(1), ..STOCK_CHOICE }),
        (ModelEffort { effort: Some(u8::MAX), ..CHOSEN }, ModelEffort { effort: Some(1), ..STOCK_CHOICE }),
        (
            ModelEffort { model: 0, speed: Some(unknown), ..CHOSEN },
            ModelEffort { model: 0, speed: Some(unknown), ..CHOSEN },
        ),
    ] {
        assert_eq!(mapping.choice(from), to);
    }
}

#[test]
fn a_same_number_return_can_replace_the_bound_effort() {
    let (mut current, settings, _, _) = numbered_defaults();
    let mut model = settings.models[0].clone();
    model.efforts = Box::new([b"high".as_slice().into(), b"medium".as_slice().into()]);
    model.effort = Some(b"medium".as_slice().into());
    omitted_stock(&mut current, model, RETURN_STOCK);
    let Some(Value::Model(own)) = &mut current.changes.get_mut(&STOCK).unwrap().value else { panic!("own model") };
    own.model.efforts = Box::new([b"low".as_slice().into()]);
    own.model.effort = Some(b"low".as_slice().into());
    let items = returns::complete(&current, Box::new([model_item(STOCK, Edit::Reset)]));
    assert_eq!(returns::complete(&current, items.clone()), items);
    let (_, moves) = apply(&mut current, &items, 2);
    let moves = moves.expect("same number is still a stock return");
    let movement = moves.returning(STOCK_POSITION).expect("stock return");
    assert_eq!((movement.from, movement.to), (STOCK_POSITION, STOCK_POSITION));
    let low = ModelEffort { model: STOCK_POSITION, effort: Some(0), speed: None };
    assert_eq!(moves.choice(low), low, "positional intentions have not changed numbers");
    assert_eq!(
        movement.bound_choice(low, Name::from_checked(b"low")),
        (ModelEffort { effort: Some(1), ..low }, Name::from_checked(b"medium"))
    );
}
