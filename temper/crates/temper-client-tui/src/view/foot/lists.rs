//! The first standing list (temper/docs/design/client/tui/pages/README.md and temper/docs/design/client/tui/box.md).
use super::{Binds, Event, OptionItem, Options, Words, look, text};
use crate::{
    Own, PROJECT_INPUT, Scheme, Tui, WalkStep,
    theme::ThemeChoice,
    view::{front, page_address},
    words::Word,
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{
    List, Wall,
    bytes::{concat, copy_of},
};
use skein_ui::{Builder, Role, State, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    pages::{
        Act,
        chat::Copy,
        choice, delegation, home, launchpad, needs, rail,
        terminal::{self, Command, Listing},
    },
    views::Part,
};
use temper_client_view_parts::{shared, views};
use temper_client_view_words::words::{TimeForm, Word as SharedWord};

pub(crate) const CURRENT_CHOICE: &[u8] = b" (current)";

pub(super) enum Read {
    Other(Options),
    Projects { list: Options, tick: Option<Wall> },
}

pub(super) fn read(root: &Domain, tui: &Tui, words: &Words, value: &[u8], wall: Wall) -> Option<Read> {
    if let Some(quit) = front::quit(root, tui, words) {
        return Some(Read::Other(quit));
    }
    match tui.file_input() {
        Some(crate::FileInput::Commands) => return Some(Read::Other(file_commands(root, tui, words))),
        Some(crate::FileInput::Path { .. } | crate::FileInput::Downloads { .. }) => return None,
        None => {}
    }
    if tui.talk_list() {
        return Some(Read::Other(talk(root, words)));
    }
    if tui.theme_list() {
        return Some(Read::Other(theme(tui, words)));
    }
    match walk(root, tui, words) {
        WalkPrompt::Ready(prompt) => return Some(Read::Other(*prompt)),
        WalkPrompt::Waiting => return None,
        WalkPrompt::Done => {}
    }
    if let Some(option) = copy_close(root, words) {
        return Some(Read::Other(option));
    }
    if let Some(confirmation) = shared::confirmation(root) {
        return Some(Read::Other(Options {
            style: look::OPTION,
            close_work: Box::default(),
            path: None,
            why: None,
            head: Some(copy_of(confirmation.head)),
            name: copy_of(confirmation.head),
            items: Box::new([
                OptionItem {
                    name: copy_of(confirmation.take),
                    words: Box::default(),
                    side: Box::default(),
                    selected: false,
                    disabled: false,
                    event: Event::Act { act: Act::Confirm },
                },
                OptionItem {
                    name: copy_of(confirmation.keep),
                    words: Box::default(),
                    side: Box::default(),
                    selected: false,
                    disabled: false,
                    event: Event::Act { act: Act::Cancel },
                },
            ]),
            escape: Event::Act { act: Act::Cancel },
        }));
    }
    if let Some(listing @ (Listing::Model | Listing::Effort | Listing::Speed)) = root.pages().listing() {
        return Some(Read::Other(picker(root, words, listing)));
    }
    if let Some(projects) = projects(root, tui, words, value, wall) {
        return Some(projects);
    }
    if let Some(commands) = commands(root, tui, words, value) {
        return Some(Read::Other(commands));
    }
    if let Some(commands) = bare_commands(root, tui, words, value) {
        return Some(Read::Other(commands));
    }
    if tui.place().is_some() || root.pages().chat().is_none() || !value.is_empty() {
        return None;
    }
    let chat = root.pages().chat()?;
    if chat.talk().is_some() || !chat.attachments().is_empty() {
        return None;
    }
    let question = shared::question(root, words.view())?;
    Some(Read::Other(question_list(question, tui.aside(), words)?))
}

fn picker(root: &Domain, words: &Words, listing: Listing) -> Options {
    let task = match root.pages().chat() {
        Some(chat) => chat.task(root.client()),
        None => None,
    };
    let choices = match listing {
        Listing::Model => shared::models(root, task, words.view()),
        Listing::Effort => shared::efforts(root, task, words.view()),
        Listing::Speed => shared::speeds(root, task, words.view()),
        Listing::Chats => unreachable!("only picker lists in the TUI"),
    };
    let mut items = List::with_capacity(u32::try_from(choices.len()).expect("choices fit"));
    for choice in choices {
        let act = if let Act::Choice(choice::Act::Model { index, account }) = choice.act {
            Act::Terminal(terminal::Act::ChooseModel { index, account })
        } else {
            choice.act
        };
        items
            .push(OptionItem {
                name: if choice.selected { concat(&[&choice.name, CURRENT_CHOICE]) } else { choice.name },
                words: choice.words,
                side: Box::default(),
                selected: choice.selected,
                disabled: false,
                event: Event::Act { act },
            })
            .expect("choices fit");
    }
    Options {
        style: look::OPTION,
        close_work: Box::default(),
        path: None,
        why: None,
        head: Some(copy_of(shared::list_head(listing))),
        name: copy_of(shared::list_head(listing)),
        items: items.into_boxed(),
        escape: Event::Dismiss,
    }
}

fn copy_close(root: &Domain, words: &Words) -> Option<Options> {
    let chat = root.pages().chat()?;
    let open = root.pages().confirmation()?;
    if open.act != c::ActKind::Cancel
        || open.object != c::ObjectKey::Task(chat.task)
        || open.sent.is_some()
        || chat.closing.is_none()
    {
        return None;
    }
    let Copy::Held(copy) = chat.copy() else { return None };
    let task = chat.task(root.client())?;
    let separator = words.say(Word::Separator, &[]);
    let mut work = List::with_capacity(task.delegates.len());
    for delegate in &task.delegates {
        if temper_client_domain::parts::copy_person_delegate(delegate) {
            continue;
        }
        let document = chat.delegation(root.client(), delegate.chip.task);
        let title = match document {
            Some(document) => delegation::facts(document).title,
            None => delegate.chip.title.bytes(),
        };
        let mut state = None;
        for started in &copy.started {
            if started.task == delegate.chip.task {
                state = Some(if let Some(milestone) = &started.milestone {
                    words.say(
                        Word::CopyCloseMilestone,
                        &[
                            Hole::Name(separator.clone()),
                            Hole::Number(u64::from(milestone.landed)),
                            Hole::Number(u64::from(milestone.goals)),
                        ],
                    )
                } else {
                    copy_of(&started.state)
                });
                break;
            }
        }
        let state = match (state, document) {
            (Some(state), _) => state,
            (None, Some(document)) => shared::delegation_line(document, words.view()).state,
            (None, None) => words.view().say_word(jig_client::words::Word::Phase(delegate.chip.phase), &[]),
        };
        work.push(concat(&[b"  ", title, &separator, &state])).expect("one line per delegate");
    }
    if work.is_empty() {
        return None;
    }
    let head = words.say(Word::CopyCloseHead, &[]);
    Some(Options {
        style: look::OPTION,
        head: Some(head.clone()),
        close_work: work.into_boxed(),
        path: None,
        why: None,
        name: head,
        items: Box::new([
            OptionItem {
                name: numbered(&words.say(Word::CopyCloseIt, &[]), 1, words),
                words: Box::default(),
                side: Box::default(),
                selected: false,
                disabled: false,
                event: Event::Act { act: Act::Confirm },
            },
            OptionItem {
                name: numbered(&words.say(Word::CopyKeepOpen, &[]), 2, words),
                words: Box::default(),
                side: Box::default(),
                selected: false,
                disabled: false,
                event: Event::Act { act: Act::Cancel },
            },
        ]),
        escape: Event::Act { act: Act::Cancel },
    })
}

/// A reply may stand behind typed words, but never behind another prompt.
pub(crate) fn reply(root: &Domain, tui: &Tui, words: &Words, wall: Wall, offer_choices: bool) -> Option<Options> {
    if shared::running(root, words.view(), wall).is_some() || shared::question(root, words.view()).is_some() {
        return None;
    }
    let (turn, text, newest) = crate::view::chat::read::last_reply(root)?;
    if tui.reply_aside() == Some(turn) {
        return None;
    }
    let mut items = List::uncapped();
    if offer_choices
        && newest
        && let Some(choices) = crate::reply_choices(text)
    {
        for choice in choices.choices {
            let number = u64::from(items.len()).checked_add(1).expect("choice number fits");
            items
                .push(OptionItem {
                    name: numbered(&choice.words, number, words),
                    words: choice.reason.unwrap_or_default(),
                    side: Box::default(),
                    selected: items.is_empty(),
                    disabled: false,
                    event: Event::Answer { words: choice.words },
                })
                .expect("reply choices fit memory");
        }
    } else {
        items.push(handoff(root, text, words)?).expect("one hand-off choice");
    }
    let number = u64::from(items.len()).checked_add(1).expect("else number fits");
    items
        .push(OptionItem {
            name: numbered(&words.say(Word::Else, &[]), number, words),
            words: Box::default(),
            side: Box::default(),
            selected: false,
            disabled: false,
            event: Event::ReplyAside { turn },
        })
        .expect("else fits memory");
    Some(Options {
        style: look::OPTION,
        close_work: Box::default(),
        path: None,
        why: None,
        head: None,
        name: words.say(Word::Reply, &[]),
        items: items.into_boxed(),
        escape: Event::ReplyAside { turn },
    })
}

fn handoff(root: &Domain, text: &[u8], words: &Words) -> Option<OptionItem> {
    let mut prompt = None;
    for part in views::parts(text).iter().rev() {
        match part {
            Part::Chat(bytes) => {
                prompt = Some(*bytes);
                break;
            }
            Part::Text(_) | Part::View(_) => {}
        }
    }
    let prompt = prompt?;
    let project = root.pages().chat()?.task(root.client())?.project;
    home::chat_repository(root, project)?;
    Some(OptionItem {
        name: numbered(&words.view().say(SharedWord::ChatHandoff, &[]), 1, words),
        words: Box::default(),
        side: Box::default(),
        selected: true,
        disabled: false,
        event: Event::Act { act: Act::ChatWith { project, words: copy_of(prompt) } },
    })
}

fn talk(root: &Domain, words: &Words) -> Options {
    let mut items = List::uncapped();
    let project = root.pages().project();
    let mut name = Box::default();
    if let Some(project) = project {
        name = super::project_name(root, Some(project)).unwrap_or_default();
        let areas = temper_client_domain::pages::team::areas(root, project);
        let shown = temper_client_domain::pages::team::shown_at(root, project, Wall::EPOCH);
        if let Some(facts) = shown.facts() {
            for role in &facts.roles {
                let held = crate::view::talk::areas(areas.as_ref(), role.task);
                items
                    .push(OptionItem {
                        name: role.name.clone(),
                        words: if held.is_empty() { role.now.clone().unwrap_or_default() } else { held },
                        side: Box::default(),
                        selected: items.is_empty(),
                        disabled: false,
                        event: Event::Act { act: Act::Go { address: Address::Talk { project, task: role.task } } },
                    })
                    .expect("roles fit memory");
            }
        }
    }
    let head = words.say(Word::TalkHead, &[Hole::Name(name)]);
    Options {
        style: look::OPTION,
        close_work: Box::default(),
        path: None,
        why: None,
        name: head.clone(),
        head: Some(head),
        items: items.into_boxed(),
        escape: Event::Dismiss,
    }
}
pub(crate) fn proposal(root: &Domain, tui: &Tui, words: &Words) -> Option<Options> {
    let chat = root.pages().chat()?;
    chat.talk()?;
    for card in &chat.cards {
        if tui.proposal_aside(&card.object) || card.key.is_some() {
            continue;
        }
        let Some(jig_client::contract::ReadValue::Proposal(proposal)) = &card.page else { continue };
        match jig_client::facts::offer(proposal.acts.as_slice(), jig_client::contract::ActKind::Accept) {
            Some(jig_client::contract::Admission::Allowed | jig_client::contract::Admission::Bounded { .. }) => {}
            Some(jig_client::contract::Admission::Refused(_) | jig_client::contract::Admission::Proposed { .. })
            | None => continue,
        }
        let Some(head) = shared::proposal_line(card, words.view()) else { continue };
        let object = card.object;
        return Some(Options {
            style: look::OPTION,
            close_work: Box::default(),
            path: None,
            why: None,
            name: head.clone(),
            head: Some(head),
            items: Box::new([
                OptionItem {
                    name: numbered(&words.say(Word::AcceptIt, &[]), 1, words),
                    words: Box::default(),
                    side: Box::default(),
                    selected: true,
                    disabled: false,
                    event: Event::Accept { object, revision: None },
                },
                OptionItem {
                    name: numbered(&words.say(Word::NotNow, &[]), 2, words),
                    words: Box::default(),
                    side: Box::default(),
                    selected: false,
                    disabled: false,
                    event: Event::Aside { object },
                },
            ]),
            escape: Event::Aside { object },
        });
    }
    None
}

// Another project (temper/docs/design/client/tui/pages/launchpad.md, 7).
pub(crate) fn other_projects<'a>(root: &'a Domain, tui: &Tui) -> Option<(u32, &'a [c::MeProject])> {
    let Address::Home { project } = *root.pages().address() else { return None };
    if tui.place().is_some() || crate::landing(root) {
        return None;
    }
    let me = root.pages().me(root.client())?;
    if me.projects.len() < 2 {
        return None;
    }
    Some((project, me.projects.as_slice()))
}

