//! One-time states for the callbacks `Manifest` and `Install` start (forge/setup/github.md, 1.7).
use alloc::boxed::Box;
use skein_forge_setup::plan::{Failure, Stage, Why};
use skein_lib::{Duration, Queue, Time, bytes::hex_digit};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Purpose {
    Convert,
    Accept,
}
impl Purpose {
    fn name(self) -> &'static [u8] {
        match self {
            Self::Convert => b"convert",
            Self::Accept => b"accept",
        }
    }
}
#[derive(Debug)]
struct Entry {
    state: Box<[u8]>,
    forge: u16,
    purpose: Purpose,
    birth: Time,
    expiry: Time,
}
#[derive(Debug)]
pub(crate) struct States {
    entries: Queue<Entry>,
}
impl States {
    pub(crate) fn new(capacity: u32) -> Self {
        assert!(capacity > 0, "host limits admit a nonzero state table");
        Self { entries: Queue::with_capacity(capacity) }
    }
    /// Issues the bytes as lowercase hex, bound to forge and purpose; expired entries go first,
    /// then the oldest if full. A collision refuses without evicting.
    pub(crate) fn issue(
        &mut self,
        forge: u16,
        purpose: Purpose,
        random: &[u8; 16],
        now: Time,
        life: Duration,
        subject: &[u8],
    ) -> Result<Box<[u8]>, Failure> {
        self.prune(now);
        let failure = Failure { forge, step: Stage::State, subject: subject.into(), why: Why::Unexpected };
        let Some(expiry) = now.checked_add(life) else {
            return Err(failure);
        };
        let mut text = [0_u8; 32];
        for ([high, low], byte) in text.as_chunks_mut::<2>().0.iter_mut().zip(random) {
            *high = hex_digit(byte.wrapping_shr(4));
            *low = hex_digit(*byte);
        }
        for entry in &self.entries {
            if entry.state.as_ref() == text {
                return Err(failure);
            }
        }
        if self.entries.room() == 0 {
            let _oldest = self.entries.pop().expect("a full nonzero table");
        }
        self.entries.push(Entry { state: text.into(), forge, purpose, birth: now, expiry });
        Ok(text.into())
    }
    /// Takes a live binding of this forge and purpose once; any other state is unknown.
    pub(crate) fn take(&mut self, forge: u16, purpose: Purpose, state: &[u8], now: Time) -> Result<(), Failure> {
        self.prune(now);
        let mut taken = false;
        for _ in 0..self.entries.len() {
            let entry = self.entries.pop().expect("bounded traversal");
            let same = skein_lib::sha256::equal(&entry.state, state);
            if entry.forge == forge && entry.purpose == purpose && same && entry.birth <= now {
                taken = true;
            } else {
                self.entries.push(entry);
            }
        }
        if taken {
            Ok(())
        } else {
            Err(Failure { forge, step: Stage::State, subject: purpose.name().into(), why: Why::Unknown })
        }
    }
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }
    pub(crate) fn remove(&mut self, forge: u16) {
        for _ in 0..self.entries.len() {
            let entry = self.entries.pop().expect("bounded traversal");
            if entry.forge != forge {
                self.entries.push(entry);
            }
        }
    }
    fn prune(&mut self, now: Time) {
        for _ in 0..self.entries.len() {
            let entry = self.entries.pop().expect("bounded traversal");
            if now < entry.expiry {
                self.entries.push(entry);
            }
        }
    }
}
