//! The TUI's screens from the client and the TUI's state (temper/docs/design/client/tui/pages/README.md, temper/docs/design/client/tui/pages/launchpad.md and temper/docs/design/client/sign-in.md, 1.1).
use crate::{
    Browser, Event, Local, Own, Refusal, Row, Signing, Tab, Tui, approval_address, look,
    words::{Word, Words, one_line},
};
use alloc::boxed::Box;
use jig_client::{ApprovalCode, Link, NotAsked, NotSignedIn, Taking};
use skein_lib::{List, Queue, Token, Wall, bytes::copy_of};
use skein_ui::phrases::Hole;
use skein_ui::{Act, Binding, Builder, EntryKind, NodeId, Patch, Role, Run, State, Style, Tree};
use temper_client_domain::{Address, Domain, asked, pages::chat::document::Mode};
use temper_client_view_words::words::{TimeForm, Word as Shared};

pub(crate) mod change;
pub(crate) mod chat;
pub(crate) mod foot;
pub(crate) mod pane;
pub(crate) mod talk;
pub use pane::HALVES;
pub(crate) mod copy;
mod download;
pub(crate) mod front;
pub(crate) mod header;
pub(crate) mod launchpad;
pub(crate) mod printed;
pub(crate) mod starting;
pub(crate) mod welcome;
pub(crate) mod work;
pub use work::work_runs;
mod thinking;
pub(crate) mod waiting;
pub(crate) mod working;

