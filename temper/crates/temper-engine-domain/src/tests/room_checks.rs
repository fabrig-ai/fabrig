//! Charter values are checked before reaching the core
//! (temper/docs/design/domain/agent/tools.md).
use super::resume_fixture;
use crate::room::{BRIEF_ROOM, Cost, HostPart, Measure, Refusal, Short, Unfit, WAKES, Wake};
use crate::{Delivery, Domain, Event, Limits, PartyInput, PartyRequest, Request};
use alloc::boxed::Box;
use jig_domain_contract::ops;
use jig_domain_core::{
    self as core,
    settings::{self as settings, Edit, Item, Setting, Value},
};
use jig_domain_people as people;
use jig_domain_tasks::Reasons;
use skein_lib::{Env, List, Queue, ReplyTo, Token, Wall};

mod revision;

// A synthetic host part isolates the admission boundary from smith's measured table.
const ZERO: Cost = Cost { rendered: 0, owned: 0, encoded: 0 };
const HOST: HostPart = HostPart {
    bound: Some(3_048),
    allowance: u64::MAX,
    fixed: ZERO,
    model: ZERO,
    always: ZERO,
    families: [ZERO; 12],
    asking: ZERO,
    asking_settings: ZERO,
    inspect: 0,
    modify: 0,
    shell: 0,
    agents: 0,
    floor: ZERO,
    ..HostPart::EMPTY
};
const CHARTER: u32 = 1;
const REPLY: Token = Token::new(9);
// 3,048 - (999 instruction bytes + two line-ending bytes) = 2,047.
const SHORT_INSTRUCTIONS: u32 = 999;
const WORDS: &[u8] =
    b"charter 1 on a first wake leaves its brief 2,047 bytes of its host part's 3,048; it needs at least 2,048";

fn root(host: &HostPart) -> (Domain, Env<Limits>) {
    let mut config = resume_fixture::config(7);
    config.host_part = *host;
    resume_fixture::root_with_config(config)
}
fn short_charter() -> crate::Charter {
    let mut charter = resume_fixture::charter();
    charter.policy.instructions = super::bytes(SHORT_INSTRUCTIONS);
    charter
}
fn parts(bytes: u32) -> Box<[core::CharterPart]> {
    Box::new([core::CharterPart { on: Reasons::FIRST, instructions: super::bytes(bytes) }])
}

fn overlay(instructions: u32, part: Option<u32>) -> settings::Overlay {
    let mut overlay = settings::Overlay::empty();
    overlay.instructions = super::bytes(instructions);
    overlay.parts = match part {
        Some(bytes) => parts(bytes),
        None => Box::new([]),
    };
    overlay.shell = Some(false);
    overlay.resume = Some(false);
    overlay
}

fn overlay_items(overlay: settings::Overlay) -> Box<[Item]> {
    Box::new([overlay_item(overlay)])
}

fn overlay_item(overlay: settings::Overlay) -> Item {
    Item { setting: Setting::Charter(CHARTER), edit: Edit::Set(Value::Overlay(Box::new(overlay))) }
}

fn with_items(input: PartyInput, items: Box<[Item]>) -> PartyInput {
    let PartyInput::Act { mut act, carrying, kinds, models } = input else { panic!("settings act") };
    let carrying = match carrying {
        Some(core::Carrying::Settings(mut change)) => {
            change.items = items;
            let Some(ops::Op::ChangeSettings { projects, .. }) = act.ops.get_mut(0) else { panic!("settings change") };
            *projects = settings::application::projects(&change.items);
            core::Carrying::Settings(change)
        }
        Some(core::Carrying::Proposed(mut change)) => {
            change.items = items;
            core::Carrying::Proposed(change)
        }
        _ => unreachable!("a settings entrance"),
    };
    PartyInput::Act { act, carrying: Some(carrying), models, kinds }
}

fn items() -> Box<[Item]> {
    Box::new([
        Item { setting: Setting::Rules, edit: Edit::Reset },
        Item { setting: Setting::Charter(CHARTER), edit: Edit::Set(Value::Charter(Box::new(short_charter()))) },
    ])
}
fn change() -> PartyInput {
    {
        let change = Box::new(settings::Change { against: 1, items: items(), running: settings::Running::Stays });
        PartyInput::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(REPLY), sign_in: 1, key: [1; 16] },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [2; 32],
                    projects: settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds: Box::new([]),
        }
    }
}
fn proposal() -> PartyInput {
    {
        let change =
            Box::new(settings::Proposed { against: 1, items: items(), reason: b"a charter".as_slice().into() });
        PartyInput::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(REPLY), sign_in: 1, key: [1; 16] },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                ops::Op::Propose {
                    proposed: ops::Proposed::Settings { against: change.against, digest: [2; 32] },
                    reason: change.reason.clone(),
                    as_holder: false,
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Proposed(change)),
            models: Box::new([]),
            kinds: Box::new([]),
        }
    }
}
fn refused(input: PartyInput) -> people::Refusal {
    let (mut root, env) = root(&HOST);
    crate::try_step(&mut root, &env, Event::Party(input)).unwrap();
    let mut out = Queue::uncapped();
    crate::release(&mut root, &env, &mut out);
    crate::release(&mut root, &env, &mut out);
    let Some(Request::Party(PartyRequest::Deliver(Delivery::WebReply { to, reply: people::Reply::Refused(why) }))) =
        out.pop()
    else {
        panic!("charter refused at the settings entrance");
    };
    assert_eq!(to.into_token(), REPLY);
    assert!(out.is_empty());
    why
}
fn judged() -> people::Refusal {
    people::Refusal::Judged { at: 1, setting: Setting::Charter(CHARTER), why: WORDS.into() }
}

#[test]
fn a_partys_change_counts_every_part() {
    fn item(charter: crate::Charter) -> Box<[Item]> {
        Box::new([Item { setting: Setting::Charter(CHARTER), edit: Edit::Set(Value::Charter(Box::new(charter))) }])
    }
    // Instructions alone leave 4,000 bytes; the part and its blank line leave 998.
    let host = HostPart { bound: Some(5_001), ..HOST };
    let mut charter = short_charter();
    charter.policy.resume = false;
    let mut limits = resume_fixture::limits();
    limits.journal.run_bytes = 8_192;
    let (mut root, env) = owner_root_with_limits(&limits);
    root.host_part = host;
    charter.parts = parts(3_000);
    assert_eq!(
        settled(&mut root, &env, with_items(change(), item(charter.clone()))),
        people::Reply::Refused(people::Refusal::Judged {
            at: 0,
            setting: Setting::Charter(CHARTER),
            why: b"charter 1 on a first wake leaves its brief 998 bytes of its host part's 5,001; it needs at least 2,048"
                .as_slice()
                .into(),
        })
    );
    charter.parts = Box::new([]);
    assert_eq!(
        settled(&mut root, &env, with_items(change(), item(charter))),
        people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
    );
}

#[test]
fn a_partys_change_judges_overlays_over_the_default() {
    party_overlays(false);
}

#[test]
fn a_partys_proposal_judges_overlays_over_the_default() {
    party_overlays(true);
}

