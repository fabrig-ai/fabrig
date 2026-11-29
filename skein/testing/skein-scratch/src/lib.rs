//! A scratch directory, for tests on the real kernel (testing/layout.md, 1): made
//! empty and private beneath the system's temporary directory, the owner's alone (0700),
//! and removed when dropped, whatever it holds and whatever modes a test gave what is in it,
//! a failing test's included. The conformance suite lays out a root there
//! for each scenario on files (`tests/conformance/real`; runtime/kernel.md, 8), and
//! the ring's own tests their files (`tests/ring`). [`paths`] is where a
//! test finds its package, its tree, its workspace and its binaries when
//! it runs.
//!
//! Ordinary Rust (programming-model.md, 10.2): it runs in tests only.

#![forbid(unsafe_code)]

pub mod paths;

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::thread;

/// How many names a new scratch directory tries before it gives up.
const TRIES: u32 = 1000;

const PRIVATE_MODE: u32 = 0o700;

/// A directory of its own, removed when dropped.
#[derive(Debug)]
pub struct Scratch {
    path: PathBuf,
}

impl Scratch {
    /// A new, empty directory, `skein-<label>-<pid>-<n>` beneath the
    /// system's temporary directory, `n` the first not taken. The directory is
    /// the owner's alone (0700). Its path is canonical, no link on its way:
    /// the shell's startup reads refuse links there (runtime/readiness.md, 5),
    /// and macOS's temporary directory is under
    /// `/var`, a link to `/private/var`. The directory is private at creation
    /// and any owner permissions removed by the umask are restored before
    /// returning, so tests of private roots (runtime/io/files.md, 11) can use
    /// it regardless of the runner's umask.
    #[must_use]
    pub fn new(label: &str) -> Scratch {
        let base = std::env::temp_dir();
        let base = fs::canonicalize(&base)
            .unwrap_or_else(|error| fail(&format!("the temporary directory {}: {error}", base.display())));
        Scratch::new_in(&base, label)
    }

