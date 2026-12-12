//! The way and offer readers (temper/docs/design/protocol/way-file.md, 2, and temper/docs/design/protocol/way-reader.md, 1, and temper/docs/design/protocol/way-file.md, 9).
use crate::fault::grouped;
use crate::way_checks::{agree, check_handed, depth, find};
use crate::way_defaults::defaults;
use crate::way_exits::read_takes;
use crate::way_names::Place;
use crate::way_reaches::reaches;
use crate::way_recipe::{chat, tasks};
use crate::way_record::Text;
use crate::way_stock::stock_chat;
use crate::way_toml::{File, LIMITS, as_table, control_free, line, name_words};
use crate::{AgentCharter, Defaults, Executor, Fault, Name, WAYS, WAYS_TOML, Way, WaysToml};
use alloc::boxed::Box;
use jig_domain_contract::recipes::is_name;
use skein_lib::{List, bytes, len_u64};
use skein_toml::Value;

/// Read the repository's offers and defaults without a tree's link checks.
/// # Errors
/// The file does not read at the supported format, or has faults in its values.
pub fn read_ways_toml(body: &[u8]) -> Result<WaysToml, Box<[Fault]>> {
    let mut file = match File::open(body, true) {
        Ok(file) => file,
        Err(faults) => return Err(faults.boxed(WAYS_TOML)),
    };
    let offered = offer_names(&mut file);
    let parsed = offers(&mut file, offered);
    if file.faults.count() == 0 { Ok(parsed) } else { Err(file.faults.boxed(WAYS_TOML)) }
}

/// Write a batch's catalogue keys before the rest of the last good catalogue.
/// The fault lines of this text belong to the batch, not to the kept file.
#[must_use]
pub fn batch_ways_toml(old: &[u8], offer: &[Name], default: Option<&[u8]>) -> Box<[u8]> {
    let bom = b"\xef\xbb\xbf";
    let (bom, source) =
        if let Some(source) = old.strip_prefix(bom) { (bom.as_slice(), source) } else { (b"".as_slice(), old) };
    let rest = skein_toml::without_root_keys(source, &LIMITS, &[b"offer", b"default"]);
    // Wire names are at most 32 bytes, even when each byte needs six bytes of escaping.
    let mut keys = Text::new(crate::FILE_BYTES);
    keys.strings(b"offer", offer);
    if let Some(name) = default {
        keys.quoted(b"default", name);
    }
    bytes::concat(&[bom, &keys.finish(), rest.as_deref().unwrap_or(source)])
}

/// The charter files named by the way's agent recipes, in order of first use.
#[must_use]
pub fn charter_names(way: &Way) -> List<Name> {
    let mut names = List::uncapped();
    for recipe in &way.tasks {
        if let Executor::Agent { charter, .. } = &recipe.executor {
            match charter {
                AgentCharter::Named(name) => add_charter(&mut names, name),
                AgentCharter::Composed { instructions, parts } => {
                    for name in instructions {
                        add_charter(&mut names, name);
                    }
                    for part in parts {
                        add_charter(&mut names, &part.file);
                    }
                }
            }
        }
    }
    names
}

fn add_charter(names: &mut List<Name>, name: &[u8]) {
    for seen in names.as_slice() {
        if seen.as_ref() == name {
            return;
        }
    }
    names.push(name.into()).expect("bounded charter names");
}

/// Read a retained way by stem, without checking its charter links against a tree.
/// # Errors
/// The name or file does not read, or the recipes do not agree.
pub fn read_way(name: &[u8], body: &[u8]) -> Result<Way, Box<[Fault]>> {
    let mut file = match File::open(body, true) {
        Ok(file) => file,
        Err(faults) => return Err(faults.boxed(&way_path(name))),
    };
    if !is_name(name) {
        file.faults.add(0, name_words(name));
    }
    let parsed = way(&mut file, name, false);
    if file.faults.count() == 0 { Ok(parsed) } else { Err(file.faults.boxed(&way_path(name))) }
}

