//! The composer, quiet line and lists (temper/docs/design/client/tui/pages/README.md, 1 and temper/docs/design/client/tui/box.md, The foot).
use super::{Binds, chat as conversation, copy, front, pane, text, too_large, waiting, working};
use crate::{
    Event, Local, Tui, look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use jig_client::{Link, TooLarge, contract as c};
use skein_lib::{
    List, Wall,
    bytes::{concat, copy_of},
};
use skein_ui::{Binding, Builder, Role, State, Style, phrases::Hole};
use temper_client_domain::{
    Domain,
    pages::{Act, chat, chat_name, chats, needs::Count, rail, terminal::Command},
};
use temper_client_view_parts::shared::{self, TerminalWord};
use temper_client_view_words::words::Word as Shared;

pub(super) mod files;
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
    pub path_prompt: Option<files::Prompt>,
    pub attachments: Option<files::Attached>,
    pub download: Option<(Box<[u8]>, Style)>,
    pub working: working::Row,
    pub waiting: Option<waiting::Row>,
    pub waiting_list: Option<waiting::list::Panel>,
    pub origin: crate::Origin,
    pub project: Option<Box<[u8]>>,
    pub own_change: Option<Box<[u8]>>,
    pub paused: bool,
    pub calls: Calls,
    pub pause: bool,
    pub launchpad: bool,
    pub needs: Count,
    pub notice: Option<Box<[u8]>>,
    pub notice_in_list: bool,
    pub offer_hint: Option<(u64, Box<[u8]>)>,
    pub offer_status: Option<(Box<[u8]>, Style)>,
    pub box_start: Option<Box<[u8]>>,
    pub box_state: Option<(Box<[u8]>, Style)>,
    pub closed: Option<Box<[u8]>>,
    pub columns: u16,
    pub pane: Option<chat::document::Mode>,
    pub copy_pane: Option<pane::changes::Quiet>,
    pub goal_refusal: Option<TooLarge>,
    pub list: Option<Options>,
    pub projects_open: bool,
    pub project_tick: Option<Wall>,
    pub row_close: bool,
    pub renaming: bool,
    pub reply: Box<[Event]>,
}
impl Foot {
    pub(super) fn followed_changes(&mut self, chat: &conversation::Chat, follows_end: bool) {
        if self.pane == Some(chat::document::Mode::Chat)
            && self.copy_pane.is_some()
            && follows_end
            && chat.recent_changes
        {
            self.pane = None;
            self.copy_pane = None;
        }
    }

    pub(super) fn carry_on(&mut self, words: &Words) {
        if !self.renaming
            && self.path_prompt.is_none()
            && let Some(composer) = &mut self.composer
        {
            composer.placeholder = words.say(Word::CarryOnReply, &[]);
        }
    }

    pub(super) const fn path_prompt(&self) -> bool {
        self.path_prompt.is_some()
    }

    pub(super) const fn projects_open(&self) -> bool {
        self.projects_open && self.list.is_some() && self.composer.is_some()
    }

