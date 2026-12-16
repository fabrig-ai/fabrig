//! The terminal's read-only change page (temper/docs/design/client/tui/pages/change.md, 1–3).
use super::{launchpad, text};
use crate::{
    Tui, look,
    words::{self, Word, Words},
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{
    Decimal, List, Wall,
    bytes::{concat, copy_of},
};
use skein_ui::{Builder, Role, Style, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    forge::{
        change::{self, Change},
        panel, words as forge_words,
    },
};
use temper_client_protocol_wire::v1 as w;
use temper_client_view_parts::common::change::say;

// The files fit one terminal body; approvals and signatures use a separate detail band.
pub(crate) const FILE_ROWS: u32 = 200;
pub(crate) const APPROVAL_ROWS: u32 = 64;
pub(crate) const ROW_BYTES: u32 = 8192;

pub(super) struct Page<'a> {
    pub number: u64,
    pub task: Option<&'a c::Task>,
}

pub(super) fn page(root: &Domain) -> Option<Page<'_>> {
    if let Some(task) = root.terminal_change() {
        return Some(Page { number: task, task: root.terminal_change_task() });
    }
    let Address::Task { task } = *root.pages().address() else { return None };
    let doc = root.pages().task()?.document(root.client())?;
    if change::is_task(doc, root.forge_number()) { Some(Page { number: task, task: Some(doc) }) } else { None }
}

pub(crate) fn own(root: &Domain) -> Option<u64> {
    if page(root).is_some() {
        return None;
    }
    let Address::Chat { .. } = root.pages().address() else { return None };
    let temper_client_domain::pages::chat::Copy::Held(copy) = root.pages().chat()?.copy() else { return None };
    Some(copy.change.as_ref()?.task)
}

pub(super) fn draw(
    b: &mut Builder,
    words: &Words,
    root: &Domain,
    tui: &Tui,
    page: Page<'_>,
    since: Wall,
    wall: Wall,
) -> Option<Wall> {
    let Page { number, task } = page;
    let cols = if tui.columns() == 0 { 80 } else { usize::from(tui.columns()) };
    let mut rows = Rows { b, words, room: cols.saturating_sub(2), count: 0 };
    rows.b.open(Role::Main);
    let panel = change::for_task(root.forge().panel(), number);
    let state = match panel {
        Some(panel) => &panel.state,
        None => &panel::State::Loading,
    };
    let tick = match state {
        state @ panel::State::Shown(panel) => {
            let change = change::shown(state).expect("a shown panel has change facts");
            rows.heading(number, task, change, panel);
            rows.facts(change, panel);
            if change.direct() {
                rows.files(change.compare(), u32::from(tui.body_rows()).min(FILE_ROWS));
            }
            for tier in change.tiers() {
                rows.indented(tier, look::HINT);
            }
            None
        }
        panel::State::TooLarge(refused) => {
            super::too_large(rows.b, words, &words.say(Word::ChangeTag, &[Hole::Number(number)]), *refused);
            None
        }
        panel::State::Unknown | panel::State::Ended(_) => {
            rows.line(&words.say(Word::ChangeNotRead, &[]), look::HINT);
            None
        }
        panel::State::Loading => {
            let elapsed = super::working::seconds(since, wall);
            let line = if elapsed == 0 {
                words.say(Word::ReadingChange, &[])
            } else {
                words.say(Word::ReadingChangeFor, &[Hole::Name(super::working::time(elapsed, words))])
            };
            rows.line(&line, look::HINT);
            super::working::next_second(since, wall)
        }
    };
    rows.b.close();
    tick
}

struct Rows<'a> {
    b: &'a mut Builder,
    words: &'a Words,
    room: usize,
    count: u32,
}

