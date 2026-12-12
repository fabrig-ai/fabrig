//! The Chats page (temper/docs/design/client/pages/README.md and temper/docs/design/client/view.md, 1 and temper/docs/design/client/pages/welcome.md, 2).
pub use crate::common::chats::{active, outcome_text, status_words, words_not_begun, working};
use crate::{
    bindings::Bindings,
    common::chats::waits_on_person,
    look,
    words::{Shell, TimeForm, Times, Word, Words},
};
use alloc::boxed::Box;
use core::cmp::Reverse;
use jig_client::contract::{Budgets, TaskLine};
use skein_lib::{Map, Wall};
use skein_ui::{Builder, Role, Run, State, phrases::Hole};
pub(crate) use temper_client_domain::pages::chats::ended;
use temper_client_domain::{
    Address, ChatsFilter, Domain,
    pages::{Act, chats::Chats, home::Repository},
};
fn text(b: &mut Builder, role: Role, value: &[u8]) {
    b.open(role);
    b.name(value);
    b.text(Run::Plain, value);
    b.close();
}
pub fn main(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    _forge: &mut crate::forge::bindings::Bindings,
    _text_limit: u32,
    times: &mut Times,
) {
    b.open(Role::Main);
    b.style(look::MAIN);
    b.style(look::CHATS_PAGE);
    match words.shell {
        Shell::Browser => {
            let chats = root.pages().chats();
            let live = if let Some(chats) = chats
                && let Some(live) = chats.live(root.client())
            {
                Some(live.as_slice())
            } else {
                None
            };
            intro(b, root, words, bindings, times, live);
            repository_context(b, root, words, bindings);
            if let Some(chats) = chats {
                browser_list(b, root, words, bindings, times, chats, live.unwrap_or(&[]));
            }
        }
        Shell::Terminal => {
            terminal_intro(b, root, words);
            repository_context(b, root, words, bindings);
            terminal_list(b, root, words, bindings, times);
        }
    }
    b.close();
}
fn project_name(root: &Domain, words: &Words) -> Box<[u8]> {
    match root.pages().project() {
        Some(project) => match super::project_name(root.pages().me(root.client()), project) {
            Some(name) => name,
            None => words.say(Word::Project, &[Hole::Number(u64::from(project))]),
        },
        None => words.say(Word::ProjectPane, &[]),
    }
}
fn intro(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    live: Option<&[TaskLine]>,
) {
    b.open(Role::Slot);
    b.style(look::CHATS_INTRO);
    b.open(Role::Slot);
    b.style(look::CHATS_HEAD);
    kicker(b, root, words);
    new_chat(b, words, bindings);
    b.close();
    headline(b, root, words, live);
    facts(b, root, words, times, live);
    if let Some(chats) = root.pages().chats() {
        let count = match live {
            Some(live) => Some(live.len()),
            None => None,
        };
        filters(b, words, bindings, chats.filter, count);
    }
    b.close();
}

fn terminal_intro(b: &mut Builder, root: &Domain, words: &Words) {
    b.open(Role::Slot);
    b.style(look::CHATS_INTRO);
    kicker(b, root, words);
    let headline = if let Repository::In { owner, name } = repository(root) {
        words.say(Word::ChatsHeadlineIn, &[Hole::Name(owner), Hole::Name(name)])
    } else {
        words.say(Word::ChatsHeadline, &[])
    };
    text(b, Role::Heading { level: 1 }, &headline);
    text(b, Role::Paragraph, &words.say(Word::ChatsLede, &[]));
    b.close();
}

fn kicker(b: &mut Builder, root: &Domain, words: &Words) {
    b.open(Role::Paragraph);
    b.style(look::CHATS_KICKER);
    let word = match words.shell {
        Shell::Browser => Word::ChatsBrowserKicker,
        Shell::Terminal => Word::ChatsKicker,
    };
    let kicker = words.say(word, &[Hole::Name(project_name(root, words))]);
    b.name(&kicker);
    b.text(Run::Plain, &kicker);
    b.close();
}

