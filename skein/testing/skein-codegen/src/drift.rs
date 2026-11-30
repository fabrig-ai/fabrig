//! Check or refresh committed codec artifacts (skein/docs/design/data/codec/golden.md, 1).

use alloc::collections::BTreeSet;
use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{translate, values};

/// Compares one generated artifact byte for byte, or rewrites it if `SKEIN_CODEGEN_WRITE=1`.
#[expect(clippy::disallowed_methods, reason = "SKEIN_CODEGEN_WRITE is the codegen rewrite switch")]
pub fn check_drift(path: &Path, expected: &[u8], regenerate: &str) {
    if std::env::var_os("SKEIN_CODEGEN_WRITE").as_deref() == Some(std::ffi::OsStr::new("1")) {
        fs::create_dir_all(path.parent().expect("artifact directory")).expect("create artifact directory");
        fs::write(path, expected).expect("write generated artifact");
    }
    assert!(fs::read(path).ok().as_deref() == Some(expected), "{} drifted; run {regenerate}", path.display());
}

/// Regenerates a translation from its schema and maps, then checks the committed output.
#[expect(clippy::panic, reason = "report invalid author-owned maps with their path and error")]
pub fn check_translation(maps_path: &Path, output_path: &Path, schema: &'static str, regenerate: &str) {
    let maps = fs::read_to_string(maps_path).unwrap_or_else(|error| panic!("{}: {error}", maps_path.display()));
    let output =
        translate(&values(schema).schema, &maps).unwrap_or_else(|error| panic!("{}: {error}", maps_path.display()));
    check_drift(output_path, output.as_bytes(), regenerate);
}

/// Compare committed text with generated text, or write it in refresh mode.
#[expect(clippy::panic, reason = "the test fails with the read finding and refresh command")]
pub fn check_text(path: &Path, text: &str, write: bool, again: &str) {
    if write {
        fs::create_dir_all(path.parent().expect("drift file parent")).expect("create drift directory");
        fs::write(path, text).expect("write drift file");
    } else {
        match compare(path, text, again) {
            Ok(()) => (),
            Err(Finding::Read(message)) => panic!("{message}"),
            Err(Finding::Different { committed, message }) => assert_eq!(committed, text, "{message}"),
        }
    }
}

#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
enum Finding {
    Read(String),
    Different { committed: String, message: String },
}

fn compare(path: &Path, text: &str, again: &str) -> Result<(), Finding> {
    let committed =
        fs::read_to_string(path).map_err(|why| Finding::Read(format!("{}: {why}; {again}", path.display())))?;
    if committed == text {
        Ok(())
    } else {
        Err(Finding::Different { committed, message: format!("{}: {again}", path.display()) })
    }
}

/// List the directory's entries as paths; a missing directory has no entries.
#[expect(clippy::panic, reason = "an unreadable directory or entry fails the test with the directory's path")]
#[must_use]
pub fn entries(directory: &Path) -> BTreeSet<PathBuf> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return BTreeSet::new(),
        Err(why) => panic!("{}: directory readable: {why}", directory.display()),
    };
    entries
        .map(|entry| entry.unwrap_or_else(|why| panic!("{}: entry readable: {why}", directory.display())).path())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Finding, check_text, compare, entries};
    use alloc::collections::BTreeSet;
    use skein_scratch::Scratch;
    use std::fs;

    const AGAIN: &str = "run the drift test in write mode";

    #[test]
    fn write_mode_creates_the_parent_and_writes_the_text() {
        let scratch = Scratch::new("drift-write");
        let path = scratch.path().join("generated/records.rs");
        check_text(&path, "generated", true, AGAIN);
        assert_eq!(fs::read_to_string(path).expect("written drift file"), "generated");
    }

    #[test]
    fn check_mode_accepts_equal_text() {
        let scratch = Scratch::new("drift-equal");
        let path = scratch.path().join("records.rs");
        fs::write(&path, "generated").expect("write equal fixture");
        compare(&path, "generated", AGAIN).expect("equal text has no drift");
        check_text(&path, "generated", false, AGAIN);
    }

    #[test]
    fn changed_text_names_the_path_and_refresh_command() {
        let scratch = Scratch::new("drift-changed");
        let path = scratch.path().join("records.rs");
        fs::write(&path, "committed").expect("write changed fixture");
        assert_eq!(
            compare(&path, "generated", AGAIN),
            Err(Finding::Different {
                committed: String::from("committed"),
                message: format!("{}: {AGAIN}", path.display())
            })
        );
    }

    #[test]
    fn missing_text_names_the_path_error_and_refresh_command() {
        let scratch = Scratch::new("drift-missing");
        let path = scratch.path().join("records.rs");
        let error = fs::read_to_string(&path).expect_err("missing fixture");
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        assert_eq!(
            compare(&path, "generated", AGAIN),
            Err(Finding::Read(format!("{}: {error}; {AGAIN}", path.display())))
        );
    }

    #[test]
    fn directory_entries_are_full_paths() {
        let scratch = Scratch::new("drift-entries");
        let first = scratch.path().join("a.rs");
        let second = scratch.path().join("b.rs");
        fs::write(&first, "a").expect("write first entry");
        fs::write(&second, "b").expect("write second entry");
        assert_eq!(entries(scratch.path()), BTreeSet::from([first, second]));
    }

    #[test]
    fn a_missing_directory_has_no_entries() {
        let scratch = Scratch::new("drift-no-directory");
        assert!(entries(&scratch.path().join("generated")).is_empty());
    }
}
