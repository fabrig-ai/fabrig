//! Engine admission of a measured charter (jig/docs/design/domain/engine/peers.md, 5.1).
use crate::engine::host::Assemble;
use crate::engine::{self, Engine, Event, Peer, Request, party};
use crate::settings::charter_room::{Cost, Fixed, HostPart, Measure, Refusal, Rendered, RenderedText};
use crate::settings::{self as s, Edit, Item, Setting, Value};
use crate::tests::*;
use jig_domain_contract::requests::ApplicationScope;

const CHARTER: u32 = 1;
const TARGET: u32 = 2;
const REPLY: Token = Token::new(91);
const LEAST: u64 = 2_048;
const TEXT: &[u8] = b"review the chosen changes";
const TEXT_BYTES: u64 = 25;
const MODEL_BYTES: u64 = 8;
const FIXED: u64 = MODEL_BYTES + TEXT_BYTES;
const RENDERED: u64 = LEAST + TEXT_BYTES + 2;
const SIZING: HostPart = HostPart {
    bound: Some(RENDERED),
    allowance: u64::MAX,
    least_brief: LEAST,
    fixed: Cost::ZERO,
    model: Cost::ZERO,
    more: Cost::ZERO,
    speed: Cost::ZERO,
    speed_alias: Cost::ZERO,
    always: Cost::ZERO,
    families: [Cost::ZERO; 12],
    asking: Cost::ZERO,
    asking_settings: Cost::ZERO,
    declaration_override: None,
    inspect: 0,
    modify: 0,
    shell: 0,
    agents: 0,
    floor: Cost::ZERO,
    text: RenderedText {
        instructions_end: 2,
        instructions_end_after_newline: 1,
        alternatives_frame: 31,
        alternative_name_frame: 2,
        alternative_separator: 2,
        last_alternative_separator: 4,
    },
};

fn fixture(room: &HostPart, linked: bool) -> (Engine, Env<Limits>) {
    fixture_with_notices(room, linked, false)
}

fn fixture_with_notices(room: &HostPart, linked: bool, notices: bool) -> (Engine, Env<Limits>) {
    let mut configured = config(41);
    configured.defaults.charters[0].policy.instructions = b"work".as_slice().into();
    configured.charter_admission = Some(*room);
    let mut limits = limits();
    limits.people.projects = 2;
    limits.people.requests = 8;
    if linked {
        limits.tasks.charters = 2;
        configured.defaults.charters[0].policy.shell = false;
        let mut target = configured.defaults.charters[0].clone();
        target.number = TARGET;
        target.policy.instructions = TEXT.into();
        configured.defaults.charters = Box::new([configured.defaults.charters[0].clone(), target]);
        configured.charter_capabilities = Some(s::CharterCapabilities { source: CHARTER, target: TARGET });
    }
    let mut declarations = empty_declarations(&configured);
    declarations[0].judges_entrances = notices;
    declarations[0].settings_revisions = notices;
    let mut core = core_with_declarations(configured, &limits, &declarations);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let identity = core.people.identity(1).unwrap().clone();
    restore_owner(&mut core, &env, identity);
    (Engine::from_core(core), env)
}

fn restore_owner(core: &mut Core, env: &Env<Limits>, identity: people::Identity) {
    core.people = people::Domain::new(
        &env.limits.people,
        Box::new([]),
        core.settings.configured().deployment_provider,
        Box::new([]),
    );
    core.people.start_restore(env.wall);
    let people_env = env.with(env.limits.people);
    for record in [
        people::Stored::Person { number: 1, identity },
        people::Stored::SignIn { number: 10, person: 1, expires: Wall::from_nanos(Duration::from_secs(60).as_nanos()) },
        people::Stored::Roles {
            project: people::DEPLOYMENT,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
        },
        people::Stored::Roles {
            project: 1,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
        },
    ] {
        people::step(&mut core.people, &people_env, people::Event::Restore { record }, &mut Queue::uncapped());
    }
    finish_people(&mut core.people, &people_env);
}

fn charter_item(charter: Charter) -> Item {
    Item { setting: Setting::Charter(charter.number), edit: Edit::Set(Value::Charter(Box::new(charter))) }
}

fn candidate(core: &Core, short: bool) -> Charter {
    let mut charter = core.settings.current().charter(CHARTER).unwrap().clone();
    charter.policy.instructions = if short { b"review the chosen changes!".as_slice() } else { TEXT }.into();
    charter
}

