//! Shared words match the browser's trees (temper/docs/design/client/tui/pages/README.md).
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "ordinary tests inspect semantic trees and bindings"
)]
use super::fixtures as f;
use crate::{shared, words::Words};
use jig_client::contract as c;
use skein_lib::{List, Wall};
use temper_client_domain::{self as d, Event, pages::Act};
use temper_protocol_reaches::{Class, Classes, Dial, Item, Kind, Reach, Reason, Subject};

#[test]
fn a_dropped_me_watch_is_behind_until_redelivery() {
    let (mut root, watch) = f::root_with_watch(None);
    let me = root.pages().me(root.client()).unwrap().clone();
    assert!(!shared::behind(&root));

    f::root_event(
        &mut root,
        Event::Client {
            event: jig_client::Event::Up { up: jig_client::Up::WatchEnded { watch, end: c::WatchEnd::Dropped } },
        },
    );
    assert!(shared::behind(&root));

    f::deliver_me(&mut root, watch, me);
    assert!(!shared::behind(&root));
}

#[test]
fn a_dropped_foreground_inbox_is_behind_until_redelivery() {
    let mut page = f::ReadPage::new(d::Address::Inbox { filter: d::address::Filter::ALL });
    page.refresh_inbox();
    assert!(!shared::behind(&page.root), "both documents delivered");

    let entries = page.root.pages().inbox().unwrap().entries;
    let Some(jig_client::Latest::Jig(c::Delivery::Inbox(inbox))) = page.root.client().document(entries).unwrap().latest
    else {
        panic!("delivered foreground inbox");
    };
    let inbox = inbox.clone();
    let watch = page.inbox.expect("foreground inbox watch");
    page.up(jig_client::Up::WatchEnded { watch, end: c::WatchEnd::Dropped });
    assert!(shared::behind(&page.root));

    let env = skein_lib::Env {
        now: page.root.client().next_deadline().expect("inbox retry"),
        wall: f::NOW,
        limits: f::domain_limits(),
    };
    d::fire(&mut page.root, &env, &mut page.out);
    let reopened = f::needs::cards_watch(&page.out).expect("reopened foreground inbox");
    assert_ne!(reopened, watch);
    let up = temper_fixtures::client_documents::inbox_delivery(reopened, *inbox);
    d::step(&mut page.root, &env, Event::Client { event: jig_client::Event::Up { up } }, &mut page.out);
    assert!(!shared::behind(&page.root));
}

#[test]
fn the_terminal_names_the_worker_that_started_without_tools() {
    let mut task = f::terminal::state_task(1);
    task.run_wait = Some(c::TaskRunWait::Account {
        account: Some(4),
        source: Some(7),
        why: c::TaskWaitWhy::Untooled { worker: 2 },
    });
    let root = f::chat_helpers::asking_task_root(task, true, 1);
    assert_eq!(
        shared::running(&root, &f::browser_words(), f::NOW).as_deref(),
        Some(b"Program started without its tools on worker 2. Check the program login to retry.".as_slice()),
    );
}

pub(crate) fn act(root: &mut d::Domain, act: Act) {
    f::root_event(root, Event::Act { action: d::Action::Pages(act) });
}

