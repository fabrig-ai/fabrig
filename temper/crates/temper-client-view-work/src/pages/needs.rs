//! The browser list and addressed need pages (temper/docs/design/client/pages/needs-you.md, 1).
#[cfg(test)]
mod limit_tests;
mod lines;

use super::{ask, follow_need};
use crate::{
    bindings::Bindings,
    look,
    words::{TimeForm, Times, Word, Words},
};
use alloc::boxed::Box;
use skein_ui::{Builder, Role, Run, Shortcut, State, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    address::{Filter, InboxDetail},
    forge::approvals::Approvals,
    pages::{
        Act,
        findings::Need as MergedNeed,
        inbox::Inbox,
        needs::{self, ANSWERED_ON_NEEDS},
        parts,
    },
};

pub(super) fn short_question(
    root: &Domain,
    card: &temper_client_domain::pages::inbox::Card,
    words: &Words,
) -> Box<[u8]> {
    let asked = ask::read(card, words, crate::shared::budgets(root));
    lines::card_words(&asked, words).2
}

pub fn main(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    rows: u32,
    times: &mut Times,
    sign_in: &crate::forge_sign_in::Forges,
) {
    if let Address::InboxDetail { filter, detail } = root.pages().address() {
        match detail {
            InboxDetail::Need(_) => detail_page(b, root, w, bindings, times, rows, sign_in, *filter),
            InboxDetail::About { asker, question } => about_page(b, root, w, bindings, *filter, (*asker, *question)),
            InboxDetail::Decided { project, number } => {
                super::decided::detail(b, root, w, bindings, times, *filter, *project, *number);
            }
        }
    } else {
        let filter = root.pages().address().inbox_filter().unwrap_or(Filter::ALL);
        list(b, root, w, bindings, times, rows, filter);
    }
}

fn about_label(asker: u64, question: u64) -> Box<[u8]> {
    use skein_lib::{Decimal, bytes::concat};
    concat(&[b"Question ", Decimal::of(question).as_bytes(), b" from task ", Decimal::of(asker).as_bytes()])
}

fn about_page(b: &mut Builder, root: &Domain, w: &Words, bindings: &mut Bindings, filter: Filter, key: (u64, u64)) {
    use temper_client_domain::pages::inbox::About;
    b.open(Role::Main);
    b.style(look::MAIN);
    b.style(look::NEED_DETAIL);
    b.open(Role::Slot);
    b.style(look::TASKS_DETAIL_BODY);
    link(b, bindings, &kicker(root, w, filter), Address::Inbox { filter }, look::WORK_KICKER);
    b.open(Role::Slot);
    b.style(look::NEED_BOX);
    ask::text(b, Role::Heading { level: 1 }, &about_label(key.0, key.1), look::FLOW_Q);
    match about(root) {
        Some(About::Shown(question)) => ask::text(b, Role::Paragraph, question.words.bytes(), look::ASK_CONTEXT),
        Some(About::Unavailable) => ask::text(b, Role::Status, b"Question unavailable.", look::WORK_BYLINE),
        Some(About::Reading(_)) | None => b.state(State::Busy),
    }
    b.close();
    b.close();
    b.close();
}

fn about(root: &Domain) -> Option<&temper_client_domain::pages::inbox::About> {
    root.pages().inbox()?.about.as_ref()
}

fn approvals(root: &Domain) -> Option<&Approvals> {
    root.forge().approvals_too_large(root.client()).is_none().then_some(root.forge().approvals())
}