fn party_edit(engine: &mut Engine, env: &Env<Limits>, item: Item, propose: bool) -> Queue<Request> {
    let against = engine.core.settings.current().newest();
    let (op, carrying) = if propose {
        s::Proposed { against, items: Box::new([item]), reason: b"review".as_slice().into() }.into_act_parts()
    } else {
        let items: Box<[Item]> = Box::new([item]);
        let projects = s::application::projects(&items);
        (
            ops::Op::ChangeSettings { against, digest: [1; 32], projects },
            Carrying::Settings(Box::new(s::Change { against, items, running: s::Running::Stays })),
        )
    };
    let mut out = Queue::uncapped();
    engine::step(
        engine,
        env,
        Event::Party(party::In::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(REPLY), sign_in: 10, key: [1; 16] },
                ApplicationScope::Deployment,
                op,
            )),
            carrying: Some(carrying),
            models: Box::new([]),
        }),
        &mut out,
    );
    out
}

fn assert_party_refused(mut out: Queue<Request>, expected: Refusal) {
    let Some(Request::Now(Peer::Party(party::Out::CharterRoom { to, at, setting, failure }))) = out.pop() else {
        panic!("typed settings refusal, not a settings decision: {out:?}")
    };
    assert_eq!(to, ReplyTo::new(REPLY));
    assert_eq!((at, setting, failure), (0, Setting::Charter(CHARTER), expected));
    assert!(out.is_empty(), "a room refusal writes nothing");
}

fn rendered_short(charter: u32, least_brief: u64, room: u64) -> Refusal {
    Refusal::Rendered(Rendered {
        charter,
        wake: tasks::Reasons(tasks::Reasons::ALL.0 & !tasks::Reasons::NOTHING_AWAITED.0),
        room,
        bound: RENDERED,
        least_brief,
    })
}

#[test]
fn party_edits_fit_at_each_charter_room_boundary() {
    const FLOOR: u64 = 7;
    for (sizing, failure) in [
        (SIZING, rendered_short(CHARTER, LEAST, LEAST - 1)),
        fixed_case(Measure::Owned, 0),
        fixed_case(Measure::Encoded, 0),
        fixed_case(Measure::Owned, FLOOR),
        fixed_case(Measure::Encoded, FLOOR),
    ] {
        let (mut engine, env) = fixture(&sizing, false);
        let too_long = charter_item(candidate(&engine.core, true));
        assert_party_refused(party_edit(&mut engine, &env, too_long, false), failure);
        let just_fits = charter_item(candidate(&engine.core, false));
        let out = party_edit(&mut engine, &env, just_fits, false);
        assert_eq!(
            engine.core.settings.current().charter(CHARTER).unwrap().policy.instructions.as_ref(),
            TEXT,
            "{out:?}"
        );
    }
}

fn fixed_case(measure: Measure, floor: u64) -> (HostPart, Refusal) {
    const FRAME: u64 = 100;
    let (fixed, floors) = match measure {
        Measure::Owned => (Cost { owned: FRAME, ..Cost::ZERO }, Cost { owned: floor, ..Cost::ZERO }),
        Measure::Encoded => (Cost { encoded: FRAME, ..Cost::ZERO }, Cost { encoded: floor, ..Cost::ZERO }),
    };
    let allowance = (FIXED + FRAME).checked_add(floor).unwrap();
    (
        HostPart { bound: None, allowance, fixed, floor: floors, ..SIZING },
        Refusal::Fixed(Fixed {
            charter: CHARTER,
            wake: tasks::Reasons(tasks::Reasons::ALL.0 & !tasks::Reasons::NOTHING_AWAITED.0),
            measure,
            bytes: FIXED + FRAME + 1,
            allowance,
            floor,
        }),
    )
}

#[test]
fn a_party_proposal_checks_the_linked_charter_when_only_the_source_changes() {
    let (mut engine, env) = fixture(&HostPart { shell: 1, ..SIZING }, true);
    let mut source = engine.core.settings.current().charter(CHARTER).unwrap().clone();
    source.policy.shell = true;
    let out = party_edit(&mut engine, &env, charter_item(source), true);
    assert_party_refused(out, rendered_short(TARGET, LEAST, LEAST - 1));
    assert!(!engine.core.settings.current().charter(CHARTER).unwrap().policy.shell);
}

#[test]
fn the_configured_least_brief_room_can_refuse_an_edit_the_default_accepts() {
    let (mut engine, env) = fixture(&HostPart { least_brief: LEAST + 1, ..SIZING }, false);
    let at_default = charter_item(candidate(&engine.core, false));
    assert_party_refused(party_edit(&mut engine, &env, at_default, false), rendered_short(CHARTER, LEAST + 1, LEAST));
}