impl Rows<'_> {
    fn row(&mut self, role: Role, line: &[u8], style: Style) {
        let line = words::one_line(&words::file_display(line, ROW_BYTES));
        let (line, _) = launchpad::cut(&line, self.room, self.words);
        text(self.b, role, &line, Some(style));
        self.count = self.count.saturating_add(1);
    }

    fn line(&mut self, line: &[u8], style: Style) {
        self.row(Role::Paragraph, line, style);
    }

    fn indented(&mut self, line: &[u8], style: Style) {
        self.line(&concat(&[b"  ", line]), style);
    }

    fn heading(&mut self, number: u64, task: Option<&c::Task>, change: Change<'_>, panel: &w::ChangePanel) {
        use forge_words::ChangeWord as W;
        let words = self.words;
        let separator = words.say(Word::Separator, &[]);
        let heading = words.say(Word::ChangeTag, &[Hole::Number(number)]);
        self.row(
            Role::Heading { level: 1 },
            &concat(&[
                &heading,
                &separator,
                &panel.owner,
                b"/",
                &panel.name,
                &separator,
                &panel.branch,
                &words.say(Word::ChangeInto, &[]),
                &panel.landing,
            ]),
            look::TITLE,
        );
        if let Some(task) = task {
            self.line(task.chip.title.bytes(), look::NAME);
        }
        let (word, holes) = change.line();
        let step = step(change, words, word, &holes);
        if let w::Step::Landed(_) | w::Step::Verifying(_) | w::Step::Red(_) | w::Step::Cleared(_) = panel.step
            && word != W::DirectLanded
        {
            self.line(
                &concat(&[&step, &separator, &words.say(Word::ChangeLandedInto, &[]), &panel.landing]),
                look::HINT,
            );
        } else {
            self.line(&step, look::HINT);
        }
        if let Some((step, why, holes)) = change.hold() {
            self.indented(
                &say(
                    words.view(),
                    W::Held,
                    &[Hole::Name(say(words.view(), step, &[])), Hole::Name(say(words.view(), why, &holes))],
                ),
                look::SIGNAL,
            );
        } else if let Some(wait) = change.wait() {
            self.indented(&say(words.view(), wait, &[]), look::HINT);
        }
    }

    fn facts(&mut self, change: Change<'_>, panel: &w::ChangePanel) {
        use forge_words::ChangeWord as W;
        let words = self.words;
        let separator = words.say(Word::Separator, &[]);
        if change.direct() {
            self.indented(&words.say(Word::DirectChange, &[]), look::HINT);
        } else if let Some(pull) = &panel.pull {
            let label = words.say(Word::ChangePull, &[Hole::Number(pull.number)]);
            if let Some(address) = change.address() {
                self.indented(&concat(&[&label, &separator, address]), look::HINT);
            } else {
                self.indented(&label, look::HINT);
            }
        }
        if let Some(checks) = change.checks() {
            let word = match checks.finish {
                w::FinishCheck::Passed => Word::FinishPassed,
                w::FinishCheck::NoHook => Word::FinishNoHook,
                w::FinishCheck::NotRun => Word::FinishNotRun,
            };
            self.indented(&words.say(word, &[Hole::Name(change::short_commit(&checks.head))]), look::HINT);
        }
        if !change.direct() {
            let ci = say(words.view(), change.ci(), &[]);
            self.indented(&words.say(Word::ChangeCI, &[Hole::Name(lower_initial(ci))]), look::HINT);
        }
        let gates = say(words.view(), W::Gates, &[]);
        if let Some(head) = &panel.head {
            self.indented(&concat(&[&gates, &separator, &change::short_commit(head)]), look::NAME);
        } else {
            self.indented(&gates, look::NAME);
        }
        if change.gates() == 0 && panel.approvals.is_empty() && panel.signed.is_empty() {
            self.indented(&say(words.view(), W::NoGate, &[]), look::HINT);
        }
        for index in 0..change.gates() {
            let gate = change.gate(index).expect("panel gate index");
            let name = say(words.view(), gate.name, &[Hole::Number(gate.number)]);
            let verdict = say(words.view(), gate.verdict, &[]);
            self.indented(&concat(&[b"  ", &name, &separator, &verdict]), look::HINT);
        }
        self.approvals(panel, &separator);
    }

    fn approvals(&mut self, panel: &w::ChangePanel, separator: &[u8]) {
        use forge_words::ChangeWord as W;
        let mut more = 0_u32;
        let start = self.count;
        let words = self.words;
        for approval in &panel.approvals {
            if self.count.saturating_sub(start) == APPROVAL_ROWS {
                more = more.saturating_add(approval.counted.len().saturating_add(1));
                continue;
            }
            let line = words.say(
                Word::ChangeRule,
                &[
                    Hole::Number(u64::from(approval.number)),
                    Hole::Number(u64::from(approval.counted.len())),
                    Hole::Number(u64::from(approval.required)),
                ],
            );
            if approval.refused {
                self.indented(&concat(&[b"  ", &line, separator, &say(words.view(), W::Changes, &[])]), look::SIGNAL);
            } else {
                self.indented(&concat(&[b"  ", &line]), look::HINT);
            }
            for signed in &approval.counted {
                if self.count.saturating_sub(start) == APPROVAL_ROWS {
                    more = more.saturating_add(1);
                } else {
                    self.signed(signed.person, None, &signed.head);
                }
            }
        }
        for signed in &panel.signed {
            if self.count.saturating_sub(start) == APPROVAL_ROWS {
                more = more.saturating_add(1);
            } else {
                self.signed(signed.party, signed.name.as_deref(), &signed.head);
            }
        }
        if more != 0 {
            self.more(more);
        }
    }

    fn more(&mut self, count: u32) {
        self.indented(&self.words.say(Word::ChangeMore, &[Hole::Number(u64::from(count))]), look::HINT);
    }

    fn signed(&mut self, party: u64, name: Option<&[u8]>, head: &[u8; 32]) {
        let name = match name {
            Some(name) => words::one_line(&forge_words::lossy(name)),
            None => copy_of(Decimal::of(party).as_bytes()),
        };
        let line = self.words.say(Word::ChangeSigned, &[Hole::Name(name), Hole::Name(change::short_commit(head))]);
        self.indented(&concat(&[b"  ", &line]), look::HINT);
    }

    fn files(&mut self, compare: Option<&w::Compare>, height: u32) {
        let words = self.words;
        let Some(compare) = compare else {
            self.indented(&words.say(Word::ChangeFilesUnread, &[]), look::HINT);
            return;
        };
        if compare.files.is_empty() {
            if !compare.address.is_empty() {
                self.indented(&compare.address, look::HINT);
            }
            self.indented(&words.say(Word::ChangeFilesUnread, &[]), look::HINT);
            return;
        }
        let count = if compare.changed == 1 {
            words.say(Word::CopyFileOne, &[])
        } else {
            words.say(Word::CopyFileMany, &[Hole::Number(u64::from(compare.changed))])
        };
        let line = if compare.address.is_empty() {
            count
        } else {
            concat(&[&count, &words.say(Word::Separator, &[]), &compare.address])
        };
        self.indented(&line, look::NAME);
        let room = height.saturating_sub(self.count).max(1);
        let visible = if compare.changed <= room && compare.changed == compare.files.len() {
            compare.files.len()
        } else {
            room.saturating_sub(1).min(compare.files.len())
        };
        for path in compare.files.as_slice().iter().take(skein_lib::usize_of(visible)) {
            self.indented(&concat(&[b"  ", &words::file_display(path, ROW_BYTES)]), look::HINT);
        }
        if compare.changed > visible {
            self.more(compare.changed.saturating_sub(visible));
        }
    }
}

