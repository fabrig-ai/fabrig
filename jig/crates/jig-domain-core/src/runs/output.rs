//! Judge output against the live claim; settle it with that claim's proof
//! (jig/docs/design/protocol/channel/output.md, 5).
use crate::engine::{Request, hosts::HostWork};
use crate::{Core, CoreRecord, Output, OutputProof, OutputRecord, Record, Write};
use jig_domain_link::{self as wire, OutputPart};
use skein_lib::{Queue, length::len_u64};

// A rejected first record settles its number without creating a process.
const BEFORE_FIRST: OutputProof = OutputProof { number: 0, process: 0, length: 0, ended: true };

impl Core {
    pub(crate) fn keep_output(&mut self, task: u64, attempt: u64, output: wire::Output) -> Queue<Output> {
        let mut out = Queue::uncapped();
        if !self.current_proof(task, attempt) {
            return out;
        }
        let proof = self.runs.proof_mut(task).expect("current output proof");
        let mut last = proof.output.unwrap_or(BEFORE_FIRST);
        let number = output.number;
        if number > last.number {
            if last.number.checked_add(1) != Some(number) {
                out.push(Output::Host(HostWork::OutputBusy { task, attempt, output: number }));
                return out;
            }
            last.number = number;
            if let Some(next) = follows(last, &output) {
                last = next;
                let record = OutputRecord { attempt, process: output.process, at: output.at, part: output.part };
                out.push(Output::Port(Request::Write(Write::Output { task, record })));
                self.watches.mark_task_output(task);
            }
            proof.output = Some(last);
            out.push(Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::RunProof(proof.clone()))))));
        }
        // Even a copy may name a decision that is still in the journal.
        out.push(Output::Host(HostWork::TaskOutputKept { task, attempt, output: number }));
        out
    }
}

fn follows(mut last: OutputProof, output: &wire::Output) -> Option<OutputProof> {
    let continues = !last.ended && last.process == output.process && last.length == output.at;
    match &output.part {
        OutputPart::Begin(_) if last.ended && last.process.checked_add(1) == Some(output.process) && output.at == 0 => {
            last.process = output.process;
            last.length = 0;
            last.ended = false;
        }
        OutputPart::Chunk(chunk) if continues => {
            let mut length = 0_u64;
            for run in &chunk.runs {
                if run.length == 0 {
                    return None;
                }
                length = length.checked_add(u64::from(run.length))?;
            }
            if length == 0 || length != len_u64(chunk.bytes.len()) {
                return None;
            }
            last.length = last.length.checked_add(length)?;
        }
        OutputPart::Gap(gap) if continues && gap.bytes != 0 => {
            last.length = last.length.checked_add(gap.bytes)?;
        }
        OutputPart::End(_) if continues => last.ended = true,
        OutputPart::Begin(_) | OutputPart::Chunk(_) | OutputPart::Gap(_) | OutputPart::End(_) => return None,
    }
    Some(last)
}
