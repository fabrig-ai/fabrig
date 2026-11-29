//! Room for a hosted charter's fixed parts and its brief
//! (jig/docs/design/domain/engine/decoding.md, 8).
use crate::{assignment::NO_CHANGE, hosted};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::{self as core, settings};
use skein_lib::{Decimal, List, ReplyTo, len_u64};
use smith_charter::{Record, v5 as wire};

/// The host's room and the limits common to its configured charters.
#[derive(Debug)]
pub struct Room {
    codec: wire::Limits,
    brief: jig_domain_brief::Limits,
    choices: u32,
    models: u32,
    endpoint_bytes: u32,
    tools: List<ToolSize>,
    ceiling: u64,
}

#[derive(Debug)]
struct ToolSize {
    family: u64,
    bytes: Option<u64>,
}

/// A configured charter and the room it needs, or no bound on arithmetic failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unfit {
    pub charter: u32,
    pub bound: Option<u64>,
    pub room: u64,
}

impl Unfit {
    #[must_use]
    pub fn words(self) -> Box<[u8]> {
        let charter = Decimal::of(u64::from(self.charter));
        let bound = Decimal::of(self.bound.unwrap_or(0));
        let needed = match self.bound {
            Some(_) => bound.as_bytes(),
            None => b"unrepresentable",
        };
        let room = Decimal::of(self.room);
        skein_lib::bytes::concat(&[
            b"charter ",
            charter.as_bytes(),
            b" encoded bound ",
            needed,
            b" exceeds host charter room ",
            room.as_bytes(),
            b" bytes",
        ])
    }

    /// The restore's existing refusal of a changed charter setting.
    #[must_use]
    pub const fn restore_failure(self) -> core::start::Failure {
        core::start::Failure::Settings {
            failure: settings::Failure {
                setting: settings::Setting::Charter(self.charter),
                fault: settings::Fault::Shape,
                detail: None,
            },
            changed: true,
        }
    }
}

impl Room {
    #[must_use]
    pub fn new(codec: wire::Limits, limits: &core::Limits, room: u64) -> Self {
        Self {
            codec,
            brief: limits.brief,
            choices: limits.tasks.contract_choices,
            models: limits.settings.alternatives,
            endpoint_bytes: 0,
            tools: List::uncapped(),
            ceiling: room,
        }
    }

    #[must_use]
    pub const fn bytes(&self) -> u64 {
        self.ceiling
    }

    /// A model can take a different configured name through its account's endpoint way.
    pub fn endpoint(&mut self, name: &[u8]) {
        let bytes = u32::try_from(name.len()).unwrap_or(u32::MAX);
        self.endpoint_bytes = self.endpoint_bytes.max(bytes);
    }

    /// Price a declaration once. Zero means that every run is offered the tool.
    pub fn tool(&mut self, family: u64, name: &[u8], description: &[u8], schema: &[u8]) {
        self.tools
            .push(ToolSize { family, bytes: tool_size(name, description, schema) })
            .expect("configured tool declarations");
    }

    /// Fixed charter framing, tools and policy, beside the aggregate brief budget.
    #[must_use]
    pub fn encoded_bound(&self, charter: &core::Charter, models: &[settings::CatalogueModel]) -> Option<u64> {
        self.bound_with_add(charter, models, None)
    }

    fn bound_with_add(
        &self,
        charter: &core::Charter,
        models: &[settings::CatalogueModel],
        added: Option<&[u8]>,
    ) -> Option<u64> {
        let codec = self.model_codec();
        let frame = wire::Charter::encoded_bound(&wire::Limits {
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
            verdict_rule_fields: codec.verdict_rule_fields.min(jig_domain_tasks::VERDICT_FIELDS),
            contract_verdicts: codec.contract_verdicts.min(self.choices),
            ..codec
        })?
        .checked_sub(wire::Llm::encoded_bound(&codec)?)?;
        let no_change = wire::VerdictRule::ENCODED_AT_ZERO.checked_add(len_u64(NO_CHANGE.len()))?;
        frame
            .checked_add(no_change)?
            .checked_add(self.policy_bound(charter, models, added)?)?
            .checked_add(brief_bound(&codec, &self.brief)?)?
            .checked_add(self.tool_bound(charter.policy.tools.0)?)
    }

