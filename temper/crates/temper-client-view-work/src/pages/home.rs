//! A project's first page (temper/docs/design/client/pages/README.md).
//! A stopped try (temper/docs/design/domain/trial.md, 6.3).
pub(crate) use crate::common::home::{kicker, need_words, needs_count, needs_sentence, number_word};
use crate::common::home::{landed_sentence, top_line};
mod landing;
mod progress;
pub(super) mod tiles;

use crate::{
    bindings::Bindings,
    look,
    words::{Shell, TimeForm, Times},
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_ui::{Builder, Role, Run, Shortcut, State, phrases::Hole};
use temper_client_domain::{
    Address, ChatsFilter, Domain,
    forge::{
        self,
        forges::{Connection, Kind, Mode, Start},
    },
    pages::{
        Act,
        home::{
            Act as HomeAct, AddField, AddRefused, AddSheet, CopyLine, CopyState, Facts, Mode as HomeMode, Repository,
            Status, dashboard,
        },
        parts,
        work::{self, recent},
    },
};
use temper_client_protocol_wire::v1::PointTone;

/// A project's first page (temper/docs/design/client/pages/README.md).
#[expect(
    clippy::too_many_arguments,
    reason = "Home draws page controls and a trial retry with their respective bindings"
)]
pub fn main(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    accounts: &mut crate::accounts::Bindings,
    project: u32,
    times: &mut Times,
    rows: u32,
    _sign_in: &crate::forge_sign_in::Forges,
) {
    let me = root.pages().me(root.client());
    let name = crate::pages::project_name(me, project);
    let fallback = w.say(Word::Project, &[Hole::Number(u64::from(project))]);
    let name = name.as_deref().unwrap_or(&fallback);
    let facts = temper_client_domain::pages::home::facts(root, project, times.now);
    let parts = parts::home(&facts.parts_facts());
    b.open(Role::Main);
    b.style(look::MAIN);
    b.style(look::HOME);
    if parts.frame {
        b.style(look::HOME_COMPACT);
        top(b, w, bindings, &facts, times);
        b.open(Role::Slot);
        b.style(look::HOME_AREA);
        if open_mode(b, w, &facts, HomeMode::Brief) {
            brief(b, w, bindings, &facts, times, parts.brief);
            b.close();
        }
        let clock = recent::Clock::new(times.now, w.zone_minutes);
        let mut landed = None;
        if open_mode(b, w, &facts, HomeMode::Dashboard) {
            landed = recent::dashboard_window(root, project, &clock);
            let tile = match &landed {
                Some(window) => Some(dashboard::landed(window, &clock, &facts.status)),
                None => None,
            };
            let counts = dashboard::facts(root, project, tile);
            tiles::draw(b, w, bindings, project, &facts, counts, times, crate::shared::budgets(root));
            b.close();
        }
        b.close();
        b.open(Role::Slot);
        b.style(look::HOME_LIST);
        match facts.mode {
            HomeMode::Brief => progress::draw(b, w, bindings, root, project, &facts, times),
            HomeMode::Dashboard => {
                let flight = work::flight(root, project);
                super::work::Rows { root, words: w, bindings, times, project }.sections(
                    b,
                    flight.as_ref(),
                    landed.as_ref(),
                );
            }
        }
        b.close();
        stopped_try(b, root, w, accounts, times);
        if !root.has_goals(project) {
            chats(b, root, w, bindings, project, times);
        }
    } else {
        begin_intro(b, root, w, bindings, accounts, name, times);
        to_begin(b, w, bindings, project, name, &facts);
    }
    landing::foot(b, w, bindings, project, &facts, times);
    if parts.ask {
        super::home_cards::ask_line(b, root, w, bindings);
    }
    crate::confirm::main(b, root, w, bindings, rows);
    add_sheet(b, root, w, bindings, name);
    b.close();
}

fn begin_intro(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    accounts: &mut crate::accounts::Bindings,
    name: &[u8],
    times: &mut Times,
) {
    b.open(Role::Slot);
    b.style(look::HOME_INTRO);
    text(b, Role::Paragraph, &kicker(w, None, times), Some(look::HOME_KICKER));
    text(b, Role::Heading { level: 1 }, &w.say(Word::HomeProjectReady, &[Hole::Name(name.into())]), None);
    b.open(Role::Slot);
    b.style(look::HOME_LEDES);
    if let Some(lede) = begin_lede(root, w) {
        text(b, Role::Paragraph, &lede, Some(look::HOME_LEDE));
    }
    let (_, more) = crate::common::accounts::home_accounts(root);
    go(b, bindings, &w.say(more, &[]), Address::Accounts, None);
    b.close();
    stopped_try(b, root, w, accounts, times);
    b.close();
}