    pub(super) fn tick(&self) -> Option<Wall> {
        let project = if self.projects_open() { self.project_tick } else { None };
        let waiting = if let Some(row) = &self.waiting { row.tick() } else { None };
        let standing = if let Some(list) = &self.waiting_list { list.tick() } else { None };
        [self.tick, project, waiting, standing].into_iter().flatten().min()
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
    pub kind: RuleKind,
    pub title: Box<[u8]>,
    pub context: Option<Box<[u8]>>,
}
#[derive(Debug)]
pub(crate) enum RuleKind {
    // /ask before its first words names a project here.
    Start { project: Box<[u8]> },
    Chat,
    Talk,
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
    pub path: Option<Box<[u8]>>,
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
    let name = root.pages().chat_name();
    let renaming = name.is_some();
    let rename = if chat.is_some() { name } else { None };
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
    let ended = match task {
        Some(task) => task.result.is_some() || chats::ended(&task.chip),
        None => false,
    };
    let place = tui.place();
    let place_words = match place {
        Some(place) => Some(crate::words::place(place)),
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
    } else if renaming {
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
    let in_chat = super::conversation_drawn(root, tui);
    let attachments = if in_chat && !renaming { files::attached(chat, words) } else { None };
    let file_input = tui.file_input().is_some();
    let standing =
        if rename.is_some() || place.is_some() || signing_in || list.is_some() || file_input || attachments.is_some() {
            None
        } else {
            lists::reply(root, tui, words, wall, pane || talking.is_some())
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
    if rename.is_none()
        && place.is_none()
        && list.is_none()
        && value.is_empty()
        && !signing_in
        && !file_input
        && attachments.is_none()
    {
        list = lists::proposal(root, tui, words);
    }
    if rename.is_none() && list.is_none() && value.is_empty() && in_chat && !file_input && attachments.is_none() {
        list = copy::list(root, tui, words);
    }
    let task_refusal = match chat {
        Some(chat) if in_chat && talking.is_none() => match chat.task_refusal(root.client()) {
            Some(refused) => Some((chat.task, refused)),
            None => None,
        },
        Some(_) | None => None,
    };
    let picker = talking.is_none()
        && project.is_some()
        && root.pages().choice().context.is_some()
        && (chat.is_none() || (task.is_some() && task_refusal.is_none()));
    let fixed_model = in_chat
        && talking.is_none()
        && task_refusal.is_none()
        && match task {
            Some(task) => task.llm.is_some(),
            None => false,
        };
    let title = if let Some((title, _placeholder)) = place_words {
        Some((RuleKind::Start { project: project_name.clone().unwrap_or_default() }, words.say(title, &[])))
    } else if let Some(name) = &talk_name {
        Some((RuleKind::Talk, conversation::cut(name, words)))
    } else {
        chat_title(chat, task, task_refusal.is_some(), words)
    };
    let rule = if let Some((kind, title)) = title {
        let context = match kind {
            RuleKind::Start { .. } => None,
            RuleKind::Chat | RuleKind::Talk => match chat {
                Some(chat) => context(chat, words),
                None => None,
            },
        };
        Some(Rule { kind, title, context })
    } else {
        None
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
    } else if state == Shared::Live && shared::behind(root) {
        (
            concat(&[
                &words.view().say(state, &[]),
                &words.say(Word::Separator, &[]),
                &words.view().say(Shared::Behind, &[]),
            ]),
            style,
        )
    } else {
        (words.view().say(state, &[]), style)
    };
    let notice_in_list = if let Some(crate::Notice::NoProject { words }) = tui.notice() {
        value.strip_prefix(crate::PROJECT_INPUT) == Some(words.as_ref())
    } else {
        false
    };
    let pane = if place.is_none() {
        match chat {
            Some(chat) => pane::shown(chat, tui.columns()),
            None => None,
        }
    } else {
        None
    };
    let copy_pane = if let Some(chat) = chat
        && let Some(mode) = pane
    {
        pane::changes::quiet(root, chat, mode, words)
    } else {
        None
    };
    let offer_hint = if in_chat && rename.is_none() && !file_input && attachments.is_none() {
        copy::hint(root, tui, words)
    } else {
        None
    };
    let (offer_status, offer_tick) = if in_chat && rename.is_none() {
        if let Some((line, next)) = copy::accepting(root, words, wall) {
            (Some((line, look::NOTE)), next)
        } else {
            (if let Some(line) = copy::refusal(root, tui, words) { Some((line, look::SIGNAL)) } else { None }, None)
        }
    } else {
        (None, None)
    };
    let talk_tick =
        if let Some(talking) = talking
            && let Some(open) = talking.open()
        {
            Some(Wall::from_nanos(open.opened.as_nanos().saturating_add(
                super::talk::minutes(open.opened, wall).saturating_add(1).saturating_mul(60_000_000_000),
            )))
        } else {
            None
        };
    Foot {
        projects_open,
        project_tick,
        row_close: root.pages().row_close_prepared(),
        renaming,
        talk_name,
        talk_session: match talking {
            Some(talking) => super::talk::session(root, talking, words, wall),
            None => None,
        },
        tick: [talk_tick, offer_tick].into_iter().flatten().min(),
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
                } else {
                    match shared::refusal(root, words.view()) {
                        Some(refusal) => Some(refusal),
                        None => file_refusal(chat, words).or(proposal_refusal(root, words)),
                    }
                },
            })
        },
        path_prompt: files::prompt(tui, chat, words),
        attachments,
        download: match chat {
            Some(chat) => conversation::files::status(chat, words),
            None => None,
        },
        working: working::Row::Empty,
        waiting: None,
        waiting_list: None,
        origin: tui.address().clone(),
        notice: match tui.notice() {
            Some(notice) => Some(words.notice(notice)),
            None => match root.terminal_change_refused() {
                Some(task) => Some(words.say(Word::NoChange, &[Hole::Number(task)])),
                None => None,
            },
        },
        notice_in_list,
        offer_hint,
        offer_status,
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
        project: project_name,
        own_change: own_change(chat, words),
        paused,
        calls: if tui.calls_shown() && super::conversation_drawn(root, tui) { Calls::Shown } else { Calls::None },
        pause: rename.is_none() && talking.is_none() && shared::offered(root, task, Command::Pause),
        launchpad: place.is_none() && chat.is_none(),
        needs: match project {
            Some(project) => rail::count(root, project),
            None => Count::default(),
        },
        closed: if picker || fixed_model { Some(shared::closed_line(root, task, words.view())) } else { None },
        columns: tui.columns(),
        pane,
        copy_pane,
        goal_refusal: match chat {
            Some(chat) if in_chat => chat.goal_refusal(root.client()),
            Some(_) | None => None,
        },
        list,
        reply: reply.into_boxed(),
    }
}

