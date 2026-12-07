//! Needs you's question states, through public documents and acts (client/web/gallery.md, 2).
use crate::{
    driver,
    samples::{Sample, Then, World},
    worlds,
};
use jig_client::contract as c;
use skein_lib::{Duration, Env, List, Queue, Time, Wall};
use temper_client_domain::{
    Action, Address, Domain, Event, Request,
    address::{Filter, InboxDetail, NeedKey, TaskNeed},
    pages::{Act, findings, needs},
};
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_fixtures::client_documents as documents;
pub(super) const PROJECT: Filter = Filter { project: Some(1), ..Filter::ALL };
const APPROVAL: u64 = 81;
const FINDING: findings::Id = findings::Id { project: 1, number: 7 };
pub(super) const APPROVAL_PAGE: Address = detail(Filter::ALL, NeedKey::Approval(APPROVAL));
pub(super) const FINDING_PAGE: Address = detail(PROJECT, NeedKey::Finding(FINDING));
pub(super) const PROPOSAL_PAGE: Address = detail(PROJECT, NeedKey::Task { task: 1, at: Some(TaskNeed::Proposal(1)) });
pub(super) const HELD_PAGE: Address = detail(PROJECT, NeedKey::Task { task: 1, at: Some(TaskNeed::Held) });
const REPLY: &[u8] = b"Keep the fix in the store, with a regression test.";
use crate::worlds::chat_cards;
pub(super) const CARD_PAGE: Address =
    detail(PROJECT, NeedKey::Task { task: chat_cards::CARD, at: Some(TaskNeed::PersonTask) });
const FIRST: &str = "Fix the dropped watch in jig’s store, or keep it alive in temper serve?\n\nMakeProject answers after the client’s watch drops. jig’s fix changes a stored record; serve’s fix is local but leaves jig’s behaviour as it is.\n\nSaw: The box test reproduces it every time: the store’s write lands, then the watch closes before the answer comes. The test and its log are on the goal.\nChoice: In jig’s store (recommended)\nChoice: In temper serve";
const SECOND: &str = "The “connect your deployment” help page isn’t written. Link the server help on GitHub for now, or hide the link until the page exists?\n\nThe welcome’s design names the link a placeholder.\nChoice: Link the GitHub page (recommended)\nChoice: Hide the link";
const THIRD: &str = "The repository has no license. Name one in the README?\n\nThe README is written apart from this line.\nChoice: MIT (recommended)\nChoice: Apache-2.0\nChoice: No license line";
pub(super) const fn question(filter: Filter, task: u64) -> Address {
    detail(filter, NeedKey::Task { task, at: Some(TaskNeed::Question(1)) })
}
const fn detail(filter: Filter, key: NeedKey) -> Address {
    Address::InboxDetail { filter, detail: InboxDetail::Need(key) }
}