/// The browser keeps both states of the top line and area, not of the list.
fn open_mode(b: &mut Builder, w: &Words, facts: &Facts, mode: HomeMode) -> bool {
    let shown = facts.mode == mode;
    if !shown && w.shell == Shell::Terminal {
        return false;
    }
    b.open(Role::Slot);
    if !shown {
        b.style(look::HOME_HIDDEN);
    }
    true
}

fn top(b: &mut Builder, w: &Words, bindings: &mut Bindings, facts: &Facts, times: &mut Times) {
    b.open(Role::Slot);
    b.style(look::HOME_TOP_LINE);
    b.open(Role::Slot);
    b.style(look::HOME_TOP_STATES);
    for mode in [HomeMode::Brief, HomeMode::Dashboard] {
        if open_mode(b, w, facts, mode) {
            let line = top_line(w, facts, times, mode);
            b.open(Role::Paragraph);
            b.style(look::HOME_KICKER);
            b.name(&line.words);
            b.text(Run::Plain, &line.words);
            if line.refresh {
                let label = w.say(Word::HomeRefresh, &[]);
                b.text(Run::Plain, b" ");
                if facts.mode == mode {
                    b.state(State::InlineActs);
                    button(b, bindings, &label, Act::Home(HomeAct::Refresh), look::HOME_REFRESH, false);
                } else {
                    text(b, Role::Text, &label, Some(look::HOME_REFRESH));
                }
            }
            b.close();
            b.close();
        }
    }
    b.close();
    switch(b, w, bindings, facts);
    b.close();
}

fn switch(b: &mut Builder, w: &Words, bindings: &mut Bindings, facts: &Facts) {
    let on = facts.status_agent();
    if !on && w.shell == Shell::Terminal {
        return;
    }
    b.open(Role::Slot);
    b.style(look::SEG);
    b.style(look::HOME_SWITCH);
    if !on {
        b.style(look::HOME_HIDDEN);
        b.close();
        return;
    }
    for (mode, word) in [(HomeMode::Brief, Word::HomeBrief), (HomeMode::Dashboard, Word::HomeDashboard)] {
        b.open(Role::Button);
        b.name(&w.say(word, &[]));
        if mode == facts.mode {
            b.state(State::Pressed);
        }
        b.bind(bindings.insert(Act::Home(HomeAct::Choose(mode))));
        b.close();
    }
    b.close();
}

fn brief(b: &mut Builder, w: &Words, bindings: &mut Bindings, facts: &Facts, times: &mut Times, show_brief: bool) {
    match &facts.status {
        Status::Shown(document) if !document.status_agent => return,
        Status::Shown(_) | Status::Unknown | Status::TooLarge(_) => {}
    }
    b.open(Role::Slot);
    b.style(look::HOME_BRIEF);
    if let Status::TooLarge(refused) = facts.status {
        crate::common::too_large::part(b, w, &w.say(Word::HomeBrief, &[]), refused);
        b.close();
        return;
    }
    let headline = landed_sentence(w, facts, times);
    if !headline.is_empty() {
        text(b, Role::Heading { level: 1 }, &headline, None);
    }
    let brief = if show_brief { facts.brief() } else { None };
    let (points, tones): (&[_], &[_]) = match brief {
        Some(brief) => (brief.points.as_slice(), brief.tones.as_slice()),
        None => (&[], &[]),
    };
    let unpaid = brief.is_none() && facts.refreshing_from.is_none() && facts.unpaid();
    let writing = brief.is_none() && !unpaid && facts.writing();
    b.open(Role::List);
    b.style(look::HOME_POINTS);
    for index in 0..4 {
        if let Some(point) = points.get(index) {
            b.open(Role::Item);
            brief_point(b, w, point, tones.get(index).unwrap_or(&PointTone::None));
        } else if index == 0 && unpaid {
            b.open(Role::Item);
            b.open(Role::Paragraph);
            b.state(State::InlineActs);
            b.text(Run::Plain, &w.say(Word::HomeUnpaid, &[]));
            b.text(Run::Plain, b" ");
            go(b, bindings, &w.say(Word::SettingsAccountsTab, &[]), Address::Accounts, None);
            b.close();
        } else if w.shell == Shell::Browser {
            b.open(Role::Item);
            if writing {
                empty_shape(b, look::HOME_PALE);
            } else {
                b.style(look::HOME_HIDDEN);
            }
        } else {
            continue;
        }
        b.close();
    }
    b.close();
    if let Some(brief) = brief {
        let at = times.say(w, TimeForm::Clock, skein_lib::Wall::from_nanos(brief.at));
        text(b, Role::Paragraph, &w.say(Word::HomeByline, &[Hole::Name(at)]), Some(look::HOME_BYLINE));
    } else if writing {
        writing_byline(b, w, &facts.status, times);
    } else if !unpaid && facts.brief_deferred() {
        text(b, Role::Paragraph, &w.say(Word::HomeBriefDeferred, &[]), Some(look::HOME_BYLINE));
    }
    b.close();
}

