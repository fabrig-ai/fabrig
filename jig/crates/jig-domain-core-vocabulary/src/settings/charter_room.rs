//! Charter room in codec-independent sizes (jig/docs/design/domain/engine/peers.md, 5.1).
use crate::{self as core, engine::party, settings};
use alloc::boxed::Box;
use jig_domain_tasks::Reasons;
use skein_lib::{Decimal, List, ReplyTo, len_u64};

mod host_part;
#[cfg(test)]
mod tests;
pub use host_part::{Cost, DeclarationOverride, Fixed, HostPart, Measure, Refusal, Rendered, RenderedText};

/// The judged main and alternative lists on a wake (domain/tasks/models.md, 6).
/// An alternative in both lists is counted twice.
#[must_use]
pub fn wake_models(policy: &core::RunPolicy, wake: Reasons) -> (&core::Model, [&[core::Model]; 2]) {
    let later = policy.takes_later(wake.meets(Reasons::FIRST));
    let (main, alternatives) = policy.order(later);
    (main, [alternatives, policy.phase_subagents(later).unwrap_or(&[])])
}

/// Encoded parts and their ceilings, supplied by the application's charter protocol.
#[derive(Clone, Hash, Debug)]
pub struct Room {
    pub fixed: Option<u64>,
    pub model: ModelSize,
    pub alternatives: u32,
    pub encoded_alternatives: u32,
    pub tools: List<ToolSize>,
    pub ceiling: u64,
}

#[derive(Clone, Hash, Debug)]
pub struct ToolSize {
    pub family: u64,
    pub bytes: Option<u64>,
}

/// Fixed model framing, variable text and a sequence of speed aliases.
#[derive(Clone, Hash, Debug)]
pub struct ModelSize {
    pub fixed: u64,
    pub endpoint_bytes: u32,
    pub model_bytes: u32,
    pub effort_bytes: u32,
    pub speed_bytes: u32,
    pub aliases: u32,
    pub alias_bytes: u32,
    pub alias_frame: u64,
}

