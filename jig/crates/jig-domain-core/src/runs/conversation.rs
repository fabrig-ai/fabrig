//! Host handoffs and opaque settled answers (domain/engine/executors-transcripts.md, 1, and domain/engine/executors-tools.md, 1;
//! domain/hosts/README.md, 2). Protocol decoding and rendering remain with the root.

pub use jig_domain_core_vocabulary::runs::conversation::*;

use crate::{CallKey, CallPart, CallRecord, Core, Limits};
use alloc::boxed::Box;

impl Core {
    /// The root wraps this whole core decision, including settled host evidence.
    #[must_use]
    pub fn call_record(&self, key: CallKey) -> Option<CallRecord> {
        Some(CallRecord {
            key,
            part: self.call_parts.get(&key)?.clone(),
            settled: self.call_settled.get(&key).cloned(),
        })
    }
    /// Settled answers after the last committed turn, in their commit order.
    #[must_use]
    pub fn settled_calls(&self, task: u64, attempt: u64) -> Box<[Settled]> {
        let mut rows = skein_lib::List::with_capacity(self.call_settled.len());
        let mut after = 0;
        for _ in 0..self.call_settled.len() {
            let mut next: Option<(CallKey, &SettledCall)> = None;
            for (key, call) in &self.call_settled {
                if key.task == task
                    && key.attempt < attempt
                    && call.serial > after
                    && match next {
                        Some((_, old)) => call.serial < old.serial,
                        None => true,
                    }
                {
                    next = Some((*key, call));
                }
            }
            let Some((key, call)) = next else { break };
            after = call.serial;
            rows.push(Settled { key, call: call.clone() }).expect("settled keys bound their answers");
        }
        rows.into_boxed()
    }

    pub(crate) fn settled_parts(&self, settled: &[Settled]) -> Box<[(CallKey, CallPart)]> {
        let mut parts =
            skein_lib::List::with_capacity(u32::try_from(settled.len()).expect("settled calls fit the retained bound"));
        for Settled { key, .. } in settled {
            let part = self.call_parts.get(key).expect("settled call has a decision");
            parts.push((*key, part.clone())).expect("one part per settled call");
        }
        parts.into_boxed()
    }

    /// Decisions kept before the host's rendering of their answer reached the engine.
    pub(crate) fn unrendered_calls(&self, task: u64, attempt: u64) -> Box<[(CallKey, CallPart)]> {
        let mut rows = skein_lib::List::with_capacity(self.call_parts.len());
        for (key, part) in &self.call_parts {
            if key.task == task && key.attempt < attempt && !self.call_settled.contains_key(key) {
                rows.push((*key, part.clone())).expect("retained call bound");
            }
        }
        rows.into_boxed()
    }
}

/// Keep the first rendered bytes and return the row only if it changed.
pub(crate) fn settle(
    core: &mut Core,
    limits: &Limits,
    key: CallKey,
    mut call: SettledCall,
) -> Result<(SettledCall, Option<CallRecord>), Box<[u8]>> {
    if !call.valid(limits) || !core.call_parts.contains_key(&key) {
        return Err(call.tool);
    }
    if let Some(old) = core.call_settled.get(&key) {
        return Ok((old.clone(), None));
    }
    let Some(serial) = crate::fresh(&mut core.counters, crate::Family::Call) else {
        return Err(call.tool);
    };
    call.serial = serial;
    assert!(core.call_settled.insert(key, call.clone()).is_ok(), "settled calls fit their retained names");
    Ok((call, Some(core.call_record(key).expect("settled named call"))))
}