#[derive(Debug, PartialEq, Eq)]
enum NeedAction {
    Answer(shared::Question),
    Review { words: Box<[u8]>, address: Box<[u8]> },
    Web,
}
#[derive(Debug, PartialEq, Eq)]
struct NeedValue {
    target: shared::NeedTarget,
    project: Option<u32>,
    mark: shared::NeedMark,
    line: shared::NeedLine,
    act: NeedAction,
}
fn need_value(object: c::ObjectKey, mark: shared::NeedMark, words: &[u8], act: NeedAction) -> NeedValue {
    NeedValue {
        target: shared::NeedTarget::Object(object),
        project: Some(f::PROJECT),
        mark,
        line: shared::NeedLine {
            kind: if mark == shared::NeedMark::Question { shared::NeedKind::Question } else { shared::NeedKind::Other },
            words: words.into(),
        },
        act,
    }
}
fn prompt_question(message: u64, admitted: bool) -> (c::ObjectKey, c::Read, c::ReadValue) {
    let mut chip = f::task::document().chip;
    chip.task = f::INBOX_TASK;
    chip.title = f::task::document_words(b"Parser");
    (
        c::ObjectKey::Question { task: f::INBOX_TASK, message },
        c::Read::Question { task: f::INBOX_TASK, message },
        c::ReadValue::Question(Box::new(c::Question {
            task: chip,
            from: None,
            message,
            words: c::DocumentText::complete(f::first_run::text(
                b"Which parser?\nChoice: Keep it\nChoice: Replace it (recommended)",
            )),
            since: Wall::EPOCH,
            acts: if admitted {
                List::from_boxed(Box::new([c::Offered {
                    act: c::ActKind::Answer,
                    admission: c::Admission::Allowed,
                    effect: None,
                }]))
            } else {
                List::with_capacity(0)
            },
            ending: None,
        })),
    )
}
fn question_need(message: u64) -> NeedValue {
    let object = c::ObjectKey::Question { task: f::INBOX_TASK, message };
    need_value(
        object,
        shared::NeedMark::Question,
        b"Parser: Which parser?",
        NeedAction::Answer(shared::Question {
            object,
            head: b"Which parser?".as_slice().into(),
            choices: Box::new([
                shared::QuestionChoice { words: b"Keep it".as_slice().into(), recommended: false },
                shared::QuestionChoice { words: b"Replace it".as_slice().into(), recommended: true },
            ]),
            primary: Some(1),
        }),
    )
}
fn held_needs(reason: c::HoldCategory) -> d::Domain {
    let held = f::needs::held(Some(reason));
    let task = held.task.chip.task;
    f::needs::kinds(&[(
        c::ObjectKey::Escalation(task),
        c::Read::Escalation { task },
        c::ReadValue::Escalation(Box::new(held)),
    )])
}
fn approval_needs(row: &d::forge::approvals::Row) -> d::Domain {
    let mut root = f::needs::kinds(&[]);
    f::needs::approvals(&mut root, core::slice::from_ref(row), 0);
    root
}
fn review_need(row: &d::forge::approvals::Row) -> NeedValue {
    need_value(
        c::ObjectKey::Task(row.task),
        shared::NeedMark::SignOff,
        b"A change: Approve A change on Forgejo",
        NeedAction::Review {
            words: "Review on Forgejo ↗".as_bytes().into(),
            address: b"https://forge.example/work/hello/pulls/24/files".as_slice().into(),
        },
    )
}
struct NeedCase {
    name: &'static str,
    root: Box<d::Domain>,
    expected: Box<[NeedValue]>,
}
fn need_case(name: &'static str, root: d::Domain, expected: Box<[NeedValue]>) -> NeedCase {
    NeedCase { name, root: Box::new(root), expected }
}
#[test]
#[expect(clippy::too_many_lines, reason = "one table checks each need's mark, prompt and merged order")]
fn need_prompts_say_each_kind() {
    use shared::NeedMark;
    let w = f::browser_words();
    let approval = f::needs::approval_row();
    let no_account = d::forge::approvals::Row { yours: d::forge::approvals::Yours::NoAccount, ..approval.clone() };
    let mut proposal = f::needs::proposal(c::Proposer::Task(f::INBOX_TASK));
    proposal.action = c::ProposalAction::Settings(Box::new(c::ProposalActionSettings {
        against: 1,
        items: List::with_capacity(0),
        review: None,
        made: None,
    }));
    let proposal_object = c::ObjectKey::Proposal(proposal.key);
    let proposal_read = c::Read::Proposal { proposal: proposal.key };
    let mut ordered = f::needs::kinds(&[prompt_question(1, true), prompt_question(2, true)]);
    f::needs::approvals(&mut ordered, core::slice::from_ref(&approval), 0);
    act(
        &mut ordered,
        Act::Needs(d::pages::needs::Act::Later { object: c::ObjectKey::Question { task: f::INBOX_TASK, message: 1 } }),
    );
    let mut no_inbox = d::unlinked(&f::domain_limits(), f::SEED);
    f::needs::approvals(&mut no_inbox, core::slice::from_ref(&approval), 0);
    let rows = [
        need_case(
            "question choices and primary",
            f::needs::kinds(&[prompt_question(1, true)]),
            Box::new([question_need(1)]),
        ),
        need_case(
            "question not admitted",
            f::needs::kinds(&[prompt_question(1, false)]),
            Box::new([need_value(
                c::ObjectKey::Question { task: f::INBOX_TASK, message: 1 },
                NeedMark::Question,
                b"Parser: Which parser?",
                NeedAction::Web,
            )]),
        ),
        need_case(
            "budget hold",
            held_needs(c::HoldCategory::Budget),
            Box::new([need_value(
                c::ObjectKey::Escalation(f::INBOX_TASK),
                NeedMark::Money,
                b"first-run-projects: 31 of 40 used",
                NeedAction::Web,
            )]),
        ),
        need_case(
            "other hold",
            held_needs(c::HoldCategory::Stalled),
            Box::new([need_value(
                c::ObjectKey::Escalation(f::INBOX_TASK),
                NeedMark::Other,
                b"first-run-projects: It stopped making progress.",
                NeedAction::Web,
            )]),
        ),
        need_case(
            "settings proposal",
            f::needs::kinds(&[(proposal_object, proposal_read, c::ReadValue::Proposal(Box::new(proposal)))]),
            Box::new([need_value(
                proposal_object,
                NeedMark::Other,
                b"Task 9: Accept how temper will run your work? The agent follows this plan.",
                NeedAction::Web,
            )]),
        ),
        need_case("counting approval", approval_needs(&approval), Box::new([review_need(&approval)])),
        need_case(
            "approval without account",
            approval_needs(&no_account),
            Box::new([need_value(
                c::ObjectKey::Task(approval.task),
                NeedMark::SignOff,
                b"A change: Approve A change on Forgejo",
                NeedAction::Web,
            )]),
        ),
        need_case(
            "cards then approvals then later",
            ordered,
            Box::new([question_need(2), review_need(&approval), question_need(1)]),
        ),
        need_case("no inbox", no_inbox, Box::default()),
    ];
    let mut failed = Vec::new();
    for NeedCase { name, root, expected } in rows {
        let prompts = shared::need_prompts(&root, &w)
            .into_vec()
            .into_iter()
            .map(|prompt| NeedValue {
                target: prompt.target,
                project: prompt.project,
                mark: prompt.mark,
                line: prompt.line,
                act: match prompt.act {
                    shared::NeedAct::Answer(question) => NeedAction::Answer(question),
                    shared::NeedAct::Review { words, address } => NeedAction::Review { words, address },
                    shared::NeedAct::Web => NeedAction::Web,
                },
            })
            .collect::<Vec<_>>();
        if prompts.as_slice() != expected.as_ref() {
            failed.push((name, prompts, expected));
        }
    }
    assert!(failed.is_empty(), "need prompt rows: {failed:?}");
}

