//! LF framing (skein/docs/design/net/mcp.md, 2).

use skein_lib::{List, Queue};

use crate::Line;

/// Frames lines and skips the rest of an oversized line.
#[derive(Debug)]
pub struct Splitter {
    pending: List<u8>,
    discarding: bool,
}

impl Splitter {
    #[must_use]
    pub fn new(line_bytes: u32) -> Self {
        assert!(line_bytes > 0, "the host gives a positive line bound");
        Self { pending: List::with_capacity(line_bytes), discarding: false }
    }

    pub fn split(&mut self, bytes: &[u8], out: &mut Queue<Line>) {
        for &byte in bytes {
            if byte == b'\n' {
                if !self.discarding {
                    let line = self.pending.to_boxed();
                    out.push(Line::Message(line));
                }
                self.pending.clear();
                self.discarding = false;
            } else if !self.discarding && self.pending.push(byte).is_err() {
                self.pending.clear();
                self.discarding = true;
                out.push(Line::Oversized);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn held(&self) -> u32 {
        self.pending.len()
    }
}
