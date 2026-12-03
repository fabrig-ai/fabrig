//! Whole setting values at the engine's admission (jig/docs/design/client/domain/client/README.md, 11).

use jig_client::contract as c;
use jig_client_protocol_link::{Limits, translate::reads};
use jig_client_protocol_wire::{self as w, Record as _};
use jig_domain_core::{ConfiguredPolicy, authority, reads::SettingDocument, settings as s};
use jig_domain_people::{MODEL_NAME_BYTES, PermissionRole};
use jig_protocol_config as config;
use jig_protocol_engine_clients::{Model, translate};
use skein_lib::{List, Reader, Writer};

// The first settings revision and the single bit for the first configured model.
const DEFAULT_REVISION: u32 = 1;
const FIRST_MODEL: authority::Models = authority::Models::Named(1);
// Core catalogue admission uses MODEL_NAME_BYTES for the shown name too.
const MODEL_BYTES: usize = MODEL_NAME_BYTES as usize;
const CONFIGURED_NAME: &[u8] = &[b'm'; MODEL_BYTES];
const SHOWN_NAME: &[u8] = &[b'S'; MODEL_BYTES];

fn stock_engine() -> config::Engine {
    let document = config::document(
        &temper_config_shell::init_document(false),
        &config::DocumentLimits { bytes: 1_048_576, tokens: 16_384, depth: 32 },
    )
    .expect("bare init document");
    let at = document.member(0, b"engine").expect("engine member");
    temper_engine_service_startup::startup::engine_with(
        &document,
        at,
        &config::Directories::working(),
        &temper_engine_service_startup::stock::Given::Stock,
    )
    .expect("stock engine")
}