fn text(words: &str) -> c::DocumentText {
    c::DocumentText::complete(c::Text::new(words.as_bytes().into(), 4096).expect("fixture words"))
}
fn object(task: u64) -> c::ObjectKey {
    c::ObjectKey::Question { task, message: 1 }
}
fn first_object(name: &str) -> c::ObjectKey {
    match name {
        "needs-proposal" => c::ObjectKey::Proposal(c::ProposalKey { proposer: c::Proposer::Task(1), number: 1 }),
        "needs-held" | "needs-funds" => c::ObjectKey::Escalation(1),
        _ => object(1),
    }
}
fn list_fixture(name: &str) -> bool {
    matches!(name, "needs-list" | "needs-list-second" | "needs-tell" | "needs-approval-first")
}
fn is_approval(name: &str) -> bool {
    name.starts_with("needs-approval") || name == "needs-sign-off-part"
}
fn asked_at(task: u64) -> Wall {
    let minutes = match task {
        1 => 40,
        2 => 180,
        _ => 4,
    };
    Wall::from_nanos(worlds::now(World::Solo).as_nanos().saturating_sub(Duration::from_secs(minutes * 60).as_nanos()))
}
fn entry(key: c::ObjectKey, project: u32, position: u64) -> c::InboxEntry {
    let at = if let c::ObjectKey::Question { task, .. } = key { asked_at(task) } else { Wall::EPOCH };
    documents::entry(key, project, position, at, None)
}
fn entries(name: &str) -> List<c::InboxEntry> {
    if name == "needs-only-you-done" || name.starts_with("needs-finding") {
        return List::with_capacity(0);
    }
    if name == "needs-only-you" {
        return List::from_boxed(Box::new([entry(object(1), 1, 1)]));
    }
    if list_fixture(name) {
        return List::from_boxed(Box::new([entry(object(1), 1, 1), entry(c::ObjectKey::Escalation(2), 2, 2)]));
    }
    if is_approval(name) {
        return List::with_capacity(0);
    }
    let mut entries = List::with_capacity(3);
    for task in 1..=3 {
        entries
            .push(entry(if task == 1 { first_object(name) } else { object(task) }, 1, task))
            .expect("three questions");
    }
    entries
}
fn act(root: &mut Domain, act: needs::Act, out: &mut Queue<Request>) {
    driver::step(root, Event::Act { action: Action::Pages(Act::Needs(act)) }, out);
}
pub fn domain(sample: &Sample) -> Domain {
    let name = sample.name;
    let source = worlds::world(World::Solo, Address::Inbox { filter: Filter::ALL }, Then::Shown).0;
    let mut me = source.pages().me(source.client()).expect("fixture me").clone();
    me.projects.get_mut(0).expect("project").name = text("fabrig");
    me.projects.get_mut(0).expect("project").role =
        if name == "needs-sign-off-part" { c::HeldRole::Member } else { c::HeldRole::Owner };
    if list_fixture(name) {
        let mut second = me.projects.get(0).expect("first project").clone();
        second.project = 2;
        second.name = text("vsr-rs");
        me.projects = List::from_boxed(Box::new([me.projects.get(0).expect("first project").clone(), second]));
    }
    me.needs_total = if matches!(name, "needs-only-you" | "needs-path") {
        1
    } else if name == "needs-only-you-done" {
        0
    } else if list_fixture(name) {
        2
    } else if is_approval(name) {
        0
    } else {
        3
    };
    me.needs = c::Needs {
        questions: if name == "needs-path" {
            0
        } else if name.starts_with("needs-only-you") {
            me.needs_total
        } else if list_fixture(name) {
            1
        } else if is_approval(name) {
            0
        } else if name == "needs-proposal" || name == "needs-held" || name == "needs-funds" {
            2
        } else {
            3
        },
        proposals: u32::from(name == "needs-proposal"),
        escalations: u32::from(list_fixture(name) || name == "needs-held" || name == "needs-funds"),
        person_tasks: u32::from(name == "needs-path"),
        words: 0,
    };
    let prototype = source
        .pages()
        .inbox()
        .expect("fixture inbox")
        .cards
        .iter()
        .find_map(|card| if let Some(c::ReadValue::Question(q)) = &card.page { Some(q.as_ref().clone()) } else { None })
        .expect("fixture question");
    let mut root = temper_client_domain::unlinked(&driver::limits(), 11);
    let mut out = Queue::uncapped();
    driver::step(
        &mut root,
        Event::Start {
            address: match name {
                "needs-list-second" => Address::Inbox { filter: Filter::ALL },
                "needs-second-answered" | "needs-last" | "needs-done" => question(PROJECT, 2),
                _ => sample.address.clone(),
            },
            kept: List::with_capacity(0),
            with: None,
        },
        &mut out,
    );
    for event in [
        jig_client::Event::StartUnlinked { kept: List::with_capacity(0) },
        jig_client::Event::SignIn { with: jig_client::With::Transport },
        jig_client::Event::Up { up: jig_client::Up::Served { served: true } },
    ] {
        driver::step(&mut root, Event::Client { event }, &mut out);
    }

    let party = me.party.number;
    let total = me.needs_total;
    driver::deliver(&mut root, skein_lib::Token::new(0), c::Delivery::Me(Box::new(me)), &mut out);
    let fixture = Deliveries { name, source, prototype, party, total };
    fixture.pump(&mut root, &mut out);
    actions(&mut root, sample, &fixture, &mut out);
    assert_eq!(root.pages().address(), &sample.address, "{name}: final address");
    root
}

struct Deliveries<'a> {
    name: &'a str,
    source: Domain,
    prototype: c::Question,
    party: u64,
    total: u32,
}