fn party_overlays(propose: bool) {
    let default_bytes = u32::try_from(resume_fixture::charter().policy.instructions.len()).unwrap();
    let added = SHORT_INSTRUCTIONS.checked_sub(default_bytes).unwrap().checked_sub(2).unwrap();
    let fitting = added.checked_sub(1).unwrap();
    for (overlay, short) in [
        (overlay(added, None), true),
        (overlay(0, Some(added)), true),
        (overlay(fitting, None), false),
        (overlay(0, Some(fitting)), false),
        (overlay(0, None), false),
    ] {
        let (mut root, env) = owner_root();
        root.host_part = HOST;
        let input = with_items(if propose { proposal() } else { change() }, overlay_items(overlay));
        let reply = settled(&mut root, &env, input);
        if short {
            assert_eq!(
                reply,
                people::Reply::Refused(people::Refusal::Judged {
                    at: 0,
                    setting: Setting::Charter(CHARTER),
                    why: WORDS.into(),
                })
            );
        } else if propose {
            let people::Reply::Outcome(people::Outcome::Proposed { .. }) = reply else { panic!("{reply:?}") };
        } else {
            assert_eq!(reply, people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 }));
        }
    }
}

#[test]
fn an_overlay_is_judged_over_the_default_not_the_current_change() {
    let (mut root, env) = owner_root();
    assert_eq!(
        settled(&mut root, &env, change()),
        people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
    );
    root.host_part = HOST;
    // The current whole charter is short; a fields-only overlay replaces it with the fitting default.
    assert_eq!(crate::route::room_refusal(&root, &overlay_items(overlay(0, None)), &[]), None);
}

fn restored_overlay(host: &HostPart, overlay: settings::Overlay) -> (Domain, Env<Limits>, resume_fixture::StartStore) {
    let (mut root, env) = super::resume::at_phase(false, core::start::Phase::LoadCore);
    root.host_part = *host;
    let mut old_default = resume_fixture::charter();
    old_default.policy.instructions = Box::new([]);
    let old = settings::overlaid(&old_default, &overlay);
    assert_eq!(host.check(&old), Ok(()), "the overlay fit before the default grew");
    let mut store = resume_fixture::StartStore::new();
    let mut deployment = root.engine.core().counters.deployment();
    deployment.commits = 1;
    store.keep(crate::Record::Core(core::Record::Core(core::CoreRecord::Deployment(deployment))));
    for setting in root.engine.core().current.offered().into_boxed() {
        let value = if setting == Setting::Charter(CHARTER) {
            Value::Charter(Box::new(old_default.clone()))
        } else {
            root.engine.core().current.default_value(setting).unwrap().clone()
        };
        store.keep(crate::Record::Core(core::Record::Core(core::CoreRecord::Settings(settings::Record::Default {
            setting,
            default: settings::Default { value, revision: 1 },
        }))));
    }
    store.keep(crate::Record::Core(core::Record::Core(core::CoreRecord::Settings(settings::Record::Changed {
        setting: Setting::Charter(CHARTER),
        changed: settings::Changed { value: Some(Value::Overlay(Box::new(overlay))), revision: 1 },
    }))));
    // A persisted head makes this a restored settings set, not the first start.
    store.keep(crate::Record::Core(core::Record::Core(core::CoreRecord::Settings(settings::Record::Revision {
        history: false,
        revision: settings::Revision {
            head: settings::Head {
                number: 1,
                against: 0,
                at: Wall::EPOCH,
                by: settings::Decider::FirstStart,
                proposal: None,
                moved: false,
            },
            items: Box::new([]),
            applications: Box::new([]),
        },
    }))));
    (root, env, store)
}

fn finish_load_core(root: &mut Domain, env: &Env<Limits>, mut store: resume_fixture::StartStore) {
    store.advance(root, env, resume_fixture::Until::Phase(core::start::Phase::LoadInbox));
}

#[test]
fn a_stored_overlay_is_judged_over_the_new_default_after_restore() {
    for fits in [false, true] {
        let default = resume_fixture::charter();
        let added = SHORT_INSTRUCTIONS - u32::try_from(default.policy.instructions.len()).unwrap() - 2;
        let (mut root, env, store) = restored_overlay(&HOST, overlay(0, Some(added - u32::from(fits))));
        finish_load_core(&mut root, &env, store);
        if fits {
            assert_eq!(root.start_stop(), None);
            assert_ne!(root.start_phase(), Some(core::start::Phase::LoadCore));
        } else {
            assert_eq!(
                root.start_stop(),
                Some(crate::StartStop::Room(Refusal::Rendered(Short {
                    charter: CHARTER,
                    wake: Wake::First,
                    room: 2_047,
                    bound: HOST.bound.unwrap()
                })))
            );
            assert_eq!(root.start_phase(), Some(core::start::Phase::LoadCore));
            assert!(!root.ready());
        }
    }
}

#[test]
fn a_stored_rest_charter_counts_a_model_only_in_the_restored_catalogue() {
    let (mut store, env) = super::resume::restored_start_store();
    store.keep(changed_row(rest_charter()));
    store.keep(changed_value(Setting::Model(NEW_MODEL), Value::Model(Box::new(added_model()))));
    let mut config = resume_fixture::config(7);
    config.host_part = REST_HOST;
    let mut root = Domain::new(config, &env.limits).unwrap();
    crate::step(&mut root, &env, Event::Restart { pending: false });
    finish_load_core(&mut root, &env, store);
    assert_start_unfit(&root, REST_UNFIT);
}

#[test]
fn a_partys_change_refuses_the_short_charter_item() {
    assert_eq!(refused(change()), judged());
}

const NEW_MODEL: u32 = settings::NUMBERS;
const EXTRA_NAME: &[u8] = b"scripted-next";
// 39 instruction bytes and 8 model name bytes leave the 53-byte floor.
// The 13-byte alternative name leaves only 40 bytes for the brief.
const REST_UNFIT: Unfit =
    Unfit { charter: CHARTER, wake: Wake::First, measure: Measure::Owned, bytes: 60, allowance: 100, floor: 53 };
const REST_HOST: HostPart =
    HostPart { allowance: REST_UNFIT.allowance, floor: Cost { owned: REST_UNFIT.floor, ..ZERO }, ..HOST };
const REST_WORDS: &[u8] = b"charter 1 on a first wake is 60 bytes owned before its brief, leaving its brief 40 of the 53 its floor needs; trim its text, parts or tool families";

fn rest_charter() -> crate::Charter {
    crate::Charter { rest: true, ..resume_fixture::charter() }
}

fn extra_model() -> core::Model {
    core::Model { name: EXTRA_NAME.into(), ..resume_fixture::charter().policy.model }
}

fn added_model() -> settings::CatalogueModel {
    settings::CatalogueModel {
        number: NEW_MODEL,
        model: extra_model(),
        source: settings::ModelSource::Person,
        estimated: true,
        withdrawn: false,
        picker: true,
        shown: None,
        description: None,
        first_read: None,
    }
}

fn model_items() -> Box<[Item]> {
    Box::new([model_item()])
}

fn model_item() -> Item {
    Item { setting: Setting::Model(NEW_MODEL), edit: Edit::Set(Value::Model(Box::new(added_model()))) }
}