fn list(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    rows: u32,
    filter: Filter,
) {
    b.open(Role::Main);
    b.style(look::MAIN);
    b.style(look::WORK_PAGE);
    b.style(look::NEEDS);
    let facts = parts::needs_facts(root, times.now);
    let parts = parts::needs(&facts);
    let inbox = root.pages().inbox();
    let session = root.pages().needs();
    let project = filter.project;
    let answered = recent(session, times, project);
    let empty = Approvals::default();
    let approvals = approvals(root).unwrap_or(&empty);
    let heading = w.say(Word::NeedsYou, &[]);
    if let Some(inbox) = inbox
        && let Some(refused) = inbox.too_large(root.client())
    {
        intro(b, root, w, filter, &heading, false);
        crate::common::too_large::part(b, w, &heading, refused);
    } else if let Some(inbox) = inbox
        && inbox.known()
    {
        let counted = session.counted(inbox, approvals);
        let done = parts.done;
        let sentence =
            if done { w.say(Word::HomeNeedsNone, &[]) } else { super::home::needs_sentence(w, counted, &heading) };
        let sentence = with_decisions(w, sentence, facts.showing);
        intro(b, root, w, filter, &sentence, done);
        if parts.list {
            open_rows(b, root, w, bindings, times, inbox, approvals);
        }
        if done
            && answered.is_empty()
            && let Some(address) = home_address(root)
        {
            link(b, bindings, &w.say(Word::RailHome, &[]), address, look::NEEDS_HOME);
        }
    }
    if !answered.is_empty() {
        answered_section(b, root, w, bindings, times, &answered);
    }
    if let Some(refused) = root.forge().approvals_too_large(root.client()) {
        crate::common::too_large::part(b, w, &heading, refused);
    }
    if parts.only {
        super::only_you::main(b, root, w, bindings);
    }
    decided(b, root, w, bindings, times);
    if let Some(project) = project {
        if let Some(refused) = session.findings().project_too_large(project) {
            let heading = w.say(Word::TellTitle, &[]);
            b.open(Role::Region);
            b.name(&heading);
            ask::text(b, Role::Heading { level: 2 }, &heading, look::HOME_HEAD);
            crate::common::too_large::part(b, w, &heading, refused);
            b.close();
        } else if parts.tell {
            super::tell::region(b, root, w, bindings, project);
        }
    }
    crate::confirm::main(b, root, w, bindings, rows);
    b.close();
}

pub(crate) fn decided(b: &mut Builder, root: &Domain, w: &Words, bindings: &mut Bindings, times: &mut Times) {
    let project = match root.pages().inbox() {
        Some(inbox) => inbox.filter.project,
        None => None,
    };
    let refused = root.pages().decided_too_large(project);
    let heading = w.say(Word::AllHomeDecidedTitle, &[]);
    for refused in refused {
        b.open(Role::Region);
        b.name(&heading);
        crate::common::too_large::part(b, w, &heading, refused);
        b.close();
    }
    if parts::needs(&parts::needs_facts(root, times.now)).decided
        && let Some(shown) = root.pages().decided(project, times.now)
    {
        super::decided::main(b, root, w, bindings, project, &shown, times);
    }
}
pub(crate) fn recent<'a>(
    session: &'a needs::Session,
    times: &mut Times,
    project: Option<u32>,
) -> Box<[&'a needs::Answered]> {
    let lines = session.answered(times.now, ANSWERED_ON_NEEDS, project);
    if let Some(line) = lines.first() {
        let at = skein_lib::Wall::from_nanos(line.at.as_nanos().saturating_add(ANSWERED_ON_NEEDS.as_nanos()));
        times.next = [times.next, Some(at)].into_iter().flatten().min();
    }
    lines
}

fn home_address(root: &Domain) -> Option<Address> {
    let filter = match root.pages().inbox() {
        Some(inbox) => inbox.filter.project,
        None => None,
    };
    let project = match filter.or(root.pages().project()) {
        Some(project) => project,
        None => root.pages().me(root.client())?.projects.get(0)?.project,
    };
    Some(
        if let Some(me) = root.pages().me(root.client())
            && me.projects.len() >= 2
        {
            Address::AllHome
        } else {
            Address::Home { project }
        },
    )
}

