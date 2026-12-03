//! The composer, quiet line and lists (temper/docs/design/client/tui/pages/README.md, 1 and temper/docs/design/client/tui/box.md, The foot).
use super::{Binds, chat as conversation, copy, front, text, too_large, working};
use crate::{
    Event, Local, Tui, look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use jig_client::{Link, TooLarge};
use skein_lib::{
    List, Wall,
    bytes::{concat, copy_of},
};
use skein_ui::{Binding, Builder, Role, State, Style, phrases::Hole};
use temper_client_domain::{
    Domain,
    pages::{Act, chat, chat_name, chats, needs::Count, terminal::Command},
};
use temper_client_view_parts::shared::{self, TerminalWord};
use temper_client_view_words::words::Word as Shared;

pub(crate) mod lists;
mod notes;
pub(crate) use notes::{Notes, draw_link_note, draw_notes, draw_other_notes, read_notes};

#[derive(Debug)]
#[expect(clippy::struct_excessive_bools, reason = "independent view facts read from the root, not a lifecycle")]
pub(crate) struct Foot {
    pub talk_name: Option<Box<[u8]>>,
    pub talk_session: Option<Box<[u8]>>,
    pub tick: Option<Wall>,
    pub rule: Option<Rule>,
    pub task_refusal: Option<(u64, TooLarge)>,
    pub state: Box<[u8]>,
    pub style: Style,
    pub composer: Option<Composer>,
    pub working: working::Row,
    pub project: Option<Box<[u8]>>,
    pub own_change: Option<Box<[u8]>>,
    pub paused: bool,
    pub calls: Calls,
    pub pause: bool,
    pub session: bool,
    pub launchpad: bool,
    pub needs: Count,
    pub notice: Option<Box<[u8]>>,
    pub notice_in_list: bool,
    pub offer_hint: Option<(u64, Box<[u8]>)>,
    pub offer_refusal: Option<Box<[u8]>>,
    pub box_start: Option<Box<[u8]>>,
    pub box_state: Option<(Box<[u8]>, Style)>,
    pub playground: bool,
    pub closed: Option<Box<[u8]>>,
    pub columns: u16,
    pub pane: Option<chat::document::Mode>,
    pub goal: Option<Box<[u8]>>,
    pub goal_refusal: Option<TooLarge>,
    pub list: Option<Options>,
    pub projects_open: bool,
    pub project_tick: Option<Wall>,
    pub row_close: bool,
    pub renaming: bool,
    pub reply: Box<[Event]>,
}
impl Foot {
    pub(super) const fn projects_open(&self) -> bool {
        self.projects_open && self.list.is_some() && self.composer.is_some()
    }

    pub(super) fn tick(&self) -> Option<Wall> {
        if self.projects_open() { [self.tick, self.project_tick].into_iter().flatten().min() } else { self.tick }
    }

    pub(super) fn escape_pauses(&self) -> bool {
        self.pause && self.list.is_none() && self.reply.is_empty()
    }
}
#[derive(Debug)]
pub(crate) enum Calls {
    None,
    Folded,
    Shown,
}
#[derive(Debug)]
pub(crate) struct Rule {
    pub project: Box<[u8]>,
    pub title: Box<[u8]>,
    pub task: Option<u64>,
    pub place: Box<[u8]>,
}
#[derive(Debug)]
pub(crate) struct Composer {
    pub name: Box<[u8]>,
    pub placeholder: Box<[u8]>,
    pub value: Box<[u8]>,
    pub written: u64,
    pub focus: u64,
    pub refusal: Option<Box<[u8]>>,
}
#[derive(Debug)]
pub(crate) struct Options {
    pub style: Style,
    pub head: Option<Box<[u8]>>,
    pub close_work: Box<[Box<[u8]>]>,
    pub why: Option<Box<[u8]>>,
    pub name: Box<[u8]>,
    pub items: Box<[OptionItem]>,
    pub escape: Event,
}
#[derive(Debug)]
pub(crate) struct OptionItem {
    pub name: Box<[u8]>,
    pub words: Box<[u8]>,
    pub side: Box<[u8]>,
    pub selected: bool,
    pub disabled: bool,
    pub event: Event,
}
fn state(tui: &Tui, root: &Domain) -> (Shared, Style) {
    if super::starting::shown(root, tui) {
        return (Shared::Connecting, look::WAITING);
    }
    match root.client().link().state {
        Link::Live => {
            if root.pages().me(root.client()).is_some() {
                (Shared::Live, look::LIVE)
            } else {
                (Shared::Connecting, look::WAITING)
            }
        }
        Link::Starting => (Shared::Connecting, look::WAITING),
        Link::Offline => (Shared::Offline, look::DOWN),
        Link::OutOfDate => (Shared::OutOfDate, look::DOWN),
        Link::SignedOut => {
            if tui.local() == Local::Signing {
                (Shared::Connecting, look::WAITING)
            } else {
                (Shared::SignedOut, look::DOWN)
            }
        }
    }
}

#[expect(clippy::manual_map, reason = "the step subset spells out optional wording without closures")]
#[expect(clippy::too_many_lines, reason = "the foot and launchpad retain their existing section layout")]
pub(crate) fn read(root: &Domain, tui: &Tui, words: &Words, wall: Wall) -> Foot {
    let (state, style) = state(tui, root);
    let chat = root.pages().chat();
    let talking = match chat {
        Some(chat) => chat.talk(),
        None => None,
    };
    let talk_name = match talking {
        Some(talking) => Some(super::talk::name(talking, words)),
        None => None,
    };
    let task = match chat {
        Some(chat) => chat.task(root.client()),
        None => None,
    };
    let project = match task {
        Some(task) => Some(task.project),
        None => root.pages().project(),
    };
    let rename = root.pages().chat_name();
    let value = if let Some(name) = rename {
        copy_of(name.words())
    } else {
        match chat {
            Some(chat) => copy_of(&chat.words),
            None => match root.pages().chats() {
                Some(chats) => copy_of(&chats.words),
                None => copy_of(tui.command_words()),
            },
        }
    };
    let paused = match (task, root.pages().me(root.client())) {
        (Some(task), Some(me)) => chat::paused(&task.chip, me),
        (Some(_), None) | (None, Some(_) | None) => false,
    };
    let session = match (task, root.pages().me(root.client())) {
        (Some(task), Some(me)) => chats::drafting(me, task.project, &task.chip.executor),
        (Some(_), None) | (None, Some(_) | None) => false,
    };
    let ended = match task {
        Some(task) => task.result.is_some() || chats::ended(&task.chip),
        None => false,
    };
    let place = tui.place();
    let place_words = match place {
        Some(command) => crate::words::place(command),
        None => None,
    };
    let project_name = project_name(root, project);
    let placeholder = if let Some(name) = rename {
        words.say(Word::RenamePlaceholder, &[Hole::Number(name.task())])
    } else if let Some((_title, placeholder)) = place_words {
        words.say(placeholder, &[])
    } else if let Some(talking) = talking {
        words.say(
            if talking.open().is_some() { Word::TalkReply } else { Word::TalkTo },
            &[Hole::Name(super::talk::name(talking, words))],
        )
    } else if chat.is_some() {
        words.say(if ended { Word::Ended } else { Word::ChatReply }, &[])
    } else if project.is_some()
        && let Some(name) = &project_name
    {
        words.say(Word::BoxStart, &[Hole::Name(name.clone())])
    } else {
        shared::say(words.view(), TerminalWord::Commands)
    };
    let composer_name = if rename.is_some() {
        Word::RenameCommand
    } else if let Some((title, _)) = place_words {
        title
    } else if chat.is_some() {
        Word::Message
    } else if project.is_some() {
        Word::NewChat
    } else {
        Word::AskTemper
    };
    let signing_in = root.client().link().state == Link::SignedOut && tui.local() != Local::Signing;
    let (mut list, projects_open, project_tick) = if signing_in {
        (None, false, None)
    } else if rename.is_some() {
        (front::quit(root, tui, words), false, None)
    } else {
        match lists::read(root, tui, words, &value, wall) {
            Some(lists::Read::Other(list)) => (Some(list), false, None),
            Some(lists::Read::Projects { list, tick }) => (Some(list), true, tick),
            None => (None, false, None),
        }
    };
    let pane = match chat {
        Some(chat) => chat.draft.is_some() || chat.writing,
        None => false,
    };
    let standing = if rename.is_some()
        || place.is_some()
        || signing_in
        || list.is_some()
        || !(session || pane || talking.is_some())
    {
        None
    } else {
        lists::reply(root, tui, words)
    };
    let mut reply = List::uncapped();
    if let Some(standing) = standing {
        for item in &standing.items {
            reply.push(item.event.clone()).expect("reply events fit memory");
        }
        if value.is_empty() {
            list = Some(standing);
        }
    }
    if rename.is_none() && place.is_none() && list.is_none() && value.is_empty() && !signing_in {
        list = lists::proposal(root, tui, words);
    }
    let in_chat = super::conversation_drawn(root, tui);
    if rename.is_none() && list.is_none() && value.is_empty() && in_chat {
        list = copy::list(root, tui, words);
    }
    let task_refusal = match chat {
        Some(chat) if in_chat && talking.is_none() => match chat.task_refusal(root.client()) {
            Some(refused) => Some((chat.task, refused)),
            None => None,
        },
        Some(_) | None => None,
    };
    let rule = if let Some((title, _placeholder)) = place_words {
        Some(Rule {
            project: project_name.clone().unwrap_or_default(),
            title: words.say(title, &[]),
            task: None,
            place: crate::place(tui.address(), tui.front() || tui.boxed()),
        })
    } else if talking.is_some() {
        None
    } else {
        match (chat, task) {
            (Some(chat), Some(task)) => {
                let mut project = Box::default();
                if let Some(me) = root.pages().me(root.client()) {
                    for item in &me.projects {
                        if item.project == task.project {
                            project = copy_of(item.name.bytes());
                            break;
                        }
                    }
                }
                Some(Rule {
                    project,
                    title: if task_refusal.is_some() {
                        words.view().say(Shared::Chat, &[Hole::Number(chat.task)])
                    } else {
                        conversation::cut(&shared::chat_heading(&task.chip), words)
                    },
                    task: if task_refusal.is_some() { None } else { Some(chat.task) },
                    place: crate::place(tui.address(), tui.front() || tui.boxed()),
                })
            }
            (Some(_), None) | (None, Some(_) | None) => None,
        }
    };
    let (state, style) = if let crate::Origin::Https { .. } = tui.address()
        && let Some(failed) = tui.handshake()
        && (state == Shared::Offline || state == Shared::SignedOut || state == Shared::Connecting)
    {
        let word = match failed {
            crate::Handshake::Untrusted => Word::TlsUntrusted,
            crate::Handshake::Expired => Word::TlsExpired,
            crate::Handshake::NotYetValid => Word::TlsNotYetValid,
            crate::Handshake::OtherName => Word::TlsOtherName,
            crate::Handshake::Failed => Word::TlsFailed,
        };
        (words.say(word, &[Hole::Name(crate::place(tui.address(), false))]), look::DOWN)
    } else {
        (words.view().say(state, &[]), style)
    };
    let notice_in_list = if let Some(crate::Notice::NoProject { words }) = tui.notice() {
        value.strip_prefix(crate::PROJECT_INPUT) == Some(words.as_ref())
    } else {
        false
    };
    Foot {
        projects_open,
        project_tick,
        row_close: root.pages().row_close_prepared(),
        renaming: rename.is_some(),
        talk_name,
        talk_session: match talking {
            Some(talking) => super::talk::session(talking, words, wall),
            None => None,
        },
        tick: match talking {
            Some(talking) => match talking.open() {
                Some(open) => Some(Wall::from_nanos(open.opened.as_nanos().saturating_add(
                    super::talk::minutes(open.opened, wall).saturating_add(1).saturating_mul(60_000_000_000),
                ))),
                None => None,
            },
            None => None,
        },
        rule,
        task_refusal,
        state: words.say(Word::State, &[Hole::Name(state)]),
        style,
        composer: if signing_in {
            None
        } else {
            Some(Composer {
                name: words.say(composer_name, &[]),
                placeholder,
                value,
                written: tui.box_written(),
                focus: tui.focus(),
                refusal: if rename.is_some() {
                    None
                } else if let Some(refusal) = tui.tell_refusal() {
                    Some(refusal.into())
                } else if root.pages().start().is_some() {
                    shared::start_goal_refusal(root, words.view())
                } else {
                    match shared::refusal(root, words.view()) {
                        Some(refusal) => Some(refusal),
                        None => proposal_refusal(root, words),
                    }
                },
            })
        },
        working: working::Row::Empty,
        notice: match tui.notice() {
            Some(notice) => Some(words.notice(notice)),
            None => None,
        },
        notice_in_list,
        offer_hint: if in_chat && rename.is_none() { copy::hint(root, tui, words) } else { None },
        offer_refusal: if in_chat && rename.is_none() { copy::refusal(root, tui, words) } else { None },
        box_start: if super::welcome::shown(root, tui)
            && !temper_client_domain::pages::welcome::signed_in(root)
            && !super::sign_in_drawn(root, tui)
            && (tui.local() == Local::Signing || super::landing(root))
        {
            front::start(tui)
        } else {
            None
        },
        box_state: front::box_state(tui, words),
        playground: front::playground(root, project),
        project: project_name,
        own_change: own_change(chat, words),
        paused,
        calls: if tui.calls_shown() && super::conversation_drawn(root, tui) { Calls::Shown } else { Calls::None },
        pause: rename.is_none() && talking.is_none() && shared::offered(root, task, Command::Pause),
        session,
        launchpad: place.is_none() && chat.is_none(),
        needs: match project {
            Some(project) => root.pages().needs().count(root.client(), root.forge().approvals(), project),
            None => Count::default(),
        },
        closed: if talking.is_none() && project.is_some() && root.pages().choice().context.is_some() {
            Some(shared::closed_line(root, task, words.view()))
        } else {
            None
        },
        columns: tui.columns(),
        pane: if place.is_some() {
            None
        } else {
            match chat {
                Some(chat) => super::pane::shown(chat, tui.columns()),
                None => None,
            }
        },
        goal_refusal: match chat {
            Some(chat) if in_chat => chat.goal_refusal(root.client()),
            Some(_) | None => None,
        },
        goal: if place.is_some() {
            None
        } else if super::goal_offered(root) {
            Some(words.say(Word::PaneGoal, &[]))
        } else {
            match chat {
                Some(chat) => match chat.goal_chip(root) {
                    Some(chip) => Some(
                        words.say(Word::PaneLinkedGoal, &[Hole::Name(conversation::cut(chip.title.bytes(), words))]),
                    ),
                    None => None,
                },
                None => None,
            }
        },
        list,
        reply: reply.into_boxed(),
    }
}

fn own_change(chat: Option<&chat::Chat>, words: &Words) -> Option<Box<[u8]>> {
    let chat::Copy::Held(copy) = chat?.copy() else { return None };
    let change = copy.change.as_ref()?;
    Some(concat(&[
        &words.view().say(Shared::Chat, &[Hole::Number(change.task)]),
        &words.say(Word::Separator, &[]),
        &change.state,
    ]))
}

fn proposal_refusal(root: &Domain, words: &Words) -> Option<Box<[u8]>> {
    let chat = root.pages().chat()?;
    chat.talk()?;
    for card in &chat.cards {
        if let Some(outcome) = &card.outcome
            && let Some(refusal) = shared::outcome_refusal(outcome, words.view())
        {
            return Some(refusal);
        }
    }
    None
}
pub(super) fn project_name(root: &Domain, number: Option<u32>) -> Option<Box<[u8]>> {
    let me = root.pages().me(root.client())?;
    let number = match number {
        Some(number) => number,
        None => me.projects.get(0)?.project,
    };
    for project in &me.projects {
        if project.project == number {
            return Some(copy_of(project.name.bytes()));
        }
    }
    None
}
#[expect(clippy::disallowed_methods, reason = "display widths read characters from validated UTF-8 view words")]
pub(super) fn width(bytes: &[u8]) -> u32 {
    let mut columns = 0_u32;
    for character in core::str::from_utf8(bytes).expect("view words are UTF-8").chars() {
        columns = columns.saturating_add(u32::from(skein_ui_screen::width(character)));
    }
    columns
}
fn rule(b: &mut Builder, part: &Foot, words: &Words) {
    let Some(rule) = &part.rule else { return };
    let number = match rule.task {
        Some(task) => concat(&[b" ", &words.view().say(Shared::Chat, &[Hole::Number(task)])]),
        None => Box::default(),
    };
    let between = words.say(Word::Between, &[]);
    let on = words.say(Word::On, &[]);
    let title_width = width(&rule.title).saturating_add(width(&number)).saturating_add(6);
    let project_width = title_width.saturating_add(width(&rule.project)).saturating_add(width(&between));
    let full_width = project_width.saturating_add(width(&on)).saturating_add(width(&rule.place));
    let place = part.columns == 0 || full_width <= u32::from(part.columns);
    let project = part.columns == 0 || project_width <= u32::from(part.columns);
    b.open(Role::Heading { level: 1 });
    if project {
        rule_part(b, &rule.project, look::NAME);
        rule_part(b, &between, look::FAINT);
    }
    rule_part(b, &rule.title, look::NAME);
    rule_part(b, &number, look::HINT);
    if place {
        rule_part(b, &on, look::HINT);
        rule_part(b, &rule.place, look::ADDRESS);
    }
    b.close();
}
fn rule_part(b: &mut Builder, bytes: &[u8], paint: Style) {
    b.open(Role::Text);
    b.style(paint);
    b.style(look::RULE_TITLE);
    b.text(skein_ui::Run::Plain, bytes);
    b.close();
}
/// Right-hand parts, in the order they are dropped as the window narrows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum QuietPart {
    Calls,
    Goal,
    PaneKey,
    Keep,
}