fn chat_title(
    chat: Option<&chat::Chat>,
    task: Option<&c::Task>,
    refused: bool,
    words: &Words,
) -> Option<(RuleKind, Box<[u8]>)> {
    let chat = chat?;
    let title = if let Some(task) = task
        && !refused
    {
        conversation::cut(&shared::chat_heading(&task.chip), words)
    } else {
        words.view().say(Shared::Chat, &[Hole::Number(chat.task)])
    };
    Some((RuleKind::Chat, title))
}

fn context(chat: &chat::Chat, words: &Words) -> Option<Box<[u8]>> {
    let used = chat.thread.latest_usage()?;
    // The four counts are disjoint and their sum fits in u128.
    let used = u128::from(used.input)
        .saturating_add(u128::from(used.cached))
        .saturating_add(u128::from(used.cache_written))
        .saturating_add(u128::from(used.output));
    if used == 0 {
        return None;
    }
    if let Some(reference) = chat.thread.latest_context_reference()
        && reference != 0
    {
        let reference = u128::from(reference);
        let half = reference.checked_div(2).expect("constant nonzero divisor");
        let percent = used.saturating_mul(100).saturating_add(half).checked_div(reference).expect("nonzero reference");
        let shown = u64::try_from(percent.min(100)).expect("capped at 100 percent");
        return Some(words.say(Word::ContextPercent, &[Hole::Number(shown)]));
    }
    if used == 1 {
        return Some(words.say(Word::ContextOneToken, &[]));
    }
    let count = match u64::try_from(used) {
        Ok(count) => temper_client_view_words::words::grouped(count),
        Err(_wide) => copy_of(skein_lib::WideDecimal::of(used).as_bytes()),
    };
    Some(words.say(Word::ContextTokens, &[Hole::Name(count)]))
}