fn open_rows(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    inbox: &Inbox,
    approvals: &Approvals,
) {
    let session = root.pages().needs();
    let (count, cut) = super::home::needs_count(session.counted(inbox, approvals));
    let heading = w.say(if cut { Word::NeedsHeadCut } else { Word::HomeNeedsCount }, &[Hole::Number(u64::from(count))]);
    b.open(Role::Region);
    b.name(&heading);
    b.open(Role::Slot);
    b.style(look::WORK_SECTION_HEAD);
    b.open(Role::Heading { level: 2 });
    b.name(&heading);
    b.text(Run::Plain, &skein_lib::bytes::concat(&[&w.say(Word::NeedsYou, &[]), &w.say(Word::ToolSeparator, &[])]));
    b.text(Run::Strong, skein_lib::Decimal::of(u64::from(count)).as_bytes());
    if cut {
        b.text(Run::Strong, b"+");
    }
    b.close();
    ask::text(b, Role::Paragraph, &w.say(Word::NeedsOldest, &[]), look::WORK_BYLINE);
    b.close();
    b.open(Role::Slot);
    b.style(look::WORK_ROWS);
    for need in &session.all(inbox, approvals) {
        lines::row(b, root, w, bindings, times, inbox.filter, *need);
    }
    b.close();
    b.close();
}

fn answered_section(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    lines: &[&needs::Answered],
) {
    let heading =
        w.say(Word::NeedsAnsweredCount, &[Hole::Number(u64::try_from(lines.len()).expect("bounded answers"))]);
    b.open(Role::Region);
    b.name(&heading);
    b.open(Role::Slot);
    b.style(look::WORK_SECTION_HEAD);
    ask::text(b, Role::Heading { level: 2 }, &heading, look::HOME_HEAD);
    if let Some(address) = home_address(root) {
        ask::link(b, bindings, &w.say(Word::RailHome, &[]), address);
    }
    b.close();
    for line in lines {
        b.open(Role::Slot);
        b.style(look::DECISION_ROW);
        ask::text(b, Role::Text, &times.say(w, TimeForm::Clock, line.at), look::DECISION_TIME);
        b.open(Role::Slot);
        b.style(look::DECISION_WORDS);
        let title = ask::answered_title(w, line);
        ask::text(b, Role::Text, &title, look::DECISION_QUESTION);
        ask::text(b, Role::Text, &ask::answered_label(w, &line.label), look::DECISION_TOOK);
        b.close();
        b.open(Role::Slot);
        b.style(look::NEED_ANSWERED_STATUS);
        if line.held() {
            ask::button(
                b,
                bindings,
                &w.say(Word::ToastUndo, &[]),
                Act::Needs(needs::Act::Undo { subject: line.subject }),
                look::ANSWERED_UNDO,
            );
        }
        b.open(Role::Text);
        b.style(look::DECISION_STATUS);
        b.style(look::DECISION_LANDED);
        b.name(&w.say(Word::NeedsAnswered, &[]));
        b.text(Run::Plain, "✓".as_bytes());
        b.close();
        b.close();
        b.close();
    }
    b.close();
}

pub(super) fn address(filter: Filter, need: MergedNeed<'_>) -> Option<Address> {
    Some(Address::InboxDetail { filter, detail: InboxDetail::Need(need.key()?) })
}

pub(super) fn link(b: &mut Builder, bindings: &mut Bindings, title: &[u8], address: Address, style: skein_ui::Style) {
    crate::bindings::link(b, title, bindings.insert(Act::Go { address }));
    b.style(style);
    b.text(Run::Plain, title);
    b.close();
}

pub(super) fn band_kicker(w: &Words, title: &[u8]) -> Box<[u8]> {
    skein_lib::bytes::concat(&[&w.say(Word::NeedsYou, &[]), &w.say(Word::ToolSeparator, &[]), title])
}

pub(super) fn kicker(root: &Domain, w: &Words, filter: Filter) -> Box<[u8]> {
    if let Some(project) = filter.project {
        w.say(Word::NeedsProject, &[Hole::Name(lines::project_name(root, w, project))])
    } else {
        w.say(Word::NeedsAcross, &[])
    }
}