fn new_chat(b: &mut Builder, words: &Words, bindings: &mut Bindings) {
    crate::bindings::link(
        b,
        &words.say(Word::NewChatLink, &[]),
        bindings.insert(Act::Go { address: Address::NewChat }),
    );
    b.style(look::CHATS_ACT);
    words.text(b, Word::NewChatLink, &[]);
    b.close();
}

fn headline(b: &mut Builder, root: &Domain, words: &Words, live: Option<&[TaskLine]>) {
    let (headline, waiting) = if let Some(live) = live {
        let count = u64::try_from(live.len()).expect("chat count fits u64");
        let headline = match count {
            0 => words.say(Word::ChatsLiveNone, &[]),
            1 => words.say(Word::ChatsLiveOne, &[]),
            2..=u64::MAX => words.say(Word::ChatsLiveMany, &[Hole::Name(super::changes::count_named(count, words))]),
        };
        let mut waiting = 0_u64;
        if let Some(me) = root.pages().me(root.client()) {
            for line in live {
                if waits_on_person(line, me) {
                    waiting = waiting.checked_add(1).expect("waiting count fits the live count");
                }
            }
        }
        (headline, waiting)
    } else if let Some(chats) = root.pages().chats()
        && chats.known(root.client())
        && chats.too_large(root.client()).is_none()
    {
        (words.say(Word::ChatsLiveNone, &[]), 0)
    } else {
        (words.say(Word::Chats, &[]), 0)
    };
    b.open(Role::Heading { level: 1 });
    b.style(look::CHATS_HEADLINE);
    if waiting == 0 {
        b.name(&headline);
        b.text(Run::Plain, &headline);
    } else {
        let signal = if waiting == 1 {
            words.say(Word::ChatsWaitingOne, &[])
        } else {
            words.say(Word::ChatsWaitingMany, &[Hole::Name(super::changes::count_named(waiting, words))])
        };
        b.name(&skein_lib::bytes::concat(&[&headline, b" ", &signal]));
        b.text(Run::Plain, &headline);
        inline(b, look::CHATS_SIGNAL, &signal);
    }
    b.close();
}

fn repository(root: &Domain) -> Repository {
    match root.pages().project() {
        Some(project) => temper_client_domain::pages::home::repository(root, project),
        None => Repository::Unknown,
    }
}

fn facts(b: &mut Builder, root: &Domain, words: &Words, times: &mut Times, live: Option<&[TaskLine]>) {
    let repo = if let Repository::In { owner, name } = repository(root) {
        Some(words.say(Word::ChatsRepository, &[Hole::Name(owner), Hole::Name(name)]))
    } else {
        None
    };
    let last = match live {
        Some([]) | None => match root.pages().chats() {
            Some(chats) => newest(chats.closed_rows(), true),
            None => None,
        },
        Some(live) => newest(live, false),
    };
    if repo.is_none() && last.is_none() {
        return;
    }
    b.open(Role::Paragraph);
    b.style(look::CHATS_FACTS);
    if let Some(repo) = &repo {
        inline(b, look::CHATS_FACT, repo);
    }
    if let Some(last) = last {
        if repo.is_some() {
            words.text(b, Word::ToolSeparator, &[]);
        }
        let age = times.say(words, TimeForm::ShortSpan, last.last_activity);
        let ago = if age.is_empty() {
            words.say(Word::TimeJustNow, &[])
        } else {
            words.say(Word::TimeAgo, &[Hole::Name(age)])
        };
        inline(b, look::CHATS_FACT, &words.say(Word::ChatsLastActive, &[Hole::Name(ago)]));
    }
    b.close();
}

fn inline(b: &mut Builder, style: skein_ui::Style, value: &[u8]) {
    b.open(Role::Text);
    b.style(style);
    b.run(Run::Plain, value);
    b.close();
}

fn newest(rows: &[TaskLine], closed: bool) -> Option<&TaskLine> {
    let mut newest: Option<&TaskLine> = None;
    for line in rows {
        if match newest {
            Some(newest) => order(line, closed) < order(newest, closed),
            None => true,
        } {
            newest = Some(line);
        }
    }
    newest
}

