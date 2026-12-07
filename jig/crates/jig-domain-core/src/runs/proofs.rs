//! Live run proofs and their restoration bounds (`jig/docs/design/domain/engine/restart.md` and `jig/docs/design/domain/engine/executors.md`).
use crate::engine::{Peer, Request, host::Assemble};
use crate::{Core, CoreKey, Key, Output, RunProof, TerminalRecord, start};
use alloc::boxed::Box;
use jig_domain_tasks as tasks;
use skein_lib::{Queue, Token, length::len_u64};

pub(crate) fn tell_dropped(proof: &RunProof, out: &mut Queue<Output>) {
    out.push(Output::Port(Request::Now(Peer::Hosting(Assemble::ProofDropped {
        task: proof.task,
        attempt: proof.attempt,
    }))));
}

impl Core {
    /// The tool families of the charter named by the executor, at this decision.
    pub(crate) fn call_tools(&self, executor: tasks::Executor) -> tasks::Tools {
        match executor {
            tasks::Executor::Agent { charter } => match self.charter(charter) {
                Some(charter) => charter.policy.tools,
                None => tasks::Tools(0),
            },
            tasks::Executor::Procedure { .. } | tasks::Executor::Job { .. } | tasks::Executor::Person(_) => {
                tasks::Tools(0)
            }
        }
    }

    pub(crate) fn tell_restored_proofs(&self, out: &mut Queue<Output>) {
        for (&task, proof) in self.runs.claims() {
            let row = self.tasks.task(task).expect("linked proof has a live task");
            let executor = self.run_executor(row);
            let tools = match executor {
                tasks::Executor::Agent { .. } => self.charter_of(task).policy.tools,
                tasks::Executor::Job { .. } | tasks::Executor::Procedure { .. } | tasks::Executor::Person(_) => {
                    tasks::Tools(0)
                }
            };
            out.push(Output::Port(Request::Now(Peer::Hosting(Assemble::ProofRestored {
                task,
                attempt: proof.attempt,
                tools,
                project: row.project,
                requester: row.requester,
                executor,
                contract: row.contract.clone(),
            }))));
        }
    }

    /// Record the old binding if this amendment rebinds a task whose claim
    /// was restored from a layout that did not store that binding yet.
    pub(crate) fn inferred_run_charter(&self, task: u64) -> Option<(u64, u32)> {
        let row = self.tasks.task(task)?;
        let proof = self.runs.proof(task)?;
        if row.settings.run.is_some()
            && row.phase != tasks::Phase::Active(tasks::Active::Preparing)
            && proof.attempt == row.attempt
            && proof.charter.is_none()
            && let tasks::Executor::Agent { charter } = row.executor()
        {
            Some((task, charter))
        } else {
            None
        }
    }

    pub(crate) fn freeze_rebound_claim_charter(&mut self, task: u64, old: u32, out: &mut Queue<Output>) {
        if let Some(row) = self.tasks.task(task)
            && let tasks::Executor::Agent { charter } = row.executor()
            && charter != old
        {
            let proof = self.runs.proof_mut(task).expect("rebound live claim");
            proof.charter = Some(old);
            out.push(Output::Port(Request::Write(crate::Write::Save(crate::Record::Core(
                crate::CoreRecord::RunProof(proof.clone()),
            )))));
        }
    }

    /// Whether a live task still holds this exact fenced attempt.
    #[must_use]
    pub fn current_proof(&self, task: u64, attempt: u64) -> bool {
        self.runs.current_proof(task, attempt)
    }

    /// Retain the canonical terminal of an unpriced attempt before the task
    /// child makes its next lifecycle decision.
    pub fn remember_unpriced_terminal(&mut self, run: Token, attempt: Token, end: tasks::End) {
        self.start_runtime_input();
        if self.committed_terminal(run.raw(), attempt.raw()).is_some() {
            return;
        }
        let proof = self.runs.proof_mut(run.raw()).expect("current fleet terminal has pre-reserved proof");
        assert!(proof.attempt == attempt.raw(), "fleet terminal belongs to current proof");
        let cumulative = match proof.turn {
            Some(turn) => turn.cumulative,
            None => 0,
        };
        proof.terminal = Some(Box::new(TerminalRecord { task: run.raw(), attempt: attempt.raw(), cumulative, end }));
    }

    pub(crate) fn committed_terminal(&self, task: u64, attempt: u64) -> Option<TerminalRecord> {
        if self.tasks.task(task)?.last_answer() != Some(attempt) {
            return None;
        }
        let proof = self.runs.proof(task)?;
        if proof.attempt != attempt {
            return None;
        }
        proof.terminal.as_deref().cloned()
    }

    /// Restore one current claim only when it matches the live task's
    /// transient correlation. An ended row can never enter this live map.
    pub(crate) fn restore_proof(&mut self, proof: RunProof, result_bytes: u32) -> bool {
        self.start_input();
        {
            assert!(self.start_loading(), "proofs load before Link");
            let key = Key::Core(CoreKey::RunProof(proof.task));
            assert!(self.runs.proof(proof.task).is_none(), "duplicate {key:?}");
            if !self.start_room(
                start::LiveSet::RunProofs,
                key.clone(),
                self.runs.claims().len(),
                self.runs.claims().capacity(),
            ) {
                return false;
            }
            let mut bytes = len_u64(proof.outstanding.len());
            let mut limit = u64::from(self.config.run_inbox());
            if bytes <= limit {
                bytes = len_u64(proof.holding_offers.len());
                limit = u64::from(self.config.wait_limits().tasks.inbox_messages);
            }
            if bytes <= limit {
                bytes = len_u64(proof.accounts.len());
                limit = u64::from(tasks::MODELS);
            }
            if bytes <= limit {
                bytes = len_u64(proof.credentials.len());
                limit = u64::from(self.accounts.credential_limit());
            }
            if bytes <= limit
                && let Some(terminal) = &proof.terminal
            {
                bytes = tasks::terminal_bytes(&terminal.end).expect("allocated terminal has a representable measure");
                limit = u64::from(result_bytes).checked_mul(2).expect("result bound");
            }
            if bytes > limit {
                let _refused = self.start_refuse(start::Failure::LiveSet {
                    set: start::LiveSet::RunProofs,
                    key,
                    held: bytes,
                    limit,
                });
                return false;
            }
        }
        self.runs.load_proof(proof)
    }
}