#[test]
fn a_run_proposal_refused_for_room_releases_its_unrecorded_call() {
    let mut configured = config(41);
    configured.charter_admission = Some(SIZING);
    let (mut core, limits) = watch_core_with_config(configured);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let key = CallKey { task: 1, attempt: 7, completion: 1, position: 1 };
    // Enter the proposal decision with the named place an authorized run holds.
    assert!(core.calls.reserve_call(key, CallHolder::Routed));
    let change = s::Proposed {
        against: core.settings.current().newest(),
        reason: b"review".as_slice().into(),
        items: Box::new([charter_item(candidate(&core, true))]),
    };
    let mut work = Queue::uncapped();
    let mut out =
        crate::routing::settings::dispatch::propose_run(&mut core, &env, &mut work, ReplyTo::new(REPLY), key, change);
    let Some(Output::Port(Request::Now(Peer::Hosting(Assemble::CharterRoom { to, key: answered, failure })))) =
        out.pop()
    else {
        panic!("typed room refusal, not a proposal decision: {out:?}")
    };
    assert_eq!(to, ReplyTo::new(REPLY));
    assert_eq!((answered, failure), (key, rendered_short(CHARTER, LEAST, LEAST - 1)));
    assert!(core.calls.owner(key).is_none());
    assert!(core.calls.decision(key).is_none());
    assert!(work.is_empty());
    assert!(out.is_empty(), "a room refusal keeps no proposal or call");
}

fn restoring(configured: Config, stored_words: &[u8]) -> (Core, Env<Limits>) {
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits() };
    let mut core = new_core(configured, &env.limits).unwrap();
    let _start = core.start_begin(false, env.wall);
    let mut header = core.counters.deployment();
    header.commits = 1;
    assert_eq!(core.restore_core(CoreRecord::Deployment(header), &env.limits), Restored::Deployment { commits: 1 });
    let mut defaults = List::with_capacity(core.settings.current().defaults.len());
    for (&setting, default) in &core.settings.current().defaults {
        let mut default = default.clone();
        if let Value::Charter(charter) = &mut default.value {
            charter.policy.instructions = stored_words.into();
        }
        defaults.push(s::Record::Default { setting, default }).unwrap();
    }
    for row in defaults.into_boxed() {
        assert!(core.restore_setting(row, &env.limits));
    }
    assert!(core.restore_setting(
        s::Record::Revision {
            history: false,
            revision: s::Revision {
                head: core.settings.current().newest_head().clone(),
                items: Box::new([]),
                applications: Box::new([])
            },
        },
        &env.limits,
    ));
    assert!(core.restore_setting(s::Record::Extent { oldest: 1, keys: 1 }, &env.limits));
    (core, env)
}

fn restore_overlay(core: &mut Core, limits: &Limits, overlay: s::Overlay) {
    assert!(core.restore_setting(
        s::Record::Changed {
            setting: Setting::Charter(CHARTER),
            changed: s::Changed { revision: 1, value: Some(Value::Overlay(Box::new(overlay))) },
        },
        limits,
    ));
}

#[test]
fn start_checks_an_overlay_against_the_supplied_default_not_the_stored_one() {
    use crate::start::{Action, Failure, Phase};
    // The overlay appends a blank line after the default text. Only this
    // release's default and the stored overlay together cross the bound.
    let mut configured = config(41);
    configured.charter_admission = Some(SIZING);
    configured.defaults.charters[0].policy.instructions = TEXT.into();
    let (mut core, env) = restoring(configured, b"work");
    restore_overlay(&mut core, &env.limits, s::Overlay { instructions: b"a".as_slice().into(), ..s::Overlay::empty() });
    let action = core.start_done(&env, Phase::LoadCore, &mut Queue::uncapped());
    let Action::Refused(Failure::CharterRoom(failure)) = action else { panic!("typed start refusal: {action:?}") };
    assert_eq!(failure, rendered_short(CHARTER, LEAST, LEAST - 3));
}

