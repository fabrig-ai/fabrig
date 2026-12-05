//! The browser terminal's conversation walk (temper/docs/design/client/pages/README.md and temper/docs/design/client/tui/pages/README.md).
use super::{Entry, Piece, Words, printed, shared};
use alloc::boxed::Box;
use jig_client::{
    contract as c,
    thread::{Line, window::Edge},
};
use skein_lib::{
    List, Wall,
    bytes::{concat, hex_digit},
};
use skein_ui::phrases::Hole;
use temper_client_domain::{
    Domain,
    forge::forges::State,
    pages::{
        chat::{Chat, Copy, document},
        delegation,
        home::{self, Repository},
    },
    views::{self, Part},
};
use temper_client_view_words::words::Word;

struct Reading<'a> {
    run: shared::Run<'a>,
    entries: List<Entry>,
    whole: bool,
    words: &'a Words,
    started: Option<Wall>,
    began: Option<(u64, Wall)>,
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
    fn activity(&mut self, root: &Domain, chat: &Chat, line: &c::ActivityLine) {
        if let c::Activity::RunEnded { attempt, .. } = line.line {
            self.end_run();
            // Every end fences the words and beginning of the run before it.
            let began = self.began.take();
            let start = if let Some(start) = self.started.take() {
                Some(start)
            } else if let Some((began_attempt, at)) = began
                && began_attempt == attempt
            {
                Some(at)
            } else {
                None
            };
            if let Some(since) = start {
                self.push(Entry::Worked { since, at: line.at });
            }
            return;
        }
        if let c::Activity::RunBegan { attempt, .. } = line.line {
            self.began = Some((attempt, line.at));
        } else if let c::Activity::Words { by: c::Requester::Person(_) | c::Requester::Deployment { .. }, .. } =
            line.line
        {
            self.started = Some(line.at);
        }
        if let Some(entry) = owner(root, chat, &line.line, self.words) {
            self.end_run();
            self.push(entry);
        } else if let Some(task) = delegation::heard(&line.line)
            && chat.delegation(root.client(), task).is_some()
        {
            self.end_run();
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
fn card_call(root: &Domain, chat: &Chat, call: &c::Call) -> bool {
    for card in &chat.cards {
        if call.objects.as_slice().contains(&card.object) {
            return true;
        }
    }
    let mut tasks = List::uncapped();
    delegation::delegated(call, &mut tasks);
    for task in &tasks {
        if chat.delegation(root.client(), *task).is_some() {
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
    let document = if let Some(task) = chat.task(root.client()) {
        temper_client_domain::pages::chat_offers_draft(root, task)
    } else {
        false
    };
    for message in &turn.messages {
        for block in &message.blocks {
            match block {
                c::Block::Text(text) => {
                    if message.speaker == c::Speaker::Assistant && !text.bytes().is_empty() {
                        reading.end_run();
                        reading.push(agent(text.bytes(), chat));
                    }
                }
                c::Block::Call(call) => {
                    if message.speaker != c::Speaker::Assistant {
                        continue;
                    }
                    if (document && document_write(call)) || card_call(root, chat, call) {
                        reading.end_run();
                    } else {
                        reading.run.call(call, at, since.take());
                    }
                }
                c::Block::Result { call, summary, .. } => {
                    if reading.run.has_call(*call) {
                        reading.run.result(*call, summary);
                    } else {
                        let mut tasks = List::uncapped();
                        delegation::results(summary.bytes(), &mut tasks);
                        for task in &tasks {
                            if chat.delegation(root.client(), *task).is_some() {
                                reading.end_run();
                                break;
                            }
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
            if let Some(task) = delegation::heard(line)
                && chat.delegation(root.client(), task).is_some()
            {
                return None;
            }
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

/// A delegated card keeps the domain title whole and the shared state's words.
pub(crate) fn delegated(task: &c::Task, words: &Words) -> Entry {
    Entry::Delegation {
        title: delegation::facts(task).title.into(),
        state: shared::delegation_line(task, words.view()).state,
    }
}

pub(crate) fn proposal(card: &temper_client_domain::pages::inbox::Card) -> Option<Entry> {
    Some(Entry::Proposal(shared::proposal_title(card)?))
}

fn landing_branch<'a>(root: &'a Domain, project: u32, owner: &[u8], name: &[u8]) -> Option<&'a [u8]> {
    let State::Rows(rows) = root.forges() else { return None };
    for row in rows {
        for repository in &row.repositories {
            if repository.project == project
                && repository.owner.as_ref() == owner
                && repository.name.as_ref() == name
                && let Some(branch) = &repository.landing
            {
                return Some(branch);
            }
        }
    }
    None
}

pub(super) fn copy_intro(root: &Domain, chat: &Chat, words: &Words) -> Option<Box<[u8]>> {
    let Copy::Held(copy) = chat.copy() else { return None };
    let project = match chat.task(root.client()) {
        Some(task) => task.project,
        None => root.pages().project()?,
    };
    let (name, branch) = if let Repository::In { owner, name } = home::repository(root, project) {
        let branch = landing_branch(root, project, &owner, &name);
        (name, branch)
    } else {
        (super::foot::project_name(root, Some(project))?, None)
    };
    let mut base = [0; 7];
    for (at, digit) in base.iter_mut().enumerate() {
        let byte = *copy.base.get(at / 2).expect("the base holds a full object id");
        *digit = hex_digit(if at % 2 == 0 { byte >> 4 } else { byte });
    }
    let separator = words.say(crate::words::Word::Separator, &[]);
    let mut parts: List<&[u8]> = List::uncapped();
    parts.push(b"A chat with its own copy of ").expect("first line fits memory");
    parts.push(&name).expect("first line fits memory");
    if let Some(branch) = branch {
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

pub(super) fn entries(root: &Domain, whole: bool, words: &Words) -> Box<[Entry]> {
    let chat = root.pages().chat().expect("chat page");
    let rows = root.client().domain_limits().rows;
    let mut reading = Reading {
        run: shared::Run::with_capacity(rows.saturating_mul(rows).saturating_mul(chat.thread.limits.lines)),
        entries: List::uncapped(),
        whole,
        words,
        started: None,
        began: None,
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
                reading.end_run();
                reading.push(Entry::Agent { words: words.view().say(Word::UnreadTurn, &[]), growing: false });
            }
        }
    }
    if let Some(talk) = chat.talk()
        && talk.open().is_none()
    {
        return reading.entries.into_boxed();
    }
    // Provisional words close the run before them, not a current call that follows them.
    let active = shared::active(root, words.view());
    let current = if active { chat.current_call() } else { None };
    let running = active && (!reading.run.is_empty() || current.is_some());
    reading.flush(current, running);
    if let Some(refused) = chat.run_refusal(root.client()) {
        reading.push(Entry::LiveRefusal(refused));
    }
    for delegation in &chat.delegations {
        if let Some(task) = chat.delegation(root.client(), delegation.task) {
            reading.push(delegated(task, words));
        }
    }
    for card in &chat.cards {
        if let Some(entry) = proposal(card) {
            reading.push(entry);
        }
    }
    reading.entries.into_boxed()
}