fn brief_point(b: &mut Builder, w: &Words, point: &[u8], tone: &PointTone) {
    let (style, phrase) = match tone {
        PointTone::Landed => (look::HOME_POINT_LANDED, Word::HomePointLanded),
        PointTone::Moving => (look::HOME_POINT_MOVING, Word::HomePointMoving),
        PointTone::Trouble => (look::HOME_POINT_TROUBLE, Word::HomePointTrouble),
        PointTone::NeedsYou => (look::HOME_POINT_NEEDS, Word::HomePointNeedsYou),
        PointTone::None => {
            b.text(Run::Plain, point);
            return;
        }
    };
    if w.shell == Shell::Browser {
        b.style(style);
        b.text(Run::Plain, point);
    } else {
        w.text(b, phrase, &[Hole::Name(skein_lib::bytes::copy_of(point))]);
    }
}

/// The writing form can carry a run's time after its words (temper/docs/design/client/pages/home-writing.md, 1).
fn writing_byline(b: &mut Builder, w: &Words, status: &Status, times: &mut Times) {
    b.open(Role::Paragraph);
    b.style(look::HOME_BYLINE);
    b.style(look::HOME_WRITING);
    if w.shell == Shell::Browser {
        empty_shape(b, look::HOME_SPINNER);
    }
    w.text(b, Word::HomeWriting, &[]);
    if let Status::Shown(document) = status
        && let Some(since) = document.writing_since
    {
        b.open(Role::Text);
        b.style(look::HOME_WRITING_TIME);
        b.text(Run::Plain, &times.writing(w, skein_lib::Wall::from_nanos(since)));
        b.close();
    }
    b.close();
}

fn empty_shape(b: &mut Builder, style: skein_ui::Style) {
    b.open(Role::Text);
    b.style(style);
    b.close();
}

fn stopped_try(b: &mut Builder, root: &Domain, w: &Words, bindings: &mut crate::accounts::Bindings, times: &mut Times) {
    if let Some((why, account)) = crate::common::model_check::stopped(root, w, times) {
        text(b, Role::Paragraph, &why, Some(look::HOME_BYLINE));
        if let Some(to) = bindings.insert(crate::accounts::Meaning::Try { account }) {
            crate::flow::control(b, crate::flow::Control::Button { name: &w.say(Word::WelcomeTryAgain, &[]), to });
        }
    }
}
fn begin_lede(root: &Domain, w: &Words) -> Option<Box<[u8]>> {
    let (key, _) = crate::common::accounts::home_accounts(root);
    let mut lede = Box::default();
    if let Some(account) = crate::common::accounts::first_usable_kind(root, w) {
        lede = if key { w.say(Word::HomeAgentsKey, &[]) } else { w.say(Word::HomeAgentsOn, &[Hole::Name(account)]) };
    }
    for row in &forge::listed::rows(root.forges(), forge::connect::playground(root.forge())) {
        if row.mode == Mode::Fake {
            continue;
        }
        match row.connection {
            Connection::Connected { .. } => {
                let sentence = if row.kind == Kind::Forgejo && row.mode == Mode::Owned {
                    w.say(if lede.is_empty() { Word::HomeForgeHere } else { Word::HomeAndForgeHere }, &[])
                } else {
                    w.say(
                        if lede.is_empty() { Word::HomeForge } else { Word::HomeAndForge },
                        &[Hole::Name(crate::forge::connect::name(w, row, root))],
                    )
                };
                lede = crate::accounts::words::join(&[&lede, &sentence]);
                break;
            }
            Connection::NotConnected
            | Connection::NotSetUp
            | Connection::SettingUp { .. }
            | Connection::SetUpFailed { .. }
            | Connection::Connecting
            | Connection::Stopped { .. } => {}
        }
    }
    if lede.is_empty() { None } else { Some(crate::accounts::words::join(&[&lede, b"."])) }
}
// A project without goals shows at most five chats.
const ROWS: usize = 5;
fn open_section_head(b: &mut Builder, heading: &[u8]) {
    b.open(Role::Slot);
    b.style(look::HOME_HEAD);
    text(b, Role::Heading { level: 2 }, heading, None);
}

