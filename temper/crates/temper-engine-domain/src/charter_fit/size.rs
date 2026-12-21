//! Measure the current charter wire layout directly from borrowed policy.

use jig_domain_link::Grant;
use skein_codec::{Reason, text_is_valid};
use smith_charter::v5::{CEILINGS, Path, paths};
use smith_domain_run::charter::{Grants, Llm, Speed};
use smith_domain_run::outcome::{ChangeSpec, FieldRule, OutcomeSpec, TextSpec, VerdictRule};
use smith_domain_run::{Charter, HostTool, Prices};

use super::{Bindings, Refusal};

const FLAG: u32 = 1;
const TAG: u32 = 1;
const U16: u32 = 2;
const U32: u32 = 4;
const U64: u32 = 8;
const SPAN: u32 = U64;

pub(super) fn measure(charter: &Charter, grants: &[Grant], bindings: &Bindings) -> Result<u64, Refusal> {
    // Endpoint resolution precedes wire validation, with carried models resolved first.
    for llm in &charter.models {
        endpoint_bytes(llm, bindings)?;
    }
    let main_endpoint = endpoint_bytes(&charter.llm, bindings)?;

    let mut size = Size { bytes: 0 };
    size.add(U16, paths::CHARTER_VERSION)?;
    size.text(&charter.instructions, CEILINGS.charter_instructions, paths::CHARTER_INSTRUCTIONS)?;
    size.list(charter.brief.sections.len(), CEILINGS.charter_brief, paths::CHARTER_BRIEF)?;
    for section in &charter.brief.sections {
        size.text(&section.title, CEILINGS.section_title, paths::SECTION_TITLE)?;
        size.text(&section.text, CEILINGS.section_body, paths::SECTION_BODY)?;
    }
    size.tools(&charter.grants)?;
    size.contract(&charter.outcome)?;
    size.add(TAG, paths::CHARTER_CONVENTIONS)?;
    if let Some(conventions) = &charter.conventions {
        size.text(&conventions.guide, CEILINGS.conventions_guide, paths::CONVENTIONS_GUIDE)?;
        size.optional_text(conventions.hooks.as_deref(), CEILINGS.conventions_hooks_some, paths::CONVENTIONS_HOOKS)?;
    }
    size.add(U32, paths::BUDGET_TURNS)?;
    size.add(U64, paths::BUDGET_SPEND)?;
    size.add(SPAN, paths::BUDGET_TIME)?;
    size.add(U32, paths::RESERVE_TURNS)?;
    size.add(SPAN, paths::RESERVE_TIME)?;
    size.llm(&charter.llm, main_endpoint, grants, bindings)?;
    size.list(charter.models.len(), CEILINGS.charter_models, paths::CHARTER_MODELS)?;
    for llm in &charter.models {
        size.llm(llm, endpoint_bytes(llm, bindings)?, grants, bindings)?;
    }
    size.add(SPAN, paths::CHARTER_WAITING)?;
    size.add(FLAG, paths::CHARTER_RESUME)?;
    size.add(TAG, paths::MODE_TAG)?;
    size.add(FLAG, paths::CHARTER_CONVERSATION)?;
    size.optional_fixed(charter.check_timeout.is_some(), SPAN, paths::CHARTER_CHECK_TIMEOUT)?;
    size.optional_text(charter.more.as_deref(), CEILINGS.charter_more_some, paths::CHARTER_MORE)?;
    Ok(u64::from(size.bytes))
}

fn endpoint_bytes(llm: &Llm, bindings: &Bindings) -> Result<u32, Refusal> {
    let number = llm.endpoint.0;
    let dialect = llm.dialect;
    bindings.endpoint_bytes(number, dialect).ok_or(Refusal::Endpoint { number, dialect })
}

fn schema(path: Path, reason: Reason) -> Refusal {
    Refusal::Schema { field: path.name(), reason }
}

fn length(len: usize, ceiling: u32, path: Path) -> Result<u32, Refusal> {
    let Ok(len) = u32::try_from(len) else {
        return Err(schema(path, Reason::Bound));
    };
    if len > ceiling {
        return Err(schema(path, Reason::Bound));
    }
    Ok(len)
}