fn rest_items() -> Box<[Item]> {
    Box::new([
        Item { setting: Setting::Rules, edit: Edit::Reset },
        Item { setting: Setting::Charter(CHARTER), edit: Edit::Set(Value::Charter(Box::new(rest_charter()))) },
    ])
}

fn limits_items() -> Box<[Item]> {
    Box::new([Item {
        setting: Setting::Limits,
        edit: Edit::Set(Value::Limits(Box::new([settings::Override {
            name: b"core.settings.alternatives".as_slice().into(),
            value: 1,
            reason: b"Allow one alternative".as_slice().into(),
        }]))),
    }])
}

fn rest_configuration(rest: bool, extra: bool) -> crate::Config {
    let mut config = resume_fixture::config(7);
    config.host_part = REST_HOST;
    config.core.defaults.charters[0].rest = rest;
    if extra {
        config.core.settings.models = Box::new([resume_fixture::charter().policy.model, extra_model()]);
    }
    config
}

fn no_alternatives() -> Limits {
    let mut limits = resume_fixture::limits();
    limits.settings.alternatives = 0;
    limits
}

fn rest_refusal(at: u32, setting: Setting) -> people::Reply {
    people::Reply::Refused(people::Refusal::Judged { at, setting, why: REST_WORDS.into() })
}

#[test]
fn a_partys_charter_item_is_judged_with_rest_resolved() {
    for input in [change(), proposal()] {
        let (mut root, env) = owner_root_with_config(rest_configuration(false, true), &resume_fixture::limits());
        assert_eq!(
            settled(&mut root, &env, with_items(input, rest_items())),
            rest_refusal(1, Setting::Charter(CHARTER))
        );
    }
}

#[test]
fn a_model_added_to_rest_is_refused_at_its_item() {
    let (mut root, env) = owner_root_with_config(rest_configuration(true, false), &resume_fixture::limits());
    let reply = settled(&mut root, &env, with_items(change(), model_items()));
    assert_eq!(reply, rest_refusal(0, Setting::Model(NEW_MODEL)));
}

#[test]
fn a_catalogue_add_act_cannot_bypass_rest_room() {
    let (mut root, env) = owner_root_with_config(rest_configuration(true, false), &resume_fixture::limits());
    let input = PartyInput::Act {
        act: Box::new(ops::Act::one(
            ops::Actor::Party { reply: ReplyTo::new(REPLY), sign_in: 1, key: [1; 16] },
            jig_domain_contract::requests::ApplicationScope::Deployment,
            ops::Op::ChangeSettings { against: 0, digest: [2; 32], projects: Box::new([]) },
        )),
        carrying: Some(core::Carrying::Model(settings::catalogue::ModelAct::Add {
            provider: added_model().model.provider,
            name: EXTRA_NAME.into(),
        })),
        models: Box::new([]),
        kinds: Box::new([]),
    };
    assert_eq!(settled(&mut root, &env, input), rest_refusal(0, Setting::Model(NEW_MODEL)));
}

#[test]
fn a_limits_item_that_adds_an_alternative_is_refused() {
    let (mut root, env) = owner_root_with_config(rest_configuration(true, true), &no_alternatives());
    let reply = settled(&mut root, &env, with_items(change(), limits_items()));
    assert_eq!(reply, rest_refusal(0, Setting::Limits));
}

#[test]
fn an_unselected_model_can_be_added() {
    let (mut root, env) = owner_root_with_config(rest_configuration(false, false), &resume_fixture::limits());
    assert_eq!(
        settled(&mut root, &env, with_items(change(), model_items())),
        people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
    );
}

#[test]
fn a_partys_proposal_refuses_the_short_charter_item() {
    assert_eq!(refused(proposal()), judged());
}

#[test]
fn a_reset_carries_its_previously_admitted_value() {
    let (mut root, env) = owner_root();
    let _changed = settled(&mut root, &env, change());
    // Even the default leaves zero bytes under this new host bound.
    root.host_part = HostPart { bound: Some(0), ..HOST };
    let reply = settled(&mut root, &env, {
        let change = Box::new(settings::Change {
            against: 2,
            items: Box::new([Item { setting: Setting::Charter(CHARTER), edit: Edit::Reset }]),
            running: settings::Running::Stays,
        });
        PartyInput::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(REPLY), sign_in: 1, key: [3; 16] },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [4; 32],
                    projects: settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds: Box::new([]),
        }
    });
    assert_eq!(reply, people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 3 }));
    assert_eq!(root.engine.core().current.charter(CHARTER), Some(&resume_fixture::charter()));
}

const FIXED_WORDS: &[u8] = b"charter 1 on a first wake is 66,012 bytes owned before its brief, past its allowance of 65,536; trim its text, parts or tool families";
fn fixed_host(charter: &crate::Charter) -> HostPart {
    let base = HostPart { bound: None, allowance: 65_536, ..HOST };
    let bytes = base.on_wake(charter, Reasons::FIRST).owned;
    HostPart { fixed: Cost { owned: 66_012_u64.checked_sub(bytes).unwrap(), ..ZERO }, ..base }
}

#[test]
fn a_root_without_an_agent_checks_fixed_but_not_rendered_room() {
    let (mut root, env) = owner_root();
    root.host_part = HostPart { bound: None, allowance: 65_536, ..HOST };
    assert_eq!(
        settled(&mut root, &env, change()),
        people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
    );
    let (mut root, env) = owner_root();
    root.host_part = fixed_host(&short_charter());
    assert_eq!(
        settled(&mut root, &env, change()),
        people::Reply::Refused(people::Refusal::Judged {
            at: 1,
            setting: Setting::Charter(CHARTER),
            why: FIXED_WORDS.into(),
        })
    );
}

#[test]
fn fixed_parts_refuse_party_changes_proposals_and_default_overlays() {
    for propose in [false, true] {
        for overlaid in [false, true] {
            let (mut root, env) = owner_root();
            let mut input = if propose { proposal() } else { change() };
            let at;
            if overlaid {
                let overlay = overlay(0, Some(100));
                let charter = settings::overlaid(&resume_fixture::charter(), &overlay);
                root.host_part = fixed_host(&charter);
                input = with_items(input, overlay_items(overlay));
                at = 0;
            } else {
                root.host_part = fixed_host(&short_charter());
                at = 1;
            }
            assert_eq!(
                settled(&mut root, &env, input),
                people::Reply::Refused(people::Refusal::Judged {
                    at,
                    setting: Setting::Charter(CHARTER),
                    why: FIXED_WORDS.into(),
                })
            );
        }
    }
}

fn deployment_charter(name: &[u8]) -> crate::Charter {
    crate::Charter { name: Some(name.into()), ..resume_fixture::charter() }
}

