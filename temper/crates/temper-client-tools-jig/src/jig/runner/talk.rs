//! Bound a talk's committed reply by what its turns read (client/ctl/tools-acts.md, 1).
use crate::jig::{Limits, Printed, render};
use alloc::boxed::Box;
use jig_client::{contract as c, thread::Thread};
use skein_lib::Queue;

#[derive(Debug)]
pub struct Reply {
    message: u64,
    through: Option<u64>,
    /// None while seeking the words; otherwise the last activity position scanned.
    position: Option<u64>,
    next_message: Option<u64>,
    started: bool,
    pub(crate) met: bool,
    pub(crate) chunks: Queue<Box<[u8]>>,
    bytes: u64,
}
impl Reply {
    pub(crate) fn new(message: u64, through: Option<u64>, met: bool) -> Self {
        Self {
            message,
            through,
            position: None,
            next_message: None,
            started: false,
            met,
            chunks: Queue::uncapped(),
            bytes: 0,
        }
    }
    /// Seek back to the words, then read forward so each turn sees the words before it.
    pub(crate) fn page(
        &mut self,
        thread: &mut Thread,
        page: c::ActivityPage,
        limits: &Limits,
        parts: &dyn render::Parts,
    ) -> Result<Option<c::Read>, Printed> {
        let cut = page.cut;
        let previous = self.position;
        drop(thread.accept(page));
        if self.position.is_none() {
            for row in &thread.lines.rows {
                if let Some((message, _)) = row.word_message()
                    && message == self.message
                {
                    self.position = Some(row.source.position);
                    break;
                }
            }
        }
        let Some(position) = self.position else {
            if !cut && let Some(next) = thread.older() {
                return Ok(Some(next));
            }
            return Err(render::failure(b"talk words not found in activity", false, 1));
        };
        let next = self.forward(thread, position, limits, parts)?;
        if next.is_some() && self.position == previous {
            return Err(render::failure(b"activity page made no progress", false, 1));
        }
        Ok(next)
    }

    fn forward(
        &mut self,
        thread: &mut Thread,
        position: u64,
        limits: &Limits,
        parts: &dyn render::Parts,
    ) -> Result<Option<c::Read>, Printed> {
        let through = self.through.unwrap_or(u64::MAX);
        let mut done = position >= through;
        let mut first = None;
        let mut last = position;
        for row in thread.lines.rows.as_slice().iter().rev() {
            let at = row.source.position;
            if at <= position {
                continue;
            }
            if at > through {
                done = true;
                break;
            }
            self.position = Some(at);
            if let Some((message, _)) = row.word_message() {
                self.next_message = Some(self.next_message.unwrap_or(message).min(message));
            }
            if let Some(read) = row.read_position() {
                if let Some(next) = self.next_message
                    && read >= next
                {
                    done = true;
                    break;
                }
                self.started |= read >= self.message;
            }
            if self.started && row.committed_turn().is_some() {
                first = first.or(Some(at));
                last = at;
            }
        }
        if let Some(first) = first {
            let chunk = render::roles::reply_page(thread, first, last, limits, parts)?;
            self.bytes = self.bytes.saturating_add(skein_lib::len_u64(chunk.len()));
            if self.bytes > limits.result_bytes {
                return Err(render::failure(b"result limit", false, 1));
            }
            if !chunk.is_empty() {
                self.chunks.push(chunk);
            }
        }
        if done || self.position == Some(through) {
            return Ok(None);
        }
        Ok(thread.newer())
    }
}
