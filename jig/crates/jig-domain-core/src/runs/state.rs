//! Live run and restart correlation held by the core (domain/engine/README.md, 3, and domain/engine/executors-transcripts.md, 1).

pub use jig_domain_core_vocabulary::runs::state::*;

use crate::{CallKey, Core, Output, RunChoice, RunProof, TurnRecord};
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{List, Map, Queue, Time, Token, Wall, length::len_u64};

use crate::{runs::transcript_text::TranscriptText, translate};

/// The core's decision before a due agent run is prepared or claimed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum RunAdmission {
    /// Current policy, funds, account and writes allow preparation.
    Allow(Box<crate::RunAllowance>),
    /// A current account, application credential or host wait.
    Wait(crate::RunWait),
    /// The task child must hold the run for the named reason.
    Hold(tasks::Hold),
}

/// Bounded recent opaque conversation while a due task's store pages are read.
/// Each retained turn counts its four-byte length beside its opaque body
/// (domain/engine/executors-transcripts.md, 1).
#[derive(Hash, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "independent load and resume facts for one saved window")]
pub struct Transcript {
    pub window: Option<(u64, u32)>,
    /// An upgrade closed the loaded window or crossed its claim.
    pub closed: bool,
    /// Activation found that this window ran on another endpoint.
    pub moved: bool,
    /// A loaded turn was past its store page room (domain/engine/executors-transcripts.md, 1).
    pub cut: bool,
    /// The preparation has received its final store page.
    pub loaded: bool,
    pub previous_attempt: u64,
    pub last: Option<(u64, u32)>,
    pub from: u64,
    pub bytes: u64,
    pub kept: u64,
    pub turns: Queue<Box<[u8]>>,
    pub texts: Queue<TranscriptText>,
    pub text_bytes: u64,
    pub text_kept: u64,
}

/// Proofs, restoration and retained run state (`jig/docs/design/domain/engine/state.md`, 2).
#[derive(Hash, Debug)]
pub struct Runs {
    proofs: Map<u64, RunProof>,
    /// A live claim's selections within its held charter version, until the run ends.
    prepared_models: Map<u64, super::llm::PreparedModels>,
    /// Durable proof kept aside until a replacement claim commits.
    replaced: Map<u64, RunProof>,
    /// Correlation while current proofs are restored.
    restoring_proofs: Map<u64, RestoringProof>,
    /// Restored claims not yet reported by a host.
    unreported_restored: Map<u64, u64>,
    transcripts: Map<u64, Transcript>,
    /// Retained dependency results held for preparation.
    dependency_results: Map<u64, Box<[RetainedResult]>>,
    /// Retained result positions waiting to be delivered.
    ending_positions: Map<u64, u64>,
}

impl Runs {
    pub(crate) fn new(tasks: u32) -> Self {
        Self {
            proofs: Map::with_capacity(tasks),
            prepared_models: Map::with_capacity(tasks),
            replaced: Map::with_capacity(tasks),
            restoring_proofs: Map::with_capacity(tasks),
            unreported_restored: Map::with_capacity(tasks),
            transcripts: Map::with_capacity(tasks),
            dependency_results: Map::with_capacity(tasks),
            ending_positions: Map::with_capacity(tasks),
        }
    }

    fn count_transcript_bytes(&self, mut bytes: u64, (resume_bytes, tail_bytes): (u32, u32)) -> u64 {
        for (_, transcript) in &self.transcripts {
            if transcript.loaded {
                bytes = bytes.checked_add(transcript.text_kept).expect("retained transcript text bytes fit u64");
                for body in &transcript.turns {
                    bytes = bytes.checked_add(len_u64(body.len())).expect("retained transcript body bytes fit u64");
                }
            } else {
                bytes = bytes
                    .checked_add(u64::from(resume_bytes))
                    .expect("transcript resume allowances fit u64")
                    .checked_add(u64::from(tail_bytes))
                    .expect("transcript allowances fit u64");
            }
        }
        bytes
    }