fn right_width(right: &List<(Box<[u8]>, Style, QuietPart)>, separator: u32, keep_from: QuietPart) -> u32 {
    let mut total = 0_u32;
    let mut drawn = false;
    for (line, _style, part) in right {
        if *part >= keep_from {
            if drawn {
                total = total.saturating_add(separator);
            }
            total = total.saturating_add(width(line));
            drawn = true;
        }
    }
    total
}

#[expect(clippy::too_many_lines, reason = "the quiet line measures its ordered parts before dropping them by priority")]
fn quiet(b: &mut Builder, part: &Foot, words: &Words, row_keys: Option<Word>) {
    let separator = words.say(Word::Separator, &[]);
    let needing = if part.needs.count > 0 {
        words.say(
            if part.needs.cut { Word::NeedingCut } else { Word::Needing },
            &[Hole::Number(u64::from(part.needs.count))],
        )
    } else {
        Box::default()
    };
    let mut right = List::with_capacity(12);
    if let Some(notice) = &part.notice {
        right.push((copy_of(notice), look::SIGNAL, QuietPart::Keep)).expect("one notice fits");
    } else if let Some(keys) = row_keys {
        right.push((words.say(keys, &[]), look::HINT, QuietPart::Keep)).expect("one row hint fits");
    } else {
        if let Some(change) = &part.own_change {
            right.push((copy_of(change), look::HINT, QuietPart::Keep)).expect("quiet line parts fit");
        }
        if let Some((_, hint)) = &part.offer_hint {
            right.push((copy_of(hint), look::HINT, QuietPart::Keep)).expect("quiet line parts fit");
        }
        if let Some(start) = &part.box_start {
            right.push((copy_of(start), look::HINT, QuietPart::Keep)).expect("quiet line parts fit");
        }
        if let Some((state, style)) = &part.box_state {
            right.push((copy_of(state), *style, QuietPart::Keep)).expect("quiet line parts fit");
        }
        if part.playground {
            right.push((words.say(Word::Playground, &[]), look::HINT, QuietPart::Keep)).expect("quiet line parts fit");
        }
        if part.paused {
            right
                .push((shared::say(words.view(), TerminalWord::Paused), look::HINT, QuietPart::Keep))
                .expect("quiet line parts fit");
        }
        if let Some(mode) = part.pane {
            let (state, key) = match mode {
                chat::document::Mode::Chat => (Word::PaneFolded, Word::PaneOpens),
                chat::document::Mode::Split => (Word::PaneHalf, Word::PaneWidens),
                chat::document::Mode::Draft => (Word::PaneAll, Word::PaneFolds),
            };
            right.push((words.say(state, &[]), look::HINT, QuietPart::Keep)).expect("quiet line parts fit");
            right.push((words.say(key, &[]), look::HINT, QuietPart::PaneKey)).expect("quiet line parts fit");
            if let Some(line) = &part.goal {
                right.push((copy_of(line), look::HINT, QuietPart::Goal)).expect("quiet line parts fit");
            }
        }
        if let Some(session) = &part.talk_session {
            right.push((copy_of(session), look::HINT, QuietPart::Keep)).expect("quiet line parts fit");
        }
        let calls: &[Word] = match part.calls {
            Calls::None => &[],
            Calls::Folded => &[Word::CallsShow],
            Calls::Shown => &[Word::CallsShown, Word::CallsHide],
        };
        for word in calls {
            right.push((words.say(*word, &[]), look::HINT, QuietPart::Calls)).expect("quiet line parts fit");
        }
        if !needing.is_empty() {
            right.push((needing, look::SIGNAL, QuietPart::Keep)).expect("quiet line parts fit");
        }
    }
    let drafter = words.say(Word::Drafter, &[]);
    let mut left_width = width(&part.state);
    if let Some(name) = &part.talk_name {
        left_width = left_width.saturating_add(width(&separator)).saturating_add(width(name));
    }
    if part.session {
        left_width = left_width.saturating_add(width(&separator)).saturating_add(width(&drafter));
    }
    if let Some(project) = &part.project {
        left_width = left_width.saturating_add(width(project)).saturating_add(width(&separator));
    }
    let closed_width = match &part.closed {
        Some(closed) => width(closed).saturating_add(width(&separator)),
        None => 0,
    };
    let walk = words.say(Word::ToWalk, &[]);
    let walk_width = width(&walk).saturating_add(width(&separator));
    let room = if part.columns == 0 { u32::MAX } else { u32::from(part.columns) };
    let occupied = left_width.saturating_add(closed_width).saturating_add(4);
    let separator_width = width(&separator);
    let mut keep_from = QuietPart::Calls;
    let mut total = occupied.saturating_add(right_width(&right, separator_width, keep_from));
    for next in [QuietPart::Goal, QuietPart::PaneKey, QuietPart::Keep] {
        if total <= room {
            break;
        }
        keep_from = next;
        total = occupied.saturating_add(right_width(&right, separator_width, keep_from));
    }
    let narrow_notice = part.notice.is_some() && total > room;
    let walking = part.notice.is_none()
        && row_keys.is_none()
        && part.launchpad
        && part.needs.count > 0
        && total.saturating_add(walk_width) <= room;
    let closed = part.closed.is_some() && (total <= room || narrow_notice);
    b.open(Role::ContentInfo);
    b.region(look::BOTTOM);
    b.open(Role::Status);
    text(b, Role::Text, &part.state, Some(part.style));
    if narrow_notice {
        text(b, Role::Text, &separator, Some(look::FAINT));
        text(b, Role::Text, part.notice.as_deref().expect("narrow notice is present"), Some(look::SIGNAL));
    }
    if let Some(project) = &part.project {
        text(b, Role::Text, &separator, Some(look::FAINT));
        text(b, Role::Text, project, Some(look::HINT));
    }
    if let Some(name) = &part.talk_name {
        text(b, Role::Text, &separator, Some(look::FAINT));
        text(b, Role::Text, name, Some(look::HINT));
    }
    if part.session {
        text(b, Role::Text, &separator, Some(look::FAINT));
        text(b, Role::Text, &drafter, Some(look::HINT));
    }
    if closed {
        text(b, Role::Text, &separator, Some(look::FAINT));
        text(b, Role::Text, part.closed.as_deref().expect("closed line is present"), Some(look::HINT));
    }
    b.close();
    b.open(Role::Paragraph);
    if !narrow_notice {
        let mut drawn = false;
        for (line, style, part) in &right {
            if *part < keep_from {
                continue;
            }
            if drawn {
                let style = match part {
                    QuietPart::Goal | QuietPart::PaneKey => look::HINT,
                    QuietPart::Calls | QuietPart::Keep => look::FAINT,
                };
                text(b, Role::Text, &separator, Some(style));
            }
            text(b, Role::Text, line, Some(*style));
            drawn = true;
        }
    }
    if walking {
        text(b, Role::Text, &separator, Some(look::FAINT));
        text(b, Role::Text, &walk, Some(look::HINT));
    }
    b.close();
    b.close();
}

