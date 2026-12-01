//! One process's repository reads (tools/repository-step/design.md, 2.1).

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::{fs, io};

/// One tree's files as one process reads them once.
pub struct Snapshot {
    root: PathBuf,
    absolute_root: PathBuf,
    paths: Vec<String>,
    indices: Mutex<BTreeMap<OsString, usize>>,
    reads: ReadSlots,
    metadata: OnceLock<Result<String, String>>,
}

/// A path as stored, never followed.
pub enum Stored<'a> {
    /// A regular file's bytes.
    File(&'a [u8]),
    /// A symlink's link text as OS string bytes.
    Symlink(&'a [u8]),
    /// Anything else: a directory, a socket, a device.
    Other,
}

// The index can grow while callers borrow cached answers. Successive indices
// occupy a binary tree, keyed by their low bits, whose nodes never move.
#[derive(Default)]
struct ReadSlots {
    reads: Reads,
    children: [OnceLock<Box<ReadSlots>>; 2],
}

impl ReadSlots {
    fn at(&self, index: usize) -> &Reads {
        let mut slot = self;
        let mut bits = index + 1;
        while bits > 1 {
            slot = slot.children[bits % 2].get_or_init(Box::default);
            bits /= 2;
        }
        &slot.reads
    }
}

#[derive(Default)]
struct Reads {
    file_type: OnceLock<io::Result<fs::FileType>>,
    link: OnceLock<io::Result<OsString>>,
    content: OnceLock<io::Result<Content>>,
    file: OnceLock<io::Result<bool>>,
    directory: OnceLock<io::Result<()>>,
    canonical: OnceLock<io::Result<PathBuf>>,
}

enum Content {
    Text(String),
    Binary(Vec<u8>),
}

impl Reads {
    fn file_type(&self, path: &Path) -> Result<fs::FileType, &io::Error> {
        self.file_type.get_or_init(|| fs::symlink_metadata(path).map(|metadata| metadata.file_type())).as_ref().copied()
    }

    fn check_directory(&self, path: &Path) -> Result<(), &io::Error> {
        self.directory.get_or_init(|| fs::read_dir(path).map(drop)).as_ref().copied()
    }

    fn content(&self, path: &Path) -> Result<&Content, &io::Error> {
        self.content
            .get_or_init(|| {
                // String takes ownership of valid UTF-8 without copying the bytes.
                Ok(match String::from_utf8(fs::read(path)?) {
                    Ok(text) => Content::Text(text),
                    Err(why) => Content::Binary(why.into_bytes()),
                })
            })
            .as_ref()
    }

    fn bytes(&self, path: &Path) -> Result<&[u8], &io::Error> {
        Ok(match self.content(path)? {
            Content::Text(text) => text.as_bytes(),
            Content::Binary(bytes) => bytes,
        })
    }
}

impl Snapshot {
    fn new(root: &Path, mut paths: Vec<String>) -> Result<Self, String> {
        paths.sort_unstable();
        paths.dedup();
        let absolute_root = std::path::absolute(root).map_err(|why| format!("{}: {why}", root.display()))?;
        Ok(Self {
            root: root.to_owned(),
            absolute_root,
            paths,
            indices: Mutex::default(),
            reads: ReadSlots::default(),
            metadata: OnceLock::new(),
        })
    }

    /// The tracked paths of the Git checkout at `root`, each path once.
    ///
    /// # Errors
    /// Returns Git's failure or names a path that is not UTF-8.
    pub fn tracked(root: &Path) -> Result<Self, String> {
        let output = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["ls-files", "-z"])
            .output()
            .map_err(|why| format!("git ls-files: {why}"))?;
        if !output.status.success() {
            return Err(format!("git ls-files: {}: {}", output.status, String::from_utf8_lossy(&output.stderr)));
        }
        let paths = output
            .stdout
            .split(|byte| *byte == 0)
            .filter(|raw| !raw.is_empty())
            .map(|raw| {
                std::str::from_utf8(raw)
                    .map(str::to_owned)
                    .map_err(|why| format!("git ls-files: path {raw:?} is not UTF-8: {why}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Self::new(root, paths)
    }

    /// Every file and symlink below `root`, without following symlinks.
    ///
    /// # Errors
    /// Names a path that could not be listed.
    pub fn walked(root: &Path) -> Result<Self, String> {
        if !fs::symlink_metadata(root).map_err(|why| format!("{}: {why}", root.display()))?.is_dir() {
            return Err(format!("{}: not a directory", root.display()));
        }
        let mut paths = Vec::new();
        let mut directories = vec![root.to_owned()];
        while let Some(directory) = directories.pop() {
            let entries = fs::read_dir(&directory).map_err(|why| format!("{}: {why}", directory.display()))?;
            for entry in entries {
                let entry = entry.map_err(|why| format!("{}: {why}", directory.display()))?;
                let path = entry.path();
                let kind = entry.file_type().map_err(|why| format!("{}: {why}", path.display()))?;
                if kind.is_dir() {
                    directories.push(path);
                } else if kind.is_file() || kind.is_symlink() {
                    let relative = path.strip_prefix(root).expect("walked path is below the root");
                    let parts = relative
                        .iter()
                        .map(|part| part.to_str().ok_or_else(|| format!("{path:?}: path is not UTF-8")))
                        .collect::<Result<Vec<_>, _>>()?;
                    paths.push(parts.join("/"));
                }
            }
        }
        Self::new(root, paths)
    }

    /// The root, as given.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Listed paths relative to the root, `/`-separated, sorted by bytes, once each.
    #[must_use]
    pub fn paths(&self) -> &[String] {
        &self.paths
    }

    /// Listed paths below `directory`, by whole components, in `paths` order.
    #[must_use]
    pub fn under(&self, directory: &str) -> &[String] {
        if directory.is_empty() {
            return &self.paths;
        }
        let prefix = format!("{directory}/");
        let start = self.paths.partition_point(|path| path.as_str() < prefix.as_str());
        let tail = &self.paths[start..];
        &tail[..tail.partition_point(|path| path.starts_with(&prefix))]
    }

    /// Whether `path` is listed.
    #[must_use]
    pub fn contains(&self, path: &Path) -> bool {
        let Some(relative) = self.relative(path) else {
            return false;
        };
        let Some(relative) = relative.to_str() else {
            return false;
        };
        self.paths.binary_search_by(|listed| listed.as_str().cmp(relative)).is_ok()
    }

    // Check the lexical boundary without changing how the filesystem follows
    // symlinks (including when a later component is `..`).
    fn relative<'a>(&self, path: &'a Path) -> Option<&'a Path> {
        let relative = if path.is_absolute() { path.strip_prefix(&self.absolute_root).ok()? } else { path };
        let mut depth = 0;
        for component in relative.components() {
            match component {
                Component::Normal(_) => depth += 1,
                Component::ParentDir if depth > 0 => depth -= 1,
                Component::CurDir => (),
                Component::ParentDir | Component::Prefix(_) | Component::RootDir => return None,
            }
        }
        Some(relative)
    }

    fn absolute_path(&self, path: &Path) -> Result<PathBuf, &io::Error> {
        static OUTSIDE_ROOT: OnceLock<io::Error> = OnceLock::new();
        self.relative(path).ok_or_else(|| {
            OUTSIDE_ROOT
                .get_or_init(|| io::Error::new(io::ErrorKind::InvalidInput, "path is outside the snapshot root"))
        })?;
        Ok(self.absolute_root.join(path))
    }

    fn reads(&self, path: &Path) -> &Reads {
        let mut indices = self.indices.lock().expect("snapshot indices are not poisoned");
        let index = if let Some(&index) = indices.get(path.as_os_str()) {
            index
        } else {
            let index = indices.len();
            indices.insert(path.as_os_str().to_owned(), index);
            index
        };
        drop(indices);
        self.reads.at(index)
    }

    /// The path as stored: regular bytes, link text, or another kind of entry.
    ///
    /// # Errors
    /// Returns the failed filesystem call's error, or `InvalidInput` outside the root.
    pub fn stored(&self, path: &Path) -> Result<Stored<'_>, &io::Error> {
        let absolute = self.absolute_path(path)?;
        let reads = self.reads(&absolute);
        let kind = reads.file_type(&absolute)?;
        if kind.is_file() {
            Ok(Stored::File(reads.bytes(&absolute)?))
        } else if kind.is_symlink() {
            let target = reads.link.get_or_init(|| fs::read_link(absolute).map(PathBuf::into_os_string)).as_ref()?;
            Ok(Stored::Symlink(target.as_encoded_bytes()))
        } else {
            Ok(Stored::Other)
        }
    }

    /// Whether this path is stored as a directory, without following a symlink.
    ///
    /// # Errors
    /// Returns `fs::symlink_metadata`'s error, or `InvalidInput` outside the root.
    pub fn stored_is_directory(&self, path: &Path) -> Result<bool, &io::Error> {
        let absolute = self.absolute_path(path)?;
        Ok(self.reads(&absolute).file_type(&absolute)?.is_dir())
    }

    /// The bytes a read following symlinks gives.
    ///
    /// # Errors
    /// Returns `fs::read`'s error, or `InvalidInput` outside the root.
    pub fn bytes(&self, path: &Path) -> Result<&[u8], &io::Error> {
        let absolute = self.absolute_path(path)?;
        self.reads(&absolute).bytes(&absolute)
    }

    /// Those bytes as UTF-8.
    ///
    /// # Errors
    /// Returns the same error as `fs::read_to_string`, or `InvalidInput` outside the root.
    pub fn text(&self, path: &Path) -> Result<&str, &io::Error> {
        static INVALID_UTF8: OnceLock<io::Error> = OnceLock::new();
        let absolute = self.absolute_path(path)?;
        match self.reads(&absolute).content(&absolute)? {
            Content::Text(text) => Ok(text),
            Content::Binary(_) => Err(INVALID_UTF8.get_or_init(|| {
                // Use the reader's own UTF-8 error without reading the file again.
                b"\xff".as_slice().read_to_string(&mut String::new()).expect_err("invalid UTF-8")
            })),
        }
    }

    /// Check that a named directory can be opened, without listing any entries.
    /// Use `under` for its tracked contents.
    ///
    /// # Errors
    /// Returns `fs::read_dir`'s error, or `InvalidInput` outside the root.
    pub fn check_directory(&self, path: &Path) -> Result<(), &io::Error> {
        let absolute = self.absolute_path(path)?;
        self.reads(&absolute).check_directory(&absolute)
    }

    /// Resolve a named path for rules that check where a symlink points.
    ///
    /// # Errors
    /// Returns `Path::canonicalize`'s error, or `InvalidInput` outside the root.
    pub fn canonicalize(&self, path: &Path) -> Result<&Path, &io::Error> {
        let absolute = self.absolute_path(path)?;
        self.reads(&absolute).canonical.get_or_init(|| absolute.canonicalize()).as_deref()
    }

    /// Whether following the path reaches a regular file.
    #[must_use]
    pub fn is_file(&self, path: &Path) -> bool {
        self.file(path).unwrap_or(false)
    }

    /// A following file probe for rules that distinguish a metadata failure from a non-file.
    pub(crate) fn file(&self, path: &Path) -> Result<bool, &io::Error> {
        let absolute = self.absolute_path(path)?;
        self.reads(&absolute)
            .file
            .get_or_init(|| fs::metadata(&absolute).map(|metadata| metadata.is_file()))
            .as_ref()
            .copied()
    }

    /// The listed, immediate entries. Check the directory opens, but take its
    /// entries from the snapshot, not from disk. Some rules also distinguish a
    /// missing directory from a symlink with a missing target.
    pub(crate) fn direct_entries<'a>(
        &'a self,
        directory: &'a Path,
        dangling_is_missing: bool,
    ) -> Result<impl Iterator<Item = PathBuf> + 'a, &'a io::Error> {
        let absolute = self.absolute_path(directory)?;
        let reads = self.reads(&absolute);
        let relative = self.relative(directory).expect("snapshot path under root");
        let entries = match reads.check_directory(&absolute) {
            Ok(()) => relative.to_str().map_or(&[][..], |relative| self.under(relative)),
            Err(why) if why.kind() == io::ErrorKind::NotFound => {
                if !dangling_is_missing {
                    match reads.file_type(&absolute) {
                        Ok(_) => return Err(why),
                        Err(why) if why.kind() == io::ErrorKind::NotFound => (),
                        Err(why) => return Err(why),
                    }
                }
                &[]
            }
            Err(why) => return Err(why),
        };
        Ok(entries.iter().map(Path::new).filter_map(move |path| {
            if path.parent()? != relative {
                return None;
            }
            Some(directory.join(path.file_name()?))
        }))
    }

    /// One workspace-only `cargo metadata` at the root, its standard output.
    ///
    /// # Errors
    /// Returns Cargo's failure or a UTF-8 decoding error in the output.
    pub fn metadata(&self) -> Result<&str, &str> {
        self.metadata
            .get_or_init(|| {
                let output = Command::new("cargo")
                    .args(["metadata", "--no-deps", "--format-version", "1", "--locked", "--offline"])
                    .current_dir(&self.absolute_root)
                    .output()
                    .map_err(|why| format!("cargo metadata: {why}"))?;
                if !output.status.success() {
                    return Err(format!(
                        "cargo metadata: {}: {}",
                        output.status,
                        String::from_utf8_lossy(&output.stderr)
                    ));
                }
                String::from_utf8(output.stdout).map_err(|why| format!("cargo metadata: {why}"))
            })
            .as_deref()
            .map_err(String::as_str)
    }
}