impl ModelSize {
    fn bound(&self, model: u32, effort: u32, speed: u32, aliases: u32, alias: u32) -> Option<u64> {
        let alias = self.alias_frame.checked_add(u64::from(self.alias_bytes.min(alias)))?;
        self.fixed
            .checked_add(u64::from(self.endpoint_bytes))?
            .checked_add(u64::from(self.model_bytes.min(model)))?
            .checked_add(u64::from(self.effort_bytes.min(effort)))?
            .checked_add(u64::from(self.speed_bytes.min(speed)))?
            .checked_add(alias.checked_mul(u64::from(self.aliases.min(aliases)))?)
    }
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
        self.fixed?
            .checked_add(self.policy_bound(charter, models, added)?)?
            .checked_add(self.tool_bound(charter.policy.tools.0)?)
    }

    fn policy_bound(
        &self,
        charter: &core::Charter,
        models: &[settings::CatalogueModel],
        added: Option<&[u8]>,
    ) -> Option<u64> {
        let mut widest = 0;
        let mut named = 0_u32;
        for list in charter.policy.model_lists() {
            for model in list {
                widest = widest.max(self.model_bound(model)?);
                named = named.checked_add(1)?;
            }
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
            widest = widest.max(self.model.bound(count(name), 0, 0, 0, 0)?);
        }
        let allowed = if charter.rest { named.max(self.alternatives.checked_add(1)?) } else { named };
        // A task's subagents can name its main model again. Count the main
        // once, then the widest choice for every allowed subagent.
        let alternatives = allowed.min(offered.max(named)).min(self.encoded_alternatives);
        let mut bytes = len_u64(charter.policy.instructions.len());
        // A wake can carry several reasons at once; count all parts and joins.
        for part in &charter.parts {
            bytes = bytes.checked_add(2)?.checked_add(len_u64(part.instructions.len()))?;
        }
        bytes.checked_add(widest.checked_mul(u64::from(alternatives).checked_add(1)?)?)
    }

    fn model_bound(&self, model: &core::Model) -> Option<u64> {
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
        self.model.bound(count(&model.name), effort, speed, aliases, alias)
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

    /// Check the effective charters at the end of `LoadCore`.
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
            if let Some(charter) = current.made_charter(number, false, edits) {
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
        event: party::In,
    ) -> Result<party::In, (ReplyTo, u32, settings::Setting, Unfit)> {
        let (act, carrying, models) = match event {
            party::In::Act { act, carrying, models } => (act, carrying, models),
            party::In::SignIn { .. }
            | party::In::Whose { .. }
            | party::In::Renew { .. }
            | party::In::SignOut { .. }
            | party::In::Read { .. }
            | party::In::ReadFacts { .. }
            | party::In::WatchTaskForApplication { .. }
            | party::In::UnwatchTaskForApplication { .. }
            | party::In::Watch { .. }
            | party::In::WatchRun { .. }
            | party::In::Unwatch { .. }
            | party::In::Delivered { .. }
            | party::In::StreamDelivered { .. }
            | party::In::PublicRead { .. } => return Ok(event),
        };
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
            match act.by {
                core::Actor::Party { reply, .. } => return Err((reply, at, setting, failure)),
                core::Actor::Run { .. } | core::Actor::Deployment { .. } | core::Actor::Procedure { .. } => {}
            }
        }
        Ok(party::In::Act { act, carrying, models })
    }

    fn settings_refusal(
        &self,
        current: &settings::Current,
        items: &[settings::Item],
    ) -> Option<(u32, settings::Setting, Unfit)> {
        let completed = settings::returns::completed(current, items);
        let items = completed.as_deref().unwrap_or(items);
        let mut check = false;
        let mut catalogue_edit = None;
        for (index, item) in items.iter().enumerate() {
            use settings::Setting;
            match item.setting {
                Setting::Charter(_) => check = true,
                Setting::Model(_) => {
                    catalogue_edit = Some((u32::try_from(index).expect("bounded settings items"), item.setting));
                }
                Setting::Template(_)
                | Setting::Policy(_)
                | Setting::Rules
                | Setting::Application { .. }
                | Setting::ProjectPolicy { .. }
                | Setting::Worker(_)
                | Setting::Provider(_)
                | Setting::Limits => {}
            }
        }
        if !check && catalogue_edit.is_none() {
            return None;
        }
        let models = settings::catalogue::overlay(current, false, items);
        for (index, item) in items.iter().enumerate() {
            use settings::Setting;
            let number = match item.setting {
                Setting::Charter(number) => number,
                Setting::Template(_)
                | Setting::Policy(_)
                | Setting::Rules
                | Setting::Application { .. }
                | Setting::ProjectPolicy { .. }
                | Setting::Model(_)
                | Setting::Worker(_)
                | Setting::Provider(_)
                | Setting::Limits => continue,
            };
            if let Some(charter) = current.made_charter(number, false, items)
                && let Err(failure) = self.check(&charter, &models)
            {
                return self.return_refusal(current, items, failure).or(Some((
                    u32::try_from(index).expect("bounded settings items"),
                    item.setting,
                    failure,
                )));
            }
        }
        if let Some((index, setting)) = catalogue_edit
            && let Err(failure) = self.kept(current, &models, items, None)
        {
            return self.return_refusal(current, items, failure).or(Some((index, setting, failure)));
        }
        None
    }

    fn return_refusal(
        &self,
        current: &settings::Current,
        items: &[settings::Item],
        failure: Unfit,
    ) -> Option<(u32, settings::Setting, Unfit)> {
        let preview = settings::preview::Preview::new(current);
        for (index, item) in items.iter().enumerate() {
            if let Some(ret) = settings::returns::for_holder(preview, items, item.setting) {
                let without = settings::returns::without(items, ret);
                let previous = settings::catalogue::overlay(current, false, &without);
                if let Some(charter) = current.made_charter(failure.charter, false, &without)
                    && self.check(&charter, &previous).is_ok()
                {
                    return Some((u32::try_from(index).expect("bounded settings items"), item.setting, failure));
                }
            }
        }
        None
    }
}

fn count(bytes: &[u8]) -> u32 {
    u32::try_from(bytes.len()).unwrap_or(u32::MAX)
}

fn offers(charter: &core::Charter, name: &[u8]) -> bool {
    if charter.rest {
        return true;
    }
    for list in charter.policy.model_lists() {
        for model in list {
            if model.name.as_ref() == name {
                return true;
            }
        }
    }
    false
}