impl Deliveries<'_> {
    #[expect(clippy::too_many_lines, reason = "one fixture answers each card kind through the domain's read requests")]
    fn pump(&self, root: &mut Domain, out: &mut Queue<Request>) -> Option<(Address, bool)> {
        let name = self.name;
        let prototype = &self.prototype;
        let mut shown = None;
        while let Some(request) = out.pop() {
            if let Request::Show { address, replace } = request {
                driver::step(root, Event::Went { place: temper_client_domain::Place::Address(address.clone()) }, out);
                shown = Some((address, replace));
                continue;
            }
            let Some(down) = driver::down(request) else { continue };
            match down {
                jig_client::Down::Open { watch, subject: jig_client::Watchable::Jig(c::Subject::Accounts), .. }
                    if name.starts_with("needs-only-you") =>
                {
                    driver::deliver(
                        root,
                        watch,
                        c::Delivery::Accounts(Box::new(worlds::accounts(World::Reference, Then::Shown))),
                        out,
                    );
                    crate::samples::account_states(root, name, Some(watch), out);
                }
                jig_client::Down::Open { watch, subject: jig_client::Watchable::Family { record, .. }, .. } => {
                    let watching = wire::decode_watching(&record.bytes, &w::CEILINGS).expect("Needs you watch");
                    let bytes = match watching.watch {
                        w::Watch::Findings(_) if name.starts_with("needs-finding") => wire::findings(&finding()),
                        w::Watch::Approvals if list_fixture(name) || is_approval(name) => {
                            wire::approvals(&approval(name, self.party))
                        }
                        w::Watch::Decided(project) if list_fixture(name) => {
                            worlds::whole_story::needs_decisions(project.project)
                        }
                        w::Watch::Decided(project) if project.project == 1 => {
                            let mut asked = List::with_capacity(1);
                            if let Some(row) = asked_row(name, prototype) {
                                asked.push(row).expect("one asked row");
                            }
                            wire::decisions(&w::Decisions {
                                project: 1,
                                rows: List::with_capacity(0),
                                asked,
                                cut: false,
                            })
                        }
                        _ => continue,
                    };
                    driver::step(
                        root,
                        Event::Client {
                            event: jig_client::Event::Up {
                                up: jig_client::Up::FamilyDelivered {
                                    watch,
                                    record: jig_client::Family {
                                        family: wire::FORGE,
                                        version: wire::CLIENT_VERSION,
                                        bytes,
                                    },
                                    digest: [0; 32],
                                },
                            },
                        },
                        out,
                    );
                }
                jig_client::Down::Read { read, what: jig_client::Readable::Jig(c::Read::Task { task }) }
                    if list_fixture(name) =>
                {
                    driver::answer(
                        root,
                        read,
                        c::ReadValue::Task(Box::new(worlds::whole_story::needs_task(task))),
                        out,
                    );
                }
                jig_client::Down::Open {
                    watch,
                    subject: jig_client::Watchable::Jig(c::Subject::Inbox { parts, .. }),
                    ..
                } => {
                    let mut entries = if name == "needs-path" {
                        List::from_boxed(Box::new([chat_cards::entry(self.party)]))
                    } else {
                        entries(name)
                    };
                    if parts.is_empty() {
                        for row in entries.iter_mut() {
                            row.parts.clear();
                        }
                    }
                    driver::deliver(
                        root,
                        watch,
                        c::Delivery::Inbox(Box::new(documents::inbox(
                            entries,
                            self.total,
                            c::Count { value: 0, limited: false },
                            0,
                            false,
                        ))),
                        out,
                    );
                }
                jig_client::Down::Read { read, what: jig_client::Readable::Jig(c::Read::Inbox { group, .. }) } => {
                    let rows = if group == c::InboxReadGroup::Needs {
                        if name == "needs-path" {
                            let mut row = chat_cards::entry(self.party);
                            row.parts.clear();
                            List::from_boxed(Box::new([row]))
                        } else {
                            entries(name)
                        }
                    } else {
                        List::with_capacity(0)
                    };
                    driver::answer(
                        root,
                        read,
                        c::ReadValue::Inbox(Box::new(c::InboxPage {
                            selection: None,
                            before: None,
                            rows,
                            after: None,
                            cut: false,
                        })),
                        out,
                    );
                }
                jig_client::Down::Read {
                    read,
                    what: jig_client::Readable::Jig(c::Read::PersonTask { task: chat_cards::CARD }),
                } => {
                    driver::answer(root, read, c::ReadValue::PersonTask(Box::new(chat_cards::person(self.party))), out);
                }
                jig_client::Down::Read { read, what: jig_client::Readable::Jig(c::Read::Question { task, .. }) } => {
                    let mut q = prototype.clone();
                    let (title, words) = match task {
                        1 => ("welcome-stall", FIRST),
                        2 => ("forge-cards", SECOND),
                        _ => ("Add a README", THIRD),
                    };
                    q.task.task = task;
                    q.task.title = text(title);
                    q.message = 1;
                    q.words = text(if name == "needs-path" {
                        q.task.title = text(chat_cards::TITLE);
                        q.from = Some(c::Requester::Task(chat_cards::CHANGE));
                        q.message = chat_cards::QUESTION;
                        chat_cards::HEAD
                    } else if name == "needs-plain-words" && task == 1 {
                        "Fix the dropped watch in jig’s store, or keep it alive in temper serve?\n\nMakeProject answers after the client’s watch drops."
                    } else {
                        words
                    });
                    q.since = asked_at(task);
                    driver::answer(root, read, c::ReadValue::Question(Box::new(q)), out);
                }
                jig_client::Down::Read { read, what: jig_client::Readable::Jig(c::Read::Proposal { .. }) } => {
                    let mut p = self
                        .source
                        .pages()
                        .inbox()
                        .expect("source inbox")
                        .cards
                        .iter()
                        .find_map(|card| {
                            if let Some(c::ReadValue::Proposal(p)) = &card.page {
                                Some(p.as_ref().clone())
                            } else {
                                None
                            }
                        })
                        .expect("source proposal");
                    p.key = c::ProposalKey { proposer: c::Proposer::Task(1), number: 1 };
                    p.reason = text("Accept how temper will run your work. New work follows this plan.");
                    driver::answer(root, read, c::ReadValue::Proposal(Box::new(p)), out);
                }
                jig_client::Down::Read { read, what: jig_client::Readable::Jig(c::Read::Escalation { .. }) } => {
                    let mut held = escalation(if list_fixture(name) { "needs-funds" } else { name });
                    if list_fixture(name) {
                        held.task.chip.task = 2;
                    }
                    driver::answer(root, read, c::ReadValue::Escalation(Box::new(held)), out);
                }
                jig_client::Down::Open {
                    watch,
                    subject: jig_client::Watchable::Jig(c::Subject::Tasks { window, .. }),
                    ..
                } if name.starts_with("needs-finding") => driver::deliver(
                    root,
                    watch,
                    c::Delivery::Tasks(Box::new(worlds::goal_window(World::Solo, window, None))),
                    out,
                ),
                jig_client::Down::Send { attempt, .. } if name == "needs-finding-refused" => {
                    let refused = w::FindingRefused { reason: w::FindingRefusal::NoGoal };
                    worlds::sample_forge_answer(root, attempt, w::Outcome::FindingRefused(refused), out);
                }
                _ => {}
            }
        }
        shown
    }
}

