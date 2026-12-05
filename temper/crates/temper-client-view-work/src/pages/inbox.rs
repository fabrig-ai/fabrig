//! Home: needs first, updates afterwards, and deciding controls (06.3).
use crate::cards::CardWords as _;
pub use crate::common::inbox::{card_key, card_words, source_task, task_title, waiting_since};
use crate::{
    bindings::Bindings,
    look,
    words::{TimeForm, Times, Word, Words},
};
use alloc::boxed::Box;
use jig_client::contract::{AtBound, waits::Bound};
use jig_client::contract::{EndedValue, InboxEntry, InboxGroup, ObjectKey, Proposer, ReadValue, ResultValue, TaskLink};
use skein_lib::Decimal;
use skein_ui::{Builder, Role, Run, State, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    address::{Filter, InboxDetail, Kind},
    pages::{Act, findings, inbox::Card, needs},
};
fn text(b: &mut Builder, role: Role, value: &[u8]) {
    b.open(role);
    b.name(value);
    b.text(Run::Plain, value);
    b.close();
}
fn control(b: &mut Builder, bindings: &mut Bindings, role: Role, name: &[u8], act: Act) {
    if role == Role::Link {
        crate::bindings::link(b, name, bindings.insert(act));
        b.text(Run::Plain, name);
    } else {
        b.open(role);
        b.name(name);
        b.bind(bindings.insert(act));
    }
    b.close();
}
#[expect(
    clippy::too_many_lines,
    reason = "the two inbox sections keep their counts, filters, rows and refusal in order"
)]
pub fn main(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    rows: u32,
    times: &mut Times,
    sign_in: &crate::forge_sign_in::Forges,
) {
    if words.shell == crate::words::Shell::Browser {
        if let Address::InboxDetail { filter, detail: InboxDetail::Decided { project, number } } =
            *root.pages().address()
        {
            super::decided::detail(b, root, words, bindings, times, filter, project, number);
            return;
        }
        super::needs::main(b, root, words, bindings, rows, times, sign_in);
        return;
    }
    b.open(Role::Main);
    b.style(look::MAIN);
    b.style(look::PAGE);
    b.open(Role::Slot);
    b.style(look::PAGEBAR);
    text(b, Role::Heading { level: 1 }, &words.say(Word::InboxTitle, &[]));
    b.close();
    let Some(inbox) = root.pages().inbox() else {
        b.close();
        return;
    };
    let refused = inbox.too_large(root.client());
    let approvals_refused = root.forge().approvals_too_large(root.client());
    let empty = temper_client_domain::forge::approvals::Approvals::default();
    let approvals = if approvals_refused.is_some() { &empty } else { root.forge().approvals() };
    for heading in [Word::NeedsYou, Word::InboxUpdates] {
        b.open(Role::Slot);
        b.style(look::HEADING);
        text(b, Role::Heading { level: 2 }, &words.say(heading, &[]));
        let updates = heading == Word::InboxUpdates;
        if let Some(refused) = refused {
            if !updates {
                filters(b, root, inbox.filter, words, bindings);
            }
            b.close();
            crate::common::too_large::part(b, words, &words.say(heading, &[]), refused);
            if !updates && let Some(refused) = approvals_refused {
                crate::common::too_large::part(b, words, &words.say(heading, &[]), refused);
            }
            continue;
        }
        let mut count = 0_u64;
        for card in &inbox.cards {
            if updates && (card.group == InboxGroup::Results || card.group == InboxGroup::Replies) {
                count = count.checked_add(1).expect("listed cards fit");
            }
        }
        let mut limited = *inbox.cut.get(usize::from(updates)).expect("two sections");
        if !updates {
            let counted = root.pages().needs().counted(inbox, approvals);
            let (needs, cut) = super::home::needs_count(counted);
            count = u64::from(needs);
            limited = cut;
        }
        let answered = inbox.answered(if updates {
            jig_client::contract::InboxReadGroup::Updates
        } else {
            jig_client::contract::InboxReadGroup::Needs
        });
        if answered || count != 0 {
            b.open(Role::Paragraph);
            b.style(look::SUBTLE_COUNT);
            let said = count_words(words, count, limited, updates && count != 0);
            b.name(&said);
            b.text(Run::Plain, &said);
            b.close();
        }
        if heading == Word::NeedsYou {
            filters(b, root, inbox.filter, words, bindings);
        }
        b.close();
        let mut opened = false;
        if updates {
            for group in [InboxGroup::Results, InboxGroup::Replies] {
                for card in &inbox.cards {
                    if card.group == group {
                        open_rows(b, words, heading, &mut opened);
                        entry(b, root, card, words, bindings, rows, times);
                    }
                }
            }
        } else {
            for need in &root.pages().needs().all(inbox, approvals) {
                match need {
                    findings::Need::Existing(needs::Need::Card(card)) => {
                        open_rows(b, words, heading, &mut opened);
                        entry(b, root, card, words, bindings, rows, times);
                    }
                    findings::Need::Row(row) => {
                        open_rows(b, words, heading, &mut opened);
                        let mut card = None;
                        for candidate in &inbox.cards {
                            if candidate.object == row.card_key() {
                                card = Some(candidate);
                            }
                        }
                        row_entry(b, root, row, card, words, bindings, times);
                    }
                    findings::Need::Existing(needs::Need::Approval(_) | needs::Need::Follow { .. })
                    | findings::Need::Finding(_) => {}
                }
            }
        }
        if opened {
            b.close();
        } else if answered && (updates || approvals_refused.is_none()) {
            b.open(Role::Paragraph);
            b.style(look::EMPTY);
            let said = words.say(if updates { Word::InboxUpdatesEmpty } else { Word::InboxNeedsEmpty }, &[]);
            b.name(&said);
            b.text(Run::Plain, &said);
            b.close();
        }
        if !updates && let Some(refused) = approvals_refused {
            crate::common::too_large::part(b, words, &words.say(heading, &[]), refused);
        }
    }
    super::findings::refused_list(b, root, words, inbox.filter);
    recent_answers(b, root, words, bindings, times, inbox.filter.project);
    super::needs::decided(b, root, words, bindings, times);
    crate::confirm::main(b, root, words, bindings, rows);
    b.close();
}