/// The box's binding, beside the look's BOX region.
pub(crate) const BOX: Token = Token::new(3);
const ROW_NAME: Token = Token::new(0);
#[derive(Debug)]
pub(crate) struct Binds {
    events: List<Event>,
}
impl Binds {
    pub(crate) fn bind(&mut self, event: Event) -> Binding {
        let token = Token::new(u64::from(self.events.len()).checked_add(4).expect("binding token fits"));
        self.events.push(event).expect("tree binding bound");
        Binding { owner: look::OWNER, token }
    }
}
#[derive(Debug)]
pub(crate) enum Body {
    Starting(starting::Starting),
    Welcome(welcome::Welcome),
    Launchpad(launchpad::Launchpad),
    Chat(chat::Chat),
    Place(foot::Notes),
}
impl Body {
    fn has_run(&self) -> bool {
        match self {
            Self::Chat(chat) => chat.has_run(),
            Self::Launchpad(_) | Self::Welcome(_) | Self::Starting(_) | Self::Place(_) => false,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Signed {
    pub body: Body,
    pub foot: foot::Foot,
}

#[derive(Debug)]
struct LaunchpadKeys {
    tab: Tab,
    team: bool,
    closed_shown: bool,
    open_chats: u32,
    first: usize,
    page_rows: u32,
}

impl LaunchpadKeys {
    const fn tabs(&self) -> &'static [Tab] {
        Tab::drawn(self.team)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum BoxWords {
    Empty,
    Slash,
    Other,
}

#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the frame's conversation, list, picker and return facts are independent"
)]
pub struct View {
    render: skein_ui::View,
    words: Words,
    built: Option<(u64, u64)>,
    tick: Option<Wall>,
    work_seen: Option<working::FirstSeen>,
    writing_seen: Option<chat::WritingSeen>,
    opening_seen: Option<chat::OpeningSeen>,
    kept_work: working::KeptRow,
    diff_seen: Option<pane::changes::FirstSeen>,
    files_seen: Option<chat::files::Watch>,
    downloads: Option<chat::files::Selection>,
    launchpad_first_shown: launchpad::FirstShown,
    change_first_shown: Option<(u64, Wall)>,
    shown: u64,
    binds: Binds,
    escape: Option<Event>,
    back: Option<Event>,
    reply: Box<[Event]>,
    show_offers: Option<u64>,
    rows: List<Row>,
    launchpad: Option<LaunchpadKeys>,
    waiting_keys: Option<waiting::list::Keys>,
    waiting_first: Option<crate::WaitingPick>,
    waiting_up: bool,
    waiting_height: u16,
    // The shown state when `?` is a keys-screen act, absent when it types or does nothing.
    keys: Option<bool>,
    picked: Option<(u32, bool)>,
    row_event: Option<Event>,
    page: Option<Box<[u8]>>,
    focus: Option<Box<[u8]>>,
    pane: Option<(Mode, Mode)>,
    conversation: bool,
    box_words: BoxWords,
    list_entry: bool,
    projects_open: bool,
    chat_return_seen: bool,
}
impl View {
    #[must_use]
    pub fn new(limits: &skein_ui::Limits, words: Words) -> View {
        View {
            render: skein_ui::View::new(limits),
            words,
            built: None,
            tick: None,
            work_seen: None,
            writing_seen: None,
            opening_seen: None,
            kept_work: working::KeptRow::new(),
            diff_seen: None,
            files_seen: None,
            downloads: None,
            launchpad_first_shown: launchpad::FirstShown::new(),
            change_first_shown: None,
            shown: 0,
            binds: Binds { events: List::with_capacity(limits.bindings) },
            escape: None,
            back: None,
            reply: Box::default(),
            show_offers: None,
            rows: List::with_capacity(0),
            launchpad: None,
            waiting_keys: None,
            waiting_first: None,
            waiting_up: false,
            waiting_height: 0,
            keys: None,
            picked: None,
            row_event: None,
            page: None,
            focus: None,
            pane: None,
            conversation: false,
            box_words: BoxWords::Other,
            list_entry: false,
            projects_open: false,
            chat_return_seen: false,
        }
    }
    /// Whether this tree includes a catch-up hint or its reserved space in the body.
    #[must_use]
    pub const fn catch_up_row_in_body(&self) -> bool {
        self.kept_work.row_in_body()
    }

    /// Keep a catch-up row's place if it was presented at the body's bottom.
    pub const fn presented_body(&mut self, full_end: bool) {
        self.kept_work.presented(full_end);
    }

    /// Paging and resizing lay out the end afresh.
    pub fn release_catch_up_space(&mut self) {
        if self.kept_work.release() {
            self.built = None;
        }
    }

    /// The pick on the displayed launchpad, absent if the row is no longer drawn.
    #[must_use]
    pub fn picked(&self) -> Option<(Row, bool)> {
        let (index, in_list) = self.picked?;
        Some((*self.rows.get(index)?, in_list))
    }
    #[must_use]
    pub const fn list_focused(&self) -> bool {
        if !self.list_entry {
            return false;
        }
        match self.picked {
            Some((_, in_list)) => in_list,
            None => false,
        }
    }
    /// Whether the waiting list, not the box, has the chat's keys.
    #[must_use]
    pub const fn waiting_focused(&self) -> bool {
        self.waiting_keys.is_some()
    }

    /// Rows taken by the waiting list, to recover the body height before seating it.
    #[must_use]
    pub const fn waiting_height(&self) -> u16 {
        self.waiting_height
    }

    /// Whether the last tree draws the `/project` picker.
    #[must_use]
    pub const fn projects_open(&self) -> bool {
        self.projects_open
    }

    /// Whether the last tree draws the launchpad's keys screen.
    #[must_use]
    pub const fn keys_shown(&self) -> bool {
        if let Some(shown) = self.keys { shown } else { false }
    }

    /// What `?` makes in the tree last built, if it acts on the keys screen.
    #[must_use]
    pub fn keys_key(&self) -> Option<Event> {
        Some(Event::Keys { shown: !self.keys? })
    }

    /// The open tab, even behind the keys screen, if the launchpad is ready.
    #[must_use]
    pub fn tab(&self) -> Option<Tab> {
        Some(self.launchpad.as_ref()?.tab)
    }

    /// Whether `5` names no tab and is reserved instead of typing in the launchpad box.
    #[must_use]
    pub fn ignores_fifth_tab_key(&self) -> bool {
        if let Some(keys) = &self.launchpad { self.list_entry && !keys.team } else { false }
    }

    /// The first selectable row of the open tab.
    #[must_use]
    pub fn first_row(&self) -> Option<Row> {
        self.rows.get(0).copied()
    }

    /// Whether the list holds an open chat that takes chat editing keys.
    #[must_use]
    pub fn open_chat_picked(&self) -> bool {
        if let Some((index, true)) = self.picked
            && let Some(keys) = &self.launchpad
        {
            return self.list_focused() && keys.tab == Tab::Chats && index < keys.open_chats;
        }
        false
    }

    /// The open tab's window offset for the frame the host lays.
    #[must_use]
    pub fn window_first(&self) -> Option<usize> {
        Some(self.launchpad.as_ref()?.first)
    }

    /// If the pick is a closed chat, where to put it when that chat is hidden.
    #[must_use]
    pub fn hiding_closed_pick(&self) -> Option<Option<Row>> {
        let open = self.launchpad.as_ref()?.open_chats;
        let (index, _) = self.picked?;
        if self.tab() != Some(Tab::Chats) || index < open {
            return None;
        }
        let next = match open.checked_sub(1) {
            Some(index) => self.rows.get(index).copied(),
            None => None,
        };
        Some(next)
    }

    /// After closing a chat, pick the next open chat, or its predecessor if it was last.
    #[must_use]
    pub fn adjacent_row(&self, row: Row) -> Option<Option<Row>> {
        let keys = self.launchpad.as_ref()?;
        if keys.tab != Tab::Chats {
            return None;
        }
        for index in 0..keys.open_chats {
            if self.rows.get(index) == Some(&row) {
                let after = index.saturating_add(1);
                let other = if after < keys.open_chats {
                    self.rows.get(after).copied()
                } else if index > 0 {
                    self.rows.get(index.saturating_sub(1)).copied()
                } else {
                    None
                };
                return Some(other);
            }
        }
        None
    }

    /// Whether this frame settles the wanted chat row, even if it is absent.
    #[must_use]
    pub const fn chat_return_seen(&self) -> bool {
        self.chat_return_seen
    }
    /// The box's node for a key that returns from the list to edit it.
    #[must_use]
    pub fn box_node(&self) -> Option<NodeId> {
        self.bound_node(BOX)
    }

    /// The launchpad's chat name field, when it takes the row's place.
    #[must_use]
    pub fn row_name_node(&self) -> Option<NodeId> {
        self.bound_node(ROW_NAME)
    }

    fn bound_node(&self, token: Token) -> Option<NodeId> {
        for node in self.tree().nodes() {
            if node.binding == Some(Binding { owner: look::OWNER, token }) {
                return Some(node.id);
            }
        }
        None
    }
    #[must_use]
    pub const fn words(&self) -> &Words {
        &self.words
    }
    /// Recover the checked vocabulary for a fresh tree.
    #[must_use]
    pub fn into_words(self) -> Words {
        self.words
    }
    #[must_use]
    pub fn tick(&self) -> Option<Wall> {
        self.tick
    }
    /// Whether the tree last built has a chat or talk body.
    #[must_use]
    pub const fn conversation(&self) -> bool {
        self.conversation
    }

    /// The pane state in the tree last built, absent when it cannot show.
    #[must_use]
    pub fn pane_mode(&self) -> Option<Mode> {
        let (mode, _next) = self.pane?;
        Some(mode)
    }
    #[must_use]
    pub fn tree(&self) -> &Tree {
        self.render.tree()
    }
    #[cfg(test)]
    pub(crate) const fn rows(&self) -> &List<Row> {
        &self.rows
    }
}
fn text(b: &mut Builder, role: Role, bytes: &[u8], style: Option<Style>) {
    b.open(role);
    if let Some(style) = style {
        b.style(style);
    }
    b.text(Run::Plain, bytes);
    b.close();
}
pub(crate) fn too_large(b: &mut Builder, words: &Words, subject: &[u8], refused: jig_client::TooLarge) {
    temper_client_view_parts::common::too_large::part(b, words.view(), subject, refused);
}
fn sign_in_line(tui: &Tui, root: &Domain, words: &Words) -> Option<(Box<[u8]>, Style)> {
    match tui.signing() {
        Signing::Idle => None,
        Signing::Refused(refusal) => Some((
            match refusal {
                Refusal::NotALink => words.say(Word::NotALink, &[]),
                Refusal::OtherAddress { address } => {
                    words.say(Word::OtherAddress, &[Hole::Name(address.clone()), Hole::Name(address.clone())])
                }
            },
            look::REFUSED,
        )),
        Signing::Asked | Signing::Answered { .. } if !tui.pasted() && root.asked().is_some() => None,
        Signing::Asked => Some((words.say(Word::SigningIn, &[]), look::WAITING)),
        Signing::Answered { lost: true } => Some((words.say(Word::NoAnswer, &[]), look::WAITING)),
        Signing::Answered { lost: false } => Some(match root.client().link().not_signed_in {
            Some(NotSignedIn::Busy) => (words.say(Word::Busy, &[]), look::WAITING),
            Some(NotSignedIn::NotReady) => (words.say(Word::NotReady, &[]), look::WAITING),
            Some(NotSignedIn::LinkUsed) => (words.view().say(Shared::SignInLinkUsed, &[]), look::REFUSED),
            Some(NotSignedIn::LinkExpired) => (words.view().say(Shared::SignInLinkExpired, &[]), look::REFUSED),
            Some(NotSignedIn::LinkUnknown) => (words.view().say(Shared::SignInLinkUnknown, &[]), look::REFUSED),
            Some(NotSignedIn::Full { sign_ins, earliest, link_until }) => (
                words.view().say(
                    Shared::SignInFull,
                    &[Hole::Number(u64::from(sign_ins)), Hole::Wall(earliest), Hole::Wall(link_until)],
                ),
                look::REFUSED,
            ),
            Some(NotSignedIn::Approval(_)) | None => (words.say(Word::Refused, &[]), look::REFUSED),
        }),
    }
}
fn approval_line(tui: &Tui, root: &Domain, words: &Words) -> Option<(Box<[u8]>, Style)> {
    let word = match root.asked() {
        None => return None,
        Some(asked::State::Asking) => return Some((words.say(Word::ApprovalAsking, &[]), look::WAITING)),
        Some(asked::State::NotAsked(why)) => match why {
            NotAsked::Refused if tui.address().at_name() => {
                return Some((
                    words.say(Word::ApprovalNameRefused, &[Hole::Name(crate::place(tui.address(), false))]),
                    look::REFUSED,
                ));
            }
            NotAsked::Refused => Word::ApprovalNotAskedRefused,
            NotAsked::Busy => Word::ApprovalNotAskedBusy,
            NotAsked::NotReady | NotAsked::Lost => Word::ApprovalNotAskedDown,
        },
        Some(asked::State::Asked { .. }) => match root.client().link().not_signed_in {
            Some(NotSignedIn::Approval(Taking::Refused)) => Word::ApprovalRefused,
            Some(NotSignedIn::Approval(Taking::Expired)) => Word::ApprovalExpired,
            Some(NotSignedIn::Approval(Taking::Used)) => Word::ApprovalUsed,
            Some(NotSignedIn::Approval(Taking::Unknown)) => Word::ApprovalUnknown,
            Some(NotSignedIn::Full { sign_ins, earliest, .. }) => {
                return Some((
                    words.say(Word::ApprovalFull, &[Hole::Number(u64::from(sign_ins)), Hole::Wall(earliest)]),
                    look::REFUSED,
                ));
            }
            Some(NotSignedIn::Busy | NotSignedIn::NotReady) => {
                return Some((words.say(Word::ApprovalBusy, &[]), look::WAITING));
            }
            None
            | Some(
                NotSignedIn::Approval(Taking::Waiting | Taking::NotGranted)
                | NotSignedIn::LinkUsed
                | NotSignedIn::LinkExpired
                | NotSignedIn::LinkUnknown,
            ) => return None,
        },
    };
    Some((words.say(word, &[]), look::REFUSED))
}
fn port(origin: &crate::Origin) -> Box<[u8]> {
    let port = match origin {
        crate::Origin::Http(socket) => socket.port(),
        crate::Origin::Https { port, .. } => *port,
    };
    copy_of(skein_lib::Decimal::of(u64::from(port)).as_bytes())
}
fn approval_waiting(
    b: &mut Builder,
    tui: &Tui,
    words: &Words,
    code: ApprovalCode,
    expires: Wall,
    wall: Wall,
) -> Option<Wall> {
    let code_in_address = if tui.address().at_name() { None } else { Some(code) };
    let address = approval_address(tui.address(), code_in_address);
    if tui.address().at_name() {
        approval_name_waiting(b, tui, words, code, &address);
    } else {
        approval_loopback_waiting(b, tui, words, code, address);
    }
    approval_expiry(b, words, expires, wall)
}
fn approval_loopback_waiting(b: &mut Builder, tui: &Tui, words: &Words, code: ApprovalCode, address: Box<[u8]>) {
    match tui.browser() {
        Some(Browser::None) => {
            text(b, Role::Paragraph, &words.say(Word::ApprovalOpen, &[]), None);
            text(b, Role::Paragraph, &address, None);
            text(b, Role::Paragraph, &words.say(Word::ApprovalCheck, &[Hole::Name(copy_of(&code.shown()))]), None);
            text(
                b,
                Role::Paragraph,
                &words.say(Word::ApprovalTunnel, &[Hole::Name(port(tui.address()))]),
                Some(look::HINT),
            );
        }
        None | Some(Browser::Opening | Browser::Opened) => {
            text(b, Role::Paragraph, &words.say(Word::ApprovalTab, &[]), None);
            text(b, Role::Paragraph, &words.say(Word::ApprovalCode, &[Hole::Name(copy_of(&code.shown()))]), None);
            text(b, Role::Paragraph, &words.say(Word::ApprovalNoTab, &[Hole::Name(address)]), None);
        }
    }
}
fn clipped_line(b: &mut Builder, role: Role, bytes: &[u8]) {
    b.open(Role::Region);
    b.region(look::SIGN_IN_LINE);
    text(b, role, bytes, None);
    b.close();
}
fn approval_name_waiting(b: &mut Builder, tui: &Tui, words: &Words, code: ApprovalCode, address: &[u8]) {
    let code = Hole::Name(copy_of(&code.shown()));
    match tui.browser() {
        Some(Browser::None) => {
            text(b, Role::Paragraph, &words.say(Word::ApprovalNameOpen, &[]), None);
            clipped_line(b, Role::Paragraph, address);
            text(b, Role::Paragraph, &words.say(Word::ApprovalNameType, &[code]), None);
        }
        None | Some(Browser::Opening | Browser::Opened) => {
            text(b, Role::Paragraph, &words.say(Word::ApprovalNameTab, &[code]), None);
            text(b, Role::Paragraph, &words.say(Word::ApprovalNameNoTab, &[]), None);
            clipped_line(b, Role::Paragraph, address);
        }
    }
}
fn approval_name_one_click(
    b: &mut Builder,
    tui: &Tui,
    words: &Words,
    code: ApprovalCode,
    expires: Wall,
    wall: Wall,
) -> Option<Wall> {
    let fallback = match tui.browser() {
        Some(Browser::None) => {
            text(b, Role::Paragraph, &words.say(Word::ApprovalNameOpen, &[]), None);
            clipped_line(b, Role::Paragraph, &approval_address(tui.address(), Some(code)));
            text(b, Role::Paragraph, &words.say(Word::ApprovalClickOpen, &[]), None);
            Word::ApprovalClickOr
        }
        None | Some(Browser::Opening | Browser::Opened) => {
            text(b, Role::Paragraph, &words.say(Word::ApprovalClickTab, &[]), None);
            text(b, Role::Paragraph, &words.say(Word::ApprovalClickCode, &[Hole::Name(copy_of(&code.shown()))]), None);
            Word::ApprovalClickNoTab
        }
    };
    let tick = approval_expiry(b, words, expires, wall);
    text(b, Role::Paragraph, &words.say(fallback, &[]), None);
    tick
}
fn approval_expiry(b: &mut Builder, words: &Words, expires: Wall, wall: Wall) -> Option<Wall> {
    // The shared span counts up from its first wall to its second; here they
    // describe the remaining time. The countdown crosses each bound just after it.
    let (span, _) = words.view().time(TimeForm::Span, wall, expires);
    text(b, Role::Paragraph, &words.say(Word::ApprovalExpires, &[Hole::Name(span)]), Some(look::HINT));
    let remaining = expires.as_nanos().saturating_sub(wall.as_nanos());
    let unit = if remaining < 86_400_000_000_000 { 60_000_000_000 } else { 86_400_000_000_000 };
    let whole = remaining.checked_div(unit)?.checked_mul(unit)?;
    if whole == 0 {
        return None;
    }
    let next = expires.as_nanos().checked_sub(whole)?.checked_add(1)?;
    Some(Wall::from_nanos(next))
}
fn approval(b: &mut Builder, tui: &Tui, root: &Domain, words: &Words, wall: Wall) -> Option<Wall> {
    if tui.listener_opening() {
        text(b, Role::Paragraph, &words.say(Word::ApprovalAsking, &[]), Some(look::WAITING));
        return None;
    }
    if tui.pasted() {
        return None;
    }
    if let Some((line, style)) = approval_line(tui, root, words) {
        text(b, Role::Paragraph, &line, Some(style));
        return None;
    }
    match root.asked() {
        Some(asked::State::Asked { code, expires, port: Some(_) }) if tui.address().at_name() => {
            approval_name_one_click(b, tui, words, code, expires, wall)
        }
        Some(asked::State::Asked { code, expires, .. }) => approval_waiting(b, tui, words, code, expires, wall),
        None | Some(asked::State::Asking | asked::State::NotAsked(_)) => None,
    }
}
fn sign_in(b: &mut Builder, tui: &Tui, root: &Domain, words: &Words, wall: Wall, focus: u64) -> Option<Wall> {
    if tui.signed_out() {
        text(b, Role::Paragraph, &words.view().say(Shared::SignedOutMain, &[]), Some(look::DOWN));
    }
    if tui.address().at_name() {
        clipped_line(
            b,
            Role::Heading { level: 2 },
            &words.say(Word::SignIn, &[Hole::Name(crate::place(tui.address(), false))]),
        );
        let tick = approval(b, tui, root, words, wall);
        if crate::may_ask_again(tui, root) {
            b.open(Role::Button);
            b.name(&words.say(Word::AskAgain, &[]));
            b.bind(Binding { owner: look::OWNER, token: look::ASK_AGAIN });
            b.focus(focus);
            b.close();
        } else if crate::may_type_instead(tui, root) {
            b.open(Role::Button);
            b.name(&words.say(Word::TypeCode, &[]));
            b.bind(Binding { owner: look::OWNER, token: look::TYPE_CODE });
            b.focus(focus);
            b.close();
        }
        return tick;
    }
    text(b, Role::Paragraph, &words.say(Word::SignIn, &[Hole::Name(crate::place(tui.address(), false))]), None);
    let tick = approval(b, tui, root, words, wall);
    text(b, Role::Paragraph, &words.say(Word::Paste, &[]), Some(look::HINT));
    b.open(Role::TextField);
    b.name(&words.say(Word::Link, &[]));
    b.entry(EntryKind::Secret);
    b.state(State::SubmitsOnEnter);
    b.value(tui.field(), tui.written());
    b.placeholder(&words.say(Word::LinkShape, &[Hole::Name(tui.address().authority())]));
    b.bind(Binding { owner: look::OWNER, token: look::LINK });
    b.focus(tui.focus());
    b.close();
    if let Some((line, style)) = sign_in_line(tui, root, words) {
        text(b, Role::Paragraph, &line, Some(style));
    }
    tick
}
/// A build refused replaces every screen out of front (temper/docs/design/client/tui/pages/refused.md, 1).
#[must_use]
pub fn refused(root: &Domain, tui: &Tui) -> bool {
    let link = root.client().link();
    !tui.front() && (link.state == Link::OutOfDate || !link.not_served.is_empty())
}

fn refused_lines(b: &mut Builder, tui: &Tui, words: &Words) {
    let place = crate::place(tui.address(), tui.front() || tui.boxed());
    text(b, Role::Paragraph, &words.say(Word::AnotherBuild, &[Hole::Name(place.clone())]), None);
    if !tui.version().is_empty() {
        text(b, Role::Paragraph, &words.say(Word::ThisBuild, &[Hole::Name(copy_of(tui.version()))]), None);
    }
    text(b, Role::Paragraph, &words.say(Word::StartBuild, &[Hole::Name(place)]), None);
}

/// The sign-in screen is drawn while signed out with no sign-in from a link under way.
#[must_use]
pub fn sign_in_drawn(root: &Domain, tui: &Tui) -> bool {
    root.client().link().state == Link::SignedOut && tui.local() != Local::Signing
}

/// Whether the page at the root's address is visible rather than replaced by another screen.
#[must_use]
pub fn page_drawn(root: &Domain, tui: &Tui) -> bool {
    tui.place().is_none()
        && !refused(root, tui)
        && !sign_in_drawn(root, tui)
        && !starting::shown(root, tui)
        && !welcome::shown(root, tui)
}

/// Whether the chat or talk address is drawn as a conversation, rather than replaced by another screen.
fn conversation_drawn(root: &Domain, tui: &Tui) -> bool {
    if let Address::Chat { .. } | Address::Talk { .. } = root.pages().address() { page_drawn(root, tui) } else { false }
}

/// A copy chat whose conversation is on screen and whose copy watch has answered.
#[must_use]
pub fn attended_chat(root: &Domain, tui: &Tui) -> Option<u64> {
    let Address::Chat { task } = *root.pages().address() else { return None };
    if !conversation_drawn(root, tui) {
        return None;
    }
    let temper_client_domain::pages::chat::Copy::Held(_) = root.pages().chat()?.copy() else { return None };
    Some(task)
}

/// The drawn chat composer can take a local attachment (client/tui/host.md, 1).
#[must_use]
pub fn can_send_file(root: &Domain, tui: &Tui) -> bool {
    if landing(root)
        || change::page(root).is_some()
        || !conversation_drawn(root, tui)
        || root.pages().chat_name().is_some()
    {
        return false;
    }
    let Address::Chat { .. } = root.pages().address() else { return false };
    let Some(chat) = root.pages().chat() else { return false };
    chat.task_refusal(root.client()).is_none() && chat.takes_files(root.client())
}

/// A drawn, own-copy chat can list handed files even if it takes no new messages.
#[must_use]
pub fn can_save_file(root: &Domain, tui: &Tui) -> bool {
    !landing(root)
        && change::page(root).is_none()
        && root.pages().chat_name().is_none()
        && attended_chat(root, tui).is_some()
}

/// The sign-in has not landed: the link is signed out, or `me` is not yet read.
#[must_use]
pub fn landing(root: &Domain) -> bool {
    root.client().link().state == Link::SignedOut || root.pages().me(root.client()).is_none()
}

/// Rebuild when the root's shown count or the TUI's revision changes, or the tick is reached.
/// Returns whether this frame ends the launchpad's start wait (`Told::LaunchpadWaitEnded`).
#[expect(clippy::too_many_lines, reason = "the frame keeps page selection, tick state and the launchpad wait together")]
pub fn build(view: &mut View, tui: &Tui, root: &Domain, wall: Wall, out: &mut Queue<Patch>) -> bool {
    let root_shown = temper_client_domain::shown(root);
    let revision = tui.revision();
    let ticked = match view.tick() {
        Some(tick) => wall >= tick,
        None => false,
    };
    if view.built == Some((root_shown, revision)) && !ticked {
        return false;
    }
    if !sign_in_drawn(root, tui)
        && !refused(root, tui)
        && let Some(page) = change::page(root)
    {
        draw_change(view, root, tui, page, wall, out);
        view.built = Some((root_shown, revision));
        return false;
    }
    view.change_first_shown = None;
    view.page = page_focus(root, tui);
    view.focus = view.page.clone();
    view.kept_work.clear_build();
    chat::files::Watch::sync(&mut view.files_seen, root.pages().chat());
    view.downloads = None;
    if let Some(crate::FileInput::Downloads { selected }) = tui.file_input()
        && can_save_file(root, tui)
        && let Some(chat) = root.pages().chat()
    {
        draw_downloads(view, root, tui, chat, *selected, out);
        view.built = Some((root_shown, revision));
        return false;
    }
    let refused = refused(root, tui);
    let start_ended = if refused || sign_in_drawn(root, tui) {
        view.work_seen = None;
        view.writing_seen = None;
        view.opening_seen = None;
        view.diff_seen = None;
        view.back = None;
        view.reply = Box::default();
        view.show_offers = None;
        view.row_event = None;
        view.pane = None;
        view.conversation = false;
        view.rows.clear();
        view.launchpad = None;
        view.waiting_keys = None;
        view.waiting_first = None;
        view.waiting_up = false;
        view.waiting_height = 0;
        view.picked = None;
        view.keys = None;
        view.box_words = BoxWords::Other;
        view.list_entry = false;
        view.projects_open = false;
        view.chat_return_seen = true;
        view.shown = view.shown.wrapping_add(1);
        view.binds.events.clear();
        let words = &view.words;
        let mut b = view.render.builder();
        b.open(Role::Page);
        b.open(Role::Main);
        b.region(look::TOP);
        text(&mut b, Role::Heading { level: 1 }, &words.say(Word::Title, &[]), Some(look::TITLE));
        view.tick = if refused {
            refused_lines(&mut b, tui, words);
            None
        } else {
            sign_in(&mut b, tui, root, words, wall, view.shown)
        };
        b.close();
        view.escape = if refused {
            let state = words.say(Word::State, &[Hole::Name(words.say(Word::BuildRefused, &[]))]);
            foot::bottom(&mut b, &state, look::DOWN, words);
            None
        } else {
            foot::draw(&mut b, &foot::read(root, tui, words, wall), words, &mut view.binds, None, false)
        };
        b.close();
        view.render.finish(b, view.shown, out);
        false
    } else {
        let mut body = if tui.place().is_some() {
            Body::Place(foot::read_notes(root, tui, &view.words))
        } else if starting::shown(root, tui) {
            Body::Starting(starting::read(root, tui, &view.words, wall))
        } else if welcome::shown(root, tui) {
            Body::Welcome(welcome::read(root, tui, &view.words, wall))
        } else {
            match root.pages().address() {
                Address::Chat { .. } | Address::Talk { .. } => Body::Chat(chat::read(
                    root,
                    tui,
                    &view.words,
                    wall,
                    chat::files::Watch::dropped(view.files_seen.as_ref()),
                )),
                Address::Home { .. }
                | Address::AllHome
                | Address::Inbox { .. }
                | Address::InboxDetail { .. }
                | Address::Chats { .. }
                | Address::NewChat
                | Address::Ask { .. }
                | Address::Tell { .. }
                | Address::Told
                | Address::Remembered
                | Address::Members
                | Address::Limits
                | Address::Accounts
                | Address::Forges
                | Address::ConnectForge { .. }
                | Address::ConnectModel { .. }
                | Address::Welcome { .. }
                | Address::Task { .. }
                | Address::Work { .. }
                | Address::Goals { .. }
                | Address::Waits { .. }
                | Address::Tasks { .. }
                | Address::WorkOverview { .. }
                | Address::Changes { .. }
                | Address::Settings { .. }
                | Address::Models { .. }
                | Address::Builders { .. }
                | Address::Team { .. }
                | Address::Role { .. }
                | Address::Rule { .. }
                | Address::Repositories { .. }
                | Address::Adopt { .. } => {
                    Body::Launchpad(launchpad::read(root, tui, &view.words, wall, &mut view.launchpad_first_shown))
                }
            }
        };
        let start_ended = if let Body::Launchpad(part) = &body { part.start == launchpad::Start::Ended } else { false };
        let mut foot = foot::read(root, tui, &view.words, wall);
        view.waiting_first = None;
        match &mut body {
            Body::Launchpad(part) => {
                view.work_seen = None;
                view.writing_seen = None;
                view.opening_seen = None;
                // Words kept in the box cannot open a command list while the rows hold focus.
                if let Some((_, true)) = part.picked
                    && !foot.row_close
                {
                    foot.list = None;
                }
            }
            Body::Chat(part) => {
                part.time_writing(root.pages().chat(), &mut view.writing_seen);
                part.time_opening(root.pages().chat(), &mut view.opening_seen);
                foot.followed_changes(part, tui.follows_end());
                let row = working::read(&mut view.work_seen, root, tui.thinking_shown(), &view.words, wall);
                foot.working = view.kept_work.read(row, part, root, tui.body_rows());
                if part.carry_on(root, foot.working.active()) {
                    foot.carry_on(&view.words);
                }
                if waiting_available(root, tui, &foot) {
                    view.waiting_first = waiting::list::first(root);
                    if let Some(pick) = tui.waiting_pick() {
                        foot.waiting_list = waiting::list::read(
                            root,
                            pick,
                            view.waiting_keys.as_ref(),
                            foot.columns,
                            tui.body_rows(),
                            wall,
                            &view.words,
                        );
                    }
                }
                if foot.waiting_list.is_some() {
                    foot.list = None;
                    foot.reply = Box::default();
                } else {
                    foot.waiting = waiting::read(root, foot.columns, wall, view.waiting_first.is_some(), &view.words);
                }
            }
            Body::Place(_) | Body::Starting(_) | Body::Welcome(_) => {
                view.work_seen = None;
                view.writing_seen = None;
                view.opening_seen = None;
            }
        }
        if !tui.calls_shown() && body.has_run() {
            foot.calls = foot::Calls::Folded;
        }
        let pane = if let Body::Chat(part) = &mut body { part.pane.as_mut() } else { None };
        let diff_tick = pane::load_diff(pane, root.pages().chat(), &mut view.diff_seen, wall);
        signed(view, &Signed { body, foot }, root, out);
        if let Some(tick) = diff_tick {
            view.tick = Some(view.tick.unwrap_or(tick).min(tick));
        }
        start_ended
    };
    view.built = Some((root_shown, revision));
    start_ended
}
/// The change page is in front of the current screen without changing its reads or selection.
fn draw_change(view: &mut View, root: &Domain, tui: &Tui, page: change::Page<'_>, wall: Wall, out: &mut Queue<Patch>) {
    let number = page.number;
    let since = match view.change_first_shown {
        Some((current, since)) if current == number => since,
        Some(_) | None => wall,
    };
    view.change_first_shown = Some((number, since));
    view.shown = view.shown.wrapping_add(1);
    view.page = Some(page_address(root, tui.address(), &Address::Task { task: number }));
    view.focus.clone_from(&view.page);
    view.back = Some(Event::CloseChange);
    view.reply = Box::default();
    view.show_offers = None;
    view.row_event = None;
    view.pane = None;
    view.conversation = false;
    view.downloads = None;
    view.launchpad = None;
    view.waiting_keys = None;
    view.waiting_first = None;
    view.waiting_up = false;
    view.waiting_height = 0;
    view.picked = None;
    view.keys = None;
    view.box_words = BoxWords::Other;
    view.list_entry = false;
    view.projects_open = false;
    view.binds.events.clear();
    let mut b = view.render.builder();
    b.open(Role::Page);
    view.tick = change::draw(&mut b, &view.words, root, tui, page, since, wall);
    let foot = foot::change_page(root, tui, &view.words, wall);
    foot::draw(&mut b, &foot, &view.words, &mut view.binds, None, false);
    view.escape = Some(Event::CloseChange);
    b.close();
    view.render.finish(b, view.shown, out);
}

#[must_use]
pub fn change_page(root: &Domain) -> Option<u64> {
    Some(change::page(root)?.number)
}

fn draw_downloads(
    view: &mut View,
    root: &Domain,
    tui: &Tui,
    chat: &temper_client_domain::pages::chat::Chat,
    selected: Option<u64>,
    out: &mut Queue<Patch>,
) {
    let files = chat::files::kept(chat);
    let selection = chat::files::Selection::read(files, selected);
    view.shown = view.shown.wrapping_add(1);
    view.binds.events.clear();
    view.waiting_keys = None;
    view.waiting_height = 0;
    view.projects_open = false;
    view.list_entry = false;
    view.pane = None;
    view.conversation = false;
    view.escape = Some(Event::DismissFiles);
    view.tick = None;
    let mut b = view.render.builder();
    b.open(Role::Page);
    chat::files::pane(&mut b, files, &selection, chat, &view.words, &mut view.binds);
    if let Some(notice @ crate::Notice::DownloadSaved { .. }) = tui.notice() {
        foot::files_notice(&mut b, root, tui, &view.words, notice);
    }
    b.close();
    view.render.finish(b, view.shown, out);
    view.downloads = Some(selection);
}

fn waiting_available(root: &Domain, tui: &Tui, foot: &foot::Foot) -> bool {
    foot.composer.is_some()
        && !foot.renaming
        && !tui.quitting()
        && !tui.talk_list()
        && !tui.theme_list()
        && tui.walk().is_none()
        && root.pages().listing().is_none()
        && root.pages().confirmation().is_none()
}

#[expect(clippy::manual_map, reason = "the step records the drawn tab without a closure")]
fn launchpad_keys(view: &mut View, signed: &Signed, root: &Domain) -> Option<Word> {
    let Body::Launchpad(part) = &signed.body else {
        view.chat_return_seen = true;
        view.rows.clear();
        view.launchpad = None;
        return None;
    };
    view.chat_return_seen = part.chat_return_seen;
    view.rows = part.rows();
    view.launchpad = match part.tab {
        Some(tab) => Some(LaunchpadKeys {
            tab,
            team: part.team_count != 0,
            closed_shown: part.closed_shown,
            open_chats: u32::try_from(part.open_chats).expect("open chat count fits"),
            first: part.window_first(),
            page_rows: part.window_rows(),
        }),
        None => None,
    };
    let (row, in_list) = part.picked?;
    for index in 0..view.rows.len() {
        if view.rows.get(index) != Some(&row) {
            continue;
        }
        view.picked = Some((index, in_list && (view.list_entry || signed.foot.row_close || part.renaming())));
        let address = match row_page(row, root.pages().project()) {
            Some(page) => Some(page_address(root, &part.address, &page)),
            None => None,
        };
        view.row_event = row_event(row, address.as_deref());
        if address.is_some() || row.blocks_open() {
            view.focus = address;
        }
        return if part.renaming() {
            Some(Word::RowRenameKeys)
        } else {
            view.list_focused().then_some(part.row_keys(row))
        };
    }
    None
}

fn waiting_keys(view: &mut View, foot: &foot::Foot, root: &Domain) -> Option<Word> {
    if let Some(panel) = &foot.waiting_list {
        let keys = panel.keys();
        if let Some(pick) = keys.pick(keys.selected) {
            view.focus = Some(page_address(root, &foot.origin, &Address::Task { task: pick.task }));
        }
        view.waiting_height = panel.height();
        view.waiting_keys = Some(keys);
        Some(Word::WaitingMoveKeys)
    } else {
        view.waiting_keys = None;
        view.waiting_height = 0;
        None
    }
}

fn chat_escape(view: &View, foot: &foot::Foot) -> Option<working::Escape> {
    if !view.conversation
        || foot.waiting_list.is_some()
        || foot.list.is_some()
        || !foot.reply.is_empty()
        || foot.renaming
        || foot.path_prompt()
    {
        return None;
    }
    match view.pane_mode() {
        Some(Mode::Split | Mode::Draft) => Some(working::Escape::FoldPane),
        Some(Mode::Chat) | None if foot.pause => Some(working::Escape::Stop),
        Some(Mode::Chat) | None => None,
    }
}

/// The signed-in tree from data alone (client/tui/pages/README.md).
pub(crate) fn signed(view: &mut View, signed: &Signed, root: &Domain, out: &mut Queue<Patch>) {
    view.shown = view.shown.wrapping_add(1);
    view.projects_open = signed.foot.projects_open();
    view.tick = signed.foot.tick();
    let body_tick = match &signed.body {
        Body::Launchpad(part) => part.tick,
        Body::Welcome(part) => part.tick(),
        Body::Starting(part) => part.tick(),
        Body::Chat(part) => part.tick(),
        Body::Place(_) => None,
    };
    if let Some(tick) = body_tick {
        view.tick = Some(view.tick.unwrap_or(tick).min(tick));
    }
    (view.conversation, view.pane) = match &signed.body {
        Body::Chat(part) => match &part.pane {
            Some(pane) => (true, Some((pane.mode, pane.next))),
            None => (true, None),
        },
        Body::Place(_) | Body::Welcome(_) | Body::Launchpad(_) | Body::Starting(_) => (false, None),
    };
    view.picked = None;
    view.row_event = None;
    view.focus = view.page.clone();
    view.list_entry = signed.foot.composer.is_some()
        && signed.foot.list.is_none()
        && !signed.foot.renaming
        && !signed.foot.path_prompt();
    let row_keys = launchpad_keys(view, signed, root).or(waiting_keys(view, &signed.foot, root));
    view.reply.clone_from(&signed.foot.reply);
    view.box_words = match &signed.foot.composer {
        Some(composer) if composer.value.is_empty() => BoxWords::Empty,
        Some(composer) if composer.value.starts_with(b"/") => BoxWords::Slash,
        Some(_) | None => BoxWords::Other,
    };
    view.waiting_up = signed.foot.waiting.is_some() && view.list_entry && view.box_words == BoxWords::Empty;
    view.keys = match &signed.body {
        Body::Launchpad(part) if part.keys_shown => Some(true),
        Body::Launchpad(_) if view.list_focused() || (view.list_entry && view.box_words == BoxWords::Empty) => {
            Some(false)
        }
        Body::Launchpad(_) | Body::Starting(_) | Body::Welcome(_) | Body::Chat(_) | Body::Place(_) => None,
    };
    let keys_shown = view.keys_shown();
    view.show_offers = None;
    if view.list_entry
        && view.box_words == BoxWords::Empty
        && let Some((chat, _)) = &signed.foot.offer_hint
    {
        view.show_offers = Some(*chat);
    }
    view.binds.events.clear();
    let mut b = view.render.builder();
    b.open(Role::Page);
    let chat_escape = chat_escape(view, &signed.foot);
    match &signed.body {
        Body::Place(notes) => {
            b.open(Role::Main);
            b.open(Role::Log);
            b.close();
            foot::draw_notes(&mut b, notes, &view.words);
            b.close();
        }
        Body::Starting(part) => starting::draw(&mut b, part, &view.words),
        Body::Welcome(part) => welcome::draw(&mut b, part, &view.words),
        Body::Launchpad(part) => launchpad::draw(&mut b, part, &view.words, &mut view.binds),
        Body::Chat(part) => {
            b.open(Role::Main);
            let tick =
                chat::draw(&mut b, part, root, &signed.foot.working, signed.foot.columns, chat_escape, &view.words);
            b.close();
            if let Some(tick) = tick {
                view.tick = Some(view.tick.unwrap_or(tick).min(tick));
            }
        }
    }
    view.escape = foot::draw(&mut b, &signed.foot, &view.words, &mut view.binds, row_keys, keys_shown);
    view.back = back_event(view, signed);
    if keys_shown {
        view.escape = Some(Event::Keys { shown: false });
    } else if view.escape.is_none() {
        view.escape = if let Some(reply) = view.reply_aside() {
            Some(reply)
        } else {
            match chat_escape {
                Some(working::Escape::FoldPane) => {
                    Some(Event::Act { act: temper_client_domain::pages::Act::Mode { mode: Mode::Chat } })
                }
                Some(working::Escape::Stop) => {
                    Some(Event::Command { command: temper_client_domain::pages::terminal::Command::Pause })
                }
                None => arrow(view, Arrow::Escape),
            }
        };
    }
    b.close();
    view.render.finish(b, view.shown, out);
}
fn back_event(view: &View, signed: &Signed) -> Option<Event> {
    if view.waiting_focused() {
        return None;
    }
    // Questions, offers, proposals and replies stand on their own; other lists must be closed first.
    if let Some(list) = &signed.foot.list {
        let (Event::Aside { .. } | Event::OffersAside { .. } | Event::ReplyAside { .. }) = &list.escape else {
            return None;
        };
    }
    match &signed.body {
        Body::Chat(_) if signed.foot.talk_name.is_some() => Some(Event::Leave),
        Body::Place(_) | Body::Chat(_) => Some(Event::Back),
        Body::Launchpad(_) if view.box_words == BoxWords::Empty && !view.list_focused() => {
            arrow(view, Arrow::EnterList)
        }
        Body::Starting(_) | Body::Welcome(_) | Body::Launchpad(_) => None,
    }
}

/// What Left at the box's start makes in the tree last built.
#[must_use]
pub fn back(view: &View, node: NodeId, caret: u32) -> Option<Event> {
    // The renderer clamps the caret to the field's value, even after a send clears it.
    if caret != 0 && view.box_words != BoxWords::Empty {
        return None;
    }
    let event = view.back.as_ref()?;
    if view.tree().find(node)?.binding == Some(Binding { owner: look::OWNER, token: BOX }) {
        Some(event.clone())
    } else {
        None
    }
}

/// What Escape makes in the tree last built.
#[must_use]
pub fn escape(view: &View) -> Option<Event> {
    view.escape.clone()
}
impl View {
    /// Ctrl-b goes back only from a chat's or talk's empty box.
    #[must_use]
    pub fn ctrl_b_back(&self, node: NodeId) -> Option<Event> {
        if !self.conversation || self.box_words != BoxWords::Empty {
            return None;
        }
        back(self, node, 0)
    }

    /// Set aside the reply on the tree last built, even behind typed words.
    #[must_use]
    pub fn reply_aside(&self) -> Option<Event> {
        self.reply.last().cloned()
    }
}

/// A reply's numbered event on the tree last built, even behind typed words.
#[must_use]
pub fn reply_number(view: &View, words: &[u8]) -> Option<Event> {
    for (index, event) in view.reply.iter().enumerate() {
        let number = skein_lib::Decimal::of(u64::try_from(index).ok()?.checked_add(1)?);
        if number.as_bytes() == words {
            return Some(event.clone());
        }
    }
    None
}
/// Decode against the displayed tree alone.
#[must_use]
pub fn event(view: &View, node: NodeId, act: Act) -> Option<Event> {
    let bound = view.render.act(node, act)?;
    if bound.binding.owner != look::OWNER {
        return None;
    }
    match bound.act {
        Act::Input { value } => {
            if bound.binding.token == look::LINK || bound.binding.token == BOX || bound.binding.token == ROW_NAME {
                Some(Event::Typed { value })
            } else {
                None
            }
        }
        Act::Submit => {
            if bound.binding.token == look::LINK {
                Some(Event::SignIn)
            } else if bound.binding.token == BOX || bound.binding.token == ROW_NAME {
                Some(Event::Send)
            } else {
                None
            }
        }
        Act::Press => {
            if bound.binding.token == look::ASK_AGAIN {
                return Some(Event::SignIn);
            }
            if bound.binding.token == look::TYPE_CODE {
                return Some(Event::TypeCode);
            }
            let index = u32::try_from(bound.binding.token.raw().checked_sub(4)?).ok()?;
            view.binds.events.get(index).cloned()
        }
        Act::Toggle | Act::Drawing { .. } | Act::Near { .. } => None,
    }
}

/// The shared commands narrowed to the TUI's screen (client/tui/pages/README.md, 2, Offered).
#[must_use]
pub fn offered(root: &Domain, _words: &Words) -> Box<[temper_client_domain::pages::terminal::Command]> {
    use temper_client_domain::pages::terminal::Command;
    if landing(root) || change::page(root).is_some() {
        return Box::new([Command::Help, Command::Exit]);
    }
    let (task, in_copy) = if let Some(chat) = root.pages().chat() {
        let in_copy = match chat.copy() {
            temper_client_domain::pages::chat::Copy::Held(_) => true,
            temper_client_domain::pages::chat::Copy::Unknown | temper_client_domain::pages::chat::Copy::None => false,
        };
        (chat.task(root.client()), in_copy)
    } else {
        (None, false)
    };
    let chat = root.pages().chat().is_some();
    let project = root.pages().project().is_some();
    let picker = match (root.pages().me(root.client()), root.pages().choice().project()) {
        (Some(me), Some(project)) => match temper_client_domain::pages::choice::offer(me, project) {
            Some(models) => !models.is_empty(),
            None => false,
        },
        (Some(_), None) | (None, _) => false,
    };
    let no_delegate = match task {
        Some(task) => task.delegates.is_empty(),
        None => false,
    };
    let mut commands = List::with_capacity(14);
    for command in Command::ALL {
        let screen = match command {
            Command::Model | Command::Effort | Command::Speed => project && picker,
            Command::New => chat || project,
            Command::Pause => chat,
            Command::Close => chat && (no_delegate || in_copy),
            Command::StartOver => chat && no_delegate && !in_copy,
            Command::Help | Command::Exit => true,
            Command::Draft | Command::Chats | Command::Font | Command::Theme => false,
        };
        if screen && temper_client_view_parts::shared::offered(root, task, command) {
            commands.push(command).expect("at most Command::ALL commands");
        }
    }
    commands.into_boxed()
}

/// The launchpad's selection keys (temper/docs/design/client/tui/pages/launchpad.md).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Arrow {
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Escape,
    EnterList,
    Tab,
    BackTab,
    SelectTab(u32),
    ClosedChats,
    Open,
    Web,
}

fn row_page(row: Row, project: Option<u32>) -> Option<Address> {
    Some(match row {
        Row::Chat { task } => Address::Chat { task },
        Row::Goal { task } => Address::Task { task },
        Row::Need { target } => target.web_page(project),
        Row::Role { project, task } => Address::Team { project, role: Some(task) },
        Row::Preference { .. } | Row::EndedSummary { .. } | Row::ShowMoreEnded { .. } => return None,
    })
}

fn row_event(row: Row, web: Option<&[u8]>) -> Option<Event> {
    use temper_client_domain::pages::Act;
    Some(match row {
        Row::Chat { task } => Event::Act { act: Act::Go { address: Address::Chat { task } } },
        Row::Goal { .. } => Event::Open { address: copy_of(web.expect("the piece has a page")) },
        Row::EndedSummary { .. } => return None,
        Row::ShowMoreEnded { project } => Event::Act { act: Act::MoreEndedWork { project } },
        Row::Need { target } => Event::WalkFrom { target },
        Row::Role { project, task } => Event::Act { act: Act::Go { address: Address::Talk { project, task } } },
        Row::Preference { preference } => Event::ChangePreference { preference },
    })
}

fn turn_tab(keys: &LaunchpadKeys, forward: bool) -> Tab {
    let tabs = keys.tabs();
    let last = tabs.len().saturating_sub(1);
    for (index, &tab) in tabs.iter().enumerate() {
        if tab == keys.tab {
            let next = if forward {
                if index == last { 0 } else { index.saturating_add(1) }
            } else {
                index.checked_sub(1).unwrap_or(last)
            };
            return *tabs.get(next).expect("cycling stays in the drawn tabs");
        }
    }
    unreachable!("the open tab is drawn");
}

/// The event made by a launchpad or chat list key, or None for the key reader.
#[must_use]
pub fn arrow(view: &View, arrow: Arrow) -> Option<Event> {
    if let Some(selection) = &view.downloads {
        return selection.event(arrow);
    }
    if let Some(keys) = &view.waiting_keys {
        return match arrow {
            Arrow::Up => Some(Event::Waiting {
                pick: match keys.selected.checked_sub(1) {
                    Some(index) => keys.pick(index),
                    None => None,
                },
            }),
            Arrow::Down => Some(Event::Waiting { pick: keys.pick(keys.selected.saturating_add(1)) }),
            Arrow::EnterList | Arrow::Escape => Some(Event::Waiting { pick: None }),
            Arrow::Open | Arrow::Web => {
                let _pick = keys.pick(keys.selected)?;
                Some(Event::Open { address: view.focus.clone()? })
            }
            Arrow::Home
            | Arrow::End
            | Arrow::PageUp
            | Arrow::PageDown
            | Arrow::Tab
            | Arrow::BackTab
            | Arrow::SelectTab(_)
            | Arrow::ClosedChats => None,
        };
    }
    if (arrow == Arrow::EnterList || (arrow == Arrow::Up && view.waiting_up))
        && let Some(pick) = view.waiting_first
    {
        return Some(Event::Waiting { pick: Some(pick) });
    }
    if arrow == Arrow::Down
        && let Some(chat) = view.show_offers
    {
        return Some(Event::ShowOffers { chat });
    }
    if !view.list_entry {
        return None;
    }
    let keys = view.launchpad.as_ref()?;
    let last = view.rows.len().saturating_sub(1);
    if arrow == Arrow::Tab || arrow == Arrow::BackTab {
        return Some(Event::Tab { tab: turn_tab(keys, arrow == Arrow::Tab) });
    }
    let Some((index, true)) = view.picked else {
        let row = match arrow {
            Arrow::Down => view.first_row(),
            Arrow::Up => view.rows.get(last).copied(),
            Arrow::Escape | Arrow::EnterList => match view.picked() {
                Some((row, false)) if view.box_words == BoxWords::Slash => Some(row),
                Some(_) | None => view.first_row(),
            },
            Arrow::Home
            | Arrow::End
            | Arrow::PageUp
            | Arrow::PageDown
            | Arrow::Tab
            | Arrow::BackTab
            | Arrow::SelectTab(_)
            | Arrow::ClosedChats
            | Arrow::Open
            | Arrow::Web => None,
        }?;
        return Some(Event::Picked { row: Some(row) });
    };
    let next = match arrow {
        Arrow::Escape => return Some(Event::Picked { row: None }),
        Arrow::Up if index == 0 => return Some(Event::Picked { row: None }),
        Arrow::Up => index.saturating_sub(1),
        Arrow::Down => index.saturating_add(1),
        Arrow::Home => 0,
        Arrow::End => last,
        Arrow::PageUp => index.saturating_sub(keys.page_rows),
        Arrow::PageDown => index.saturating_add(keys.page_rows).min(last),
        Arrow::SelectTab(number) => {
            let index = usize::try_from(number.checked_sub(1)?).ok()?;
            return Some(Event::Tab { tab: *keys.tabs().get(index)? });
        }
        Arrow::ClosedChats => {
            return (keys.tab == Tab::Chats).then_some(Event::ClosedChats { shown: !keys.closed_shown });
        }
        Arrow::Open => return view.row_event.clone(),
        Arrow::Web if keys.tab == Tab::Config => return None,
        Arrow::Web => return Some(Event::Open { address: view.focus.clone()? }),
        Arrow::EnterList | Arrow::Tab | Arrow::BackTab => return None,
    };
    Some(Event::Picked { row: view.rows.get(next).copied() })
}

fn page_focus(root: &Domain, tui: &Tui) -> Option<Box<[u8]>> {
    if root.client().link().state == Link::SignedOut {
        return None;
    }
    let origin = tui.address();
    if box_web_ready(root, tui) && welcome::shown(root, tui) {
        return Some(crate::origin::page(origin, b"/"));
    }
    let page = if let Some(chat) = root.pages().chat() {
        if let Some(talk) = chat.talk() {
            Address::Team { project: talk.project, role: Some(talk.task) }
        } else {
            match chat.goal_from(root) {
                Some((goal, _)) => Address::Task { task: goal },
                None => Address::Chat { task: chat.task },
            }
        }
    } else {
        Address::Home { project: root.pages().project()? }
    };
    Some(page_address(root, origin, &page))
}
fn page_address(root: &Domain, origin: &crate::Origin, page: &Address) -> Box<[u8]> {
    match temper_client_domain::address::print(page, root.pages().me(root.client())) {
        Some(path) => crate::origin::page(origin, &path),
        None => crate::origin::page(origin, b"/"),
    }
}
/// The whole web address of the displayed focus (client/tui/pages/README.md).
#[must_use]
pub fn focus(view: &View) -> Option<&[u8]> {
    view.focus.as_deref()
}
// In front alone, beside the screen under a place not yet started (client/tui/box-web.md, 1).
fn box_web_ready(root: &Domain, tui: &Tui) -> bool {
    tui.front()
        && !landing(root)
        && tui.box_stage() == &crate::BoxStage::Running
        && match tui.box_state() {
            crate::BoxState::GaveUp { .. } | crate::BoxState::Stopping | crate::BoxState::Stopped { .. } => false,
            crate::BoxState::Running | crate::BoxState::Starting { .. } | crate::BoxState::Restarting { .. } => true,
        }
}
/// The picked chat's line, if it can be closed from the launchpad.
#[must_use]
pub fn picked_closable_chat<'a>(root: &'a Domain, tui: &Tui) -> Option<&'a jig_client::contract::TaskLine> {
    if tui.place().is_some() || landing(root) {
        return None;
    }
    let (Row::Chat { task }, _) = tui.picked()? else { return None };
    if tui.closed_chat(task) {
        return None;
    }
    root.pages().closable_chat(root.client(), task)
}

