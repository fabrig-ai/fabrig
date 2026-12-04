//! A stock model returns for its name (jig/docs/design/domain/engine/settings-catalogue.md, 1).
use super::{Current, Edit, Item, Setting, Value, check, preview::Preview};
use crate::Model;
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_contract::{ModelMove, ModelMoves, ops::Models};
use skein_lib::{List, Name};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Return {
    pub own: Setting,
    pub stock: Setting,
}

/// The return triggered at this holder, with or without the explicit stock reset.
#[must_use]
pub fn for_holder(preview: Preview<'_>, items: &[Item], own: Setting) -> Option<Return> {
    if preview.left_out.is_empty() || !matches_model(own) {
        return None;
    }
    match check::edit(items, own)? {
        Edit::Removed | Edit::Reset => {}
        Edit::Set(_) => return None,
    }
    let held = preview.changes.get(&own)?.value.as_ref()?.as_model()?;
    for (&stock, default) in preview.left_out {
        let model = default.value.as_model().expect("only models are left out");
        if held.model.name != model.model.name || preview.defaults.contains_key(&stock) {
            continue;
        }
        if own != stock {
            if preview.changes.contains_key(&stock) {
                continue;
            }
            match check::edit(items, stock) {
                None | Some(Edit::Reset) => {}
                Some(Edit::Set(_) | Edit::Removed) => continue,
            }
        }
        return Some(Return { own, stock });
    }
    None
}

const fn matches_model(setting: Setting) -> bool {
    match setting {
        Setting::Model(_) => true,
        Setting::Charter(_)
        | Setting::Template(_)
        | Setting::Policy(_)
        | Setting::Rules
        | Setting::Limits
        | Setting::Provider(_)
        | Setting::Worker(_)
        | Setting::Application { .. }
        | Setting::ProjectPolicy { .. } => false,
    }
}

/// Which holder triggered the reset at a stock number. Left-out defaults are never
/// offered by a preview without the return that brings them back.
#[must_use]
pub fn for_stock(preview: Preview<'_>, items: &[Item], stock: Setting) -> Option<Return> {
    if !preview.left_out.contains_key(&stock) {
        return None;
    }
    for item in items {
        if let Some(returned) = for_holder(preview, items, item.setting)
            && returned.stock == stock
        {
            return Some(returned);
        }
    }
    None
}

/// A paired return is one edit for the purpose of testing its effect.
#[must_use]
pub fn without(items: &[Item], ret: Return) -> Box<[Item]> {
    let mut kept = List::with_capacity(u32::try_from(items.len()).expect("bounded settings items"));
    for item in items {
        if item.setting != ret.own && item.setting != ret.stock {
            kept.push(item.clone()).expect("at most the original items");
        }
    }
    kept.into_boxed()
}

/// The position of the asked edit, not of its paired stock reset.
#[must_use]
pub fn stock_position(preview: Preview<'_>, items: &[Item], stock: Setting) -> Option<u32> {
    let ret = for_stock(preview, items, stock)?;
    position_of(items, ret.own)
}

#[must_use]
pub fn position_of(items: &[Item], setting: Setting) -> Option<u32> {
    for (at, item) in items.iter().enumerate().rev() {
        if item.setting == setting {
            return u32::try_from(at).ok();
        }
    }
    None
}

/// The completed items of an edit, before any check. Explicit items keep their positions.
#[must_use]
pub fn complete(current: &Current, items: Box<[Item]>) -> Box<[Item]> {
    completed(current, &items).unwrap_or(items)
}

/// The same completion for a check that borrows its input. A pending proposal
/// keeps the asked values in its base catalogue, not values naming a model
/// its acceptance has yet to offer.
#[must_use]
pub fn completed(current: &Current, items: &[Item]) -> Option<Box<[Item]>> {
    if current.left_out.is_empty() {
        return None;
    }
    let preview = Preview::new(current);
    let mut resets = List::with_capacity(current.left_out.len());
    for item in items {
        if let Some(returned) = for_holder(preview, items, item.setting)
            && check::edit(items, returned.stock).is_none()
        {
            let reset = Item { setting: returned.stock, edit: Edit::Reset };
            if !resets.as_slice().contains(&reset) {
                resets.push(reset).expect("one reset per stock model");
            }
        }
    }
    let moves = model_moves(current, items);
    if resets.is_empty() && moves.is_none() {
        return None;
    }
    let mut completed = List::uncapped();
    for asked in items {
        let mut item = asked.clone();
        if let Some(moves) = &moves {
            let value = match &item.edit {
                Edit::Set(value) => Some(value),
                Edit::Reset => current.default_value(item.setting),
                Edit::Removed => None,
            };
            if let Some(edit) = moved_edit(value, moves) {
                item.edit = edit;
            }
        }
        completed.push(item).expect("uncapped completed items");
    }
    for item in resets.into_boxed() {
        completed.push(item).expect("uncapped completed items");
    }
    if let Some(moves) = &moves {
        for &setting in &current.offered() {
            if check::edit(completed.as_slice(), setting).is_none()
                && let Some(edit) = moved_edit(current.value(setting), moves)
            {
                completed.push(Item { setting, edit }).expect("uncapped completed items");
            }
        }
    }
    Some(completed.into_boxed())
}