struct Size {
    bytes: u32,
}

impl Size {
    fn add(&mut self, bytes: u32, path: Path) -> Result<(), Refusal> {
        self.bytes = self.bytes.checked_add(bytes).ok_or(schema(path, Reason::Bound))?;
        Ok(())
    }

    fn payload(&mut self, len: u32, path: Path) -> Result<(), Refusal> {
        self.add(U32, path)?;
        self.add(len, path)
    }

    fn text(&mut self, bytes: &[u8], ceiling: u32, path: Path) -> Result<(), Refusal> {
        let len = length(bytes.len(), ceiling, path)?;
        if !text_is_valid(bytes) {
            return Err(schema(path, Reason::Utf8));
        }
        self.payload(len, path)
    }

    fn list(&mut self, len: usize, ceiling: u32, path: Path) -> Result<(), Refusal> {
        length(len, ceiling, path)?;
        self.add(U32, path)
    }

    fn optional_text(&mut self, text: Option<&[u8]>, ceiling: u32, path: Path) -> Result<(), Refusal> {
        self.add(TAG, path)?;
        if let Some(text) = text {
            self.text(text, ceiling, path)?;
        }
        Ok(())
    }

    fn optional_fixed(&mut self, present: bool, width: u32, path: Path) -> Result<(), Refusal> {
        self.add(TAG, path)?;
        if present {
            self.add(width, path)?;
        }
        Ok(())
    }

    fn tools(&mut self, grants: &Grants) -> Result<(), Refusal> {
        self.add(FLAG, paths::FAMILIES_INSPECT)?;
        self.add(FLAG, paths::FAMILIES_MODIFY)?;
        self.add(FLAG, paths::FAMILIES_SHELL)?;
        self.add(FLAG, paths::FAMILIES_AGENTS)?;
        self.add(FLAG, paths::TOOLS_WAIT)?;
        self.change(grants.deliver.as_ref(), paths::TOOLS_DELIVER)?;
        self.add(FLAG, paths::TOOLS_SAVE)?;
        self.list(grants.host_tools.len(), CEILINGS.tools_host, paths::TOOLS_HOST)?;
        for tool in &grants.host_tools {
            self.host_tool(tool)?;
        }
        self.add(U16, paths::TOOLS_CONTRACT)
    }

    fn host_tool(&mut self, tool: &HostTool) -> Result<(), Refusal> {
        self.add(FLAG, paths::HOST_TOOL_RESERVE)?;
        self.text(&tool.name, CEILINGS.host_tool_name, paths::HOST_TOOL_NAME)?;
        self.text(&tool.description, CEILINGS.host_tool_description, paths::HOST_TOOL_DESCRIPTION)?;
        let input = length(tool.schema.len(), CEILINGS.host_tool_input, paths::HOST_TOOL_INPUT)?;
        self.payload(input, paths::HOST_TOOL_INPUT)?;
        self.add(TAG, paths::EFFECT_TAG)?;
        self.add(SPAN, paths::HOST_TOOL_DEADLINE)
    }

    fn contract(&mut self, outcome: &OutcomeSpec) -> Result<(), Refusal> {
        self.text_spec(outcome.report.as_ref(), paths::CONTRACT_REPORT)?;
        self.list(outcome.verdicts.len(), CEILINGS.contract_verdicts, paths::CONTRACT_VERDICTS)?;
        for verdict in &outcome.verdicts {
            self.verdict(verdict)?;
        }
        self.change(outcome.change.as_ref(), paths::CONTRACT_CHANGE)?;
        self.text_spec(outcome.failure.as_ref(), paths::CONTRACT_FAILURE)
    }

    fn text_spec(&mut self, spec: Option<&TextSpec>, path: Path) -> Result<(), Refusal> {
        self.add(TAG, path)?;
        if let Some(spec) = spec {
            self.add(U32, paths::TEXT_RULE_MAX)?;
            self.fields(&spec.fields, CEILINGS.text_rule_fields, paths::TEXT_RULE_FIELDS)?;
        }
        Ok(())
    }

