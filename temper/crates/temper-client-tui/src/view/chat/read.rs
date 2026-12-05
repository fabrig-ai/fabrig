//! The terminal's conversation walk (temper/docs/design/client/tui/pages/chat.md, 1).
use super::{Entry, Piece, Words, printed, run_end, shared};
use crate::{
    view::{
        thinking,
        waiting::{Form, tag_words},
    },
    words::Word as TuiWord,
};
use alloc::boxed::Box;
use jig_client::{
    contract as c,
    thread::{Line, window::Edge},
};
use skein_lib::{List, Wall, bytes::concat};
use skein_ui::phrases::Hole;
use temper_client_domain::{
    Domain,
    pages::{
        chat::{Chat, Copy, document},
        delegation,
    },
    views::{self, Part},
};
use temper_client_view_words::words::{
    Word,
    run_end::{Cut, parked_or_failed},
};

struct Reading<'a> {
    run: shared::Run<'a>,
    entries: List<Entry>,
    whole: bool,
    show_thinking: bool,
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
    fn push(&mut self, entry: Entry) {
        self.entries.push(entry).expect("conversation entries fit memory");
    }
    fn flush(&mut self, current: Option<&c::CurrentCall>, running: bool) {
        if let Some(line) = self.run.line(current, running, self.whole, self.words.view()) {
            if self.whole {
                for call in line.calls {
                    self.push(Entry::Call(call));
                }
            } else {
                self.push(Entry::Run(line));
            }
        }
    }
    fn end_run(&mut self) {
        self.flush(None, false);
    }
    /// Whether a delegate's start line stands for the call instead of the run.
    fn delegate_call(&mut self, root: &Domain, chat: &Chat, call: &c::Call) -> bool {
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
            self.push(Entry::DelegateStarted {
                tag: tag_words(delegation::tag(task), None, Form::Line),
                title: delegation::facts(task).title.into(),
            });
        }
        known
    }
    /// A result outside a run fences it even before the delegate's document has ended.
    fn delegate_result(&mut self, task: &c::Task, fence_run: bool) {
        let facts = delegation::facts(task);
        let show = facts.state != delegation::State::Running
            && facts.state != delegation::State::Held
            && !self.shown_ends.as_slice().contains(&facts.task);
        if show || fence_run {
            self.end_run();
        }
        if show {
            self.shown_ends.push(facts.task).expect("delegate ends fit memory");
            self.push(Entry::DelegateEnded {
                tag: tag_words(delegation::tag(task), None, Form::Bare),
                title: facts.title.into(),
                state: shared::delegation_line(task, self.words.view()).state,
            });
        }
    }
    fn person_spoke(&mut self) {
        self.request = Reply::Owed;
        self.turn_replied = Some(false);
        self.offered = false;
    }
    fn last_end(&mut self) -> Option<&mut run_end::Line> {
        let slot = self.last_end?;
        let Some(Entry::RunEnd(line)) = self.entries.get_mut(slot) else {
            unreachable!("the run end's entry stays at its place in the conversation")
        };
        Some(line)
    }
    fn ended(&mut self, attempt: u64, end: &c::RunEnd, at: Wall, bound: Option<c::RunBound>, cut: &List<c::Text>) {
        self.end_run();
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
            self.push(Entry::RunEnd(line));
        } else if let Some(since) = since {
            self.push(Entry::Worked { since, at });
        }
    }
    fn activity(&mut self, root: &Domain, chat: &Chat, line: &c::ActivityLine) {
        if let c::Activity::RunEnded { attempt, end, bound, cut, .. } = &line.line {
            self.ended(*attempt, end, line.at, *bound, cut);
            return;
        }
        if let c::Activity::RunBegan { attempt, .. } = line.line {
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
            self.delegate_result(task, true);
        } else if let Some(entry) = owner(root, chat, &line.line, self.words) {
            self.end_run();
            self.push(entry);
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
fn committed<'a>(
    root: &Domain,
    chat: &Chat,
    turn: &'a c::Turn,
    at: Wall,
    mut since: Option<Wall>,
    reading: &mut Reading<'a>,
) {
    if reading.show_thinking
        && let Some(summary) = thinking::summary(turn)
    {
        reading.end_run();
        reading.push(Entry::Thinking { summary: summary.into(), whole: reading.whole });
    }
    let document = if let Some(task) = chat.task(root.client()) {
        temper_client_domain::pages::chat_offers_draft(root, task)
    } else {
        false
    };
    // Conversational reads have already turned accepted finish words into assistant text.
    reading.turn_replied = if turn.cut { None } else { Some(false) };
    for message in &turn.messages {
        for block in &message.blocks {
            match block {
                c::Block::Text(text) => {
                    if message.speaker == c::Speaker::Assistant && !text.bytes().is_empty() {
                        reading.turn_replied = Some(true);
                        reading.end_run();
                        reading.push(agent(text.bytes(), chat));
                    }
                }
                c::Block::Call(call) => {
                    if message.speaker != c::Speaker::Assistant {
                        continue;
                    }
                    if !reading.offered && run_end::delivered_offer(turn, call) {
                        reading.offered = true;
                    }
                    if !reading.delegate_call(root, chat, call) {
                        if (document && document_write(call)) || card_call(chat, call) {
                            reading.end_run();
                        } else {
                            reading.run.call(call, at, since.take());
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
                            reading.delegate_result(task, !in_run);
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
            Part::View(_) => viewed = true,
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
fn owner(root: &Domain, chat: &Chat, line: &c::Activity, words: &Words) -> Option<Entry> {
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
                | c::MessageKind::Timer { .. }
                | c::MessageKind::News { .. }
                | c::MessageKind::Result(_)
                | c::MessageKind::Met { .. } => word.words.bytes().into(),
            };
            Some(Entry::Said(bytes))
        }
        c::Activity::Decided { proposal, .. } => {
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
        c::Activity::NowWritten { line, .. } => Some(Entry::Agent {
            words: concat(&[&words.view().say(Word::NowWritten, &[]), line.bytes()]),
            growing: false,
        }),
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
    let mut after = talk.open().is_some() && talk.from().is_none();
    let mut kept = List::with_capacity(lines.len());
    for line in lines.into_boxed() {
        match &line {
            Line::Activity { line } => {
                if Some(line.source.position) == talk.from() {
                    after = true;
                    continue;
                }
            }
            Line::Words { .. } => {
                kept.push(line).expect("pending words fit");
                continue;
            }
            Line::Turn { .. } | Line::Undecoded { .. } | Line::Provisional { .. } => {}
        }
        if after {
            kept.push(line).expect("talk lines are a subset");
        }
    }
    kept
}
/// The newest committed turn's last assistant text, fenced by later words or live text.
pub(crate) fn last_reply(root: &Domain) -> Option<(c::TurnName, Box<[u8]>)> {
    let chat = root.pages().chat()?;
    if chat.thread.lines.edges.before != Edge::End || chat.thread.loaded < chat.thread.committed {
        return None;
    }
    let mut reply = None;
    for line in talk_lines(chat).into_boxed() {
        match line {
            Line::Turn { name, turn, .. } => {
                reply = None;
                for message in &turn.messages {
                    if message.speaker != c::Speaker::Assistant {
                        continue;
                    }
                    for block in &message.blocks {
                        match block {
                            c::Block::Text(text) => reply = Some((name, text.bytes().into())),
                            c::Block::Call(_)
                            | c::Block::Result { .. }
                            | c::Block::Thinking(_)
                            | c::Block::Opaque { .. } => {}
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
    reply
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
    whole: bool,
    show_thinking: bool,
    words: &Words,
    active: bool,
    status: run_end::Status,
) -> Box<[Entry]> {
    let rows = root.client().domain_limits().rows;
    let mut reading = Reading {
        run: shared::Run::with_capacity(rows.saturating_mul(rows).saturating_mul(chat.thread.limits.lines)),
        entries: List::uncapped(),
        whole,
        show_thinking: show_thinking || whole,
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
    if chat.thread.lines.edges.after == Edge::End {
        if chat.talk().is_none()
            && let Some(task) = chat.task(root.client())
        {
            reading.started = Some(task.made);
        }
        if chat.task_refusal(root.client()).is_none()
            && let Some((request, _whole)) = chat.request(root.client())
            && !request.is_empty()
        {
            reading.person_spoke();
            reading.push(Entry::Said(request.into()));
        }
    }
    let lines = talk_lines(chat);
    let mut before = None;
    for line in lines.into_boxed() {
        let since = before;
        if let Some(at) = at(&line) {
            before = Some(at);
        }
        match line {
            Line::Turn { turn, at, .. } => committed(root, chat, turn, at, since, &mut reading),
            Line::Words { words: bytes, .. } => {
                reading.person_spoke();
                reading.end_run();
                reading.push(Entry::Said(bytes.into()));
            }
            Line::Provisional { text, .. } => {
                if !text.is_empty() {
                    reading.end_run();
                    reading.push(Entry::Agent { words: text.into(), growing: true });
                }
            }
            Line::Activity { line } => reading.activity(root, chat, &line.source),
            Line::Undecoded { .. } => {
                reading.turn_replied = None;
                reading.end_run();
                reading.push(Entry::Agent { words: words.view().say(Word::UnreadTurn, &[]), growing: false });
            }
        }
    }
    if let Some(line) = reading.last_end() {
        line.current(status);
    }
    if let Some(talk) = chat.talk()
        && talk.open().is_none()
    {
        return reading.entries.into_boxed();
    }
    // Provisional words close the run before them, not a current call that follows them.
    let current = if active { chat.current_call() } else { None };
    let running = active && (!reading.run.is_empty() || current.is_some());
    reading.flush(current, running);
    if let Some(refused) = chat.run_refusal(root.client()) {
        reading.push(Entry::LiveRefusal(refused));
    }
    for card in &chat.cards {
        if let Some(entry) = proposal(card) {
            reading.push(entry);
        }
    }
    reading.entries.into_boxed()
}
