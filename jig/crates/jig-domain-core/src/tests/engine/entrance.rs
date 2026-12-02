//! Settings and roster facts at the application's entrance (domain/engine/peers.md, 5.2).
use super::*;
use crate::engine::party;
use crate::settings::{self as s, Changed, Edit, Item, Setting, Value};
use jig_domain_contract::{
    ops::{Act, Actor, Op},
    requests::ApplicationScope,
};
use jig_domain_people as people;

const REPLY: Token = Token::new(204);
const WORDS: &[u8] = b"the next start would leave no room";

fn engine() -> (Engine, Env<Limits>) {
    let env = environment();
    let mut engine = engine_with_settings_notices(&env.limits, true, false);
    fixtures::open_core(&mut engine.core, &env);
    (engine, env)
}

fn step(engine: &mut Engine, env: &Env<Limits>, input: Event) -> Queue<Request> {
    let mut out = Queue::uncapped();
    engine::step(engine, env, input, &mut out);
    out
}

fn act(op: Op, carrying: crate::Carrying) -> Event {
    Event::Party(party::In::Act {
        act: Box::new(Act::one(
            Actor::Party { reply: ReplyTo::new(REPLY), sign_in: 10, key: [1; 16] },
            ApplicationScope::Deployment,
            op,
        )),
        carrying: Some(carrying),
        models: Box::new([]),
    })
}

fn asked(engine: &mut Engine, env: &Env<Limits>, input: Event) -> application::JudgeEntrance {
    let mut batch = step(engine, env, input);
    let Some(Request::AskApplication(ask)) = batch.pop() else {
        panic!("the act asks before any other output: {batch:?}")
    };
    assert!(batch.is_empty());
    *ask
}

fn refused(engine: &mut Engine, env: &Env<Limits>, owner: ReplyTo, setting: Setting, at: u32) {
    let out = step(
        engine,
        env,
        Event::Application(application::In::EntranceJudged {
            reply: owner,
            verdict: application::ActVerdict::Refused { at, setting, words: WORDS.into() },
        }),
    )
    .into_boxed();
    let [Request::Now(Peer::Party(party::Out::Reply { to, reply }))] = out.as_ref() else {
        panic!("one refusal: {out:?}")
    };
    assert_eq!(*to, ReplyTo::new(REPLY));
    assert_eq!(*reply, people::Reply::Refused(people::Refusal::Judged { at, setting, why: WORDS.into() }));
}

#[test]
fn a_party_settings_change_and_proposal_are_judged_with_their_base_values() {
    let (mut engine, env) = engine();
    let setting = Setting::Charter(1);
    let default = engine.core.settings.current().default_value(setting).unwrap().clone();
    let mut changed = default.as_charter().unwrap().clone();
    changed.policy.instructions = b"currently kept charter".as_slice().into();
    engine
        .core
        .settings
        .current_mut()
        .changes
        .insert(setting, Changed { value: Some(Value::Charter(Box::new(changed.clone()))), revision: 3 })
        .unwrap();
    let overrides: Box<[s::Override]> = Box::new([s::Override {
        name: b"core.settings.configured().alternatives".as_slice().into(),
        value: 3,
        reason: Box::new([]),
    }]);
    engine
        .core
        .settings
        .current_mut()
        .changes
        .insert(Setting::Limits, Changed { value: Some(Value::Limits(overrides.clone())), revision: 3 })
        .unwrap();
    let link = s::CharterCapabilities { source: 1, target: 2 };
    engine.core.settings.current_mut().charter_capabilities = Some(link);
    let hash = BuildHasherDefault::<DefaultHasher>::default();
    let before = hash.hash_one(&engine.core);
    let expected = Item { setting, edit: Edit::Reset };
    let against = engine.core.settings.current().newest();
    for proposed in [false, true] {
        let items: Box<[Item]> = Box::new([expected.clone()]);
        let (op, carrying) = if proposed {
            s::Proposed { against, items, reason: b"review".as_slice().into() }.into_act_parts()
        } else {
            let projects = s::application::projects(&items);
            (
                Op::ChangeSettings { against, digest: [3; 32], projects },
                crate::Carrying::Settings(Box::new(s::Change { against, items, running: s::Running::Stays })),
            )
        };
        let ask = asked(&mut engine, &env, act(op, carrying));
        assert!(ask.roles.is_none());
        let facts = ask.settings.expect("a settings entrance");
        assert_eq!(facts.items.as_ref(), core::slice::from_ref(&expected));
        assert_eq!(facts.names.as_ref(), &[(1, "Project 1".into())]);
        let preview = facts.values.preview();
        assert_eq!(preview.value(&[], setting).unwrap().as_charter(), Some(&changed));
        assert_eq!(preview.value(&facts.items, setting), Some(&default));
        assert_eq!(preview.value(&[], Setting::Limits).unwrap().as_limits(), Some(overrides.as_ref()));
        let model = preview.value(&[], Setting::Model(1)).unwrap().as_model().unwrap();
        assert_eq!(model.model, crate::tests::scripted_model());
        assert_eq!(preview.charter_capabilities(), Some(link));
        assert_eq!(preview.value(&[], Setting::Rules), None, "rules are not used in this judgement");
        refused(&mut engine, &env, ask.reply, setting, 0);
        assert_eq!(hash.hash_one(&engine.core), before, "a refusal changes no state and retains no act");
    }
}

