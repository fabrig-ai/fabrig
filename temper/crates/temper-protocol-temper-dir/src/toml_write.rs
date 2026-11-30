//! TOML basic strings for repository files (temper/docs/design/protocol/areas-file.md, 5).
use skein_lib::{Overflow, Writer, bytes};

pub(crate) fn assignment(out: &mut Writer, key: &[u8]) -> Result<(), Overflow> {
    out.put(key)?;
    out.put(b" = ")
}

pub(crate) fn field(out: &mut Writer, key: &[u8], text: &[u8]) -> Result<(), Overflow> {
    assignment(out, key)?;
    quoted(out, text)?;
    out.put(b"\n")
}

pub(crate) fn quoted(out: &mut Writer, text: &[u8]) -> Result<(), Overflow> {
    out.put(b"\"")?;
    for &byte in text {
        match byte {
            b'"' => out.put(b"\\\"")?,
            b'\\' => out.put(b"\\\\")?,
            b'\n' => out.put(b"\\n")?,
            b'\r' => out.put(b"\\r")?,
            b'\t' => out.put(b"\\t")?,
            0..=31 | 127 => {
                out.put(&[b'\\', b'u', b'0', b'0', bytes::hex_digit(byte >> 4), bytes::hex_digit(byte & 15)])?;
            }
            _ => out.put(&[byte])?,
        }
    }
    out.put(b"\"")
}
