//! Typed project settings and revision fixtures for the engine root's steps.
use skein_lib::{Env, Queue};
use temper_client_protocol_wire::v1::Record as _;
use temper_engine_domain_boundary::KindValue;
use temper_engine_domain_forge::{self as forge, settings};

pub const PROJECT: u32 = 1;
pub const RULE: u32 = 1;
// The typed fixture carries the encoding's entrance-measured size.
pub const RULE_BYTES: u32 = 32;
pub const KIND_LANDING: u32 = 4;
pub const PROJECT_RULES: u32 = 2;
pub const PROJECT_RULE: u32 = 2;
pub const LANDING_NUMBER: u32 = 1;
pub const CI_REPOSITORY: skein_forge::api::Repository = skein_forge::api::Repository { forge: 1, repository: 21 };
pub const CI_COMMIT: skein_forge::api::Commit = [
    0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xde, 0xad, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0,
];
pub const REFUSED_CI_COMMIT: skein_forge::api::Commit = [0xcd; 32];

#[must_use]
pub fn rule(ci: bool) -> settings::SizedValue {
    settings::SizedValue {
        size: RULE_BYTES,
        value: settings::Value::Rule(settings::LandingRule {
            sets: Box::new([]),
            pattern: forge::GatePattern {
                segments: Box::new([Box::from(b"forge".as_slice())]),
                last: forge::GateLast::Open(Box::default()),
            },
            enforce: true,
            ci,
            up_to_date: true,
            gates: Box::default(),
            approvals: Box::default(),
        }),
    }
}

#[must_use]
pub fn sized_landing(value: settings::Value) -> settings::SizedValue {
    let size = if let settings::Value::Landing(v) = &value {
        settings::landing_record(v).measure(&temper_client_protocol_wire::v1::CEILINGS).expect("within ceilings")
    } else {
        let settings::Value::Gates(v) = &value else { panic!("landing setting fixture") };
        settings::gates_record(v).measure(&temper_client_protocol_wire::v1::CEILINGS).expect("within ceilings")
    };
    settings::SizedValue { value, size }
}

#[must_use]
pub fn home_revision(revision: forge::ChecksRevision, path: &[u8], file: &[u8]) -> forge::DotTemperRevision {
    forge::DotTemperRevision {
        project: PROJECT,
        home: CI_REPOSITORY,
        number: revision.number,
        commit: Some(revision.commit),
        method: true,
        delivery_hook: false,
        files: Box::new([forge::DotTemperFile { path: path.into(), bytes: file.into() }]),
        observed: revision.number,
        refused: None,
    }
}

const NEW_PROJECT_RULE: u32 = 3;
const LANDING_REVISION: forge::ChecksRevision = forge::ChecksRevision { number: 1, commit: CI_COMMIT };

#[must_use]
pub fn landing_file_revision(home: skein_forge::api::Repository) -> forge::DotTemperRevision {
    forge::DotTemperRevision {
        home,
        observed: 2,
        refused: Some(forge::DotTemperRefusal {
            commit: Some(REFUSED_CI_COMMIT),
            observed: 2,
            words: b"read refused".as_slice().into(),
        }),
        ..home_revision(LANDING_REVISION, b".temper/landing.toml", b"[landing]\nbatch = 1\n")
    }
}

#[must_use]
pub fn stored_queue() -> settings::ProjectLanding {
    // Kind 4's stored batch differs from the file's and the default.
    settings::ProjectLanding { batch: 2, ..settings::ProjectLanding::default() }
}

#[must_use]
pub fn landing_item(landing: settings::ProjectLanding) -> KindValue {
    KindValue {
        kind: KIND_LANDING,
        scope: PROJECT,
        number: LANDING_NUMBER,
        value: sized_landing(settings::Value::Landing(landing)),
    }
}

#[must_use]
pub fn project_rule_value(number: u32, ci: bool) -> KindValue {
    KindValue { kind: PROJECT_RULES, scope: PROJECT, number, value: rule(ci) }
}

pub fn seed_landing_kinds(
    connector: &mut forge::Domain,
    env: &Env<forge::Limits>,
    revision: Option<forge::DotTemperRevision>,
) {
    connector.give_settings_defaults(Box::new([settings::Stock {
        kind: PROJECT_RULES,
        scope: 0,
        number: RULE,
        value: rule(true),
    }]));
    if let Some(revision) = revision {
        restore(connector, env, forge::Stored::DotTemperRevision(revision));
    }
    for value in [landing_item(stored_queue()), project_rule_value(PROJECT_RULE, false)] {
        restore(connector, env, landing_kind_row(value, settings::SettingSlot::Change));
    }
}

#[must_use]
pub fn landing_kind_row(value: KindValue, slot: settings::SettingSlot) -> forge::Stored {
    forge::Stored::Setting(settings::SettingRow {
        key: settings::SettingKey { kind: value.kind, scope: value.scope, number: value.number, slot },
        edit: settings::Edit::Set(value.value),
    })
}

fn restore(connector: &mut forge::Domain, env: &Env<forge::Limits>, record: forge::Stored) {
    forge::step(connector, env, forge::Event::Restore { record }, &mut Queue::uncapped());
}

#[must_use]
pub fn changed_landing_kinds() -> [KindValue; 4] {
    [
        project_rule_value(NEW_PROJECT_RULE, true),
        project_rule_value(PROJECT_RULE, true),
        project_rule_value(RULE, false),
        landing_item(settings::ProjectLanding::default()),
    ]
}