fn recent_answers(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    project: Option<u32>,
) {
    let lines = super::needs::recent(root.pages().needs(), times, project);
    if !lines.is_empty() {
        text(b, Role::Heading { level: 2 }, &words.say(Word::NeedsAnswered, &[]));
        super::ask::answered_lines(b, &lines, words, bindings);
    }
}

fn open_rows(b: &mut Builder, words: &Words, heading: Word, opened: &mut bool) {
    if !*opened {
        b.open(Role::List);
        b.name(&words.say(heading, &[]));
        b.style(look::CARDS);
        if heading == Word::InboxUpdates {
            b.style(look::UPDATES);
        }
        *opened = true;
    }
}
fn filter_control(b: &mut Builder, bindings: &mut Bindings, name: &[u8], filter: Filter, pressed: bool) {
    b.open(Role::Button);
    b.name(name);
    if pressed {
        b.state(State::Pressed);
    }
    b.bind(bindings.insert(Act::Filter { filter }));
    b.close();
}
fn filters(b: &mut Builder, root: &Domain, filter: Filter, words: &Words, bindings: &mut Bindings) {
    b.open(Role::Slot);
    b.style(look::FILTERS);
    // The new chat's link leads the filters' row, as the mockup's button does.
    control(b, bindings, Role::Link, &words.say(Word::NewChatLink, &[]), Act::Go { address: Address::NewChat });
    project_filter(b, root, filter, words, bindings);
    b.open(Role::Disclosure);
    b.style(look::KIND_MENU);
    let milestone = match root.pages().inbox() {
        Some(inbox) => match &inbox.goal {
            Some(read) => match &read.document {
                Some(task) if temper_client_domain::milestones::is(&task.chip) => Some(task.chip.title.bytes()),
                Some(_) | None => None,
            },
            None => None,
        },
        None => None,
    };
    let chosen = match filter.goal {
        Some(_) if milestone.is_some() => {
            words.say(Word::MilestoneFilter, &[Hole::Name(milestone.expect("milestone title").into())])
        }
        Some(goal) => words.say(
            Word::ModelEffort,
            &[Hole::Name(words.say(Word::Goal, &[])), Hole::Name(words.say(Word::TaskWho, &[Hole::Number(goal)]))],
        ),
        None => words.say(Word::AllGoals, &[]),
    };
    b.name(&chosen);
    b.open(Role::Slot);
    filter_control(
        b,
        bindings,
        &words.say(Word::AllGoals, &[]),
        Filter { goal: None, ..filter },
        filter.goal.is_none(),
    );
    b.open(Role::Slot);
    b.open(Role::TextField);
    b.name(&words.say(Word::Goal, &[]));
    let value = match filter.goal {
        Some(goal) => Some(Decimal::of(goal)),
        None => None,
    };
    b.value(
        match &value {
            Some(value) => value.as_bytes(),
            None => b"",
        },
        temper_client_domain::pages::shown(root.pages()),
    );
    b.bind(bindings.insert(Act::Filter { filter }));
    b.close();
    b.close();
    b.close();
    b.close();
    b.open(Role::Disclosure);
    b.style(look::KIND_MENU);
    let chosen = match filter.kind {
        None => words.say(Word::Kind, &[]),
        Some(kind) => words.say(
            Word::KindChosen,
            &[Hole::Name(words.say(
                match kind {
                    Kind::Proposal => Word::Proposal,
                    Kind::Question => Word::Question,
                    Kind::Held => Word::Held,
                    Kind::PersonTask => Word::PersonTask,
                    Kind::Finding => Word::Finding,
                },
                &[],
            ))],
        ),
    };
    b.name(&chosen);
    b.open(Role::Slot);
    for (kind, word) in [
        (None, Word::AllKinds),
        (Some(Kind::Proposal), Word::Proposal),
        (Some(Kind::Question), Word::Question),
        (Some(Kind::Held), Word::Held),
        (Some(Kind::PersonTask), Word::PersonTask),
        (Some(Kind::Finding), Word::Finding),
    ] {
        filter_control(b, bindings, &words.say(word, &[]), Filter { kind, ..filter }, filter.kind == kind);
    }
    b.close();
    b.close();
    b.close();
}
fn project_filter(b: &mut Builder, root: &Domain, filter: Filter, words: &Words, bindings: &mut Bindings) {
    if let Some(me) = root.pages().me(root.client())
        && me.projects.len() >= 2
    {
        b.open(Role::Disclosure);
        b.style(look::KIND_MENU);
        let chosen = match filter.project {
            Some(project) => super::project_name(Some(me), project)
                .unwrap_or(words.say(Word::Project, &[Hole::Number(u64::from(project))])),
            None => words.say(Word::AllProjects, &[]),
        };
        b.name(&chosen);
        b.open(Role::Slot);
        filter_control(
            b,
            bindings,
            &words.say(Word::AllProjects, &[]),
            Filter { project: None, ..filter },
            filter.project.is_none(),
        );
        for project in &me.projects {
            let name = project.name.bytes();
            filter_control(
                b,
                bindings,
                name,
                Filter { project: Some(project.project), ..filter },
                filter.project == Some(project.project),
            );
        }
        b.close();
        b.close();
    }
}
#[expect(clippy::too_many_lines, reason = "the inbox card keeps its facts, controls and shared reason together")]
fn entry(
    b: &mut Builder,
    root: &Domain,
    card: &Card,
    words: &Words,
    bindings: &mut Bindings,
    rows: u32,
    times: &mut Times,
) {
    b.open(Role::Item);
    b.key(card_key(card.object));
    b.style(look::CARD);
    let (kind, style) = group_kind(card.group);
    b.name(&card_name(root, card.object, kind, words));
    b.style(style);
    let update = card.group == InboxGroup::Results || card.group == InboxGroup::Replies;
    if !update {
        b.open(Role::Slot);
        b.style(look::META);
        b.open(Role::Paragraph);
        b.style(look::INBOX_TAG);
        let said = words.say(kind, &[]);
        b.name(&said);
        b.text(Run::Plain, &said);
        b.close();
        b.open(Role::Slot);
        b.style(look::META);
        if let Some(project) = card.project {
            let name = super::project_name(root.pages().me(root.client()), project)
                .unwrap_or(words.say(Word::Project, &[Hole::Number(u64::from(project))]));
            b.open(Role::Text);
            b.run(Run::Plain, &name);
            b.run(Run::Plain, " › ".as_bytes());
            b.close();
        }
        if let Some(task) = card.document()
            && let Some(lineage) = temper_client_domain::milestones::lineage(task)
        {
            b.open(Role::Text);
            b.run(Run::Plain, &crate::common::chat::row_title(lineage.milestone.title.bytes()));
            b.run(Run::Plain, " › ".as_bytes());
            b.close();
        }
        if let Some(task) = source_task(card.object) {
            control(
                b,
                bindings,
                Role::Link,
                &words.say(Word::TaskWho, &[Hole::Number(task)]),
                Act::Go { address: Address::Task { task } },
            );
        }
        if let Some(page) = &card.page
            && let Some(title) = entry_title(page, words)
        {
            b.open(Role::Text);
            b.run(Run::Plain, b" ");
            b.run(Run::Plain, &title);
            b.close();
        }
        b.close();
        let row = need_row(root, card.object);
        card_time(b, card, row, words, times);
        b.close();
    }
    if let Some(page) = &card.page {
        if update {
            update_body(b, card, page, words, bindings);
            card_time(b, card, None, words, times);
            b.close();
            return;
        }
        if crate::cards::proposal::settings(b, root, card, words, bindings, false) {
            super::needs::why_line(b, root, words, needs::Need::Card(card));
            b.close();
            return;
        }
        let budgets = crate::shared::budgets(root);
        body(b, page, words, budgets);
        super::needs::path_line(b, root, words, needs::Need::Card(card));
        crate::cards::proposal_reason(b, page);
        super::needs::why_line(b, root, words, needs::Need::Card(card));
        if has_facts(page, budgets) {
            let proposal = crate::cards::proposal_has_rows(page);
            if !proposal {
                b.open(Role::Slot);
                b.style(look::DETAILS);
            }
            crate::confirm::facts_at(b, page, words, rows, crate::cards::Place::Inbox, budgets);
            if !proposal {
                b.close();
            }
        }
        super::needs::limit_hold(b, root, words, bindings, card);
        crate::confirm::card_controls(b, root, card, words, bindings);
        if (card.group == InboxGroup::Proposals || card.group == InboxGroup::Questions)
            && let Some(task) = source_task(card.object)
        {
            let name = open_task_name(words, task);
            control(b, bindings, Role::Link, &name, Act::Go { address: Address::Task { task } });
        }
    } else if !update {
        crate::confirm::card_controls(b, root, card, words, bindings);
        super::needs::why_line(b, root, words, needs::Need::Card(card));
    } else if update && let Some(task) = source_task(card.object) {
        b.open(Role::Heading { level: 3 });
        b.style(look::TITLE);
        let name = words.say(Word::Task, &[Hole::Number(task)]);
        b.name(&name);
        control(b, bindings, Role::Link, &name, update_act(card, task));
        b.close();
    }
    if !update && let Some(outcome) = root.pages().needs().refused(card.object) {
        crate::confirm::answer_refusal(b, words, outcome);
    }
    super::ask::held_output(b, card, words, bindings);
    b.close();
}
fn entry_title(page: &ReadValue, words: &Words) -> Option<Box<[u8]>> {
    if let ReadValue::Escalation(held) = page {
        return Some(crate::common::chat::task_row_title(&held.task.chip, words));
    }
    Some(crate::common::chat::row_title(task_title(page)?))
}
fn group_kind(group: InboxGroup) -> (Word, skein_ui::Style) {
    match group {
        InboxGroup::Proposals => (Word::Proposal, look::KIND_PROPOSAL),
        InboxGroup::Words => (Word::Message, look::KIND_REPLY),
        InboxGroup::Questions => (Word::Question, look::KIND_QUESTION),
        InboxGroup::Escalations => (Word::Held, look::KIND_HELD),
        InboxGroup::PersonTasks => (Word::PersonTask, look::KIND_PERSON_TASK),
        InboxGroup::Results => (Word::InboxUpdates, look::KIND_RESULT),
        InboxGroup::Replies => (Word::Reply, look::KIND_REPLY),
    }
}
/// The owner's title alone in the browser, TN plus TITLE in the terminal.
pub(crate) fn row_title(row: &InboxEntry, words: &Words) -> Box<[u8]> {
    match &row.task {
        TaskLink::Live(chip) | TaskLink::Retained { chip, .. } => {
            let title = crate::common::chat::task_row_title(chip, words);
            if words.shell == crate::words::Shell::Browser {
                title
            } else {
                skein_lib::bytes::concat(&[&words.say(Word::TaskWho, &[Hole::Number(row.task_number())]), b" ", &title])
            }
        }
        TaskLink::Stored { .. } => words.say(Word::TaskWho, &[Hole::Number(row.task_number())]),
    }
}
fn row_task_title(row: &InboxEntry) -> Option<&[u8]> {
    match &row.task {
        TaskLink::Live(chip) | TaskLink::Retained { chip, .. } => Some(chip.title.bytes()),
        TaskLink::Stored { .. } => None,
    }
}
pub(crate) fn row_when(row: &InboxEntry, words: &Words, times: &mut Times) -> Box<[u8]> {
    let kind = words.say(super::ask::need_kind(row.group()), &[]);
    match row.at {
        Some(at) => skein_lib::bytes::concat(&[
            &kind,
            &words.say(Word::ToolSeparator, &[]),
            &times.say(words, TimeForm::Span, at),
        ]),
        None => kind,
    }
}
fn row_entry(
    b: &mut Builder,
    root: &Domain,
    row: &InboxEntry,
    card: Option<&Card>,
    words: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
) {
    let (kind, style) = group_kind(row.group());
    b.open(Role::Item);
    b.key(card_key(row.card_key()));
    b.style(look::CARD);
    b.style(style);
    b.name(&card_name(root, row.card_key(), kind, words));
    b.open(Role::Slot);
    b.style(look::META);
    b.open(Role::Paragraph);
    b.style(look::INBOX_TAG);
    let tag = words.say(kind, &[]);
    b.name(&tag);
    b.text(Run::Plain, &tag);
    b.close();
    b.open(Role::Text);
    if let Some(project) = row.project {
        let name = super::project_name(root.pages().me(root.client()), project)
            .unwrap_or(words.say(Word::Project, &[Hole::Number(u64::from(project))]));
        b.run(Run::Plain, &name);
        b.run(Run::Plain, " › ".as_bytes());
    }
    b.close();
    control(
        b,
        bindings,
        Role::Link,
        &words.say(Word::TaskWho, &[Hole::Number(row.task_number())]),
        Act::Go { address: Address::Task { task: row.task_number() } },
    );
    if let Some(title) = row_task_title(row) {
        text(b, Role::Text, &skein_lib::bytes::concat(&[b" ", &crate::common::chat::row_title(title)]));
    }
    if let Some(at) = row.at {
        let age = times.say(words, TimeForm::Span, at);
        text(b, Role::Text, &wait_with_overdue(age, Some(row), words, times));
    }
    b.close();
    if let Some(card) = card {
        super::needs::path_line(b, root, words, needs::Need::Card(card));
        super::needs::why_line(b, root, words, needs::Need::Card(card));
    }
    control(
        b,
        bindings,
        Role::Link,
        &open_task_name(words, row.task_number()),
        Act::Go { address: Address::Task { task: row.task_number() } },
    );
    b.close();
}
fn update_act(card: &Card, task: u64) -> Act {
    if let ObjectKey::Result(_) = card.object
        && let Some(through) = card.position
    {
        Act::OpenResult { task, through }
    } else {
        Act::Go { address: Address::Task { task } }
    }
}
fn open_task_name(words: &Words, task: u64) -> Box<[u8]> {
    let task = words.say(Word::TaskWho, &[Hole::Number(task)]);
    words.say(Word::SetupOpen, &[Hole::Name(crate::accounts::words::join(&[&task, " ↗".as_bytes()]))])
}
pub(crate) fn card_name(root: &Domain, object: ObjectKey, kind: Word, words: &Words) -> Box<[u8]> {
    let kind = words.say(kind, &[]);
    let source = if let Some(task) = source_task(object) {
        let digits = Decimal::of(task);
        let mut name = skein_lib::Writer::new(digits.as_bytes().len().checked_add(1).expect("task name fits"));
        name.put(b"T").expect("task prefix fits");
        name.put(digits.as_bytes()).expect("task digits fit");
        Some(name.finish())
    } else if let ObjectKey::Proposal(proposal) = object
        && let Proposer::Party(party) = proposal.proposer
        && let Some(me) = root.pages().me(root.client())
        && me.party.number == party
    {
        Some(skein_lib::bytes::copy_of(me.party.name.bytes()))
    } else {
        None
    };
    match source {
        Some(source) => words.say(Word::KindFrom, &[Hole::Name(kind), Hole::Name(source)]),
        None => kind,
    }
}
fn has_facts(page: &ReadValue, budgets: jig_client::contract::Budgets) -> bool {
    let proposal = match page {
        ReadValue::Proposal(_) => true,
        ReadValue::Task(task) => task.hold.is_some(),
        ReadValue::Escalation(_) => return false,
        ReadValue::Words(_)
        | ReadValue::Question(_)
        | ReadValue::PersonTask(_)
        | ReadValue::Result(_)
        | ReadValue::Settings(_)
        | ReadValue::Setting(_)
        | ReadValue::Revision(_)
        | ReadValue::TaskText(_)
        | ReadValue::Revisions(_)
        | ReadValue::Tasks(_)
        | ReadValue::Waits(_)
        | ReadValue::Processes(_)
        | ReadValue::Output(_)
        | ReadValue::Project(_)
        | ReadValue::Ended(_)
        | ReadValue::Me(_)
        | ReadValue::EndedPage(_)
        | ReadValue::History(_)
        | ReadValue::Turn(_)
        | ReadValue::Activity(_)
        | ReadValue::Inbox(_)
        | ReadValue::Spend(_)
        | ReadValue::Notes(_)
        | ReadValue::Deployment(_) => false,
    };
    let decision = crate::cards::decision_facts(Some(page), jig_client::contract::ActKind::Accept, budgets);
    proposal || decision.dangerous || decision.effect.is_some() || !decision.funding.is_empty()
}
fn title(b: &mut Builder, value: &[u8]) {
    b.open(Role::Heading { level: 3 });
    b.style(look::TITLE);
    let value = crate::common::chat::row_title(value);
    b.name(&value);
    b.text(Run::Plain, &value);
    b.close();
}
fn body(b: &mut Builder, page: &ReadValue, words: &Words, budgets: jig_client::contract::Budgets) {
    match page {
        ReadValue::Words(message) => {
            text(b, Role::Paragraph, message.words.bytes());
            if message.words.cut {
                crate::cards::status(b, words, crate::cards::P::Cut, &[]);
            }
        }
        ReadValue::Question(question) => {
            text(b, Role::Paragraph, &card_words(page));
            if question.words.cut {
                crate::cards::status(b, words, crate::cards::P::Cut, &[]);
            }
        }

        ReadValue::Escalation(held) => {
            title(b, &crate::common::chat::task_row_title(&held.task.chip, words));
            if let Some(numbers) = crate::common::ask::funds(&held.task, budgets) {
                text(
                    b,
                    Role::Paragraph,
                    &words.say(Word::NeedsFundsUsed, &[Hole::Number(numbers.spent), Hole::Number(numbers.budget)]),
                );
                crate::cards::specification_words(b, &held.task.spec, words, false);
                crate::cards::hold(b, held.task.chip.task, &jig_client::contract::HoldCategory::Budget, words, budgets);
            } else {
                text(b, Role::Paragraph, &crate::shared::hold_sentence(Some(&held.task), words, budgets));
                crate::cards::specification_words(b, &held.task.spec, words, false);
            }
        }

        ReadValue::PersonTask(task) => {
            title(b, task.task.title.bytes());
            crate::cards::specification_after_title(b, &task.spec, words);
        }
        ReadValue::Task(task) => {
            title(b, task.chip.title.bytes());
            crate::cards::specification_after_title(b, &task.spec, words);
        }
        ReadValue::Ended(_)
        | ReadValue::Result(_)
        | ReadValue::Proposal(_)
        | ReadValue::Settings(_)
        | ReadValue::Setting(_)
        | ReadValue::Revision(_)
        | ReadValue::TaskText(_)
        | ReadValue::Revisions(_)
        | ReadValue::Tasks(_)
        | ReadValue::Waits(_)
        | ReadValue::Processes(_)
        | ReadValue::Output(_)
        | ReadValue::Project(_)
        | ReadValue::Me(_)
        | ReadValue::EndedPage(_)
        | ReadValue::History(_)
        | ReadValue::Turn(_)
        | ReadValue::Activity(_)
        | ReadValue::Inbox(_)
        | ReadValue::Spend(_)
        | ReadValue::Notes(_)
        | ReadValue::Deployment(_) => {}
    }
}