fn project_matches(name: &[u8], prefix: &[u8]) -> bool {
    match name.get(..prefix.len()) {
        Some(start) => start.eq_ignore_ascii_case(prefix),
        None => false,
    }
}

/// The first other project matching a whole `/project WORDS` send, or the unmatched words.
#[must_use]
pub fn project_choice(root: &Domain, tui: &Tui, value: &[u8]) -> Option<Result<u32, Box<[u8]>>> {
    let prefix = value.strip_prefix(PROJECT_INPUT)?;
    let (current, projects) = other_projects(root, tui)?;
    for project in projects {
        if project.project != current && project_matches(project.name.bytes(), prefix) {
            return Some(Ok(project.project));
        }
    }
    Some(Err(copy_of(prefix)))
}

fn projects(root: &Domain, tui: &Tui, words: &Words, value: &[u8], wall: Wall) -> Option<Read> {
    let prefix = value.strip_prefix(PROJECT_INPUT)?;
    let (current, projects) = other_projects(root, tui)?;
    let mut tick = None;
    let mut items = List::with_capacity(u32::try_from(projects.len()).expect("projects fit"));
    for project in projects {
        if project.project == current {
            continue;
        }
        let count = rail::count(root, project.project);
        let needing = if count.count == 0 {
            Box::default()
        } else {
            words.say(if count.cut { Word::NeedingCut } else { Word::Needing }, &[Hole::Number(u64::from(count.count))])
        };
        let activity = match launchpad::activity(root, project.project) {
            Some(Some(at)) => {
                let (dated, next) = words.view().time(TimeForm::Dated, at, wall);
                tick = [tick, next].into_iter().flatten().min();
                dated
            }
            Some(None) => words.say(Word::ProjectNothingYet, &[]),
            None => Box::default(),
        };
        let description = if needing.is_empty() {
            activity
        } else if activity.is_empty() {
            needing
        } else {
            concat(&[&needing, &words.say(Word::Separator, &[]), &activity])
        };
        let name = project.name.bytes();
        items
            .push(OptionItem {
                name: concat(&[PROJECT_INPUT, name]),
                words: description,
                side: Box::default(),
                selected: false,
                disabled: !project_matches(name, prefix),
                event: Event::Act { act: Act::Go { address: Address::Home { project: project.project } } },
            })
            .expect("projects counted");
    }
    Some(Read::Projects {
        list: Options {
            style: look::COMMAND,
            close_work: Box::default(),
            path: None,
            why: None,
            head: None,
            name: words.say(Word::Projects, &[]),
            items: items.into_boxed(),
            escape: Event::Dismiss,
        },
        tick,
    })
}

