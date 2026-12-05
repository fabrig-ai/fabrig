//! Compact Work lines and their opened detail (temper/docs/design/client/pages/work.md, 1).
use super::{
    Address, Bindings, Box, Builder, Domain, Hole, Role, Run, Shell, Style, TimeForm, Times, Word, Words, link, look,
    panel, work,
};
use crate::pages::home::tiles::work_words;
use jig_client::contract as c;
use skein_ui::{Fraction, State};
use temper_client_domain::pages::{
    Act, chats, goals,
    work::{Card, Facts, GoalTask, GoalTaskState, Item, Progress, WorkState},
};

pub(super) struct Rows<'a> {
    pub root: &'a Domain,
    pub words: &'a Words,
    pub bindings: &'a mut Bindings,
    pub times: &'a mut Times,
    pub project: u32,
    pub facts: &'a Facts,
}

impl Rows<'_> {
    pub(super) fn draw(&mut self, b: &mut Builder, cards: &[Card]) {
        b.open(Role::Slot);
        b.style(look::FLIGHT_ROWS);
        let budgets = crate::shared::budgets(self.root);
        for card in cards {
            let Some(title) = title(self.root, card.item) else { continue };
            let piece = Piece::of(card.item);
            let state = work::state(self.root, self.facts, card);
            let (word, hint) = work_words(state, budgets);
            let owed = reds(self.words, card.reds_owed);
            let progress = work::progress(self.root, card.item);
            let count = match progress {
                Some(counts) => Some(count_words(self.words, counts.done, counts.total)),
                None => None,
            };
            let state_word = self.words.say(word, &[]);
            match self.words.shell {
                Shell::Terminal => self.terminal(b, &piece, title, owed.as_deref(), count.as_deref(), &state_word),
                Shell::Browser => {
                    let open = match piece.toggle {
                        Some(task) => self.root.pages().work_row_open(task),
                        None => false,
                    };
                    b.open(Role::Slot);
                    b.style(look::FLIGHT_LINE);
                    self.tag(b, &piece, open);
                    b.open(Role::Slot);
                    b.style(look::FLIGHT_NAME);
                    name_link(b, self.words, self.bindings, title, piece.address);
                    if let Some(owed) = owed {
                        b.open(Role::Text);
                        b.style(look::FLIGHT_REDS);
                        b.hint(&self.words.say(Word::HomeWorkRedOnMainTitle, &[]));
                        b.run(Run::Plain, &owed);
                        b.close();
                    }
                    b.close();
                    if let Some(count) = count {
                        if let Some(progress) = progress
                            && progress.total > 0
                        {
                            bar(b, self.words, progress, &count);
                        }
                        count_cell(b, &count);
                    }
                    b.open(Role::Text);
                    b.style(look::FLIGHT_STATE);
                    if let Some(style) = state_colour(state) {
                        b.style(style);
                    }
                    b.hint(&self.words.say(hint, &[]));
                    b.run(Run::Plain, &state_word);
                    b.close();
                    b.close();
                    if open {
                        self.details(b, card, budgets);
                    }
                }
            }
        }
        b.close();
    }

    fn tag(&mut self, b: &mut Builder, piece: &Piece, open: bool) {
        let words = self.words.say(piece.tag, &[]);
        if let Some(task) = piece.toggle {
            b.open(Role::Button);
            b.name(&words);
            b.bind(self.bindings.insert(Act::ToggleWorkRow { project: self.project, task }));
            b.state(if open { State::Expanded } else { State::Collapsed });
        } else {
            b.open(Role::Text);
            b.run(Run::Plain, &words);
        }
        b.style(look::FLIGHT_TAG);
        b.style(piece.style);
        b.close();
    }

    fn terminal(
        &mut self,
        b: &mut Builder,
        piece: &Piece,
        title: &[u8],
        reds: Option<&[u8]>,
        count: Option<&[u8]>,
        state: &[u8],
    ) {
        b.open(Role::Paragraph);
        b.style(look::FLIGHT_LINE);
        b.state(State::InlineActs);
        self.words.text(b, piece.tag, &[]);
        b.text(Run::Plain, b" ");
        name_link(b, self.words, self.bindings, title, piece.address.clone());
        for part in [reds, count, Some(state)].into_iter().flatten() {
            self.words.text(b, Word::ToolSeparator, &[]);
            b.text(Run::Plain, part);
        }
        b.close();
    }

    fn details(&mut self, b: &mut Builder, card: &Card, budgets: c::Budgets) {
        match card.item {
            Item::Goal(task) => {
                if let Some(tasks) = self.root.pages().work_goal_tasks(task) {
                    for row in &tasks.rows(self.root.client()) {
                        self.task_detail(b, row);
                    }
                }
            }
            Item::Milestone(task) => {
                let Some(reads) = self.root.pages().milestones() else { return };
                let Some(milestone) = reads.milestone(task) else { return };
                let Some(goals) = self.root.pages().goals() else { return };
                let names = crate::pages::goals::Names::of(self.root);
                // Placement holds the milestone's live goals in join (task-number) order.
                let held = goals.live(self.root.client());
                for placed in &card.goals {
                    let line = match &held {
                        Some(rows) => live_goal(rows.as_slice(), placed.task),
                        None => None,
                    };
                    let row = match line {
                        Some(row) => Some(row),
                        None => live_goal(milestone.goals.as_slice(), placed.task),
                    };
                    let Some(row) = row else { continue };
                    let report = goals.report(placed.task).is_some() || milestone.headline(placed.task).is_some();
                    let state = crate::pages::goals::visible_state(
                        budgets,
                        &row.chip,
                        goals.needs_person(placed.task),
                        report,
                        row.delegates_total,
                    );
                    let (status, _) = crate::pages::goals::state_word(self.words, state, &names, &row.chip);
                    let count = if row.delegates_total > 0 {
                        Some(count_words(self.words, row.delegates_done, row.delegates_total))
                    } else {
                        None
                    };
                    self.detail(
                        b,
                        Detail {
                            task: placed.task,
                            title: row.chip.title.bytes(),
                            mark: "▸",
                            good: false,
                            count: count.as_deref(),
                            state: &status,
                        },
                    );
                }
            }
            Item::Change(_) | Item::Chat(_) => {}
        }
    }

    fn task_detail(&mut self, b: &mut Builder, row: &GoalTask) {
        let (mark, good, word) = match row.state {
            GoalTaskState::Landed => ("✓", true, Word::GoalLandedAlone),
            GoalTaskState::Done => ("✓", true, Word::MsDone),
            GoalTaskState::Running => ("▸", false, Word::Running),
            GoalTaskState::Waiting => ("·", false, Word::HomeWorkWaiting),
            GoalTaskState::Closed => ("–", false, Word::GoalClosed),
        };
        let clock = match row.landed_at {
            Some(at) => Some(self.times.say(self.words, TimeForm::Clock, at)),
            None => None,
        };
        self.detail(
            b,
            Detail {
                task: row.task,
                title: &row.title,
                mark,
                good,
                count: clock.as_deref(),
                state: &self.words.say(word, &[]),
            },
        );
    }

    fn detail(&mut self, b: &mut Builder, row: Detail<'_>) {
        b.open(Role::Slot);
        b.style(look::FLIGHT_DETAIL);
        b.open(Role::Slot);
        b.style(look::FLIGHT_NAME);
        b.open(Role::Text);
        b.style(look::FLIGHT_MARK);
        if row.good {
            b.style(look::FLIGHT_GOOD);
        }
        b.run(Run::Plain, row.mark.as_bytes());
        b.close();
        name_link(b, self.words, self.bindings, row.title, Address::Task { task: row.task });
        b.close();
        if let Some(count) = row.count {
            count_cell(b, count);
        }
        b.open(Role::Text);
        b.style(look::FLIGHT_STATE);
        b.style(look::FLIGHT_MUTED);
        b.hint(row.state);
        b.run(Run::Plain, row.state);
        b.close();
        b.close();
    }
}