fn card_time(b: &mut Builder, card: &Card, row: Option<&InboxEntry>, words: &Words, times: &mut Times) {
    let (at, wait) = match card.group {
        InboxGroup::Words
        | InboxGroup::Proposals
        | InboxGroup::Questions
        | InboxGroup::Escalations
        | InboxGroup::PersonTasks => (card_since(card, row), true),
        InboxGroup::Results | InboxGroup::Replies => {
            let Some(page) = &card.page else { return };
            (arrival(page, card.group == InboxGroup::Replies), false)
        }
    };
    let Some(at) = at else { return };
    let said = times.say(words, if wait { TimeForm::Span } else { TimeForm::Ago }, at);
    let said = if wait {
        words.say(Word::TimeWaiting, &[Hole::Name(said)])
    } else if let Some(count) = &card.unread
        && count.value != 0
    {
        words.say(
            Word::UpdateTime,
            &[Hole::Name(count_words(words, u64::from(count.value), count.limited, true)), Hole::Name(said)],
        )
    } else {
        said
    };
    let said = wait_with_overdue(said, row, words, times);
    b.open(Role::Paragraph);
    b.style(if wait { look::WAIT } else { look::UPDATE_TIME });
    b.name(&said);
    b.text(Run::Plain, &said);
    b.close();
}