fn theme(tui: &Tui, words: &Words) -> Options {
    let mut items = List::with_capacity(3);
    for choice in ThemeChoice::ALL {
        let name = match choice {
            ThemeChoice::Auto => Word::ThemeAuto,
            ThemeChoice::Light => Word::ThemeLight,
            ThemeChoice::Dark => Word::ThemeDark,
        };
        let description = if choice == ThemeChoice::Auto {
            words.say(
                match tui.terminal_scheme() {
                    Some(Scheme::Light) => Word::ThemeAutoLight,
                    Some(Scheme::Dark) => Word::ThemeAutoDark,
                    None => Word::ThemeAutoNone,
                },
                &[],
            )
        } else {
            Box::default()
        };
        items
            .push(OptionItem {
                name: words.say(name, &[]),
                words: description,
                side: Box::default(),
                selected: choice == tui.theme_choice(),
                disabled: false,
                event: Event::Theme { choice: Some(choice) },
            })
            .expect("three theme choices");
    }
    Options {
        style: look::OPTION,
        close_work: Box::default(),
        path: None,
        why: None,
        head: Some(words.say(Word::ThemeHead, &[])),
        name: words.say(Word::ThemeHead, &[]),
        items: items.into_boxed(),
        escape: Event::Theme { choice: None },
    }
}

