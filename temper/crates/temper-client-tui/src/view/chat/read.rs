//! The terminal's conversation walk (temper/docs/design/client/tui/pages/chat.md, 1).
use super::{Entry, Piece, TranscriptEntry, Words, files, printed, run_end, shared};
use crate::{
    Tui,
    view::{pane::changes::summary, thinking},
    words::Word as TuiWord,
};
use alloc::boxed::Box;
use jig_client::{
    contract as c,
    thread::{Line, Words as WordState, window::Edge},
};
use skein_lib::{List, Wall, bytes::concat};
use skein_ui::{Key, phrases::Hole};
use temper_client_domain::{
    Domain,
    pages::{
        calls,
        chat::{Chat, Copy, Earlier, document},
        delegation,
    },
    views::{self, Part},
};
use temper_client_view_words::words::{
    Word,
    run_end::{Cut, parked_or_failed},
};

// Committed entries use the activity position and, within a turn, the block's place.
const ACTIVITY: u16 = 0;
const REQUEST: u16 = 1;
const SENDING: u16 = 2;
const SENT: u16 = 3;
const LIVE: u16 = 4;
const CALLING: u16 = 5;
const STARTED: u16 = 6;
const ENDED: u16 = 7;
const PROPOSAL: u16 = 8;
const REFUSED: u16 = 9;
const THINKING: u16 = 10;
const CHANGES: u16 = 11;
const FILE_SENT: u16 = 13;
const FILE_HANDED: u16 = 14;
const FILE_WITHOUT_REPLY: u16 = 15;

pub(super) fn handed_key(number: u64) -> Key {
    key(FILE_HANDED, number, 0)
}

fn key(kind: u16, a: u64, b: u64) -> Key {
    Key { owner: crate::look::OWNER, kind, a, b }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "display preferences and facts from the ordered transcript are independent"
)]
struct Reading<'a> {
    run: shared::Run<'a>,
    calls: List<Key>,
    entries: List<TranscriptEntry>,
    files: files::Runs,
    recent_changes: bool,
    whole: bool,
    show_thinking: bool,
    columns: u32,
    words: &'a Words,
    started: Option<Wall>,
    began: Option<(u64, Wall)>,
    last_end: Option<u32>,
    request: Reply,
    turn_replied: Option<bool>,
    offered: bool,
    shown_starts: List<u64>,
    shown_ends: List<u64>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reply {
    Unseen,
    Owed,
    Given,
}

