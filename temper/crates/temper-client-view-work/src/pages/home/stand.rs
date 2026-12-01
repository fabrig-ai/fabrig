//! Where things stand (temper/docs/design/client/pages/home.md, 1.1).
use super::{Address, Bindings, Builder, Domain, Role, Run, Shell, TimeForm, Times, Word, Words, WorkFilter, look};
use crate::pages::{goals as goal_view, milestones as milestone_view, work as work_view};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{Decimal, List, Wall, bytes};
use skein_ui::{Style, phrases::Hole};
use temper_client_domain::pages::{Act, goals, home, milestones, work};

pub(super) struct Standing {
    stand: home::Stand,
    in_flight: List<work::Card>,
}

impl Standing {
    pub(super) fn count(&self) -> u32 {
        self.stand.lines.len().saturating_add(self.stand.ended.len())
    }
}

pub(super) fn read(root: &Domain, project: u32, now: Wall) -> Option<Standing> {
    let facts = work::facts(root, project)?;
    let placed = work::place(&facts, now);
    let previous = root.pages().home()?.previous();
    let stand = home::stand(&facts, &placed, previous);
    Some(Standing { stand, in_flight: placed.in_flight })
}

pub(super) fn draw(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    project: u32,
    times: &mut Times,
    standing: &Standing,
) {
    let stand = &standing.stand;
    let address = Address::Work { project, filter: WorkFilter::All };
    let name = words.say(Word::HomeStand, &[]);
    let count = standing.in_flight.len();
    let heading =
        if count == 0 { name.clone() } else { words.say(Word::HomeStandFlight, &[Hole::Number(u64::from(count))]) };
    b.open(Role::Region);
    b.name(&name);
    super::section_head(b, words, bindings, &heading, Some((&words.say(Word::RailWork, &[]), address.clone())), None);
    let names = goal_view::Names::for_stand(root);
    if !stand.lines.is_empty() {
        b.open(if words.shell == Shell::Browser { Role::List } else { Role::Slot });
        b.style(look::HOME_STAND);
        for (line, card) in stand.lines.iter().zip(&standing.in_flight) {
            if let Some(row) = live(root, words, line.item, card, &names) {
                let why = match &line.attention {
                    Some(attention) => crate::shared::attention::reason(attention, words, times),
                    None => None,
                };
                draw_row(
                    b,
                    bindings,
                    words,
                    row,
                    &Extra { landed: line.landed, attention: line.attention.is_some(), why },
                );
            }
        }
        b.close();
    }
    if stand.more > 0 {
        let label = if stand.more == 1 {
            words.say(Word::HomeStandOneMore, &[])
        } else {
            let number = match super::number_word(stand.more) {
                Some(word) => words.say(word, &[]),
                None => Decimal::of(u64::from(stand.more)).as_bytes().into(),
            };
            words.say(Word::HomeStandMore, &[Hole::Name(number)])
        };
        super::go(b, bindings, &label, address, Some(look::HOME_STAND_MORE));
    }
    if !stand.ended.is_empty() {
        b.open(if words.shell == Shell::Browser { Role::List } else { Role::Slot });
        b.style(look::HOME_ENDED);
        for end in &stand.ended {
            if let Some(row) = ended(root, words, times, end) {
                draw_row(b, bindings, words, row, &Extra { landed: 0, attention: false, why: None });
            }
        }
        b.close();
    }
    b.close();
}

enum Progress<'a> {
    Milestone { lines: &'a [c::TaskLine], needing: List<u64>, count: milestones::Count },
    Goal { line: &'a c::TaskLine, state: goals::State },
    None,
}

struct Row<'a> {
    address: Address,
    title: &'a [u8],
    mark: &'static [u8],
    state: Box<[u8]>,
    token: Style,
    wait: Option<Box<[u8]>>,
    progress: Progress<'a>,
}

struct Extra {
    landed: u32,
    attention: bool,
    why: Option<Box<[u8]>>,
}

fn goal_line(root: &Domain, task: u64) -> Option<&c::TaskLine> {
    let goals = root.pages().goals()?;
    let live = match goals.live(root.client()) {
        Some(live) => live.rows.as_slice(),
        None => &[],
    };
    if let Some(line) = goals::goal(live, goals.ended(), task) {
        return Some(line);
    }
    for milestone in root.pages().milestones()?.drawn() {
        if let Some(line) = goals::goal(milestone.goals.as_slice(), &[], task) {
            return Some(line);
        }
    }
    None
}

fn milestone_line(root: &Domain, task: u64) -> Option<(&c::TaskLine, &milestones::Milestone)> {
    let reads = root.pages().milestones()?;
    Some((goals::goal(reads.lines(), &[], task)?, reads.milestone(task)?))
}

