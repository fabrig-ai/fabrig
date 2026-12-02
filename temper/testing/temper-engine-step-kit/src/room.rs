//! Fixtures for charter-room admission through the engine root.
use crate::{
    journal::bytes,
    start::{charter, limits},
};
use jig_domain_contract::ops;
use jig_domain_core::{
    self as core,
    settings::{self, Edit, Item, Setting, Value},
};
use jig_domain_people as people;
use jig_domain_tasks::Reasons;
use skein_lib::{List, ReplyTo, Token, Wall};
use temper_engine_domain_boundary::{PartyInput, Record};
use temper_engine_domain_limits::Limits;
use temper_engine_domain_room::{Cost, HostPart};

// A synthetic host part isolates the admission boundary from smith's measured table.
pub const ZERO: Cost = Cost { rendered: 0, owned: 0, encoded: 0 };
pub const HOST: HostPart = HostPart { bound: Some(3_048), allowance: u64::MAX, ..HostPart::EMPTY };
pub const CHARTER: u32 = 1;
pub const REPLY: Token = Token::new(9);
// 3,048 - (999 instruction bytes + two line-ending bytes) = 2,047.
pub const SHORT_INSTRUCTIONS: u32 = 999;
pub const WORDS: &[u8] =
    b"charter 1 on a first wake leaves its brief 2,047 bytes of its host part's 3,048; it needs at least 2,048";

#[must_use]
pub fn short_charter() -> core::Charter {
    let mut charter = charter();
    charter.policy.instructions = bytes(SHORT_INSTRUCTIONS);
    charter
}
#[must_use]
pub fn parts(len: u32) -> Box<[core::CharterPart]> {
    Box::new([core::CharterPart { on: Reasons::FIRST, instructions: bytes(len) }])
}

#[must_use]
pub fn overlay(instructions: u32, part: Option<u32>) -> settings::Overlay {
    let mut overlay = settings::Overlay::empty();
    overlay.instructions = bytes(instructions);
    overlay.parts = match part {
        Some(bytes) => parts(bytes),
        None => Box::new([]),
    };
    overlay.shell = Some(false);
    overlay.resume = Some(false);
    overlay
}

#[must_use]
pub fn overlay_items(overlay: settings::Overlay) -> Box<[Item]> {
    Box::new([overlay_item(overlay)])
}

#[must_use]
pub fn overlay_item(overlay: settings::Overlay) -> Item {
    Item { setting: Setting::Charter(CHARTER), edit: Edit::Set(Value::Overlay(Box::new(overlay))) }
}

