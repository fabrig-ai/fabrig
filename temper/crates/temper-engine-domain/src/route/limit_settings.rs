//! Notify the service of settings decisions after durability
//! (temper/docs/design/protocol/configuration/limit-settings.md, 4).
use alloc::boxed::Box;
use jig_domain_contract::settings::Facts;
use jig_domain_core::{self as core, settings as s};
use skein_lib::Env;
use temper_engine_domain_forge::settings;

use crate::{Decision, Delivery, Domain, Limits};

pub(super) fn saved(domain: &mut Domain, record: &core::Record) {
    let core::Record::Core(core::CoreRecord::Settings(s::Record::Revision { history: false, revision })) = record
    else {
        return;
    };
    if !domain.ready() || revision.head.number != domain.settings_revision() {
        return;
    }
    let mut named = false;
    for item in &revision.items {
        named |= item.setting == s::Setting::Limits;
    }
    for item in &revision.applications {
        named |= item.kind == 22;
    }
    if named {
        domain.limit_revision = Some(revision.head.number);
    }
}

pub(super) fn committed(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, facts: &Facts) {
    if domain.limit_revision.take() != Some(facts.against) {
        return;
    }
    let temper = if let Some(settings::SizedValue { value: settings::Value::Limits(values), .. }) =
        domain.forge.setting(22, 0, 1)
    {
        values.clone()
    } else {
        Box::new([])
    };
    super::emit(
        decision,
        &env.limits,
        Delivery::LimitSettingsCommitted { revision: facts.against, jig: facts.current.limits.clone(), temper },
    );
}