#[expect(clippy::too_many_arguments, reason = "the detail passes on the view row bound, forge addresses and filter")]
fn detail_page(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    rows: u32,
    sign_in: &crate::forge_sign_in::Forges,
    filter: Filter,
) {
    let inbox = root.pages().inbox();
    let session = root.pages().needs();
    let empty = Approvals::default();
    let approvals = approvals(root).unwrap_or(&empty);
    let selected = match inbox {
        Some(inbox) => session.open_all(inbox, approvals),
        None => None,
    };
    let ready = match selected {
        Some(need) => need.ready(root),
        None => false,
    };
    b.open(Role::Main);
    b.style(look::MAIN);
    b.style(look::WORK_PAGE);
    b.style(look::NEED_DETAIL);
    if !ready {
        b.state(State::Busy);
    }
    b.open(Role::Slot);
    b.style(look::TASKS_DETAIL_BODY);
    let kicker = kicker(root, w, filter);
    crate::bindings::link(b, &kicker, bindings.insert(Act::Go { address: Address::Inbox { filter } }));
    b.style(look::WORK_KICKER);
    b.text(Run::Plain, &kicker);
    b.close();
    b.open(Role::Slot);
    b.style(look::NEED_BOX);
    if let (Some(inbox), Some(need)) = (inbox, selected) {
        let line = lines::Line::read(root, need, w, times);
        b.open(Role::Slot);
        b.style(look::NEED_HEAD);
        let source = lines::ChatSource::read(root, need);
        let kind = line.kind_with_task(w, source.as_ref());
        ask::text(b, Role::Text, &kind, look::NEED_KIND);
        let open = session.all(inbox, approvals);
        if let Some(position) = position(&open, need) {
            let answered = recent(session, times, filter.project).len();
            let (_, cut) = super::home::needs_count(session.counted(inbox, approvals));
            nav(b, w, bindings, &open, position, answered, cut);
        }
        b.close();
        let text = if ready { &line.question } else { &line.pending_title };
        ask::text(b, Role::Heading { level: 1 }, text, look::FLOW_Q);
        line.facts(b, root, w, bindings, times, filter, source.as_ref());
        if ready {
            b.open(Role::Slot);
            b.style(look::NEED_BODY);
            match need {
                MergedNeed::Existing(needs::Need::Card(card)) => {
                    card_body(b, root, w, bindings, times, card, rows, source.as_ref());
                }
                MergedNeed::Existing(needs::Need::Approval(row)) => approval(b, root, row, w, bindings, sign_in),
                MergedNeed::Existing(needs::Need::Follow { row, .. }) => {
                    follow_need::context(b, row, w);
                    follow_need::acts(b, row, w, bindings);
                }
                MergedNeed::Existing(needs::Need::Stock(row)) => {
                    super::stock_need::context(b, root, row, w);
                    super::stock_need::open(b, row, w, bindings);
                }
                MergedNeed::Existing(needs::Need::RoleFile(_)) | MergedNeed::Row(_) => {}
            }
            b.close();
        } else {
            ask::text(b, Role::Status, &w.say(Word::NeedsReading, &[]), look::WORK_BYLINE);
        }
    } else {
        ask::text(b, Role::Status, &w.say(Word::NeedsReading, &[]), look::WORK_BYLINE);
    }
    if let Some(inbox) = inbox
        && let Some(refused) = inbox.too_large(root.client())
    {
        crate::common::too_large::part(b, w, &kicker, refused);
    }
    if let Some(refused) = root.forge().approvals_too_large(root.client()) {
        crate::common::too_large::part(b, w, &kicker, refused);
    }
    b.close();
    b.close();
    crate::confirm::main(b, root, w, bindings, rows);
    b.close();
}