fn row_words(b: &mut Builder, w: &Words, title: &[u8], when: &[u8]) {
    b.text(Run::Plain, title);
    b.open(Role::Text);
    b.style(look::HOME_WHEN);
    if w.shell == Shell::Terminal {
        b.run(Run::Plain, &w.say(Word::ToolSeparator, &[]));
    }
    b.run(Run::Plain, when);
    b.close();
}
fn chats(b: &mut Builder, root: &Domain, w: &Words, bindings: &mut Bindings, project: u32, times: &mut Times) {
    let chats = root.pages().chats();
    let (refused, live, ended, cut) = match chats {
        Some(chats) => {
            (chats.too_large(root.client()), chats.live(root.client()), chats.closed_rows(), chats.more_closed())
        }
        None => (None, None, &[][..], false),
    };
    let live_rows = match live {
        Some(rows) => rows.as_slice(),
        None => &[],
    };
    let known = match chats {
        Some(chats) => chats.known(root.client()),
        None => false,
    };
    let count = live_rows.len().checked_add(ended.len()).expect("chat rows fit");
    b.open(Role::Region);
    b.style(look::HOME_CHATS);
    b.name(&w.say(Word::Chats, &[]));
    open_section_head(b, &w.say(Word::Chats, &[]));
    if count > 0 && (live.is_some() || known) {
        let word = if cut { Word::HomeAllChatsCut } else { Word::HomeAllChats };
        let label = w.say(word, &[Hole::Number(u64::try_from(count).expect("chat count fits"))]);
        let name = w.say(Word::HomeAllChatsName, &[Hole::Name(label.clone())]);
        crate::bindings::link(
            b,
            &name,
            bindings.insert(Act::Go { address: Address::Chats { filter: ChatsFilter::All } }),
        );
        b.text(Run::Plain, &label);
        b.close();
    }
    b.close();
    if let Some(refused) = refused {
        crate::common::too_large::part(b, w, &w.say(Word::Chats, &[]), refused);
    }
    if count == 0 {
        if known && refused.is_none() {
            text(b, Role::Paragraph, &w.say(Word::NoChats, &[]), Some(look::HOME_EMPTY));
        }
    } else {
        b.open(Role::List);
        b.style(look::HOME_ROWS);
        for line in live_rows.iter().chain(ended.iter()).take(ROWS) {
            b.open(Role::Item);
            let status = match root.pages().me(root.client()) {
                Some(me) => crate::shared::chat_state(root, line, me, w),
                None => Box::default(),
            };
            let age = times.say(w, TimeForm::Span, line.ended_at.unwrap_or(line.last_activity));
            let title = crate::shared::row_title(line.chip.title.bytes());
            let name = w.say(
                Word::HomeChatName,
                &[Hole::Name(title.clone()), Hole::Name(status.clone()), Hole::Name(age.clone())],
            );
            crate::bindings::link(
                b,
                &name,
                bindings.insert(Act::Go { address: Address::Chat { task: line.chip.task } }),
            );
            let when = crate::accounts::words::join(&[&status, &w.say(Word::ToolSeparator, &[]), &age]);
            row_words(b, w, &title, &when);
            b.close();
            b.close();
        }
        b.close();
    }
    if live.is_some() && known && !root.has_goals(project) {
        text(b, Role::Paragraph, &w.say(Word::HomeChatsSentence, &[]), Some(look::HOME_FACTS));
    }
    b.close();
}

