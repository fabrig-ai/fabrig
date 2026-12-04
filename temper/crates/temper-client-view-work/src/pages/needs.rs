//! Closed rows, the open sheet and the phone's pager (temper/docs/design/client/pages/needs-you.md, 1).
#[cfg(test)]
mod limit_tests;
use super::{ask, follow_need};
use crate::{
    bindings::Bindings,
    look,
    words::{Times, Word, Words},
};
use alloc::boxed::Box;
use skein_ui::{Builder, Role, Run, Shortcut, State, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    forge::approvals::Approvals,
    pages::{
        Act,
        findings::Need as MergedNeed,
        inbox::Inbox,
        needs::{self, ANSWERED_ON_NEEDS},
        parts, stop_asking,
    },
};

pub fn main(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    rows: u32,
    times: &mut Times,
    sign_in: &crate::forge_sign_in::Forges,
) {
    b.open(Role::Main);
    b.style(look::MAIN);
    b.style(look::NEEDS);
    let facts = parts::needs_facts(root, times.now);
    let parts = parts::needs(&facts);
    let inbox = root.pages().inbox();
    let session = root.pages().needs();
    let project = match inbox {
        Some(inbox) => inbox.filter.project,
        None => None,
    };
    let lines = recent(session, times, project);
    let approvals_refused = root.forge().approvals_too_large(root.client());
    let empty = Approvals::default();
    let approvals = if approvals_refused.is_some() { &empty } else { root.forge().approvals() };
    let too_large = match inbox {
        Some(inbox) => inbox.too_large(root.client()),
        None => None,
    };
    if let Some(refused) = too_large {
        let heading = w.say(Word::NeedsYou, &[]);
        b.open(Role::Region);
        b.name(&heading);
        ask::text(b, Role::Heading { level: 1 }, &heading, look::HOME_HEAD);
        crate::common::too_large::part(b, w, &heading, refused);
        b.close();
        ask::answered_lines(b, &lines, w, bindings);
    } else if parts.list
        && let Some(inbox) = inbox
        && let Some(shown) = session.shown_all(inbox, approvals)
    {
        flow(b, root, w, bindings, times, inbox, &lines, rows, sign_in, approvals, shown);
    } else if approvals_refused.is_some() {
        let heading = w.say(Word::NeedsYou, &[]);
        ask::text(b, Role::Heading { level: 1 }, &heading, look::HOME_HEAD);
        ask::answered_lines(b, &lines, w, bindings);
    } else if parts.done {
        b.open(Role::Slot);
        b.style(look::NEEDS_INTRO);
        ask::text(b, Role::Paragraph, &w.say(Word::NeedsYou, &[]), look::HOME_KICKER);
        ask::text(b, Role::Heading { level: 1 }, &w.say(Word::InboxNeedsEmpty, &[]), look::FLOW_Q);
        ask::text(b, Role::Paragraph, &w.say(Word::NeedsDone, &[]), look::HOME_LEDE);
        b.close();
        ask::answered_lines(b, &lines, w, bindings);
        if let Some(address) = home_address(root) {
            b.open(Role::Paragraph);
            crate::bindings::link(b, &w.say(Word::RailHome, &[]), bindings.insert(Act::Go { address }));
            b.style(look::NEEDS_HOME);
            b.text(Run::Plain, &w.say(Word::RailHome, &[]));
            b.close();
            b.close();
        }
    }
    if let Some(refused) = approvals_refused {
        crate::common::too_large::part(b, w, &w.say(Word::NeedsYou, &[]), refused);
    }
    if let Some(inbox) = inbox {
        super::findings::refused_list(b, root, w, inbox.filter);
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

#[expect(clippy::too_many_arguments, reason = "the flow passes the view's row bound to its card facts")]
fn flow(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    inbox: &Inbox,
    lines: &[&needs::Answered],
    rows: u32,
    sign_in: &crate::forge_sign_in::Forges,
    approvals: &Approvals,
    shown: MergedNeed<'_>,
) {
    let session = root.pages().needs();
    let open = session.all(inbox, approvals);
    let opened = session.open_all(inbox, approvals);
    let counted = session.counted(inbox, approvals);
    let (count, cut) = super::home::needs_count(counted);
    let open_count = match counted {
        temper_client_domain::pages::home::Needs::Count { count, .. } => count,
        temper_client_domain::pages::home::Needs::Unknown => 0,
    };
    let total = lines
        .len()
        .checked_add(usize::try_from(open_count).expect("bounded needs"))
        .expect("bounded session and inbox");
    let position = position(&open, shown);
    let at = lines.len().checked_add(position).expect("bounded session").checked_add(1).expect("bounded session");
    let head = w.say(
        if cut { Word::NeedsProgressCut } else { Word::NeedsProgress },
        &[
            Hole::Number(u64::try_from(at).expect("bounded count")),
            Hole::Number(u64::try_from(total).expect("bounded count")),
        ],
    );
    b.open(Role::Slot);
    b.style(look::NEEDS_BAR);
    if let Some(address) = home_address(root) {
        ask::link(b, bindings, &w.say(Word::NeedsYou, &[]), address);
    }
    ask::text(b, Role::Text, &head, look::NEEDS_BAR_AT);
    b.close();
    intro(b, root, w, counted, times.now);
    b.open(Role::Slot);
    b.style(look::NEEDS_HEAD);
    let heading = w.say(if cut { Word::NeedsHeadCut } else { Word::HomeNeedsCount }, &[Hole::Number(u64::from(count))]);
    b.open(Role::Heading { level: 2 });
    b.style(look::HOME_HEAD);
    b.name(&heading);
    b.text(Run::Plain, &skein_lib::bytes::concat(&[&w.say(Word::NeedsYou, &[]), &w.say(Word::ToolSeparator, &[])]));
    b.text(Run::Strong, skein_lib::Decimal::of(u64::from(count)).as_bytes());
    if cut {
        b.text(Run::Strong, b"+");
    }
    b.close();
    ask::text(b, Role::Text, &w.say(Word::NeedsOldest, &[]), look::HOME_KICKER);
    b.close();
    for need in &open {
        closed_row(b, root, *need, w, bindings, times);
    }
    if shown.ready(root) {
        let corner = if opened.is_some() {
            Some(Corner {
                place: &head,
                escape: !confirmation_takes_escape(root, inbox),
                previous: match position.checked_sub(1) {
                    Some(i) => open.get(i).copied(),
                    None => None,
                },
                next: open.get(position.checked_add(1).expect("bounded open needs")).copied(),
            })
        } else {
            None
        };
        match shown {
            MergedNeed::Existing(needs::Need::Card(card)) => {
                card_main(b, root, w, bindings, times, card, rows, corner);
            }
            MergedNeed::Existing(needs::Need::Approval(row)) => {
                approval(b, root, row, w, bindings, times, sign_in, corner);
            }
            MergedNeed::Existing(need @ needs::Need::Follow { row, .. }) => {
                follow(b, root, need, row, w, bindings, times, corner);
            }
            MergedNeed::Finding(card) => {
                open_card(b, w, bindings, &card.row.title, corner);
                super::findings::body(b, root, card, w, bindings, times);
                b.close();
            }
            MergedNeed::Row(_) => {}
        }
    }
    if !lines.is_empty() {
        b.open(Role::Slot);
        b.style(look::ANSWERED_SECTION);
        ask::text(b, Role::Heading { level: 2 }, &w.say(Word::NeedsAnswered, &[]), look::HOME_HEAD);
        ask::answered_lines(b, lines, w, bindings);
        b.close();
    }
}

fn position(open: &[MergedNeed<'_>], shown: MergedNeed<'_>) -> usize {
    for (i, need) in open.iter().enumerate() {
        if need.same(shown) {
            return i;
        }
    }
    unreachable!("shown need is in the list")
}

fn closed_row(
    b: &mut Builder,
    root: &Domain,
    need: temper_client_domain::pages::findings::Need<'_>,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
) {
    b.open(Role::Button);
    b.style(look::NEED_ROW);
    b.bind(bindings.insert(need.open()));
    from_all(b, root, need, w, bindings, times);
    let question = match need {
        temper_client_domain::pages::findings::Need::Existing(needs::Need::Card(card)) => {
            let budgets = crate::shared::budgets(root);
            let asked = ask::bounded(card, w, budgets);
            match asked.kind {
                ask::Kind::Held => Some(crate::shared::hold_sentence(card.document(), w, budgets)),
                ask::Kind::PersonTask => None,
                ask::Kind::Question if ask::title_in_from(card) => None,
                ask::Kind::Words | ask::Kind::Question | ask::Kind::Funds { .. } | ask::Kind::Proposal => {
                    Some(asked.short)
                }
            }
        }
        temper_client_domain::pages::findings::Need::Existing(needs::Need::Approval(row)) => {
            Some(super::approval::question(row, w))
        }
        temper_client_domain::pages::findings::Need::Existing(needs::Need::Follow { row, .. }) => {
            Some(follow_need::question(row, w))
        }
        temper_client_domain::pages::findings::Need::Finding(card) => Some(card.row.title.clone()),
        temper_client_domain::pages::findings::Need::Row(_) => None,
    };
    if let Some(question) = question {
        ask::text(b, Role::Text, &question, look::ASK_QUESTION);
    }
    if let temper_client_domain::pages::findings::Need::Existing(needs::Need::Card(card)) = need
        && let Some(outcome) = root.pages().needs().refused(card.object)
    {
        let line = crate::shared::answer_feedback(outcome, w).words();
        ask::text(b, Role::Text, &line, look::REFUSAL);
    }
    b.close();
}

fn row_from(b: &mut Builder, root: &Domain, row: &jig_client::contract::InboxEntry, w: &Words, times: &mut Times) {
    let title = super::inbox::row_title(row, w);
    let when = super::inbox::row_when(row, w, times);
    let later =
        if root.pages().needs().later(row.card_key()) { w.say(Word::NeedsLaterMeta, &[]) } else { Box::default() };
    let suffix = skein_lib::bytes::concat(&[&w.say(Word::ToolSeparator, &[]), &when]);
    let overdue = super::inbox::overdue(Some(row), times);
    b.open(Role::Text);
    b.style(look::ASK_META);
    if root.pages().inbox().expect("row inbox").filter.project.is_none()
        && let Some(project) = row.project
        && let Some(name) = super::project_name(root.pages().me(root.client()), project)
    {
        ask::text(b, Role::Text, &name, look::CHIP);
    }
    b.open(Role::Text);
    b.run(Run::Plain, &title);
    b.run(Run::Plain, &suffix);
    if overdue {
        overdue_text(b, &super::inbox::overdue_words(w));
    }
    if !later.is_empty() {
        b.text(Run::Plain, &later);
    }
    b.close();
    b.close();
}

fn overdue_text(b: &mut Builder, words: &[u8]) {
    b.open(Role::Text);
    b.style(look::NEED_OVERDUE);
    b.text(Run::Plain, words);
    b.close();
}

fn confirmation_takes_escape(root: &Domain, inbox: &Inbox) -> bool {
    let Some(open) = root.pages().confirmation() else { return false };
    for card in &inbox.cards {
        if card.object == open.object {
            // Withdraw also has a dialog when the card's read was refused.
            return card.page.is_some() || open.act == jig_client::contract::ActKind::Withdraw;
        }
    }
    false
}

struct Corner<'a> {
    place: &'a [u8],
    escape: bool,
    previous: Option<MergedNeed<'a>>,
    next: Option<MergedNeed<'a>>,
}

impl Corner<'_> {
    fn draw(&self, b: &mut Builder, w: &Words, bindings: &mut Bindings) {
        b.open(Role::Group);
        b.style(look::NEED_NAV);
        step(b, bindings, &w.say(Word::NeedsPreviousNeed, &[]), Shortcut::LEFT, self.previous);
        b.text(Run::Plain, self.place);
        step(b, bindings, &w.say(Word::NeedsNextNeed, &[]), Shortcut::RIGHT, self.next);
        b.open(Role::Button);
        b.name(&w.say(Word::Close, &[]));
        b.style(look::NEED_CLOSE);
        b.bind(bindings.insert(Act::Needs(needs::Act::Close)));
        if self.escape {
            b.shortcut(Shortcut::ESCAPE);
        }
        b.close();
        b.close();
    }
}

fn step(b: &mut Builder, bindings: &mut Bindings, name: &[u8], shortcut: Shortcut, need: Option<MergedNeed<'_>>) {
    b.open(Role::Button);
    b.name(name);
    if let Some(need) = need {
        b.bind(bindings.insert(need.open()));
        b.shortcut(shortcut);
    } else {
        b.state(State::Disabled);
    }
    b.close();
}

fn open_card(b: &mut Builder, w: &Words, bindings: &mut Bindings, name: &[u8], corner: Option<Corner<'_>>) {
    if let Some(corner) = corner {
        b.open(Role::Form);
        b.name(name);
        b.state(State::FoldsAway);
        b.style(look::ASK);
        corner.draw(b, w, bindings);
    } else {
        b.open(Role::Slot);
        b.style(look::ASK);
        b.style(look::ASK_PAGER);
    }
}

#[expect(clippy::too_many_arguments, reason = "the card takes its sheet corner and the view's row bound")]
fn card_main(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    card: &temper_client_domain::pages::inbox::Card,
    rows: u32,
    corner: Option<Corner<'_>>,
) {
    let session = root.pages().needs();
    let budgets = crate::shared::budgets(root);
    let mut asked = ask::read(card, w, budgets);
    ask::primary_first(&mut asked);
    let group =
        session.findings().group(temper_client_domain::pages::findings::Need::Existing(needs::Need::Card(card)));
    let question = ask::question(&asked, w, budgets);
    let name = match question.as_deref() {
        Some(line) if !line.is_empty() => line,
        Some(_) | None => &asked.title,
    };
    open_card(b, w, bindings, name, corner);
    from(b, root, needs::Need::Card(card), w, bindings, times, true);
    if let Some(question) = question {
        ask::text(b, Role::Heading { level: 1 }, &question, look::FLOW_Q);
    }
    if let Some(group) = &group {
        super::findings::group_rows(b, group, w, bindings, times);
    } else {
        let need = temper_client_domain::pages::findings::Need::Existing(needs::Need::Card(card));
        super::findings::group_refused(b, root, w, need);
    }
    context(b, root, &asked, w, rows);
    ask::whole_parts(b, &asked, w, bindings);
    why_line(b, root, w, bindings, needs::Need::Card(card), WhyForm::Rule);
    limit_hold(b, root, w, bindings, card);
    if let Some(outcome) = session.refused(card.object) {
        crate::confirm::answer_refusal(b, w, outcome);
    }
    if card.key.is_some() || card.outcome.is_some() {
        crate::confirm::card_controls(b, root, card, w, bindings);
        b.close();
        return;
    }
    match asked.kind {
        ask::Kind::Question => question_reply(b, root, &asked, w, bindings),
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
    b.close();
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

fn tell(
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

fn from(
    b: &mut Builder,
    root: &Domain,
    need: needs::Need<'_>,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    linked: bool,
) {
    let budgets = crate::shared::budgets(root);
    let (row, overdue) = match need {
        needs::Need::Card(card) => {
            let row = super::inbox::need_row(root, card.object);
            (row, super::inbox::overdue(row, times))
        }
        needs::Need::Approval(row) => (None, super::inbox::overdue_at(row.bound, times)),
        needs::Need::Follow { row, .. } => (None, super::inbox::overdue_at(Some(row.bound), times)),
    };
    let overdue = if overdue { super::inbox::overdue_words(w) } else { Box::default() };
    if linked
        && let Some(group) =
            root.pages().needs().findings().group(temper_client_domain::pages::findings::Need::Existing(need))
    {
        b.open(Role::Paragraph);
        b.style(look::NEED_FROM);
        super::findings::group_from(
            b,
            root,
            &group,
            w,
            times,
            root.pages().inbox().expect("from inbox").filter.project.is_none(),
        );
        if !overdue.is_empty() {
            overdue_text(b, &overdue);
        }
        if let needs::Need::Card(card) = need {
            let asked = ask::read(card, w, budgets);
            b.text(Run::Plain, &w.say(Word::ToolSeparator, &[]));
            if let Some(task) = asked.source {
                ask::link(b, bindings, &asked.title, Address::Task { task });
            } else {
                b.text(Run::Plain, &asked.title);
            }
        }
        if root.pages().needs().later(need.object()) {
            b.text(Run::Plain, &w.say(Word::NeedsLaterMeta, &[]));
        }
        b.close();
        return;
    }
    let (title, source, project, when) = match need {
        needs::Need::Card(card) => {
            let asked = ask::read(card, w, budgets);
            (asked.title, asked.source, card.project, ask::need_when_at(card, row, w, times, budgets))
        }
        needs::Need::Approval(row) => {
            (row.title.clone(), Some(row.task), Some(row.project), super::approval::when(row, w, times))
        }
        needs::Need::Follow { row, .. } => {
            (row.title.clone(), row.task, Some(row.project), follow_need::when(row, w, times))
        }
    };
    let later =
        if root.pages().needs().later(need.object()) { w.say(Word::NeedsLaterMeta, &[]) } else { Box::default() };
    let suffix = skein_lib::bytes::concat(&[&w.say(Word::ToolSeparator, &[]), &when]);
    let project = if root.pages().inbox().expect("from inbox").filter.project.is_none() {
        match project {
            Some(project) => super::project_name(root.pages().me(root.client()), project),
            None => None,
        }
    } else {
        None
    };
    let prefix = match &project {
        Some(name) => skein_lib::bytes::concat(&[name, &w.say(Word::ToolSeparator, &[])]),
        None => Box::default(),
    };
    b.open(Role::Text);
    b.style(look::ASK_META);
    b.name(&skein_lib::bytes::concat(&[&prefix, &ask::from_name(need, &title), &suffix, &overdue, &later]));
    if let Some(name) = project {
        ask::text(b, Role::Text, &name, look::CHIP);
    }
    ask::from_title(b, need, &title, source, bindings, linked);
    b.open(Role::Text);
    b.text(Run::Plain, &suffix);
    if !overdue.is_empty() {
        overdue_text(b, &overdue);
    }
    if !later.is_empty() {
        b.text(Run::Plain, &later);
    }
    b.close();
    b.close();
}

#[expect(clippy::too_many_arguments, reason = "the approval card takes its sheet corner and forge addresses")]
fn approval(
    b: &mut Builder,
    root: &Domain,
    row: &temper_client_domain::forge::approvals::Row,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    sign_in: &crate::forge_sign_in::Forges,
    corner: Option<Corner<'_>>,
) {
    let question = super::approval::question(row, w);
    open_card(b, w, bindings, &question, corner);
    from(b, root, needs::Need::Approval(row), w, bindings, times, true);
    ask::text(b, Role::Heading { level: 1 }, &question, look::FLOW_Q);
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
    b.close();
}

#[expect(clippy::too_many_arguments, reason = "the follow card takes its sheet corner and its need identity")]
fn follow(
    b: &mut Builder,
    root: &Domain,
    need: needs::Need<'_>,
    row: &temper_client_domain::forge::approvals::FollowNeed,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    corner: Option<Corner<'_>>,
) {
    let question = follow_need::question(row, w);
    open_card(b, w, bindings, &question, corner);
    from(b, root, need, w, bindings, times, true);
    ask::text(b, Role::Heading { level: 1 }, &question, look::FLOW_Q);
    follow_need::context(b, row, w);
    follow_need::acts(b, row, w, bindings);
    b.close();
}

fn intro(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    counted: temper_client_domain::pages::home::Needs,
    now: skein_lib::Wall,
) {
    let inbox = root.pages().inbox().expect("intro inbox");
    let kicker = match inbox.filter.project {
        Some(project) => {
            let name = match super::project_name(root.pages().me(root.client()), project) {
                Some(name) => name,
                None => w.say(Word::Project, &[Hole::Number(u64::from(project))]),
            };
            w.say(Word::NeedsProject, &[Hole::Name(name)])
        }
        None => w.say(Word::NeedsAcross, &[]),
    };
    let sentence = super::home::needs_sentence(w, counted, b"");
    let showing = parts::needs_facts(root, now).showing;
    let sentence = if showing > 0 {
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
    };
    b.open(Role::Slot);
    b.style(look::NEEDS_INTRO);
    ask::text(b, Role::Paragraph, &kicker, look::HOME_KICKER);
    ask::text(b, Role::Heading { level: 1 }, &sentence, look::HOME_HEAD);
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
        crate::cards::specification_words(b, &held.task.spec, w, ask::title_in_from(asked.card));
        match asked.kind {
            ask::Kind::Funds { .. } => {
                crate::cards::hold(b, held.task.chip.task, &jig_client::contract::HoldCategory::Budget, w, budgets);
            }
            ask::Kind::Question | ask::Kind::Words | ask::Kind::Proposal | ask::Kind::Held | ask::Kind::PersonTask => {}
        }
    }
    if let jig_client::contract::ReadValue::PersonTask(task) = page {
        if ask::title_in_from(asked.card) {
            skein_ui::markdown::read(crate::shared::after_title(&task.spec.specification.words), 3, b);
            crate::cards::specification_facts(b, &task.spec, w);
        } else {
            crate::cards::specification_after_title(b, &task.spec, w);
        }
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

/// Needs you names the narrower rule; Home and the terminal inbox keep the short act.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WhyForm {
    Rule,
    Short,
}

pub fn why_line(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    need: needs::Need<'_>,
    form: WhyForm,
) {
    let Some(why) = crate::shared::why(root, w, need) else { return };
    reason_line(b, root, w, bindings, need, form, &why);
}

#[expect(clippy::too_many_lines, reason = "the reason line keeps its two forms and opened offers together")]
pub(crate) fn reason_line(
    b: &mut Builder,
    root: &Domain,
    w: &Words,
    bindings: &mut Bindings,
    need: needs::Need<'_>,
    form: WhyForm,
    why: &[u8],
) {
    let budgets = crate::shared::budgets(root);
    let offers = stop_asking::offered(root, need, bindings.model_times.now);
    let label = match &offers {
        Some(offers) => stop_asking_label(root, w, need, form, offers, budgets),
        None => None,
    };
    let open = match root.pages().stop_asking() {
        Some(open) if open.object() == need.object() => Some(open),
        Some(_) | None => None,
    };
    let numbered = w.shell == crate::words::Shell::Terminal && label.is_some();
    b.open(if numbered { Role::Slot } else { Role::Paragraph });
    b.style(look::WHY);
    if numbered {
        ask::text(b, Role::Paragraph, why, look::WHY);
    } else {
        b.name(why);
        b.text(Run::Plain, why);
    }
    if let Some(label) = &label {
        if form == WhyForm::Rule {
            keep_button(
                b,
                w,
                bindings,
                need.object(),
                match open {
                    Some(open) => open.busy(),
                    None => false,
                },
                false,
            );
            b.text(Run::Plain, &w.say(Word::ToolSeparator, &[]));
        }
        b.open(Role::Button);
        b.name(label);
        b.bind(bindings.insert(Act::StopAsking(stop_asking::Act::Open { object: need.object() })));
        if let Some(open) = open {
            b.state(State::Expanded);
            if open.busy() {
                b.state(State::Disabled);
            }
        }
        b.close();
    }
    b.close();
    let (Some(open), Some(offers), Some(_label)) = (open, offers, label) else { return };
    let (project, reach) = match needs::why(root, need) {
        Some(needs::Why::Reach { project, reach }) => (project, reach),
        Some(
            needs::Why::Direct
            | needs::Why::Proposal
            | needs::Why::Held
            | needs::Why::Funds
            | needs::Why::Finding { .. },
        )
        | None => return,
    };
    if let Some(classes) = root.forge().classes(project) {
        b.open(Role::Slot);
        b.style(look::WHY_OFFERS);
        for offer in &offers {
            let Some(label) = crate::shared::offer(w, classes, &reach, *offer, budgets) else { continue };
            b.open(Role::Slot);
            b.open(Role::Slot);
            ask::text(b, Role::Paragraph, &label, look::WHY);
            match offer {
                temper_protocol_reaches::Offer::Words(_) => {
                    b.open(Role::TextField);
                    b.name(&w.say(Word::StopAskingWhich, &[]));
                    b.placeholder(&w.say(Word::StopAskingPlaceholder, &[]));
                    b.value(open.words(), temper_client_domain::pages::shown(root.pages()));
                    b.bind(bindings.insert(Act::StopAsking(stop_asking::Act::Words { words: Box::default() })));
                    if open.busy() {
                        b.state(State::Disabled);
                    }
                    b.close();
                }
                temper_protocol_reaches::Offer::Decide(_) | temper_protocol_reaches::Offer::Split(_) => {}
            }
            b.close();
            let owner = stop_asking::owner(root, project);
            b.open(Role::Button);
            b.name(&w.say(if owner { Word::StopAskingApply } else { Word::StopAskingPropose }, &[]));
            b.bind(bindings.insert(Act::StopAsking(if owner {
                stop_asking::Act::Apply { offer: *offer }
            } else {
                stop_asking::Act::Propose { offer: *offer }
            })));
            let words_ready = match offer {
                temper_protocol_reaches::Offer::Words(_) => {
                    !open.words().is_empty() && open.words().len() <= temper_protocol_reaches::WORDS_BYTES
                }
                temper_protocol_reaches::Offer::Decide(_) | temper_protocol_reaches::Offer::Split(_) => true,
            };
            if open.busy()
                || !words_ready
                || root.forge().settings_newest().is_none()
                || root.forge().classes_busy(project)
            {
                b.state(State::Disabled);
            }
            b.close();
            b.close();
        }
        if form == WhyForm::Short {
            keep_button(b, w, bindings, need.object(), open.busy(), true);
        }
        if let Some(refused) = open.refused() {
            b.open(Role::Alert);
            crate::cards::refusal(b, w, refused);
            b.close();
        }
        b.close();
    }
}

fn stop_asking_label(
    root: &Domain,
    w: &Words,
    need: needs::Need<'_>,
    form: WhyForm,
    offers: &[temper_protocol_reaches::Offer],
    budgets: jig_client::contract::Budgets,
) -> Option<Box<[u8]>> {
    let first = *offers.first()?;
    match form {
        WhyForm::Rule => {
            let needs::Why::Reach { project, reach } = needs::why(root, need)? else { return None };
            crate::shared::rule(w, root.forge().classes(project)?, &reach, first, budgets)
        }
        WhyForm::Short => Some(w.say(Word::StopAsking, &[])),
    }
}

fn keep_button(
    b: &mut Builder,
    w: &Words,
    bindings: &mut Bindings,
    object: jig_client::contract::ObjectKey,
    busy: bool,
    quiet: bool,
) {
    b.open(Role::Button);
    if quiet {
        b.style(look::ASK_QUIET);
    }
    b.name(&w.say(Word::KeepAsking, &[]));
    b.bind(bindings.insert(Act::StopAsking(stop_asking::Act::Keep { object })));
    if busy {
        b.state(State::Disabled);
    }
    b.close();
}

fn from_all(
    b: &mut Builder,
    root: &Domain,
    need: temper_client_domain::pages::findings::Need<'_>,
    w: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
) {
    match need {
        temper_client_domain::pages::findings::Need::Existing(need) => from(b, root, need, w, bindings, times, false),
        temper_client_domain::pages::findings::Need::Finding(card) => super::findings::from(b, root, card, w, times),
        temper_client_domain::pages::findings::Need::Row(row) => row_from(b, root, row, w, times),
    }
}