    /// Load the saved window for resume, or its tail when closed.
    pub(crate) fn window_from(&self, task: u64) -> Option<(u64, u32)> {
        let window = self.proofs.get(&task)?.window?;
        Some((window.attempt, window.turn))
    }

    /// Only unusable window history closes a window (jig/docs/design/domain/engine/executors-transcripts.md, 1).
    pub(crate) fn close_window(&mut self, task: u64) {
        if let Some(proof) = self.proofs.get_mut(&task)
            && let Some(window) = &mut proof.window
        {
            window.closed = true;
        }
    }

    /// A completed load includes the window the core asked the store to read.
    #[must_use]
    pub fn transcript_readable(&self, task: u64) -> bool {
        let transcript = self.transcripts.get(&task).expect("prepared transcript state");
        transcript.window.is_none() || transcript.last.is_some()
    }

    /// Whether the current window exceeded the deployment's resume bound.
    #[must_use]
    pub(crate) fn transcript_oversized(&self, task: u64, resume_bytes: u32) -> bool {
        let transcript = self.transcripts.get(&task).expect("prepared transcript state");
        transcript.cut || transcript.bytes > u64::from(resume_bytes)
    }

    fn begin_transcript(
        &mut self,
        task: u64,
        previous_attempt: u64,
        window: Option<(u64, u32)>,
        (resume_bytes, tail_bytes): (u32, u32),
    ) {
        let closed = match self.proofs.get(&task) {
            Some(proof) => {
                proof.crossed
                    || match proof.window {
                        Some(window) => window.closed,
                        None => false,
                    }
            }
            None => false,
        };
        let from = match self.proofs.get(&task) {
            Some(proof) => proof.conversation,
            None => 1,
        };
        assert!(
            self.transcripts
                .insert(
                    task,
                    Transcript {
                        window,
                        closed,
                        moved: false,
                        cut: false,
                        loaded: false,
                        previous_attempt,
                        last: None,
                        from,
                        bytes: 0,
                        kept: 0,
                        texts: Queue::with_capacity(tail_bytes),
                        text_bytes: 0,
                        text_kept: 0,
                        turns: Queue::with_capacity(resume_bytes.checked_div(4).expect("nonzero length size")),
                    },
                )
                .is_ok(),
            "one transcript preparation per live task"
        );
    }

    fn append_loaded_transcript(
        &mut self,
        task: u64,
        turn: TurnRecord,
        text: Option<Box<[u8]>>,
        (length, cut, standing): (u64, bool, bool),
        (resume_bytes, tail_bytes): (u32, u32),
    ) -> bool {
        let transcript = self.transcripts.get_mut(&task).expect("load belongs to prepared task");
        if turn.task != task || turn.attempt > transcript.previous_attempt || turn.attempt == 0 || turn.turn == 0 {
            return false;
        }
        if let Some(previous) = transcript.last
            && (turn.attempt, turn.turn) <= previous
        {
            return false;
        }
        let Some(start) = transcript.window else { return false };
        if (turn.attempt, turn.turn) < start
            || (transcript.last.is_none() && ((turn.attempt, turn.turn) != start || !turn.opens_window))
        {
            return false;
        }
        let Some(framed) = length.checked_add(4) else { return false };
        let Some(total) = transcript.bytes.checked_add(framed) else { return false };
        transcript.bytes = total;
        transcript.cut |= cut;
        transcript.last = Some((turn.attempt, turn.turn));
        // A standing retry carries only the attempt it retries (domain/tasks/standing.md, 5.4).
        if !standing || turn.attempt == transcript.previous_attempt {
            transcript.append_text(text, tail_bytes);
        }
        if transcript.closed || transcript.cut {
            return true;
        }
        let bound = u64::from(resume_bytes);
        if bound < 4 {
            return true;
        }
        let body_bound = bound.checked_sub(4).expect("room for one length");
        let body = if length > body_bound {
            let start = turn
                .transcript
                .len()
                .checked_sub(usize::try_from(body_bound).expect("u32 bound fits usize"))
                .expect("oversize turn has tail");
            Box::<[u8]>::from(turn.transcript.get(start..).expect("tail starts inside stored turn"))
        } else {
            turn.transcript
        };
        let body_len = len_u64(body.len()).checked_add(4).expect("bounded framed turn");
        for _ in 0..transcript.turns.len() {
            if transcript.kept.checked_add(body_len).expect("two bounded tails") <= bound {
                break;
            }
            let old = transcript.turns.pop().expect("overfull transcript has an older turn");
            transcript.kept = transcript
                .kept
                .checked_sub(len_u64(old.len()).checked_add(4).expect("bounded old frame"))
                .expect("old turn was counted");
        }
        transcript.turns.push(body);
        transcript.kept = transcript.kept.checked_add(body_len).expect("bounded transcript tail");
        true
    }

