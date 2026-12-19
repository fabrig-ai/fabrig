use alloc::boxed::Box;
use skein_lib::Lru;

/// Logins by forge and id.
pub type Users = Lru<(u16, u64), Box<[u8]>>;
