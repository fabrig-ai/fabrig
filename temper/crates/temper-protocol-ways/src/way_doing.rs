//! A recipe's running word (temper/docs/design/domain/ways/doing.md, 2 and 4).
use crate::way_record::Text;
use crate::way_toml::{File, control_free};
use alloc::boxed::Box;
use skein_lib::bytes;
use skein_toml::{Table, Value};

pub const DOING_BYTES: usize = 14;
// Key, separator, quotes and LF, plus up to two bytes per byte after escaping quotes and backslashes.
pub(crate) const DOING_LINE_BYTES: u32 = 39;
const KEY: &[u8] = b"doing";
const FORM: &[u8] = b"1 to 14 bytes of lowercase text with no control character";

pub(crate) fn doing(file: &mut File, raw: Value) -> Option<Box<[u8]>> {
    let Some(word) = file.string(raw) else {
        file.bad(raw, KEY, b"a string");
        return None;
    };
    if !(1..=DOING_BYTES).contains(&word.len()) || !control_free(word) || has_capital(word) {
        file.bad(raw, KEY, FORM);
        return None;
    }
    Some(bytes::copy_of(word))
}

fn has_capital(word: &[u8]) -> bool {
    for byte in word {
        if byte.is_ascii_uppercase() {
            return true;
        }
    }
    false
}

pub(crate) fn field(file: &mut File, table: Table) -> Option<Box<[u8]>> {
    let raw = file.value(table, KEY)?;
    doing(file, raw)
}

/// Read the retained word, or return none if its text is missing or invalid.
#[must_use]
pub fn read_doing(text: &[u8]) -> Option<Box<[u8]>> {
    let mut file = File::open(text, false).ok()?;
    let root = file.root();
    file.record_keys(root, &[KEY]);
    let word = field(&mut file, root);
    if file.faults.count() != 0 {
        return None;
    }
    word
}

/// Write the word of a validated recipe as a parameter text.
#[must_use]
pub fn write_doing(word: &[u8]) -> Box<[u8]> {
    let mut text = Text::new(DOING_LINE_BYTES);
    text.quoted(KEY, word);
    text.finish()
}
