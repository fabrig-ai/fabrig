//! Settings entrances for measured charter room (jig/docs/design/domain/engine/peers.md, 5.1).
use super::{Edit, Item, Setting, charter_room::Refusal};
use crate::Core;

impl Core {
    /// Check a set over the current defaults, following a capability link even
    /// when the set edits only its source. Attribute the refusal to that edit.
    pub(crate) fn charter_room_edit(&self, items: &[Item]) -> Option<(u32, Setting, Refusal)> {
        let room = self.charter_admission.as_ref()?;
        for (index, item) in items.iter().enumerate() {
            let Setting::Charter(number) = item.setting else { continue };
            let at = u32::try_from(index).expect("bounded settings items");
            if let Edit::Set(_) = &item.edit
                && let Some(charter) = self.current.made_charter(number, false, items)
                && let Err(failure) = room.check(&charter)
            {
                return Some((at, item.setting, failure));
            }
            if let Some(link) = self.current.charter_capabilities
                && (number == link.source || number == link.target)
                && let Some(charter) = self.current.made_charter(link.target, false, items)
                && let Err(failure) = room.check(&charter)
            {
                return Some((at, item.setting, failure));
            }
        }
        None
    }

    /// Judge the supplied defaults and the effective charters before the
    /// restore temporarily switches to the stored defaults for held runs.
    pub(super) fn restored_charter_room(&self) -> Result<(), Refusal> {
        let Some(room) = &self.charter_admission else { return Ok(()) };
        for (&setting, default) in &self.current.defaults {
            if let Setting::Charter(_) = setting
                && let Some(charter) = default.value.as_charter()
            {
                room.check(charter)?;
            }
        }
        for number in self.current.offered_charters() {
            if let Some(charter) = self.current.made_charter(number, false, &[]) {
                room.check(&charter)?;
            }
        }
        Ok(())
    }
}