fn wait_with_overdue(age: Box<[u8]>, row: Option<&InboxEntry>, words: &Words, times: &mut Times) -> Box<[u8]> {
    if overdue(row, times) {
        return skein_lib::bytes::concat(&[&age, &overdue_words(words)]);
    }
    age
}

pub(super) fn need_row(root: &Domain, object: ObjectKey) -> Option<&InboxEntry> {
    root.pages().inbox()?.need_row(object)
}

pub(super) fn card_since(card: &Card, row: Option<&InboxEntry>) -> Option<skein_lib::Wall> {
    if let Some(row) = row
        && row.at.is_some()
    {
        return row.at;
    }
    waiting_since(card.page.as_ref()?)
}

pub(super) fn overdue(row: Option<&InboxEntry>, times: &mut Times) -> bool {
    let Some(row) = row else { return false };
    let Some(Bound::At { at, then: AtBound::Overdue }) = row.bound else { return false };
    overdue_at(Some(at), times)
}

pub(super) fn overdue_at(at: Option<skein_lib::Wall>, times: &mut Times) -> bool {
    let Some(at) = at else { return false };
    if at <= times.now {
        return true;
    }
    if times.next.is_none() || Some(at) < times.next {
        times.next = Some(at);
    }
    false
}

pub(super) fn overdue_words(words: &Words) -> Box<[u8]> {
    skein_lib::bytes::concat(&[&words.say(Word::ToolSeparator, &[]), &words.say(Word::NeedOverdue, &[])])
}