fn text(b: &mut Builder, role: Role, words: &[u8], style: Option<skein_ui::Style>) {
    b.open(role);
    if let Some(style) = style {
        b.style(style);
    }
    b.name(words);
    b.text(Run::Plain, words);
    b.close();
}
fn step(b: &mut Builder, w: &Words, number: u64, done: bool, heading: &[u8], detail: &[u8]) {
    b.open(Role::Item);
    b.style(look::HOME_STEP);
    if done {
        b.style(look::HOME_DONE);
    }
    let heading = match w.shell {
        Shell::Browser => heading.into(),
        Shell::Terminal => {
            let done = if done { w.say(Word::HomeDone, &[]) } else { Box::default() };
            crate::accounts::words::join(&[&w.say(Word::HomeNumber, &[Hole::Number(number)]), &done, heading])
        }
    };
    text(b, Role::Heading { level: 3 }, &heading, None);
    if !detail.is_empty() {
        text(b, Role::Paragraph, detail, None);
    }
}
fn acts(b: &mut Builder) {
    b.open(Role::Slot);
    b.style(look::HOME_ACTS);
}
fn go(b: &mut Builder, bindings: &mut Bindings, label: &[u8], address: Address, style: Option<skein_ui::Style>) {
    crate::bindings::link(b, label, bindings.insert(Act::Go { address }));
    if let Some(style) = style {
        b.style(style);
    }
    b.text(Run::Plain, label);
    b.close();
}
fn button(b: &mut Builder, bindings: &mut Bindings, label: &[u8], act: Act, style: skein_ui::Style, disabled: bool) {
    b.open(Role::Button);
    b.style(style);
    b.name(label);
    if disabled {
        b.state(State::Disabled);
    }
    b.bind(bindings.insert(act));
    b.close();
}
fn optional(b: &mut Builder, w: &Words) {
    let optional = w.say(Word::HomeOptional, &[]);
    let optional = match w.shell {
        Shell::Browser => optional,
        Shell::Terminal => crate::accounts::words::join(&[&optional, b" "]),
    };
    b.open(Role::Text);
    b.style(look::HOME_TAG);
    b.run(Run::Plain, &optional);
    b.close();
}
fn begin_head(b: &mut Builder, w: &Words, bindings: &mut Bindings) {
    open_section_head(b, &w.say(Word::HomeBegin, &[]));
    if w.shell == Shell::Browser {
        optional(b, w);
    }
    let skip = w.say(Word::HomeSkip, &[]);
    b.open(Role::Button);
    b.style(look::HOME_SKIP);
    b.name(&skip);
    b.bind(bindings.insert(Act::SkipToBegin));
    if w.shell == Shell::Terminal {
        optional(b, w);
        b.text(Run::Plain, &skip);
    }
    b.close();
    b.close();
}
fn to_begin(b: &mut Builder, w: &Words, bindings: &mut Bindings, project: u32, name: &[u8], facts: &Facts) {
    let heading = w.say(Word::HomeBegin, &[]);
    b.open(Role::Region);
    b.style(look::HOME_BEGIN);
    b.name(&heading);
    begin_head(b, w, bindings);
    let left = facts.left();
    let note = if left == 3 {
        Word::BeginThreeLeft
    } else if left == 2 {
        Word::BeginTwoLeft
    } else {
        Word::BeginOneLeft
    };
    text(b, Role::Paragraph, &w.say(note, &[]), Some(look::HOME_NOTE));
    if facts.skip_refused {
        text(b, Role::Alert, &w.say(Word::HomeSkipRefused, &[]), None);
    }
    b.open(Role::List);
    b.style(look::HOME_STEPS);
    repository_step(b, w, bindings, project, name, &facts.repository);
    step(b, w, 2, facts.chat == Some(true), &w.say(Word::BeginChat, &[]), &w.say(Word::BeginChatDetail, &[]));
    if facts.chat == Some(false) {
        acts(b);
        button(b, bindings, &w.say(Word::NewChat, &[]), Act::OpenNewChatSheet { project }, look::HOME_PRIMARY, false);
        b.close();
    }
    b.close();
    step(
        b,
        w,
        3,
        facts.ways == Some(true),
        &w.say(Word::BeginWays, &[]),
        &w.say(Word::BeginWaysDetail, &[Hole::Number(u64::from(facts.offered))]),
    );
    if facts.ways == Some(false) {
        acts(b);
        go(b, bindings, &w.say(Word::BeginSeeWays, &[]), Address::Settings { project }, None);
        b.close();
    }
    b.close();
    b.close();
    b.close();
}
#[expect(clippy::too_many_lines, reason = "the repository step draws each state in its precedence order")]
fn repository_step(
    b: &mut Builder,
    w: &Words,
    bindings: &mut Bindings,
    project: u32,
    name: &[u8],
    repository: &Repository,
) {
    let adoption = w.say(Word::Adoption, &[]);
    match repository {
        Repository::Unknown => return,
        Repository::Copying { lines } => {
            let mut title = Word::HomeCopyAct;
            for line in lines {
                if line.state == CopyState::Making {
                    title = Word::HomeAddTitle;
                }
            }
            step(b, w, 1, false, &w.say(title, &[]), &[]);
            for line in lines {
                copy_line(b, w, bindings, name, line);
            }
        }
        Repository::CopiesIn { names } => {
            let (title, detail) = if names.len() == 1 {
                (Word::HomeCopyIn, Word::HomeCopyInDetail)
            } else {
                (Word::HomeCopiesIn, Word::HomeCopiesInDetail)
            };
            step(
                b,
                w,
                1,
                true,
                &w.say(title, &[Hole::Name(join_names(names)), Hole::Name(name.into())]),
                &w.say(detail, &[]),
            );
        }
        Repository::CopyOffer { addresses, .. } => {
            let Some(first) = addresses.first() else { return };
            step(b, w, 1, false, &w.say(Word::HomeCopyOffer, &[Hole::Name(first.clone())]), &[]);
            for address in addresses.iter().skip(1) {
                text(b, Role::Paragraph, address, None);
            }
            acts(b);
            button(b, bindings, &w.say(Word::HomeCopyAct, &[]), Act::CopyOffered, look::HOME_PRIMARY, false);
            b.close();
        }
        Repository::In { owner, name: repo } => {
            step(
                b,
                w,
                1,
                true,
                &w.say(Word::HomeIn, &[Hole::Name(owner.clone()), Hole::Name(repo.clone()), Hole::Name(name.into())]),
                &w.say(Word::HomeInDetail, &[]),
            );
        }
        Repository::Adopting(first) => {
            step(
                b,
                w,
                1,
                false,
                &w.say(
                    Word::HomeAdopting,
                    &[Hole::Name(first.owner.clone()), Hole::Name(first.name.clone()), Hole::Name(name.into())],
                ),
                &w.say(Word::HomeAdoptingDetail, &[]),
            );
        }
        Repository::Offer { first, refused } => {
            step(
                b,
                w,
                1,
                false,
                &adoption,
                &w.say(Word::HomeOffer, &[Hole::Name(first.owner.clone()), Hole::Name(first.name.clone())]),
            );
            if let Some(answer) = refused {
                first_refused(b, w, first, answer);
            }
            acts(b);
            button(b, bindings, &w.say(Word::HomeAdoptLink, &[]), Act::AdoptFirst, look::HOME_PRIMARY, false);
            b.close();
        }
        Repository::FirstEnded { first, refused, recovery } => {
            use temper_client_domain::pages::home::Recovery;
            let detail = match recovery {
                Recovery::Checking => Box::default(),
                Recovery::First => {
                    w.say(Word::HomeOffer, &[Hole::Name(first.owner.clone()), Hole::Name(first.name.clone())])
                }
                Recovery::Form => w.say(Word::HomeNone, &[]),
            };
            step(b, w, 1, false, &adoption, &detail);
            if let Some(answer) = refused {
                first_refused(b, w, first, answer);
            } else {
                let holes = &[Hole::Name(first.owner.clone()), Hole::Name(first.name.clone())];
                text(b, Role::Alert, &w.say(Word::HomeAdoptionUnknown, holes), None);
            }
            match recovery {
                Recovery::Checking => {}
                Recovery::First => {
                    acts(b);
                    button(b, bindings, &w.say(Word::HomeAdoptLink, &[]), Act::AdoptFirst, look::HOME_PRIMARY, false);
                    b.close();
                }
                Recovery::Form => {
                    acts(b);
                    go(
                        b,
                        bindings,
                        &w.say(Word::HomeAdoptLink, &[]),
                        Address::Adopt { project },
                        Some(look::HOME_PRIMARY),
                    );
                    b.close();
                }
            }
        }
        Repository::GitHub { account } => {
            let detail = match account {
                Some(account) => w.say(Word::HomeGitHub, &[Hole::Name(account.clone())]),
                None => w.say(Word::HomeNone, &[]),
            };
            step(b, w, 1, false, &adoption, &detail);
            acts(b);
            go(b, bindings, &w.say(Word::HomeAdoptLink, &[]), Address::Adopt { project }, Some(look::HOME_PRIMARY));
            b.close();
        }
        Repository::Add { .. } => add_step(b, w, bindings, project),
        Repository::None => {
            step(b, w, 1, false, &adoption, &w.say(Word::HomeNone, &[]));
            acts(b);
            go(b, bindings, &w.say(Word::HomeAdoptLink, &[]), Address::Adopt { project }, Some(look::HOME_PRIMARY));
            b.close();
        }
    }
    b.close();
}
fn first_refused(
    b: &mut Builder,
    w: &Words,
    first: &temper_client_domain::pages::welcome::First,
    answer: &forge::Answer,
) {
    use temper_client_domain::pages::welcome::FirstSource;

    let selected = match first.source {
        FirstSource::Selected { .. } => true,
        FirstSource::Made => false,
    };
    if selected && answer == &forge::Answer::ForgeRefused(forge::Reason::PrefixOccupied) {
        text(b, Role::Alert, &w.say(Word::HomeAdoptionPrefixesOccupied, &[]), None);
        return;
    }
    let forge = skein_lib::Decimal::of(u64::from(first.forge));
    crate::forge::page::outcome(b, (&first.owner, &first.name, b"temper/", forge.as_bytes()), answer, w, w.name_bytes);
}
fn add_step(b: &mut Builder, w: &Words, bindings: &mut Bindings, project: u32) {
    step(b, w, 1, false, &w.say(Word::HomeAddTitle, &[]), &w.say(Word::HomeAddDetail, &[]));
    acts(b);
    for (start, word) in [(Start::Empty, Word::HomeAddEmpty), (Start::Copies, Word::HomeAddCopy)] {
        button(b, bindings, &w.say(word, &[]), Act::AddOpen { start }, look::HOME_SMALL, false);
    }
    go(b, bindings, &w.say(Word::HomeAddOther, &[]), Address::Adopt { project }, Some(look::HOME_QUIET));
    b.close();
}
fn join_names(names: &[Box<[u8]>]) -> Box<[u8]> {
    let mut joined: Box<[u8]> = Box::default();
    for name in names {
        let separator = if joined.is_empty() { b"".as_slice() } else { b", ".as_slice() };
        joined = skein_lib::bytes::concat(&[&joined, separator, name]);
    }
    joined
}
fn copy_line(b: &mut Builder, w: &Words, bindings: &mut Bindings, project: &[u8], line: &CopyLine) {
    b.open(Role::Slot);
    b.style(look::HOME_COPY);
    let label = match &line.state {
        CopyState::Running { host } => w.say(
            Word::HomeCopying,
            &[Hole::Name(line.org.clone()), Hole::Name(line.name.clone()), Hole::Name(host.clone())],
        ),
        CopyState::Making => w.say(Word::HomeMaking, &[Hole::Name(line.org.clone()), Hole::Name(line.name.clone())]),
        CopyState::Waiting => w.say(Word::HomeCopyWaiting, &[]),
        CopyState::Adopting => w.say(
            Word::HomeAdopting,
            &[Hole::Name(line.org.clone()), Hole::Name(line.name.clone()), Hole::Name(project.into())],
        ),
        CopyState::In => {
            b.style(look::HOME_DONE);
            let name = skein_lib::bytes::concat(&[&line.org, b"/", &line.name]);
            let label = w.say(Word::HomeCopyIn, &[Hole::Name(name), Hole::Name(project.into())]);
            match w.shell {
                Shell::Browser => label,
                Shell::Terminal => crate::accounts::words::join(&[&w.say(Word::HomeDone, &[]), &label]),
            }
        }
        CopyState::Failed { words } => words.clone(),
    };
    text(b, Role::Paragraph, &label, None);
    match &line.state {
        CopyState::Failed { .. } => {
            acts(b);
            button(
                b,
                bindings,
                &w.say(Word::HomeCopyAgain, &[]),
                Act::CopyAgain { org: line.org.clone(), name: line.name.clone() },
                look::HOME_QUIET,
                false,
            );
            b.close();
        }
        CopyState::Running { .. } | CopyState::Making | CopyState::Waiting | CopyState::Adopting | CopyState::In => {}
    }
    b.close();
}