fn position(open: &[MergedNeed<'_>], selected: MergedNeed<'_>) -> Option<usize> {
    for (i, need) in open.iter().enumerate() {
        if need.same(selected) {
            return Some(i);
        }
    }
    None
}

fn nav(
    b: &mut Builder,
    w: &Words,
    bindings: &mut Bindings,
    open: &[MergedNeed<'_>],
    position: usize,
    answered: usize,
    cut: bool,
) {
    let next = position.checked_add(1).expect("bounded needs");
    let place = w.say(
        if cut { Word::NeedsProgressCut } else { Word::NeedsProgress },
        &[
            Hole::Number(u64::try_from(answered.checked_add(next).expect("bounded needs")).expect("bounded count")),
            Hole::Number(
                u64::try_from(answered.checked_add(open.len()).expect("bounded needs")).expect("bounded count"),
            ),
        ],
    );
    b.open(Role::Group);
    b.style(look::NEED_NAV);
    let previous = match position.checked_sub(1) {
        Some(i) => open.get(i).copied(),
        None => None,
    };
    step(b, bindings, &w.say(Word::NeedsPreviousNeed, &[]), Shortcut::LEFT, previous);
    b.text(Run::Plain, &place);
    step(b, bindings, &w.say(Word::NeedsNextNeed, &[]), Shortcut::RIGHT, open.get(next).copied());
    b.close();
}

fn step(b: &mut Builder, bindings: &mut Bindings, name: &[u8], shortcut: Shortcut, need: Option<MergedNeed<'_>>) {
    b.open(Role::Button);
    b.name(name);
    if let Some(need) = need
        && let Some(key) = need.key()
    {
        b.bind(bindings.insert(Act::StepNeed { key }));
        b.shortcut(shortcut);
    } else {
        b.state(State::Disabled);
    }
    b.close();
}

#[expect(clippy::too_many_arguments, reason = "the detail passes on the card, its source and the page bounds")]
fn card_body(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    card: &temper_client_domain::pages::inbox::Card,
    rows: u32,
    source: Option<&lines::ChatSource<'_>>,
) {
    let session = root.pages().needs();
    let mut asked = ask::read(card, w, crate::shared::budgets(root));
    ask::primary_first(&mut asked);
    let group = session.findings().group(MergedNeed::Existing(needs::Need::Card(card)));
    if let Some(group) = &group {
        b.open(Role::Paragraph);
        super::findings::group_from(b, root, group, w, times, false);
        b.close();
        super::findings::group_rows(b, group, w, times);
    } else {
        let need = temper_client_domain::pages::findings::Need::Existing(needs::Need::Card(card));
        super::findings::group_refused(b, root, w, need);
    }
    context(b, root, &asked, w, rows);
    let quote = if let Some(parsed) = &mut asked.parsed
        && source.is_some()
        && let Some((reason, quote)) = chat_context(&parsed.context)
    {
        let quote: Box<[u8]> = quote.into();
        parsed.context = reason.into();
        Some(quote)
    } else {
        None
    };
    ask::whole_parts(b, &asked, w, bindings);
    if let (Some(source), Some(quote)) = (source, quote) {
        b.open(Role::Paragraph);
        b.style(look::NEED_ASKED_AS);
        w.text(b, Word::NeedAskerQuote, &[Hole::Name(w.say(source.kind(), &[]))]);
        b.open(Role::Text);
        b.style(look::NEED_ASKED_QUOTE);
        b.text(Run::Plain, &skein_lib::bytes::concat(&["“".as_bytes(), &quote, "”".as_bytes()]));
        b.close();
        b.close();
    }
    limit_hold(b, root, w, bindings, card);
    if let Some(outcome) = session.refused(card.object) {
        crate::confirm::answer_refusal(b, w, outcome);
    }
    if card.key.is_some() || card.outcome.is_some() {
        crate::confirm::card_controls(b, root, card, w, bindings);
    } else {
        card_acts(b, root, &asked, w, bindings);
    }
    ask::held_output(b, card, w, bindings);
}

// The card's last context line is written by the chat, not supplied by
// the maker of the reason (temper-engine-domain-forge/src/away.rs).
fn chat_context(context: &[u8]) -> Option<(&[u8], &[u8])> {
    let mut start = 0;
    for (at, &byte) in context.iter().enumerate().rev() {
        if byte == b'\n' {
            start = at.saturating_add(1);
            break;
        }
    }
    let quote = context.get(start..)?.strip_prefix(b"Your work asks: ")?;
    Some((context.get(..start)?.trim_ascii_end(), quote))
}

fn card_acts(b: &mut Builder, root: &Domain, asked: &ask::Asked<'_>, w: &Words, bindings: &mut Bindings) {
    let card = asked.card;
    match asked.kind {
        ask::Kind::Question => question_reply(b, root, asked, w, bindings),
        ask::Kind::Words | ask::Kind::Proposal | ask::Kind::Held | ask::Kind::Funds { .. } | ask::Kind::PersonTask => {
            b.open(Role::Slot);
            b.style(look::ASK_CHOICES);
            crate::confirm::needs_controls(b, root, card, w, bindings);
            b.close();
            if let Some(task) = super::inbox::source_task(card.object) {
                ask::button(
                    b,
                    bindings,
                    &w.say(Word::HomeOpen, &[]),
                    Act::Go { address: Address::Task { task } },
                    look::ASK_QUIET,
                );
            }
        }
    }
}

pub(super) fn limit_hold(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    card: &temper_client_domain::pages::inbox::Card,
) {
    use temper_client_domain::pages::limit_settings;
    let state = root.pages().limit_settings();
    let Some(held) = state.hold(card) else { return };
    limit_details(
        b,
        w,
        bindings,
        held,
        limit_settings::owner(root.pages().me(root.client())),
        state.ready() && card.key.is_none(),
        state.refused(held.task),
    );
}
fn limit_details(
    b: &mut Builder,
    w: &Words,
    bindings: &mut Bindings,
    held: &temper_client_protocol_wire::v1::LimitHold,
    owner: bool,
    ready: bool,
    refused: Option<&jig_client::Outcome>,
) {
    use temper_client_domain::pages::limit_settings;
    ask::text(
        b,
        Role::Paragraph,
        &w.say(
            Word::NeedsLimit,
            &[Hole::Name(held.limit.clone()), Hole::Number(held.configured), Hole::Number(held.needed)],
        ),
        look::SETTINGS_DETAIL,
    );
    if owner {
        if let Some(figure) = limit_settings::raise_figure(held.configured, held.needed) {
            let label = w.say(Word::NeedsLimitRaise, &[Hole::Name(held.limit.clone()), Hole::Number(figure)]);
            b.open(Role::Button);
            b.name(&label);
            b.bind(
                bindings.insert(Act::LimitSettings(limit_settings::Act::Raise {
                    task: held.task,
                    revision: held.revision,
                })),
            );
            if !ready {
                b.state(State::Disabled);
            }
            b.close();
        }
    } else {
        ask::text(b, Role::Paragraph, &w.say(Word::NeedsLimitOwner, &[]), look::SETTINGS_DETAIL);
    }
    if let Some(outcome) = refused {
        crate::confirm::outcome_words(b, w, outcome);
    }
}

/// The copy chat's inline cards use the same question words and answer controls as Needs you.
pub(super) fn chat_cards(b: &mut Builder, root: &Domain, w: &Words, bindings: &mut Bindings) {
    let Some(inbox) = root.pages().inbox() else { return };
    let mut region = false;
    for card in &root.pages().needs().open(inbox) {
        if !needs::inline_card(root, card) || card.key.is_some() {
            continue;
        }
        if !region {
            b.open(Role::Region);
            b.name(b"Asks you");
            region = true;
        }
        let mut asked = ask::read(card, w, crate::shared::budgets(root));
        ask::primary_first(&mut asked);
        let (_, question, _) = lines::card_words(&asked, w);
        b.open(Role::Slot);
        b.style(look::NEED_BOX);
        b.key(super::inbox::card_key(card.object));
        ask::text(b, Role::Heading { level: 2 }, &question, look::FLOW_Q);
        ask::whole_parts(b, &asked, w, bindings);
        if let Some(outcome) = root.pages().needs().refused(card.object) {
            crate::confirm::answer_refusal(b, w, outcome);
        }
        question_reply(b, root, &asked, w, bindings);
        b.close();
    }
    if region {
        b.close();
    }
}

fn question_reply(b: &mut Builder, root: &Domain, asked: &ask::Asked<'_>, w: &Words, bindings: &mut Bindings) {
    if let Some(parsed) = &asked.parsed
        && !parsed.choices.is_empty()
    {
        b.open(Role::Slot);
        b.style(look::ASK_CHOICES);
        choice_buttons(b, asked.card.object, parsed, w, bindings);
        tell(b, root, asked.card, w, bindings, true);
        b.close();
    } else {
        tell(b, root, asked.card, w, bindings, false);
    }
}

pub(super) fn tell(
    b: &mut Builder,
    root: &Domain,
    card: &temper_client_domain::pages::inbox::Card,
    w: &Words,
    bindings: &mut Bindings,
    folded: bool,
) {
    let words = match &card.words {
        Some(words) => words.bytes(),
        None => b"",
    };
    let over = needs::reply_excess(root.pages(), root.client(), card);
    b.open(if folded { Role::Disclosure } else { Role::Slot });
    b.style(look::NEED_TELL);
    if folded {
        b.name(&w.say(Word::HomeCardTell, &[]));
        if !words.is_empty() || root.pages().needs().replying(card.object) {
            b.state(State::Expanded);
        }
    }
    let label = w.say(Word::NeedsTell, &[]);
    b.open(Role::TextArea);
    b.name(&label);
    b.placeholder(&label);
    b.bind(bindings.insert(Act::CardWords { object: card.object, words: Box::default() }));
    b.value(words, temper_client_domain::pages::shown(root.pages()));
    b.close();
    if !words.trim_ascii().is_empty() {
        b.open(Role::Button);
        b.style(look::RECOMMENDED);
        b.name(&w.say(Word::Send, &[]));
        b.bind(bindings.insert(Act::Needs(needs::Act::SendReply { object: card.object })));
        if over != 0 {
            b.state(State::Disabled);
        }
        b.close();
    }
    super::session::over(b, w, over);
    b.close();
}

fn approval(
    b: &mut Builder,
    root: &Domain,
    row: &temper_client_domain::forge::approvals::Row,
    w: &Words,
    bindings: &mut Bindings,
    sign_in: &crate::forge_sign_in::Forges,
) {
    for line in &super::approval::sentences(row, super::approval::viewer(root), w) {
        ask::text(b, Role::Paragraph, line, look::ASK_CONTEXT);
    }
    super::approval::size(b, row, w);
    b.open(Role::Slot);
    b.style(look::ASK_CHOICES);
    if row.yours == temper_client_domain::forge::approvals::Yours::Counts
        && let Some(address) = super::approval::address(row, sign_in)
    {
        let label = super::approval::review_words(row, w);
        b.open(Role::Link);
        b.style(look::RECOMMENDED);
        b.name(&label);
        b.external(&address);
        b.text(Run::Plain, &label);
        b.close();
    }
    b.close();
    ask::button(
        b,
        bindings,
        &w.say(Word::HomeOpen, &[]),
        Act::Go { address: Address::Task { task: row.task } },
        look::ASK_QUIET,
    );
}

fn with_decisions(w: &Words, sentence: Box<[u8]>, showing: u32) -> Box<[u8]> {
    if showing > 0 {
        let decided = if showing == 1 {
            w.say(Word::NeedsDecidedOne, &[])
        } else {
            let number = match super::home::number_word(showing) {
                Some(word) => w.say(word, &[]),
                None => skein_lib::Decimal::of(u64::from(showing)).as_bytes().into(),
            };
            w.say(Word::NeedsDecidedMany, &[Hole::Name(number)])
        };
        crate::accounts::words::join(&[&sentence, b" ", &decided])
    } else {
        sentence
    }
}

fn intro(b: &mut Builder, root: &Domain, w: &Words, filter: Filter, sentence: &[u8], done: bool) {
    b.open(Role::Slot);
    b.style(look::WORK_INTRO);
    ask::text(b, Role::Paragraph, &kicker(root, w, filter), look::WORK_KICKER);
    ask::text(b, Role::Heading { level: 1 }, sentence, look::WORK_HEADLINE);
    if done {
        ask::text(b, Role::Paragraph, &w.say(Word::NeedsDone, &[]), look::WORK_LANDING);
    }
    b.close();
}

pub(crate) fn choices(b: &mut Builder, asked: &ask::Asked<'_>, w: &Words, bindings: &mut Bindings) {
    if let Some(parsed) = &asked.parsed
        && !parsed.choices.is_empty()
    {
        b.open(Role::Slot);
        b.style(look::ASK_CHOICES);
        choice_buttons(b, asked.card.object, parsed, w, bindings);
        b.close();
    }
}

fn choice_buttons(
    b: &mut Builder,
    object: jig_client::contract::ObjectKey,
    parsed: &temper_client_domain::question::Parsed,
    w: &Words,
    bindings: &mut Bindings,
) {
    let primary = parsed.primary();
    for (i, choice) in parsed.choices.iter().enumerate() {
        draw_choice(b, object, choice, primary == Some(i), w, bindings);
    }
}

pub(super) fn draw_choice(
    b: &mut Builder,
    object: jig_client::contract::ObjectKey,
    choice: &temper_client_domain::question::Choice,
    primary: bool,
    w: &Words,
    bindings: &mut Bindings,
) {
    b.open(Role::Button);
    b.name(&choice.words);
    b.bind(bindings.insert(Act::Needs(needs::Act::Choose { object, words: choice.words.clone() })));
    b.style(if primary { look::RECOMMENDED } else { look::ASK_QUIET });
    if choice.recommended {
        if w.shell == crate::words::Shell::Terminal {
            b.text(Run::Plain, &choice.words);
            b.text(Run::Plain, &w.say(Word::ToolSeparator, &[]));
        }
        ask::text(b, Role::Text, &w.say(Word::NeedsRecommended, &[]), look::REC);
    }
    b.close();
}

fn context(b: &mut Builder, root: &Domain, asked: &ask::Asked<'_>, w: &Words, rows: u32) {
    let Some(page) = &asked.card.page else { return };
    match asked.kind {
        ask::Kind::Question => return,
        ask::Kind::Words | ask::Kind::Proposal | ask::Kind::Held | ask::Kind::Funds { .. } | ask::Kind::PersonTask => {}
    }
    b.open(Role::Slot);
    b.style(look::ASK_CONTEXT);
    let budgets = crate::shared::budgets(root);
    if let jig_client::contract::ReadValue::Escalation(held) = page {
        crate::common::hold::account(b, held, w, budgets);
        let text = &held.task.spec.specification.words;
        crate::cards::specification_words(b, text, crate::shared::after_title(text, held.task.chip.title.bytes()), w);
    }
    if let jig_client::contract::ReadValue::PersonTask(task) = page {
        let text = &task.spec.specification.words;
        let body = if ask::title_in_from(asked.card) {
            crate::shared::after_title(text, task.task.title.bytes())
        } else {
            text.bytes()
        };
        crate::cards::specification_words(b, text, body, w);
        crate::cards::specification_facts(b, &task.spec, w);
    }
    match asked.kind {
        ask::Kind::Proposal => {
            crate::confirm::facts_at(b, page, w, rows, crate::cards::Place::Inbox, budgets);
            if let jig_client::contract::ObjectKey::Proposal(key) = asked.card.object {
                crate::cards::proposal::owned_approval(b, root, key.number, w);
            }
        }
        ask::Kind::Words | ask::Kind::Question | ask::Kind::PersonTask | ask::Kind::Held | ask::Kind::Funds { .. } => {}
    }
    b.close();
}

pub(crate) fn path_line(b: &mut Builder, root: &Domain, w: &Words, need: needs::Need<'_>) {
    if let Some(path) = crate::shared::path(root, w, need) {
        ask::text(b, Role::Paragraph, &path, look::NEED_PATH);
    }
}

pub(crate) fn why_line(b: &mut Builder, root: &Domain, w: &Words, need: needs::Need<'_>) {
    if let Some(why) = crate::shared::why(root, w, need) {
        ask::text(b, Role::Paragraph, &why, look::WHY);
    }
}