#[test]
fn restore_checks_the_overlaid_offer_and_reset_checks_the_default() {
    use crate::start::{Action, Phase};
    const OFFER: u64 = 5;
    let room = HostPart {
        bound: None,
        allowance: FIXED + LEAST,
        floor: Cost { owned: LEAST, ..Cost::ZERO },
        more: Cost { owned: OFFER, ..Cost::ZERO },
        ..SIZING
    };
    let mut configured = config(41);
    configured.charter_admission = Some(room);
    configured.defaults.charters[0].rest = true;
    configured.defaults.charters[0].policy.agents = true;
    configured.defaults.charters[0].policy.instructions = TEXT.into();
    let identity = people::Identity {
        key: configured.owners[0].identity.clone(),
        login: b"owner".as_slice().into(),
        name: b"Owner".as_slice().into(),
    };
    let (mut core, mut env) = restoring(configured, TEXT);
    env.limits.run_bytes = 4_096;
    let mut extra = s::catalogue::entries(core.settings.current())[0].clone();
    extra.number = s::STOCK_NUMBERS + 1;
    extra.source = s::catalogue::ModelSource::Person;
    extra.model.name = b"not-priced".as_slice().into();
    assert!(core.restore_setting(
        s::Record::Changed {
            setting: Setting::Model(extra.number),
            changed: s::Changed { revision: 1, value: Some(Value::Model(Box::new(extra))) },
        },
        &env.limits,
    ));
    restore_overlay(&mut core, &env.limits, s::Overlay { rest: Some(false), ..s::Overlay::empty() });

    let action = core.start_done(&env, Phase::LoadCore, &mut Queue::uncapped());
    let Action::Step(_) = action else { panic!("restored overlay fits: {action:?}") };
    let setting = Setting::Charter(CHARTER);
    let reset = Item { setting, edit: Edit::Reset };
    assert_eq!(
        core.charter_room_edit(&env.limits, core::slice::from_ref(&reset)),
        Some((
            0,
            setting,
            Refusal::Fixed(Fixed {
                charter: CHARTER,
                wake: tasks::Reasons(tasks::Reasons::ALL.0 & !tasks::Reasons::NOTHING_AWAITED.0),
                measure: Measure::Owned,
                bytes: FIXED + OFFER,
                allowance: room.allowance,
                floor: LEAST,
            })
        ))
    );
    restore_owner(&mut core, &env, identity);
    let key = (Proposer::Party(1), 1);
    core.settings
        .insert_proposal(
            key,
            s::Proposal {
                against: core.settings.current().newest(),
                items: Box::new([reset]),
                applications: Box::new([]),
                key: None,
            },
        )
        .unwrap();
    let mut work = Queue::uncapped();
    let mut routed = crate::routing::party::dispatch::Routed::new(&mut work);
    let accepted =
        crate::routing::settings::dispatch::accept(&mut core, &env, &mut routed, 1, REPLY, key, people::Running::Stays);
    let Err(people::Refusal::Judged { at: 0, setting: Setting::Charter(CHARTER), .. }) = accepted else {
        panic!("proposal reset is refused: {accepted:?}");
    };
}

#[test]
fn an_accepted_revision_tells_its_charter_facts_before_the_connector_revision() {
    use crate::engine::application;
    let (mut engine, env) = fixture_with_notices(&SIZING, false, true);
    let overlay = s::Overlay { instructions: b"review".as_slice().into(), ..s::Overlay::empty() };
    let charter = s::overlaid(engine.core.settings.current().charter(CHARTER).unwrap(), &overlay);
    let item = Item { setting: Setting::Charter(CHARTER), edit: Edit::Set(Value::Overlay(Box::new(overlay.clone()))) };
    let mut asked = party_edit(&mut engine, &env, item, false);
    let Some(Request::AskApplication(ask)) = asked.pop() else { panic!("the entrance asks") };
    assert!(asked.is_empty());
    engine::step(
        &mut engine,
        &env,
        Event::Application(application::In::EntranceJudged {
            reply: ask.reply,
            verdict: application::ActVerdict::Accept,
        }),
        &mut asked,
    );
    let mut told = false;
    let mut revision = false;
    for output in &asked {
        if let Request::Now(Peer::Application(application::Out::SettingsHead { revision: 2, charters, .. })) = output {
            assert!(!told && !revision, "the early head comes before the connector revision");
            let [facts] = charters.as_ref() else { panic!("one current charter: {charters:?}") };
            assert_eq!(facts.made, charter);
            assert_eq!(facts.offered.as_deref(), Some(&charter));
            assert_eq!(facts.overlay.as_deref(), Some(&overlay));
            told = true;
        }
        if let Request::Ask(
            _,
            jig_domain_contract::Ask::Settings(jig_domain_contract::settings::Ask::Revision { .. }),
        ) = output
        {
            revision = true;
        }
    }
    assert!(told && revision, "the head and later revision tell the connector: {asked:?}");
}