fn step(change: Change<'_>, words: &Words, word: forge_words::ChangeWord, holes: &[Hole]) -> Box<[u8]> {
    use forge_words::ChangeWord as W;
    let w = words.view();
    let line = say(w, word, holes);
    let Some(queue) = change.queue() else { return line };
    if word == W::FirstLine {
        return line;
    }
    let mut parts = List::uncapped();
    parts.push(line).expect("queue words fit");
    if !queue.ahead.is_empty() || queue.unnamed != 0 {
        parts.push(say(w, W::After, &[])).expect("queue words fit");
        for (index, task) in queue.ahead.iter().enumerate() {
            if index != 0 {
                let join = if index.checked_add(1) == Some(queue.ahead.len()) && queue.unnamed == 0 {
                    W::And
                } else {
                    W::Comma
                };
                parts.push(say(w, join, &[])).expect("queue words fit");
            }
            parts
                .push(words.view().say(temper_client_view_words::words::Word::Chat, &[Hole::Number(*task)]))
                .expect("queue words fit");
        }
        if queue.unnamed != 0 {
            let rest = if queue.ahead.is_empty() {
                W::Tasks
            } else {
                parts.push(say(w, W::And, &[])).expect("queue words fit");
                W::More
            };
            parts.push(say(w, rest, &[Hole::Number(u64::from(queue.unnamed))])).expect("queue words fit");
        }
    }
    parts.push(say(w, W::Period, &[])).expect("queue words fit");
    let mut joined = List::with_capacity(parts.len());
    for part in &parts {
        joined.push(part.as_ref()).expect("parts counted");
    }
    concat(joined.as_slice())
}

fn lower_initial(mut text: Box<[u8]>) -> Box<[u8]> {
    if let Some(initial) = text.first_mut() {
        initial.make_ascii_lowercase();
    }
    text
}