fn own_change(chat: Option<&chat::Chat>, words: &Words) -> Option<Box<[u8]>> {
    let chat::Copy::Held(copy) = chat?.copy() else { return None };
    let change = copy.change.as_ref()?;
    if let Some(offer) = change.applying_repair {
        return Some(words.view().say(Shared::OfferRepairApplying, &[Hole::Number(u64::from(offer))]));
    }
    Some(concat(&[
        &words.view().say(Shared::Chat, &[Hole::Number(change.task)]),
        &words.say(Word::Separator, &[]),
        &change.state,
    ]))
}

fn file_refusal(chat: Option<&chat::Chat>, words: &Words) -> Option<Box<[u8]>> {
    for notice in chat?.attachment_notices() {
        match notice {
            chat::files::AttachmentNotice::NotSent { name, why } => {
                return Some(words.say(Word::FileSendRefused, &[Hole::Name(name.clone()), Hole::Name(why.clone())]));
            }
            chat::files::AttachmentNotice::Name { .. }
            | chat::files::AttachmentNotice::Past { .. }
            | chat::files::AttachmentNotice::Unread { .. }
            | chat::files::AttachmentNotice::Full { .. }
            | chat::files::AttachmentNotice::More { .. } => {}
        }
    }
    None
}

pub(super) fn change_page(root: &Domain, tui: &Tui, words: &Words, wall: Wall) -> Foot {
    let mut foot = read(root, tui, words, wall);
    let value = tui.command_words();
    if let Some(composer) = &mut foot.composer {
        composer.name = words.say(Word::Commands, &[]);
        composer.placeholder = shared::say(words.view(), TerminalWord::Commands);
        composer.value = copy_of(value);
        composer.refusal = None;
    }
    foot.list = lists::commands(root, tui, words, value);
    foot.rule = None;
    foot.task_refusal = None;
    foot.talk_name = None;
    foot.talk_session = None;
    foot.path_prompt = None;
    foot.attachments = None;
    foot.download = None;
    foot.own_change = None;
    foot.offer_hint = None;
    foot.offer_status = None;
    foot.goal_refusal = None;
    foot.pause = false;
    foot.paused = false;
    foot.closed = None;
    foot.launchpad = false;
    foot.renaming = false;
    foot.copy_pane = None;
    foot.pane = None;
    foot.calls = Calls::None;
    foot.needs = Count::default();
    foot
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
    let room = if part.columns == 0 { u32::MAX } else { u32::from(part.columns) };
    let mut title_width = width(&rule.title).saturating_add(6);
    b.open(Role::Heading { level: 1 });
    match &rule.kind {
        RuleKind::Start { project } => {
            let between = words.say(Word::Between, &[]);
            title_width = title_width.saturating_add(width(project)).saturating_add(width(&between));
            if title_width <= room {
                rule_part(b, project, look::NAME);
                rule_part(b, &between, look::FAINT);
            }
        }
        RuleKind::Talk => {
            let prefix = words.say(Word::TalkingWith, &[]);
            title_width = title_width.saturating_add(width(&prefix));
            rule_part(b, &prefix, look::HINT);
        }
        RuleKind::Chat => {}
    }
    rule_part(b, &rule.title, look::NAME);
    if let Some(context) = &rule.context {
        let separator = words.say(Word::Separator, &[]);
        if title_width.saturating_add(width(&separator)).saturating_add(width(context)) <= room {
            rule_part(b, &separator, look::FAINT);
            rule_part(b, context, look::HINT);
        }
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
    PaneKey,
    PaneScroll,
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
    let notice = if part.waiting_list.is_none() { part.notice.as_deref() } else { None };
    let mut right = List::with_capacity(13);
    if let Some(notice) = notice {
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
        if part.paused {
            right
                .push((shared::say(words.view(), TerminalWord::Paused), look::HINT, QuietPart::Keep))
                .expect("quiet line parts fit");
        }
        if let Some(pane) = &part.copy_pane {
            right.push((copy_of(&pane.line), look::HINT, QuietPart::Keep)).expect("quiet line parts fit");
            if pane.scroll {
                right
                    .push((words.say(Word::CopyScroll, &[]), look::HINT, QuietPart::PaneScroll))
                    .expect("quiet line parts fit");
            }
            right.push((words.say(pane.key, &[]), look::HINT, QuietPart::PaneKey)).expect("quiet line parts fit");
        } else if let Some(mode) = part.pane {
            let (state, key) = match mode {
                chat::document::Mode::Chat => (Word::PaneFolded, Word::PaneOpens),
                chat::document::Mode::Split => (Word::PaneHalf, Word::PaneWidens),
                chat::document::Mode::Draft => (Word::PaneAll, Word::PaneEitherFolds),
            };
            right.push((words.say(state, &[]), look::HINT, QuietPart::Keep)).expect("quiet line parts fit");
            let key = words.say(key, &[]);
            let keys = if mode == chat::document::Mode::Split {
                right
                    .push((words.say(Word::PaneScroll, &[]), look::HINT, QuietPart::PaneScroll))
                    .expect("quiet line parts fit");
                concat(&[&key, &separator, &words.say(Word::PaneEscFolds, &[])])
            } else {
                key
            };
            right.push((keys, look::HINT, QuietPart::PaneKey)).expect("quiet line parts fit");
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
    let mut left_width = width(&part.state);
    if let Some(name) = &part.talk_name {
        left_width = left_width.saturating_add(width(&separator)).saturating_add(width(name));
    }
    if let Some(project) = &part.project {
        left_width = left_width.saturating_add(width(project)).saturating_add(width(&separator));
    }
    let closed_width = match &part.closed {
        Some(closed) => width(closed).saturating_add(width(&separator)),
        None => 0,
    };
    let tab = words.say(Word::NeedsTab, &[]);
    let tab_width = width(&tab).saturating_add(width(&separator));
    let room = if part.columns == 0 { u32::MAX } else { u32::from(part.columns) };
    let occupied = left_width.saturating_add(closed_width).saturating_add(4);
    let separator_width = width(&separator);
    let mut keep_from = QuietPart::Calls;
    let mut total = occupied.saturating_add(right_width(&right, separator_width, keep_from));
    for next in [QuietPart::PaneKey, QuietPart::PaneScroll, QuietPart::Keep] {
        if total <= room {
            break;
        }
        keep_from = next;
        total = occupied.saturating_add(right_width(&right, separator_width, keep_from));
    }
    let narrow_notice = notice.is_some() && total > room;
    let tab_shown = notice.is_none()
        && row_keys.is_none()
        && part.launchpad
        && part.needs.count > 0
        && total.saturating_add(tab_width) <= room;
    let closed = part.closed.is_some() && (total <= room || narrow_notice);
    b.open(Role::ContentInfo);
    b.region(look::BOTTOM);
    b.open(Role::Status);
    text(b, Role::Text, &part.state, Some(part.style));
    if narrow_notice {
        text(b, Role::Text, &separator, Some(look::FAINT));
        text(b, Role::Text, notice.expect("narrow notice is present"), Some(look::SIGNAL));
    }
    if let Some(project) = &part.project {
        text(b, Role::Text, &separator, Some(look::FAINT));
        text(b, Role::Text, project, Some(look::HINT));
    }
    if let Some(name) = &part.talk_name {
        text(b, Role::Text, &separator, Some(look::FAINT));
        text(b, Role::Text, name, Some(look::HINT));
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
                    QuietPart::PaneKey | QuietPart::PaneScroll => look::HINT,
                    QuietPart::Calls | QuietPart::Keep => look::FAINT,
                };
                text(b, Role::Text, &separator, Some(style));
            }
            text(b, Role::Text, line, Some(*style));
            drawn = true;
        }
    }
    if tab_shown {
        text(b, Role::Text, &separator, Some(look::FAINT));
        text(b, Role::Text, &tab, Some(look::HINT));
    }
    b.close();
    b.close();
}

