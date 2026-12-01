//! The snapshot shared by the repository step's rules (tools/repository-step/design.md, 2.1).

use fabrig_boundary::snapshot::Snapshot;
use std::sync::OnceLock;

/// The workspace's snapshot, loaded once per process.
pub(crate) fn snapshot() -> &'static Snapshot {
    static SNAPSHOT: OnceLock<Snapshot> = OnceLock::new();
    SNAPSHOT.get_or_init(|| Snapshot::tracked(&skein_scratch::paths::workspace()).unwrap_or_else(|why| panic!("{why}")))
}

/// The scan cache shared by the tree rules (tools/repository-step/design.md, 2.2).
pub(crate) fn trees() -> std::sync::MutexGuard<'static, fabrig_boundary::Trees<'static>> {
    use fabrig_boundary::Trees;
    use std::sync::Mutex;

    static TREES: OnceLock<Mutex<Trees<'static>>> = OnceLock::new();
    TREES.get_or_init(|| Mutex::new(Trees::new(snapshot()))).lock().expect("module trees are not poisoned")
}
