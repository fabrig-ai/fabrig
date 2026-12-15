//! Ctl argv and client-value adapter for the neutral settings file form.
use super::{
    Limits,
    call::{Call, Project, Value, Values, number, value},
    names, rows, settings_adapter,
};
use alloc::boxed::Box;
use jig_client::contract as c;
use jig_client_protocol_wire::Record as _;
use skein_lib::List;
/// Recover the base of a charter from a setting read, which carries its composed
/// instructions and parts (jig/docs/design/domain/engine/overlays.md, 1).
#[must_use]
pub fn without_overlay<'a>(
    instructions: &'a [u8],
    parts: &'a [c::CharterPart],
    added: &[u8],
    added_parts: &[c::CharterPart],
) -> Option<(&'a [u8], &'a [c::CharterPart])> {
    let base = if added.is_empty() {
        instructions
    } else if added == instructions {
        b""
    } else {
        let base = instructions.strip_suffix(added)?.strip_suffix(b"\n\n")?;
        if base.is_empty() {
            return None;
        }
        base
    };
    Some((base, parts.strip_suffix(added_parts)?))
}

/// Input files stacked by one apply call, separate from delegate counts.
pub const FILES: u32 = 128;
pub(crate) fn preview_project(call: &Call) -> Option<&Project> {
    if call.tool == rows::SETTING_AT
        && let Some(Value::Project(project)) = value(call, rows::CHARTER_PREVIEW_PROJECT)
    {
        return Some(project);
    }
    None
}

