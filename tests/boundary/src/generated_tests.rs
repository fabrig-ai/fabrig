//! Generated records hold no tests, and codec libraries build no test target
//! (tools/crates/design.md, 2.2, 2.4 and 3.4).
//! Exceptions name one record file or the library target, never source-reading
//! failures. An exception that covers no finding fails the check too.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::{Package, has_test_code, packages, record_source};

/// An exception for one generated record source or library test target.
pub struct Exception {
    pub package: &'static str,
    pub what: &'static str,
    pub reason: &'static str,
    pub until: &'static str,
}

/// An exception for a codec package that still needs its library test target.
#[must_use]
pub const fn library(package: &'static str, reason: &'static str) -> Exception {
    Exception {
        package,
        what: "library target",
        reason,
        until: "its library's tests needing private items move or use public items alone",
    }
}

/// Generated-test findings before applying exceptions.
#[derive(Default)]
pub struct Check {
    pub rules: BTreeMap<(String, String), Vec<String>>,
    pub failures: Vec<String>,
}

impl Check {
    fn finding(&mut self, package: &Package, what: &str, message: String) {
        self.rules.entry((package.name.clone(), what.to_owned())).or_default().push(message);
    }

    fn unreadable(&mut self, package: &Package, file: &Path, why: &std::io::Error) {
        self.failures.push(format!("{}: {}: {why}", package.name, file.display()));
    }

    /// Apply exceptions to rule findings, retaining all source failures.
    #[must_use]
    pub fn finish(mut self, exceptions: &[Exception]) -> Vec<String> {
        for exception in exceptions {
            if self.rules.remove(&(exception.package.to_owned(), exception.what.to_owned())).is_none() {
                self.failures.push(format!(
                    "{}: {} ({}; until {}): remove it: the check's exceptions only shrink",
                    exception.package, exception.what, exception.reason, exception.until
                ));
            }
        }
        self.failures.extend(self.rules.into_values().flatten());
        self.failures
    }
}

/// An absent directory is empty; any other failure, including a dangling
/// symlink or a file in place of the directory, must not hide record code.
fn directory(package: &Package, relative: &str, check: &mut Check) -> Vec<PathBuf> {
    let path = package.directory.join(relative);
    match fs::symlink_metadata(&path) {
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(why) => {
            check.unreadable(package, &path, &why);
            return Vec::new();
        }
        Ok(_) => (),
    }
    let mut files = Vec::new();
    match fs::read_dir(&path) {
        Ok(entries) => {
            for entry in entries {
                match entry {
                    Ok(entry) => files.push(entry.path()),
                    Err(why) => check.unreadable(package, &path, &why),
                }
            }
        }
        Err(why) => check.unreadable(package, &path, &why),
    }
    files.sort();
    files
}

fn inspect(package: &Package, check: &mut Check) {
    let mut has_records = false;
    for file in directory(package, "src/generated", check) {
        match record_source(&file) {
            Ok(Some(source)) => {
                has_records = true;
                let name = file.file_name().expect("record filename");
                let relative = format!("src/generated/{}", name.to_string_lossy());
                if has_test_code(&source) {
                    check.finding(
                        package,
                        &relative,
                        format!("{}: {relative}: test module in generated record code", package.name),
                    );
                }
            }
            Ok(None) => (),
            Err(why) => check.unreadable(package, &file, &why),
        }
    }
    if !has_records {
        return;
    }
    if package.targets.iter().any(|target| {
        target.test
            && target
                .kinds
                .iter()
                .any(|kind| ["lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"].contains(&kind.as_str()))
    }) {
        check.finding(
            package,
            "library target",
            format!("{}: library test target builds generated record code", package.name),
        );
    }
}

/// Read the generated-test findings for the packages in the given metadata.
///
/// # Errors
/// Returns an error for malformed or incomplete Cargo metadata.
pub fn scan(metadata: &str) -> Result<Check, String> {
    let mut check = Check::default();
    for package in packages(metadata)? {
        inspect(&package, &mut check);
    }
    Ok(check)
}