    /// The current durable claim for this task, if any.
    #[must_use]
    pub fn proof(&self, task: u64) -> Option<&RunProof> {
        self.proofs.get(&task)
    }

    pub(crate) fn current_proof(&self, task: u64, attempt: u64) -> bool {
        match self.proof(task) {
            Some(proof) => proof.attempt == attempt,
            None => false,
        }
    }

    pub(crate) fn proof_mut(&mut self, task: u64) -> Option<&mut RunProof> {
        self.proofs.get_mut(&task)
    }

    pub(crate) const fn claims(&self) -> &Map<u64, RunProof> {
        &self.proofs
    }

    pub(crate) fn claim_room(&self, task: u64) -> bool {
        self.proofs.contains_key(&task) || self.proofs.len() < self.proofs.capacity()
    }

    pub(crate) fn claim(&mut self, task: u64, proof: RunProof) {
        if let Some(previous) = self.proofs.insert(task, proof).expect("claim proof room reserved") {
            assert!(self.replaced.insert(task, previous) == Ok(None), "one pending replacement per task");
        }
    }

    pub(super) fn keep_prepared_models(&mut self, task: u64, models: super::llm::PreparedModels) {
        assert!(self.prepared_models.insert(task, models).is_ok(), "one prepared selection per live task");
    }

    pub(super) fn prepared_models(&self, task: u64) -> Option<&super::llm::PreparedModels> {
        self.prepared_models.get(&task)
    }

    pub(crate) fn forget_prepared_models(&mut self, task: u64) {
        drop(self.prepared_models.remove(&task));
    }

    pub(crate) fn take_proof(&mut self, task: u64) -> Option<RunProof> {
        self.proofs.remove(&task)
    }

    pub(crate) fn take_replaced(&mut self, task: u64) -> Option<RunProof> {
        self.replaced.remove(&task)
    }

    /// Whether there are claims that still have to replace the preceding proof.
    #[must_use]
    pub fn replacements_pending(&self) -> bool {
        !self.replaced.is_empty()
    }

    /// Put back the durable proof after the rejected claim was dropped.
    pub(crate) fn reinstate_proof(&mut self, task: u64) {
        if let Some(proof) = self.take_replaced(task) {
            self.proofs.insert(task, proof).expect("replacement releases proof room");
        }
    }

    /// Install a proof in an already admitted slot, without staging a claim.
    pub(crate) fn load_proof(&mut self, proof: RunProof) -> bool {
        self.proofs.insert(proof.task, proof).is_ok()
    }

    /// Seed a claim for a test that cannot give it through an engine port.
    #[doc(hidden)]
    pub fn seed_proof(&mut self, task: u64, proof: RunProof) {
        assert!(self.proofs.insert(task, proof).is_ok(), "fixture claim fits its room");
    }

    /// Reset the claim table for a fixture with its own capacity.
    #[doc(hidden)]
    pub fn reset_proofs_for_test(&mut self, room: u32) {
        self.proofs = Map::with_capacity(room);
    }

