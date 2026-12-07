//! The worker's file-only settings (temper/docs/design/protocol/configuration/reach.md, 1 and 3).

/// The stock machine paths; the worker leaves out stock paths its machine lacks.
pub const MACHINE: &[&str] = &[
    "/usr",
    "/bin",
    "/sbin",
    "/lib",
    "/lib32",
    "/lib64",
    "/libx32",
    "/etc/ssl",
    "/etc/ca-certificates",
    "/etc/pki",
    "/etc/resolv.conf",
    "/etc/hosts",
    "/etc/host.conf",
    "/etc/gai.conf",
    "/etc/nsswitch.conf",
    "/etc/passwd",
    "/etc/group",
    "/etc/locale.alias",
    "/etc/localtime",
    "/etc/timezone",
    "/etc/ld.so.cache",
    "/etc/ld.so.conf",
    "/etc/ld.so.conf.d",
    "/etc/alternatives",
];

pub(crate) const PATH_BYTES: usize = 4095;
pub(crate) const MACHINE_PATHS: usize = 32;
pub(crate) const ENTRIES: usize = 16;
pub(crate) const VARIABLES: usize = 8;
pub(crate) const CACHE_NAME_BYTES: usize = 64;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reach {
    /// The file's explicit choice, if any. None confines only a custom reach.
    pub unconfined: Option<bool>,
    pub present: bool,
    pub scratch: Option<String>,
    /// `None` uses the stock paths in [`MACHINE`].
    pub machine: Option<Vec<String>>,
    pub toolchains: Vec<ToolchainEntry>,
    pub caches: Vec<CacheEntry>,
}

impl Reach {
    /// An empty `[reach]` table names no custom paths and leaves confinement to the default.
    #[must_use]
    pub fn stock() -> Self {
        Self { present: true, ..Self::default() }
    }

    /// An explicit opt-in with stock paths.
    #[must_use]
    pub fn confined() -> Self {
        Self { unconfined: Some(false), ..Self::stock() }
    }

    /// The file's effective choice before the platform checks whether it can enforce it.
    #[must_use]
    pub fn is_confined(&self) -> bool {
        match self.unconfined {
            Some(choice) => !choice,
            None => {
                self.scratch.is_some()
                    || self.machine.is_some()
                    || !self.toolchains.is_empty()
                    || !self.caches.is_empty()
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolchainEntry {
    pub path: String,
    pub variables: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheEntry {
    pub name: String,
    pub way: CacheWay,
    pub path: Option<String>,
    pub variables: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheWay {
    ReadOnly,
    Workstream,
    Shared,
}

impl CacheWay {
    const ALL: [Self; 3] = [Self::ReadOnly, Self::Workstream, Self::Shared];

    pub(crate) fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|way| way.word() == word)
    }

    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::ReadOnly => "read-only",
            Self::Workstream => "workstream",
            Self::Shared => "shared",
        }
    }

    pub(crate) fn words() -> String {
        let [read_only, workstream, shared] = Self::ALL.map(Self::word);
        format!("\"{read_only}\", \"{workstream}\" or \"{shared}\"")
    }
}
