//! Rules shared by the outward scan and its fixtures (tools/outward/design.md, 2–4).

use std::collections::BTreeMap;
use std::fmt::Write;

/// The fixture test source, which spells sample names in its verdict test.
pub const OWN: &str = "tests/boundary/tests/outward.rs";

/// The repository step source, which spells names in its matching tests.
pub const REPOSITORY_OWN: &str = "tests/boundary/tests/repository/outward.rs";

/// The repository-relative path of the name list.
pub const LIST: &str = "tools/outward/names.txt";

/// What must follow a name for it to match.
#[derive(Clone, Copy)]
pub enum Right {
    Word,
    Any,
    Digits,
}

/// One ordered entry in the outward list.
pub struct Name {
    pub text: Vec<u8>,
    pub left: bool,
    pub right: Right,
}

/// Parse the names and boundary marks in matching order.
///
/// # Errors
/// Returns a diagnostic naming the line of the first malformed entry.
pub fn parse(text: &str) -> Result<Vec<Name>, String> {
    let mut result = Vec::new();
    for (number, line) in text.split('\n').enumerate() {
        let malformed = || format!("names.txt:{}: malformed entry", number + 1);
        if !line.is_ascii() {
            return Err(malformed());
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bytes = line.as_bytes();
        let Some((&left, rest)) = bytes.split_first() else { return Err(malformed()) };
        let (Some(b' '), Some(&right), Some(b' '), Some(name)) =
            (rest.first(), rest.get(1), rest.get(2), rest.get(3..))
        else {
            return Err(malformed());
        };
        let left = match left {
            b'w' => true,
            b'-' => false,
            _ => return Err(malformed()),
        };
        let right = match right {
            b'w' => Right::Word,
            b'-' => Right::Any,
            b'd' => Right::Digits,
            _ => return Err(malformed()),
        };
        if name.is_empty()
            || name.first() == Some(&b' ')
            || name.last() == Some(&b' ')
            || name.iter().any(|byte| !(0x20..=0x7e).contains(byte) || byte.is_ascii_uppercase())
        {
            return Err(malformed());
        }
        result.push(Name { text: name.to_vec(), left, right });
    }
    Ok(result)
}

/// Whether the check leaves out `path` (from the root, `/`-separated): the list, the two sources that spell names, and
/// anything inside a plan's directory, `*/docs/plan/<draft>/`.
#[must_use]
pub fn left_out(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    [LIST, OWN, REPOSITORY_OWN].contains(&path) || matches!(parts.as_slice(), [_, "docs", "plan", _, _, ..])
}

/// Whether a file's `bytes` are binary: a NUL among the first 8000.
#[must_use]
pub fn binary(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(8000)].contains(&0)
}

/// The verdict on `found`: a failure listing each file, line and name, if any file holds one.
///
/// # Errors
/// Returns the full verdict text if any file holds a name.
pub fn verdict(found: &BTreeMap<String, Vec<(usize, String)>>) -> Result<(), String> {
    if found.is_empty() {
        return Ok(());
    }
    let mut failure = String::from("Files name the lab running fabrig's development (AGENTS.md, 1):\n");
    for (path, names) in found {
        for (line, name) in names {
            writeln!(failure, "{path}:{line}: {name}").expect("writing to a string succeeds");
        }
    }
    Err(failure)
}