/// Read a way at the file stage, retaining ordered faults for judgement.
/// `written` holds the rules that apply only to new or changed files.
pub fn way(file: &mut File, name: &[u8], written: bool) -> Way {
    if name == b"chat" {
        file.faults.add(
            0,
            bytes::copy_of(b"`chat` names the chat's recipe, `[chat]` in ways.toml; give this way another name"),
        );
    }
    let root = file.doc.root();
    file.keys(root, Place::Way);
    let headline = if let Some(raw) = file.required(root, b"headline", 0) {
        file.text(raw, b"headline", 120, b"1 to 120 bytes of text with no control character").unwrap_or_default()
    } else {
        Box::default()
    };
    let description = description(file, written);
    let start = if let Some(raw) = file.required(root, b"start", 0) {
        file.name(raw, b"start", b"a starting recipe name").unwrap_or_default()
    } else {
        Box::default()
    };
    let before = file.faults.count();
    let recipes = if let Some(raw) = file.required(root, b"tasks", 0) {
        tasks(file, raw, false).unwrap_or_default()
    } else {
        Box::default()
    };
    let complete = before == file.faults.count();
    if complete && !start.is_empty() && find(&recipes, &start).is_none() {
        let why = bytes::concat(&[b"`start` names `", &start, b"`, which is no recipe of this way"]);
        file.faults.add(file.at(root, b"start"), why);
    }
    let reaches = if let Some(raw) = file.value(root, b"reaches") { reaches(file, raw) } else { None };
    let mut parsed = Way {
        name: bytes::copy_of(name),
        headline,
        line: description,
        start,
        tasks: recipes,
        reaches,
        takes: Box::default(),
    };
    let task_table = file.table_at(root, b"tasks");
    // Agreement uses complete recipes: a malformed member must not masquerade as an omission.
    if complete && let Some(table) = task_table {
        file.faults.next_phase();
        agree(file, &parsed, table);
    }
    file.faults.next_phase();
    let before_takes = file.faults.count();
    parsed.takes = read_takes(file, &parsed, written);
    if complete && let Some(table) = task_table {
        if before_takes == file.faults.count() {
            check_handed(file, &parsed, table);
        }
        file.faults.next_phase();
        depth(file, &parsed);
    }
    parsed
}

const LINE_BYTES: usize = 160;
const ELLIPSIS: &[u8] = "…".as_bytes();

fn description(file: &mut File, written: bool) -> Option<Box<[u8]>> {
    let value = file.value(file.root(), b"line")?;
    if let Some(raw) = file.string(value)
        && !raw.is_empty()
        && control_free(raw)
    {
        if raw.len() <= LINE_BYTES {
            return Some(bytes::copy_of(raw));
        }
        if !written {
            return Some(bytes::concat(&[
                bytes::utf8_prefix(raw, LINE_BYTES.saturating_sub(ELLIPSIS.len())),
                ELLIPSIS,
            ]));
        }
        let why = bytes::concat(&[b"`line` is ", &grouped(len_u64(raw.len())), b" bytes; at most 160"]);
        file.faults.add(line(value.line), why);
    } else {
        file.bad(value, b"line", b"1 to 160 bytes of text with no control character");
    }
    None
}

/// Read the names in `offer` before checking links or reading defaults.
pub fn offer_names(file: &mut File) -> Box<[Name]> {
    let root = file.doc.root();
    file.keys(root, Place::Offer);
    if let Some(raw) = file.required(root, b"offer", 0) {
        read_offer(file, raw).unwrap_or_default()
    } else {
        Box::default()
    }
}

/// Finish reading `ways.toml` after the names in `offer` have been read.
pub fn offers(file: &mut File, offered: Box<[Name]>) -> WaysToml {
    let root = file.doc.root();
    let default = if let Some(raw) = file.value(root, b"default") { read_default(file, raw, &offered) } else { None };
    let before = file.faults.count();
    let recipes = if let Some(raw) = file.value(root, b"tasks") {
        tasks(file, raw, true).unwrap_or_default()
    } else {
        Box::default()
    };
    let tasks_valid = before == file.faults.count();
    let defaults = if let Some(raw) = file.value(root, b"defaults") {
        match defaults(file, raw, &recipes, tasks_valid) {
            Some(defaults) => defaults,
            None => Defaults::empty(),
        }
    } else {
        Defaults::empty()
    };
    let chat = if let Some(raw) = file.value(root, b"chat") { chat(file, raw) } else { stock_chat() };
    WaysToml { offer: offered, default, defaults, tasks: recipes, chat }
}