fn asked_row(name: &str, prototype: &c::Question) -> Option<w::Asked> {
    use temper_protocol_reaches::{Class, Dial, Kind, Reach, Reason, reach_record};
    let mut reach = Reach {
        kind: Kind::Dependency,
        class: Class::Ask,
        reason: Reason::Kind,
        under: 0,
        sets: 0,
        matched: 0,
        dial: Dial::AsSet,
        words: None,
    };
    let (task, answered) = match name {
        "needs-why" => {
            reach.kind = Kind::Implementation;
            reach.under = 2;
            reach.words = skein_lib::Name::from_checked(b"fixes that keep the wire format");
            let task = match prototype.from {
                Some(c::Requester::Task(task)) => task,
                Some(c::Requester::Person(_) | c::Requester::Deployment { .. }) | None => 1,
            };
            (task, None)
        }
        _ => return None,
    };
    Some(w::Asked { number: 1, task, at: 0, reach: reach_record(&reach), answered })
}

fn control(
    root: &mut Domain,
    sample: &Sample,
    role: skein_ui::Role,
    name: &[u8],
    input: skein_ui::Act,
    out: &mut Queue<Request>,
) {
    let (mut view, _, _) = crate::built_root(sample, crate::ViewInputs::new(), root);
    let mut matching = view.tree().nodes().iter().filter(|n| n.role == role && n.name.as_deref() == Some(name));
    let node = matching.next().expect("named gallery control").id;
    assert!(matching.next().is_none(), "{}: one named gallery control {}", sample.name, String::from_utf8_lossy(name));
    let action = temper_client_view::act(&mut view, node, input).expect("page binding");
    driver::step(root, Event::Act { action }, out);
}

