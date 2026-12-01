//! The snapshot shared by the repository step's rules (tools/repository-step/design.md, 2.1).

use fabrig_boundary::snapshot::Snapshot;
use std::sync::OnceLock;

/// The workspace's snapshot, loaded once per process.
pub(crate) fn snapshot() -> &'static Snapshot {
    static SNAPSHOT: OnceLock<Snapshot> = OnceLock::new();
    SNAPSHOT.get_or_init(|| Snapshot::tracked(&skein_scratch::paths::workspace()).unwrap_or_else(|why| panic!("{why}")))
}