pub(crate) fn selector(call: &Call) -> c::Setting {
    if call.form == 1 {
        return c::Setting::Rules;
    }
    let number =
        c::SettingNumber { number: u32::try_from(number(call, 1).expect("setting number")).expect("parsed u32") };
    if let Some(kind) = name_kind(call) {
        return kind.setting(number.number);
    }
    match value(call, 0) {
        Some(Value::Word(0)) => c::Setting::Model(number),
        Some(Value::Word(1)) => c::Setting::Worker(number),
        Some(Value::Word(2)) => c::Setting::Provider(number),
        Some(_) | None => unreachable!("parsed setting kind"),
    }
}
pub(crate) fn name_kind(call: &Call) -> Option<names::Kind> {
    if preview_project(call).is_some() {
        return Some(names::Kind::Charter);
    }
    if call.form != 0 {
        return None;
    }
    Some(match value(call, 0) {
        Some(Value::Word(0)) => names::Kind::Charter,
        Some(Value::Word(1)) => names::Kind::Template,
        Some(Value::Word(2)) => names::Kind::Policy,
        Some(_) | None => unreachable!("parsed setting kind"),
    })
}
/// The revision flag follows the selector's positional and project arguments.
pub(crate) fn revision(call: &Call) -> Option<u64> {
    number(
        call,
        if call.form == 9 {
            1
        } else if call.form == 7 {
            3
        } else {
            2
        },
    )
}
fn input_files(call: &Call) -> Result<&[Value], Box<[u8]>> {
    let slot = match call.values.first() {
        Some(slot) => slot.as_ref(),
        None => None,
    };
    match slot {
        Some(Values::One(v)) => Ok(core::slice::from_ref(v)),
        Some(Values::Many(v)) => Ok(v),
        None => Err(Box::from(b"settings file: FILE: input not loaded".as_slice())),
    }
}
pub(crate) fn request(call: &Call, limits: &Limits) -> Result<c::ChangeSettings, Box<[u8]>> {
    let files = input_files(call)?;
    let form_limits = settings_adapter::limits(limits);
    let mut items: List<settings_form::view::SettingItem> = List::uncapped();
    let mut origins: List<(Box<[u8]>, u32)> = List::uncapped();
    for file in files {
        let (name, decoded) = match file {
            Value::Text(bytes) => (b"-".as_slice(), settings_form::file::decode(bytes, &form_limits)),
            Value::SettingsFile(input) => {
                let decoded = match settings_form::file::decode(&input.bytes, &form_limits) {
                    Ok(mut items) => {
                        match settings_form::overlay::assemble(&mut items, input.directories.as_slice(), &form_limits) {
                            Ok(()) => Ok(items),
                            Err(why) => Err(why),
                        }
                    }
                    Err(why) => Err(why),
                };
                (input.name.as_ref(), decoded)
            }
            Value::File(_)
            | Value::Stdin
            | Value::Number(_)
            | Value::Word(_)
            | Value::Duration(_)
            | Value::Proposal(_)
            | Value::Digest(_)
            | Value::Sha256(_)
            | Value::Condition(_)
            | Value::Switch
            | Value::Project(_)
            | Value::Turn(_)
            | Value::Cursor(_)
            | Value::Group(_)
            | Value::Order(_)
            | Value::Tool(_)
            | Value::Placeholder(_) => {
                return Err(Box::from(b"settings file: FILE: input not loaded".as_slice()));
            }
        };
        let decoded = match decoded {
            Ok(items) => items,
            Err(why) => return Err(if files.len() > 1 { named_refusal(name, &why) } else { why }),
        };
        if !settings_form::overlay::directories(&decoded).is_empty() {
            return Err(Box::from(b"settings file: overlay.charters: directories not loaded".as_slice()));
        }
        for (index, next) in decoded.iter().enumerate() {
            let item = u32::try_from(index).expect("bounded item").checked_add(1).expect("item number");
            let mut previous = None;
            for (index, old) in items.iter().enumerate() {
                if old.setting == next.setting {
                    previous = Some(index);
                    break;
                }
            }
            if let Some(index) = previous {
                let (first_file, first_item) = origins.get(u32::try_from(index).expect("item index")).expect("origin");
                let old = items.get_mut(u32::try_from(index).expect("item index")).expect("previous item");
                if let (Some(first), Some(second)) = (overlay_mut(&mut old.edit), overlay(&next.edit)) {
                    merge(first, second, &form_limits)?;
                } else {
                    return Err(conflict(next.setting, &old.edit, &next.edit, first_file, *first_item, name, item));
                }
            } else {
                items.push(next.clone()).expect("bounded files");
                origins.push((name.into(), item)).expect("same count");
            }
        }
    }
    let change = settings_form::view::ChangeSettings {
        against: u32::try_from(
            number(call, if call.tool == rows::PROPOSE_SETTINGS_AT { 2 } else { 1 }).expect("against"),
        )
        .expect("parsed u32"),
        items,
        running: settings_form::view::Running::Stays,
    };
    let wire = settings_form::wire::wire_change_settings(&change, &form_limits.settings)
        .or(Err(Box::<[u8]>::from(b"settings file: encoded items bytes: bound".as_slice())))?;
    let measured = jig_client_protocol_wire::Ask::ChangeSettings(wire)
        .measure(&form_limits.settings)
        .or(Err(Box::<[u8]>::from(b"settings file: encoded items bytes: bound".as_slice())))?;
    if u64::from(measured) > limits.ask_bytes {
        return Err(Box::from(b"settings file: encoded request bytes: bound".as_slice()));
    }
    let mut items = List::with_capacity(change.items.len());
    for item in &change.items {
        items.push(settings_adapter::client_setting_item(item)).expect("same count");
    }
    Ok(c::ChangeSettings {
        against: change.against,
        items,
        running: if call.tool == rows::CHANGE_SETTINGS_AT && value(call, 2) == Some(&Value::Word(1)) {
            c::Running::Moves
        } else {
            c::Running::Stays
        },
    })
}
fn overlay(edit: &settings_form::view::SettingEdit) -> Option<&settings_form::view::Overlay> {
    if let settings_form::view::SettingEdit::Set(set) = edit
        && let settings_form::view::SettingValue::Overlay(v) = &set.value
    {
        Some(v)
    } else {
        None
    }
}
fn overlay_mut(edit: &mut settings_form::view::SettingEdit) -> Option<&mut settings_form::view::Overlay> {
    if let settings_form::view::SettingEdit::Set(set) = edit
        && let settings_form::view::SettingValue::Overlay(v) = &mut set.value
    {
        Some(v)
    } else {
        None
    }
}
#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "settings input boundary names the conflicting files and items as UTF-8"
)]
fn conflict(
    setting: settings_form::view::Setting,
    first: &settings_form::view::SettingEdit,
    second: &settings_form::view::SettingEdit,
    first_file: &[u8],
    first_item: u32,
    second_file: &[u8],
    second_item: u32,
) -> Box<[u8]> {
    let mut measured = settings_form::Text::measure();
    settings_form::render::setting_text(setting, &mut measured);
    let mut text = settings_form::Text::writing_exact(measured);
    settings_form::render::setting_text(setting, &mut text);
    alloc::format!(
        "settings apply: {}: {} in {} item {} beside {} in {} item {}",
        core::str::from_utf8(&text.finish()).expect("setting name"),
        edit_name(second),
        core::str::from_utf8(second_file).unwrap_or("<file>"),
        second_item,
        edit_name(first),
        core::str::from_utf8(first_file).unwrap_or("<file>"),
        first_item
    )
    .into_bytes()
    .into_boxed_slice()
}
fn edit_name(edit: &settings_form::view::SettingEdit) -> &'static str {
    use settings_form::view::SettingEdit;
    match edit {
        SettingEdit::Set(_) => {
            if overlay(edit).is_some() {
                "an overlay"
            } else {
                "set"
            }
        }
        SettingEdit::Removed => "removal",
        SettingEdit::Reset => "reset",
    }
}
#[must_use]
pub fn named_refusal(name: &[u8], why: &[u8]) -> Box<[u8]> {
    let rest = why.strip_prefix(b"settings file").unwrap_or(why);
    let mut out = skein_lib::Writer::new(
        name.len().checked_add(rest.len()).expect("bounded diagnostic").checked_add(14).expect("prefix"),
    );
    for bytes in [b"settings file ".as_slice(), name, rest] {
        out.put(bytes).expect("measured diagnostic");
    }
    out.finish()
}
fn merge(
    first: &mut settings_form::view::Overlay,
    second: &settings_form::view::Overlay,
    limits: &settings_form::Limits,
) -> Result<(), Box<[u8]>> {
    first.instructions = settings_form::overlay::join(
        &first.instructions,
        second.instructions.bytes(),
        limits.settings.charter_instructions,
    )?;
    let mut parts = List::uncapped();
    for part in first.parts.iter().chain(second.parts.iter()) {
        parts.push(part.clone()).expect("bounded parts");
    }
    first.parts = parts;
    if second.rest.is_some() {
        first.rest = second.rest;
    }
    if second.model.is_some() {
        first.model.clone_from(&second.model);
    }
    if second.alternatives.is_some() {
        first.alternatives.clone_from(&second.alternatives);
    }
    if second.subagents.is_some() {
        first.subagents.clone_from(&second.subagents);
    }
    if second.later.is_some() {
        first.later.clone_from(&second.later);
    }
    if second.inspect.is_some() {
        first.inspect = second.inspect;
    }
    if second.modify.is_some() {
        first.modify = second.modify;
    }
    if second.shell.is_some() {
        first.shell = second.shell;
    }
    if second.agents.is_some() {
        first.agents = second.agents;
    }
    if second.tools.is_some() {
        first.tools = second.tools;
    }
    if second.hosts.is_some() {
        first.hosts.clone_from(&second.hosts);
    }
    if second.waiting.is_some() {
        first.waiting = second.waiting;
    }
    if second.resume.is_some() {
        first.resume = second.resume;
    }
    if second.turns.is_some() {
        first.turns = second.turns;
    }
    if second.time.is_some() {
        first.time = second.time;
    }
    if second.reserve_turns.is_some() {
        first.reserve_turns = second.reserve_turns;
    }
    if second.reserve_time.is_some() {
        first.reserve_time = second.reserve_time;
    }
    if second.call_timeout.is_some() {
        first.call_timeout = second.call_timeout;
    }
    if second.spend.is_some() {
        first.spend = second.spend;
    }
    if second.documents.is_some() {
        first.documents.clone_from(&second.documents);
    }
    if first.resume == Some(true) && !first.parts.is_empty() {
        return Err(Box::from(b"settings file: overlay.parts: a charter that resumes takes no parts".as_slice()));
    }
    Ok(())
}