fn read_offer(file: &mut File, raw: Value) -> Option<Box<[Name]>> {
    if let Some(array) = file.array_at(file.doc.root(), b"offer", false)
        && file.elements(array).is_empty()
    {
        file.bad(raw, b"offer", b"at least one way name");
        return None;
    }
    file.names(raw, b"offer", b"an array of way names", 1, crate::FILE_BYTES)
}

fn read_default(file: &mut File, raw: Value, offered: &[Name]) -> Option<Name> {
    // Format 1 catalogues could have a command table here. It chooses no default now.
    if as_table(raw).is_some() {
        return None;
    }
    let name = file.name(raw, b"default", b"a way's name")?;
    if offered.contains(&name) {
        return Some(name);
    }
    file.faults.add(line(raw.line), bytes::concat(&[b"`default` names `", &name, b"`, which `offer` doesn't"]));
    None
}

/// The repository path of a named way.
#[must_use]
pub fn way_path(name: &[u8]) -> Box<[u8]> {
    bytes::concat(&[WAYS, b"/", name, b".toml"])
}

#[cfg(test)]
mod tests {
    #[test]
    fn format_one_reads_a_default_name_but_ignores_old_tables() {
        use skein_lib::bytes;
        let prefix = b"format = 1\noffer = ['goal']\n";
        for (text, default) in [
            (b"default = 'goal'\n".as_slice(), Some(b"goal".as_slice())),
            (b"", None),
            (b"[default]\nchange = 'x'\n", None),
            (b"default = {}\n", None),
            (b"default.change = 'x'\n", None),
        ] {
            let ways = super::read_ways_toml(&bytes::concat(&[prefix.as_slice(), text])).expect("format one reads");
            assert_eq!(ways.default.as_deref(), default, "{text:?}");
        }
    }

    #[test]
    fn a_batch_replaces_old_offer_and_default_keys_in_any_form() {
        use skein_lib::bytes;
        let name = b"goal".as_slice();
        let tail = b"[defaults]\nquestions = 'up'\n";
        for old_default in
            [b"[default]\nchange = 'x'\n".as_slice(), b"default = {}\n", b"default.change = 'x'\n", b"default = 'x'\n"]
        {
            let old = bytes::concat(&[b"format = 1\noffer = ['x']\n", old_default, tail]);
            for (default, line) in [(Some(name), b"default = \"goal\"\n".as_slice()), (None, b"")] {
                let batch = super::batch_ways_toml(&old, &[name.into()], default);
                let expected = bytes::concat(&[b"offer = [\"goal\"]\n", line, b"format = 1\n", tail]);
                assert_eq!(batch, expected);
            }
        }
    }

    #[test]
    fn branch_tracking_is_derived_without_filling_the_written_value() {
        let way = crate::read_way(b"track", b"headline = 'Track'\nstart = 'goal'\n[tasks.goal]\nexecutor = { agent = 'goal' }\nholds = ['branch']\n[tasks.ask]\nexecutor = 'person'\n[tasks.chat]\nexecutor = { agent = 'pair' }\nconversation = true\n[tasks.explicit]\nexecutor = 'person'\ntracked = true\n").expect("tracking choices read");
        for (name, written, tracked) in [
            (b"goal".as_slice(), None, true),
            (b"ask", None, false),
            (b"chat", None, false),
            (b"explicit", Some(true), true),
        ] {
            let task = crate::way_checks::find(&way.tasks, name).expect("one of the four recipes");
            assert_eq!((task.tracked, task.is_tracked()), (written, tracked));
        }
    }
}
