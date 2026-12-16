//! A task's LLM choice and `me`'s models by their configured names (client/domain/contract/requests.md, 2, and client/domain/contract/documents.md, 1).
use super::fixtures;
use crate::{Component, Unusable, translate};
use alloc::boxed::Box;
use jig_client_domain::contract as c;
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use jig_domain_core_vocabulary::documents::task_tree::{TaskLlm, TaskLlmGroup, TaskModel};
use jig_domain_people as p;
use jig_domain_tasks as t;
use skein_lib::{Queue, Reader, Writer};

// MODEL_DESCRIPTION_BYTES (protocol/limits.md); each é takes two bytes.
const DESCRIPTION_BYTES: usize = 512;
const DESCRIPTION_CHARACTERS: usize = DESCRIPTION_BYTES / 2;
// Repeated name and long effort, three invalid descriptions, and five zero price fields.
const INVALID_MODEL_CASES: u32 = 2 + 3 + 5;

fn choice() -> t::LlmChoice {
    t::LlmChoice {
        later: None,
        account: None,
        main: Some(t::ModelEffort { model: 0, effort: Some(1), speed: None }),
        subagents: Some(Box::new([t::ModelEffort { model: 1, effort: None, speed: None }])),
    }
}
fn task_choice() -> TaskLlm {
    TaskLlm {
        account: None,
        first: TaskLlmGroup {
            main: TaskModel { model: 0, effort: skein_lib::Name::from_checked(b"high"), speed: None },
            subagents: Box::new([TaskModel { model: 1, effort: None, speed: None }]),
            charter_main: false,
            charter_subagents: false,
        },
        later: None,
    }
}
/// The choice as `choice()` names it: `careful` at `high`, with `quick` for sub-agents.
fn assert_named(choice: &w::LlmChoice) {
    let main = choice.main.as_ref().unwrap();
    assert_eq!(main.model.as_ref(), b"careful");
    assert_eq!(main.effort.as_deref(), Some(b"high".as_slice()));
    let [subagent] = choice.subagents.as_ref().unwrap().as_slice() else { panic!("one sub-agent") };
    assert_eq!((subagent.model.as_ref(), (&subagent.effort)), (b"quick".as_slice(), &None));
}
fn project(record: &w::Me, at: usize) -> w::MeProject {
    let mut reader = Reader::new(record.projects.as_ref());
    for _ in 0..at {
        skein_codec::piece::split(&mut reader).unwrap().unwrap();
    }
    let bytes = skein_codec::piece::split(&mut reader).unwrap().unwrap();
    w::MeProject::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap()
}

#[test]
fn me_lists_the_cores_offer_with_its_accounts_in_order() {
    let mut frame = fixtures::frame_two_projects();
    frame.projects.get_mut(0).unwrap().offer =
        skein_lib::List::from_boxed(Box::new([jig_domain_core_vocabulary::Offered {
            model: 1,
            accounts: skein_lib::List::from_boxed(Box::new([9, 7])),
        }]));
    frame.projects.get_mut(1).unwrap().offer = skein_lib::List::from_boxed(Box::new([
        jig_domain_core_vocabulary::Offered { model: 0, accounts: skein_lib::List::from_boxed(Box::new([7])) },
        jig_domain_core_vocabulary::Offered { model: 1, accounts: skein_lib::List::from_boxed(Box::new([9, 7])) },
    ]));
    let mut models = fixtures::models();
    let careful = models.first_mut().unwrap();
    careful.shown = Some(Box::from(b"Careful work".as_slice()));
    careful.picker = false;
    let record = translate::owner::frame(&frame, fixtures::SIGN_IN_EXPIRES, &models, &w::CEILINGS).unwrap();
    let some = project(&record, 0);
    assert_eq!(some.models.len(), 1);
    assert_eq!(some.models.get(0).unwrap().name.as_ref(), b"quick");
    assert_eq!(some.models.get(0).unwrap().accounts.as_slice(), [9, 7]);
    let all = project(&record, 1);
    assert_eq!(all.models.len(), 2);
    let careful = all.models.get(0).unwrap();
    assert_eq!(careful.name.as_ref(), b"careful");
    assert_eq!(careful.accounts.as_slice(), [7]);
    assert_eq!(((&careful.provider), careful.window, careful.output), (&Some(3), 200_000, 32_000));
    assert_eq!(careful.efforts.len(), 2);
    assert_eq!(careful.efforts.get(0).unwrap().as_ref(), b"low");
    assert_eq!(careful.efforts.get(1).unwrap().as_ref(), b"high");
    assert_eq!(careful.effort.as_deref(), Some(b"low".as_slice()));
    assert_eq!(careful.shown.as_deref(), Some(b"Careful work".as_slice()));
    assert!(!careful.picker);
    assert_eq!(
        careful.prices.clone(),
        w::MePrices { input: 3, cached: 1, cache_write: Some(5), output: 15, unit: 1_000_000 }
    );
    assert_eq!(careful.description.as_deref(), Some(b"For careful work".as_slice()));
    let quick = all.models.get(1).unwrap();
    assert_eq!((quick.name.as_ref(), (&quick.provider), quick.efforts.len()), (b"quick".as_slice(), &None, 0));
    assert_eq!(quick.prices.clone(), w::MePrices { input: 1, cached: 1, cache_write: None, output: 2, unit: 1000 });
    assert_eq!((&quick.description), &None);
}