fn order(line: &TaskLine, closed: bool) -> (Reverse<Wall>, u64) {
    let at = if closed { line.ended_at.unwrap_or(line.last_activity) } else { line.last_activity };
    (Reverse(at), line.chip.task)
}

fn repository_context(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings) {
    if let Some(project) = root.pages().project()
        && temper_client_domain::forge::listed::without_repository(root.forges(), root.forge().playground(), project)
            == Some(true)
    {
        b.open(Role::Slot);
        b.style(look::CHATS_BAND);
        b.open(Role::Paragraph);
        b.open(Role::Text);
        b.style(look::CHATS_TAG);
        b.run(Run::Plain, &words.say(Word::NoRepositoryYet, &[]));
        b.close();
        if words.shell == Shell::Terminal {
            b.text(Run::Plain, b" ");
        }
        words.text(b, Word::ChatsNoRepositoryLine, &[Hole::Name(project_name(root, words))]);
        b.close();
        crate::bindings::link(
            b,
            &words.say(Word::ForgeAdopt, &[]),
            bindings.insert(Act::Go { address: Address::Adopt { project } }),
        );
        b.style(look::CHATS_ACT);
        words.text(b, Word::ForgeAdopt, &[]);
        b.close();
        b.close();
    }
}

fn filters(b: &mut Builder, words: &Words, bindings: &mut Bindings, selected: ChatsFilter, live: Option<usize>) {
    b.open(Role::Slot);
    b.style(match words.shell {
        Shell::Browser => look::WORK_FILTERS,
        Shell::Terminal => look::FILTERS,
    });
    for (filter, word) in [
        (ChatsFilter::All, Word::AllChats),
        (ChatsFilter::Live, Word::LiveChats),
        (ChatsFilter::Closed, Word::ClosedChats),
    ] {
        let name = match (filter, live) {
            (ChatsFilter::Live, Some(live)) => live_count(words, live),
            (ChatsFilter::Live, None) | (ChatsFilter::All | ChatsFilter::Closed, Some(_) | None) => {
                words.say(word, &[])
            }
        };
        b.open(Role::Button);
        b.name(&name);
        if words.shell == Shell::Browser {
            b.style(look::WORK_CHIP);
        }
        if selected == filter {
            b.state(State::Pressed);
            if words.shell == Shell::Browser {
                b.style(look::WORK_CURRENT);
            }
        }
        b.bind(bindings.insert(Act::ChatFilter { filter }));
        b.close();
    }
    b.close();
}

fn live_count(words: &Words, live: usize) -> Box<[u8]> {
    words.say(Word::ChatsLiveCount, &[Hole::Number(u64::try_from(live).expect("chat count fits u64"))])
}

fn browser_list(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    chats: &Chats,
    live: &[TaskLine],
) {
    let refused = if chats.filter == ChatsFilter::Closed { None } else { chats.too_large(root.client()) };
    if let Some(refused) = refused {
        crate::common::too_large::part(b, words, &words.say(Word::YourChats, &[]), refused);
    }
    let show_live = chats.filter != ChatsFilter::Closed && !live.is_empty();
    let closed = chats.closed_rows();
    let show_closed = chats.filter != ChatsFilter::Live && !closed.is_empty();
    if show_live {
        section(b, root, words, bindings, times, live, false);
    }
    if show_closed {
        section(b, root, words, bindings, times, closed, true);
    }
    if !show_live && !show_closed && refused.is_none() {
        if chats.known(root.client()) {
            empty(b, words);
        } else {
            let reading = words.say(Word::ChatsReading, &[]);
            b.open(Role::Status);
            b.style(look::EMPTY);
            b.name(&reading);
            b.text(Run::Plain, &reading);
            b.close();
        }
    }
    // Reconciliation can leave a closed page empty even with an older cursor.
    if !show_closed && chats.filter != ChatsFilter::Live && chats.more_closed() {
        b.open(Role::Slot);
        b.style(look::CHATS_SECTION);
        more(b, words, bindings);
        b.close();
    }
}