struct Detail<'a> {
    task: u64,
    title: &'a [u8],
    mark: &'static str,
    good: bool,
    count: Option<&'a [u8]>,
    state: &'a [u8],
}

struct Piece {
    tag: Word,
    style: Style,
    address: Address,
    toggle: Option<u64>,
}

impl Piece {
    const fn of(item: Item) -> Self {
        let (tag, style, address, toggle) = match item {
            Item::Milestone(task) => (Word::MsTag, look::WORK_MILESTONE, Address::Task { task }, Some(task)),
            Item::Goal(task) => (Word::WorkGoalTag, look::WORK_AGENT, Address::Task { task }, Some(task)),
            Item::Change(task) => (Word::WorkChangeTag, look::WORK_CODE, Address::Task { task }, None),
            Item::Chat(task) => (Word::WorkChatTag, look::WORK_PERSON, Address::Chat { task }, None),
        };
        Self { tag, style, address, toggle }
    }
}

fn title(root: &Domain, item: Item) -> Option<&[u8]> {
    let pages = root.pages();
    let line = match item {
        Item::Milestone(task) => goals::goal(pages.milestones()?.lines(), &[], task)?,
        Item::Goal(task) => {
            let goals = pages.goals()?;
            // A held live row can also be present in a milestone part.
            if let Some(live) = goals.live(root.client())
                && let Some(line) = live_goal(live.as_slice(), task)
            {
                return Some(line.chip.title.bytes());
            }
            for milestone in pages.milestones()?.drawn() {
                if let Some(line) = live_goal(milestone.goals.as_slice(), task) {
                    return Some(line.chip.title.bytes());
                }
            }
            return None;
        }
        Item::Change(task) => return change_title(root, task),
        Item::Chat(task) => {
            let chats = pages.chats()?;
            if let Some(live) = chats.live(root.client())
                && let Some(line) = goals::goal(live.as_slice(), &[], task)
            {
                return Some(line.chip.title.bytes());
            }
            goals::goal(chats.page.as_ref()?.live.as_slice(), chats.closed_rows(), task)?
        }
    };
    Some(line.chip.title.bytes())
}