#[test]
fn a_settings_decision_replaces_the_forges_deployment_charters() {
    let mut limits = resume_fixture::limits();
    limits.tasks.charters = 2;
    let (mut root, env) = owner_root_with_limits(&limits);
    assert!(root.forge.deployment_charters().offered.is_empty(), "the stock charter is unnamed");
    assert_eq!(root.forge.deployment_charters().limit, limits.tasks.charters);
    for (against, name) in [(1_u8, b"implementer".as_slice()), (2, b"renamed".as_slice())] {
        let charter = crate::Charter { number: 33, ..deployment_charter(name) };
        let input = {
            let change = Box::new(settings::Change {
                against: u32::from(against),
                items: Box::new([Item {
                    setting: Setting::Charter(charter.number),
                    edit: Edit::Set(Value::Charter(Box::new(charter))),
                }]),
                running: settings::Running::Stays,
            });
            PartyInput::Act {
                act: Box::new(ops::Act::one(
                    ops::Actor::Party { reply: ReplyTo::new(REPLY), sign_in: 1, key: [against; 16] },
                    jig_domain_contract::requests::ApplicationScope::Deployment,
                    ops::Op::ChangeSettings {
                        against: change.against,
                        digest: [against; 32],
                        projects: settings::application::projects(&change.items),
                    },
                )),
                carrying: Some(jig_domain_core::Carrying::Settings(change)),
                models: Box::new([]),
                kinds: Box::new([]),
            }
        };
        assert_eq!(
            settled(&mut root, &env, input),
            people::Reply::Outcome(people::Outcome::SettingsChanged { revision: u32::from(against) + 1 })
        );
        let held = &root.forge.deployment_charters().offered;
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].name.as_ref(), name);
    }
}

#[test]
fn a_settings_decision_updates_the_forges_floor_review_words() {
    use temper_engine_domain_forge::{FloorReviewer, settings as forge};
    const NAME: &[u8] = b"reviewer";
    const INSTRUCTIONS: &[u8] = b"Check that the change meets its brief.";
    let mut config = resume_fixture::config(7);
    config.core.defaults.charters = Box::new([deployment_charter(NAME)]);
    config.kinds_stock = Box::new([forge::Stock {
        kind: 3,
        scope: 0,
        number: 2, // kind 3's floor review slot
        value: forge::SizedValue { value: forge::Value::Charter(CHARTER), size: 8 },
    }]);
    let (mut root, env) = owner_root_with_config(config, &resume_fixture::limits());
    let mut charter = deployment_charter(NAME);
    charter.policy.instructions = INSTRUCTIONS.into();
    let part = core::CharterPart { on: Reasons::FIRST, instructions: b"Review the design too.".as_slice().into() };
    charter.parts = Box::new([part.clone()]);
    let items =
        Box::new([Item { setting: Setting::Charter(CHARTER), edit: Edit::Set(Value::Charter(Box::new(charter))) }]);
    let reply = settled(&mut root, &env, with_items(change(), items));
    assert_eq!(
        root.forge.deployment_charters().reviewer,
        Some(FloorReviewer { name: Some(NAME.into()), instructions: INSTRUCTIONS.into(), parts: Box::new([part]) }),
        "settings decision: {reply:?}"
    );
}

#[test]
fn the_forge_has_restored_deployment_charters_before_its_first_read() {
    use super::resume::{repository, restored_start_store};
    use resume_fixture::Until;
    use temper_engine_domain_forge as forge;
    let (mut store, mut env) = restored_start_store();
    env.limits.tasks.charters = 2;
    store.keep(changed_row(crate::Charter { number: 33, ..deployment_charter(b"restored") }));
    let repo = forge::Repository { home: true, role: forge::Role::Adopted, ..repository() };
    store.keep(crate::Record::Forge { row: Box::new(forge::Stored::Repository(repo)) });
    let mut root = Domain::new(resume_fixture::config(7), &env.limits).unwrap();
    assert!(root.forge.deployment_charters().offered.is_empty());
    crate::step(&mut root, &env, Event::Restart { pending: true });
    assert!(store.advance(&mut root, &env, Until::ForgeRead).is_some(), "the home starts reading");
    let held = root.forge.deployment_charters();
    assert_eq!(held.offered.len(), 1);
    assert_eq!(held.offered[0].name.as_ref(), b"restored");
}

#[test]
fn room_sums_parts_that_share_a_wake() {
    let mut charter = resume_fixture::charter();
    charter.policy.instructions = Box::new([]);
    assert!(charter.policy.resume, "as a standing session reads it");
    let host = HostPart { allowance: 250, floor: Cost { owned: 140, encoded: 140, ..ZERO }, ..HOST };
    let base = host.on_wake(&charter, Wake::First.reasons());
    let part = |on| core::CharterPart { on, instructions: super::bytes(100) };
    let cost = |charter: &crate::Charter| {
        WAKES.map(|wake| {
            let cost = host.on_wake(charter, wake.reasons());
            (cost.owned - base.owned, cost.encoded - base.encoded)
        })
    };

    charter.parts = Box::new([part(Reasons::FIRST)]);
    assert_eq!(cost(&charter), [(102, 102), (0, 0)]);
    charter.parts = Box::new([part(Reasons::NOTHING_AWAITED)]);
    assert_eq!(cost(&charter), [(0, 0), (102, 102)]);
    charter.parts = Box::new([part(Reasons::FIRST), part(Reasons::NOTHING_AWAITED)]);
    assert_eq!(cost(&charter), [(102, 102); 2]);
    assert_eq!(host.check(&charter), Ok(()));

    charter.parts[1].on = Reasons::NEWS.union(Reasons::TIMER);
    assert_eq!(cost(&charter), [(204, 204), (102, 102)]);
    assert_eq!(host.check(&charter).unwrap_err().words().as_ref(), b"charter 1 on a first wake is 212 bytes owned before its brief, leaving its brief 38 of the 140 its floor needs; trim its text, parts or tool families");

    charter.parts[0].on = Reasons::FIRST.union(Reasons::WORDS);
    charter.parts[1].on = Reasons::WORDS;
    assert_eq!(cost(&charter), [(204, 204); 2]);
    assert_eq!(host.check_fixed(&charter).unwrap_err().wake, Wake::First);
    charter.parts[0].on = Reasons::NOTHING_AWAITED;
    assert_eq!(host.check_fixed(&charter).unwrap_err().wake, Wake::Later);
}

#[test]
fn fixed_room_on_the_first_wake_fits_at_the_floor_and_allowance() {
    let mut charter = resume_fixture::charter();
    charter.policy.instructions = Box::new([]);
    for (allowance, floor, words) in [
        (150, 40, b"charter 1 on a first wake is 111 bytes owned before its brief, leaving its brief 39 of the 40 its floor needs; trim its text, parts or tool families".as_slice()),
        (110, 0, b"charter 1 on a first wake is 111 bytes owned before its brief, past its allowance of 110; trim its text, parts or tool families".as_slice()),
    ] {
        let host = HostPart { allowance, floor: Cost { owned: floor, ..ZERO }, ..HOST };
        charter.parts = parts(100);
        assert_eq!(host.check(&charter), Ok(()));
        charter.parts = parts(101);
        assert_eq!(host.check(&charter).unwrap_err().words().as_ref(), words);
    }
}