fn command_prefix(value: &[u8]) -> bool {
    value.starts_with(b"/") && crate::state::unbroken_word(value)
}

/// Before sign-in lands, a send presses the first matching row, or `/quit` for a whole `/exit`.
/// See temper/docs/design/client/tui/pages/README.md, 1, *Typed before the sign-in lands*.
#[must_use]
pub fn landing_command(root: &Domain, tui: &Tui, words: &Words, value: &[u8]) -> Option<Event> {
    if crate::sign_in_drawn(root, tui) {
        return None;
    }
    command_for_input(root, tui, words, value)
}

/// The first offered command matching composer input, in the order of the list.
#[must_use]
pub fn command_for_input(root: &Domain, tui: &Tui, words: &Words, value: &[u8]) -> Option<Event> {
    if value == crate::EXIT {
        return Some(Event::Command { command: Command::Exit });
    }
    if !value.starts_with(b"/") {
        return None;
    }
    if let Some(rest) = value.strip_prefix(b"/change ")
        && root.pages().project().is_some()
        && let Some(task) = skein_lib::bytes::decimal(rest.trim_ascii())
    {
        return Some(Event::OpenChange { task, known: false });
    }
    let prefix = command_prefix(value);
    for item in command_items(root, tui, words) {
        if prefix && item.name.starts_with(value) {
            return Some(item.event);
        }
        if let Event::Command { command: Command::New }
        | Event::Own { command: Own::Ask | Own::Project | Own::Rename | Own::Close } = item.event
            && let Some(rest) = value.strip_prefix(item.name.as_ref())
            && white_space(rest)
        {
            return Some(item.event);
        }
    }
    None
}

