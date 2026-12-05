//! One in-flight document and a dirty mark per watch; client/domain/contract/watches.md, 1.
use crate::{Engine, Invalid, Rows, Up, reads::list};
use jig_client_domain::contract::{
    Call, Delivery, Inbox, InboxCursor, LiveCall, ObjectKey, Phase, PhaseClass, PhaseCounts, ProvisionalTurnName, Read,
    ReadValue, Requester, RunState, RunText, Subject, Tasks, Text, TurnName, WatchEnd, WatchEvent,
};
use skein_lib::{Time, Token, Wall};

#[derive(Debug)]
pub(crate) enum Run {
    Text(RunText),
    State(RunState),
}
#[derive(Debug)]
pub(crate) struct Watch {
    pub(crate) sign_in: u64,
    pub(crate) party: u64,
    subject: Subject,
    pub(crate) dirty: bool,
    pub(crate) in_flight: bool,
    pub(crate) heard: Time,
    pub(crate) ready: Time,
}
impl<A: crate::Application> Engine<A> {
    /// Admits one subject, then emits whole current values until one terminal.
    pub fn open(&mut self, now: Time, sign_in: u64, token: Token, subject: Subject) -> Result<(), Invalid> {
        if crate::codec::subject(&subject, &self.bounds).is_err() {
            return Err(Invalid::Payload);
        }
        if !self.watch_tokens.insert(token) {
            return Err(Invalid::Identity);
        }
        if !self.online(now) {
            self.queue(now, 0, Up::Ended { token, why: WatchEnd::Dropped });
            return Ok(());
        }
        let Some(party) = self.truth.sign_ins.get(&sign_in).copied() else {
            self.queue(now, 0, Up::Ended { token, why: WatchEnd::SignedOut });
            return Ok(());
        };
        let party_count = self.watches.values().filter(|watch| watch.party == party).count()
            + self.application_watches.values().filter(|watch| watch.party == party).count();
        let why = if (self.watches.len() + self.application_watches.len()) >= self.bounds.watches as usize
            || party_count >= self.bounds.watches_per_party as usize
        {
            Some(WatchEnd::Busy)
        } else {
            self.subject_end(party, &subject, false)
        };
        if let Some(why) = why {
            self.queue(now, self.next_commit - 1, Up::Ended { token, why });
            return Ok(());
        }
        self.watches.insert(
            token,
            Watch {
                sign_in,
                party,
                subject,
                dirty: true,
                in_flight: false,
                heard: now,
                ready: now.saturating_add(self.slow),
            },
        );
        self.queue(now, 0, Up::Watch { token, event: WatchEvent::Opened });
        Ok(())
    }
    /// Closes a live watch once; queued deliveries are replaced by its terminal.
    pub fn close(&mut self, now: Time, token: Token) {
        self.end_watch(now, token, WatchEnd::Closed, 0);
        self.end_application_watch(now, token, WatchEnd::Closed, 0);
    }
    /// The root took the previous delivery; a dirty current value may now be made.
    pub fn taken(&mut self, token: Token) {
        if let Some(watch) = self.application_watches.get_mut(&token) {
            watch.in_flight = false;
        }
        if let Some(watch) = self.watches.get_mut(&token) {
            watch.in_flight = false;
        }
    }
    /// Advances the same run watch with the client's turn name and absolute offset.
    pub fn continue_run(
        &mut self,
        token: Token,
        turn: Option<ProvisionalTurnName>,
        offset: u32,
    ) -> Result<(), Invalid> {
        let watch = self.watches.get_mut(&token).ok_or(Invalid::Identity)?;
        let Subject::Run { turn: current, offset: through, .. } = &mut watch.subject else {
            return Err(Invalid::Identity);
        };
        *current = turn;
        *through = offset;
        watch.in_flight = false;
        watch.dirty = true;
        Ok(())
    }
    pub(crate) fn end_watch(&mut self, now: Time, token: Token, why: WatchEnd, commit: u64) {
        if self.watches.remove(&token).is_some() {
            self.due.retain(|due| !matches!(due.up, Up::Watch { token: id, .. } if id == token));
            self.queue(now, commit, Up::Ended { token, why });
        }
    }
    pub(crate) fn prepare_watches(&mut self, now: Time) {
        // A delivery is made only at its durability barrier. No stale snapshot is
        // queued while a newer commit can supersede it.
        let durable = self.commits.last().map_or(0, |commit| commit.number);
        let tokens: Vec<_> = self.watches.keys().copied().collect();
        for token in tokens {
            let mut watch = self.watches.remove(&token).expect("selected watch exists");
            let end = if self.truth.sign_ins.get(&watch.sign_in) == Some(&watch.party) {
                self.subject_end(watch.party, &watch.subject, true)
            } else {
                Some(WatchEnd::SignedOut)
            };
            if let Some(why) = end {
                self.watches.insert(token, watch);
                self.end_watch(now, token, why, self.next_commit - 1);
                continue;
            }
            let provisional = matches!(watch.subject, Subject::Run { .. });
            if !watch.in_flight && watch.dirty && now >= watch.ready && (provisional || durable == self.next_commit - 1)
            {
                match self.delivery(watch.party, &watch.subject) {
                    Ok(Some(value)) => {
                        watch.in_flight = true;
                        watch.dirty = false;
                        watch.heard = now;
                        self.queue(
                            now,
                            if provisional { 0 } else { durable },
                            Up::Watch { token, event: WatchEvent::Delivered(value) },
                        );
                    }
                    Ok(None) => {
                        watch.dirty = false;
                    }
                    Err(why) => {
                        self.watches.insert(token, watch);
                        self.end_watch(now, token, why, self.next_commit - 1);
                        continue;
                    }
                }
            }
            if now >= watch.heard.saturating_add(self.bounds.heartbeat) {
                watch.heard = now;
                if !self
                    .due
                    .iter()
                    .any(|due| matches!(due.up,Up::Watch { token:id,event:WatchEvent::Alive } if id==token))
                {
                    self.queue(now, 0, Up::Watch { token, event: WatchEvent::Alive });
                }
            }
            self.watches.insert(token, watch);
        }
    }
    pub(crate) fn watch_due(&self) -> impl Iterator<Item = Time> + '_ {
        self.watches.values().map(|watch| {
            let heartbeat = watch.heard.saturating_add(self.bounds.heartbeat);
            if watch.dirty && !watch.in_flight {
                let barrier = if matches!(watch.subject, Subject::Run { .. }) {
                    watch.ready
                } else {
                    self.pending.last().map_or(watch.ready, |pending| pending.due)
                };
                heartbeat.min(barrier.max(watch.ready))
            } else {
                heartbeat
            }
        })
    }
    fn subject_end(&self, party: u64, subject: &Subject, admitted: bool) -> Option<WatchEnd> {
        let hidden = if admitted { WatchEnd::NotAllowed } else { WatchEnd::Unknown };
        let tasks: Vec<u64> = match subject {
            Subject::Task { task } | Subject::Tree { task, .. } | Subject::Run { task, .. } => vec![*task],
            Subject::Chips { tasks } => tasks.iter().copied().collect(),
            Subject::Tasks { query, .. } => {
                if matches!(query.requester, Some(Requester::Deployment { .. })) {
                    return Some(WatchEnd::Unknown);
                }
                return match query.project {
                    Some(project) => (!self.truth.visible(party, project)).then_some(hidden),
                    None => (query.requester != Some(Requester::Person(party))).then_some(hidden),
                };
            }
            Subject::Summary { project } => return (!self.truth.visible(party, *project)).then_some(hidden),
            Subject::Terminal { .. } | Subject::Accounts | Subject::Me => {
                return (!self.truth.frames.contains_key(&party)).then_some(hidden);
            }
            Subject::Inbox { .. } => return None,
            Subject::Settings => return (!self.read_visible(party, &Read::Settings)).then_some(hidden),
            Subject::Deployment => return (!self.read_visible(party, &Read::Deployment)).then_some(hidden),
        };
        for task in tasks {
            let Some(ReadValue::Task(doc)) = self.truth.objects.get(&ObjectKey::Task(task)) else {
                return Some(if admitted { WatchEnd::SubjectEnded } else { WatchEnd::Unknown });
            };
            if !self.truth.visible(party, doc.project) {
                return Some(hidden);
            }
            if doc.chip.phase.class() == PhaseClass::Ended {
                return Some(WatchEnd::SubjectEnded);
            }
        }
        None
    }
    #[expect(clippy::too_many_lines, reason = "each contract subject has a distinct whole document")]
    fn delivery(&mut self, party: u64, subject: &Subject) -> Result<Option<Delivery>, WatchEnd> {
        let mut value = match subject {
            Subject::Me => Delivery::Me(Box::new(self.truth.frames[&party].clone())),
            Subject::Task { task } => {
                let Some(ReadValue::Task(doc)) = self.truth.objects.get(&ObjectKey::Task(*task)) else {
                    return Err(WatchEnd::Unknown);
                };
                Delivery::Task(doc.clone())
            }
            Subject::Tree { task, window } => {
                let mut tree = self.truth.trees.get(task).cloned().ok_or(WatchEnd::Unknown)?;
                let nodes: Vec<_> = tree.rows.iter().cloned().collect();
                let count = nodes.len().min((*window).min(self.bounds.rows) as usize);
                for node in &nodes[count..] {
                    fold_tree(&mut tree.folded, node.parent, node.chip.phase);
                }
                tree.rows = list(&nodes[..count]);
                Delivery::Tree(Box::new(tree))
            }
            Subject::Chips { tasks } => {
                let mut chips = Vec::new();
                for task in tasks {
                    let Some(ReadValue::Task(doc)) = self.truth.objects.get(&ObjectKey::Task(*task)) else {
                        return Err(WatchEnd::Unknown);
                    };
                    chips.push(doc.chip.clone());
                }
                Delivery::Chips(list(&chips))
            }
            Subject::Inbox { window, .. } => {
                let mut entries = Vec::new();
                for group in [
                    jig_client_domain::contract::InboxReadGroup::Needs,
                    jig_client_domain::contract::InboxReadGroup::Updates,
                ] {
                    let read = Read::Inbox { group, project: None, kind: None, goal: None, after: None };
                    let Rows::Inbox(rows) = self.rows_for(party, &read) else {
                        unreachable!("inbox rows");
                    };
                    entries.extend(rows);
                }
                let count = entries.len().min((*window).min(self.bounds.rows) as usize);
                let frame = &self.truth.frames[&party];
                let rows = &entries[..count];
                Delivery::Inbox(Box::new(Inbox {
                    party,
                    needs: list(
                        &rows
                            .iter()
                            .filter(|row| {
                                jig_client_domain::contract::InboxReadGroup::of(row.group())
                                    == jig_client_domain::contract::InboxReadGroup::Needs
                            })
                            .cloned()
                            .collect::<Vec<_>>(),
                    ),
                    updates: list(
                        &rows
                            .iter()
                            .filter(|row| {
                                jig_client_domain::contract::InboxReadGroup::of(row.group())
                                    != jig_client_domain::contract::InboxReadGroup::Needs
                            })
                            .cloned()
                            .collect::<Vec<_>>(),
                    ),
                    cached_needs: frame.needs_total,
                    cached_updates: frame.updates,
                    results_seen: self.truth.results_seen.get(&party).copied().unwrap_or(0),
                    next: (count < entries.len())
                        .then(|| rows.last().map_or(InboxCursor::Number { number: 0 }, |row| row.cursor)),
                    updates_time_complete: true,
                    selection: self.truth.inbox_selection.get(&party).map(|selections| {
                        list(
                            &selections
                                .iter()
                                .filter(|selection| rows.iter().any(|row| row.cursor == selection.cursor))
                                .cloned()
                                .collect::<Vec<_>>(),
                        )
                    }),
                }))
            }
            Subject::Tasks { query, window } => {
                let rows = self.task_lines(party, query);
                let count = rows.len().min((*window).min(self.bounds.rows) as usize);
                Delivery::Tasks(Box::new(Tasks {
                    live_tail: None,
                    rows: list(&rows[..count]),
                    more: count < rows.len(),
                    ended_mark: 0,
                }))
            }
            Subject::Run { task, turn, offset } => {
                let Some(run) = self.runs.get(task) else {
                    return Ok(None);
                };
                let run = match run {
                    Run::State(value) => {
                        return crate::codec::delivery(&Delivery::RunState(Box::new(value.clone())), &self.bounds)
                            .map(Some)
                            .map_err(|_| WatchEnd::Busy);
                    }
                    Run::Text(value) => value,
                };
                let acknowledged =
                    if *turn == Some(run.turn) && (run.from..=run.through).contains(offset) { *offset } else { 0 };
                let from = acknowledged.max(run.from);
                let start = (from - run.from) as usize;
                let mut value = run.clone();
                value.from = from;
                value.cut = from > acknowledged;
                value.text = Text::new(run.text.bytes()[start..].to_vec().into_boxed_slice(), self.bounds.text)
                    .expect("retained run fits");
                Delivery::RunState(Box::new(RunState {
                    task: *task,
                    attempt: Some(value.attempt),
                    committed_turn: 0,
                    background: skein_lib::List::with_capacity(0),
                    writing: Some(value),
                    call: None,
                }))
            }
            Subject::Summary { .. } => Delivery::Summary(jig_client_domain::contract::ProjectSummary {
                names: list(&[]),
                queued: 0,
                idle: 0,
                waiting: 0,
                closing: 0,
                paused: 0,
                stuck: 0,
            }),
            Subject::Terminal { .. } => {
                Delivery::Terminal(Box::new(jig_client_domain::contract::Terminal { login: None }))
            }
            Subject::Accounts => Delivery::Accounts(Box::new(self.truth.accounts.get(&party).cloned().unwrap_or(
                jig_client_domain::contract::Accounts {
                    program_hosts: list(&[]),
                    accounts: list(&[]),
                    signing: list(&[]),
                    lendable: false,
                    lending: None,
                    lent_end: None,
                    last_end: None,
                    usable: false,
                    settled: true,
                    cut: false,
                    readiness: list(&[]),
                    readiness_cut: false,
                },
            ))),
            Subject::Settings => Delivery::Settings(Box::new(self.truth.settings.clone().ok_or(WatchEnd::Unknown)?)),
            Subject::Deployment => {
                Delivery::Deployment(Box::new(self.truth.deployment.clone().ok_or(WatchEnd::Unknown)?))
            }
        };
        loop {
            if let Ok(decoded) = crate::codec::delivery(&value, &self.bounds) {
                return Ok(Some(decoded));
            }
            match &mut value {
                Delivery::Inbox(doc) => {
                    let rows = if doc.updates.is_empty() { &mut doc.needs } else { &mut doc.updates };
                    let Some(last) = rows.iter().last().map(|row| row.cursor) else {
                        return Err(WatchEnd::Busy);
                    };
                    if !shorten(rows) {
                        return Err(WatchEnd::Busy);
                    }
                    doc.next = Some(last);
                }
                Delivery::Tasks(doc) => {
                    if !shorten(&mut doc.rows) {
                        return Err(WatchEnd::Busy);
                    }
                    doc.more = true;
                }
                Delivery::Tree(doc) => {
                    let nodes: Vec<_> = doc.rows.iter().cloned().collect();
                    let Some(last) = nodes.last() else {
                        return Err(WatchEnd::Busy);
                    };
                    fold_tree(&mut doc.folded, last.parent, last.chip.phase);
                    doc.rows = list(&nodes[..nodes.len() - 1]);
                }
                Delivery::Me(_)
                | Delivery::Task(_)
                | Delivery::Project(_)
                | Delivery::Proposal(_)
                | Delivery::Chips(_)
                | Delivery::Run(_)
                | Delivery::RunState(_)
                | Delivery::Settings(_)
                | Delivery::Deployment(_)
                | Delivery::Terminal(_)
                | Delivery::Summary(_)
                | Delivery::Accounts(_) => return Err(WatchEnd::Busy),
            }
        }
    }
    /// Appends provisional bytes to the current writing turn, retaining its bounded tail.
    /// A new name starts at zero; activity is the only carrier of committed turns.
    pub fn write(
        &mut self,
        now: Time,
        task: u64,
        turn: TurnName,
        began: Wall,
        bytes: &Text,
        call: Option<Call>,
    ) -> Result<(), Invalid> {
        self.write_live(now, task, turn, Some(began), bytes, call.map(LiveCall::Decoded))
    }
    /// Scripted first-retry adapter; real retry sources use `write_provisional`.
    pub fn write_live(
        &mut self,
        now: Time,
        task: u64,
        turn: TurnName,
        began: Option<Wall>,
        bytes: &Text,
        call: Option<LiveCall>,
    ) -> Result<(), Invalid> {
        self.write_provisional(
            now,
            task,
            ProvisionalTurnName { attempt: turn.attempt, number: turn.number, retry: 0 },
            began,
            bytes,
            call,
        )
    }
    /// Supplies the actual provisional name, available wall and whole call.
    pub fn write_provisional(
        &mut self,
        now: Time,
        task: u64,
        turn: ProvisionalTurnName,
        began: Option<Wall>,
        bytes: &Text,
        call: Option<LiveCall>,
    ) -> Result<(), Invalid> {
        if !self.online(now) {
            return Err(Invalid::Offline);
        }
        if !self.truth.objects.contains_key(&ObjectKey::Task(task)) {
            return Err(Invalid::Identity);
        }
        if let Some(Run::Text(held)) = self.runs.get(&task)
            && turn < held.turn
        {
            return Ok(());
        }
        let old = self.runs.get(&task).and_then(|run| match run {
            Run::Text(value) if value.turn == turn => Some(value),
            Run::Text(_) | Run::State(_) => None,
        });
        let mut text = old.map_or_else(Vec::new, |run| run.text.bytes().to_vec());
        let through = old
            .map_or(0, |run| run.through)
            .checked_add(u32::try_from(bytes.bytes().len()).map_err(|_| Invalid::Payload)?)
            .ok_or(Invalid::Payload)?;
        text.extend_from_slice(bytes.bytes());
        let kept = text.len().min(self.bounds.text as usize);
        let from = through - u32::try_from(kept).expect("text bound fits");
        let run = RunText {
            writing: None,
            attempt: turn.attempt,
            began,
            turn,
            from,
            through,
            text: Text::new(text[text.len() - kept..].to_vec().into_boxed_slice(), self.bounds.text)
                .expect("bounded tail"),
            cut: from != 0,
            call,
        };
        crate::codec::delivery(
            &Delivery::RunState(Box::new(RunState {
                task,
                attempt: Some(run.attempt),
                committed_turn: 0,
                background: skein_lib::List::with_capacity(0),
                writing: Some(run.clone()),
                call: None,
            })),
            &self.bounds,
        )?;
        self.runs.insert(task, Run::Text(run));
        for watch in self.watches.values_mut() {
            if matches!(watch.subject, Subject::Run { task:id, .. } if id == task) {
                if !watch.dirty {
                    watch.ready = now.saturating_add(self.slow);
                }
                watch.dirty = true;
            }
        }
        Ok(())
    }
    /// Supplies a whole current run document, including calls with no writing.
    /// Every optional fact and current-call clock comes from the caller.
    pub fn write_run_state(&mut self, now: Time, value: RunState) -> Result<(), Invalid> {
        if !self.online(now) {
            return Err(Invalid::Offline);
        }
        let Delivery::RunState(value) = crate::codec::delivery(&Delivery::RunState(Box::new(value)), &self.bounds)?
        else {
            unreachable!("encoded run state")
        };
        let value = *value;
        if !self.truth.objects.contains_key(&ObjectKey::Task(value.task)) {
            return Err(Invalid::Identity);
        }
        let task = value.task;
        self.runs.insert(task, Run::State(value));
        for watch in self.watches.values_mut() {
            if matches!(watch.subject, Subject::Run { task: id, .. } if id == task) {
                if !watch.dirty {
                    watch.ready = now.saturating_add(self.slow);
                }
                watch.dirty = true;
            }
        }
        Ok(())
    }
}
fn shorten<T: Clone>(rows: &mut skein_lib::List<T>) -> bool {
    let copy: Vec<_> = rows.iter().cloned().collect();
    if copy.is_empty() {
        return false;
    }
    *rows = list(&copy[..copy.len() - 1]);
    true
}
fn fold_tree(folds: &mut skein_lib::List<jig_client_domain::contract::TreeFold>, parent: u64, phase: Phase) {
    for at in 0..folds.len() {
        let row = folds.get_mut(at).expect("bounded fold");
        if row.parent == parent {
            crate::queries::count(&mut row.phases, phase);
            return;
        }
    }
    let mut phases = PhaseCounts::ZERO;
    crate::queries::count(&mut phases, phase);
    let mut rows: Vec<_> = folds.iter().cloned().collect();
    rows.push(jig_client_domain::contract::TreeFold { parent, phases, held_below: 0 });
    *folds = list(&rows);
}