#[test]
fn each_rendered_wake_requires_2048_bytes_and_the_first_refusal_wins() {
    let mut charter = resume_fixture::charter();
    charter.policy.instructions = Box::new([]);
    for (wake, words) in [
        (Wake::First, WORDS),
        (
            Wake::Later,
            b"charter 1 on a later wake leaves its brief 2,047 bytes of its host part's 3,048; it needs at least 2,048"
                .as_slice(),
        ),
    ] {
        charter.parts = parts(996); // 996 + two joining and two closing bytes.
        charter.parts[0].on = match wake {
            Wake::First => Reasons::FIRST,
            Wake::Later => Reasons::NOTHING_AWAITED,
        };
        assert_eq!(HOST.check(&charter), Ok(()));
        charter.parts[0].instructions = super::bytes(997);
        assert_eq!(HOST.check(&charter).unwrap_err().words().as_ref(), words);
    }
    charter.parts = Box::new([
        core::CharterPart { on: Reasons::FIRST, instructions: super::bytes(996) },
        core::CharterPart { on: Reasons::NOTHING_AWAITED, instructions: super::bytes(996) },
    ]);
    assert_eq!(HOST.check(&charter), Ok(()), "disjoint parts each leave 2,048 bytes");
    // First is refused even if later leaves still less room.
    charter.parts[0].instructions = super::bytes(997);
    charter.parts[1].instructions = super::bytes(998);
    assert_eq!(HOST.check(&charter).unwrap_err().words().as_ref(), WORDS);
}

fn project_file(instructions: u32, parts: u32, reason: &[u8], part_bytes: u32) -> Box<[u8]> {
    let header = skein_lib::bytes::concat(&[b"\n## part, on: ", reason, b"\n"]);
    let instructions = super::bytes(instructions);
    let part = super::bytes(part_bytes);
    let sections = header.len().checked_add(part.len()).unwrap().checked_mul(usize::try_from(parts).unwrap()).unwrap();
    let mut file = skein_lib::Writer::new(instructions.len().checked_add(sections).unwrap());
    file.put(&instructions).unwrap();
    for _ in 0..parts {
        file.put(&header).unwrap();
        file.put(&part).unwrap();
    }
    file.finish()
}

#[expect(clippy::disallowed_methods, reason = "the project file fixture writes ASCII Markdown")]
fn composed(fields: &crate::Charter, overlay: &settings::Overlay, file: &[u8]) -> crate::Charter {
    let file = temper_protocol_temper_dir::read_project_charter(b"implementer", ::core::str::from_utf8(file).unwrap())
        .unwrap();
    let mut project = fields.clone();
    project.policy.instructions = file.instructions;
    project.parts = file.parts;
    settings::overlaid(&project, overlay)
}

fn judge_project(
    file: &[u8],
    deployment: &temper_engine_domain_forge::DeploymentCharters,
) -> temper_protocol_temper_dir::Verdict {
    use skein_forge::api::{Answer, Entry, EntryKind};
    use temper_protocol_temper_dir::{Home, Reading};
    let head = [0; 32];
    let mut read = Reading::new(head, 65_536);
    for (path, name, kind) in [
        (b".temper".as_slice(), b"charters".as_slice(), EntryKind::Directory),
        (b".temper/charters".as_slice(), b"implementer.md".as_slice(), EntryKind::File),
    ] {
        read.take(&Ok(Answer::Directory {
            head,
            path: path.into(),
            truncated: false,
            entries: Box::new([Entry { name: name.into(), kind }]),
        }))
        .unwrap();
    }
    read.take(&Ok(Answer::File {
        head,
        path: b".temper/charters/implementer.md".as_slice().into(),
        bytes: file.into(),
        truncated: false,
    }))
    .unwrap();
    assert!(read.next().is_none());
    read.judge(Home::Here, deployment)
}

#[test]
fn deployment_charter_room_is_exact_for_whole_and_overlaid_settings() {
    const UNBOUNDED: HostPart = HostPart { bound: None, ..HOST };
    for overlaid in [false, true] {
        let mut config = resume_fixture::config(7);
        let mut stock = deployment_charter(b"implementer");
        stock.parts = parts(100); // The project's parts replace these, even under an overlay.
        config.core.defaults.charters = Box::new([stock.clone()]);
        config.host_part = UNBOUNDED;
        let (mut root, env) = owner_root_with_config(config, &resume_fixture::limits());
        let words = if overlaid {
            let mut overlay = overlay(37, Some(41));
            // On the later wake no overlay part supplies the tail. A selected
            // project part may turn the overlay's one-byte closing line into two.
            overlay.instructions = skein_lib::bytes::concat(&[&overlay.instructions, b"\n"]);
            overlay.parts = Box::new([
                overlay.parts[0].clone(),
                core::CharterPart { on: Reasons::FIRST, instructions: super::bytes(17) },
            ]);
            assert_eq!(
                settled(&mut root, &env, with_items(change(), overlay_items(overlay.clone()))),
                people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
            );
            overlay
        } else {
            let mut whole = stock;
            whole.policy.instructions = b"These words are set whole.".as_slice().into();
            assert_eq!(
                settled(
                    &mut root,
                    &env,
                    with_items(
                        change(),
                        Box::new([Item {
                            setting: Setting::Charter(CHARTER),
                            edit: Edit::Set(Value::Charter(Box::new(whole))),
                        }])
                    )
                ),
                people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
            );
            settings::Overlay::empty()
        };
        let core = root.engine.core();
        let fields = core.charter(CHARTER).unwrap();
        let mut limits = env.limits;
        limits.tasks.charter_parts = 3;
        exact_whole_room(core, fields, &words, limits);
        exact_wake_rooms(core, fields, &words, &limits);
    }
}

fn exact_whole_room(core: &core::Core, fields: &crate::Charter, words: &settings::Overlay, mut limits: Limits) {
    use jig_domain_core_vocabulary::limits::{parts_owned_bytes, policy_owned_bytes};
    const BYTES: u32 = 256;
    const UNBOUNDED: HostPart = HostPart { bound: None, ..HOST };
    let at_bytes = project_file(BYTES, 0, b"first", 0);
    let past_bytes = project_file(BYTES + 1, 0, b"first", 0);
    let at = composed(fields, words, &at_bytes);
    let jig_cost = |charter: &crate::Charter| {
        policy_owned_bytes(&charter.policy).unwrap().checked_add(parts_owned_bytes(&charter.parts).unwrap()).unwrap()
    };
    limits.journal.run_bytes = u32::try_from(jig_cost(&at)).unwrap();
    let parts = limits.tasks.charter_parts;
    let jig = crate::limits::core_limits(&limits);
    let check = |charter: &crate::Charter| {
        settings::check::shape(Setting::Charter(CHARTER), &Value::Charter(Box::new(charter.clone())), &jig)
    };
    let deployment = crate::deployment_charters::snapshot(core, CHARTER, &limits, &UNBOUNDED);
    let offered = &deployment.offered[0];
    let project_parts = parts.checked_sub(u32::try_from(words.parts.len()).unwrap()).unwrap();
    assert_eq!((offered.bytes, offered.parts), (Some(u64::from(BYTES)), project_parts));
    assert_eq!(check(&at), Ok(()));
    let past = composed(fields, words, &past_bytes);
    assert!(check(&past).is_err());
    assert_eq!(jig_cost(&past), u64::from(limits.journal.run_bytes) + 1);
    assert!(judge_project(&at_bytes, &deployment).faults.is_empty());
    assert!(judge_project(&past_bytes, &deployment).faults[0].why.starts_with(b"its words take "));
    for extra in [0, 1] {
        let file = project_file(0, project_parts.checked_add(extra).unwrap(), b"first", 4);
        let charter = composed(fields, words, &file);
        assert_eq!(charter.parts.len(), usize::try_from(parts.checked_add(extra).unwrap()).unwrap());
        assert_eq!(check(&charter).is_err(), extra != 0);
        assert_eq!(judge_project(&file, &deployment).faults.is_empty(), extra == 0);
    }
}

