//! Help answers and table-derived call templates (temper/docs/design/client/ctl/mcp.md, sections 4 and 6).
use super::{Answer, Help};
use crate::help::{self, Selection};
use crate::jig::{
    self,
    call::{Call, Value, Values},
    render::{Parts as _, ShellCall},
    table::{Argument, Keyed, Occurs, Place, Reach},
};
use crate::limits;
use crate::root::MCP_PARTS;
use crate::table::{GROUPS, TOOLS};
use alloc::boxed::Box;
use skein_lib::{Decimal, List, Overflow, Writer, bytes::concat};
use temper_docs::{Hits, PAGES, Page};

const SEARCH_HITS: u32 = 20;
const PAGE_END_BYTES: u32 = 18; // `\nnext: OFFSET\n` with a u32 offset.

#[must_use]
pub fn help_answer(request: &Help) -> Answer {
    let answer = match request {
        Help::Overview => selection(Selection::All),
        Help::Tool(name) => {
            let (group, verb) = jig::table::name_words(name);
            let Some(selected) = help::selection_words(group, verb) else {
                return Answer::refused(
                    b"no such group or tool; help {} lists groups; help {\"tool\":\"GROUP\"} lists its tools\n"
                        .as_slice()
                        .into(),
                );
            };
            selection(selected)
        }
        Help::Page { name, from } => {
            let Some(entry) = temper_docs::find(name) else {
                return Answer::refused(b"no such page; help {\"page\":\"index\"} lists the pages\n".as_slice().into());
            };
            Ok(page(entry, *from, limits::TEXT))
        }
        Help::Search(words) => {
            let found = match temper_docs::search(&PAGES, words, SEARCH_HITS) {
                Ok(found) => found,
                Err(why) => return Answer::refused(concat(&[b"temper: ", why.says().as_bytes(), b"\n"])),
            };
            if found.hits.is_empty() {
                return Answer::refused(b"temper: nothing matches\n".as_slice().into());
            }
            hits(&found)
        }
    };
    match answer {
        Ok(text) => Answer { text, structured: None, is_error: false },
        Err(Overflow) => Answer::refused(b"help text limit\n".as_slice().into()),
    }
}

fn selection(selected: Selection) -> Result<Box<[u8]>, Overflow> {
    let mut measure = Writer::measure(usize::try_from(limits::TEXT).expect("help text bound fits"));
    write_selection(selected, &mut measure)?;
    let mut write = Writer::new(measure.written());
    write_selection(selected, &mut write)?;
    Ok(write.finish())
}

fn write_selection(selected: Selection, out: &mut Writer) -> Result<(), Overflow> {
    match selected {
        Selection::All => help::overview(out),
        Selection::Group(index) => {
            let group = GROUPS.get(usize::from(index)).ok_or(Overflow)?;
            for at in help::help_order().into_iter().flatten() {
                let row = TOOLS.get(at).ok_or(Overflow)?;
                if jig::table::name_words(row.name).0 == group.name {
                    write_row(at, row, false, out)?;
                }
            }
            Ok(())
        }
        Selection::Tool(index) => {
            let row = TOOLS.get(usize::from(index)).ok_or(Overflow)?;
            for (at, record) in TOOLS.iter().enumerate() {
                if record.name == row.name {
                    write_row(at, record, true, out)?;
                }
            }
            Ok(())
        }
    }
}

fn write_row(at: usize, row: &jig::table::Tool, whole: bool, out: &mut Writer) -> Result<(), Overflow> {
    let tool = u8::try_from(at).expect("help row index fits");
    let limits = limits::tools();
    let served = row.reach == Reach::Act || row.reach == Reach::Read;
    for (form, args) in row.forms.iter().enumerate() {
        let form = u8::try_from(form).expect("form index fits");
        let mut values = List::with_capacity(u32::try_from(args.len()).expect("number of arguments fits"));
        for spec in *args {
            let value = if served && spec.kind.is_path() { None } else { Some(placeholder(spec)) };
            values.push(value).expect("one slot per argument");
        }
        let call = Call { tool, form, values: values.into_boxed(), key: None };
        let shell = match row.keyed {
            Keyed::Never => ShellCall::Text,
            Keyed::Optional | Keyed::Required => ShellCall::KeyPlaceholder,
        };
        out.put(&MCP_PARTS.print_call(&call, b"temper ctl DIR ", shell))?;
        out.put(b"\n")?;
        if whole {
            jig::help::form_arguments(row, args, &limits, out)?;
            if served {
                for spec in *args {
                    if spec.kind.is_path() {
                        out.put(b"  Use the shell to pass --")?;
                        out.put(spec.name)?;
                        out.put(b".\n")?;
                    }
                }
            }
        }
    }
    if whole {
        jig::help::tool_summary(row, out)
    } else {
        out.put(b"  ")?;
        out.put(row.line)?;
        out.put(b"\n")
    }
}

fn placeholder(spec: &Argument) -> Values {
    let value = match spec.place {
        Place::Switch => Value::Switch,
        Place::Positional | Place::Flag => Value::Placeholder(spec.shown),
    };
    match spec.occurs {
        Occurs::Required | Occurs::Optional => Values::One(value),
        Occurs::Repeated { .. } => Values::Many(Box::new([value])),
    }
}

fn page(entry: &Page, from: u32, bound: u32) -> Box<[u8]> {
    let cut = temper_docs::page(entry, from, bound.checked_sub(PAGE_END_BYTES).expect("room for page ending"));
    let text = cut.text.as_bytes();
    let newline: &[u8] = if text.is_empty() || text.ends_with(b"\n") { b"" } else { b"\n" };
    if let Some(next) = cut.next {
        concat(&[text, newline, b"next: ", Decimal::of(u64::from(next)).as_bytes(), b"\n"])
    } else {
        concat(&[text, newline, b"end\n"])
    }
}

fn hits(found: &Hits) -> Result<Box<[u8]>, Overflow> {
    let mut measure = Writer::measure(usize::try_from(limits::TEXT).expect("help text bound fits"));
    write_hits(found, &mut measure)?;
    let mut write = Writer::new(measure.written());
    write_hits(found, &mut write)?;
    Ok(write.finish())
}
fn write_hits(found: &Hits, out: &mut Writer) -> Result<(), Overflow> {
    for hit in &found.hits {
        out.put(hit.page.as_bytes())?;
        out.put(b": ")?;
        out.put(hit.heading.as_bytes())?;
        out.put(b": ")?;
        out.put(hit.line.as_bytes())?;
        out.put(b"\n")?;
    }
    if found.more {
        out.put(b"and more; narrow the words\n")?;
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn a_cut_help_page_names_the_exact_next_offset() {
    let entry = Page { name: "cut", kind: temper_docs::Kind::Concept, title: "", summary: "", text: "one\ntwo\n" };
    // One whole line fits, including its escaped line end, but not both.
    let bound = 23;
    assert_eq!(page(&entry, 0, bound).as_ref(), b"one\nnext: 4\n");
    assert_eq!(page(&entry, 4, bound).as_ref(), b"two\nend\n");
}
