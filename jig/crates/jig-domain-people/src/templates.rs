//! Template defaults served to clients (protocol/configuration-templates.md, 1).
pub use jig_domain_contract::recipes::{TemplateBudget, TemplateDeadline};
/// Who executes work filled from a template.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TemplateExecutor {
    Charter(u32),
    Chosen,
}
/// A project's override of the named template; absent fields keep its defaults.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TemplateOverride {
    pub template: u32,
    pub executor: Option<TemplateExecutor>,
    pub budget: Option<TemplateBudget>,
    pub deadline: Option<TemplateDeadline>,
    pub priority: Option<u32>,
}