#[test]
fn need_prompts_keep_the_wait_and_the_shared_reason() {
    use temper_protocol_reaches::{Class, Kind, Reach, Reason};
    let w = f::browser_words();
    let (mut question, _, watch) =
        f::needs::fixture_watched("Which parser?", false, 1, false, d::address::Filter::ALL, None);
    f::needs::deliver_asked(
        &mut question,
        watch,
        Some(Reach {
            kind: Kind::Implementation,
            class: Class::Ask,
            reason: Reason::Kind,
            under: 0,
            sets: 0,
            matched: 0,
            dial: Dial::AsSet,
            words: None,
        }),
    );
    let mut proposal = f::needs::proposal(c::Proposer::Task(f::INBOX_TASK));
    proposal.waiting.since = Wall::from_nanos(123);
    let proposal_root = f::needs::kinds(&[(
        c::ObjectKey::Proposal(proposal.key),
        c::Read::Proposal { proposal: proposal.key },
        c::ReadValue::Proposal(Box::new(proposal)),
    )]);
    let mut approval = f::needs::approval_row();
    approval.since = Wall::from_nanos(456);
    let person = f::needs::person();
    let without_wait = f::needs::kinds(&[(
        c::ObjectKey::PersonTask(f::INBOX_TASK),
        c::Read::PersonTask { task: f::INBOX_TASK },
        c::ReadValue::PersonTask(Box::new(person)),
    )]);
    let approval_root = approval_needs(&approval);
    for (root, since, why) in [
        (
            &question,
            Some(Wall::EPOCH),
            Some("Reached you because it is an implementation choice, which asks you unless your dial is hands-off."),
        ),
        (
            &proposal_root,
            Some(Wall::from_nanos(123)),
            Some("Reached you because a proposal always waits for whoever may accept it."),
        ),
        (&approval_root, Some(approval.since), None),
        (&without_wait, None, None),
    ] {
        let prompts = shared::need_prompts(root, &w);
        assert_eq!(prompts.len(), 1, "{since:?} {why:?}");
        let prompt = &prompts[0];
        assert_eq!(prompt.since, since);
        assert_eq!(prompt.why.as_deref(), why.map(str::as_bytes));
        let needs = root.pages().needs().needs(root.pages().inbox().unwrap(), root.forge().approvals());
        assert_eq!(prompt.why, shared::why(root, &w, needs[0]));
    }
}

#[test]
fn need_prompts_keep_only_overdue_bounds() {
    use c::{AtBound, waits::Bound};
    let card_due = Wall::from_nanos(123);
    let sign_off_due = Wall::from_nanos(456);
    let mut root = f::needs::bounded_needs(
        "Which parser?",
        b"Parser",
        &[
            Some(Bound::At { at: card_due, then: AtBound::Overdue }),
            Some(Bound::At { at: card_due, then: AtBound::Hold }),
            None,
        ],
    );
    let approval = d::forge::approvals::Row { bound: Some(sign_off_due), ..f::needs::approval_row() };
    f::needs::approvals(&mut root, core::slice::from_ref(&approval), 0);
    let prompts = shared::need_prompts(&root, &f::browser_words());
    let bounds: Vec<_> = prompts.iter().map(|prompt| (prompt.target, prompt.overdue)).collect();
    assert_eq!(
        bounds,
        [
            (shared::NeedTarget::Object(f::needs::object(1)), Some(card_due)),
            (shared::NeedTarget::Object(f::needs::object(2)), None),
            (shared::NeedTarget::Object(f::needs::object(3)), None),
            (shared::NeedTarget::Object(c::ObjectKey::Task(approval.task)), Some(sign_off_due)),
        ]
    );
}

#[test]
fn shared_person_line_names_the_reader_and_waits_only_when_read() {
    use d::pages::team::{Person, Waits};
    let w = Words::english(1, 4096, crate::words::Shell::Browser).expect("English");
    let mut person = Person {
        party: 1,
        you: true,
        name: b"Reader".as_slice().into(),
        role: c::HeldRole::Member,
        waits: None,
        signed: None,
    };
    assert_eq!(shared::person_line(&w, &person), None);
    person.waits = Some(Waits { questions: 2, reviews: 0, proposals: 0, held: 0, person_tasks: 0, cut: false });
    assert_eq!(shared::person_line(&w, &person).as_deref(), Some(b"Two questions wait on you.".as_slice()));
    person.waits.as_mut().expect("read waits").questions = 0;
    assert_eq!(shared::person_line(&w, &person).as_deref(), Some(b"Nothing waits on you.".as_slice()));
    person.you = false;
    person.name = b"Sam".as_slice().into();
    person.waits.as_mut().expect("read waits").reviews = 1;
    assert_eq!(shared::person_line(&w, &person).as_deref(), Some(b"One review waits on Sam.".as_slice()));
}

