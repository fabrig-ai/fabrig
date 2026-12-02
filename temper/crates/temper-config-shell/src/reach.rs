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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    /// A file without the table, or one that explicitly opts out, is unconfined.
    pub unconfined: bool,
    pub present: bool,
    pub scratch: Option<String>,
    /// `None` uses the stock paths in [`MACHINE`].
    pub machine: Option<Vec<String>>,
    pub toolchains: Vec<ToolchainEntry>,
    pub caches: Vec<CacheEntry>,
}

impl Default for Reach {
    fn default() -> Self {
        Self::with_presence(false)
    }
}

impl Reach {
    /// An empty `[reach]` table opts into confinement with stock paths.
    #[must_use]
    pub fn confined() -> Self {
        Self::with_presence(true)
    }

    fn with_presence(present: bool) -> Self {
        Self { unconfined: !present, present, scratch: None, machine: None, toolchains: Vec::new(), caches: Vec::new() }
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