impl Reading<'_> {
    fn push(&mut self, key: Key, entry: Entry) {
        self.entries
            .push(TranscriptEntry { key, entry, handed: Box::default() })
            .expect("conversation entries fit memory");
    }
    fn begin(&mut self, root: &Domain, chat: &Chat) {
        if chat.earlier() == Earlier::Start {
            if chat.talk().is_none()
                && let Some(task) = chat.task(root.client())
            {
                self.started = Some(task.made);
            }
            if chat.task_refusal(root.client()).is_none()
                && let Some((request, _whole)) = chat.request(root.client())
                && !request.is_empty()
            {
                self.person_spoke();
                self.push(key(REQUEST, chat.task, 0), Entry::Said(request.into()));
            }
        }
    }
    fn files_sent(&mut self, run: u64) {
        if let Some(files) = self.files.take_sent(run) {
            for file in files.into_boxed() {
                self.push(key(FILE_SENT, file.number, 0), Entry::Status(file.line));
            }
        }
    }
    fn flush(&mut self, current: Option<&c::CurrentCall>, status: shared::RunStatus) {
        if let Some(line) = self.run.line(current, status, self.whole, self.words.view()) {
            let live = key(CALLING, 0, 0);
            if self.whole {
                for (index, call) in line.calls.into_iter().enumerate() {
                    let index = u32::try_from(index).expect("call index fits");
                    let key = self.calls.get(index).copied().unwrap_or(live);
                    self.push(key, Entry::Call(call));
                }
            } else {
                self.push(self.calls.get(0).copied().unwrap_or(live), Entry::Run(line));
            }
        }
        self.calls.clear();
    }
    fn end_run(&mut self) {
        self.flush(None, shared::RunStatus::Ended);
    }
    fn live_run(&mut self, chat: &Chat, active: bool) {
        let current = if active { chat.current_call() } else { None };
        let status = if active && chat.writing_call().is_some() {
            shared::RunStatus::Writing
        } else {
            shared::RunStatus::running(active && (!self.run.is_empty() || current.is_some()))
        };
        self.flush(current, status);
    }
    /// Whether a delegate's start line stands for the call instead of the run.
    fn delegate_call(&mut self, root: &Domain, chat: &Chat, call: &c::Call, position: u64) -> bool {
        let mut tasks = List::uncapped();
        delegation::delegated(call, &mut tasks);
        delegation::started(call, &mut tasks);
        let mut known = false;
        for number in &tasks {
            let Some(task) = chat.delegation(root.client(), *number) else { continue };
            known = true;
            if self.shown_starts.as_slice().contains(number) {
                continue;
            }
            self.shown_starts.push(*number).expect("delegate starts fit memory");
            self.end_run();
            self.push(
                key(STARTED, position, *number),
                Entry::DelegateStarted {
                    tag: shared::tag_words(delegation::tag(task), None, shared::TagForm::Line, self.words.view()),
                    title: delegation::facts(task).title.into(),
                },
            );
        }
        known
    }
    /// A result outside a run fences it even before the delegate's document has ended.
    fn delegate_result(&mut self, task: &c::Task, fence_run: bool, position: u64) {
        let facts = delegation::facts(task);
        let show = facts.state != delegation::State::Running
            && facts.state != delegation::State::Held
            && !self.shown_ends.as_slice().contains(&facts.task);
        if show || fence_run {
            self.end_run();
        }
        if show {
            self.shown_ends.push(facts.task).expect("delegate ends fit memory");
            self.push(
                key(ENDED, position, facts.task),
                Entry::DelegateEnded {
                    tag: shared::tag_words(delegation::tag(task), None, shared::TagForm::Bare, self.words.view()),
                    title: facts.title.into(),
                    state: shared::delegation_line(task, self.words.view()).state,
                },
            );
        }
    }
    fn person_spoke(&mut self) {
        self.recent_changes = false;
        self.request = Reply::Owed;
        self.turn_replied = Some(false);
        self.offered = false;
    }
    fn last_end(&mut self) -> Option<&mut run_end::Line> {
        let slot = self.last_end?;
        let Some(TranscriptEntry { entry: Entry::RunEnd(line), .. }) = self.entries.get_mut(slot) else {
            unreachable!("the run end's entry stays at its place in the conversation")
        };
        Some(line)
    }
    fn ended(
        &mut self,
        chat: &Chat,
        line: &c::ActivityLine,
        attempt: u64,
        end: &c::RunEnd,
        bound: Option<c::RunBound>,
        cut: &List<c::Text>,
    ) {
        let at = line.at;
        let end_key = key(ACTIVITY, line.position, 0);
        self.end_run();
        self.files_sent(attempt);
        if self.files.ended(attempt, self.entries.len()) {
            self.push(key(FILE_WITHOUT_REPLY, attempt, 0), Entry::Handed);
        }
        if summary::read(chat, attempt).is_some() {
            self.push(key(CHANGES, line.position, attempt), Entry::Changes(attempt));
            self.recent_changes = true;
        }
        // Every end fences the words and beginning of the run before it.
        let began = if let Some((began_attempt, began)) = self.began.take()
            && began_attempt == attempt
        {
            Some(began)
        } else {
            None
        };
        let since = self.started.take().or(began);
        let turn_replied = self.turn_replied.replace(false);
        let replied = core::mem::replace(&mut self.offered, false) || turn_replied == Some(true);
        let silent = !replied && turn_replied == Some(false);
        let request = self.request;
        if replied {
            self.request = Reply::Given;
        }
        let line = if let Some(bound) = bound
            && parked_or_failed(end)
        {
            Some(run_end::Line::Bound(bound))
        } else {
            match end {
                c::RunEnd::Refused => {
                    if let Some(run_end::Line::Refused(streak)) = self.last_end() {
                        streak.refused(at);
                        return;
                    }
                    Some(run_end::Line::Refused(run_end::Refusal::new(began, at)))
                }
                c::RunEnd::Parked if silent && request == Reply::Owed => Some(run_end::Line::Parked(Cut::read(cut))),
                c::RunEnd::Parked if silent && request == Reply::Given => {
                    self.last_end = None;
                    return;
                }
                c::RunEnd::Parked | c::RunEnd::Finished => None,
                c::RunEnd::Cancelled => Some(run_end::Line::Cancelled),
                c::RunEnd::Suspended { .. } => {
                    Some(run_end::Line::Interrupted { reason: TuiWord::RunSuspended, trying: false })
                }
                c::RunEnd::Failed { class, .. } => {
                    let reason = if *class == c::HoldFailure::Lost { TuiWord::RunLost } else { TuiWord::RunFailed };
                    Some(run_end::Line::Interrupted { reason, trying: false })
                }
            }
        };
        self.last_end = None;
        if let Some(line) = line {
            self.last_end = Some(self.entries.len());
            self.push(end_key, Entry::RunEnd(line));
        } else if let Some(since) = since {
            self.push(end_key, Entry::Worked { since, at });
        }
    }
    fn activity(&mut self, root: &Domain, chat: &Chat, line: &c::ActivityLine) {
        if let c::Activity::RunEnded { attempt, end, bound, cut, .. } = &line.line {
            self.ended(chat, line, *attempt, end, *bound, cut);
            return;
        }
        if let c::Activity::RunBegan { attempt, .. } = line.line {
            self.files_sent(attempt);
            self.began = Some((attempt, line.at));
            if let Some(run_end::Line::Refused(streak)) = self.last_end() {
                streak.began(line.at);
            }
        } else if let c::Activity::Words { by: c::Requester::Person(_) | c::Requester::Deployment { .. }, .. } =
            line.line
        {
            self.started = Some(line.at);
            self.person_spoke();
        } else if let c::Activity::Turn { .. } = line.line {
            self.turn_replied = None;
        }
        if let Some(number) = delegation::heard(&line.line)
            && let Some(task) = chat.delegation(root.client(), number)
        {
            self.delegate_result(task, true, line.position);
        } else if let Some(entry) = owner(root, chat, &line.line, self.words, self.columns) {
            self.end_run();
            self.push(key(ACTIVITY, line.position, 0), entry);
        }
    }
}
fn at(line: &Line<'_>) -> Option<Wall> {
    match line {
        Line::Words { at, .. } => *at,
        Line::Turn { at, .. } | Line::Undecoded { at, .. } => Some(*at),
        Line::Activity { line } => Some(line.source.at),
        Line::Provisional { .. } => None,
    }
}
fn document_write(call: &c::Call) -> bool {
    if call.failed || !document::writes(call.tool.bytes()) {
        return false;
    }
    match &call.outcome {
        Some(outcome) => document::tool_write(call.tool.bytes(), outcome.bytes()).is_some(),
        None => false,
    }
}
fn card_call(chat: &Chat, call: &c::Call) -> bool {
    for card in &chat.cards {
        if call.objects.as_slice().contains(&card.object) {
            return true;
        }
    }
    false
}
struct TurnSite {
    name: c::TurnName,
    position: u64,
    at: Wall,
}

