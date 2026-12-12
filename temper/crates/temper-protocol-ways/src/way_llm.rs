//! Named models in an executor and in work texts (temper/docs/design/protocol/way-file.md, 3.1, and temper/docs/design/protocol/way-reader.md, 1.1).
use crate::way_names::Place;
use crate::way_record::Text;
use crate::way_toml::{File, line, repeated, unknown};
use crate::{Fault, WayLlm, WayModel};
use alloc::boxed::Box;
use skein_lib::{List, Set};
use skein_toml::{Limits, Table, Value};

const SUB_AGENTS: u32 = 8;
// Two sets of nine model/effort/speed triples, with up to two written bytes per name byte.
const TEXT_BYTES: u32 = 8192;
const LIMITS: Limits = Limits { input_bytes: TEXT_BYTES, depth: 8, entries: 128 };
const PATH: &[u8] = b"models";

#[derive(Clone, Copy)]
pub(crate) enum Later {
    Allowed,
    Procedure,
}

pub(crate) enum Outer {
    Executor,
    Record(&'static [&'static [u8]]),
}

impl Outer {
    fn recognizes(&self, key: &[u8], model: bool) -> bool {
        match self {
            Self::Executor => Place::Agent.recognizes(key),
            Self::Record(keys) => model || keys.contains(&key),
        }
    }
}

pub(crate) fn fields(file: &mut File, table: Table, outer: Outer, later: Later) -> Option<WayLlm> {
    let mut present = false;
    for index in file.entries(table) {
        let entry = file.entry(table, index);
        let key = file.key(entry);
        let model = key == b"later" || Place::Later.recognizes(key);
        if !outer.recognizes(key, model) {
            let why = unknown(key);
            file.faults.add(line(entry.line), why);
        } else if model {
            present = true;
        }
    }
    if !present {
        return None;
    }
    let mut value = flat(file, table);
    if let Some(raw) = file.value(table, b"later") {
        match later {
            Later::Allowed => {
                if let Some(table) = file.table(raw, b"later", b"a table of models for later runs") {
                    // Read its flat fields but never descend into a second `later`.
                    file.later_keys(table);
                    if let Some(nested) = file.value(table, b"later") {
                        file.bad(nested, b"later", b"a later choice cannot name another `later`");
                    }
                    value.later = Some(Box::new(flat(file, table)));
                }
            }
            Later::Procedure => refuse_later(file, raw),
        }
    }
    Some(value)
}

pub(crate) fn refuse_later(file: &mut File, raw: Value) {
    file.bad(raw, b"later", b"a change's producer or gate takes one choice");
}

fn flat(file: &mut File, table: Table) -> WayLlm {
    WayLlm {
        model: model(file, table),
        effort: effort(file, table),
        speed: speed(file, table),
        sub_agents: sub_agents(file, table),
        later: None,
    }
}

fn model(file: &mut File, table: Table) -> Option<Box<[u8]>> {
    let raw = file.value(table, b"model")?;
    file.text(raw, b"model", 128, b"a model's name is 1 to 128 bytes with no control character")
}

fn effort(file: &mut File, table: Table) -> Option<Box<[u8]>> {
    let raw = file.value(table, b"effort")?;
    file.text(raw, b"effort", 32, b"an effort's name is 1 to 32 bytes with no control character")
}

fn speed(file: &mut File, table: Table) -> Option<Box<[u8]>> {
    let raw = file.value(table, b"speed")?;
    let why = b"a speed's name is 1 to 32 bytes with no colon";
    let name = file.text(raw, b"speed", 32, why)?;
    if name.contains(&b':') {
        file.bad(raw, b"speed", why);
        return None;
    }
    Some(name)
}

fn sub_agents(file: &mut File, table: Table) -> Box<[WayModel]> {
    let Some(raw) = file.value(table, b"sub_agents") else { return Box::new([]) };
    let why = b"an array of at most 8 sub-agent tables";
    let Some(array) = file.bounded(raw, b"sub_agents", why, 0, SUB_AGENTS, true) else { return Box::new([]) };
    let count = file.elements(array).end;
    let mut result = List::with_capacity(count);
    let mut seen = Set::with_capacity(count);
    for index in file.elements(array) {
        let raw = file.element(array, index);
        let Some(table) = file.table(raw, b"sub_agents", b"a sub-agent table") else { continue };
        file.keys(table, Place::SubAgent);
        let _required = file.required(table, b"model", line(raw.line));
        let model = model(file, table);
        let effort = effort(file, table);
        let speed = speed(file, table);
        let Some(model) = model else { continue };
        if seen.insert(model.clone()).expect("a slot per sub-agent") {
            result.push(WayModel { model, effort, speed }).expect("a slot per sub-agent");
        } else {
            let at = file.at(table, b"model");
            repeated(&mut file.faults, at, b"sub_agents", &model);
        }
    }
    result.into_boxed()
}

/// Read the retained model names of one agent recipe.
/// # Errors
/// The text is not a valid recipe's models text.
pub fn read_llm(text: &[u8]) -> Result<WayLlm, Box<[Fault]>> {
    let mut file = match File::open_bounded(text, false, &LIMITS) {
        Ok(file) => file,
        Err(faults) => return Err(faults.boxed(PATH)),
    };
    let root = file.root();
    let value = fields(&mut file, root, Outer::Record(&[]), Later::Allowed);
    if file.faults.count() == 0 {
        return Ok(value.unwrap_or(WayLlm {
            model: None,
            effort: None,
            speed: None,
            sub_agents: Box::new([]),
            later: None,
        }));
    }
    Err(file.faults.boxed(PATH))
}

/// Write the retained names without consulting any deployment's catalogue.
#[must_use]
pub fn write_llm(value: &WayLlm) -> Box<[u8]> {
    let mut text = Text::new(TEXT_BYTES);
    write_fields(&mut text, value, b"\n[[sub_agents]]\n");
    if let Some(later) = &value.later {
        text.put(b"\n[later]\n");
        write_fields(&mut text, later, b"\n[[later.sub_agents]]\n");
    }
    text.finish()
}

pub(crate) fn write_fields(text: &mut Text, value: &WayLlm, sub_header: &[u8]) {
    if let Some(model) = &value.model {
        text.quoted(b"model", model);
    }
    write_overrides(text, value.effort.as_deref(), value.speed.as_deref());
    if value.model.is_none()
        && value.effort.is_none()
        && value.speed.is_none()
        && value.sub_agents.is_empty()
        && value.later.is_none()
    {
        // A present but empty choice must still be present when a role's record is re-read.
        text.put(b"sub_agents = []\n");
    }
    for sub in &value.sub_agents {
        text.put(sub_header);
        text.quoted(b"model", &sub.model);
        write_overrides(text, sub.effort.as_deref(), sub.speed.as_deref());
    }
}

fn write_overrides(text: &mut Text, effort: Option<&[u8]>, speed: Option<&[u8]>) {
    if let Some(effort) = effort {
        text.quoted(b"effort", effort);
    }
    if let Some(speed) = speed {
        text.quoted(b"speed", speed);
    }
}