#[test]
fn a_template_s_and_a_task_s_choice_are_named_by_configuration() {
    let models = fixtures::models();
    let mut frame = fixtures::frame_two_projects();
    let mut template = fixtures::template();
    template.llm = Some(choice());
    frame.projects.get_mut(0).unwrap().templates = skein_lib::List::from_boxed(Box::new([template]));
    frame.projects.get_mut(0).unwrap().defaults = skein_lib::List::from_boxed(Box::new([(3, choice())]));
    let record = translate::owner::frame(&frame, fixtures::SIGN_IN_EXPIRES, &models, &w::CEILINGS).unwrap();
    let first = project(&record, 0);
    let preview = first.defaults.get(0).unwrap();
    assert_eq!(preview.template, 3);
    assert_named(&preview.choice);
    let bytes = skein_codec::piece::split(&mut Reader::new(first.templates.as_ref())).unwrap().unwrap();
    let template = w::Template::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
    assert_named(template.llm.as_ref().unwrap());

    let mut task = fixtures::task_with_hold();
    task.llm = Some(task_choice());
    let record = translate::task::document(&task, &models, &w::CEILINGS).unwrap();
    assert_named(record.llm.as_ref().unwrap());
    task.llm = None;
    let record = translate::task::document(&task, &models, &w::CEILINGS).unwrap();
    assert_eq!((record.llm, record.charter_gave), (None, None));
}

#[test]
fn task_documents_mark_only_members_the_charter_gave() {
    let models = fixtures::models();
    let group =
        |(main, subagents)| TaskLlmGroup { charter_main: main, charter_subagents: subagents, ..task_choice().first };
    for (name, first, later, expected) in [
        (
            "no named members",
            (true, true),
            Some((true, true)),
            Some(w::CharterGave { main: true, subagents: true, later_main: true, later_subagents: true }),
        ),
        (
            "only mains named",
            (false, true),
            Some((false, true)),
            Some(w::CharterGave { main: false, subagents: true, later_main: false, later_subagents: true }),
        ),
        ("every member named", (false, false), Some((false, false)), None),
        (
            "no later shown",
            (true, true),
            None,
            Some(w::CharterGave { main: true, subagents: true, later_main: false, later_subagents: false }),
        ),
        (
            "only later main left",
            (false, false),
            Some((true, false)),
            Some(w::CharterGave { main: false, subagents: false, later_main: true, later_subagents: false }),
        ),
    ] {
        let mut task = fixtures::task_with_hold();
        task.llm = Some(TaskLlm {
            first: group(first),
            later: match later {
                Some(marks) => Some(group(marks)),
                None => None,
            },
            account: None,
        });
        let record = translate::task::document(&task, &models, &w::CEILINGS).unwrap();
        assert_eq!(record.charter_gave, expected, "{name}");
        let choice = record.llm.expect("resolved choice");
        assert_named(&choice);
        assert_eq!(choice.later.is_some(), later.is_some(), "{name}");
        if let Some(later) = choice.later {
            assert!(later.main.is_some() && later.subagents.is_some(), "{name}");
        }
    }
}

#[test]
fn an_ended_tasks_unnameable_model_does_not_hide_its_result() {
    use jig_domain_core_vocabulary::{documents::PhaseLine, reads::EndedValue};

    let models = fixtures::models();
    let models = &models[..1]; // The archived choice still names its missing subagent's number.
    let mut ended = fixtures::ended_task();
    let EndedValue::Task { document, .. } = &mut ended.value else { panic!("ended task fixture") };
    document.chip.phase = PhaseLine::Ended;
    let expected = translate::objects::ended(&ended, models, &w::CEILINGS).unwrap();

    let EndedValue::Task { document, .. } = &mut ended.value else { panic!("ended task fixture") };
    let mut choice = task_choice();
    choice.first.charter_main = true;
    document.llm = Some(choice);
    assert_eq!(translate::objects::ended(&ended, models, &w::CEILINGS).unwrap(), expected);
}

