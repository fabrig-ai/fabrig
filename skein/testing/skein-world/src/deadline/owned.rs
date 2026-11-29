//! Sampling shared by the deadlines of one real world. Only children admitted
//! by that world and their verified descendants are roots for accounting.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::rc::{Rc, Weak};
use core::cell::{Cell, RefCell};
use skein_io::kernel::Fd;
use std::path::PathBuf;

use super::{Boot, Duration, Proc, Processes, SampleFiles, Time, process::Identity};

// Bound procfs sampling even if a descendant has no ring operation of its
// own. A direct child's wait completion and deadline expiry also sample.
const INTERVAL: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, Default)]
pub(crate) struct Owned(Rc<RefCell<Sampler>>);

#[derive(Debug, Default)]
struct Sampler {
    roots: BTreeMap<Fd, Source>,
    members: BTreeMap<u32, Identity>,
    files: SampleFiles,
    first: Weak<Wait>,
    next: Option<Time>,
    #[cfg(test)]
    test_wait: Option<u64>,
}

#[derive(Debug)]
enum Source {
    Process(u32, Identity),
    Pressure(PathBuf),
}

#[derive(Debug)]
pub(super) struct Wait {
    owner: Owned,
    baseline: Processes,
    pressure: BTreeMap<Fd, (PathBuf, u64)>,
    boot: Option<Boot>,
    start: Time,
    threads: Cell<Option<Duration>>,
    stalled: Cell<Option<Duration>>,
    previous: RefCell<Weak<Wait>>,
    next: RefCell<Weak<Wait>>,
}

impl Owned {
    pub(crate) fn admit(&self, fd: Fd, pressure: Option<PathBuf>, launched: Option<Time>) {
        if !cfg!(target_os = "linux") {
            return;
        }
        let source = if let Some(path) = pressure.filter(|path| super::pressure(path).is_some()) {
            Source::Pressure(path)
        } else {
            let Some((pid, start)) = skein_shell::keeper::child_id(fd).ok().and_then(|pid| {
                let start = Proc::Live.start_of(pid)?;
                (skein_shell::keeper::child_id(fd).ok()? == pid).then_some((pid, start))
            }) else {
                return;
            };
            Source::Process(pid, Identity { start, launched })
        };
        self.0.borrow_mut().roots.insert(fd, source);
    }

    pub(crate) fn watches(&self, fd: Fd) -> bool {
        self.0.borrow().roots.contains_key(&fd)
    }

    pub(crate) fn forget(&self, fd: Fd) {
        let mut sampler = self.0.borrow_mut();
        if let Some(Source::Process(pid, _)) = sampler.roots.remove(&fd) {
            sampler.members.remove(&pid);
            if !sampler.roots.values().any(|source| matches!(source, Source::Process(..))) {
                sampler.members.clear();
                sampler.files = SampleFiles::default();
            }
        }
    }

    pub(super) fn arm(&self, boot: Option<Boot>, start: Time) -> Rc<Wait> {
        let mut sampler = self.0.borrow_mut();
        let (baseline, pressure) = sampler.read(&sampler.proc(), false, None);
        let wait = Rc::new(Wait {
            owner: self.clone(),
            baseline,
            pressure,
            boot,
            start,
            threads: Cell::new(None),
            stalled: Cell::new(None),
            previous: RefCell::new(Weak::new()),
            next: RefCell::new(sampler.first.clone()),
        });
        if let Some(previous_first) = sampler.first.upgrade() {
            *previous_first.previous.borrow_mut() = Rc::downgrade(&wait);
        }
        sampler.first = Rc::downgrade(&wait);
        wait
    }

    pub(crate) fn sample_due(&self, now: Time) {
        let mut sampler = self.0.borrow_mut();
        if !sampler.roots.is_empty() && sampler.next.is_none_or(|next| now >= next) {
            let proc = sampler.proc();
            sampler.sample(&proc);
            sampler.next = Some(now.saturating_add(INTERVAL));
        }
    }

    pub(crate) fn next_sample(&self) -> Option<Time> {
        let sampler = self.0.borrow();
        sampler.next.filter(|_| sampler.roots.values().any(|root| matches!(root, Source::Process(..))))
    }

    pub(crate) fn spawned(&self) -> BTreeSet<Fd> {
        self.0
            .borrow()
            .roots
            .iter()
            .filter_map(|(&fd, source)| match source {
                Source::Process(_, identity) if identity.launched.is_some() => Some(fd),
                Source::Process(..) | Source::Pressure(_) => None,
            })
            .collect()
    }

    pub(crate) fn sample(&self) {
        let mut sampler = self.0.borrow_mut();
        let proc = sampler.proc();
        sampler.sample(&proc);
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(crate) fn test_wait(&self, waited: Duration) {
        self.0.borrow_mut().test_wait = Some(waited.as_nanos());
    }
}

impl Sampler {
    #[cfg_attr(not(test), expect(clippy::unused_self, reason = "unit tests substitute child scheduler records"))]
    fn proc(&self) -> Proc {
        #[cfg(test)]
        if let Some(wait) = self.test_wait {
            return Proc::LiveWithWait(wait);
        }
        Proc::Live
    }