#[must_use]
pub fn with_items(input: PartyInput, items: Box<[Item]>) -> PartyInput {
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

#[must_use]
pub fn short_items() -> Box<[Item]> {
    Box::new([
        Item { setting: Setting::Rules, edit: Edit::Reset },
        Item { setting: Setting::Charter(CHARTER), edit: Edit::Set(Value::Charter(Box::new(short_charter()))) },
    ])
}
#[must_use]
pub fn change() -> PartyInput {
    {
        let change = Box::new(settings::Change { against: 1, items: short_items(), running: settings::Running::Stays });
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
#[must_use]
pub fn proposal() -> PartyInput {
    {
        let change =
            Box::new(settings::Proposed { against: 1, items: short_items(), reason: b"a charter".as_slice().into() });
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

pub const NEW_MODEL: u32 = settings::NUMBERS;
pub const EXTRA_NAME: &[u8] = b"scripted-next";
// Instructions (39), main name (8) and the offer (5) leave the 53-byte floor.
pub const REST_HOST: HostPart =
    HostPart { allowance: 105, floor: Cost { owned: 53, ..ZERO }, more: Cost { owned: 5, ..ZERO }, ..HOST };

#[must_use]
pub fn rest_charter() -> core::Charter {
    let mut charter = charter();
    charter.rest = true;
    charter.policy.agents = true;
    charter
}

fn extra_model() -> core::Model {
    core::Model { name: EXTRA_NAME.into(), ..charter().policy.model }
}

#[must_use]
pub fn added_model() -> settings::CatalogueModel {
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

#[must_use]
pub fn model_items() -> Box<[Item]> {
    Box::new([model_item()])
}

#[must_use]
pub fn model_item() -> Item {
    Item { setting: Setting::Model(NEW_MODEL), edit: Edit::Set(Value::Model(Box::new(added_model()))) }
}

#[must_use]
pub fn rest_items() -> Box<[Item]> {
    Box::new([
        Item { setting: Setting::Rules, edit: Edit::Reset },
        Item { setting: Setting::Charter(CHARTER), edit: Edit::Set(Value::Charter(Box::new(rest_charter()))) },
    ])
}

#[must_use]
pub fn limits_items() -> Box<[Item]> {
    Box::new([Item {
        setting: Setting::Limits,
        edit: Edit::Set(Value::Limits(Box::new([settings::Override {
            name: b"core.settings.alternatives".as_slice().into(),
            value: 1,
            reason: b"Allow one alternative".as_slice().into(),
        }]))),
    }])
}

pub fn rest_models(config: &mut core::Config, rest: bool, extra: bool) {
    config.defaults.charters[0].rest = rest;
    config.defaults.charters[0].policy.agents = true;
    if extra {
        config.settings.models = Box::new([charter().policy.model, extra_model()]);
    }
}

#[must_use]
pub fn no_alternatives() -> Limits {
    let mut limits = limits();
    limits.settings.alternatives = 0;
    limits
}

pub const FIXED_WORDS: &[u8] = b"charter 1 on a first wake is 66,012 bytes owned before its brief, past its allowance of 65,536; trim its text, parts or tool families";
#[must_use]
pub fn fixed_host(charter: &core::Charter) -> HostPart {
    let base = HostPart { bound: None, allowance: 65_536, ..HOST };
    let bytes = base.on_wake(charter, Reasons::FIRST).owned;
    HostPart {
        fixed: Cost {
            owned: 66_012_u64.checked_sub(bytes).expect("fixture charter is smaller than its fixed part"),
            ..ZERO
        },
        ..base
    }
}

#[must_use]
pub fn deployment_charter(name: &[u8]) -> core::Charter {
    core::Charter { name: Some(name.into()), ..charter() }
}

pub fn owner_records(config: &mut core::Config, extra: &[Record]) -> Box<[Record]> {
    config.owners[0].project = people::DEPLOYMENT;
    let owner = [
        people::Stored::Person {
            number: 1,
            identity: people::Identity {
                key: config.owners[0].identity.clone(),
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
    .map(Record::Core);
    let mut records = List::uncapped();
    for record in owner {
        records.push(record).expect("owner fixture row");
    }
    for record in extra {
        records.push(record.clone()).expect("extra fixture row");
    }
    records.into_boxed()
}

/// Bind the settings reply driver to the consuming binary's engine root.
#[macro_export]
macro_rules! room_fixture {
    ($root:path) => {
        pub mod step_room_fixture {
            use engine::{Delivery, Domain, Event, Limits, PartyInput, PartyRequest, Request};
            use jig_domain_people as people;
            use skein_lib::{Env, Queue};
            use $root as engine;

            pub fn rest_configuration(rest: bool, extra: bool) -> engine::Config {
                let mut config = super::step_start_fixture::config(7);
                config.host_part = $crate::room::REST_HOST;
                $crate::room::rest_models(&mut config.core, rest, extra);
                config
            }

            // Release the root's decisions against a durable store; the party is the only outside reader.
            #[expect(
                clippy::wildcard_enum_match_arm,
                reason = "this fixture only handles settings outputs and party replies"
            )]
            pub fn settled(root: &mut Domain, env: &Env<Limits>, input: PartyInput) -> people::Reply {
                // Each change needs fewer than 64 journal and child continuation handoffs.
                const HANDOFFS: u32 = 64;
                engine::try_step(root, env, Event::Party(input)).unwrap();
                let mut out = Queue::uncapped();
                for _ in 0..HANDOFFS {
                    engine::release(root, env, &mut out);
                    if let Some(request) = out.pop() {
                        match request {
                            Request::Store(engine::StoreRequest::Commit { number, .. }) => {
                                engine::try_step(
                                    root,
                                    env,
                                    Event::Store(engine::StoreInput::Committed { number, fill: 0 }),
                                )
                                .unwrap();
                            }
                            Request::Store(engine::StoreRequest::Catalogue { .. })
                            | Request::Party(PartyRequest::Catalogue { .. })
                            | Request::LimitSettingsCommitted { .. } => {}
                            Request::Party(PartyRequest::Deliver(Delivery::WebReply { reply, .. })) => return reply,
                            other => panic!("unexpected settings output: {other:?}"),
                        }
                    }
                }
                panic!("settings reply did not settle");
            }
        }
    };
}