    /// A new, empty directory, as [`Scratch::new`] makes, beneath `base`:
    /// on another filesystem, say. The directory is the owner's alone (0700).
    #[must_use]
    pub fn new_in(base: &Path, label: &str) -> Scratch {
        let pid = std::process::id();
        for n in 0..TRIES {
            let path = base.join(format!("skein-{label}-{pid}-{n}"));
            // Keep group and other permissions off even before restoring any
            // owner permissions the umask took away.
            match fs::DirBuilder::new().mode(PRIVATE_MODE).create(&path) {
                Ok(()) => {
                    let scratch = Scratch { path };
                    restore_owner_permissions(scratch.path()).unwrap_or_else(|error| {
                        fail(&format!(
                            "setting permissions on the scratch directory {}: {error}",
                            scratch.path().display()
                        ))
                    });
                    return scratch;
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => fail(&format!("a scratch directory beneath {}: {error}", base.display())),
            }
        }
        fail(&format!("no scratch directory name free beneath {} in {TRIES} tries", base.display()))
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Removes the directory and all it holds, every directory beneath it given
/// back its owner's permissions first. A failure is loud, unless the test
/// is already failing.
impl Drop for Scratch {
    fn drop(&mut self) {
        let removed = reopen(&self.path).and_then(|()| fs::remove_dir_all(&self.path));
        if let Err(error) = removed
            && !thread::panicking()
        {
            fail(&format!("the scratch directory {} was not removed: {error}", self.path.display()));
        }
    }
}

/// Fails the test, loudly.
#[expect(clippy::panic, reason = "a test's scratch directory fails the test, as an assertion does")]
pub(crate) fn fail(what: &str) -> ! {
    panic!("{what}");
}

/// Restores any owner permissions masked off at creation.
fn restore_owner_permissions(path: &Path) -> std::io::Result<()> {
    if fs::metadata(path)?.permissions().mode() & PRIVATE_MODE != PRIVATE_MODE {
        fs::set_permissions(path, fs::Permissions::from_mode(PRIVATE_MODE))?;
    }
    Ok(())
}

/// Gives `dir`, and every directory beneath it, its owner's read, write and
/// search permissions, so that it can be emptied. Symbolic links are not
/// followed: what they lead to is not the scratch directory's.
fn reopen(dir: &Path) -> std::io::Result<()> {
    fs::set_permissions(dir, fs::Permissions::from_mode(PRIVATE_MODE))?;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            reopen(&entry.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Scratch;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    fn permission_bits(path: &Path) -> u32 {
        fs::metadata(path).expect("fixture metadata").permissions().mode() & 0o777
    }

    #[test]
    fn a_scratch_directory_is_the_owners_alone() {
        let scratch = Scratch::new("private");
        assert_eq!(permission_bits(scratch.path()), 0o700);
    }

    #[test]
    fn a_test_finds_its_package_its_tree_and_its_workspace_when_it_runs() {
        let package = super::paths::package();
        assert!(package.join("Cargo.toml").is_file(), "the package holds its manifest: {}", package.display());
        let tree = package.ancestors().nth(2).expect("skein-scratch is two levels below skein's tree");
        assert_eq!(super::paths::tree(), tree, "skein's tree holds skein-scratch");
        let root = tree.parent().expect("skein's tree is below the root");
        assert_eq!(super::paths::workspace(), root, "the root holds Cargo.lock");
    }

    #[test]
    fn the_target_tmp_is_beside_the_profile_directory() {
        let tmp = super::paths::target_tmp();
        assert!(tmp.is_dir(), "made if absent: {}", tmp.display());
        assert_eq!(tmp.file_name(), Some(std::ffi::OsStr::new("tmp")), "named tmp: {}", tmp.display());
    }

    #[test]
    fn a_scratch_directory_has_no_link_on_its_way() {
        let scratch = Scratch::new("canonical");
        assert_eq!(fs::canonicalize(scratch.path()).expect("the scratch directory"), scratch.path());
    }

    // Umask, child temp directory name, and expected mode of a plain file (0666 before masking).
    const UMASK_CASES: [(&str, &str, u32); 2] =
        [("022", "skein-scratch-child-022", 0o644), ("777", "skein-scratch-child-777", 0o000)];
    const CHECKED: &str = "checked scratch and control file modes";

    #[test]
    #[expect(clippy::disallowed_types, reason = "a child shell sets its own umask without changing the test runner's")]
    fn a_scratch_directory_is_private_whatever_the_umask() {
        let executable = std::env::current_exe().expect("test binary");
        let scratch = Scratch::new("umask-cases");
        for (umask, dir_name, _) in UMASK_CASES {
            // The child's dedicated TMPDIR both selects the case and serves as its scratch base.
            let temp_dir = scratch.path().join(dir_name);
            fs::create_dir(&temp_dir).expect("child temp directory");
            fs::set_permissions(&temp_dir, fs::Permissions::from_mode(0o700))
                .expect("child temp directory permissions");
            let output = std::process::Command::new("/bin/sh")
                .args(["-c", "umask \"$1\" && shift && exec \"$0\" \"$@\""])
                .arg(&executable)
                .args([umask, "--exact", "tests::scratch_mode_in_child", "--nocapture"])
                .env("TMPDIR", &temp_dir)
                .output()
                .expect("run scratch mode check in child");
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains(CHECKED),
                "scratch mode check under umask {umask}: {}\n{stdout}{}",
                output.status,
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }

    #[test]
    fn scratch_mode_in_child() {
        let temp_dir = std::env::temp_dir();
        let Some(name) = temp_dir.file_name() else { return };
        let Some((_, _, expected_file_mode)) = UMASK_CASES.into_iter().find(|&(_, dir_name, _)| name == dir_name)
        else {
            return;
        };
        let scratch = Scratch::new("private");
        let mode = permission_bits(scratch.path());
        assert_eq!(mode, 0o700, "{} has mode {mode:04o}", scratch.path().display());
        let control = scratch.path().join("control");
        fs::write(&control, b"").expect("plain control file");
        assert_eq!(permission_bits(&control), expected_file_mode, "control file reflects the child's umask");
        #[expect(clippy::print_stdout, reason = "the parent checks this witness that the assertions ran")]
        {
            println!("{CHECKED}");
        }
    }
}