#[test]
fn configured_models_past_the_wire_or_named_twice_cannot_start_the_component() {
    let env = fixtures::env();
    let quick = fixtures::models().get(1).unwrap().clone();
    let mut twice = fixtures::settings();
    twice.models = Box::new([quick.clone(), quick]);
    let mut long = fixtures::settings();
    let mut careful = fixtures::models().first().unwrap().clone();
    careful.efforts = Box::new([Box::from([b'e'; 33].as_slice())]);
    long.models = Box::new([careful]);
    let mut cases = skein_lib::List::with_capacity(INVALID_MODEL_CASES);
    cases.push(("repeated name", twice)).unwrap();
    cases.push(("long effort", long)).unwrap();
    for (name, description) in [
        ("long description", Box::from([b'd'; DESCRIPTION_BYTES + 1].as_slice())),
        ("empty description", Box::from(b"".as_slice())),
        ("invalid description text", Box::from([0xff].as_slice())),
    ] {
        let mut model = fixtures::models().first().unwrap().clone();
        model.description = Some(description);
        cases.push((name, settings_with(model))).unwrap();
    }
    let prices = fixtures::models().first().unwrap().prices;
    for (name, prices) in [
        ("zero input price", crate::Prices { input: 0, ..prices }),
        ("zero cached price", crate::Prices { cached: 0, ..prices }),
        ("zero cache-write price", crate::Prices { cache_write: Some(0), ..prices }),
        ("zero output price", crate::Prices { output: 0, ..prices }),
        ("zero price unit", crate::Prices { unit: 0, ..prices }),
    ] {
        let mut model = fixtures::models().first().unwrap().clone();
        model.prices = prices;
        cases.push((name, settings_with(model))).unwrap();
    }
    for (name, settings) in cases.into_boxed() {
        let mut out = Queue::with_capacity(8);
        assert_eq!(Component::new(settings, &env, &mut out).err(), Some(Unusable::Limits), "{name}");
    }
    let mut smaller = env;
    smaller.limits.wire.me_model_description_some = 3;
    let mut out = Queue::with_capacity(8);
    assert_eq!(Component::new(fixtures::settings(), &smaller, &mut out).err(), Some(Unusable::Limits));
}

fn settings_with(model: crate::Model) -> crate::Settings {
    crate::Settings { models: Box::new([model]), ..fixtures::settings() }
}

#[test]
fn configured_prices_and_bounded_descriptions_can_start_the_component() {
    let env = fixtures::env();
    let full = "é".repeat(DESCRIPTION_CHARACTERS).into_bytes().into_boxed_slice();
    for description in [None, Some(full)] {
        for cache_write in [None, Some(1), Some(u64::MAX)] {
            let mut model = fixtures::models().first().unwrap().clone();
            model.description = description.clone();
            model.prices = crate::Prices { input: u64::MAX, cached: 1, cache_write, output: u64::MAX, unit: u32::MAX };
            let mut out = Queue::with_capacity(8);
            assert_eq!(Component::new(settings_with(model), &env, &mut out).err(), None);
        }
    }
}