fn live<'a>(
    root: &'a Domain,
    words: &Words,
    item: work::Item,
    card: &work::Card,
    names: &goal_view::Names<'_>,
) -> Option<Row<'a>> {
    match item {
        work::Item::Milestone(task) => {
            let (line, milestone) = milestone_line(root, task)?;
            let goals = root.pages().goals()?;
            let lines = milestone.goals.as_slice();
            let totals = milestone.totals.as_ref();
            let state = milestones::state(line, lines, totals, goals.needs_person(task));
            let (word, token) = milestone_view::state_word(words, state);
            Some(Row {
                address: Address::Task { task },
                title: line.chip.title.bytes(),
                mark: live_mark(state == milestones::State::Waits),
                state: word,
                token,
                wait: None,
                progress: Progress::Milestone {
                    lines,
                    needing: milestone_view::needing(milestone, goals),
                    count: milestones::count(lines, totals),
                },
            })
        }
        work::Item::Goal(task) => {
            let line = goal_line(root, task)?;
            let page = root.pages().goals()?;
            let state =
                goals::state(&line.chip, page.needs_person(task), page.report(task).is_some(), line.delegates_total);
            let (mut word, token) = goal_view::state_word(words, state, names, &line.chip);
            let waits = token == look::GOALS_STATE_WAITS;
            let (word, wait) = if waits {
                if let Some(first) = word.first_mut() {
                    first.make_ascii_uppercase();
                }
                (words.say(Word::HomeStandWaiting, &[]), Some(word))
            } else {
                (word, None)
            };
            Some(Row {
                address: Address::Task { task },
                title: line.chip.title.bytes(),
                mark: live_mark(waits),
                state: word,
                token,
                wait,
                progress: Progress::Goal { line, state },
            })
        }
        work::Item::Change(task) => {
            let change = work_view::in_flight_change(root, words, task)?;
            Some(Row {
                address: Address::Task { task },
                title: change.title,
                mark: live_mark(change.waits),
                state: change.state,
                token: change_token(change.waits),
                wait: None,
                progress: Progress::None,
            })
        }
        work::Item::Chat(task) => {
            let line = work_view::chat_line(root, task)?;
            // Work lists changes on their way first, in queue order.
            let (state, token) = match card.changes.as_slice().first() {
                Some(row) => match work_view::on_its_way(root, words, row.task) {
                    Some(change) => (change.state, change_token(change.waits)),
                    None => (Box::default(), look::HOME_STAND_STATE),
                },
                None => (Box::default(), look::HOME_STAND_STATE),
            };
            Some(Row {
                address: Address::Chat { task },
                title: line.chip.title.bytes(),
                mark: live_mark(false),
                state,
                token,
                wait: None,
                progress: Progress::None,
            })
        }
        work::Item::Draft(_) | work::Item::Landed(_) => None,
    }
}

fn live_mark(waits: bool) -> &'static [u8] {
    if waits { "·".as_bytes() } else { "▸".as_bytes() }
}

fn change_token(waits: bool) -> Style {
    if waits { look::GOALS_STATE_WAITS } else { look::GOALS_STATE_RUNNING }
}

fn ended<'a>(root: &'a Domain, words: &Words, times: &mut Times, end: &home::Ended) -> Option<Row<'a>> {
    let (task, title, state) = match end.item {
        work::Item::Milestone(task) => {
            let (line, milestone) = milestone_line(root, task)?;
            let state = match milestones::state(line, milestone.goals.as_slice(), milestone.totals.as_ref(), false) {
                milestones::State::Closed => Word::GoalClosed,
                milestones::State::Ended => Word::GoalFailed,
                milestones::State::Complete | milestones::State::Done => Word::MsComplete,
                milestones::State::Needs
                | milestones::State::Paused
                | milestones::State::Running
                | milestones::State::Waits
                | milestones::State::Open => return None,
            };
            (task, line.chip.title.bytes(), state)
        }
        work::Item::Goal(task) => {
            let line = goal_line(root, task)?;
            let state = match goals::state(&line.chip, false, false, line.delegates_total) {
                goals::State::Closed => Word::GoalClosed,
                goals::State::Failed => Word::GoalFailed,
                goals::State::Landed => Word::GoalLandedAlone,
                goals::State::Needs { .. }
                | goals::State::Paused
                | goals::State::Waits(_)
                | goals::State::WaitsForRoom
                | goals::State::Planning
                | goals::State::Running => return None,
            };
            (task, line.chip.title.bytes(), state)
        }
        work::Item::Change(task) => {
            let mut title = None;
            for row in &work_view::panel(root)?.landed_default {
                if row.task == task && row.at == end.at.as_nanos() {
                    title = Some(row.title.as_ref());
                    break;
                }
            }
            (task, title?, Word::GoalLandedAlone)
        }
        work::Item::Chat(_) | work::Item::Draft(_) | work::Item::Landed(_) => return None,
    };
    let (mark, token) = if state == Word::GoalClosed {
        ("–".as_bytes(), look::GOALS_STATE_CLOSED)
    } else if state == Word::GoalFailed {
        ("×".as_bytes(), look::GOALS_STATE_CLOSED)
    } else {
        ("✓".as_bytes(), look::GOALS_STATE_LANDED)
    };
    let clock = times.say(words, TimeForm::Clock, end.at);
    let state = words.say(Word::HomeStandEnded, &[Hole::Name(words.say(state, &[])), Hole::Name(clock)]);
    Some(Row { address: Address::Task { task }, title, mark, state, token, wait: None, progress: Progress::None })
}