fn clients() -> [(&'static str, Limits); 4] {
    [
        ("terminal/TUI", temper_client_shell_terminal::limits::native().client),
        ("web", temper_client_shell_web::limits::client_for(false)),
        ("web small window", temper_client_shell_web::limits::client_for(true)),
        ("tools", temper_client_tools::limits::client()),
    ]
    .map(|(shell, preset)| {
        let client = preset.client;
        (shell, Limits::new(client.domain, client.exchanges).expect("shipped client limits"))
    })
}

fn encoded_setting(engine: &config::Engine, models: &[Model], setting: s::Setting, value: s::Value) -> Box<[u8]> {
    let document = SettingDocument {
        setting,
        revision: DEFAULT_REVISION,
        value: Some(value),
        overlay: None,
        application: None,
        proposed: None,
        project: None,
    };
    let wire = &engine.limits.clients.wire;
    let record = w::ReadValue::Setting(
        translate::settings::setting_document(&document, models, wire).expect("engine setting document"),
    );
    let mut writer = Writer::new(skein_lib::usize_of(record.measure(wire).expect("engine setting fits its wire")));
    record.write(wire, &mut writer).expect("engine writes the measured setting");
    writer.finish()
}

fn received_setting(shell: &str, limits: &Limits, bytes: &[u8], member: &str) -> c::SettingValue {
    let read = reads::value(bytes, limits).unwrap_or_else(|problem| {
        let wire_problem = w::ReadValue::decode(limits.receiving(), &mut Reader::new(bytes)).err();
        panic!("{shell} refused {member}: {problem:?}, codec error: {wire_problem:?}");
    });
    let c::ReadValue::Setting(document) = read else { panic!("{shell}: expected a setting document") };
    document.value.expect("setting value")
}

#[test]
fn a_charter_keeps_the_whole_configured_model_name() {
    let engine = stock_engine();
    let mut charter = engine.charters.first().expect("stock charter").clone();
    charter.policy.model.name = CONFIGURED_NAME.into();
    let bytes =
        encoded_setting(&engine, &[], s::Setting::Charter(charter.number), s::Value::Charter(Box::new(charter)));
    for (shell, limits) in clients() {
        let c::SettingValue::Charter(charter) = received_setting(shell, &limits, &bytes, "SettingModel.name") else {
            panic!("{shell}: expected a charter")
        };
        assert_eq!(charter.model.name.bytes(), CONFIGURED_NAME, "{shell}");
    }
}

fn encoded_catalogue_entry(engine: &config::Engine, entry: s::CatalogueModel) -> Box<[u8]> {
    encoded_setting(engine, &[], s::Setting::Model(entry.number), s::Value::Model(Box::new(entry)))
}

#[test]
fn a_catalogue_entry_keeps_the_whole_configured_model_name() {
    let engine = stock_engine();
    let bytes = encoded_catalogue_entry(&engine, configured_model(&engine));
    for (shell, limits) in clients() {
        let c::SettingValue::Model(entry) = received_setting(shell, &limits, &bytes, "SettingModel.name") else {
            panic!("{shell}: expected a catalogue entry")
        };
        assert_eq!(entry.model.name.bytes(), CONFIGURED_NAME, "{shell}");
    }
}

fn configured_model(engine: &config::Engine) -> s::CatalogueModel {
    let mut entry = engine.llm.models.first().expect("first configured model").clone();
    entry.model.name = CONFIGURED_NAME.into();
    entry
}

#[test]
fn a_model_set_keeps_the_whole_configured_model_name() {
    let engine = stock_engine();
    let models = translate::llm::catalogue(&[configured_model(&engine)]);
    let mut rules = engine.rules.clone();
    rules.ceiling.models = FIRST_MODEL;
    let bytes = encoded_setting(&engine, &models, s::Setting::Rules, s::Value::Rules(Box::new(rules)));
    let expected = Some(c::AuthorityModels::Named(List::from_boxed(Box::new([Box::from(CONFIGURED_NAME)]))));
    for (shell, limits) in clients() {
        let c::SettingValue::Rules(rules) = received_setting(shell, &limits, &bytes, "ModelSetNames.names[]") else {
            panic!("{shell}: expected rules")
        };
        assert_eq!(rules.ceiling.models, expected, "{shell}");
    }
}

#[test]
fn a_catalogue_entry_keeps_the_whole_shown_name() {
    let engine = stock_engine();
    let mut entry = engine.llm.models.first().expect("stock model").clone();
    entry.shown = Some(SHOWN_NAME.into());
    let bytes = encoded_catalogue_entry(&engine, entry);
    for (shell, limits) in clients() {
        let c::SettingValue::Model(entry) = received_setting(shell, &limits, &bytes, "CatalogueEntry.shown") else {
            panic!("{shell}: expected a catalogue entry")
        };
        assert_eq!(entry.shown.as_ref().map(c::Text::bytes), Some(SHOWN_NAME), "{shell}");
    }
}

#[test]
fn a_policy_keeps_every_permission_the_stock_admits() {
    let engine = stock_engine();
    let policy = engine.policies.first().expect("stock policy");
    let role = policy.roles.first().expect("stock permission mapping");
    let count = u16::try_from(engine.limits.core.settings.permissions).expect("stock permissions fit u16");
    let permissions: Box<[_]> = (1..=count).map(|permission| PermissionRole { permission, ..*role }).collect();
    let value = ConfiguredPolicy {
        name: policy.name.clone(),
        policy: policy.policy.clone(),
        templates: policy.templates.clone(),
        permissions: permissions.clone(),
    };
    let bytes = encoded_setting(&engine, &[], s::Setting::Policy(policy.number), s::Value::Policy(Box::new(value)));
    for (shell, limits) in clients() {
        let c::SettingValue::Policy(policy) = received_setting(shell, &limits, &bytes, "SettingPolicy.permissions")
        else {
            panic!("{shell}: expected a policy")
        };
        let expected = permissions.iter().map(|p| c::PolicyPermission {
            connector: p.connector,
            permission: p.permission,
            role: p.role,
        });
        assert!(policy.permissions.iter().copied().eq(expected), "{shell}: lost or changed permissions");
    }
}