fn exact_wake_rooms(core: &core::Core, fields: &crate::Charter, words: &settings::Overlay, limits: &Limits) {
    const BYTES: u32 = 256;
    const FLOOR: Cost = Cost { owned: 13, encoded: 19, rendered: 0 };
    const UNBOUNDED: HostPart = HostPart { bound: None, floor: FLOOR, ..HOST };
    // Positive project instructions pay an overlay join; one part selects just one wake.
    for (index, wake) in WAKES.into_iter().enumerate() {
        let reason: &[u8] = match wake {
            Wake::First => b"first",
            Wake::Later => b"nothing_awaited",
        };
        let file = project_file(1, 1, reason, BYTES - 3);
        let over = project_file(1, 1, reason, BYTES - 2);
        let at = composed(fields, words, &file);
        let past = composed(fields, words, &over);
        let cost = UNBOUNDED.on_wake(&at, wake.reasons());
        let extra = 123;
        for (measure, host) in [
            (
                Measure::Owned,
                HostPart {
                    allowance: cost.owned.checked_add(FLOOR.owned).unwrap().checked_add(extra).unwrap(),
                    fixed: Cost { owned: extra, ..ZERO },
                    ..UNBOUNDED
                },
            ),
            (
                Measure::Encoded,
                HostPart {
                    allowance: cost.encoded.checked_add(FLOOR.encoded).unwrap().checked_add(extra).unwrap(),
                    fixed: Cost { encoded: extra, ..ZERO },
                    ..UNBOUNDED
                },
            ),
            (Measure::Rendered, HostPart { bound: Some(cost.rendered.checked_add(BRIEF_ROOM).unwrap()), ..UNBOUNDED }),
        ] {
            let deployment = crate::deployment_charters::snapshot(core, CHARTER, limits, &host);
            let room = deployment.offered[0].wakes[index];
            assert_eq!((room.wake, room.measure, room.bytes), (wake, measure, Some(u64::from(BYTES))));
            assert_eq!(host.check(&at), Ok(()));
            let measured = host.on_wake(&at, wake.reasons());
            match measure {
                Measure::Owned => assert_eq!(measured.owned.checked_add(host.floor.owned).unwrap(), host.allowance),
                Measure::Encoded => {
                    assert_eq!(measured.encoded.checked_add(host.floor.encoded).unwrap(), host.allowance);
                }
                Measure::Rendered => {
                    assert_eq!(measured.rendered.checked_add(BRIEF_ROOM).unwrap(), host.bound.unwrap());
                }
            }
            let refusal = host.check(&past).unwrap_err();
            match refusal {
                Refusal::Fixed(unfit) => assert_eq!((unfit.wake, unfit.measure), (wake, measure)),
                Refusal::Rendered(short) => assert_eq!((short.wake, Measure::Rendered), (wake, measure)),
            }
            assert!(judge_project(&file, &deployment).faults.is_empty());
            let verdict = judge_project(&over, &deployment);
            let [fault] = verdict.faults.as_ref() else { panic!("one room fault: {verdict:?}") };
            assert!(fault.why.starts_with(&skein_lib::bytes::concat(&[b"on a ", wake.name(), b" wake"])));
        }
    }
}

#[test]
fn a_rest_charter_leaves_project_words_only_its_resolved_room() {
    let mut config = resume_fixture::config(7);
    let mut named = deployment_charter(b"implementer");
    named.rest = true;
    let extra = core::Model { name: b"catalogue-alternative".as_slice().into(), ..named.policy.model.clone() };
    config.core.settings.models = Box::new([named.policy.model.clone(), extra.clone()]);
    config.core.defaults.charters = Box::new([named.clone()]);
    let host = HostPart { allowance: 1_024, bound: None, ..HOST };
    config.host_part = host;
    let (root, env) = owner_root_with_config(config, &resume_fixture::limits());
    let core = root.engine.core();
    let mut resolved = core.charter(CHARTER).unwrap().clone();
    assert_eq!(resolved.policy.alternatives.as_ref(), [extra]);
    resolved.policy.instructions = Box::new([]);
    named.policy.instructions = Box::new([]);
    let offered = crate::deployment_charters::snapshot(core, CHARTER, &env.limits, &host).offered;
    assert_eq!(offered[0].wakes, host.word_rooms(&resolved));
    for (room, named_only) in offered[0].wakes.iter().zip(host.word_rooms(&named)) {
        assert_eq!(room.bytes, Some(1_024 - 8 - 21));
        assert_eq!(named_only.bytes, Some(1_024 - 8));
    }
}

fn changed_row(charter: crate::Charter) -> crate::Record {
    changed_value(Setting::Charter(charter.number), Value::Charter(Box::new(charter)))
}

fn changed_value(setting: Setting, value: Value) -> crate::Record {
    crate::Record::Core(core::Record::Core(core::CoreRecord::Settings(settings::Record::Changed {
        setting,
        changed: settings::Changed { value: Some(value), revision: 1 },
    })))
}

#[test]
fn a_stored_short_charter_refuses_before_the_next_start_phase() {
    let (mut root, env) = super::resume::at_phase(false, core::start::Phase::LoadCore);
    root.host_part = HOST;
    let mut store = resume_fixture::StartStore::new();
    store.keep(changed_row(short_charter()));
    finish_load_core(&mut root, &env, store);
    let mut out = Queue::uncapped();
    crate::release(&mut root, &env, &mut out);
    assert_eq!(
        root.start_stop(),
        Some(crate::StartStop::Room(Refusal::Rendered(Short {
            charter: CHARTER,
            wake: Wake::First,
            room: 2_047,
            bound: 3_048
        })))
    );
    assert_eq!(root.start_phase(), Some(core::start::Phase::LoadCore));
    assert!(!root.ready());
    assert_eq!(out.pop(), Some(Request::Stop));
    crate::release(&mut root, &env, &mut out);
    assert!(out.is_empty(), "the retained refusal stops once");
}

#[test]
fn a_stored_unfit_charter_refuses_before_rendered_room() {
    // The rendered check either also fails or is skipped without a local agent.
    for bound in [HOST.bound, None] {
        let (mut root, env) = super::resume::at_phase(false, core::start::Phase::LoadCore);
        let charter = short_charter();
        root.host_part = HostPart { bound, ..fixed_host(&charter) };
        let mut store = resume_fixture::StartStore::new();
        store.keep(changed_row(charter));
        finish_load_core(&mut root, &env, store);
        assert_start_unfit(
            &root,
            Unfit {
                charter: CHARTER,
                wake: Wake::First,
                measure: Measure::Owned,
                bytes: 66_012,
                allowance: 65_536,
                floor: 0,
            },
        );
    }
}