    fn model_codec(&self) -> wire::Limits {
        wire::Limits { llm_endpoint: self.codec.llm_endpoint.min(self.endpoint_bytes), ..self.codec }
    }

    fn policy_bound(
        &self,
        charter: &core::Charter,
        models: &[settings::CatalogueModel],
        added: Option<&[u8]>,
    ) -> Option<u64> {
        let mut widest = self.model_bound(&charter.policy.model)?;
        for model in &charter.policy.alternatives {
            widest = widest.max(self.model_bound(model)?);
        }
        let mut offered = 0_u32;
        for row in models {
            if !row.withdrawn && !row.model.is_hole() && offers(charter, &row.model.name) {
                offered = offered.checked_add(1)?;
                widest = widest.max(self.model_bound(&row.model)?);
            }
        }
        if let Some(name) = added
            && offers(charter, name)
        {
            offered = offered.checked_add(1)?;
            // Model additions start at standard speed with no efforts.
            widest = widest.max(wire::Llm::encoded_bound(&wire::Limits {
                llm_model: self.codec.llm_model.min(count(name)),
                llm_effort_some: 0,
                speed_name: 0,
                speed_also: 0,
                ..self.model_codec()
            })?);
        }
        let named = u32::try_from(charter.policy.alternatives.len()).ok()?.checked_add(1)?;
        let allowed = if charter.rest { named.max(self.models.checked_add(1)?) } else { named };
        // A task's subagents can name its main model again. Count the main
        // once, then the widest choice for every allowed subagent.
        let alternatives =
            allowed.min(offered.max(named)).min(self.codec.charter_models).min(wire::CEILINGS.charter_models);
        let mut bytes = len_u64(charter.policy.instructions.len());
        // A wake can carry several reasons at once; count all parts and joins.
        for part in &charter.parts {
            bytes = bytes.checked_add(2)?.checked_add(len_u64(part.instructions.len()))?;
        }
        bytes.checked_add(widest.checked_mul(u64::from(alternatives).checked_add(1)?)?)
    }

    fn model_bound(&self, model: &core::Model) -> Option<u64> {
        let codec = self.model_codec();
        let mut effort = match &model.effort {
            Some(name) => count(name),
            None => 0,
        };
        for name in &model.efforts {
            effort = effort.max(count(name));
        }
        let mut speed = 0;
        let mut aliases = 0;
        let mut alias = 0;
        if let Some(name) = model.standard_speed_override() {
            speed = count(name);
        }
        for value in &model.speeds {
            speed = speed.max(count(&value.name));
            aliases = aliases.max(u32::try_from(value.also.len()).unwrap_or(u32::MAX));
            for name in &value.also {
                alias = alias.max(count(name));
            }
        }
        wire::Llm::encoded_bound(&wire::Limits {
            llm_model: codec.llm_model.min(count(&model.name)),
            llm_effort_some: codec.llm_effort_some.min(effort),
            speed_name: codec.speed_name.min(speed),
            speed_also: codec.speed_also.min(aliases),
            speed_also_item: codec.speed_also_item.min(alias),
            ..codec
        })
    }

    fn tool_bound(&self, families: u64) -> Option<u64> {
        let mut bytes = 0_u64;
        for tool in &self.tools {
            if tool.family == 0 || tool.family & families != 0 {
                bytes = bytes.checked_add(tool.bytes?)?;
            }
        }
        Some(bytes)
    }

    /// # Errors
    /// The encoded bound overflows or does not fit the hosted charter field.
    pub fn check(&self, charter: &core::Charter, models: &[settings::CatalogueModel]) -> Result<(), Unfit> {
        self.fit(charter.number, self.encoded_bound(charter, models))
    }

    fn fit(&self, charter: u32, bound: Option<u64>) -> Result<(), Unfit> {
        match bound {
            Some(bound) if bound <= self.ceiling => Ok(()),
            Some(_) | None => Err(Unfit { charter, bound, room: self.ceiling }),
        }
    }

    /// Check stored overlays over the supplied default their runs will read.
    /// # Errors
    /// The first offered charter that does not fit.
    pub fn current(&self, current: &settings::Current) -> Result<(), Unfit> {
        self.kept(current, &settings::catalogue::entries(current), &[], None)
    }