fn arrival(page: &ReadValue, reply: bool) -> Option<skein_lib::Wall> {
    match page {
        ReadValue::Result(result) => {
            if reply {
                None
            } else {
                result.at
            }
        }
        ReadValue::Task(task) => {
            if reply {
                Some(task.last_activity)
            } else {
                None
            }
        }
        ReadValue::Ended(history) => match &history.value {
            EndedValue::Task { document, result } => {
                if reply {
                    Some(document.last_activity)
                } else {
                    result.at
                }
            }
            EndedValue::PersonTask { result, .. } => {
                if reply {
                    None
                } else {
                    result.at
                }
            }
            EndedValue::Proposal(_)
            | EndedValue::PersonProposal { .. }
            | EndedValue::Escalation { .. }
            | EndedValue::Question { .. } => None,
        },
        ReadValue::Settings(_)
        | ReadValue::Setting(_)
        | ReadValue::Revision(_)
        | ReadValue::TaskText(_)
        | ReadValue::Revisions(_)
        | ReadValue::Tasks(_)
        | ReadValue::Waits(_)
        | ReadValue::Processes(_)
        | ReadValue::Output(_)
        | ReadValue::Project(_)
        | ReadValue::Me(_)
        | ReadValue::Turn(_)
        | ReadValue::Proposal(_)
        | ReadValue::Escalation(_)
        | ReadValue::Words(_)
        | ReadValue::Question(_)
        | ReadValue::PersonTask(_)
        | ReadValue::EndedPage(_)
        | ReadValue::History(_)
        | ReadValue::Activity(_)
        | ReadValue::Inbox(_)
        | ReadValue::Spend(_)
        | ReadValue::Notes(_)
        | ReadValue::Deployment(_) => None,
    }
}

