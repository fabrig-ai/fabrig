//! The committed Forgejo recordings (skein/docs/design/testing/fakes/throwaway.md, 2).
use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

/// The recorded response to a pull request read.
pub const PULL_RESPONSE: &str = include_str!("../transcripts/pull/response");
/// The recorded refusal to migrate a missing source.
pub const MISSING_SOURCE_REFUSAL: &[u8] = include_bytes!("../transcripts/setup-migrate-missing-source/response");
/// The recorded repository read after that refusal.
pub const MISSING_SOURCE_READ: &[u8] = include_bytes!("../transcripts/setup-migrate-missing-source-read/response");
/// The recorded push webhook request.
pub const PUSH_REQUEST: &[u8] = include_bytes!("../deliveries/push/request");

/// A group of recorded HTTP exchanges.
#[derive(Clone, Copy)]
pub enum Corpus {
    /// Requests made to Forgejo and its responses.
    Transcripts,
    /// Webhook requests from Forgejo and the listener's responses.
    Deliveries,
}

impl Corpus {
    fn directory(self) -> PathBuf {
        skein_scratch::paths::tree().join(match self {
            Self::Transcripts => "testing/skein-forge-conformance/transcripts",
            Self::Deliveries => "testing/skein-forge-conformance/deliveries",
        })
    }

    /// Lists case names in sorted order, excluding provenance files.
    /// # Errors
    /// Returns an I/O error or an invalid UTF-8 case name.
    pub fn cases(self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in fs::read_dir(self.directory())? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                names.push(
                    entry
                        .file_name()
                        .into_string()
                        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "corpus case name is not UTF-8"))?,
                );
            }
        }
        names.sort_unstable();
        Ok(names)
    }

    /// Reads a case's exact request bytes, including the HTTP head.
    /// # Errors
    /// Returns an I/O error, or `InvalidInput` if the name is not a single case component.
    pub fn request(self, case: &str) -> io::Result<Vec<u8>> {
        self.read(case, "request")
    }

    /// Reads a case's exact response bytes, including the HTTP head.
    /// # Errors
    /// Returns an I/O error, or `InvalidInput` if the name is not a single case component.
    pub fn response(self, case: &str) -> io::Result<Vec<u8>> {
        self.read(case, "response")
    }

    fn read(self, case: &str, file: &str) -> io::Result<Vec<u8>> {
        if Path::new(case).file_name() != Some(OsStr::new(case)) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "expected a single corpus case name"));
        }
        fs::read(self.directory().join(case).join(file))
    }
}

#[cfg(test)]
mod tests {
    use super::{Corpus, io};

    #[test]
    fn lists_cases_in_name_order_without_provenance_files() {
        for (group, example) in [(Corpus::Transcripts, "pull"), (Corpus::Deliveries, "push")] {
            let names = group.cases().expect("case names");
            assert!(names.iter().any(|name| name == example));
            assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
            assert!(!names.iter().any(|name| name == "binary.txt"));
        }
    }

    #[test]
    fn rejects_non_case_paths() {
        for name in ["", ".", "..", "/pull", "pull/", "./pull", "../transcripts/pull"] {
            let error = Corpus::Transcripts.response(name).expect_err("non-case path");
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{name:?}");
        }
    }
}