    fn kept(
        &self,
        current: &settings::Current,
        models: &[settings::CatalogueModel],
        edits: &[settings::Item],
        added: Option<&[u8]>,
    ) -> Result<(), Unfit> {
        'charters: for number in current.offered_charters() {
            let setting = settings::Setting::Charter(number);
            for edit in edits {
                if edit.setting == setting {
                    continue 'charters;
                }
            }
            if let Some(value) = current.value(setting)
                && let Some(charter) = current.made_charter(setting, value)
            {
                self.fit(charter.number, self.bound_with_add(&charter, models, added))?;
            }
        }
        Ok(())
    }

    /// Check charter edits as the engine would make them. Removals have no
    /// charter; proposal acceptance keeps the values checked at proposal time.
    /// # Errors
    /// The first proposed charter that does not fit, with its reply destination.
    pub fn settings(
        &self,
        current: &settings::Current,
        event: core::Event,
    ) -> Result<core::Event, (ReplyTo, u32, settings::Setting, Unfit)> {
        let core::Event::Act { act, carrying, models } = event else { return Ok(event) };
        let refusal = match &carrying {
            Some(core::Carrying::Settings(change)) => self.settings_refusal(current, &change.items),
            Some(core::Carrying::Proposed(change)) => self.settings_refusal(current, &change.items),
            Some(core::Carrying::Model(settings::catalogue::ModelAct::Add { name, .. })) => {
                match self.kept(current, &settings::catalogue::entries(current), &[], Some(name)) {
                    Ok(()) => None,
                    Err(failure) => Some((0, settings::Setting::Charter(failure.charter), failure)),
                }
            }
            Some(
                core::Carrying::Model(settings::catalogue::ModelAct::Picker { .. })
                | core::Carrying::Key(_)
                | core::Carrying::Application { .. },
            )
            | None => None,
        };
        if let Some((at, setting, failure)) = refusal {
            let jig_domain_contract::ops::Actor::Party { reply, .. } = act.by else {
                return Ok(core::Event::Act { act, carrying, models });
            };
            return Err((reply, at, setting, failure));
        }
        Ok(core::Event::Act { act, carrying, models })
    }

    fn settings_refusal(
        &self,
        current: &settings::Current,
        items: &[settings::Item],
    ) -> Option<(u32, settings::Setting, Unfit)> {
        let mut check = false;
        let mut catalogue_edit = None;
        for (index, item) in items.iter().enumerate() {
            if let settings::Setting::Charter(_) = item.setting {
                check = true;
            } else if let settings::Setting::Model(_) = item.setting {
                catalogue_edit = Some((u32::try_from(index).expect("bounded settings items"), item.setting));
            }
        }
        if !check && catalogue_edit.is_none() {
            return None;
        }
        let models = settings::catalogue::overlay(current, false, items);
        for (index, item) in items.iter().enumerate() {
            let settings::Setting::Charter(_) = item.setting else { continue };
            let value = match &item.edit {
                settings::Edit::Set(value) => Some(value),
                settings::Edit::Reset => current.default_value(item.setting),
                settings::Edit::Removed => None,
            };
            if let Some(value) = value
                && let Some(charter) = current.made_charter(item.setting, value)
                && let Err(failure) = self.check(&charter, &models)
            {
                return Some((u32::try_from(index).expect("bounded settings items"), item.setting, failure));
            }
        }
        if let Some((index, setting)) = catalogue_edit
            && let Err(failure) = self.kept(current, &models, items, None)
        {
            return Some((index, setting, failure));
        }
        None
    }
}

fn count(bytes: &[u8]) -> u32 {
    u32::try_from(bytes.len()).unwrap_or(u32::MAX)
}

fn offers(charter: &core::Charter, name: &[u8]) -> bool {
    if charter.rest || charter.policy.model.name.as_ref() == name {
        return true;
    }
    for model in &charter.policy.alternatives {
        if model.name.as_ref() == name {
            return true;
        }
    }
    false
}

fn tool_size(name: &[u8], description: &[u8], schema: &[u8]) -> Option<u64> {
    wire::HostTool::ENCODED_AT_ZERO
        .checked_add(len_u64(name.len()))?
        .checked_add(len_u64(description.len()))?
        .checked_add(len_u64(schema.len()))
}

fn brief_bound(codec: &wire::Limits, brief: &jig_domain_brief::Limits) -> Option<u64> {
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