#[test]
fn settings_entrances_disclose_the_completed_stock_return() {
    use fixtures::{RETURN_OWN, RETURN_STOCK, omitted_stock};
    let (mut engine, env) = engine();
    let model = engine.core.settings.configured().models[0].clone();
    let current = engine.core.settings.current_mut();
    let stock = omitted_stock(current, model, RETURN_OWN);
    let charter = current.defaults.get_mut(&Setting::Charter(1)).unwrap();
    let Value::Charter(charter) = &mut charter.value else { panic!("default charter") };
    charter.policy.model = stock.model.clone();
    charter.rest = false;
    let own = Setting::Model(RETURN_OWN);
    let stock_setting = Setting::Model(RETURN_STOCK);
    let removal = Item { setting: own, edit: Edit::Removed };
    let direct = act(
        Op::ChangeSettings { against: 1, digest: [0; 32], projects: Box::default() },
        crate::Carrying::Settings(Box::new(s::Change {
            against: 1,
            items: Box::new([removal.clone()]),
            running: s::Running::Stays,
        })),
    );
    let (op, carrying) =
        s::Proposed { against: 1, items: Box::new([removal.clone()]), reason: Box::default() }.into_act_parts();
    for input in [direct, act(op, carrying)] {
        let requested = asked(&mut engine, &env, input);
        let facts = requested.settings.unwrap();
        assert_eq!(facts.items.as_ref(), &[removal.clone(), Item { setting: stock_setting, edit: Edit::Reset }]);
        let preview = facts.values.preview();
        let after = preview.offered(&facts.items);
        assert!(after.as_slice().contains(&stock_setting));
        assert!(!after.as_slice().contains(&own));
        assert_eq!(preview.charter(1, &facts.items, &env.limits).unwrap().policy.model, stock.model);
        refused(&mut engine, &env, requested.reply, own, 0);
    }
}

#[test]
fn a_model_add_is_judged_as_the_numbered_model_jig_would_install() {
    const NAME: &[u8] = b"a-fresh-test-model";
    let (mut engine, env) = engine();
    let model = s::catalogue::ModelAct::Add { provider: 1, name: NAME.into() };
    let asked = asked(
        &mut engine,
        &env,
        act(Op::ChangeSettings { against: 1, digest: [0; 32], projects: Box::new([]) }, crate::Carrying::Model(model)),
    );
    let facts = asked.settings.expect("a new model has a settings item");
    let [Item { setting, edit: Edit::Set(Value::Model(value)) }] = facts.items.as_ref() else {
        panic!("a model add is a normalized Set: {facts:?}")
    };
    assert_eq!(*setting, Setting::Model(s::NUMBERS));
    assert_eq!(value.number, s::NUMBERS);
    assert_eq!(value.model.name.as_ref(), NAME);
    assert_eq!(value.model.provider, 1);
    assert_eq!(value.model.endpoint, 1);
    assert_eq!(value.source, s::ModelSource::Person);
    refused(&mut engine, &env, asked.reply, *setting, 0);
    assert!(engine.core.settings.current().value(*setting).is_none());
}