    pub(crate) fn remember_restoring(&mut self, task: u64, proof: RestoringProof) -> bool {
        self.restoring_proofs.insert(task, proof).is_ok()
    }

    pub(crate) const fn restoring(&self) -> &Map<u64, RestoringProof> {
        &self.restoring_proofs
    }

    pub(crate) fn finish_restoring(&mut self) {
        self.restoring_proofs = Map::with_capacity(self.restoring_proofs.capacity());
    }

    pub(crate) fn await_restored_report(&mut self, task: u64, attempt: u64) {
        assert!(self.unreported_restored.insert(task, attempt) == Ok(None), "one restored claim per task");
    }

    pub(crate) const fn awaiting_reports(&self) -> &Map<u64, u64> {
        &self.unreported_restored
    }

    pub(crate) fn restored_unreported(&self, task: u64) -> Option<u64> {
        self.unreported_restored.get(&task).copied()
    }

    pub(crate) fn take_restored_report(&mut self, task: u64) -> Option<u64> {
        self.unreported_restored.remove(&task)
    }

    pub(crate) fn correlating_restore(&self, task: u64) -> bool {
        self.restoring_proofs.contains_key(&task) || self.unreported_restored.contains_key(&task)
    }

    /// The retained window for a preparation.
    #[must_use]
    pub fn transcript(&self, task: u64) -> Option<&Transcript> {
        self.transcripts.get(&task)
    }

    /// Lend the preparation's one retained window.
    #[must_use]
    pub fn transcript_mut(&mut self, task: u64) -> Option<&mut Transcript> {
        self.transcripts.get_mut(&task)
    }

    pub(crate) fn take_transcript(&mut self, task: u64) -> Option<Transcript> {
        self.transcripts.remove(&task)
    }

    pub(crate) fn results(&self, task: u64) -> Option<&[RetainedResult]> {
        Some(self.dependency_results.get(&task)?.as_ref())
    }

    pub(crate) fn retain_results(&mut self, task: u64, results: Box<[RetainedResult]>) {
        assert!(self.dependency_results.insert(task, results).is_ok(), "live task results room");
    }

    pub(crate) fn discard_results(&mut self, task: u64) {
        drop(self.dependency_results.remove(&task));
    }

    pub(crate) fn remember_ending_position(&mut self, task: u64, position: u64) {
        assert!(self.ending_positions.insert(task, position) == Ok(None), "one ending position");
    }

    pub(crate) fn ending_position(&self, task: u64) -> Option<u64> {
        self.ending_positions.get(&task).copied()
    }

    pub(crate) fn take_ending_position(&mut self, task: u64) -> Option<u64> {
        self.ending_positions.remove(&task)
    }