/// Decode the settings file into client items using the shared neutral form.
pub fn decode(bytes: &[u8], limits: &Limits) -> Result<List<c::SettingItem>, Box<[u8]>> {
    let form_limits = settings_adapter::limits(limits);
    let mut items = settings_form::file::decode(bytes, &form_limits)?;
    settings_form::overlay::assemble(&mut items, &[], &form_limits)?;
    let mut out = List::with_capacity(items.len());
    for item in &items {
        out.push(settings_adapter::client_setting_item(item)).expect("one client item per form item");
    }
    Ok(out)
}

/// What the client needs before sending a settings file: directories to read and format notices.
#[derive(Debug)]
pub struct Input {
    pub directories: List<settings_form::overlay::DirectoryName>,
    pub notices: List<Box<[u8]>>,
}

pub fn inspect(bytes: &[u8], limits: &Limits) -> Result<Input, Box<[u8]>> {
    let read = settings_form::file::read(bytes, &settings_adapter::limits(limits))?;
    Ok(Input { directories: settings_form::overlay::directories(&read.items), notices: read.notices })
}

/// Upgrade uses the same decoder as apply without opening or assembling overlay directories.
#[must_use]
pub fn upgrade(bytes: &[u8], limits: &Limits) -> super::Printed {
    let limits = settings_adapter::limits(limits);
    let read = match settings_form::file::read(bytes, &limits) {
        Ok(read) => read,
        Err(why) => return super::render::failure(&why, false, 1),
    };
    let stdout = match settings_form::file::render(read.items.as_slice(), &limits) {
        Ok(bytes) => bytes,
        Err(why) => return super::render::failure(&why, false, 1),
    };
    let mut measure = settings_form::Text::measure();
    for notice in &read.notices {
        measure.put(notice);
        measure.put(b"\n");
    }
    let mut out = settings_form::Text::writing_exact(measure);
    for notice in &read.notices {
        out.put(notice);
        out.put(b"\n");
    }
    super::Printed { status: 0, stdout, stderr: out.finish(), file: super::FileEnd::Keep }
}

#[cfg(test)]
mod charter_words {
    use super::{c, without_overlay};

    fn part(words: &[u8]) -> c::CharterPart {
        c::CharterPart {
            on: 1, // first
            instructions: c::Text::new(words.into(), 20).expect("fixture words"),
        }
    }

    #[test]
    fn overlay_only_words_leave_an_empty_base() {
        let parts = [part(b"Use the log.")];
        assert_eq!(without_overlay(b"Added.", &parts, b"Added.", &parts), Some((b"".as_slice(), [].as_slice())));
    }

    #[test]
    fn matching_reasons_do_not_make_the_overlay_suffix_match() {
        let effective = [part(b"Base."), part(b"Another part.")];
        let added = [part(b"Added.")];
        assert_eq!(without_overlay(b"Base.", &effective, b"", &added), None);
    }
}
