//! The reference cases' defaults in the real loop.
mod values;
pub use values::items;

use crate::fixtures::{COORDINATOR_CHARTER, COPY_CHARTER, COPY_TEMPLATE};
use jig_domain_core::settings::Defaults;
use serde_json::Value;
use skein_lib::Duration;

pub(crate) fn apply(defaults: &mut Defaults, flags: &Value, stock_period_spend: u64) {
    // Project-period budgets stay in policy 1; the deployment keeps its stock period.
    defaults.rules.period_spend = stock_period_spend;
    let template = defaults.templates.iter_mut().find(|t| t.number == COPY_TEMPLATE).expect("copy template");
    template.contract = jig_domain_tasks::Contract::Report {
        words: u32::try_from(flags["report_words"].as_u64().expect("case report words")).expect("report words"),
    };
    if let Some(cap) = flags["cap"].as_u64() {
        template.budget = jig_domain_people::TemplateBudget::AsAllowed { cap: Some(cap) };
    }
    let chat = defaults.charters.iter().find(|c| c.number == COPY_CHARTER).expect("copy charter").clone();
    let coordinator =
        defaults.charters.iter_mut().find(|c| c.number == COORDINATOR_CHARTER).expect("coordinator charter");
    // Use the fixture's short parks and wake policy, but keep the work tools.
    let tools = coordinator.policy.tools;
    coordinator.policy.clone_from(&chat.policy);
    coordinator.policy.tools = tools;
    coordinator.wake = chat.wake;
    if let Some(resume) = flags["resume"].as_bool() {
        coordinator.policy.resume = resume;
    }
    if flags["second_wait_ms"].is_number() || flags["second_resume"].is_boolean() {
        let mut second = coordinator.clone();
        let implementer = defaults.charters.iter_mut().find(|c| c.number == 2).expect("implementer charter");
        second.number = implementer.number;
        second.name.clone_from(&implementer.name);
        if let Some(wait) = flags["second_wait_ms"].as_u64() {
            second.policy.waiting = Duration::from_millis(wait);
        }
        if let Some(resume) = flags["second_resume"].as_bool() {
            second.policy.resume = resume;
        }
        *implementer = second;
    }
}