pub(super) fn files_notice(b: &mut Builder, root: &Domain, tui: &Tui, words: &Words, notice: &crate::Notice) {
    let (link, style) = state(tui, root);
    let state = words.say(Word::State, &[Hole::Name(words.view().say(link, &[]))]);
    let label = words.notice(notice);
    let narrow =
        tui.columns() != 0 && width(&state).saturating_add(width(&label)).saturating_add(4) > u32::from(tui.columns());
    b.open(Role::ContentInfo);
    b.region(look::BOTTOM);
    b.open(Role::Status);
    text(b, Role::Text, &state, Some(style));
    if narrow {
        text(b, Role::Text, &words.say(Word::Separator, &[]), Some(look::FAINT));
        text(b, Role::Text, &label, Some(look::SIGNAL));
    }
    b.close();
    if !narrow {
        text(b, Role::Paragraph, &label, Some(look::SIGNAL));
    }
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
    keys_shown: bool,
) -> Option<Event> {
    let Some(composer) = &part.composer else {
        bottom(b, &part.state, part.style, words);
        return None;
    };
    if let Some(waiting) = &part.waiting_list {
        waiting.draw(b, words);
    } else if let Some(waiting) = &part.waiting {
        waiting.draw(b);
    }
    b.open(Role::Form);
    b.open(Role::Region);
    b.region(look::BOX);
    rule(b, part, words);
    if let Some((line, style)) = &part.download {
        text(b, Role::Paragraph, line, Some(*style));
    }
    if let Some((task, refused)) = part.task_refusal {
        too_large(b, words, &words.view().say(Shared::Chat, &[Hole::Number(task)]), refused);
    }
    if let Some(prompt) = &part.path_prompt {
        prompt.title(b);
    } else if let Some(attached) = &part.attachments {
        attached.before(b);
    }
    b.open(Role::TextArea);
    if row_keys.is_some() {
        b.style(look::HINT);
    }
    b.style(look::FIELD);
    let (name, value) = match &part.path_prompt {
        Some(prompt) => prompt.field(),
        None => (composer.name.as_ref(), composer.value.as_ref()),
    };
    b.name(name);
    b.state(State::SubmitsOnEnter);
    b.value(value, composer.written);
    if row_keys.is_none() {
        b.focus(composer.focus);
    }
    b.bind(Binding { owner: look::OWNER, token: super::BOX });
    if part.list.is_none() && part.path_prompt.is_none() {
        b.placeholder(&composer.placeholder);
    }
    b.close();
    if let Some(prompt) = &part.path_prompt {
        prompt.draw(b);
    } else {
        if let Some(attached) = &part.attachments {
            attached.after(b);
        }
        if let Some(refusal) = &composer.refusal {
            text(b, Role::Paragraph, refusal, Some(look::REFUSED));
        }
    }
    b.close();
    let escape = if let Some(list) = &part.list {
        let status = match &part.offer_status {
            Some((line, style)) if !part.notice_in_list || *style == look::NOTE => Some((line.as_ref(), *style)),
            Some(_) | None => None,
        };
        let notice = if part.notice_in_list { part.notice.as_deref() } else { None };
        lists::draw(b, list, binds, status, notice);
        Some(list.escape.clone())
    } else {
        if part.offer_status.is_some() || part.goal_refusal.is_some() {
            b.open(Role::Region);
            b.region(look::LIST);
            if let Some((line, style)) = &part.offer_status {
                text(b, Role::Paragraph, line, Some(*style));
            }
            if let Some(refused) = part.goal_refusal {
                too_large(b, words, &words.view().say(Shared::Goal, &[]), refused);
            }
            b.close();
        }
        let key_hint = if keys_shown { Some(Word::KeysClose) } else { row_keys };
        quiet(b, part, words, key_hint);
        if part.path_prompt.is_some() {
            Some(Event::DismissFiles)
        } else if part.waiting_list.is_some() {
            Some(Event::Waiting { pick: None })
        } else {
            part.renaming.then_some(Event::Act { act: Act::ChatName(chat_name::Act::Cancel) })
        }
    };
    b.close();
    escape
}