fn committed<'a>(
    root: &Domain,
    chat: &Chat,
    turn: &'a c::Turn,
    site: TurnSite,
    mut since: Option<Wall>,
    reading: &mut Reading<'a>,
) {
    let TurnSite { name, position, at } = site;
    reading.files_sent(name.attempt);
    if reading.show_thinking
        && let Some(summary) = thinking::summary(turn)
    {
        reading.end_run();
        reading.push(key(THINKING, position, 0), Entry::Thinking { summary: summary.into(), whole: reading.whole });
    }
    let document = if let Some(task) = chat.task(root.client()) {
        temper_client_domain::pages::chat_offers_draft(root, task)
    } else {
        false
    };
    // Conversational reads have already turned accepted finish words into assistant text.
    reading.turn_replied = if turn.cut { None } else { Some(false) };
    let mut next = 0_u64;
    for message in &turn.messages {
        for block in &message.blocks {
            let key = key(ACTIVITY, position, next);
            next = next.checked_add(1).expect("blocks fit the window");
            match block {
                c::Block::Text(text) => {
                    if message.speaker == c::Speaker::Assistant && !text.bytes().is_empty() {
                        reading.turn_replied = Some(true);
                        reading.end_run();
                        reading.files.reply(name.attempt, reading.entries.len());
                        reading.push(key, agent(text.bytes(), chat));
                    }
                }
                c::Block::Call(call) => {
                    if message.speaker != c::Speaker::Assistant {
                        continue;
                    }
                    if !reading.offered && run_end::delivered_offer(turn, call) {
                        reading.offered = true;
                    }
                    if !reading.delegate_call(root, chat, call, position) {
                        if (document && document_write(call)) || card_call(chat, call) {
                            reading.end_run();
                        } else {
                            let body = if reading.whole
                                && call.tool.bytes() == b"note"
                                && !call.failed
                                && let Some(talk) = chat.talk()
                            {
                                calls::status_note_body(call.input.bytes(), talk.project, talk.task)
                            } else {
                                None
                            };
                            reading.run.call_with_body(call, at, since.take(), body);
                            reading.calls.push(key).expect("call keys fit memory");
                        }
                    }
                }
                c::Block::Result { call, summary, .. } => {
                    let in_run = reading.run.has_call(*call);
                    if in_run {
                        reading.run.result(*call, summary);
                    }
                    let mut tasks = List::uncapped();
                    delegation::results(summary.bytes(), &mut tasks);
                    for number in &tasks {
                        if let Some(task) = chat.delegation(root.client(), *number) {
                            reading.delegate_result(task, !in_run, position);
                        }
                    }
                }
                c::Block::Thinking(_) | c::Block::Opaque { .. } => {}
            }
        }
    }
}
#[expect(
    clippy::disallowed_methods,
    reason = "the protocol validated committed UTF-8; the view splitter borrows it as str"
)]
fn agent(bytes: &[u8], chat: &Chat) -> Entry {
    let text = core::str::from_utf8(bytes).expect("committed text is UTF-8");
    let parts = views::parts(text);
    let mut viewed = false;
    for part in &parts {
        match part {
            Part::Text(_) => {}
            Part::View(_) | Part::Chat(_) => viewed = true,
        }
    }
    if !viewed {
        return Entry::Agent { words: bytes.into(), growing: false };
    }
    let mut pieces = List::with_capacity(parts.len());
    for part in parts.into_boxed() {
        let piece = match part {
            Part::Text(text) => Piece::Text(text.as_bytes().into()),
            Part::View(address) => Piece::View(printed::read(address, chat.view(address))),
            Part::Chat(prompt) => Piece::Chat((*prompt).into()),
        };
        pieces.push(piece).expect("one piece per text part");
    }
    Entry::Viewed(pieces.into_boxed())
}
fn cancelling_party(ending: &c::ChipEnding) -> Option<c::Requester> {
    match ending {
        c::ChipEnding::Cancelled { by, .. } => Some(*by),
        c::ChipEnding::Done(_) | c::ChipEnding::Failed(_) => None,
    }
}
fn closed_by_requester(root: &Domain, chat: &Chat) -> bool {
    let Some(task) = chat.task(root.client()) else { return false };
    let by = match &task.result {
        Some(c::TaskResult::Ending(ending)) => cancelling_party(ending),
        Some(c::TaskResult::Document(result)) => match &result.ending {
            c::Ending::Task(ending) => cancelling_party(ending),
            c::Ending::Cancelled { by: c::Actor::Party(party), .. } => Some(c::Requester::Person(*party)),
            c::Ending::Cancelled { by: c::Actor::Task(task), .. } => Some(c::Requester::Task(*task)),
            c::Ending::Cancelled { by: c::Actor::ProjectDeployment { project }, .. } => {
                Some(c::Requester::Deployment { project: *project })
            }
            c::Ending::Cancelled { by: c::Actor::Deployment, .. }
            | c::Ending::Failed { .. }
            | c::Ending::Withdrawn { .. }
            | c::Ending::Done
            | c::Ending::Deleted
            | c::Ending::Decided { .. } => None,
        },
        None => None,
    };
    by == Some(task.requester)
}
#[expect(clippy::manual_map, reason = "step code matches supplied project context without a closure")]
fn owner(root: &Domain, chat: &Chat, line: &c::Activity, words: &Words, columns: u32) -> Option<Entry> {
    match line {
        c::Activity::Words { by, words, .. } => Some(match by {
            c::Requester::Person(_) | c::Requester::Deployment { .. } => Entry::Said(words.bytes().into()),
            c::Requester::Task(task) => Entry::Delegate { task: *task, words: words.bytes().into() },
        }),
        c::Activity::Heard(word) | c::Activity::Notified { word, .. } => {
            let bytes = match word.kind {
                c::MessageKind::QuestionAnswered { question } => {
                    words.view().say(Word::QuestionAnswered, &[Hole::Number(question)])
                }
                c::MessageKind::Words
                | c::MessageKind::QuestionOwed
                | c::MessageKind::NothingAwaited
                | c::MessageKind::SettingsDecision { .. }
                | c::MessageKind::Escalation { .. }
                | c::MessageKind::Proposal { .. }
                | c::MessageKind::PersonStalled { .. }
                | c::MessageKind::ProposalDecision { .. }
                | c::MessageKind::QuestionEnded { .. }
                | c::MessageKind::EffectNotMade { .. }
                | c::MessageKind::Amendment { .. }
                | c::MessageKind::Question
                | c::MessageKind::Answer { .. }
                | c::MessageKind::Notice { .. }
                | c::MessageKind::Cadence { .. }
                | c::MessageKind::Timer { .. }
                | c::MessageKind::News { .. }
                | c::MessageKind::Result(_)
                | c::MessageKind::Met { .. } => word.words.bytes().into(),
            };
            Some(Entry::Said(bytes))
        }
        c::Activity::Decided { proposal, llm, .. } => {
            if let Some(choice) = llm {
                let project = match chat.task(root.client()) {
                    Some(task) => Some(task.project),
                    None => None,
                };
                if let Some(line) =
                    temper_client_view_parts::choice::decision::line(Some(root), project, choice, words.view())
                {
                    return Some(Entry::Status(line));
                }
            }
            if closed_by_requester(root, chat) {
                return None;
            }
            if let Some(proposal) = proposal {
                if proposal.made {
                    return None;
                }
                for card in &chat.cards {
                    let standing = match card.object {
                        c::ObjectKey::Proposal(key) => key.number == proposal.number,
                        c::ObjectKey::Task(_)
                        | c::ObjectKey::Escalation(_)
                        | c::ObjectKey::Words { .. }
                        | c::ObjectKey::Question { .. }
                        | c::ObjectKey::PersonTask(_)
                        | c::ObjectKey::Result(_)
                        | c::ObjectKey::Note { .. } => false,
                    };
                    if standing {
                        return None;
                    }
                }
            }
            Some(Entry::Agent { words: words.view().say(Word::DecisionMade, &[]), growing: false })
        }
        c::Activity::NowWritten { line, .. } => {
            let line =
                concat(&["↻ ".as_bytes(), &words.view().say(Word::NowWritten, &[]), calls::first_line(line.bytes())]);
            Some(Entry::Status(super::super::launchpad::cut(&line, skein_lib::usize_of(columns), words).0))
        }
        c::Activity::Stood { .. }
        | c::Activity::TalkOpened { .. }
        | c::Activity::TalkEnded { .. }
        | c::Activity::SessionEnded { .. }
        | c::Activity::Kept { .. } => {
            Some(Entry::Agent { words: words.view().say(Word::DependencyParked, &[]), growing: false })
        }
        c::Activity::Turn { .. } => {
            Some(Entry::Agent { words: words.view().say(Word::UnreadTurn, &[]), growing: false })
        }
        c::Activity::RunBegan { .. } | c::Activity::RunEnded { .. } | c::Activity::Milestone { .. } => None,
    }
}
/// A talk begins at its newest opening; pending words survive an unread task.
fn talk_lines(chat: &Chat) -> List<Line<'_>> {
    let lines = chat.thread.lines();
    let Some(talk) = chat.talk() else { return lines };
    let mut kept = List::with_capacity(lines.len());
    for line in lines.into_boxed() {
        if let Line::Words { .. } = line {
            kept.push(line).expect("pending words fit");
        } else if talk.open().is_some() {
            if let (Some(position), Some(from)) = (line.position(), talk.from())
                && position <= from
            {
                continue;
            }
            kept.push(line).expect("talk lines are a subset");
        }
    }
    kept
}
/// The last committed assistant text and whether it is in the newest turn.
/// Later words of the person, live text or an unread turn fence it.
pub(crate) fn last_reply(root: &Domain) -> Option<(c::TurnName, &[u8], bool)> {
    let chat = root.pages().chat()?;
    if chat.opening_history()
        || chat.thread.lines.edges.before != Edge::End
        || chat.thread.loaded < chat.thread.committed
    {
        return None;
    }
    let mut reply = None;
    let mut newest = None;
    for line in talk_lines(chat).into_boxed() {
        match line {
            Line::Turn { name, turn, .. } => {
                newest = Some(name);
                for message in &turn.messages {
                    for block in &message.blocks {
                        if let c::Block::Text(text) = block {
                            match message.speaker {
                                c::Speaker::Assistant => reply = Some((name, text.bytes())),
                                c::Speaker::Person if !text.bytes().is_empty() => reply = None,
                                c::Speaker::Person | c::Speaker::Tool | c::Speaker::System => {}
                            }
                        }
                    }
                }
            }
            Line::Words { .. } | Line::Undecoded { .. } => reply = None,
            Line::Provisional { text, .. } => {
                if !text.is_empty() {
                    reply = None;
                }
            }
            Line::Activity { line } => match &line.source.line {
                c::Activity::Words { .. } | c::Activity::Turn { .. } => reply = None,
                c::Activity::Heard(_)
                | c::Activity::Notified { .. }
                | c::Activity::Decided { .. }
                | c::Activity::NowWritten { .. }
                | c::Activity::Stood { .. }
                | c::Activity::TalkOpened { .. }
                | c::Activity::TalkEnded { .. }
                | c::Activity::SessionEnded { .. }
                | c::Activity::Kept { .. }
                | c::Activity::RunBegan { .. }
                | c::Activity::RunEnded { .. }
                | c::Activity::Milestone { .. } => {}
            },
        }
    }
    let (turn, text) = reply?;
    Some((turn, text, newest == Some(turn)))
}