#[test]
fn shared_finding_refusal_says_full_and_context_free_owners_and_areas() {
    use temper_client_protocol_wire::v1 as w;
    let words = Words::english(1, 4096, crate::words::Shell::Browser).expect("English");
    let full = w::FindingRefusal::Full(w::FindingsFull { count: 128 });
    assert_eq!(shared::finding_refusal(&words, &full).as_ref(), b"the project's findings are full: 128 new");
    let areas = w::FindingRefusal::NoArea(w::FindingAreas {
        areas: List::from_boxed(Box::new([b"tests".as_slice().into(), b"core".as_slice().into()])),
    });
    assert_eq!(shared::finding_refusal(&words, &areas).as_ref(), b"No such area; its areas: tests, core");
    let held =
        w::FindingRefusal::NotYours(w::FindingNotYours { holder: w::Holder::Task(w::HolderTask { number: 41 }) });
    assert_eq!(shared::finding_refusal(&words, &held).as_ref(), b"Not yours: its owner is task 41");
}

const FIRST_REACH_ITEM: u8 = 1; // The reach's `under` index is one-based.

fn kind_reach(kind: Kind, under: u8) -> Reach {
    Reach { kind, class: Class::Ask, reason: Reason::Kind, under, sets: 0, matched: 0, dial: Dial::AsSet, words: None }
}

fn reach_classes(kind: Kind, words: &[u8]) -> Classes {
    Classes {
        items: Box::new([Item { subject: Subject::Kind(kind), words: words.into(), class: Class::Ask, act: None }]),
        sets: Box::default(),
    }
}

#[test]
fn findings_reach_words_name_the_work() {
    use d::pages::needs::Why;
    let w = f::browser_words();
    let root = d::unlinked(&f::domain_limits(), f::SEED);
    let subject = Subject::Kind(Kind::Findings);
    let classes = reach_classes(Kind::Findings, b"small repairs");
    let reach = kind_reach(Kind::Findings, 0);
    for (plural, expected) in [
        (false, "Reached you because it starts work on findings, which asks you unless your dial is hands-off."),
        (true, "These reached you because they start work on findings, which asks you unless your dial is hands-off."),
    ] {
        assert_eq!(
            shared::why_words(&root, &w, &Why::Reach { project: f::PROJECT, reach }, plural).as_deref(),
            Some(expected.as_bytes())
        );
    }
    for (under, object) in
        [(0, "starting work on findings"), (FIRST_REACH_ITEM, "starting work on findings under “small repairs”")]
    {
        assert_eq!(shared::object(&w, subject, under, &classes, c::Budgets::On).as_deref(), Some(object.as_bytes()));
    }
}

#[test]
fn the_why_line_keeps_a_reachs_words_in_both_numbers() {
    use d::pages::needs::Why;
    use skein_lib::Name;
    let root = d::unlinked(&f::domain_limits(), f::SEED);
    let w = f::browser_words();
    let words = Name::from_checked(b"fixes that keep the wire format");
    for (words, class, dial, plural, expected) in [
        (
            words,
            Class::Ask,
            Dial::AsSet,
            false,
            "Reached you because it is an implementation choice under “fixes that keep the wire format”, which asks you unless your dial is hands-off.",
        ),
        (
            None,
            Class::Ask,
            Dial::AsSet,
            false,
            "Reached you because it is an implementation choice, which asks you unless your dial is hands-off.",
        ),
        (
            words,
            Class::Ask,
            Dial::AsSet,
            true,
            "These reached you because they are implementation choices under “fixes that keep the wire format”, which asks you unless your dial is hands-off.",
        ),
        (
            None,
            Class::Ask,
            Dial::AsSet,
            true,
            "These reached you because they are implementation choices, which asks you unless your dial is hands-off.",
        ),
        (
            None,
            Class::Decide,
            Dial::HandsOn,
            false,
            "Reached you because it is an implementation choice, which agents decide, but asks you because your dial is hands-on.",
        ),
    ] {
        let reach = Reach { words, class, dial, ..kind_reach(Kind::Implementation, 2) };
        let why = Why::Reach { project: f::PROJECT, reach };
        assert_eq!(shared::why_words(&root, &w, &why, plural).as_deref(), Some(expected.as_bytes()));
    }
}

#[test]
fn what_allowed_it_uses_the_reachs_words_as_the_findings_rule_or_a_suffix() {
    use skein_lib::Name;
    let w = f::browser_words();
    for (kind, under, words, expected) in [
        (
            Kind::Findings,
            8,
            Name::from_checked(b"routine repairs after landing"),
            "Allowed: routine repairs after landing.",
        ),
        (Kind::Findings, 8, None, "Allowed: starting work on findings."),
        (Kind::Tests, 2, Name::from_checked(b"snapshots only"), "Allowed: test-only changes under “snapshots only”."),
    ] {
        for (class, dial, suffix) in [
            (Class::Decide, Dial::AsSet, ""),
            (Class::Decide, Dial::HandsOff, ""),
            (Class::Ask, Dial::AsSet, ""), // A decided row from before the dial.
            (Class::Ask, Dial::HandsOff, " Your dial is hands-off."),
        ] {
            let reach = Reach { class, dial, words, ..kind_reach(kind, under) };
            let expected = skein_lib::bytes::concat(&[expected.as_bytes(), suffix.as_bytes()]);
            assert_eq!(shared::allowed(&w, &reach, c::Budgets::On).as_deref(), Some(expected.as_ref()));
        }
    }
}