/// The chat whose name the TUI can edit (in the chat or on its picked launchpad row).
#[must_use]
pub fn rename_target<'a>(root: &'a Domain, tui: &Tui) -> Option<(u32, &'a jig_client::contract::Chip)> {
    let pages = root.pages();
    let client = root.client();
    if tui.place().is_some() || landing(root) {
        return None;
    }
    if let Some(chat) = pages.chat() {
        if !chat.renamable(client) {
            return None;
        }
        let task = chat.task(client)?;
        return Some((task.project, &task.chip));
    }
    let (Row::Chat { task }, _) = tui.picked()? else { return None };
    let row = pages.live_chat(client, task)?;
    if tui.closed_chat(task) {
        return None;
    }
    Some((row.project, &row.chip))
}

/// The TUI's own commands in their offered order (client/tui/pages/README.md).
#[must_use]
pub fn offered_own(root: &Domain, tui: &Tui) -> Box<[Own]> {
    if landing(root) {
        return Box::new([Own::Theme]);
    }
    if change::page(root).is_some() {
        return Box::new([Own::Web]);
    }
    let mut commands = List::with_capacity(u32::try_from(Own::ALL.len()).expect("own commands fit"));
    let box_ready = box_web_ready(root, tui);
    let sign_in = box_ready && tui.live_link().is_some();
    if welcome::shown(root, tui) {
        if sign_in {
            commands.push(Own::SignIn).expect("sign-in counted");
        }
        if box_ready {
            commands.push(Own::Web).expect("web counted");
        }
        commands.push(Own::Theme).expect("one theme command");
        return commands.into_boxed();
    }
    if root.pages().chat().is_some() {
        if can_send_file(root, tui) {
            commands.push(Own::Send).expect("chat commands counted");
        }
        if can_save_file(root, tui) {
            commands.push(Own::Files).expect("chat commands counted");
        }
        if conversation_drawn(root, tui) && waiting::list::first(root).is_some() {
            commands.push(Own::Waiting).expect("chat commands counted");
        }
        commands.push(Own::Web).expect("chat commands counted");
        if conversation_drawn(root, tui) && change::own(root).is_some() {
            commands.push(Own::Change).expect("change command counted");
        }
        if rename_target(root, tui).is_some() {
            commands.push(Own::Rename).expect("chat commands counted");
        }
        if sign_in {
            commands.push(Own::SignIn).expect("sign-in counted");
        }
    } else if let Some(project) = root.pages().project() {
        for command in Own::ALL {
            let offered = match command {
                Own::Ask => true,
                Own::Web => match tui.picked() {
                    Some((row, _)) => !row.blocks_open(),
                    None => true,
                },
                Own::Rename => rename_target(root, tui).is_some(),
                Own::Close => picked_closable_chat(root, tui).is_some(),
                Own::Talk => talk::available(root, project),
                Own::Project => foot::lists::other_projects(root, tui).is_some(),
                Own::Theme | Own::Waiting | Own::Send | Own::Files | Own::Change => false,
                Own::SignIn => sign_in,
            };
            if offered {
                commands.push(command).expect("at most Own::ALL commands");
            }
        }
    }
    commands.push(Own::Theme).expect("theme counted");
    commands.into_boxed()
}

/// Ctrl-o, decoded against the tree last built.
#[must_use]
pub fn pane_key(view: &View) -> Option<Event> {
    if view.waiting_focused() {
        return None;
    }
    let (_shown, mode) = view.pane?;
    Some(Event::Act { act: temper_client_domain::pages::Act::Mode { mode } })
}

/// Ctrl-t, decoded against the tree last built.
#[must_use]
pub fn calls_key(view: &View) -> Option<Event> {
    if view.conversation && !view.waiting_focused() { Some(Event::Calls) } else { None }
}