fn section(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    rows: &[TaskLine],
    closed: bool,
) {
    let (title, byline, list) = if closed {
        (words.say(Word::ClosedChats, &[]), Word::ChatsClosedFirst, Word::ChatsClosedList)
    } else {
        (live_count(words, rows.len()), Word::ChatsLiveFirst, Word::ChatsLiveList)
    };
    b.open(Role::Region);
    b.style(look::CHATS_SECTION);
    b.name(&title);
    b.open(Role::Slot);
    b.style(look::CHATS_SECTION_HEAD);
    text(b, Role::Heading { level: 2 }, &title);
    text(b, Role::Paragraph, &words.say(byline, &[]));
    b.close();
    b.open(Role::List);
    b.style(look::CHATS_ROWS);
    b.name(&words.say(list, &[]));
    let me = root.pages().me(root.client());
    let mut ordered = Map::uncapped();
    for line in rows {
        let waits = !closed
            && match me {
                Some(me) => waits_on_person(line, me),
                None => false,
            };
        let _prior = ordered.insert((!waits, order(line, closed)), line).expect("ordered rows fit");
    }
    for (_, line) in &ordered {
        row(b, root, line, words, bindings, times);
    }
    b.close();
    if closed
        && let Some(chats) = root.pages().chats()
        && chats.more_closed()
    {
        more(b, words, bindings);
    }
    b.close();
}

fn empty(b: &mut Builder, words: &Words) {
    let empty = words.say(Word::ChatsNone, &[]);
    b.open(Role::Paragraph);
    b.name(&empty);
    b.style(look::EMPTY);
    b.text(Run::Plain, &empty);
    b.close();
}

fn more(b: &mut Builder, words: &Words, bindings: &mut Bindings) {
    b.open(Role::Button);
    b.style(look::CHATS_MORE);
    b.name(&words.say(Word::MoreClosedChats, &[]));
    b.bind(bindings.insert(Act::ClosedChats));
    b.close();
}

fn terminal_list(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings, times: &mut Times) {
    let Some(chats) = root.pages().chats() else { return };
    b.open(Role::Slot);
    b.style(look::CHATS_SECTION);
    b.open(Role::Slot);
    b.style(look::CHATS_SECTION_HEAD);
    filters(b, words, bindings, chats.filter, None);
    new_chat(b, words, bindings);
    b.close();
    let refused = if chats.filter == ChatsFilter::Closed { None } else { chats.too_large(root.client()) };
    if let Some(refused) = refused {
        crate::common::too_large::part(b, words, &words.say(Word::YourChats, &[]), refused);
    }
    let live = match chats.live(root.client()) {
        Some(live) if chats.filter != ChatsFilter::Closed => live.as_slice(),
        _ => &[],
    };
    let (closed, more) =
        if chats.filter == ChatsFilter::Live { (&[][..], false) } else { (chats.closed_rows(), chats.more_closed()) };
    if !live.is_empty() || !closed.is_empty() {
        b.open(Role::List);
        b.name(&words.say(Word::YourChats, &[]));
        b.style(look::CHATS_ROWS);
        // Merge the display order across the live list and the closed page,
        // without cloning documents. Only the previous key survives each selection.
        let mut previous = None;
        for _ in 0..live.len().checked_add(closed.len()).expect("chat rows fit") {
            let mut next: Option<&TaskLine> = None;
            for rows in [live, closed] {
                for line in rows {
                    let key = (line.ended_at.unwrap_or(line.last_activity), line.chip.task);
                    if let Some(previous) = previous
                        && !before(previous, key)
                    {
                        continue;
                    }
                    if let Some(chosen) = next
                        && !before(key, (chosen.ended_at.unwrap_or(chosen.last_activity), chosen.chip.task))
                    {
                        continue;
                    }
                    next = Some(line);
                }
            }
            let Some(chosen) = next else { break };
            row(b, root, chosen, words, bindings, times);
            previous = Some((chosen.ended_at.unwrap_or(chosen.last_activity), chosen.chip.task));
        }
        b.close();
    } else if refused.is_none() && chats.known(root.client()) {
        empty(b, words);
    }
    if more {
        self::more(b, words, bindings);
    }
    b.close();
}