fn actions(root: &mut Domain, sample: &Sample, fixture: &Deliveries<'_>, out: &mut Queue<Request>) {
    match sample.name {
        "needs-list-second" => {
            let question = FIRST.lines().next().expect("question heading");
            control(root, sample, skein_ui::Role::Link, question.as_bytes(), skein_ui::Act::Press, out);
            assert_eq!(
                fixture.pump(root, out),
                Some((sample.address.clone(), false)),
                "the second link pushes its detail"
            );
        }
        "needs-tell" => control(
            root,
            sample,
            skein_ui::Role::TextArea,
            b"Or tell it something else",
            skein_ui::Act::Input { value: REPLY.into() },
            out,
        ),
        "needs-reply-open" => act(root, needs::Act::OpenReply { object: object(2) }, out),
        "needs-second-answered" | "needs-last" | "needs-done" => {
            let answers = [
                (b"Link the GitHub page".as_slice(), question(PROJECT, 1)),
                ("In jig’s store".as_bytes(), question(PROJECT, 3)),
                (b"MIT".as_slice(), Address::Inbox { filter: PROJECT }),
            ];
            for (words, next) in answers {
                control(root, sample, skein_ui::Role::Button, words, skein_ui::Act::Press, out);
                assert_eq!(fixture.pump(root, out), Some((next.clone(), true)), "a held answer replaces its detail");
                if next == sample.address {
                    break;
                }
            }
        }
        // Later remains a session act but is not a browser control.
        "needs-later" => act(root, needs::Act::Later { object: object(2) }, out),
        name if name.starts_with("needs-finding") => {
            finding_actions(root, name, out);
            let shown = fixture.pump(root, out);
            if name == "needs-finding-refused" {
                // The held Backlog returned to the list; its refusal makes the link available again.
                assert_eq!(shown, Some((Address::Inbox { filter: PROJECT }, true)));
                control(root, sample, skein_ui::Role::Link, b"The phone card is clipped", skein_ui::Act::Press, out);
                assert_eq!(fixture.pump(root, out), Some((sample.address.clone(), false)));
            }
        }
        _ => {}
    }
    fixture.pump(root, out);
}

fn escalation(name: &str) -> c::Escalation {
    let source = worlds::world(World::Solo, Address::Task { task: 3 }, Then::Held).0;
    let mut task = source.pages().task().expect("task page").document(source.client()).expect("task").clone();
    task.chip.task = 1;
    task.chip.title = text("first-run-projects");
    task.spec.specification.words = text("Both halves of the store task run. The Ready page waits for this decision.");
    task.budget.numbers.spent = 31;
    task.budget.numbers.budget = 40;
    let hold = task.hold.as_mut().expect("held fixture");
    hold.reason = if name == "needs-funds" {
        c::HoldCategory::Budget
    } else {
        c::HoldCategory::Failures { class: c::HoldFailure::Run }
    };
    hold.words = Some(text("Without release the goal stops after they land, with the Ready page undone."));
    // The escalation's offers are independent of its task's offers.
    let mut acts = List::with_capacity(2);
    acts.push(c::Offered {
        act: c::ActKind::Release,
        admission: c::Admission::Allowed,
        effect: Some(c::Effect::Release(c::ReleaseEffect::RunAgain)),
    })
    .expect("release");
    acts.push(c::Offered { act: c::ActKind::LeaveHeld, admission: c::Admission::Allowed, effect: None })
        .expect("leave held");
    c::Escalation { task: Box::new(task), acts }
}