#[test]
fn a_stored_overlay_short_of_the_brief_floor_refuses_start() {
    const PART: u32 = 80;
    // Default instructions (39), join (2), part (80), model name (8).
    const FIXED: u64 = 129;
    const ALLOWANCE: u64 = 1_024;
    const FLOOR: u64 = ALLOWANCE - FIXED + 1;
    let host = HostPart { allowance: ALLOWANCE, floor: Cost { encoded: FLOOR, ..ZERO }, ..HOST };
    let (mut root, env, store) = restored_overlay(&host, overlay(0, Some(PART)));
    finish_load_core(&mut root, &env, store);
    assert_start_unfit(
        &root,
        Unfit {
            charter: CHARTER,
            wake: Wake::First,
            measure: Measure::Encoded,
            bytes: FIXED,
            allowance: ALLOWANCE,
            floor: FLOOR,
        },
    );
}

fn assert_start_unfit(root: &Domain, unfit: Unfit) {
    assert_eq!(root.start_stop(), Some(crate::StartStop::Room(Refusal::Fixed(unfit))));
    assert_eq!(root.start_phase(), Some(core::start::Phase::LoadCore));
    assert!(!root.ready());
}

#[test]
fn a_stored_charter_that_fits_both_checks_opens() {
    // The exact rendered room boundary and the exact fixed-part allowance.
    const INSTRUCTIONS: u32 = SHORT_INSTRUCTIONS - 1;
    const MODEL_NAME: u64 = 8; // The fixture uses `scripted`.
    let (mut store, env) = super::resume::restored_start_store();
    let mut charter = resume_fixture::charter();
    charter.policy.instructions = super::bytes(INSTRUCTIONS);
    let row = changed_row(charter);
    store.rows.insert(row.key(), row);
    let mut config = resume_fixture::config(7);
    config.host_part = HostPart { allowance: u64::from(INSTRUCTIONS) + MODEL_NAME, ..HOST };
    let mut root = Domain::new(config, &env.limits).unwrap();
    crate::step(&mut root, &env, Event::Restart { pending: false });
    store.run(&mut root, &env, false);
    assert!(root.ready());
    assert_eq!(root.start_stop(), None);
    assert_eq!(root.engine.core().current.charter(CHARTER).unwrap().policy.instructions, super::bytes(INSTRUCTIONS));
}

fn run_root() -> (Domain, Env<Limits>, u64) {
    let mut config = resume_fixture::config(7);
    config.host_part = HOST;
    run_root_with(config, &resume_fixture::limits())
}

fn run_root_with(config: crate::Config, limits: &Limits) -> (Domain, Env<Limits>, u64) {
    run_root_with_records(config, limits, &[])
}

fn run_root_with_records(
    mut config: crate::Config,
    limits: &Limits,
    extra: &[crate::Record],
) -> (Domain, Env<Limits>, u64) {
    let (source, _, task) = super::live_task(None, jig_domain_tasks::Executor::Agent { charter: CHARTER });
    let mut row = source.engine.core().tasks.task(task).unwrap().clone();
    row.authority.tools = core::RunPolicy::EVERY_FAMILY;
    config.core.defaults.rules.ceiling.tools.0 |= core::ToolFamilies::JIG.settings;
    config.core.seed_projects[0].policy.policy.ceiling.tools.0 |= core::ToolFamilies::JIG.settings;
    let mut records = List::uncapped();
    for record in [
        crate::Record::Core(core::Record::Tasks(jig_domain_tasks::Stored::Ledger(
            *source.engine.core().tasks.funding(row.funder).unwrap(),
        ))),
        crate::Record::Core(core::Record::Tasks(jig_domain_tasks::Stored::Live(Box::new(row)))),
    ] {
        records.push(record).unwrap();
    }
    for record in extra {
        records.push(record.clone()).unwrap();
    }
    let (mut root, env) = resume_fixture::root_with_records(config, limits, records.as_slice());
    root.engine
        .core_mut()
        .proofs
        .insert(
            task,
            core::RunProof {
                kept_part: 0,
                worker: None,
                task,
                attempt: 1,
                conversation: 1,
                endpoint: None,
                credentials: Box::new([]),
                accounts: Box::new([]),
                placement: Some(Token::new(7)),
                account_failure: None,
                account_terminal: false,
                window: None,
                crossed: false,
                host: jig_domain_fleet::HostKind::Worker,
                offered: None,
                outstanding: Box::new([]),
                turn: None,
                terminal: None,
            },
        )
        .unwrap();
    (root, env, task)
}

fn run_proposal(
    root: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    items: Box<[Item]>,
    reason: &[u8],
) -> (crate::CallKey, crate::Decision) {
    use crate::route::host_route::{Flight, FlightRender};
    let key = crate::CallKey { task, attempt: 1, completion: 1, position: 0 };
    root.call_renders
        .insert(
            REPLY,
            Flight::new(key, b"proposal".as_slice().into(), b"propose_settings".as_slice().into(), FlightRender::Plain),
        )
        .unwrap();
    let mut decision = crate::Decision::decide(&mut root.journal, &env.limits.journal);
    crate::route::relay_payload(
        root,
        env,
        &mut decision,
        ReplyTo::new(REPLY),
        key,
        crate::Call {
            completion: 1,
            position: 0,
            tool: crate::Tool::ProposeSettings {
                more: false,
                against: 1,
                items,
                reason: reason.into(),
                kinds: Box::new([]),
            },
        },
    );
    (key, decision)
}

#[test]
fn a_runs_proposal_judges_overlays_over_the_default() {
    let default_bytes = u32::try_from(resume_fixture::charter().policy.instructions.len()).unwrap();
    let added = SHORT_INSTRUCTIONS - default_bytes - 2;
    for (overlay, short) in [
        (overlay(added, None), true),
        (overlay(0, Some(added)), true),
        (overlay(added - 1, None), false),
        (overlay(0, Some(added - 1)), false),
        (overlay(0, None), false),
    ] {
        let (mut root, env, task) = run_root();
        run_proposal(&mut root, &env, task, overlay_items(overlay), b"an overlay");
        if short {
            let Some(crate::Work::Engine(core::engine::In::Hosting(core::engine::host::Hosting::Answered {
                to,
                answer: Some(call),
            }))) = root.work.pop()
            else {
                panic!("the short overlay is refused at the run's entrance");
            };
            assert_eq!(to.into_token(), REPLY);
            assert_eq!(call.answer, core::SettledAnswer::Host { error: true, body: WORDS.into() });
        } else {
            let Some(crate::Work::Engine(core::engine::In::Hosting(core::engine::host::Hosting::Act {
                act,
                carrying: Some(core::Carrying::Proposed(_)),
                ..
            }))) = root.work.pop()
            else {
                panic!("the fitting overlay reaches jig")
            };
            let [ops::Op::Propose { proposed: ops::Proposed::Settings { .. }, .. }] = act.ops.as_slice() else {
                panic!("a settings proposal operation")
            };
        }
        assert!(root.work.is_empty());
    }
}

#[test]
fn a_runs_short_proposal_is_answered_and_its_next_call_is_decided() {
    run_refusal(&HOST, WORDS);
}

#[test]
fn a_runs_unfit_proposal_is_answered_and_its_next_call_is_decided() {
    run_refusal(&fixed_host(&short_charter()), FIXED_WORDS);
}

#[test]
fn a_run_continues_after_a_rest_charter_item_is_refused() {
    let fixture = run_root_with(rest_configuration(false, true), &resume_fixture::limits());
    run_refusal_with(fixture, rest_items(), REST_WORDS);
}