#[test]
fn a_sets_reason_uses_its_recorded_name_or_the_project_fallback() {
    use d::pages::needs::Why;
    let root = f::root_for(d::Address::Home { project: f::PROJECT });
    let w = f::browser_words();
    for (name, expected) in [
        (
            skein_lib::Name::new(b"budgets", skein_lib::Grammar::LowercaseDigitsHyphen),
            "Reached you because it changes budgets, which asks you, whatever your dial.",
        ),
        (None, "Reached you because it changes one of Shop’s path sets, which asks you, whatever your dial."),
    ] {
        let reach =
            Reach { reason: Reason::Set { number: 1, name }, class: Class::MustAsk, ..kind_reach(Kind::Tests, 0) };
        let why = Why::Reach { project: f::PROJECT, reach };
        assert_eq!(shared::why_words(&root, &w, &why, false).as_deref(), Some(expected.as_bytes()));
    }
}

#[test]
fn money_reach_words_disappear_when_budgets_are_off() {
    use d::pages::needs::Why;
    let mut root = f::root_in_project(Some(f::PROJECT));
    let w = f::browser_words();
    let reach = Reach { class: Class::Wait, ..kind_reach(Kind::Money, 0) };
    let subject = Subject::Kind(Kind::Money);
    let classes = Classes::stock();
    for (budgets, object, reason, funds) in [
        (
            c::Budgets::On,
            Some("spending past a budget"),
            Some("Reached you because it spends money past a budget, which always waits for you."),
            Some("Reached you because money past a budget always waits for you."),
        ),
        (c::Budgets::Off, None, None, None),
    ] {
        f::set_fixture_budgets(&mut root, budgets);
        assert_eq!(shared::object(&w, subject, 0, &classes, budgets).as_deref(), object.map(str::as_bytes));
        assert_eq!(
            shared::why_words(&root, &w, &Why::Reach { project: f::PROJECT, reach }, false).as_deref(),
            reason.map(str::as_bytes),
        );
        assert_eq!(shared::why_words(&root, &w, &Why::Funds, false).as_deref(), funds.map(str::as_bytes));
    }
}

#[test]
fn delegation_headings_and_shared_lines_cut_titles_in_both_shells() {
    use skein_ui::{Builder, Role};
    for (title, cut) in f::row_titles() {
        let mut task = f::delegation::change();
        task.chip.title = f::delegation::document(title);
        for words in [f::browser_words(), f::words()] {
            assert_eq!(shared::delegation_line(&task, &words).title.as_ref(), cut);
            for terminal in [false, true] {
                let mut b = Builder::new(&f::tree_limits());
                let mut bindings = crate::bindings::Bindings::new(f::tree_limits().bindings);
                if terminal {
                    crate::cards::delegation::terminal_card(&mut b, &task, &words, &mut bindings);
                } else {
                    crate::cards::delegation::card(&mut b, &task, &words, &mut bindings);
                }
                let tree = b.finish();
                let heading = tree.nodes().iter().find(|node| node.role == Role::Heading { level: 3 }).unwrap();
                assert_eq!(heading.name.as_deref(), Some(cut));
                assert_eq!(f::text(&tree).windows(cut.len()).filter(|bytes| *bytes == cut).count(), 1);
            }
        }
    }
}

#[test]
fn proposal_titles_stay_whole_while_shared_lines_keep_their_cut() {
    let root = f::chat::proposal_root();
    let mut card = root.pages().cards().unwrap().as_slice().first().unwrap().clone();
    for (title, cut) in f::row_titles() {
        let mut page = f::cards::batch_proposal();
        let c::ReadValue::Proposal(proposal) = &mut page else { unreachable!() };
        let c::ProposalAction::Batch(tasks) = &mut proposal.action else { unreachable!() };
        tasks.get_mut(0).unwrap().spec.specification.words =
            f::delegation::document(&skein_lib::bytes::concat(&[title, b"\nThe rest is not the title"]));
        card.page = Some(page);
        assert_eq!(shared::proposal_title(&card).unwrap().as_ref(), title);
        for words in [f::browser_words(), f::words()] {
            assert_eq!(shared::proposal_line(&card, &words).unwrap().as_ref(), cut);
        }
    }
    let mut proposal = f::needs::proposal(c::Proposer::Task(f::INBOX_TASK));
    proposal.action = c::ProposalAction::Settings(Box::new(c::ProposalActionSettings {
        against: 1,
        items: List::with_capacity(0),
        review: None,
        made: None,
    }));
    let title = f::row_titles()[0].0;
    proposal.reason = f::delegation::document(&skein_lib::bytes::concat(&[title, b"\nReason body"]));
    card.page = Some(c::ReadValue::Proposal(Box::new(proposal)));
    assert_eq!(shared::proposal_title(&card).unwrap().as_ref(), title);
    assert_eq!(shared::proposal_line(&card, &f::words()).unwrap().as_ref(), title);
    let c::ReadValue::Proposal(proposal) = card.page.as_mut().unwrap() else { unreachable!() };
    proposal.action = c::ProposalAction::Batch(List::uncapped());
    assert_eq!(shared::proposal_title(&card).unwrap().as_ref(), title);
    assert_eq!(shared::proposal_line(&card, &f::words()).unwrap().as_ref(), title);
    card.page = Some(c::ReadValue::Task(Box::new(f::task::document())));
    assert_eq!(shared::proposal_title(&card), None);
    assert_eq!(shared::proposal_line(&card, &f::words()), None);
    card.page = None;
    assert_eq!(shared::proposal_title(&card), None);
    assert_eq!(shared::proposal_line(&card, &f::words()), None);
}