fn approval(name: &str, me: u64) -> temper_client_protocol_wire::v1::Approvals {
    use temper_client_protocol_wire::v1 as w;
    let no_account = name == "needs-approval-no-account";
    let part = name == "needs-sign-off-part";
    let row = w::ApprovalRow {
        task: APPROVAL,
        project: 1,
        goal: None,
        forge: 3,
        kind: if no_account || list_fixture(name) { w::Kind::Github } else { w::Kind::Forgejo },
        owner: Box::from(*b"work"),
        name: Box::from(*b"hello"),
        pull: 24,
        address: if no_account || list_fixture(name) {
            Box::from(b"https://github.com/work/hello/pull/24/files".as_slice())
        } else {
            Box::from(b"https://forge.example/work/hello/pulls/24/files".as_slice())
        },
        title: Box::from(*b"A change"),
        since: worlds::now(World::Solo).as_nanos().saturating_sub(Duration::from_secs(240).as_nanos()),
        scope: u32::from(!no_account),
        rule: if no_account { 2 } else { 1 },
        role: if part { 2 } else { u32::from(no_account) },
        required: if no_account || part { 2 } else { 1 },
        counted: u32::from(no_account || part),
        sets: if name == "needs-approval-path" || part {
            List::from_boxed(Box::new([w::ApprovalSet {
                number: 1,
                name: if part { b"payments".as_slice().into() } else { b"vsr's protocol core".as_slice().into() },
            }]))
        } else {
            List::with_capacity(0)
        },
        whole: true,
        yours: if no_account { w::ApprovalYours::NoAccount } else { w::ApprovalYours::Counts },
        signed: if part { approval_people(&[(2, b"Sam")]) } else { List::with_capacity(0) },
        can_sign: if part { approval_people(&[(me, b"Ann"), (3, b"Kit")]) } else { List::with_capacity(0) },
        can_sign_more: 0,
        size: if name == "needs-approval-first" {
            Some(w::ApprovalSize { files: 4, additions: 142, deletions: 18, cut: false })
        } else {
            None
        },
        bound: None,
    };
    w::Approvals {
        rows: List::from_boxed(Box::new([row])),
        more: 0,
        follows: List::with_capacity(0),
        stock: List::with_capacity(0),
    }
}

fn finding() -> temper_client_protocol_wire::v1::Findings {
    use temper_client_protocol_wire::v1 as w;
    let holder = w::Holder::Party(w::HolderParty { number: 1 });
    let row = w::FindingRow {
        number: FINDING.number,
        kind: w::FindingKind::Feedback,
        severity: w::Severity::High,
        area: None,
        state: w::FindingState::New,
        title: b"The phone card is clipped".as_slice().into(),
        holder: holder.clone(),
        at: worlds::now(World::Solo).as_nanos().saturating_sub(Duration::from_secs(3600).as_nanos()),
        why: Some(b"Your area owns the view".as_slice().into()),
        hander: Some(w::Filer::Task(w::HolderTask { number: 55 })),
        goal: None,
        reason: None,
        cleared: None,
        no_longer_run: None,
        delivery: None,
        tests: None,
        proof: w::FindingProof::Person,
        proof_why: None,
        claim: None,
        ask: None,
        proved: None,
    };
    let area = w::AreaRow {
        name: b"view".as_slice().into(),
        words: b"What the person sees".as_slice().into(),
        owner: Some(w::AreaOwner::Party(w::AreaParty { number: 1 })),
        holder: Some(holder.clone()),
    };
    w::Findings {
        reds_owed: 0,
        project: FINDING.project,
        rows: List::from_boxed(Box::new([row])),
        areas: List::from_boxed(Box::new([area])),
        triager: None,
        holder,
        cut: false,
        areas_from: None,
    }
}
fn finding_actions(root: &mut Domain, name: &str, out: &mut Queue<Request>) {
    use findings::{Act as F, Mode};
    let mode = match name {
        "needs-finding-hand" => Mode::Hand,
        "needs-finding-route" => Mode::Route,
        "needs-finding-drop" => Mode::Drop,
        _ => Mode::Closed,
    };
    driver::step(root, Event::Act { action: Action::Pages(Act::Finding(F::Show { id: FINDING, mode })) }, out);
    if mode == Mode::Hand {
        for act in [
            F::Area { id: FINDING, words: b"view".as_slice().into() },
            F::Why { id: FINDING, words: b"This belongs to the view".as_slice().into() },
        ] {
            driver::step(root, Event::Act { action: Action::Pages(Act::Finding(act)) }, out);
        }
    }
    if mode == Mode::Drop {
        driver::step(
            root,
            Event::Act {
                action: Action::Pages(Act::Finding(F::Reason {
                    id: FINDING,
                    words: b"Duplicate report".as_slice().into(),
                })),
            },
            out,
        );
    }
    if name == "needs-finding-refused" {
        driver::step(root, Event::Act { action: Action::Pages(Act::Finding(F::Backlog { id: FINDING })) }, out);
        temper_client_domain::fire(
            root,
            &Env {
                now: Time::ZERO.saturating_add(needs::HOLD),
                wall: worlds::now(World::Solo),
                limits: driver::limits(),
            },
            out,
        );
    }
}

