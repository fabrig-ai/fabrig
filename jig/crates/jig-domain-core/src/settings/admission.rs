//! Settings entrances for measured charter room (jig/docs/design/domain/engine/peers.md, 5.1).
use super::{Edit, Item, Setting, catalogue, charter_room::Refusal, charters, check};
use crate::{Core, Limits};
use skein_lib::List;

impl Core {
    /// Check a set over the current defaults, including models and capability inheritance.
    pub(crate) fn charter_room_edit(&self, limits: &Limits, items: &[Item]) -> Option<(u32, Setting, Refusal)> {
        let room = self.config.charter_admission()?;
        let models = catalogue::overlay(&self.settings.current, false, items);
        let preview = super::preview::Preview::new(&self.settings.current);
        for (index, item) in items.iter().enumerate() {
            let at = u32::try_from(index).expect("bounded settings items");
            if let Setting::Charter(number) = item.setting {
                if let Edit::Set(_) = &item.edit
                    && let Some(base) = self.settings.current.made_charter(number, false, items)
                    && let Some(charter) = charters::resolved(&base, &models, limits)
                    && let Err(failure) = room.check(&charter)
                {
                    return Some((at, item.setting, failure));
                }
                if let Some(link) = self.settings.current.charter_capabilities
                    && (number == link.source || number == link.target)
                    && let Some(base) = self.settings.current.made_charter(link.target, false, items)
                    && let Some(charter) = charters::resolved(&base, &models, limits)
                    && let Err(failure) = room.check(&charter)
                {
                    return Some((at, item.setting, failure));
                }
            } else if let Setting::Model(_) = item.setting {
                // Compare without this edit, retaining the rest of the settings act.
                let mut without = List::with_capacity(u32::try_from(items.len()).expect("bounded settings items"));
                for (other, item) in items.iter().enumerate() {
                    if index != other {
                        without.push(item.clone()).expect("bounded settings items");
                    }
                }
                for &setting in &check::offered(&self.settings.current, false, items) {
                    let Setting::Charter(number) = setting else { continue };
                    if let Some(base) = self.settings.current.made_charter(number, false, items)
                        && let Some(charter) = charters::resolved(&base, &models, limits)
                        && let Err(failure) = room.check(&charter)
                        && preview.charter(number, without.as_slice(), limits).as_ref() != Some(&charter)
                    {
                        return Some((at, item.setting, failure));
                    }
                }
            }
        }
        None
    }

    /// Judge the supplied defaults and the effective charters before the
    /// restore temporarily switches to the stored defaults for held runs.
    pub(super) fn restored_charter_room(&self, limits: &Limits) -> Result<(), Refusal> {
        let Some(room) = self.config.charter_admission() else { return Ok(()) };
        let models = catalogue::entries(&self.settings.current);
        for (&setting, default) in &self.settings.current.defaults {
            if let Setting::Charter(_) = setting
                && let Some(base) = default.value.as_charter()
                && let Some(charter) = charters::resolved(base, &models, limits)
            {
                room.check(&charter)?;
            }
        }
        for number in self.settings.current.offered_charters() {
            if let Some(base) = self.settings.current.made_charter(number, false, &[])
                && let Some(charter) = charters::resolved(&base, &models, limits)
            {
                room.check(&charter)?;
            }
        }
        Ok(())
    }
}