#[expect(clippy::disallowed_methods, reason = "the composer accepts Unicode white space after a command")]
fn white_space(value: &[u8]) -> bool {
    let Ok(value) = core::str::from_utf8(value) else { return false };
    for character in value.chars() {
        if !character.is_whitespace() {
            return false;
        }
    }
    true
}

pub(super) fn commands(root: &Domain, tui: &Tui, words: &Words, value: &[u8]) -> Option<Options> {
    if !command_prefix(value) {
        return None;
    }
    let mut items = command_items(root, tui, words);
    let mut matched = false;
    for item in &mut items {
        item.disabled = !item.name.starts_with(value);
        matched |= !item.disabled;
    }
    if !matched {
        return None;
    }
    Some(command_list(words, items, Event::Dismiss))
}

/// temper/docs/design/client/tui/pages/launchpad.md, 7, *Commands from a bare word*.
fn bare_commands(root: &Domain, tui: &Tui, words: &Words, value: &[u8]) -> Option<Options> {
    if tui.bare_word_aside() || !crate::state::bare_word(value) {
        return None;
    }
    let project = crate::state::home_project(root)?;
    if !super::super::page_drawn(root, tui) {
        return None;
    }
    let me = root.pages().me(root.client())?;
    let mut in_project = false;
    for seat in &me.projects {
        if seat.project == project {
            in_project = true;
            break;
        }
    }
    if !in_project {
        return None;
    }
    let offered = command_items(root, tui, words);
    let mut items = List::with_capacity(u32::try_from(offered.len()).expect("commands fit"));
    for mut item in offered {
        if let Some(name) = item.name.strip_prefix(b"/")
            && name.starts_with(value)
        {
            item.event = Event::Typed { value: item.name.clone() };
            items.push(item).expect("at most the offered commands");
        }
    }
    if items.is_empty() {
        return None;
    }
    Some(command_list(words, items.into_boxed(), Event::BareWordAside))
}