fn live_goal(rows: &[c::TaskLine], task: u64) -> Option<&c::TaskLine> {
    let row = goals::goal(rows, &[], task)?;
    (!chats::ended(&row.chip)).then_some(row)
}

fn change_title(root: &Domain, task: u64) -> Option<&[u8]> {
    let panel = panel(root)?;
    for queue in &panel.queues {
        if let Some(flight) = &queue.in_flight
            && flight.member == task
        {
            return Some(&flight.title);
        }
        for row in &queue.changes {
            if row.task == task {
                return Some(&row.title);
            }
        }
    }
    for row in &panel.attending {
        if row.task == task {
            return Some(&row.title);
        }
    }
    None
}

fn name_link(b: &mut Builder, words: &Words, bindings: &mut Bindings, title: &[u8], address: Address) {
    link(b, words, bindings, &crate::common::chat::row_title(title), address);
    b.style(look::FLIGHT_LINK);
    if words.shell == Shell::Browser {
        b.hint(title);
    }
    b.close();
}

fn reds(words: &Words, owed: u32) -> Option<Box<[u8]>> {
    let word = match owed {
        0 => return None,
        1 => Word::WorkRedOne,
        n => return Some(words.say(Word::WorkRedMany, &[Hole::Number(u64::from(n))])),
    };
    Some(words.say(word, &[]))
}

fn count_words(words: &Words, done: u32, total: u32) -> Box<[u8]> {
    words.say(Word::GoalCount, &[Hole::Number(u64::from(done)), Hole::Number(u64::from(total))])
}

fn count_cell(b: &mut Builder, count: &[u8]) {
    b.open(Role::Text);
    b.style(look::FLIGHT_COUNT);
    b.hint(count);
    b.run(Run::Plain, count);
    b.close();
}

const fn state_colour(state: WorkState) -> Option<Style> {
    match state {
        WorkState::NeedsYou | WorkState::Stuck | WorkState::Failed => Some(look::FLIGHT_SIGNAL),
        WorkState::Landing => Some(look::FLIGHT_GOOD),
        WorkState::Waiting | WorkState::Paused => Some(look::FLIGHT_MUTED),
        WorkState::Moving | WorkState::Repairing => None,
    }
}

fn bar(b: &mut Builder, words: &Words, progress: Progress, count: &[u8]) {
    let Progress { total, done, live, waiting } = progress;
    let rest = total
        .checked_sub(done)
        .expect("done fits")
        .checked_sub(live)
        .expect("live fits")
        .checked_sub(waiting)
        .expect("the domain gives disjoint shares");
    let shares = [
        (done, look::FLIGHT_DONE),
        (live, look::FLIGHT_LIVE),
        (waiting, look::FLIGHT_WAITING),
        (rest, look::FLIGHT_REST),
    ];
    b.open(Role::Progress);
    b.style(look::FLIGHT_BAR);
    b.name(count);
    b.run(Run::Plain, count);
    b.fraction(Fraction { done: u64::from(done), total: u64::from(total) });
    if total <= 8 {
        b.style(look::FLIGHT_SEGMENTS);
    }
    b.open(Role::Slot);
    if total <= 8 {
        for (share, style) in shares {
            for _ in 0..share {
                b.open(Role::Slot);
                b.style(look::FLIGHT_SHARE);
                b.style(style);
                b.close();
            }
        }
    } else {
        // Descendants of the progress bar are presentational. Each carries its share for the stylesheet.
        for (share, style) in shares {
            if share > 0 {
                b.open(Role::Progress);
                b.style(look::FLIGHT_SHARE);
                b.style(style);
                b.fraction(Fraction { done: u64::from(share), total: u64::from(total) });
                b.run(Run::Plain, &count_words(words, share, total));
                b.close();
            }
        }
    }
    b.close();
    b.close();
}
