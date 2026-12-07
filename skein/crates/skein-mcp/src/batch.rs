//! Ordered replies for 2025-03-26 batches (skein/docs/design/net/mcp.md, 7, 9 and 10).

use alloc::boxed::Box;

use skein_lib::{List, Map, Queue, Writer};

use crate::{CallId, Out};

#[derive(Clone, Copy, Debug)]
pub(super) struct Member {
    first_call: CallId,
    index: u32,
}

#[derive(Debug)]
pub(super) struct Batches {
    reading: Option<Batch>,
    waiting: Map<CallId, Batch>,
}

#[derive(Debug)]
struct Batch {
    first_call: Option<CallId>,
    remaining: u32,
    // Only members that produce a reply need a slot. A call reserves its
    // position up front; a cancelled call leaves that position empty.
    replies: List<Option<Box<[u8]>>>,
}

impl Batches {
    pub(super) fn new(calls: u32) -> Self {
        Self { reading: None, waiting: Map::with_capacity(calls) }
    }

    pub(super) fn begin(&mut self, count: u32) {
        assert!(self.reading.is_none(), "one batch is read at a time");
        self.reading = Some(Batch { first_call: None, remaining: 0, replies: List::with_capacity(count) });
    }

    pub(super) fn call(&mut self, call: CallId) -> Option<Member> {
        let batch = self.reading.as_mut()?;
        let first_call = *batch.first_call.get_or_insert(call);
        let index = batch.replies.len();
        batch.push(None);
        batch.remaining = batch.remaining.checked_add(1).expect("each pending call has a member slot");
        Some(Member { first_call, index })
    }

    pub(super) fn reply(&mut self, line: Box<[u8]>, out: &mut Queue<Out>) {
        if let Some(batch) = &mut self.reading {
            batch.push(Some(line));
        } else {
            out.push(Out::Write(line));
        }
    }

    pub(super) fn finish_reading(&mut self, out: &mut Queue<Out>) {
        let batch = self.reading.take().expect("only a batch finishes reading");
        if batch.remaining == 0 {
            batch.write(out);
        } else {
            let first_call = batch.first_call.expect("a waiting batch has started a call");
            let replaced = self.waiting.insert(first_call, batch).expect("each waiting batch holds an active call");
            assert!(replaced.is_none(), "each batch's first call has a fresh handle");
        }
    }

    pub(super) fn complete(&mut self, member: Member, reply: Option<Box<[u8]>>, out: &mut Queue<Out>) {
        if let Some(batch) = &mut self.reading
            && batch.first_call == Some(member.first_call)
        {
            batch.complete(member.index, reply);
            return; // A later member of this line can still contribute a reply.
        }
        let batch = self.waiting.get_mut(&member.first_call).expect("the active call keeps its batch waiting");
        batch.complete(member.index, reply);
        if batch.remaining == 0 {
            let done = self.waiting.remove(&member.first_call).expect("the completed batch was waiting");
            done.write(out);
        }
    }
}

impl Batch {
    fn push(&mut self, reply: Option<Box<[u8]>>) {
        self.replies.push(reply).expect("each admitted member uses at most one reply slot");
    }

    fn complete(&mut self, index: u32, reply: Option<Box<[u8]>>) {
        let slot = self.replies.get_mut(index).expect("the call reserved a reply slot");
        *slot = reply;
        self.remaining = self.remaining.checked_sub(1).expect("only a pending call completes");
    }

    fn write(self, out: &mut Queue<Out>) {
        let mut bytes = 0_usize;
        for line in self.replies.iter().flatten() {
            bytes = bytes.checked_add(line.len()).expect("member lines fit the batch bound");
        }
        if bytes == 0 {
            return;
        }
        // Each member's LF pays for a comma or the array's LF. Add brackets.
        let len = bytes.checked_add(2).expect("the batch bound includes brackets");
        let mut wire = Writer::new(len);
        wire.put(b"[").expect("room for the opening bracket");
        let mut first = true;
        for line in self.replies.iter().flatten() {
            if !first {
                wire.put(b",").expect("room for the separator");
            }
            first = false;
            let value = line.strip_suffix(b"\n").expect("each reply includes its LF");
            wire.put(value).expect("room for each member's reply");
        }
        wire.put(b"]\n").expect("room for the closing bracket and LF");
        let line = wire.finish();
        out.push(Out::Write(line));
    }
}