fn command_list(words: &Words, items: Box<[OptionItem]>, escape: Event) -> Options {
    Options {
        style: look::COMMAND,
        close_work: Box::default(),
        path: None,
        why: None,
        head: None,
        name: words.say(Word::Commands, &[]),
        items,
        escape,
    }
}
fn file_commands(root: &Domain, tui: &Tui, words: &Words) -> Options {
    let mut items = List::uncapped();
    for command in crate::offered_own(root, tui) {
        if command.is_file() {
            items.push(own_item(command, words)).expect("one item per file command");
        }
    }
    command_list(words, items.into_boxed(), Event::DismissFiles)
}

// Both the list and /help read this order, including front's /log before /quit.
pub(super) fn command_items(root: &Domain, tui: &Tui, words: &Words) -> Box<[OptionItem]> {
    let commands = crate::offered(root, words);
    let own = crate::offered_own(root, tui);
    let capacity = commands.len().checked_add(own.len()).expect("commands fit").checked_add(1).expect("log fits");
    let mut items = List::with_capacity(u32::try_from(capacity).expect("commands fit"));
    for command in &own {
        match command {
            Own::Talk | Own::Ask => {
                items.push(offered_item(*command, root, words)).expect("own commands counted");
            }
            Own::Project
            | Own::Waiting
            | Own::Send
            | Own::Files
            | Own::Web
            | Own::Change
            | Own::Rename
            | Own::Close
            | Own::SignIn
            | Own::Theme => {}
        }
    }
    for command in commands {
        if command == Command::Help {
            for command in &own {
                match command {
                    Own::Project
                    | Own::Waiting
                    | Own::Send
                    | Own::Files
                    | Own::Web
                    | Own::Change
                    | Own::Rename
                    | Own::Close
                    | Own::SignIn
                    | Own::Theme => {
                        items.push(offered_item(*command, root, words)).expect("own commands counted");
                    }
                    Own::Talk | Own::Ask => {}
                }
            }
        }
        if tui.front() && command == Command::Exit && (crate::landing(root) || root.pages().chat().is_none()) {
            items
                .push(OptionItem {
                    name: copy_of(crate::LOG_COMMAND),
                    words: words.say(Word::LogCommand, &[]),
                    side: Box::default(),
                    selected: false,
                    disabled: false,
                    event: Event::Log,
                })
                .expect("log counted");
        }
        items
            .push(OptionItem {
                name: copy_of(crate::command_name(command)),
                words: description(command, words, tui.front()),
                side: Box::default(),
                selected: false,
                disabled: false,
                event: Event::Command { command },
            })
            .expect("root commands counted");
    }
    items.into_boxed()
}
fn own_item(command: Own, words: &Words) -> OptionItem {
    let description = match command {
        Own::Close => copy_of(shared::description(Command::Close)),
        Own::Talk => words.say(Word::TalkCommand, &[]),
        Own::Ask => words.say(Word::AskTemper, &[]),
        Own::Project => words.say(Word::ProjectCommand, &[]),
        Own::Waiting => words.say(Word::WaitingCommand, &[]),
        Own::Send => words.say(Word::FileSendCommand, &[]),
        Own::Files => words.say(Word::FilesFromChat, &[]),
        Own::Web => words.say(Word::WebCommand, &[]),
        Own::Change => words.say(Word::ChangeCommand, &[]),
        Own::Rename => words.say(Word::RenameCommand, &[]),
        Own::SignIn => words.say(Word::SignInCommand, &[]),
        Own::Theme => words.say(Word::ThemeCommand, &[]),
    };
    OptionItem {
        name: copy_of(command.name()),
        words: description,
        side: Box::default(),
        selected: false,
        disabled: false,
        event: Event::Own { command },
    }
}
fn offered_item(command: Own, root: &Domain, words: &Words) -> OptionItem {
    let mut item = own_item(command, words);
    if command == Own::Change {
        let task = crate::view::change::own(root).expect("the chat's change is offered here");
        item.event = Event::OpenChange { task, known: true };
    }
    item
}
pub(super) enum WalkPrompt {
    Waiting,
    Ready(Box<Options>),
    Done,
}