pub(crate) fn proposal(card: &temper_client_domain::pages::inbox::Card) -> Option<Entry> {
    Some(Entry::Proposal(shared::proposal_title(card)?))
}

pub(super) fn copy_intro(root: &Domain, chat: &Chat, words: &Words) -> Option<Box<[u8]>> {
    let Copy::Held(copy) = chat.copy() else { return None };
    let repository = super::copy::repository(root, chat)?;
    let base = super::copy::base_label(copy);
    let separator = words.say(crate::words::Word::Separator, &[]);
    let mut parts: List<&[u8]> = List::uncapped();
    parts.push(b"A chat with its own copy of ").expect("first line fits memory");
    parts.push(&repository.name).expect("first line fits memory");
    if let Some(branch) = repository.branch.as_deref() {
        parts.push(b", from ").expect("first line fits memory");
        parts.push(branch).expect("first line fits memory");
    } else {
        parts.push(b",").expect("first line fits memory");
    }
    parts.push(b" at ").expect("first line fits memory");
    parts.push(&base).expect("first line fits memory");
    parts.push(b".").expect("first line fits memory");
    for (index, exit) in copy.exits.iter().enumerate() {
        parts.push(if index == 0 { b" When it's ready: " } else { &separator }).expect("exit headlines fit memory");
        parts.push(&exit.headline).expect("exit headlines fit memory");
    }
    Some(concat(parts.as_slice()))
}