/// The create fixture's first task, choosing `choice`.
fn create(choice: w::LlmChoice) -> w::Ask {
    let limits = fixtures::wire();
    let (w::Ask::Create(create), _) = fixtures::create_ask() else { panic!("create fixture") };
    let bytes = skein_codec::piece::split(&mut Reader::new(create.tasks.as_ref())).unwrap().unwrap();
    let mut parts = w::NewTask::decode(&limits, &mut Reader::new(&bytes)).unwrap();
    parts.llm = Some(choice);
    let task = parts;
    let mut out = Writer::new(
        usize::try_from(task.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    task.write(&jig_client_protocol_wire::CEILINGS, &mut out).unwrap();
    let tasks = fixtures::pieces(&[out.finish()]);
    w::Ask::Create(w::Create { project: fixtures::PROJECT, tasks })
}
/// An amendment changing only the task's choice.
fn amend(choice: w::LlmChoice) -> Box<w::Amend> {
    let mut change = fixtures::empty_amendment(None);
    change.llm = Some(choice);
    let parts = w::Amend { project: fixtures::PROJECT, task: 8, revision: None, change, reason: Box::new([]) };
    Box::new(parts)
}
/// The place and refusal the engine answers an ask with before the core sees it.
fn refused(ask: &w::Ask) -> (Option<u32>, w::Refusal) {
    let limits = fixtures::wire();
    let answer = translate::llm::refused(ask, &fixtures::models(), &limits).unwrap().unwrap();
    let w::Final::Refused(value) = fixtures::final_record(answer, &limits) else { panic!("refusal") };
    (value.at, value.refusal.clone())
}
fn named(model: &[u8], why: w::LlmWhy) -> w::Refusal {
    w::Refusal::Llm(w::RefusalLlm { model: model.into(), why })
}

#[test]
fn a_choice_naming_a_model_or_an_effort_configuration_lacks_is_refused_by_its_name() {
    let l = fixtures::wire();
    let models = fixtures::models();
    let unknown = create(fixtures::llm_choice(b"careless", None, b"quick"));
    assert_eq!(refused(&unknown), (None, named(b"careless", w::LlmWhy::Unconfigured)));
    let effort = w::Ask::Amend(amend(fixtures::llm_choice(b"careful", Some(b"medium"), b"quick")));
    assert_eq!(refused(&effort), (None, named(b"careful", w::LlmWhy::Effort)));
    let message = w::Message { project: fixtures::PROJECT, task: 8, words: b"words".as_slice().into() };
    let operations = [
        w::Operation::Message(message),
        w::Operation::Amend(amend(fixtures::llm_choice(b"careful", Some(b"high"), b"hasty"))),
    ];
    let compound = fixtures::compound(fixtures::PROJECT, &operations);
    assert_eq!(refused(&compound), (Some(1), named(b"hasty", w::LlmWhy::Unconfigured)));
    let configured = create(fixtures::careful_and_quick());
    assert!(translate::llm::refused(&configured, &models, &l).unwrap().is_none());
}

fn text(value: &[u8]) -> c::Text {
    c::Text::new(value.into(), fixtures::wire().model_effort_model).unwrap()
}
fn settings_template(main: c::ModelEffort, subagents: skein_lib::List<c::ModelEffort>) -> c::SettingItem {
    let mut item = jig_client_test_records::settings::settings_change().items.get(1).unwrap().clone();
    let c::SettingEdit::Set(set) = &mut item.edit else { panic!("set template") };
    let c::SettingValue::Template(template) = &mut set.value else { panic!("template") };
    template.llm = Some(c::LlmChoice { later: None, account: None, main: Some(main), subagents: Some(subagents) });
    item
}
fn settings_charter(model: &[u8], effort: &[u8], alternative: bool) -> c::SettingItem {
    let mut item = jig_client_test_records::settings::settings_change().items.get(0).unwrap().clone();
    let c::SettingEdit::Set(set) = &mut item.edit else { panic!("set charter") };
    let c::SettingValue::Charter(charter) = &mut set.value else { panic!("charter") };
    charter.model.name = text(b"careful");
    charter.model.effort = Some(text(b"high"));
    charter.alternatives = skein_lib::List::with_capacity(2);
    let mut bad = charter.model.clone();
    bad.name = text(model);
    bad.effort = Some(text(effort));
    if alternative {
        charter.alternatives.push(charter.model.clone()).unwrap();
        charter.alternatives.push(bad).unwrap();
    } else {
        charter.model = bad;
    }
    item
}
fn settings_requests(items: Box<[c::SettingItem]>) -> [w::Ask; 2] {
    let limits = fixtures::wire();
    let change =
        c::ChangeSettings { against: 5, items: skein_lib::List::from_boxed(items), running: c::Running::Stays };
    let change = jig_client_protocol_link::translate::settings::wire_change_settings(&change, &limits).unwrap();
    let proposal = w::Propose {
        project: 0,
        action: w::ProposeAction::Settings(w::ProposeSettings { against: 5, items: change.items.as_ref().into() }),
        reason: b"review settings".as_slice().into(),
    };
    [w::Ask::ChangeSettings(change), w::Ask::Propose(proposal)]
}

#[test]
fn every_settings_model_and_effort_is_refused_by_its_name() {
    use skein_lib::List;
    let good = c::ModelEffort { model: text(b"careful"), effort: Some(text(b"high")), speed: None };
    let bad = c::ModelEffort { model: text(b"careful"), effort: Some(text(b"unoffered")), speed: None };
    let unknown = c::ModelEffort { model: text(b"absent"), effort: Some(text(b"unoffered")), speed: None };
    let cases: [(_, Box<[c::SettingItem]>, _, _); 7] = [
        (
            "template main",
            Box::new([settings_template(bad.clone(), List::with_capacity(0))]),
            b"careful".as_slice(),
            w::LlmWhy::Effort,
        ),
        (
            "template subagent",
            Box::new([settings_template(good.clone(), List::from_boxed(Box::new([good.clone(), bad])))]),
            b"careful".as_slice(),
            w::LlmWhy::Effort,
        ),
        (
            "charter model",
            Box::new([settings_charter(b"careful", b"unoffered", false)]),
            b"careful".as_slice(),
            w::LlmWhy::Effort,
        ),
        (
            "later charter alternative",
            Box::new([settings_charter(b"careful", b"unoffered", true)]),
            b"careful".as_slice(),
            w::LlmWhy::Effort,
        ),
        (
            "later item",
            Box::new([
                settings_template(good, List::with_capacity(0)),
                settings_charter(b"quick", b"unoffered", false),
            ]),
            b"quick".as_slice(),
            w::LlmWhy::Effort,
        ),
        (
            "unconfigured template model with effort",
            Box::new([settings_template(unknown, List::with_capacity(0))]),
            b"absent".as_slice(),
            w::LlmWhy::Unconfigured,
        ),
        (
            "unconfigured charter model with effort",
            Box::new([settings_charter(b"absent", b"unoffered", false)]),
            b"absent".as_slice(),
            w::LlmWhy::Unconfigured,
        ),
    ];
    for (place, items, model, why) in cases {
        for ask in settings_requests(items) {
            assert_eq!(refused(&ask), (None, named(model, why.clone())), "{place}: {ask:?}");
        }
    }
}

#[test]
fn an_amended_choice_reaches_the_people_child_in_configuration_s_order() {
    let l = fixtures::wire();
    let ask = w::Ask::Amend(amend(fixtures::careful_and_quick()));
    let intent = translate::asks::ask(ask, &fixtures::models(), &l).unwrap();
    let Some(jig_domain_people::operations::Op::Amend {
        change: jig_domain_people::operations::Amending::People { amendment, .. },
        ..
    }) = intent.single()
    else {
        panic!("amendment")
    };
    let expected = p::LlmChoice {
        later: None,
        account: None,
        main: Some(p::ModelEffort { model: 0, effort: Some(1), speed: None }),
        subagents: Some(Box::new([p::ModelEffort { model: 1, effort: None, speed: None }])),
    };
    assert_eq!(amendment.llm, Some(expected));
}

#[test]
fn a_model_the_core_refuses_is_named_by_configuration() {
    let l = fixtures::wire();
    let reply = p::Reply::Outcome(p::Outcome::refused(p::Refusal::Llm { model: 1, why: p::LlmWhy::Charter }));
    let w::Final::Refused(value) = fixtures::translated(&reply, &l) else { panic!("refusal") };
    assert_eq!((&value.refusal), &named(b"quick", w::LlmWhy::Charter));
    let past = p::Reply::Outcome(p::Outcome::refused(p::Refusal::Llm { model: 2, why: p::LlmWhy::Authority }));
    assert_eq!(
        translate::answers::answer(&past, &fixtures::models(), &l),
        Err(w::Problem { path: w::paths::REFUSAL_LLM_MODEL, reason: skein_codec::Reason::Bound })
    );
}

fn selector_ask(names: &[&[u8]]) -> w::Ask {
    let (w::Ask::ChangePolicy(ask), _) = fixtures::authority_ask() else { panic!("role edit") };
    let mut ask = ask;
    let w::PolicyEdit::Role(role) = ask.edit else { panic!("role") };
    let mut role = role;
    let mut value = role.value;
    let mut authority = value.authority;
    let mut rows = skein_lib::List::with_capacity(u32::try_from(names.len()).unwrap());
    for name in names {
        rows.push(Box::from(*name)).unwrap();
    }
    authority.models = Some(w::ModelSet::Names(w::ModelSetNames { names: rows }));
    value.authority = authority;
    role.value = value;
    ask.edit = w::PolicyEdit::Role(role);
    w::Ask::ChangePolicy(ask)
}
#[test]
fn original_selector_names_are_canonical_and_unknowns_reach_retained_key_lookup() {
    let models = fixtures::models();
    let a = translate::asks::named(selector_ask(&[b"quick", b"careful"]), &models, &w::CEILINGS).unwrap();
    let b = translate::asks::named(selector_ask(&[b"careful", b"quick"]), &models, &w::CEILINGS).unwrap();
    assert_eq!(a.0, b.0);
    assert_eq!(a.1, b.1);
    let unknown = translate::asks::named(selector_ask(&[b"removed"]), &models, &w::CEILINGS).unwrap();
    assert_eq!(unknown.1.as_ref(), &[Box::<[u8]>::from(b"removed".as_slice())]);
    for names in [&[b"quick".as_slice(), b"quick".as_slice()][..], &[b"".as_slice()][..]] {
        translate::asks::named(selector_ask(names), &models, &w::CEILINGS).expect_err("invalid selector");
    }
}

#[test]
fn an_explicit_account_reaches_the_people_child() {
    let l = fixtures::wire();
    let mut choice = fixtures::careful_and_quick();
    choice.account = Some(42);
    let ask = w::Ask::Amend(amend(choice));
    let intent = translate::asks::ask(ask, &fixtures::models(), &l).unwrap();
    let Some(jig_domain_people::operations::Op::Amend {
        change: jig_domain_people::operations::Amending::People { amendment, .. },
        ..
    }) = intent.single()
    else {
        panic!("amendment")
    };
    assert_eq!(amendment.llm.as_ref().unwrap().account, Some(42));
}

#[test]
fn task_documents_keep_the_claimed_account_separate_from_the_preference() {
    let l = fixtures::wire();
    let mut task = fixtures::task_with_hold();
    let mut preferred = task_choice();
    preferred.account = Some(42);
    task.llm = Some(preferred);
    task.kept_account = Some(41);
    task.run_wait = Some(jig_domain_core_vocabulary::documents::TaskRunWait::Account {
        account: Some(41),
        source: Some(91),
        why: jig_domain_core_vocabulary::documents::TaskWaitWhy::Source(
            jig_domain_core_vocabulary::documents::TaskSourceState::Limited { until: None },
        ),
    });
    let record = translate::task::document(&task, &fixtures::models(), &l).unwrap();
    assert_eq!(record.llm.as_ref().unwrap().account, Some(42));
    assert_eq!(record.kept_account, Some(41));
    let Some(w::TaskRunWait::Account(wait)) = &record.run_wait else { panic!("account wait") };
    assert_eq!((wait.account, wait.source), (Some(41), Some(91)));
    let w::TaskWaitWhy::Source(reason) = &wait.why else { panic!("source wait") };
    let w::TaskSourceState::Limited(limited) = &reason.state else { panic!("limited") };
    assert_eq!(limited.until, None);
}

#[test]
fn an_untooled_wait_keeps_its_account_source_and_worker() {
    use jig_domain_core_vocabulary::documents as d;
    let wait =
        d::TaskRunWait::Account { account: Some(4), source: Some(7), why: d::TaskWaitWhy::Untooled { worker: 2 } };
    let wire = translate::task_wait::waiting(Some(wait)).unwrap();
    assert_eq!(w::VERSION, 44);
    let w::TaskRunWait::Account(row) = wire else { panic!("account wait") };
    assert_eq!((row.account, row.source), (Some(4), Some(7)));
    let w::TaskWaitWhy::Untooled(why) = &row.why else { panic!("untooled wait") };
    assert_eq!(why.worker, 2);
}

#[test]
fn an_account_refusal_preserves_its_number() {
    let l = fixtures::wire();
    for why in [p::AccountWhy::Unknown, p::AccountWhy::Provider, p::AccountWhy::Uses, p::AccountWhy::Limited] {
        let reply = p::Reply::Outcome(p::Outcome::refused(p::Refusal::Account { account: 42, why }));
        let w::Final::Refused(value) = fixtures::translated(&reply, &l) else { panic!("refusal") };
        let w::Refusal::Account(account) = &value.refusal else { panic!("typed account refusal") };
        assert_eq!(account.account, 42);
    }
}

fn assert_task_refusal_round_trip(
    source: jig_domain_core_vocabulary::documents::TaskWaitRefused,
    expected: jig_client_domain::contract::TaskWaitRefused,
) {
    use jig_client_domain::contract as c;
    use jig_domain_core_vocabulary::documents as d;
    let limits = fixtures::wire_limits();
    let client_limits = fixtures::client_limits();
    let mut task = fixtures::task_with_hold();
    task.run_wait = Some(d::TaskRunWait::Refused(source));
    match (source, expected) {
        (d::TaskWaitRefused::Hello { why, .. }, c::TaskWaitRefused::Hello { why: expected, .. }) => {
            let mut deployment = fixtures::deployment_document();
            deployment.hello_refusals.get_mut(0).unwrap().why = why;
            let record = translate::deployment::document(&deployment, &limits).unwrap();
            let mut writer = Writer::new(
                usize::try_from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
            );
            record.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
            let bytes = writer.finish();
            let decoded = w::Deployment::decode(&limits, &mut Reader::new(&bytes)).unwrap();
            let client = jig_client_protocol_link::translate::documents::deployment(decoded, &client_limits).unwrap();
            assert_eq!(client.hello_refusals.get(0).unwrap().why, expected);
        }
        (d::TaskWaitRefused::Bounds { .. }, c::TaskWaitRefused::Bounds { .. })
        | (d::TaskWaitRefused::Job { .. }, c::TaskWaitRefused::Job { .. }) => {}
        _ => panic!("matching refusal shapes"),
    }
    let record = translate::task::document(&task, &[], &limits).unwrap();
    let mut writer = Writer::new(
        usize::try_from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    record.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
    let bytes = writer.finish();
    assert!(
        u64::from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            <= w::Task::encoded_bound(&limits).unwrap()
    );
    let decoded = w::Task::decode(&limits, &mut Reader::new(&bytes)).unwrap();
    assert_eq!(decoded, record);
    let client = jig_client_protocol_link::translate::documents::task(decoded, &client_limits).unwrap();
    assert_eq!(client.run_wait, Some(c::TaskRunWait::Refused(expected)));
    assert_eq!(client.project, task.project);
    assert_eq!(client.chip.task, task.chip.number);
}

#[test]
fn hello_refusals_reuse_the_deployment_context_through_server_bytes_and_client_tasks() {
    use jig_client_domain::contract as c;
    use jig_domain_core_vocabulary::documents as d;
    use jig_domain_fleet as fleet;
    use skein_lib::{Duration, Wall};
    for (why, expected) in [
        (
            fleet::HelloRefusal::Agent { why: fleet::AgentShortfall::Turns { charter: 17 } },
            c::HelloRefusal::Agent { why: c::AgentShortfall::Turns { charter: 17 } },
        ),
        (
            fleet::HelloRefusal::Agent { why: fleet::AgentShortfall::Window { charter: 17, model: 2 } },
            c::HelloRefusal::Agent { why: c::AgentShortfall::Window { charter: 17, model: 2 } },
        ),
        (
            fleet::HelloRefusal::StopBound { grace: Duration::from_secs(10) },
            c::HelloRefusal::StopBound { grace: Duration::from_secs(10) },
        ),
        (fleet::HelloRefusal::JobKinds, c::HelloRefusal::JobKinds),
        (fleet::HelloRefusal::Position { worker: 7 }, c::HelloRefusal::Position { worker: 7 }),
        (fleet::HelloRefusal::Workers { limit: 3 }, c::HelloRefusal::Workers { limit: 3 }),
        (
            fleet::HelloRefusal::Agent { why: fleet::AgentShortfall::Time { charter: 19 } },
            c::HelloRefusal::Agent { why: c::AgentShortfall::Time { charter: 19 } },
        ),
        (
            fleet::HelloRefusal::Agent { why: fleet::AgentShortfall::Waiting { charter: 23 } },
            c::HelloRefusal::Agent { why: c::AgentShortfall::Waiting { charter: 23 } },
        ),
    ] {
        for (kind, client_kind) in
            [(fleet::HostKind::Engine, c::HostKind::Engine), (fleet::HostKind::Worker, c::HostKind::Worker)]
        {
            assert_task_refusal_round_trip(
                d::TaskWaitRefused::Hello { kind, at: Wall::from_nanos(1234), why, figures: None },
                c::TaskWaitRefused::Hello {
                    kind: client_kind,
                    at: Wall::from_nanos(1234),
                    why: expected,
                    figures: None,
                },
            );
        }
    }
    for (source, expected) in [
        (
            d::TaskWaitRefused::Hello {
                kind: fleet::HostKind::Worker,
                at: Wall::EPOCH,
                why: fleet::HelloRefusal::Agent { why: fleet::AgentShortfall::Turns { charter: 17 } },
                figures: Some(fleet::Figures { required: 100_000, offered: 800 }),
            },
            c::TaskWaitRefused::Hello {
                kind: c::HostKind::Worker,
                at: Wall::EPOCH,
                why: c::HelloRefusal::Agent { why: c::AgentShortfall::Turns { charter: 17 } },
                figures: Some(c::Figures { required: 100_000, offered: 800 }),
            },
        ),
        (
            d::TaskWaitRefused::Bounds {
                kind: fleet::HostKind::Worker,
                why: Some(fleet::AgentShortfall::Turns { charter: 17 }),
                figures: Some(fleet::Figures { required: 100_000, offered: 1000 }),
            },
            c::TaskWaitRefused::Bounds {
                kind: c::HostKind::Worker,
                why: Some(c::AgentShortfall::Turns { charter: 17 }),
                figures: Some(c::Figures { required: 100_000, offered: 1000 }),
            },
        ),
        (
            d::TaskWaitRefused::Bounds { kind: fleet::HostKind::Engine, why: None, figures: None },
            c::TaskWaitRefused::Bounds { kind: c::HostKind::Engine, why: None, figures: None },
        ),
    ] {
        assert_task_refusal_round_trip(source, expected);
    }
}

#[test]
fn checks_refusal_preserves_charter_through_server_bytes_and_client_tasks() {
    use jig_client_domain::contract as c;
    use jig_domain_core_vocabulary::documents as d;
    use jig_domain_fleet as fleet;
    let at = skein_lib::Wall::from_nanos(1234);
    assert_task_refusal_round_trip(
        d::TaskWaitRefused::Hello {
            kind: fleet::HostKind::Worker,
            at,
            why: fleet::HelloRefusal::Agent { why: fleet::AgentShortfall::Checks { charter: 2 } },
            figures: None,
        },
        c::TaskWaitRefused::Hello {
            kind: c::HostKind::Worker,
            at,
            why: c::HelloRefusal::Agent { why: c::AgentShortfall::Checks { charter: 2 } },
            figures: None,
        },
    );
}

#[test]
fn job_refusals_round_trip_in_task_bytes_at_the_frozen_version() {
    use jig_client_domain::contract as c;
    use jig_domain_core_vocabulary::documents as d;
    use jig_domain_fleet as f;
    assert_eq!(w::VERSION, 44);
    for (worker, short, expected) in [
        (Some(2), Some(f::JobShortfall { why: f::JobShort::Kind, figures: None }), c::JobWhy::Short(c::JobShort::Kind)),
        (
            Some(2),
            Some(f::JobShortfall {
                why: f::JobShort::Spec,
                figures: Some(f::Figures { required: 16384, offered: 1024 }),
            }),
            c::JobWhy::Short(c::JobShort::Spec),
        ),
        (
            None,
            Some(f::JobShortfall {
                why: f::JobShort::Result,
                figures: Some(f::Figures { required: 512, offered: 256 }),
            }),
            c::JobWhy::Short(c::JobShort::Result),
        ),
        (
            Some(2),
            Some(f::JobShortfall {
                why: f::JobShort::Deadline,
                figures: Some(f::Figures { required: 1_800_000, offered: 600_000 }),
            }),
            c::JobWhy::Short(c::JobShort::Deadline),
        ),
        (Some(2), None, c::JobWhy::Untranslated),
    ] {
        let client_figures = match short {
            Some(f::JobShortfall { figures: Some(f::Figures { required, offered }), .. }) => {
                Some(c::Figures { required, offered })
            }
            Some(f::JobShortfall { figures: None, .. }) | None => None,
        };
        assert_task_refusal_round_trip(
            d::TaskWaitRefused::Job { kind: 4, refusal: f::JobRefusal { worker, short } },
            c::TaskWaitRefused::Job { worker, kind: 4, why: expected, figures: client_figures },
        );
    }
}

#[test]
fn a_worker_wait_crosses_task_bytes_with_its_wall_nanoseconds() {
    use jig_client_domain::contract as c;
    use jig_domain_core_vocabulary::documents as d;
    use skein_lib::Wall;
    let limits = fixtures::wire_limits();
    let mut task = fixtures::task_with_hold();
    let until = Wall::from_nanos(63_600_000_000_001);
    task.run_wait = Some(d::TaskRunWait::Worker { worker: 2, until });
    let record = translate::task::document(&task, &[], &limits).unwrap();
    assert_eq!(record.run_wait, Some(w::TaskRunWait::Worker(w::TaskWaitWorker { worker: 2, until: until.as_nanos() })));
    let bytes = record.encode(&limits).unwrap();
    let decoded = w::Task::decode(&limits, &mut Reader::new(&bytes)).unwrap();
    let client = jig_client_protocol_link::translate::documents::task(decoded, &fixtures::client_limits()).unwrap();
    assert_eq!(client.run_wait, Some(c::TaskRunWait::Worker { worker: 2, until }));
}

#[test]
fn new_tasks_and_amendments_preserve_left_and_empty_members() {
    use jig_domain_people::operations::{Amending, Batch, Op};
    let models = fixtures::models();
    let limits = fixtures::wire();
    for (subagents, expected_subagents) in
        [(None, None), (Some(skein_lib::List::with_capacity(0)), Some(Box::default()))]
    {
        let expected = p::LlmChoice {
            account: None,
            main: None,
            subagents: expected_subagents,
            later: Some(p::LlmLater { main: None, subagents: None }),
        };
        let choice = w::LlmChoice {
            account: None,
            main: None,
            subagents,
            later: Some(w::LlmLater { main: None, subagents: None }),
        };
        let created = translate::asks::ask(create(choice.clone()), &models, &limits).unwrap();
        let Some(Op::Create { batch: Batch::People(batch) }) = created.single() else { panic!("create") };
        assert_eq!(batch[0].llm.as_ref(), Some(&expected));
        let amended = translate::asks::ask(w::Ask::Amend(amend(choice)), &models, &limits).unwrap();
        let Some(Op::Amend { change: Amending::People { amendment, .. }, .. }) = amended.single() else {
            panic!("amend")
        };
        assert_eq!(amendment.llm.as_ref(), Some(&expected));
    }
}

#[test]
fn a_decision_naming_nothing_keeps_its_choice() {
    let value = t::Line::Decided {
        revision: 5,
        proposal: None,
        llm: Some(Box::new(t::DecidedLlm { account: None, main: None, subagents: None, later: None })),
    };
    assert_eq!(
        translate::activity::activity_to_record(&value).unwrap(),
        w::Activity::Decided(w::ActivityDecided {
            revision: 5,
            proposal: None,
            llm: Some(w::LlmChoice { account: None, main: None, subagents: None, later: None }),
        })
    );
}

#[test]
fn a_partial_template_choice_round_trips_from_settings_to_me() {
    use jig_domain_core_vocabulary::settings::{Edit, Value};
    use skein_lib::List;
    let models = fixtures::models();
    let limits = fixtures::wire();
    let main = c::ModelEffort { model: text(b"careful"), effort: Some(text(b"high")), speed: None };
    let mut item = settings_template(main, List::with_capacity(0));
    let c::SettingEdit::Set(set) = &mut item.edit else { panic!("set") };
    let c::SettingValue::Template(template) = &mut set.value else { panic!("template") };
    let choice = template.llm.as_mut().unwrap();
    choice.later = Some(c::LlmLater { main: choice.main.take(), subagents: None });
    let expected = choice.clone();
    let [w::Ask::ChangeSettings(request), _] = settings_requests(Box::new([item])) else { panic!("settings change") };
    let change = translate::settings::change(request, &models, &limits).unwrap();
    let Edit::Set(Value::Template(template)) = &change.items[0].edit else { panic!("translated template") };
    assert_eq!(
        template.llm,
        Some(t::LlmChoice {
            account: None,
            main: None,
            subagents: Some(Box::default()),
            later: Some(t::LlmLater {
                main: Some(t::ModelEffort { model: 0, effort: Some(1), speed: None }),
                subagents: None
            }),
        })
    );
    let mut frame = fixtures::frame_two_projects();
    frame.projects.get_mut(0).unwrap().templates = List::from_boxed(Box::new([template.as_ref().clone()]));
    let record = translate::owner::frame(&frame, fixtures::SIGN_IN_EXPIRES, &models, &limits).unwrap();
    let me = jig_client_protocol_link::translate::documents::frame(record, &fixtures::client_limits()).unwrap();
    let templates = &me.projects.get(0).unwrap().templates;
    assert_eq!(templates.get(0).unwrap().llm, Some(expected));
}

#[test]
fn refusal_checks_only_named_members_in_a_partial_choice() {
    let mut choice = w::LlmChoice {
        account: None,
        main: None,
        subagents: None,
        later: Some(w::LlmLater { main: None, subagents: None }),
    };
    assert_eq!(translate::llm::refused(&create(choice.clone()), &[], &fixtures::wire()).unwrap(), None);
    choice.later.as_mut().unwrap().subagents = fixtures::llm_choice(b"careful", None, b"absent").subagents;
    assert_eq!(refused(&w::Ask::Amend(amend(choice))), (None, named(b"absent", w::LlmWhy::Unconfigured)));
}