#[test]
fn result_cards_and_close_delegate_rows_cut_titles_in_both_shells() {
    use skein_ui::{Builder, Role};
    for (title, cut) in f::row_titles() {
        let mut task = f::delegation::change();
        task.chip.title = f::delegation::document(title);
        let result = c::Result {
            raised: c::Text::empty(),
            task: task.chip.clone(),
            ending: c::Ending::Done,
            value: None,
            at: None,
            details: None,
            acts: List::uncapped(),
        };
        let mut parent = f::task::document();
        parent.delegates =
            List::from_boxed(Box::new([c::LiveDelegate { chip: task.chip.clone(), takeover_budget: 0 }]));
        for words in [f::browser_words(), f::words()] {
            let mut b = Builder::new(&f::tree_limits());
            crate::cards::result(&mut b, &result, &words);
            let tree = b.finish();
            assert!(f::find(&tree, Role::Heading { level: 3 }, cut).is_some());
            assert!(skein_lib::bytes::find(&f::text(&tree), cut).is_some());
            let mut b = Builder::new(&f::tree_limits());
            let mut bindings = crate::bindings::Bindings::new(f::tree_limits().bindings);
            crate::confirm::fates(
                &mut b,
                &parent,
                &[c::Operation::Cancel {
                    project: f::PROJECT,
                    task: task.chip.task,
                    reason: f::delegation::text(b"closed"),
                    grace: None,
                }],
                crate::words::Word::CloseTitle,
                &words,
                &mut bindings,
            );
            let tree = b.finish();
            let fate = skein_lib::bytes::concat(&[b"T2 ", cut, b" is cancelled."]);
            assert!(skein_lib::bytes::find(&f::text(&tree), &fate).is_some());
        }
    }
}

#[test]
fn the_chat_switcher_cuts_titles_without_changing_its_destinations() {
    for (title, cut) in f::row_titles() {
        let mut row = f::chats::line();
        row.chip.title = f::delegation::document(title);
        let root = f::chats::listed(&[row], &[], false);
        for words in [f::browser_words(), f::words()] {
            let choices = shared::chats(&root, &words);
            let choice = choices
                .iter()
                .find(|choice| choice.act == Act::Go { address: d::Address::Chat { task: f::chats::TASK } })
                .unwrap();
            assert_eq!(choice.words.as_ref(), cut);
        }
    }
}

#[test]
fn a_follow_prompt_keeps_its_words_wait_and_bound() {
    use f::needs::{FOLLOW_SHORT, FOLLOW_TITLE, approvals_with_follows, follow_need, kinds};
    let mut root = kinds(&[]);
    let row = follow_need();
    approvals_with_follows(&mut root, &[], 0, core::slice::from_ref(&row));
    let prompts = shared::need_prompts(&root, &f::browser_words());
    let [prompt] = prompts.as_ref() else { panic!("one follow prompt: {prompts:?}") };
    assert_eq!(prompt.target, shared::NeedTarget::Object(c::ObjectKey::Task(row.task.unwrap())));
    assert_eq!(prompt.project, Some(row.project));
    assert_eq!(prompt.mark, shared::NeedMark::Other);
    assert_eq!(
        prompt.line.words.as_ref(),
        skein_lib::bytes::concat(&[FOLLOW_TITLE.as_bytes(), b": ", FOLLOW_SHORT.as_bytes()]).as_ref()
    );
    assert_eq!(prompt.since, Some(row.since));
    assert_eq!(prompt.overdue, Some(row.bound));
}

mod waiting {
    use super::{c, d, f, shared};
    use jig_client::{Down, UnlinkedRequest, Watchable};
    use shared::{ChatState, TagForm, WaitingLine};
    use skein_lib::{Env, List, Queue, Time, Token, Wall};
    use temper_client_domain::pages::delegation::{Kind, Tag};

    const ONE: u32 = 1; // One delegate in the chat's chip.
    const THREE: u32 = 3; // One named delegate and two whose documents have not arrived.
    const ZERO: u32 = 0;
    const MADE: Wall = Wall::from_nanos(1_000_000_000);
    const MINUTES_NOW: Wall = Wall::from_nanos(146_000_000_000);
    const NEXT_MINUTE: Wall = Wall::from_nanos(181_000_000_000);
    const QUESTION_TITLE: &[u8] = b"Which run should the fix start from?";
    const PARENT: u64 = f::chat::TASK;
    const CHILD: u64 = f::delegation::CHANGE;
    const ME: u64 = f::chat::PARTY;
    const SOMEONE_ELSE: u64 = 74;

    fn way(name: &[u8]) -> c::WorkRecipes {
        c::WorkRecipes { name: name.into(), source: Box::default(), revision: 1, shown: name.into() }
    }

    fn one(title: &[u8]) -> c::Task {
        let mut delegate = f::delegation::change();
        delegate.project = f::PROJECT;
        delegate.requester = c::Requester::Task(PARENT);
        delegate.chip.title = f::delegation::document(title);
        delegate.made = MADE;
        delegate
    }