pub(super) fn walk(root: &Domain, tui: &Tui, words: &Words) -> WalkPrompt {
    let Some(walk) = tui.walk() else { return WalkPrompt::Done };
    let mut picked = None;
    for prompt in shared::need_prompts(root, words.view()) {
        if walk.shown(&prompt.target) {
            continue;
        }
        if walk.first() == prompt.target {
            picked = Some(prompt);
            break;
        }
        if picked.is_none() {
            picked = Some(prompt);
        }
    }
    let Some(prompt) = picked else { return WalkPrompt::Done };
    if !prompt.ready {
        return WalkPrompt::Waiting;
    }
    let (name, address) = match prompt.act {
        shared::NeedAct::Answer(question) => {
            let mut list = question_options(question, words, Some((prompt.target, prompt.change)));
            list.path = prompt.path;
            list.why = prompt.why;
            return WalkPrompt::Ready(Box::new(list));
        }
        shared::NeedAct::Review { words, address } => (words, address),
        shared::NeedAct::Web => {
            let page = prompt.target.web_page(prompt.project);
            (words.say(Word::OpenOnWeb, &[]), page_address(root, tui.address(), &page))
        }
    };
    let mut items = List::with_capacity(3);
    items
        .push(OptionItem {
            name: numbered(&name, 1, words),
            words: Box::default(),
            side: Box::default(),
            selected: false,
            disabled: false,
            event: Event::Walk { target: prompt.target, step: WalkStep::Open { address } },
        })
        .expect("open counted");
    change_option(&mut items, prompt.change, words);
    next(&mut items, prompt.target, words);
    WalkPrompt::Ready(Box::new(Options {
        style: look::OPTION,
        close_work: Box::default(),
        path: prompt.path,
        why: prompt.why,
        name: prompt.line.words.clone(),
        head: Some(prompt.line.words),
        items: items.into_boxed(),
        escape: Event::EndWalk,
    }))
}
pub(crate) fn numbered(name: &[u8], number: u64, words: &Words) -> Box<[u8]> {
    super::notes::join(&[&words.say(Word::Numbered, &[Hole::Number(number)]), name])
}
fn change_option(items: &mut List<OptionItem>, task: Option<u64>, words: &Words) {
    let Some(task) = task else { return };
    items
        .push(OptionItem {
            name: numbered(&words.say(Word::ChangeCommand, &[]), u64::from(items.len()).saturating_add(1), words),
            words: Box::default(),
            side: Box::default(),
            selected: false,
            disabled: false,
            event: Event::OpenChange { task, known: true },
        })
        .expect("open the change counted");
}
fn next(items: &mut List<OptionItem>, target: shared::NeedTarget, words: &Words) {
    items
        .push(OptionItem {
            name: numbered(
                &words.say(Word::Next, &[]),
                u64::from(items.len()).checked_add(1).expect("next number fits"),
                words,
            ),
            words: Box::default(),
            side: Box::default(),
            selected: false,
            disabled: false,
            event: Event::Walk { target, step: WalkStep::Next },
        })
        .expect("next counted");
}
pub(super) fn description(command: Command, words: &Words, front: bool) -> Box<[u8]> {
    if command == Command::Exit {
        words.say(if front { Word::ExitFront } else { Word::Exit }, &[])
    } else {
        copy_of(shared::description(command))
    }
}
pub(crate) fn question_list(
    question: shared::Question,
    aside: Option<jig_client::contract::ObjectKey>,
    words: &Words,
) -> Option<Options> {
    if Some(question.object) == aside {
        return None;
    }
    Some(question_options(question, words, None))
}
fn question_options(
    question: shared::Question,
    words: &Words,
    walk: Option<(shared::NeedTarget, Option<u64>)>,
) -> Options {
    let mut items = List::with_capacity(
        u32::try_from(question.choices.len())
            .expect("parsed choices fit")
            .checked_add(3)
            .expect("else, change and next fit"),
    );
    for primary in [true, false] {
        for (index, choice) in question.choices.iter().enumerate() {
            let selected = Some(index) == question.primary;
            if selected != primary {
                continue;
            }
            let numbered = words.say(
                Word::Numbered,
                &[Hole::Number(u64::from(items.len()).checked_add(1).expect("choice number fits"))],
            );
            items
                .push(OptionItem {
                    name: super::notes::join(&[&numbered, &choice.words]),
                    words: Box::default(),
                    side: Box::default(),
                    selected,
                    disabled: false,
                    event: if let Some((target, _)) = walk {
                        Event::Walk { target, step: WalkStep::Choose { words: choice.words.clone() } }
                    } else {
                        Event::Act {
                            act: Act::Needs(needs::Act::Choose {
                                object: question.object,
                                words: choice.words.clone(),
                            }),
                        }
                    },
                })
                .expect("parsed choices fit");
        }
    }
    let numbered =
        words.say(Word::Numbered, &[Hole::Number(u64::from(items.len()).checked_add(1).expect("else number fits"))]);
    items
        .push(OptionItem {
            name: super::notes::join(&[&numbered, &words.say(Word::Else, &[])]),
            words: Box::default(),
            side: Box::default(),
            selected: false,
            disabled: false,
            event: Event::Aside { object: question.object },
        })
        .expect("else fits");
    if let Some((target, change)) = walk {
        change_option(&mut items, change, words);
        next(&mut items, target, words);
    }
    Options {
        style: look::OPTION,
        close_work: Box::default(),
        path: None,
        why: None,
        name: question.head.clone(),
        head: Some(question.head),
        items: items.into_boxed(),
        escape: if walk.is_some() { Event::EndWalk } else { Event::Aside { object: question.object } },
    }
}
pub(super) fn draw(
    b: &mut Builder,
    list: &Options,
    binds: &mut Binds,
    offer_status: Option<(&[u8], skein_ui::Style)>,
    notice: Option<&[u8]>,
) {
    b.open(Role::Region);
    b.region(look::LIST);
    if let Some((line, style)) = offer_status {
        text(b, Role::Paragraph, line, Some(style));
    }
    if let Some(line) = notice {
        text(b, Role::Paragraph, line, Some(look::SIGNAL));
    }
    if let Some(head) = &list.head {
        text(b, Role::Text, head, Some(look::LIST_HEAD));
    }
    for work in &list.close_work {
        text(b, Role::Text, work, Some(look::HINT));
    }
    if let Some(path) = &list.path {
        text(b, Role::Text, path, Some(look::NEED_PATH));
    }
    if let Some(why) = &list.why {
        text(b, Role::Text, why, Some(look::WHY));
    }
    b.open(Role::Menu);
    b.name(&list.name);
    b.state(State::Options);
    for item in &list.items {
        b.open(Role::MenuItem);
        if item.disabled {
            b.state(State::Disabled);
            b.style(look::FAINT);
        } else {
            b.style(list.style);
        }
        b.name(&item.name);
        b.description(&item.words);
        if item.selected {
            b.state(State::Selected);
        }
        b.bind(binds.bind(item.event.clone()));
        if !item.side.is_empty() {
            b.open(Role::Text);
            b.style(look::BYLINE);
            b.name(&item.side);
            b.close();
        }
        b.close();
    }
    b.close();
    b.close();
}
