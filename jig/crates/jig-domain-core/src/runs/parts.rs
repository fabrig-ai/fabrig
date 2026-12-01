//! Parts kept between turns (jig/docs/design/domain/engine/executors-transcripts.md, 1).
use crate::engine::Request;
use crate::engine::hosts::HostWork;
use crate::{Core, CoreKey, CoreRecord, Key, Output, PartRecord, Record, Write, start};
use skein_lib::Queue;

impl Core {
    pub(crate) fn restore_part(&mut self, record: PartRecord) -> bool {
        self.start_input();
        let key = record.key;
        assert!(self.start_loading(), "kept part {key:?} loads before Link");
        assert!(!self.calls.has_part(key), "kept part {key:?} loads only once");
        if !self.start_room(
            start::LiveSet::Parts,
            Key::Core(CoreKey::Part(key)),
            self.calls.parts().len(),
            self.calls.parts().capacity(),
        ) {
            return false;
        }
        self.calls.insert_part(record);
        true
    }

    pub(crate) fn keep_part(&mut self, record: PartRecord) -> Queue<Output> {
        let mut out = Queue::uncapped();
        let key = record.key;
        if !self.current_proof(key.task, key.attempt) {
            return out;
        }
        let proof = self.runs.proof(key.task).expect("current proof");
        if key.number <= proof.kept_part {
            out.push(Output::Host(HostWork::TaskPartKept { key }));
            return out;
        }
        if proof.kept_part.checked_add(1) != Some(key.number) {
            out.push(Output::Host(HostWork::PartBusy { key }));
            return out;
        }
        let committed = match proof.turn {
            Some(turn) => turn.turn,
            None => 0,
        };
        if record.turn > committed && !self.calls.has_part(key) {
            if self.calls.parts_full() {
                // A full room never stops the run: its task's parts go and this
                // one is acknowledged unkept, so a resume finds no answer for
                // the cut turn and plans it afresh (domain/engine/executors-transcripts.md, 1).
                self.calls.retire_parts(key.task, None, &mut out);
            } else {
                self.calls.insert_part(record.clone());
                out.push(Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Part(record))))));
            }
        }
        let proof = self.runs.proof_mut(key.task).expect("current part proof");
        if key.number > proof.kept_part {
            proof.kept_part = key.number;
            out.push(Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::RunProof(proof.clone()))))));
        }
        out.push(Output::Host(HostWork::TaskPartKept { key }));
        out
    }

    pub(crate) fn last_part(&self, task: u64, attempt: u64) -> u32 {
        let last = match self.runs.proof(task) {
            Some(proof) if proof.attempt == attempt => proof.kept_part,
            Some(_) | None => 0,
        };
        self.calls.last_kept_part(task, attempt, last)
    }
}