fn add_sheet(b: &mut Builder, root: &Domain, w: &Words, bindings: &mut Bindings, project: &[u8]) {
    let Some(home) = root.pages().home() else { return };
    let Some(sheet) = &home.add else { return };
    let title = w.say(Word::HomeAddSheet, &[Hole::Name(project.into())]);
    b.open(Role::Dialog);
    b.style(look::WELCOME_SHEET);
    b.name(&title);
    b.open(Role::Slot);
    b.style(look::WELCOME_SHEET_HEAD);
    text(b, Role::Heading { level: 2 }, &title, None);
    text(b, Role::Paragraph, &w.say(Word::HomeAddSheetLead, &[]), None);
    b.close();
    let legend = w.say(Word::HomeAddLegend, &[]);
    b.open(Role::ChoiceGroup);
    b.style(look::WELCOME_START);
    b.name(&legend);
    text(b, Role::Heading { level: 3 }, &legend, Some(look::WELCOME_LEGEND));
    for (start, title, detail) in [
        (Start::Empty, Word::WelcomeForgejoEmpty, Word::WelcomeForgejoEmptyDetail),
        (Start::Copies, Word::WelcomeForgejoCopies, Word::HomeAddCopiesDetail),
    ] {
        b.open(Role::Slot);
        b.style(look::WELCOME_OPTION);
        b.open(Role::Choice);
        b.name(&w.say(title, &[]));
        if sheet.start == start {
            b.state(State::Selected);
        }
        if sheet.out.is_some() {
            b.state(State::Disabled);
        }
        b.bind(bindings.insert(Act::AddChoose { start }));
        b.close();
        text(b, Role::Paragraph, &w.say(detail, &[]), None);
        b.close();
        if sheet.start == start {
            add_fields(b, root, w, bindings, sheet);
        }
    }
    b.close();
    if let Some(refused) = &sheet.refused {
        add_alert(b, w, refused);
    }
    b.open(Role::Slot);
    b.style(look::WELCOME_SHEET_FOOT);
    b.open(Role::Button);
    b.name(&w.say(Word::Cancel, &[]));
    b.bind(bindings.insert(Act::AddClose));
    b.shortcut(Shortcut::ESCAPE);
    if sheet.out.is_some() {
        b.state(State::Disabled);
    }
    b.close();
    button(b, bindings, &w.say(Word::HomeAddIt, &[]), Act::AddSubmit, look::FLOW_PRIMARY, sheet.out.is_some());
    b.close();
    b.close();
}
fn add_fields(b: &mut Builder, root: &Domain, w: &Words, bindings: &mut Bindings, sheet: &AddSheet) {
    b.open(Role::Slot);
    b.style(look::WELCOME_OPTION_MORE);
    match sheet.start {
        Start::Empty => {
            for (field, word, value) in [
                (AddField::Org, Word::SetupOrganization, &sheet.org),
                (AddField::Name, Word::WelcomeForgejoName, &sheet.name),
            ] {
                b.open(Role::Slot);
                b.open(Role::TextField);
                b.state(State::SubmitsOnEnter);
                b.name(&w.say(word, &[]));
                b.value(value, temper_client_domain::pages::shown(root.pages()));
                b.bind(bindings.insert(Act::AddWrite { field, words: Box::default() }));
                if sheet.out.is_some() {
                    b.state(State::Disabled);
                }
                if let Some(AddRefused::Blank | AddRefused::Invalid(_)) = sheet.refused {
                    b.state(State::Invalid);
                }
                b.close();
                b.close();
            }
        }
        Start::Copies => {
            let addresses = w.say(Word::WelcomeForgejoAddresses, &[]);
            text(b, Role::Paragraph, &addresses, None);
            b.open(Role::TextArea);
            b.name(&addresses);
            b.placeholder(&w.say(Word::WelcomeForgejoAddressHint, &[]));
            b.value(&sheet.addresses, temper_client_domain::pages::shown(root.pages()));
            b.bind(bindings.insert(Act::AddWrite { field: AddField::Addresses, words: Box::default() }));
            if sheet.out.is_some() {
                b.state(State::Disabled);
            }
            if let Some(AddRefused::Copies(_)) = sheet.refused {
                b.state(State::Invalid);
            }
            b.close();
        }
        Start::Sample | Start::Nothing => {}
    }
    b.close();
}
fn add_alert(b: &mut Builder, w: &Words, refused: &AddRefused) {
    use temper_client_protocol_wire::v1::MakeRefusal;
    let why: &[u8] = match refused {
        AddRefused::Blank => {
            text(b, Role::Alert, &w.say(Word::WelcomeSheetBlank, &[]), None);
            return;
        }
        AddRefused::Copies(refused) => {
            crate::forge::connect::copies_alert(b, w, refused);
            return;
        }
        AddRefused::Invalid(_) => b"invalid",
        AddRefused::Make(why) => match why {
            MakeRefusal::NoSuchForge => b"no such forge",
            MakeRefusal::NotOffered => b"not offered",
            MakeRefusal::NotOwner => b"not owner",
            MakeRefusal::Invalid => b"invalid",
            MakeRefusal::HomeHeld => b"The project has a home already.",
            MakeRefusal::Full => b"full",
            MakeRefusal::NotFailed => b"It is not failed.",
        },
        AddRefused::Unknown => b"no answer; try again",
    };
    text(b, Role::Alert, &w.say(Word::HomeAddRefused, &[Hole::Name(why.into())]), None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use temper_client_domain::pages::welcome::{First, FirstSource};
    use temper_client_view_kit as f;

    #[test]
    fn home_explains_the_github_prefix_collision_and_preserves_the_forgejo_words() {
        for (source, expected) in [
            (
                FirstSource::Selected { installation: 1, repository: 2 },
                b"The automatic branch prefixes are already in use. Choose an unused prefix in the adoption form."
                    .as_slice(),
            ),
            (
                FirstSource::Made,
                b"Branches under temper/ are not this deployment's. Choose an unused branch prefix.".as_slice(),
            ),
        ] {
            let first = First { forge: 1, owner: b"team".as_slice().into(), name: b"widget".as_slice().into(), source };
            let mut b = Builder::new(&f::tree_limits());
            first_refused(&mut b, &f::words(), &first, &forge::Answer::ForgeRefused(forge::Reason::PrefixOccupied));
            assert_eq!(f::text(&b.finish()).as_ref(), expected);
        }
    }
}