fn before(a: (Wall, u64), b: (Wall, u64)) -> bool {
    a.0 > b.0 || (a.0 == b.0 && a.1 < b.1)
}

pub fn row(b: &mut Builder, root: &Domain, line: &TaskLine, words: &Words, bindings: &mut Bindings, times: &mut Times) {
    b.open(Role::Item);
    b.style(look::CHATS_ROW);
    if line.ended_at.is_some() || ended(&line.chip) {
        b.style(look::CHATS_ROW_ENDED);
    }
    b.key(skein_ui::Key { owner: look::owner(), kind: 10, a: line.chip.task, b: 0 });
    let me = root.pages().me(root.client());
    let asking = match me {
        Some(me) => temper_client_domain::pages::chats::asking(me, line.project, &line.chip.executor),
        None => false,
    };
    match words.shell {
        Shell::Browser => browser_row(b, root, line, words, bindings, times, asking),
        Shell::Terminal => terminal_row(b, root, line, words, bindings, times, asking),
    }
    if (line.ended_at.is_some() || ended(&line.chip)) && line.flags.retention == jig_client::contract::Retention::Kept {
        b.open(Role::Paragraph);
        b.style(look::DETAILS);
        let kept = words.say(Word::ChatKept, &[]);
        b.name(&kept);
        b.text(Run::Plain, &kept);
        b.close();
    }
    row_details(b, line, words, super::budgets(me));
    b.close();
}

fn browser_row(
    b: &mut Builder,
    root: &Domain,
    line: &TaskLine,
    words: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    asking: bool,
) {
    b.open(Role::Text);
    b.style(look::FLIGHT_TAG);
    b.style(if asking { look::FLIGHT_WAY_3 } else { look::FLIGHT_WAY_OTHER });
    b.run(Run::Plain, &words.say(if asking { Word::AskTab } else { Word::ChatKind }, &[]));
    b.close();
    b.open(Role::Slot);
    b.style(look::CHATS_NAME);
    let title = crate::shared::row_title(line.chip.title.bytes());
    crate::bindings::link(b, &title, bindings.insert(Act::Go { address: Address::Chat { task: line.chip.task } }));
    b.style(look::CHATS_LINE);
    b.text(Run::Plain, &title);
    b.close();
    context(b, root, line, words, bindings);
    b.close();
    b.open(Role::Slot);
    b.style(look::CHATS_META);
    let age = times.say(words, TimeForm::ShortSpan, line.ended_at.unwrap_or(line.last_activity));
    if age.is_empty() {
        inline(b, look::TIME, &words.say(Word::ChatAgeNow, &[]));
    } else {
        inline(b, look::TIME, &age);
    }
    if line.ended_at.is_none()
        && !ended(&line.chip)
        && let Some(me) = root.pages().me(root.client())
    {
        row_state(b, root, line, words, me);
    }
    b.close();
}

fn terminal_row(
    b: &mut Builder,
    root: &Domain,
    line: &TaskLine,
    words: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    asking: bool,
) {
    b.open(Role::Slot);
    b.open(Role::Slot);
    let number = words.say(Word::Chat, &[Hole::Number(line.chip.task)]);
    crate::bindings::link(b, &number, bindings.insert(Act::Go { address: Address::Chat { task: line.chip.task } }));
    b.text(Run::Plain, &number);
    if asking {
        words.text(b, Word::ToolSeparator, &[]);
        words.text(b, Word::Asking, &[]);
    }
    b.close();
    context(b, root, line, words, bindings);
    b.close();
    b.open(Role::Paragraph);
    if let Some(me) = root.pages().me(root.client()) {
        row_state(b, root, line, words, me);
    }
    words.text(b, Word::ToolSeparator, &[]);
    inline(b, look::TIME, &times.say(words, TimeForm::Span, line.ended_at.unwrap_or(line.last_activity)));
    b.close();
    b.close();
    let title = crate::shared::row_title(line.chip.title.bytes());
    text(b, Role::Paragraph, &title);
}