pub(super) fn entries(
    root: &Domain,
    chat: &Chat,
    tui: &Tui,
    words: &Words,
    columns: u32,
    dropped: &[temper_client_protocol_wire::v1::HandedFileLine],
) -> (Box<[TranscriptEntry]>, bool) {
    let whole = tui.calls_shown();
    let active = shared::active(root, words.view());
    let status = run_end::Status::read(root, chat, active);
    let rows = root.client().domain_limits().rows;
    let mut reading = Reading {
        run: shared::Run::with_capacity(rows.saturating_mul(rows).saturating_mul(chat.thread.limits.lines)),
        calls: List::uncapped(),
        entries: List::uncapped(),
        files: files::Runs::read(chat, dropped, words),
        recent_changes: false,
        whole,
        show_thinking: tui.thinking_shown() || whole,
        columns,
        words,
        started: None,
        began: None,
        last_end: None,
        request: Reply::Unseen,
        turn_replied: Some(false),
        offered: false,
        shown_starts: List::uncapped(),
        shown_ends: List::uncapped(),
    };
    reading.begin(root, chat);
    let lines = talk_lines(chat);
    let mut before = None;
    for line in lines.into_boxed() {
        let since = before;
        if let Some(at) = at(&line) {
            before = Some(at);
        }
        match line {
            Line::Turn { name, turn, at, position } => {
                committed(root, chat, turn, TurnSite { name, position, at }, since, &mut reading);
            }
            Line::Words { words: bytes, state, request, .. } => {
                reading.person_spoke();
                reading.end_run();
                let key = match request {
                    Some(request) => key(SENDING, u64::from(request.asker.0), request.number),
                    None => match state {
                        WordState::Sent { message } | WordState::Read { message } => key(SENT, message, 0),
                        WordState::BeingSent => unreachable!("pending words name a request"),
                    },
                };
                reading.push(key, Entry::Said(bytes.into()));
            }
            Line::Provisional { name, text, .. } => {
                if !text.is_empty() {
                    reading.end_run();
                    reading.push(
                        key(LIVE, name.attempt, u64::from(name.number)),
                        Entry::Agent { words: text.into(), growing: true },
                    );
                }
            }
            Line::Activity { line } => reading.activity(root, chat, &line.source),
            Line::Undecoded { position, .. } => {
                reading.turn_replied = None;
                reading.end_run();
                reading.push(
                    key(ACTIVITY, position, 0),
                    Entry::Agent { words: words.view().say(Word::UnreadTurn, &[]), growing: false },
                );
            }
        }
    }
    if let Some(line) = reading.last_end() {
        line.current(status);
    }
    reading.files.attach(&mut reading.entries);
    if let Some(talk) = chat.talk()
        && talk.open().is_none()
    {
        return (reading.entries.into_boxed(), reading.recent_changes);
    }
    // Provisional words close the run before them, not a current call that follows them.
    reading.live_run(chat, active);
    if let Some(refused) = chat.run_refusal(root.client()) {
        reading.push(key(REFUSED, chat.task, 0), Entry::LiveRefusal(refused));
    }
    for card in &chat.cards {
        if let c::ObjectKey::Proposal(number) = card.object
            && let Some(entry) = proposal(card)
        {
            reading.push(key(PROPOSAL, number.number, 0), entry);
        }
    }
    (reading.entries.into_boxed(), reading.recent_changes)
}
