//! The shell kit (runtime/shell.md): what a service's `main` runs its
//! loop on (programming-model.md, section 2). The root holds a service's calls.
//! Host, settings and tables are portable; system access and the drive loop are native,
//! under `cfg(unix)` (runtime/shell.md, 13).
//!
//! - [`Kernel`]: the ring or readiness backend of io's kernel records
//!   (`skein_io::kernel`; runtime/shell.md, 3), opened once, then submitted to
//!   and reaped from once per iteration.
//! - [`open_append`]: a regular file opened beneath a root for output at startup.
//! - [`inherited_listeners`], [`listener_at`] and [`open_listener`]: startup listeners.
//! - [`open_root`]: a directory opened at startup as a root for io's files.
//! - [`effective_user`]: the startup user ID for io's private-file configuration.
//! - [`host_name`]: the kernel's host name at startup.
//! - [`directory_access`]: the kernel's startup answer on writing and searching a directory.
//! - [`process_id`]: the startup process ID for the service's report.
//! - [`read_file`] and [`read_trust_roots`]: startup reads within configured bounds.
//! - [`resolve`] and [`help`]: a command's settings, their sources and help (runtime/shell-startup.md, 1.5).
//! - [`open_termination_signals`]: the SIGINT/SIGTERM source io adopts.
//! - [`Clock`]: monotonic and wall time, read together once per iteration.
//! - [`seed`]: the random seed, drawn from the system once at startup.
//!
//! [`Host`] adapts the service; [`drive`] runs it until settlement (runtime/shell.md, 11 and 12).
//!
//! This is ordinary Rust (programming-model.md, 10.2). System calls live
//! in `linux`, including its ring adapter, `darwin` and `posix`. The crate's
//! lints confine the audited boundary to these modules (testing/layout.md, 1).

#[cfg(unix)]
mod calls;
#[cfg(unix)]
mod clock;
#[cfg(all(unix, target_os = "macos"))]
mod darwin;
mod drive;
#[cfg(unix)]
mod group;
/// First-line dispatch for the service's spawn helper.
#[cfg(unix)]
pub mod helper;
#[cfg(unix)]
pub mod keeper;
#[cfg(unix)]
mod kernel;
#[cfg(unix)]
mod listeners;
// Linux's calls, ring adapter and their unit tests are Linux's alone.
#[cfg(all(unix, target_os = "linux"))]
mod linux;

#[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
compile_error!(
    "Apple Silicon only: aarch64-apple-darwin; supported targets are Linux, aarch64-apple-darwin and wasm32-unknown-unknown"
);
#[cfg(not(any(target_os = "linux", target_os = "macos", all(target_arch = "wasm32", target_os = "unknown"))))]
compile_error!("skein-shell supports Linux, aarch64-apple-darwin and wasm32-unknown-unknown");
#[cfg(unix)]
mod posix;
#[cfg(unix)]
mod process;
#[cfg(unix)]
mod readiness;
#[cfg(unix)]
mod seed;
mod settings;
#[cfg(unix)]
mod startup;
mod table;
#[cfg(unix)]
mod terminal;
#[cfg(unix)]
#[doc(hidden)]
pub mod testing;
#[cfg(all(test, unix))]
mod tests;

pub use skein_lib::FixedStart;

#[cfg(unix)]
pub use clock::{Clock, Now};
#[cfg(all(unix, target_os = "macos"))]
pub(crate) use darwin as system;
pub use drive::{Delegate, Host};
#[cfg(unix)]
pub use drive::{Turns, drive, drive_with};
#[cfg(all(unix, target_os = "linux"))]
pub(crate) use linux as system;

#[cfg(unix)]
pub use group::unreaped_children;
#[cfg(unix)]
pub use kernel::{Backend, Chosen, Config, Kernel, OpenError, Wait, locked_memory_limit, ring_bytes};
#[cfg(target_os = "linux")]
pub use linux::open_path_root;
#[cfg(unix)]
pub use listeners::{
    ListenerCheck, ListenersRefusal, MAX_INHERITED_LISTENERS, inherited_listeners, listener_at, open_listener,
};
#[cfg(unix)]
pub use posix::{descriptor_writes, host_name, login, login_passwd};
#[cfg(unix)]
pub use process::{
    ExecFailure, close_startup_fd, exec_dying_with_parent, exec_dying_with_parent_staged, login_id,
    open_termination_signals, spawn_dying_with_parent,
};
#[cfg(unix)]
pub use seed::{crypto_seed, seed};
pub use settings::{Base, Fallback, Origin, Reason, Refusal, Resolved, Setting, Settings, Value, help, resolve};
#[cfg(unix)]
pub use settings::{arguments, environment};
#[cfg(unix)]
pub use startup::{
    DirectoryAccess, OutputKind, RootBounds, Roots, RootsRefusal, STORE_OPERATIONS, StartupStore, StoreDirectory,
    Stored, Trust, Unread, Unstored, directory_access, effective_user, make_root, open_append, open_root,
    prepare_output, process_id, read_file, read_private_file, read_trust_roots, resolve_system_links, store_file,
    symlink_stat,
};

#[cfg(unix)]
pub use terminal::{
    Input, Kept, Keys, Modes, Watch, open_signals, open_terminal, raw_input, resize_terminal, take_foreground,
    terminal_modes,
};

pub use table::{Argument, Command, Front, HOME, Reach, Reached, Set, Switch, Table, TestTable, Variable, Way};
