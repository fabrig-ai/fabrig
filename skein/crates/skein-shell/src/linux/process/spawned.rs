//! Process-wide spawn ownership for the test keeper (examples.md, 6).
//! On the Linux floor, pidfs gives all pidfds for one process the same
//! inode, distinct from one for a recycled PID. No extra pidfd is retained.

use std::collections::BTreeSet;
use std::os::fd::{AsRawFd, OwnedFd};
use std::sync::Mutex;

use skein_io::kernel::{Error, Fd};

#[expect(clippy::disallowed_types, reason = "direct spawn ownership is shared across kernel instances and threads")]
static CHILDREN: Mutex<BTreeSet<libc::ino_t>> = Mutex::new(BTreeSet::new());

pub(super) fn record(spawn: impl FnOnce() -> Result<OwnedFd, i32>) -> Result<OwnedFd, i32> {
    // A keeper on another thread may see the new child before spawn returns.
    let mut children = CHILDREN.lock().expect("spawn ownership is not poisoned");
    let child = spawn()?;
    let inserted = children.insert(identity(Fd::new(child.as_raw_fd())).expect("a new pidfd has an identity"));
    assert!(inserted, "a spawn has a distinct identity");
    Ok(child)
}

pub(super) fn contains(child: Fd) -> Result<bool, Error> {
    let children = CHILDREN.lock().expect("spawn ownership is not poisoned");
    Ok(!children.is_empty() && children.contains(&identity(child).map_err(Error::Other)?))
}

pub(in crate::linux) fn reaped(child: Fd) {
    let mut children = CHILDREN.lock().expect("spawn ownership is not poisoned");
    if !children.is_empty()
        && children.remove(&identity(child).expect("the owner still holds the reaped pidfd"))
        && children.is_empty()
    {
        // Release the empty root node as well as the last entry.
        children.clear();
    }
}

fn identity(child: Fd) -> Result<libc::ino_t, i32> {
    let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: stat is writable C storage for this call, child is an open pidfd.
    if unsafe { libc::fstat(child.raw(), stat.as_mut_ptr()) } != 0 {
        return Err(super::super::last_errno());
    }
    // SAFETY: successful fstat initialized stat.
    Ok(unsafe { stat.assume_init() }.st_ino)
}