    fn question() -> c::Task {
        let mut task = one(QUESTION_TITLE);
        task.recipes = None;
        task.chip.executor = c::ChipExecutor::Party { party: ME };
        f::task::phase(
            &mut task,
            c::ChipPhase::Person { address: c::PersonAddress::Party(ME), taken_by: None, since: None },
        );
        task
    }

    fn env() -> Env<d::Limits> {
        Env { now: Time::ZERO, wall: f::NOW, limits: f::domain_limits() }
    }

    fn watch(out: &Queue<d::Request>, wanted: &Watchable) -> Token {
        out.iter()
            .find_map(|request| {
                if let d::Request::Unlinked {
                    request: UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } },
                } = request
                    && subject == wanted
                {
                    return Some(*watch);
                }
                None
            })
            .expect("fixture watch opened")
    }

    fn chat(count: u32, document: Option<c::Task>) -> d::Domain {
        let (mut root, _, parent_watch) = f::root_at(d::Address::Chat { task: PARENT }, &f::domain_limits());
        let mut parent = f::chat::messaging_task(true);
        parent.chip.details.details.live_delegates = count;
        if count > 0 {
            parent.delegates = List::from_boxed(Box::new([c::LiveDelegate {
                chip: one(b"Pending delegate").chip,
                takeover_budget: 0,
            }]));
        }
        let mut out = Queue::uncapped();
        d::step(
            &mut root,
            &env(),
            d::Event::Client {
                event: jig_client::Event::Up {
                    up: jig_client::Up::Watched {
                        watch: parent_watch.unwrap(),
                        event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(parent))),
                    },
                },
            },
            &mut out,
        );
        if let Some(document) = document {
            let watch = watch(&out, &Watchable::Jig(c::Subject::Task { task: CHILD }));
            f::chat_helpers::deliver_chat(&mut root, watch, c::Delivery::Task(Box::new(document)));
        }
        root
    }

    #[test]
    fn one_named_delegate_supplies_every_part_and_its_whole_line() {
        let words = f::browser_words();
        let mut task = one(b"Agents judge; mechanics\nwait and prove");
        task.recipes = Some(way(b"milestone"));
        let root = chat(ONE, Some(task));
        let line = shared::waiting_line(&root, &words, MINUTES_NOW).unwrap();
        assert_eq!(
            line,
            WaitingLine {
                count: ONE,
                lead: b"Waiting on a milestone".as_slice().into(),
                before: b": ".as_slice().into(),
                title: b"Agents judge; mechanics wait and prove".as_slice().into(),
                after: Box::default(),
                state: Some(b"Running".as_slice().into()),
                yours: false,
                time: Some(b"2 min".as_slice().into()),
                next: Some(NEXT_MINUTE),
            }
        );
        assert_eq!(
            line.whole(&words).as_ref(),
            "Waiting on a milestone: Agents judge; mechanics wait and prove · Running · 2 min".as_bytes()
        );
    }

    #[test]
    fn a_lone_question_flags_and_names_the_persons_answer() {
        let root = chat(ONE, Some(question()));
        let line = shared::waiting_line(&root, &f::words(), MINUTES_NOW).unwrap();
        assert_eq!(
            (line.lead.as_ref(), line.state.as_deref(), line.yours),
            (b"Waiting on your answer".as_slice(), Some(b"waiting on you".as_slice()), true)
        );
    }

    #[test]
    fn several_delegates_count_unnamed_ones_without_state_or_time() {
        let root = chat(THREE, Some(question()));
        let words = f::browser_words();
        let line = shared::waiting_line(&root, &words, MINUTES_NOW).unwrap();
        assert_eq!(
            line.whole(&words).as_ref(),
            b"Waiting on 3: your answer, Which run should the fix start from?, and 2 more"
        );
        assert_eq!((line.state, line.yours, line.time, line.next), (None, false, None, None));
    }

    #[test]
    fn unnamed_delegates_give_only_their_count() {
        let root = chat(ONE, None);
        assert_eq!(
            shared::waiting_line(&root, &f::browser_words(), MINUTES_NOW),
            Some(WaitingLine {
                count: ONE,
                lead: b"Waiting on 1".as_slice().into(),
                before: Box::default(),
                title: Box::default(),
                after: Box::default(),
                state: None,
                yours: false,
                time: None,
                next: None,
            })
        );
    }

    #[test]
    fn the_waiting_line_is_absent_with_no_delegate_count() {
        assert_eq!(shared::waiting_line(&chat(ZERO, None), &f::browser_words(), MINUTES_NOW), None);
    }

    #[test]
    fn seconds_tick_at_the_next_change_from_the_start() {
        const NOW: Wall = Wall::from_nanos(24_000_000_000);
        const NEXT: Wall = Wall::from_nanos(25_000_000_000);
        let (time, next) = shared::since(MADE, NOW, &f::words());
        assert_eq!((time.as_ref(), next), (b"23 s".as_slice(), Some(NEXT)));
    }

    #[test]
    fn tags_take_the_articles_and_question_words_of_their_form() {
        let w = f::browser_words();
        for (tag, me, form, expected) in [
            (Tag::Way(b"goal"), None, TagForm::Row, b"a goal".as_slice()),
            (Tag::Way(b"goal"), None, TagForm::Line, b"a goal"),
            (Tag::Way(b"goal"), None, TagForm::Bare, b"goal"),
            (Tag::Contract(Kind::Approval), None, TagForm::Row, b"an approval"),
            (Tag::Question { party: ME }, Some(ME), TagForm::Row, b"your answer"),
            (Tag::Question { party: ME }, Some(ME), TagForm::Line, b"a question"),
            (Tag::Question { party: ME }, Some(ME), TagForm::Bare, b"question"),
            (Tag::Question { party: ME }, Some(SOMEONE_ELSE), TagForm::Row, b"an answer"),
            (Tag::Task, None, TagForm::Row, b"a task"),
            (Tag::Way(b"g\xffal"), None, TagForm::Row, b"a g?al"),
        ] {
            assert_eq!(shared::tag_words(tag, me, form, &w).as_ref(), expected, "{tag:?}, {form:?}");
        }
    }

    fn row(count: u32, waits_on: c::WaitsOn) -> c::TaskLine {
        let mut line = f::chats::line();
        line.chip.details.details.live_delegates = count;
        line.waits_on = waits_on;
        line
    }

    fn delegate_watch(out: &Queue<d::Request>, requester: c::Requester) -> Token {
        out.iter()
            .find_map(|request| {
                if let d::Request::Unlinked {
                    request:
                        UnlinkedRequest::Down {
                            down: Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. },
                        },
                } = request
                    && query.requester == Some(requester)
                {
                    return Some(*watch);
                }
                None
            })
            .expect("fixture's task query opened")
    }

    fn launchpad(line: &c::TaskLine, delegate: Option<c::TaskLine>) -> d::Domain {
        let (mut root, me_watch, _) = f::root_at(d::Address::Accounts, &f::domain_limits());
        let me = f::chat::messaging_me(root.pages().me(root.client()).unwrap().clone());
        f::deliver_me(&mut root, me_watch, me);
        f::root_event(&mut root, d::Event::Launchpad);
        let mut out = Queue::uncapped();
        d::step(
            &mut root,
            &env(),
            d::Event::Went { place: d::Place::Address(d::Address::Home { project: f::PROJECT }) },
            &mut out,
        );
        let watch = delegate_watch(&out, c::Requester::Person(ME));
        f::chats::deliver_live(&mut root, &env(), &mut out, watch, List::from_boxed(Box::new([line.clone()])));
        if let Some(delegate) = delegate {
            let watch = delegate_watch(&out, c::Requester::Task(line.chip.task));
            f::chats::deliver_live(&mut root, &env(), &mut out, watch, List::from_boxed(Box::new([delegate])));
        }
        root
    }

    fn delegate_line(recipes: Option<c::WorkRecipes>) -> c::TaskLine {
        let mut line = f::chats::line();
        line.chip.task = CHILD;
        line.chip.executor = c::ChipExecutor::Agent { charter: 1, scope: None, kind: None };
        line.requester = c::Requester::Task(PARENT);
        line.recipes = recipes;
        line
    }

    #[test]
    fn a_chat_row_says_the_delegate_tag_or_the_count() {
        let w = f::browser_words();
        for (count, waits_on, delegate, expected) in [
            (ONE, c::WaitsOn::Delegates, Some(delegate_line(Some(way(b"goal")))), b"waiting on a goal".as_slice()),
            (ONE, c::WaitsOn::News, Some(delegate_line(None)), b"waiting on a task"),
            (ONE, c::WaitsOn::News, None, b"waiting on a delegate"),
            (THREE, c::WaitsOn::Delegates, None, b"waiting on 3"),
        ] {
            let line = row(count, waits_on);
            let root = launchpad(&line, delegate);
            let me = root.pages().me(root.client()).unwrap();
            assert_eq!(shared::chat_state(&root, &line, me, &w).as_ref(), expected);
            assert_eq!(shared::chat_state_with_class(&root, &line, me, &w), (expected.into(), ChatState::Idle));
        }
    }

    #[test]
    fn other_chat_row_states_keep_their_words_and_class() {
        const ATTEMPT: u64 = 13;
        let mut working = row(ZERO, c::WaitsOn::Nothing);
        working.chip.details.phase = c::ChipPhase::Active(c::RunStage::Running { attempt: ATTEMPT });
        let mine = row(
            THREE,
            c::WaitsOn::Party { whom: c::Whom::Person(ME), entries: ONE, task: CHILD, kind: c::WaitedFor::Question },
        );
        let mut paused = row(THREE, c::WaitsOn::Delegates);
        f::chat_helpers::pause_chip(&mut paused.chip);
        let mut closed = row(THREE, c::WaitsOn::Delegates);
        closed.ended_at = Some(f::NOW);
        let root = f::ReadPage::new(d::Address::Home { project: f::PROJECT }).root;
        let me = root.pages().me(root.client()).unwrap();
        let w = f::browser_words();
        for (line, words, class) in [
            (working, b"Working".as_slice(), ChatState::Working),
            (mine, b"waiting on you", ChatState::Waiting),
            (paused, b"Paused", ChatState::Idle),
            (closed, b"closed", ChatState::Idle),
        ] {
            assert_eq!(shared::chat_state_with_class(&root, &line, me, &w), (words.into(), class));
        }
    }
}
