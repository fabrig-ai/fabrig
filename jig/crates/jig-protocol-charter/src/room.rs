//! Room for a hosted charter's fixed parts and its brief
//! (jig/docs/design/domain/engine/decoding.md, 8).
use crate::{assignment::NO_CHANGE, hosted};
use jig_domain_core_vocabulary::{self as core, settings};
use settings::charter_room::{self, ModelSize, ToolSize};
use skein_lib::{List, len_u64};
use smith_charter::{Record, v5 as wire};

pub use charter_room::Unfit;

/// The hosted charter codec expressed as the engine's sizing terms.
#[derive(Clone, Debug)]
pub struct Room {
    sizing: charter_room::Room,
    endpoint_limit: u32,
}

impl Room {
    #[must_use]
    pub fn new(codec: wire::Limits, limits: &core::Limits, room: u64) -> Self {
        let ceilings = wire::CEILINGS;
        let alias_frame =
            wire::Speed::encoded_bound(&wire::Limits { speed_name: 0, speed_also: 1, speed_also_item: 0, ..codec })
                .expect("one alias of zero length fits the codec bound")
                .checked_sub(wire::Speed::ENCODED_AT_ZERO)
                .expect("one alias adds to the speed frame");
        Self {
            sizing: charter_room::Room {
                fixed: fixed_bound(&codec, limits),
                model: ModelSize {
                    fixed: wire::Llm::ENCODED_AT_ZERO,
                    endpoint_bytes: 0,
                    model_bytes: codec.llm_model.min(ceilings.llm_model),
                    effort_bytes: codec.llm_effort_some.min(ceilings.llm_effort_some),
                    speed_bytes: codec.speed_name.min(ceilings.speed_name),
                    aliases: codec.speed_also.min(ceilings.speed_also),
                    alias_bytes: codec.speed_also_item.min(ceilings.speed_also_item),
                    alias_frame,
                },
                alternatives: limits.settings.alternatives,
                encoded_alternatives: codec.charter_models.min(ceilings.charter_models),
                tools: List::uncapped(),
                ceiling: room,
            },
            endpoint_limit: codec.llm_endpoint.min(ceilings.llm_endpoint),
        }
    }

    #[must_use]
    pub const fn bytes(&self) -> u64 {
        self.sizing.ceiling
    }

    #[must_use]
    pub fn into_sizing(self) -> charter_room::Room {
        self.sizing
    }

    /// A model can take a different configured name through its account's endpoint way.
    pub fn endpoint(&mut self, name: &[u8]) {
        let bytes = u32::try_from(name.len()).unwrap_or(u32::MAX);
        self.sizing.model.endpoint_bytes = self.sizing.model.endpoint_bytes.max(bytes.min(self.endpoint_limit));
    }

    /// Price a declaration once. Zero means that every run is offered the tool.
    pub fn tool(&mut self, family: u64, name: &[u8], description: &[u8], schema: &[u8]) {
        self.sizing
            .tools
            .push(ToolSize { family, bytes: tool_size(name, description, schema) })
            .expect("configured tool declarations");
    }

    #[must_use]
    pub fn encoded_bound(&self, charter: &core::Charter, models: &[settings::CatalogueModel]) -> Option<u64> {
        self.sizing.encoded_bound(charter, models)
    }

    /// # Errors
    /// The encoded bound overflows or does not fit the hosted charter field.
    pub fn check(&self, charter: &core::Charter, models: &[settings::CatalogueModel]) -> Result<(), Unfit> {
        self.sizing.check(charter, models)
    }
}

fn fixed_bound(codec: &wire::Limits, limits: &core::Limits) -> Option<u64> {
    let frame = frame_bound(codec, limits.tasks.contract_choices)?;
    let no_change = wire::VerdictRule::ENCODED_AT_ZERO.checked_add(len_u64(NO_CHANGE.len()))?;
    frame.checked_add(no_change)?.checked_add(brief_bound(codec, &limits.brief)?)
}

fn frame_bound(codec: &wire::Limits, contract_choices: u32) -> Option<u64> {
    // The charter frame includes one model. Subtract it before sizing the
    // main and all alternative models together at their offered widths.
    wire::Charter::encoded_bound(&wire::Limits {
        charter_instructions: 0,
        charter_brief: 0,
        charter_models: 0,
        tools_host: 0,
        // Report and failure have no fields. Change and deliver carry title
        // and body. A verdict's label is a u32 and it never has item kinds.
        text_rule_fields: 0,
        change_rule_fields: codec.change_rule_fields.min(2),
        verdict_rule_label: codec.verdict_rule_label.min(10),
        verdict_rule_kinds: 0,
        verdict_rule_fields: codec.verdict_rule_fields.min(jig_domain_core_vocabulary::tasks::VERDICT_FIELDS),
        contract_verdicts: codec.contract_verdicts.min(contract_choices),
        // Jig's hosted field rules never carry a line. Keep the option's framing.
        field_rule_line_some: 0,
        ..*codec
    })?
    .checked_sub(wire::Llm::encoded_bound(codec)?)
}

fn tool_size(name: &[u8], description: &[u8], schema: &[u8]) -> Option<u64> {
    wire::HostTool::ENCODED_AT_ZERO
        .checked_add(len_u64(name.len()))?
        .checked_add(len_u64(description.len()))?
        .checked_add(len_u64(schema.len()))
}

fn brief_bound(codec: &wire::Limits, brief: &jig_domain_core_vocabulary::brief::Limits) -> Option<u64> {
    let sections = u64::from(brief.sections.min(codec.charter_brief).min(wire::CEILINGS.charter_brief));
    if sections == 0 {
        return Some(0);
    }
    // Placed text spends one brief budget. Missing sections get a marker
    // in translation. Only the single Now takes its title from placed text.
    let entry = wire::Section::ENCODED_AT_ZERO
        .checked_add(len_u64(hosted::TRANSCRIPT_TITLE.len()))?
        .checked_add(len_u64(hosted::MISSING.len()))?;
    u64::from(brief.brief_bytes)
        .checked_add(sections.checked_mul(entry)?)?
        .checked_add(u64::from(codec.section_title.min(wire::CEILINGS.section_title)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosted_charter_room_does_not_reserve_field_line_text() {
        // One field in each of the change and deliver records.
        const FRAME: u64 =
            wire::Charter::ENCODED_AT_ZERO - wire::Llm::ENCODED_AT_ZERO + 2 * wire::FieldRule::ENCODED_AT_ZERO;
        let codec = wire::Limits {
            change_rule_fields: 1,
            field_rule_line_some: wire::CEILINGS.field_rule_line_some,
            ..wire::CEILINGS.at_most(0)
        };
        assert_eq!(frame_bound(&codec, 0), Some(FRAME));
    }
}