    fn read(
        &self,
        proc: &Proc,
        birth: bool,
        files: Option<&mut SampleFiles>,
    ) -> (Processes, BTreeMap<Fd, (PathBuf, u64)>) {
        let processes = self.roots.values().filter_map(|source| match source {
            Source::Process(pid, start) => Some((*pid, *start)),
            Source::Pressure(_) => None,
        });
        let threads = if processes.clone().next().is_none() {
            Processes::default()
        } else {
            Processes::sample(
                processes.chain(self.members.iter().map(|(&pid, &start)| (pid, start))),
                proc,
                birth,
                files,
            )
        };
        let pressure = self
            .roots
            .iter()
            .filter_map(|(&fd, source)| match source {
                Source::Pressure(path) => Some((fd, (path.clone(), super::pressure(path)?))),
                Source::Process(..) => None,
            })
            .collect();
        (threads, pressure)
    }

    fn sample(&mut self, proc: &Proc) {
        if self.roots.is_empty() {
            return;
        }
        let mut files = core::mem::take(&mut self.files);
        #[cfg(test)]
        let (end, pressure) = if self.test_wait.is_some() {
            self.read(proc, true, None)
        } else {
            self.read(proc, true, Some(&mut files))
        };
        #[cfg(not(test))]
        let (end, pressure) = self.read(proc, true, Some(&mut files));
        self.files = files;
        self.members.clone_from(end.members());
        let mut current = self.first.upgrade();
        while let Some(wait) = current {
            wait.observe(&end, &pressure);
            current = wait.next.borrow().upgrade();
        }
    }
}

impl Wait {
    fn observe(&self, end: &Processes, pressure: &BTreeMap<Fd, (PathBuf, u64)>) {
        self.threads.set(self.threads.get().max(self.baseline.waited_to(end, self.boot, Some(self.start))));
        for (fd, (path, now)) in pressure {
            if let Some((start_path, start)) = self.pressure.get(fd)
                && path == start_path
                && let Some(waited) = now.checked_sub(*start)
            {
                self.stalled.set(self.stalled.get().max(Some(Duration::from_nanos(waited))));
            }
        }
    }

    pub(super) fn waited(&self) -> (Option<Duration>, &'static str) {
        let sampler = self.owner.0.borrow();
        let (end, pressure) = sampler.read(&sampler.proc(), true, None);
        self.observe(&end, &pressure);
        let threads = self.threads.get();
        let pressure = self.stalled.get();
        if pressure > threads { (pressure, "cgroup") } else { (threads, "threads") }
    }
}

// Only deadlines own these allocations. Removing the sampler's weak links at
// drop also keeps accounting storage out of any other host's heap span.
impl Drop for Wait {
    fn drop(&mut self) {
        let previous = self.previous.get_mut();
        let next = self.next.get_mut();
        if let Some(wait) = previous.upgrade() {
            *wait.next.borrow_mut() = next.clone();
        } else {
            self.owner.0.borrow_mut().first = next.clone();
        }
        if let Some(wait) = next.upgrade() {
            *wait.previous.borrow_mut() = previous.clone();
        }
    }
}

#[cfg(test)]
#[cfg(target_os = "linux")]
mod tests {
    use super::{Duration, Fd, Identity, Owned, Proc, Source, Time};
    use crate::deadline::{Deadline, Expired};

    const UID: &str = "Uid: 1000 1000 1000 1000\n";
    const STAT: &str = "10 (child) S 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 1";
    const PATIENCE: Duration = Duration::from_nanos(100);
    const CHILD: Fd = Fd::new(10);

    fn deadline_after_reap(files: &Proc) -> Expired {
        let owner = Owned::default();
        let mut deadline = Deadline::at("test wait", PATIENCE, Time::ZERO);
        deadline.watch_owned(&owner);
        let mut sampler = owner.0.borrow_mut();
        sampler.roots.insert(CHILD, Source::Process(10, Identity { start: 1, launched: Some(Time::ZERO) }));
        sampler.sample(files);
        drop(sampler);
        owner.forget(CHILD);
        deadline.classify_at("test wait", PATIENCE, deadline.until(), None)
    }

    const STARVED: Proc = Proc::Text(&[
        ("/proc/self/status", UID),
        ("/proc/10/stat", STAT),
        ("/proc/10/status", UID),
        ("/proc/10/task/10/schedstat", "1 50 1"),
    ]);

    const IDLE: Proc = Proc::Text(&[
        ("/proc/self/status", UID),
        ("/proc/10/stat", STAT),
        ("/proc/10/status", UID),
        ("/proc/10/task/10/schedstat", "1 0 1"),
    ]);

    const UNREADABLE: Proc = Proc::Text(&[
        ("/proc/self/status", UID),
        ("/proc/10/stat", STAT),
        ("/proc/10/status", UID),
        ("/proc/10/task/10/children", ""),
    ]);

    #[test]
    fn an_owned_child_waiting_for_half_the_deadline_stays_starved_after_reap() {
        let Expired::Starved(starved) = deadline_after_reap(&STARVED) else {
            crate::fail("lost the reaped child's wait")
        };
        assert_eq!(starved.figures().tree_waited, Some(Duration::from_nanos(50)));
        assert_eq!(starved.figures().thread_waited, None);
    }

    #[test]
    fn an_idle_owned_child_does_not_starve_the_deadline() {
        let Expired::Failed(figures) = deadline_after_reap(&IDLE) else { crate::fail("idle is not starvation") };
        assert_eq!(figures.tree_waited, Some(Duration::ZERO));
    }

    #[test]
    fn unreadable_child_accounting_does_not_starve_the_deadline() {
        let Expired::Failed(figures) = deadline_after_reap(&UNREADABLE) else { crate::fail("no proof of starvation") };
        assert_eq!(figures.tree_waited, None);
    }
}