fn approval_people(people: &[(u64, &[u8])]) -> List<temper_client_protocol_wire::v1::ApprovalPerson> {
    use temper_client_protocol_wire::v1 as w;
    let mut values = List::with_capacity(8);
    for &(person, name) in people {
        values.push(w::ApprovalPerson { person, name: name.into() }).expect("eight people");
    }
    values
}

#[test]
fn a_chat_card_links_to_its_askers_question_without_answer_controls() {
    let sample = crate::samples::samples().into_iter().find(|sample| sample.name == "needs-path").unwrap();
    let mut root = domain(&sample);
    let mut out = Queue::uncapped();
    control(&mut root, &sample, skein_ui::Role::Link, b"Question 7 from task 811", skein_ui::Act::Press, &mut out);
    let Request::Show { address, .. } = out.pop().expect("link goes to the question") else {
        panic!("a question link")
    };
    assert_eq!(
        address,
        Address::InboxDetail { filter: PROJECT, detail: InboxDetail::About { asker: 811, question: 7 } }
    );
    driver::step(&mut root, Event::Went { place: temper_client_domain::Place::Address(address) }, &mut out);
    let mut read = None;
    while let Some(request) = out.pop() {
        if let Some(jig_client::Down::Read {
            read: key,
            what: jig_client::Readable::Jig(c::Read::Question { task: 811, message: 7 }),
        }) = driver::down(request)
        {
            read = Some(key);
        }
    }
    let person = chat_cards::person(1);
    let mut task = person.task;
    task.task = 811;
    driver::answer(
        &mut root,
        read.expect("read the linked question"),
        c::ReadValue::Question(Box::new(c::Question {
            task,
            message: 7,
            from: None,
            words: text("Which checksum belongs in the manifest?"),
            since: Wall::EPOCH,
            acts: person.acts,
            ending: None,
        })),
        &mut out,
    );
    let (view, _, _) = crate::built_root(&sample, crate::ViewInputs::new(), &root);
    let nodes = view.tree().nodes();
    assert!(nodes.iter().any(|node| node.name.as_deref() == Some(b"Which checksum belongs in the manifest?")));
    assert!(
        !nodes.iter().any(|node| node.role == skein_ui::Role::TextArea || node.name.as_deref() == Some(b"Use SHA-256"))
    );
}

#[test]
fn inline_menu_and_words_both_answer_the_person_task() {
    use skein_ui::{Act as Input, Role};
    use temper_client_domain::pages::needs::HOLD;
    for (state, custom) in [("chat-view-card", false), ("chat-terminal-card", false), ("chat-terminal-card", true)] {
        let sample = crate::samples::samples().into_iter().find(|sample| sample.name == state).unwrap();
        let mut root = crate::samples::domain(&sample);
        let mut out = Queue::uncapped();
        let words = if custom {
            let words = b"Use CRC-32 for this export".as_slice();
            control(&mut root, &sample, Role::MenuItem, b"Tell it something else", Input::Press, &mut out);
            control(
                &mut root,
                &sample,
                Role::TextArea,
                b"Or tell it something else",
                Input::Input { value: words.into() },
                &mut out,
            );
            act(&mut root, needs::Act::SendReply { object: c::ObjectKey::PersonTask(chat_cards::CARD) }, &mut out);
            words
        } else {
            let role = if state == "chat-terminal-card" { Role::MenuItem } else { Role::Button };
            control(&mut root, &sample, role, chat_cards::PICK.as_bytes(), Input::Press, &mut out);
            chat_cards::PICK.as_bytes()
        };
        temper_client_domain::fire(
            &mut root,
            &Env { now: Time::ZERO.saturating_add(HOLD), wall: worlds::now(World::Solo), limits: driver::limits() },
            &mut out,
        );
        let mut answers = 0;
        while let Some(request) = out.pop() {
            if let Some(jig_client::Down::Save { record }) = driver::down(request)
                && let jig_client::Ask::Jig(ask) = record.request.request
            {
                let c::Ask::Answer {
                    project,
                    on: c::AnswerOn::Person { task, answer: c::PersonAnswer::Words(actual), .. },
                } = *ask
                else {
                    panic!("card answers are not conversation messages: {ask:?}");
                };
                assert_eq!((project, task, actual.bytes()), (1, chat_cards::CARD, words));
                answers += 1;
            }
        }
        assert_eq!(answers, 1, "{state}, custom={custom}");
    }
}