fn count_words(words: &Words, count: u64, limited: bool, new: bool) -> Box<[u8]> {
    words.say(
        match (limited, new) {
            (false, false) => Word::Count,
            (true, false) => Word::CountLimited,
            (false, true) => Word::NewCount,
            (true, true) => Word::NewCountLimited,
        },
        &[Hole::Number(count)],
    )
}
fn update_body(b: &mut Builder, card: &Card, page: &ReadValue, words: &Words, bindings: &mut Bindings) {
    let reply = card.group == InboxGroup::Replies;
    let (chip, result) = match page {
        ReadValue::Task(task) => (&task.chip, None),
        ReadValue::Result(result) => (&result.task, Some(result.as_ref())),
        ReadValue::Ended(history) => match &history.value {
            EndedValue::Task { document, result } => (&document.chip, Some(result.as_ref())),
            EndedValue::PersonTask { result, .. } => (&result.task, Some(result.as_ref())),
            EndedValue::Proposal(_)
            | EndedValue::PersonProposal { .. }
            | EndedValue::Escalation { .. }
            | EndedValue::Question { .. } => return,
        },
        ReadValue::Settings(_)
        | ReadValue::Setting(_)
        | ReadValue::Revision(_)
        | ReadValue::TaskText(_)
        | ReadValue::Revisions(_)
        | ReadValue::Tasks(_)
        | ReadValue::Waits(_)
        | ReadValue::Processes(_)
        | ReadValue::Output(_)
        | ReadValue::Project(_)
        | ReadValue::Me(_)
        | ReadValue::Turn(_)
        | ReadValue::Proposal(_)
        | ReadValue::Escalation(_)
        | ReadValue::Words(_)
        | ReadValue::Question(_)
        | ReadValue::PersonTask(_)
        | ReadValue::EndedPage(_)
        | ReadValue::History(_)
        | ReadValue::Activity(_)
        | ReadValue::Inbox(_)
        | ReadValue::Spend(_)
        | ReadValue::Notes(_)
        | ReadValue::Deployment(_) => return,
    };
    let word = if reply {
        Word::UpdateReplied
    } else if match result {
        Some(result) => is_done(&result.ending),
        None => false,
    } {
        Word::UpdateDone
    } else {
        Word::UpdateEnded
    };
    let task = words.say(Word::TaskWho, &[Hole::Number(chip.task)]);
    b.open(Role::Heading { level: 3 });
    b.style(look::TITLE);
    let name = words.say(word, &[Hole::Name(task), Hole::Name(crate::common::chat::row_title(chip.title.bytes()))]);
    b.name(&name);
    control(b, bindings, Role::Link, &name, update_act(card, chip.task));
    b.close();
    if reply {
        return;
    }
    let Some(result) = result else {
        return;
    };
    let embedded = match &result.ending {
        jig_client::contract::Ending::Task(ending) => match ending.as_ref() {
            jig_client::contract::ChipEnding::Done(value) => {
                words.status(b, crate::cards::P::Done, &[]);
                Some(value)
            }
            jig_client::contract::ChipEnding::Failed(_) => {
                words.status(b, crate::cards::P::Failed, &[]);
                None
            }
            jig_client::contract::ChipEnding::Cancelled { result, .. } => {
                words.status(b, crate::cards::P::Cancelled, &[]);
                result.as_ref()
            }
        },
        jig_client::contract::Ending::Done
        | jig_client::contract::Ending::Failed { .. }
        | jig_client::contract::Ending::Cancelled { .. }
        | jig_client::contract::Ending::Withdrawn { .. }
        | jig_client::contract::Ending::Decided { .. }
        | jig_client::contract::Ending::Deleted => {
            words.ending(b, &result.ending);
            None
        }
    };
    result_excerpt(b, result.value.as_ref().or(embedded));
}
fn result_excerpt(b: &mut Builder, value: Option<&ResultValue>) {
    let value = match value {
        Some(
            ResultValue::Report(text)
            | ResultValue::Failure(text)
            | ResultValue::Words(text)
            | ResultValue::OwnerVerdict { words: text, .. }
            | ResultValue::Verdict { words: text, .. }
            | ResultValue::Connector { summary: text, .. }
            | ResultValue::Change { words: text, .. }
            | ResultValue::Choice { reason: text, .. },
        ) => Some(text),
        Some(ResultValue::Approved { words, .. }) => words.as_ref(),
        None => None,
    };
    if let Some(value) = value {
        let mut start = 0;
        for end in 0..=value.bytes().len() {
            if end == value.bytes().len() || value.bytes().get(end) == Some(&b'\n') {
                let line = value.bytes().get(start..end).expect("line bounds").trim_ascii();
                if !line.is_empty() {
                    text(b, Role::Paragraph, line);
                    break;
                }
                start = end.checked_add(1).expect("line bounds");
            }
        }
    }
}

fn is_done(ending: &jig_client::contract::Ending) -> bool {
    match ending {
        jig_client::contract::Ending::Done => true,
        jig_client::contract::Ending::Task(ending) => match ending.as_ref() {
            jig_client::contract::ChipEnding::Done(_) => true,
            jig_client::contract::ChipEnding::Failed(_) | jig_client::contract::ChipEnding::Cancelled { .. } => false,
        },
        jig_client::contract::Ending::Failed { .. }
        | jig_client::contract::Ending::Cancelled { .. }
        | jig_client::contract::Ending::Withdrawn { .. }
        | jig_client::contract::Ending::Decided { .. }
        | jig_client::contract::Ending::Deleted => false,
    }
}
