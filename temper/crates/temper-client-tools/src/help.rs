//! Help bytes for the host to write, bounded by the tools' text window.
use crate::table::Group;
use crate::{jig, limits, table};
use alloc::boxed::Box;
use jig::{json::Refusal, table::Limits};
use skein_json::writer::{self, Encoder};
use skein_lib::{Overflow, Writer};
/// Present `task measure` beside `task release` without moving the tool indices.
pub(crate) fn help_order() -> [core::ops::Range<usize>; 4] {
    let after_release = usize::from(jig::rows::RELEASE_AT).saturating_add(1);
    let measure = usize::from(jig::rows::MEASURE_AT);
    let after_measure = measure.saturating_add(1);
    [0..after_release, measure..after_measure, after_release..measure, after_measure..table::TOOLS.len()]
}
/// The reference page `ctl-GROUP`, whole, as `temper-docs`' `help/reference/` holds it.
pub fn reference(group: &Group, out: &mut Writer) -> Result<(), Overflow> {
    out.put(b"# temper ctl ")?;
    out.put(group.name)?;
    out.put(b"\n\nKind: reference\n\n")?;
    out.put(group.line)?;
    out.put(b".\n")?;
    for (index, at) in help_order().into_iter().flatten().enumerate() {
        let row = table::TOOLS.get(at).expect("help tool index");
        if jig::table::name_words(row.name).0 != group.name {
            continue;
        }
        let mut earlier = false;
        for prior in help_order().into_iter().flatten().take(index) {
            earlier |= table::TOOLS.get(prior).expect("help tool index").name == row.name;
        }
        if earlier {
            continue;
        }
        out.put(b"\n## ")?;
        out.put(row.name)?;
        out.put(b"\n\n```\n")?;
        for record in table::TOOLS {
            if record.name == row.name {
                jig::help::tool(record, &limits::tools(), out)?;
            }
        }
        out.put(b"```\n")?;
    }
    Ok(())
}
/// None: the ctl page and groups. Some: the selected table row's record.
pub fn text(tool: Option<u8>, out: &mut Writer) -> Result<(), Overflow> {
    let mut measured = Writer::new(usize::try_from(limits::TEXT).expect("text fits usize"));
    write(tool, &mut measured)?;
    let mut exact = Writer::new(measured.written());
    write(tool, &mut exact)?;
    out.put(&exact.finish())
}
fn write(tool: Option<u8>, out: &mut Writer) -> Result<(), Overflow> {
    match tool {
        None => overview(out),
        Some(index) => {
            let row = table::TOOLS.get(usize::from(index)).ok_or(Overflow)?;
            for later in table::TOOLS {
                if later.name == row.name {
                    jig::help::tool(later, &limits::tools(), out)?;
                }
            }
            Ok(())
        }
    }
}

pub(crate) fn overview(out: &mut Writer) -> Result<(), Overflow> {
    out.put(temper_docs::find(b"ctl").expect("compiled ctl page").text.as_bytes())?;
    for group in table::GROUPS {
        out.put(group.name)?;
        out.put(b"  ")?;
        out.put(group.line)?;
        out.put(b"\n")?;
    }
    Ok(())
}

/// A help call selects the overview, a group's tools, or a whole tool record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    All,
    Group(u8),
    Tool(u8),
}
/// Every selected record, whole, in a JSON array in help order.
pub fn json(selected: Selection, limits: &Limits) -> Result<Box<[u8]>, Refusal> {
    let encoding = writer::Limits { depth: 6, length: u32::MAX };
    let mut measured = Encoder::measure(&encoding);
    encode_json(selected, limits, &mut measured)?;
    let length = jig::json::measured_length(measured)?;
    let mut out = Encoder::write(length, &encoding);
    encode_json(selected, limits, &mut out)?;
    Ok(out.finish())
}
fn encode_json(selected: Selection, limits: &Limits, out: &mut Encoder) -> Result<(), Refusal> {
    out.array_start();
    match selected {
        Selection::All => {
            for group in table::GROUPS {
                out.object_start();
                out.key(b"name");
                out.string(group.name);
                out.key(b"line");
                out.string(group.line);
                out.object_end();
            }
        }
        Selection::Group(index) => {
            let group = table::GROUPS.get(usize::from(index)).ok_or(Refusal::Text)?;
            for at in help_order().into_iter().flatten() {
                let row = table::TOOLS.get(at).ok_or(Refusal::Text)?;
                if jig::table::name_words(row.name).0 == group.name {
                    jig::json::encode_tool(row, limits, out);
                }
            }
        }
        Selection::Tool(index) => {
            let row = table::TOOLS.get(usize::from(index)).ok_or(Refusal::Text)?;
            for record in table::TOOLS {
                if record.name == row.name {
                    jig::json::encode_tool(record, limits, out);
                }
            }
        }
    }
    out.array_end();
    Ok(())
}
#[must_use]
pub fn selection(call: &jig::call::Call) -> Option<Selection> {
    use jig::call::{Value, value};
    let Some(Value::Text(group)) = value(call, 0) else {
        return if value(call, 1).is_none() { Some(Selection::All) } else { None };
    };
    let verb = match value(call, 1) {
        Some(Value::Text(verb)) => Some(verb.as_ref()),
        None => None,
        Some(_) => return None,
    };
    selection_words(group, verb)
}

pub(crate) fn selection_words(group: &[u8], verb: Option<&[u8]>) -> Option<Selection> {
    for (index, row) in table::TOOLS.iter().enumerate() {
        let (first, next) = jig::table::name_words(row.name);
        if first == group {
            if next == verb {
                return Some(Selection::Tool(u8::try_from(index).expect("tool index")));
            }
            if verb.is_none() {
                for (index, known) in table::GROUPS.iter().enumerate() {
                    if known.name == group {
                        return Some(Selection::Group(u8::try_from(index).expect("group index")));
                    }
                }
            }
        }
    }
    None
}
/// Render the selection without publishing a partial record on overflow.
pub fn selected(selected: Selection, out: &mut Writer) -> Result<(), Overflow> {
    match selected {
        Selection::All => text(None, out),
        Selection::Tool(index) => text(Some(index), out),
        Selection::Group(index) => {
            let mut measured = Writer::new(usize::try_from(limits::TEXT).expect("text fits"));
            group(index, &mut measured)?;
            let mut exact = Writer::new(measured.written());
            group(index, &mut exact)?;
            out.put(&exact.finish())
        }
    }
}
fn group(index: u8, out: &mut Writer) -> Result<(), Overflow> {
    let group = table::GROUPS.get(usize::from(index)).ok_or(Overflow)?;
    for at in help_order().into_iter().flatten() {
        let row = table::TOOLS.get(at).ok_or(Overflow)?;
        if jig::table::name_words(row.name).0 == group.name {
            jig::help::usage(row, out)?;
            out.put(b"  ")?;
            out.put(row.line)?;
            out.put(b"\n")?;
        }
    }
    Ok(())
}
