# Contracts of the goal "gates and tiers from `.temper/ci.toml`"

2026-11-30. The shapes this goal's changes share and no other area
reads, binding while the goal runs; no lasting document cites this one,
and the goal's last change deletes it. The design they serve is
`../../protocol/ci-file.md`, `../../protocol/temper-dir.md`, sections 2,
6 and 8, this directory's `temper-dir.md`, sections 3.1, 4 and 5, and
`../landing-settings.md`, 1.4.

## 1. The file's reader

In `temper-protocol-temper-dir`, a module `ci`, its items exported from
the crate's root:

```rust
pub const CI_TOML: &[u8] = b".temper/ci.toml";

/// `.temper/ci.toml` as read (protocol/ci-file.md, 2 to 4).
pub struct CiFile {
    pub gates: Box<[CiGate]>,
    pub tiers: Box<[CiTier]>,
}
pub struct CiGate {
    /// The line of its `[[gates]]` header, from 1; 0 where written out.
    pub line: u32,
    pub name: Box<[u8]>,
    pub workflow: Box<[u8]>,
    pub ignored: Box<[Box<[u8]>]>,
    pub blocking: bool,
    pub base: bool,
    pub report: Option<CiReport>,
    pub gate_retries: Option<u8>,
    pub gate_timeout_ms: Option<u64>,
}
pub struct CiReport {
    pub artifact: Box<[u8]>,
    pub format: CiFormat,
    pub fuzzy: Option<Box<[u8]>>,
    pub matched: Option<Box<[u8]>>,
    pub rest: Option<Box<[u8]>>,
}
pub enum CiFormat { Junit, Lines }
pub struct CiTier {
    pub line: u32,
    pub name: Box<[u8]>,
    pub workflow: Box<[u8]>,
    pub ignored: Box<[Box<[u8]>]>,
    pub artifact: Box<[u8]>,
    pub format: CiFormat,
    pub branch: CiBranch,
    /// 0 is none.
    pub span_ms: u64,
    pub description: Option<Box<[u8]>>,
    pub tier_retries: Option<u8>,
}
pub enum CiBranch { Landing, Goals, Named(Box<[u8]>) }

/// Its form and format alone (protocol/ci-file.md, 2 to 4 and 5, point 1);
/// faults at `CI_TOML`, in line order.
pub fn read_ci(bytes: &[u8]) -> Result<CiFile, Box<[Fault]>>;
/// Written out (protocol/ci-file.md, 6): reads back to `file`, lines aside.
pub fn write_ci(file: &CiFile) -> Box<[u8]>;
```

Each type derives `Clone, PartialEq, Eq, Debug`. `Fault` is the crate's
(`temper_protocol_ways::Fault`).

## 2. The tries

In `temper-engine-domain-forge-vocabulary`, beside `RepositoryGates`:

```rust
/// What a repository's file sets of kind 4's tries, by position; none
/// takes the project's (domain/landing-settings.md, 1.4).
pub struct Tries {
    /// One per gate of its `RepositoryGates`, in order.
    pub gates: Box<[GateTries]>,
    /// `tier_retries`, one per tier, in order.
    pub tiers: Box<[Option<u8>]>,
}
pub struct GateTries {
    pub retries: Option<u8>,
    pub timeout_ms: Option<u64>,
}
```

In `temper-engine-domain-forge`, the one turning of a read file into
kind 5's entry and its tries, with kind 5's and kind 4's checks
(`../../protocol/ci-file.md`, 5, point 2):

```rust
pub(crate) fn ci_checks(
    file: &temper_protocol_temper_dir::CiFile,
    repository: skein_forge::api::Repository,
    limits: &Limits, // the forge's own
) -> Result<(RepositoryGates, Tries), Box<[Fault]>>;
```

## 3. The reading's `ci.toml`

In `temper-protocol-temper-dir`:

- `Verdict` gains `pub ci: bool`, whether the tree holds `.temper/ci.toml`
  as any kind of entry (`../../protocol/temper-dir.md`, 2).
- `Reading::ci(&self) -> Option<&[u8]>`: the bytes of `.temper/ci.toml`
  the read gave, whole, where the tree holds it as a regular file.

## 4. The judgement's new inputs

In `temper-protocol-temper-dir`, each change adding its own:

```rust
/// The forge's workflow directories, in the order they are tried
/// (protocol/ci-file.md, 5, point 3): GitHub's `.github/workflows`;
/// Forgejo's `.forgejo/workflows`, then `.github/workflows`.
pub enum Workflows { GitHub, Forgejo }
// Reading::new gains it last: Reading::new(commit, answer_bytes, workflows).

/// Who can sign a change of the tree's `ci.toml` (protocol/temper-dir.md, 8.2).
pub enum Signers {
    Owners,
    Playground,
    /// No owner of the project has an account there; the forge's host.
    NoOwner(Box<[u8]>),
}
// Reading::judge and judge_with_way_faults gain `signers: &Signers`
// after the deployment's charters.
```

In `temper-engine-domain-forge`, the root's word of who can sign is kept
by project and forge; a pair it never gave reads as `Signers::Owners`.

## 5. A repository's own revision

In `temper-engine-domain-forge-vocabulary`, beside `DotTemperRevision`:

```rust
/// A writable repository's own revision (domain/forge/temper-dir.md, 3.1).
pub struct RepositoryRevision {
    pub repository: skein_forge::api::Repository,
    pub project: u32,
    pub number: u64,
    pub commit: Option<skein_forge::api::Commit>,
    pub files: Box<[DotTemperFile]>,
    pub observed: u64,
    pub refused: Option<DotTemperRefusal>,
}
impl RepositoryRevision {
    /// The bytes of `.temper/ci.toml` it holds, where it holds one.
    pub fn ci(&self) -> Option<&[u8]>;
}
```

In `temper-engine-domain-forge`: `Domain::repository_revision(&self,
repository: skein_forge::api::Repository) -> Option<&RepositoryRevision>`,
the record as last saved, and `Stored::RepositoryRevision`, family 56.

## 6. In force at this start

In `temper-engine-domain-forge-vocabulary`:

```rust
/// The repository's own revision whose file its gates and tiers came from
/// at a start (domain/landing-settings.md, 1.4); stored as `checks`.
pub struct ChecksRevision {
    pub number: u64,
    pub commit: skein_forge::api::Commit,
}
```

In `temper-engine-domain-forge`:
`Domain::checks_revision(&self, repository: skein_forge::api::Repository)
-> Option<ChecksRevision>`, `Some` where the repository's gates and
tiers in force at this start came from its file, `None` where they came
from kind 5 or it has none. The gates and tiers themselves are read as
today, from what the start built.