#[test]
fn a_run_continues_after_a_rest_model_item_is_refused() {
    let fixture = run_root_with(rest_configuration(true, false), &resume_fixture::limits());
    run_refusal_with(fixture, model_items(), REST_WORDS);
}

#[test]
fn a_run_continues_after_a_rest_limits_item_is_refused() {
    let fixture = run_root_with(rest_configuration(true, true), &no_alternatives());
    run_refusal_with(fixture, limits_items(), REST_WORDS);
}

fn run_refusal(host: &HostPart, words: &[u8]) {
    let (mut root, env, task) = run_root();
    root.host_part = *host;
    run_refusal_with((root, env, task), items(), words);
}

fn run_refusal_with((mut root, env, task): (Domain, Env<Limits>, u64), items: Box<[Item]>, words: &[u8]) {
    let (key, mut decision) = run_proposal(&mut root, &env, task, items, b"settings");
    let Some(crate::Work::Engine(core::engine::In::Hosting(core::engine::host::Hosting::Answered {
        to,
        answer: Some(call),
    }))) = root.work.pop()
    else {
        panic!("the host error goes straight back to the run");
    };
    assert_eq!(to.into_token(), REPLY);
    assert_eq!(call.answer, core::SettledAnswer::Host { error: true, body: words.into() });
    assert!(!root.engine.core().call_parts.contains_key(&key));
    assert_eq!(root.engine.core().current.newest(), 1);
    let next = crate::CallKey { completion: 2, ..key };
    crate::route::relay_payload(
        &mut root,
        &env,
        &mut decision,
        ReplyTo::new(REPLY),
        next,
        crate::Call { completion: 2, position: 0, tool: crate::Tool::Unavailable },
    );
    crate::route::route_into(&mut root, &env, &mut decision);
    assert_eq!(root.engine.core().call_parts.get(&next), Some(&core::CallPart::Unavailable));
    assert!(root.engine.core().current_proof(task, 1));
    assert!(root.engine.core().tasks.task(task).is_some());
}

fn owner_root() -> (Domain, Env<Limits>) {
    owner_root_with_limits(&resume_fixture::limits())
}

pub(crate) fn owner_root_with_limits(limits: &Limits) -> (Domain, Env<Limits>) {
    owner_root_with_config(resume_fixture::config(7), limits)
}

fn owner_root_with_config(config: crate::Config, limits: &Limits) -> (Domain, Env<Limits>) {
    owner_root_with_records(config, limits, &[])
}

fn owner_root_with_records(
    mut config: crate::Config,
    limits: &Limits,
    extra: &[crate::Record],
) -> (Domain, Env<Limits>) {
    config.core.owners[0].project = people::DEPLOYMENT;
    let owner = [
        people::Stored::Person {
            number: 1,
            identity: people::Identity {
                key: config.core.owners[0].identity.clone(),
                login: Box::new([]),
                name: Box::new([]),
            },
        },
        people::Stored::SignIn { number: 1, person: 1, expires: Wall::from_nanos(100) },
        people::Stored::Roles {
            project: people::DEPLOYMENT,
            holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
        },
    ]
    .map(core::Record::People)
    .map(crate::Record::Core);
    let mut records = List::uncapped();
    for record in owner {
        records.push(record).unwrap();
    }
    for record in extra {
        records.push(record.clone()).unwrap();
    }
    resume_fixture::root_with_records(config, limits, records.as_slice())
}

// Release the root's decisions against a durable store; the party is the only outside reader.
#[expect(clippy::wildcard_enum_match_arm, reason = "this fixture only handles settings outputs and party replies")]
pub(crate) fn settled(root: &mut Domain, env: &Env<Limits>, input: PartyInput) -> people::Reply {
    // Each change needs fewer than 64 journal and child continuation handoffs.
    const HANDOFFS: u32 = 64;
    crate::try_step(root, env, Event::Party(input)).unwrap();
    let mut out = Queue::uncapped();
    for _ in 0..HANDOFFS {
        crate::release(root, env, &mut out);
        if let Some(request) = out.pop() {
            match request {
                Request::Store(crate::StoreRequest::Commit { number, .. }) => {
                    crate::try_step(root, env, Event::Store(crate::StoreInput::Committed { number, fill: 0 })).unwrap();
                }
                Request::Store(crate::StoreRequest::Catalogue { .. })
                | Request::Party(PartyRequest::Catalogue { .. })
                | Request::LimitSettingsCommitted { .. } => {}
                Request::Party(PartyRequest::Deliver(Delivery::WebReply { reply, .. })) => return reply,
                other => panic!("unexpected settings output: {other:?}"),
            }
        }
    }
    panic!("settings reply did not settle");
}

#[test]
fn an_accepted_stored_proposal_keeps_its_admitted_charter() {
    let (mut root, env) = owner_root();
    let people::Reply::Outcome(people::Outcome::Proposed { proposal: number, .. }) =
        settled(&mut root, &env, proposal())
    else {
        panic!("the proposal is stored");
    };
    root.host_part = HOST;
    let reply = settled(
        &mut root,
        &env,
        PartyInput::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(REPLY), sign_in: 1, key: [3; 16] },
                jig_domain_contract::requests::ApplicationScope::Project(people::DEPLOYMENT),
                ops::Op::DecideProposal {
                    proposer: people::Proposer::Party(1),
                    proposal: number,
                    decision: people::ProposalDecision::Accept,
                    running: Some(people::Running::Stays),
                },
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        },
    );
    let people::Reply::Outcome(people::Outcome::ProposalDecided { choice: people::ProposalChoice::Accepted, .. }) =
        reply
    else {
        panic!("the stored proposal is accepted: {reply:?}");
    };
    assert_eq!(
        root.engine.core().current.charter(CHARTER).unwrap().policy.instructions.len(),
        usize::try_from(SHORT_INSTRUCTIONS).unwrap()
    );
}

#[test]
fn applying_a_charter_reserves_its_brief_floor_with_or_without_an_agent() {
    let charter = short_charter();
    let base = HostPart { allowance: 65_536, bound: None, ..HOST };
    let bytes = base.on_wake(&charter, Reasons::FIRST).owned;
    for bound in [Some(100_000), None] {
        for propose in [false, true] {
            for (fixed, fits) in [(54_320, false), (51_656, true)] {
                let (mut root, env) = owner_root();
                root.host_part = HostPart {
                    bound,
                    fixed: Cost { owned: fixed - bytes, ..ZERO },
                    floor: Cost { owned: 13_880, encoded: 13_500, ..ZERO },
                    ..base
                };
                let input = if propose { proposal() } else { change() };
                let reply = settled(&mut root, &env, input);
                if fits && propose {
                    let people::Reply::Outcome(people::Outcome::Proposed { .. }) = reply else { panic!("{reply:?}") };
                } else if fits {
                    assert_eq!(reply, people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 }));
                } else {
                    assert_eq!(reply, people::Reply::Refused(people::Refusal::Judged {
                        at: 1,
                        setting: Setting::Charter(CHARTER),
                        why: b"charter 1 on a first wake is 54,320 bytes owned before its brief, leaving its brief 11,216 of the 13,880 its floor needs; trim its text, parts or tool families".as_slice().into(),
                    }));
                }
            }
        }
    }
}