    fn verdict(&mut self, spec: &VerdictRule) -> Result<(), Refusal> {
        self.text(&spec.name, CEILINGS.verdict_rule_label, paths::VERDICT_RULE_LABEL)?;
        self.add(U32, paths::VERDICT_RULE_TEXT_MAX)?;
        self.fields(&spec.fields, CEILINGS.verdict_rule_fields, paths::VERDICT_RULE_FIELDS)?;
        self.add(U32, paths::VERDICT_RULE_LEAST)?;
        self.add(U32, paths::VERDICT_RULE_MOST)?;
        self.list(spec.items.kinds.len(), CEILINGS.verdict_rule_kinds, paths::VERDICT_RULE_KINDS)?;
        for item in &spec.items.kinds {
            self.text(&item.kind, CEILINGS.item_kind_kind, paths::ITEM_KIND_KIND)?;
            self.fields(&item.fields, CEILINGS.item_kind_fields, paths::ITEM_KIND_FIELDS)?;
        }
        Ok(())
    }

    fn change(&mut self, spec: Option<&ChangeSpec>, path: Path) -> Result<(), Refusal> {
        self.add(TAG, path)?;
        if let Some(spec) = spec {
            self.add(FLAG, paths::CHANGE_RULE_CHECKS_MUST_PASS)?;
            self.fields(&spec.fields, CEILINGS.change_rule_fields, paths::CHANGE_RULE_FIELDS)?;
        }
        Ok(())
    }

    fn fields(&mut self, fields: &[FieldRule], ceiling: u32, path: Path) -> Result<(), Refusal> {
        self.list(fields.len(), ceiling, path)?;
        for field in fields {
            self.text(&field.name, CEILINGS.field_rule_name, paths::FIELD_RULE_NAME)?;
            self.add(U32, paths::FIELD_RULE_MAX)?;
            self.add(FLAG, paths::FIELD_RULE_OPTIONAL)?;
            self.optional_text(field.line.as_deref(), CEILINGS.field_rule_line_some, paths::FIELD_RULE_LINE)?;
        }
        Ok(())
    }

    fn llm(&mut self, llm: &Llm, endpoint: u32, grants: &[Grant], bindings: &Bindings) -> Result<(), Refusal> {
        // Bindings supply the length of the configured UTF-8 endpoint text.
        if endpoint > CEILINGS.llm_endpoint {
            return Err(schema(paths::LLM_ENDPOINT, Reason::Bound));
        }
        self.payload(endpoint, paths::LLM_ENDPOINT)?;
        self.optional_fixed(llm.account.is_some(), U32, paths::LLM_ACCOUNT)?;
        self.text(&llm.model, CEILINGS.llm_model, paths::LLM_MODEL)?;
        self.optional_text(llm.effort.as_deref(), CEILINGS.llm_effort_some, paths::LLM_EFFORT)?;
        self.add(U32, paths::LLM_WINDOW)?;
        self.add(U32, paths::LLM_OUTPUT)?;
        self.prices(&llm.prices)?;
        self.add(TAG, paths::LLM_SPEED)?;
        if let Some(speed) = &llm.speed {
            self.speed(speed)?;
        }
        // The assignment's route replaces the source LLM's display reference.
        let reference = bindings.context_routes.reference(llm.endpoint.0, &llm.model, llm.account, grants);
        self.optional_fixed(reference.is_some(), U32, paths::LLM_CONTEXT_REFERENCE)
    }

    fn speed(&mut self, speed: &Speed) -> Result<(), Refusal> {
        self.text(&speed.name, CEILINGS.speed_name, paths::SPEED_NAME)?;
        self.list(speed.also.len(), CEILINGS.speed_also, paths::SPEED_ALSO)?;
        for name in &speed.also {
            self.text(name, CEILINGS.speed_also_item, paths::SPEED_ALSO)?;
        }
        self.prices(&speed.prices)
    }

    fn prices(&mut self, prices: &Prices) -> Result<(), Refusal> {
        self.add(U64, paths::PRICES_INPUT)?;
        self.add(U64, paths::PRICES_CACHED)?;
        self.optional_fixed(prices.cache_write.is_some(), U64, paths::PRICES_CACHE_WRITE)?;
        self.add(U64, paths::PRICES_OUTPUT)?;
        self.add(U32, paths::PRICES_UNIT)
    }
}