fn context(b: &mut Builder, root: &Domain, line: &TaskLine, words: &Words, bindings: &mut Bindings) {
    let Some(chats) = root.pages().chats() else { return };
    if let Some(title) = chats.documents.get(&line.chip.task) {
        let slug = temper_client_domain::pages::chat::document::slug(title.bytes());
        match words.shell {
            Shell::Browser => {
                b.open(Role::Slot);
                b.style(look::CHATS_INSIDE);
                b.name(&words.say(Word::ChatRowWrites, &[Hole::Name(slug.clone())]));
                words.text(b, Word::ChatRowWritesPrefix, &[]);
                b.text(Run::Code, &words.say(Word::ChatRowFilename, &[Hole::Name(slug)]));
                b.close();
            }
            Shell::Terminal => {
                words.text(b, Word::ToolSeparator, &[]);
                words.text(b, Word::ChatRowWrites, &[Hole::Name(slug)]);
            }
        }
    }
    if let Some(goal) = Chats::goal_from(root.forge(), line.project, line.chip.task)
        && let Some(chip) = chats.goal_chip(root.client(), goal)
    {
        let address = match words.shell {
            Shell::Browser => {
                b.open(Role::Slot);
                b.style(look::CHATS_INSIDE);
                Address::Work { task: goal }
            }
            Shell::Terminal => {
                words.text(b, Word::ToolSeparator, &[]);
                Address::Task { task: goal }
            }
        };
        words.text(b, Word::ChatRowGoal, &[]);
        let title = crate::shared::row_title(chip.title.bytes());
        crate::bindings::link(b, &title, bindings.insert(Act::Go { address }));
        b.text(Run::Plain, &title);
        b.close();
        if words.shell == Shell::Browser {
            b.close();
        }
    }
}

fn row_state(b: &mut Builder, root: &Domain, line: &TaskLine, words: &Words, me: &jig_client::contract::Me) {
    let (token, mut name) = crate::common::chats::chats_row_state(root, line, me, words);
    b.open(Role::Status);
    b.style(token);
    if waits_on_person(line, me) {
        b.style(look::STATE_NEEDS);
    }
    if words.shell == Shell::Browser
        && let Some(first) = name.first_mut()
    {
        first.make_ascii_lowercase();
    }
    b.name(&name);
    b.text(Run::Plain, &name);
    b.close();
}

fn row_details(b: &mut Builder, line: &TaskLine, words: &Words, budgets: Budgets) {
    let spend = budgets == Budgets::On;
    let delegates = line.chip.details.details.live_delegates;
    let show_delegates = line.ended_at.is_none() && !ended(&line.chip) && delegates > 0;
    if spend || show_delegates {
        b.open(Role::Paragraph);
        b.style(look::DETAILS);
        if spend {
            let said = words.say(Word::ChatRowSpend, &[Hole::Number(line.budget.numbers.spent)]);
            b.name(&said);
            b.text(Run::Plain, &said);
        }
        if show_delegates {
            if spend {
                words.text(b, Word::ToolSeparator, &[]);
            }
            let said = words.say(Word::ChatDelegates, &[Hole::Number(u64::from(delegates))]);
            if !spend {
                b.name(&said);
            }
            b.text(Run::Plain, &said);
        }
        b.close();
    }
}

/// A successful start/message is already represented by the conversation.
pub(crate) fn accepted(outcome: &jig_client::Outcome) -> bool {
    let jig_client::Outcome::Answered(jig_client::Answered::Jig(jig_client::contract::Answer::Done(_))) = outcome
    else {
        return false;
    };
    true
}

#[cfg(test)]
pub(crate) fn status(
    b: &mut Builder,
    chip: &jig_client::contract::Chip,
    (waits_on, delegates, run_wait): (
        &jig_client::contract::WaitsOn,
        Option<u32>,
        Option<&jig_client::contract::TaskRunWait>,
    ),
    (project, requester): (u32, jig_client::contract::Requester),
    wake: Option<&jig_client::contract::WakePolicy>,
    me: &jig_client::contract::Me,
    words: &Words,
) {
    let (token, name) = status_words(chip, (waits_on, delegates, run_wait), (project, requester), wake, me, words);
    b.open(Role::Status);
    b.style(token);
    b.name(&name);
    b.text(Run::Plain, &name);
    b.close();
}