pub(crate) fn bottom(b: &mut Builder, state: &[u8], style: Style, words: &Words) {
    b.open(Role::ContentInfo);
    b.region(look::BOTTOM);
    text(b, Role::Status, state, Some(style));
    text(b, Role::Paragraph, &words.say(Word::QuitKeys, &[]), Some(look::HINT));
    b.close();
}

pub(crate) fn draw(
    b: &mut Builder,
    part: &Foot,
    words: &Words,
    binds: &mut Binds,
    row_keys: Option<Word>,
) -> Option<Event> {
    let Some(composer) = &part.composer else {
        bottom(b, &part.state, part.style, words);
        return None;
    };
    b.open(Role::Form);
    b.open(Role::Region);
    b.region(look::BOX);
    rule(b, part, words);
    if let Some((task, refused)) = part.task_refusal {
        too_large(b, words, &words.view().say(Shared::Chat, &[Hole::Number(task)]), refused);
    }
    b.open(Role::TextArea);
    if row_keys.is_some() {
        b.style(look::HINT);
    }
    b.style(look::FIELD);
    b.name(&composer.name);
    b.state(State::SubmitsOnEnter);
    b.value(&composer.value, composer.written);
    if row_keys.is_none() {
        b.focus(composer.focus);
    }
    b.bind(Binding { owner: look::OWNER, token: super::BOX });
    if part.list.is_none() {
        b.placeholder(&composer.placeholder);
    }
    b.close();
    if let Some(refusal) = &composer.refusal {
        text(b, Role::Paragraph, refusal, Some(look::REFUSED));
    }
    b.close();
    let escape = if let Some(list) = &part.list {
        let signal = if part.notice_in_list { &part.notice } else { &part.offer_refusal };
        lists::draw(b, list, binds, signal.as_deref());
        Some(list.escape.clone())
    } else {
        if part.offer_refusal.is_some() || part.goal_refusal.is_some() {
            b.open(Role::Region);
            b.region(look::LIST);
            if let Some(line) = &part.offer_refusal {
                text(b, Role::Paragraph, line, Some(look::SIGNAL));
            }
            if let Some(refused) = part.goal_refusal {
                too_large(b, words, &words.view().say(Shared::Goal, &[]), refused);
            }
            b.close();
        }
        quiet(b, part, words, row_keys);
        part.renaming.then_some(Event::Act { act: Act::ChatName(chat_name::Act::Cancel) })
    };
    b.close();
    escape
}