fn draw_row(b: &mut Builder, bindings: &mut Bindings, words: &Words, row: Row<'_>, extra: &Extra) {
    let title = crate::common::chat::row_title(row.title);
    let landed = match extra.landed {
        0 => Box::default(),
        1..=9 => words.say(Word::HomeStandLanded, &[Hole::Number(u64::from(extra.landed))]),
        10.. => words.say(Word::HomeStandLandedCut, &[]),
    };
    let mark = if extra.attention { b"!" } else { row.mark };
    let detail = if extra.attention {
        extra.why.as_deref().zip(Some(look::HOME_STAND_REASON))
    } else {
        row.wait.as_deref().zip(Some(look::HOME_STAND_WAIT))
    };
    let count = match &row.progress {
        Progress::Goal { line, .. } if line.delegates_total > 0 => {
            count(words, u64::from(line.delegates_done), u64::from(line.delegates_total))
        }
        Progress::Milestone { count: total, .. } => count(words, total.done, total.total),
        Progress::Goal { .. } | Progress::None => Box::default(),
    };
    let marks = match &row.progress {
        Progress::Milestone { lines, needing, .. } if words.shell == Shell::Terminal => {
            milestone_view::strip_marks(milestones::strip(lines, needing.as_slice()).as_slice())
        }
        Progress::Milestone { .. } | Progress::Goal { .. } | Progress::None => Box::default(),
    };
    let separator = words.say(Word::ToolSeparator, &[]);
    let mut parts = List::with_capacity(11);
    for part in [mark, b" ", &title] {
        parts.push(part).expect("link name starts with mark and title");
    }
    if !landed.is_empty() {
        parts.push(b" ").expect("space before landed count");
        parts.push(&landed).expect("landed count fits");
    }
    for part in [marks.as_ref(), count.as_ref(), row.state.as_ref()] {
        if !part.is_empty() {
            parts.push(&separator).expect("separator fits");
            parts.push(part).expect("progress and state fit");
        }
    }
    let name = bytes::concat(parts.as_slice());
    b.open(if words.shell == Shell::Browser { Role::Item } else { Role::Slot });
    crate::bindings::link(b, &name, bindings.insert(Act::Go { address: row.address }));
    if words.shell == Shell::Browser {
        let mark_style = if extra.attention {
            Some(look::HOME_SIGNAL)
        } else if mark == "✓".as_bytes() {
            Some(look::GOALS_STATE_LANDED)
        } else {
            None
        };
        inline(b, look::HOME_STAND_MARK, mark_style, mark);
        b.open(Role::Text);
        b.style(look::HOME_STAND_NAME);
        b.text(Run::Plain, &title);
        if !landed.is_empty() {
            inline(b, look::HOME_STAND_LANDED, None, &landed);
        }
        b.close();
        match row.progress {
            Progress::Milestone { lines, needing, count } if !lines.is_empty() => {
                milestone_view::strip(b, words, lines, needing.as_slice(), count);
            }
            Progress::Goal { line, state } => goal_view::progress(b, words, line, state),
            Progress::Milestone { .. } | Progress::None => {}
        }
        if !count.is_empty() {
            inline(b, look::HOME_STAND_COUNT, None, &count);
        }
        if !row.state.is_empty() {
            inline(b, look::HOME_STAND_STATE, Some(row.token), &row.state);
        }
        if let Some((text, style)) = detail {
            inline(b, style, None, text);
        }
        b.close();
    } else {
        b.text(Run::Plain, &name);
        b.close();
        if let Some((text, style)) = detail {
            super::text(b, Role::Paragraph, text, Some(style));
        }
    }
    b.close();
}

fn inline(b: &mut Builder, style: Style, token: Option<Style>, value: &[u8]) {
    b.open(Role::Text);
    b.style(style);
    if let Some(token) = token {
        b.style(token);
    }
    b.run(Run::Plain, value);
    b.close();
}

fn count(words: &Words, done: u64, total: u64) -> Box<[u8]> {
    words.say(Word::GoalCount, &[Hole::Number(done), Hole::Number(total)])
}
