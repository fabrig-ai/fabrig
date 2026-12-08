//! Bounded, non-secret handoff record. Paths are Unix bytes, not UTF-8.
use std::{net::SocketAddr, os::unix::ffi::OsStrExt, path::Path};

use skein_lib::bytes;

use super::{Reason, source::Choice};

pub(super) const MOST: usize = 8192;
const MAGIC: &[u8] = b"box-connect-1\0";

pub(super) enum Record<'a> {
    Eligible { data: &'a Path, deployment: [u8; 16], address: SocketAddr, choice: Choice<'a> },
    Ineligible(Reason),
}

impl<'a> Record<'a> {
    pub(super) fn encode(self) -> Option<Box<[u8]>> {
        let (data, deployment, address, choice) = match self {
            Self::Eligible { data, deployment, address, choice } => (data, deployment, address, choice),
            Self::Ineligible(reason) => return Some(bytes::concat(&[MAGIC, &[reason.tag()]])),
        };
        let data = path_bytes(data)?;
        if !valid_address(address) {
            return None;
        }
        let address = address.to_string();
        let id;
        let (tag, source) = match choice {
            Choice::Data => (0, b"".as_slice()),
            Choice::Runtime(runtime) => (1, path_bytes(runtime)?),
            Choice::Fallback(value) => {
                id = value.to_be_bytes();
                (2, id.as_slice())
            }
        };
        let parts = [MAGIC, b"\x00", &deployment, address.as_bytes(), b"\0", data, b"\0", &[tag], source];
        if parts.iter().try_fold(0usize, |len, part| len.checked_add(part.len()))? > MOST {
            return None;
        }
        Some(bytes::concat(&parts))
    }

    pub(super) fn read(bytes: &'a [u8]) -> Option<Self> {
        if bytes.len() > MOST {
            return None;
        }
        let (tag, rest) = bytes.strip_prefix(MAGIC)?.split_first()?;
        if *tag != 0 {
            return rest.is_empty().then_some(Self::Ineligible(Reason::from_tag(*tag)?));
        }
        let (deployment, rest) = rest.split_first_chunk::<16>()?;
        let (address, rest) = field(rest)?;
        let address = std::str::from_utf8(address).ok()?.parse().ok().filter(|address| valid_address(*address))?;
        let (data, rest) = field(rest)?;
        let data = crate::path(data);
        path_bytes(data)?;
        let (tag, rest) = rest.split_first()?;
        let choice = match tag {
            0 if rest.is_empty() => Choice::Data,
            1 => {
                let runtime = crate::path(rest);
                path_bytes(runtime)?;
                Choice::Runtime(runtime)
            }
            2 => Choice::Fallback(u128::from_be_bytes(rest.try_into().ok()?)),
            _ => return None,
        };
        Some(Self::Eligible { data, deployment: *deployment, address, choice })
    }
}

impl Reason {
    const fn tag(self) -> u8 {
        match self {
            Self::PublicOrigin => 1,
            Self::NonLoopback => 2,
            Self::LocalSignInDisabled => 3,
        }
    }

    const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::PublicOrigin),
            2 => Some(Self::NonLoopback),
            3 => Some(Self::LocalSignInDisabled),
            _ => None,
        }
    }
}

fn path_bytes(path: &Path) -> Option<&[u8]> {
    let bytes = path.as_os_str().as_bytes();
    (path.is_absolute() && !bytes.contains(&0)).then_some(bytes)
}

fn valid_address(address: SocketAddr) -> bool {
    address.ip().is_loopback()
        && address.port() != 0
        && match address {
            SocketAddr::V4(_) => true,
            SocketAddr::V6(address) => address.scope_id() == 0 && address.flowinfo() == 0,
        }
}

fn field(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let at = bytes.iter().position(|byte| *byte == 0)?;
    Some((bytes.get(..at)?, bytes.get(at + 1..)?))
}