fn moved_edit(value: Option<&Value>, mapping: &ModelMoves) -> Option<Edit> {
    let edit = match value? {
        Value::Template(template) => {
            let llm = template.llm.as_ref()?;
            let mut moved = llm.clone();
            mapping.llm(&mut moved);
            if moved == *llm {
                return None;
            }
            let mut template = template.clone();
            template.llm = Some(moved);
            Value::Template(template)
        }
        Value::Policy(policy) => {
            let mut moved = policy.clone();
            moved.policy.ceiling.models = move_authority(mapping, moved.policy.ceiling.models);
            for role in &mut moved.policy.roles {
                role.authority.models = move_authority(mapping, role.authority.models);
            }
            if moved == *policy {
                return None;
            }
            Value::Policy(moved)
        }
        Value::Rules(rules) => {
            let models = move_authority(mapping, rules.ceiling.models);
            if models == rules.ceiling.models {
                return None;
            }
            let mut moved = rules.clone();
            moved.ceiling.models = models;
            Value::Rules(moved)
        }
        Value::Model(_)
        | Value::Overlay(_)
        | Value::Charter(_)
        | Value::Provider(_)
        | Value::Worker(_)
        | Value::Limits(_)
        | Value::Application(_) => return None,
    };
    Some(Edit::Set(edit))
}

fn move_authority(mapping: &ModelMoves, models: authority::Models) -> authority::Models {
    let models = mapping.models(Models::from_parts(models.bits(), models.is_all()));
    authority::Models::from_parts(models.bits(), models.is_all())
}

/// Stock returns in ascending order by source position, including same-number returns.
#[must_use]
pub fn model_moves(current: &Current, items: &[Item]) -> Option<ModelMoves> {
    if current.left_out.is_empty() {
        return None;
    }
    let preview = Preview::new(current);
    let mut moves = List::with_capacity(current.left_out.len());
    for (&setting, changed) in &current.changes {
        let Some(Return { own: Setting::Model(from), stock: Setting::Model(to) }) = for_holder(preview, items, setting)
        else {
            continue;
        };
        let own = changed.value.as_ref().expect("return's change").as_model().expect("return's holder");
        let default = current.left_out.get(&Setting::Model(to)).expect("return's stock default");
        let stock = default.value.as_model().expect("left-out model");
        moves
            .push(model_move(&own.model, &stock.model, position(from)?, position(to)?)?)
            .expect("one move per stock model");
    }
    if moves.is_empty() { None } else { Some(ModelMoves { moves: moves.into_boxed() }) }
}

fn position(number: u32) -> Option<u8> {
    u8::try_from(number.checked_sub(1)?).ok()
}

fn model_move(own: &Model, stock: &Model, from: u8, to: u8) -> Option<ModelMove> {
    let unset = match &stock.effort {
        Some(name) => effort(stock, name),
        None if stock.efforts.is_empty() => None,
        None => Some(0),
    };
    let mut efforts = List::with_capacity(crate::EFFORTS);
    for name in &own.efforts {
        efforts.push(effort(stock, name).or(unset)).expect("held effort count");
    }
    let mut speeds = List::with_capacity(super::catalogue::SPEEDS);
    for speed in &stock.speeds {
        let Some(name) = Name::from_checked(&speed.name) else { continue };
        speeds.push(name).expect("supplied speed count");
    }
    let mut stock_efforts = List::with_capacity(crate::EFFORTS);
    for name in &stock.efforts {
        stock_efforts.push(Name::from_checked(name)?).expect("supplied effort count");
    }
    Some(ModelMove {
        from,
        to,
        efforts: efforts.into_boxed(),
        unset,
        stock_efforts: stock_efforts.into_boxed(),
        speeds: speeds.into_boxed(),
    })
}

fn effort(stock: &Model, name: &[u8]) -> Option<u8> {
    for (at, effort) in stock.efforts.iter().enumerate() {
        if effort.as_ref() == name {
            return u8::try_from(at).ok();
        }
    }
    None
}