    pub(crate) fn quiescent(&self) -> bool {
        self.dependency_results.is_empty()
            && self.ending_positions.is_empty()
            && self.replaced.is_empty()
            && self.transcripts.is_empty()
            && self.restoring_proofs.is_empty()
            && self.unreported_restored.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn replacement_pending(&self, task: u64) -> bool {
        self.replaced.contains_key(&task)
    }

    #[cfg(test)]
    pub(crate) fn results_empty(&self) -> bool {
        self.dependency_results.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn transcripts_empty(&self) -> bool {
        self.transcripts.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn seed_transcript(&mut self, task: u64, transcript: Transcript) {
        assert!(self.transcripts.insert(task, transcript).is_ok(), "fixture transcript fits its room");
    }
}

impl Core {
    /// Bytes held for hosts and in kept parts, plus what preparations hold or
    /// are about to hold, for a composing root's byte budget (skein's `programming-model.md`,
    /// 6.1): each preparation counts at its resume allowance from its start
    /// until its load is in, then at the turn bodies and text it keeps.
    #[must_use]
    pub fn transcript_bytes(&self) -> u64 {
        let bytes = self
            .hosting
            .transcript_bytes()
            .checked_add(self.fleet.transcript_bytes())
            .expect("host and fleet bytes fit u64");
        let bytes = self.calls.count_kept_bytes(bytes);
        self.runs.count_transcript_bytes(
            bytes,
            (self.settings.configured().resume_bytes, self.settings.configured().tail_bytes),
        )
    }

    pub(crate) fn run_credentials(&self, task: u64) -> &[u32] {
        if let Some(credentials) = self.preparation.credentials(task) {
            return credentials;
        }
        match self.runs.proof(task) {
            Some(proof) => &proof.credentials,
            None => &[],
        }
    }
    pub(crate) fn credentials_ready(&self, task: u64, now: Time) -> bool {
        for number in self.run_credentials(task) {
            if !self.accounts.credential_usable(*number, now) {
                return false;
            }
        }
        true
    }
    pub(crate) fn run_credentials_check(&self, task: u64, now: Time) -> Box<[bool]> {
        let credentials = self.run_credentials(task);
        let count = u32::try_from(credentials.len()).expect("bounded credentials");
        let mut usable = List::with_capacity(count.min(self.accounts.credential_limit()));
        for number in credentials {
            usable.push(self.accounts.credential_usable(*number, now)).expect("credential bound");
        }
        usable.into_boxed()
    }
    /// Decide a run against current policy, funds, account usability and
    /// connector-translated workspace writes.
    #[must_use]
    pub fn run_admission(&self, task: &tasks::RunContext, wall: Wall, writes: Box<[authority::Write]>) -> RunAdmission {
        let number = task.task;
        let Some(row) = self.tasks.task(number) else { return RunAdmission::Wait(crate::RunWait::Host) };
        if let tasks::Executor::Person(_) = row.executor() {
            return RunAdmission::Wait(crate::RunWait::Host);
        }
        let Some(numbers) = self.tasks.claim_numbers(number) else {
            return RunAdmission::Hold(tasks::Hold::Budget);
        };
        let choice = self.run_choice(number);
        let reserve = match &choice {
            Ok(choice) => reserve_floor(&choice.policy).unwrap_or(u64::MAX),
            Err(_) => self.run_reserve(number),
        };
        let Some(mut ask) = self.run_ask(row, numbers, reserve, (self.decision.now(), wall), writes) else {
            return RunAdmission::Hold(tasks::Hold::Effects);
        };
        if let Ok(choice) = &choice {
            set_run_accounts(&mut ask, choice);
        }
        let mut findings = Queue::uncapped();
        match authority::check_run(&self.authority, &ask, &mut findings) {
            authority::RunAnswer::Allow { spend, accounts } => {
                let mut choice = choice.expect("authority requires a usable main binding");
                choice.accounts = accounts;
                RunAdmission::Allow(Box::new(crate::RunAllowance { choice, spend }))
            }
            authority::RunAnswer::Wait | authority::RunAnswer::Propose | authority::RunAnswer::Refuse => denied(
                &mut findings,
                match choice {
                    Err(wait) => wait,
                    Ok(_) => crate::RunWait::Credential,
                },
            ),
        }
    }

    /// Build the authority ask using the balance available to the claim.
    fn run_ask(
        &self,
        row: &tasks::TaskRecord,
        numbers: tasks::Numbers,
        reserve: u64,
        (now, wall): (Time, Wall),
        writes: Box<[authority::Write]>,
    ) -> Option<authority::RunAsk> {
        let limits = self.authority.limits();
        let count = u32::try_from(writes.len()).ok()?;
        if count > limits.writes {
            return None;
        }
        let mut current = List::with_capacity(count);
        for mut write in writes {
            write.effect = crate::effects::resources::effect(self, row.project, write.effect);
            current.push(write).expect("checked write bound");
        }
        let numbers = translate::authority_numbers(numbers);
        let mut authority = translate::run_authority(&row.authority, limits, count != 0)?;
        authority.budget.deadline = self.tasks.deadline(row.number, wall);
        let budget =
            authority::run_spend(self.authority.rules(), self.counters.deployment.budgets, &authority, numbers);
        Some(authority::RunAsk {
            project: row.project,
            authority,
            numbers,
            budget,
            reserve,
            wall,
            main_provider: 0,
            accounts: Box::new([]),
            credentials: self.run_credentials_check(row.number, now),
            writes: current.into_boxed(),
        })
    }

    /// Whether a due agent's admission for no writes is anything but a wait
    /// (domain/engine/executors.md, 1), asking the cheaper checks first.
    pub(crate) fn agent_ready(&self, task: u64, needs_load: bool, now: Time, wall: Wall) -> bool {
        let Some(row) = self.tasks.task(task) else { return false };
        // A budget hold is ready to be applied even without an account.
        let Some(numbers) = self.tasks.claim_numbers(task) else { return true };
        let policy = self.chosen_policy(task);
        let reserve = reserve_floor(&policy).unwrap_or(u64::MAX);
        let Some(mut ask) = self.run_ask(row, numbers, reserve, (now, wall), Box::new([])) else { return true };
        let mut findings = Queue::uncapped();
        match authority::check_run(&self.authority, &ask, &mut findings) {
            authority::RunAnswer::Allow { .. } => unreachable!("no accounts cannot allow a run"),
            authority::RunAnswer::Wait | authority::RunAnswer::Propose | authority::RunAnswer::Refuse => {}
        }
        // Every finding but Account holds under any choice.
        match denied(&mut findings, crate::RunWait::Host) {
            RunAdmission::Hold(_) => return true,
            RunAdmission::Wait(_) => {}
            RunAdmission::Allow(_) => unreachable!("denied admission cannot allow a run"),
        }
        // A choice binds at most one account per provider and fits authority's
        // checked account limit, so it cannot add an oversized hold here.
        if ask.credentials.contains(&false)
            || (needs_load && !self.loads.room(self.config.wait_limits()))
            || !self.window_room(task, self.config.wait_limits())
        {
            return false;
        }
        let Ok(choice) = self.run_choice_for_policy(task, Some(policy), (now, wall)) else { return false };
        set_run_accounts(&mut ask, &choice);
        match authority::check_run(&self.authority, &ask, &mut findings) {
            authority::RunAnswer::Allow { .. } => true,
            authority::RunAnswer::Wait | authority::RunAnswer::Propose | authority::RunAnswer::Refuse => {
                match denied(&mut findings, crate::RunWait::Credential) {
                    RunAdmission::Hold(_) | RunAdmission::Allow(_) => true,
                    RunAdmission::Wait(_) => false,
                }
            }
        }
    }

    pub(crate) fn window_room(&self, task: u64, limits: &crate::Limits) -> bool {
        self.runs.window_from(task).is_none() || self.loads.room(limits)
    }

    /// Put back the durable evidence when a pending claim cannot commit.
    pub(crate) fn restore_replaced_proof(&mut self, task: u64, out: &mut Queue<Output>) {
        if let Some(proof) = self.runs.take_proof(task) {
            super::proofs::tell_dropped(&proof, out);
        }
        self.runs.reinstate_proof(task);
    }

    /// An invalidated preparation drops its window token as well as its accumulated turns.
    pub(crate) fn discard_transcript(&mut self, task: u64) {
        if let Some(transcript) = self.runs.take_transcript(task)
            && transcript.window.is_some()
            && !transcript.loaded
        {
            self.loads.cancel_window(task);
        }
    }

    /// Begin a bounded transcript load for a due task's previous attempt.
    pub fn begin_transcript(&mut self, task: u64, previous_attempt: u64, window: Option<(u64, u32)>) {
        self.start_input();
        self.runs.begin_transcript(
            task,
            previous_attempt,
            window,
            (self.settings.configured().resume_bytes, self.settings.configured().tail_bytes),
        );
    }

    /// Admit one restored turn in store order, retaining only the bounded
    /// tail while still counting the full current window for resume policy.
    /// Text is UTF-8 supplied by the host protocol; `None` keeps an unreadable marker.
    #[must_use]
    pub fn append_transcript(&mut self, task: u64, turn: TurnRecord, text: Option<Box<[u8]>>) -> bool {
        let length = len_u64(turn.transcript.len());
        self.append_loaded_transcript(task, turn, text, length, false)
    }

    /// Admit a window turn's fields and length without its body, retaining its
    /// fixed text in the tail and preventing resume (domain/engine/executors-transcripts.md, 1).
    #[must_use]
    pub fn append_cut_transcript(&mut self, task: u64, turn: TurnRecord, bytes: u64) -> bool {
        self.append_loaded_transcript(task, turn, Some(Box::from(crate::CUT_TURN_TEXT)), bytes, true)
    }

    fn append_loaded_transcript(
        &mut self,
        task: u64,
        turn: TurnRecord,
        text: Option<Box<[u8]>>,
        length: u64,
        cut: bool,
    ) -> bool {
        self.start_input();
        let standing = match self.tasks.task(task) {
            Some(row) => row.flags.ended_by == tasks::EndedBy::Standing,
            None => false,
        };
        self.runs.append_loaded_transcript(
            task,
            turn,
            text,
            (length, cut, standing),
            (self.settings.configured().resume_bytes, self.settings.configured().tail_bytes),
        )
    }

    /// Whether the current window exceeded the deployment's resume bound.
    #[must_use]
    pub fn transcript_oversized(&self, task: u64) -> bool {
        self.runs.transcript_oversized(task, self.settings.configured().resume_bytes)
    }

    /// Select whole prior turns only while their cumulative bytes fit the
    /// deployment's resume bound. A longer window starts fresh.
    #[must_use]
    pub fn resumed_turns(&self, transcript: Transcript) -> Box<[Box<[u8]>]> {
        let mut turns = List::with_capacity(transcript.turns.len());
        if !transcript.closed
            && !transcript.cut
            && transcript.bytes <= u64::from(self.settings.configured().resume_bytes)
        {
            let mut kept = transcript.turns;
            for _ in 0..kept.len() {
                turns.push(kept.pop().expect("counted transcript turn")).expect("bounded transcript turns");
            }
        }
        turns.into_boxed()
    }
}

#[derive(Hash, Debug)]
pub struct RestoringProof {
    pub attempt: u64,
    pub turn: u32,
    pub run_spent: u64,
    pub last_answer: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RoutedCall {
    Escalation { key: CallKey, task: u64, revision: u64, passed_up: bool },
    Propose { key: CallKey, proposal: u64 },
    Decide { key: CallKey, proposal: u64 },
    Withdraw { key: CallKey, proposal: u64, moved: Option<(u64, people::Moved)> },
    Accepting { key: CallKey, proposer: u64, proposal: u64, message: u64 },
    Message(CallKey),
    MarkRead(CallKey),
    RecordNote { key: CallKey, name: u64, revision: u32, change: jig_domain_notes::LineChange },
    Introduce(CallKey),
    Subscribe { key: CallKey, subscription: u64, topic: Option<(u16, u64)> },
    Unsubscribe { key: CallKey, subscription: u64, topic: Option<(u16, u64)>, timer: bool },
    Control { key: CallKey, target: u64, revised: bool },
}

#[derive(Hash, Debug)]
pub struct RetainedResult {
    pub task: u64,
    pub kind: tasks::ResultKind,
    pub words: Box<[u8]>,
}

#[derive(Hash, Debug)]
pub struct PendingRelay {
    pub brings_news: bool,
    pub previous: Option<u64>,
    pub message: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PersonProposalRoute {
    Deciding {
        request: Token,
        proposer: u64,
        proposal: u64,
        by: u64,
        moved: Option<people::Moved>,
        given: Option<people::Given>,
    },
    Accepting {
        request: Token,
        person: u64,
        proposer: u64,
        proposal: u64,
        message: u64,
        given: Option<people::Given>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PersonTaskRoute {
    Conclude(u64),
    Leave(u64),
    Compound { project: u32, operations: u32, first_message: u64 },
    PoolSet { project: u32, person: u64 },
    Take(u64),
    HandBack(u64),
    Answer(u64),
    Cancel(u64),
    Stop(u64),
    Release(u64),
    Lift(u64),
    Amended { task: u64, released: bool },
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum GoalRoute {
    Offering { proposal: u64, to: u32, stubs: Box<[tasks::Stub]> },
    Withdrawing { proposer: u64, proposal: u64, moved: Option<people::Moved> },
    Accepting { proposer: u64, proposal: u64, by: u64 },
    Deciding { proposer: u64, proposal: u64, by: u64 },
}

impl Core {
    /// The spend a run of `task` reserves: its reserve turns and one completion more of its LLM
    /// choice's main model (domain/authority-budgets.md, 1, and domain/authority-checks.md, 1.3).
    pub(crate) fn run_reserve(&self, task: u64) -> u64 {
        // No spend holds a reserve beyond the numbers' range, so no run of it starts.
        reserve_floor(&self.chosen_policy(task)).unwrap_or(u64::MAX)
    }
}

fn set_run_accounts(ask: &mut authority::RunAsk, choice: &RunChoice) {
    let count = u32::try_from(choice.accounts.len()).expect("bounded accounts");
    let mut accounts = List::with_capacity(count);
    for binding in &choice.accounts {
        accounts
            .push(authority::AccountCheck { binding: *binding, usable: true, host_eligible: true })
            .expect("provider bound");
    }
    ask.main_provider = choice.accounts.first().expect("choice includes main provider").provider;
    ask.accounts = accounts.into_boxed();
}

/// Map admission findings with the run's deadline, funding and resource precedence.
pub(crate) fn denied(findings: &mut Queue<authority::Finding>, wait: crate::RunWait) -> RunAdmission {
    let mut account = false;
    let mut hold = None;
    for _ in 0..findings.len() {
        match findings.pop().expect("authority finding count") {
            authority::Finding::Account => account = true,
            authority::Finding::Deadline => hold = Some(tasks::Hold::Deadline),
            authority::Finding::RunBudget
            | authority::Finding::RunCap
            | authority::Finding::Arithmetic
            | authority::Finding::Spend { .. }
            | authority::Finding::Price { .. } => {
                if hold != Some(tasks::Hold::Deadline) {
                    hold = Some(tasks::Hold::Budget);
                }
            }
            authority::Finding::ResourceUnavailable => {
                if hold.is_none() || hold == Some(tasks::Hold::Effects) || hold == Some(tasks::Hold::ResourceAccess) {
                    hold = Some(tasks::Hold::ResourceUnavailable);
                }
            }
            authority::Finding::ResourceAccess => {
                if hold.is_none() || hold == Some(tasks::Hold::Effects) {
                    hold = Some(tasks::Hold::ResourceAccess);
                }
            }
            authority::Finding::Oversized
            | authority::Finding::UnknownProject
            | authority::Finding::UnknownRole
            | authority::Finding::Authority { .. }
            | authority::Finding::Executor { .. }
            | authority::Finding::Tasks { .. }
            | authority::Finding::Writer
            | authority::Finding::Tool
            | authority::Finding::Grant { .. }
            | authority::Finding::Reference
            | authority::Finding::Scope { .. }
            | authority::Finding::Required { .. }
            | authority::Finding::Failed { .. }
            | authority::Finding::Unguarded { .. }
            | authority::Finding::Unpermitted
            | authority::Finding::Undecidable
            | authority::Finding::PeriodSpend => {
                if hold.is_none() {
                    hold = Some(tasks::Hold::Effects);
                }
            }
        }
    }
    match hold {
        Some(why) => RunAdmission::Hold(why),
        None if account => RunAdmission::Wait(wait),
        None => RunAdmission::Hold(tasks::Hold::Effects),
    }
}
