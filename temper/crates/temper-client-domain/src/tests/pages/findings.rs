use crate::{
    Address, Domain, Event, Place, Request,
    address::Filter,
    pages::{self, findings::Need},
    tests::fixtures as f,
};
use jig_client::{Down, Up, contract as c};
use skein_lib::{List, Queue, Token, Wall};
use temper_client_protocol_wire::{self as wire, v1 as w};
const TITLE: &[u8] = b"The phone card is clipped";
fn event(root: &mut Domain, event: Event) -> Queue<Request> {
    super::welcome::event(root, event)
}
fn me(projects: u32) -> c::Me {
    let mut me = f::chats::me();
    let mut row = me.projects.get(0).unwrap().clone();
    let mut goal = row.templates.get(0).unwrap().clone();
    goal.number = jig_client::shapes::GOAL;
    goal.tracked = Some(1);
    row.templates = List::from_boxed(Box::new([goal]));
    me.projects = List::with_capacity(projects);
    for project in 1..=projects {
        let mut row = row.clone();
        row.project = project;
        me.projects.push(row).unwrap();
    }
    me
}
type ProjectWatches = Box<[(u32, Token)]>;
fn setup_watches_with(
    projects: u32,
    limits: &crate::Limits,
    filter: Filter,
) -> (Domain, [Token; 2], ProjectWatches, ProjectWatches) {
    let mut root = crate::unlinked(limits, f::SEED);
    let watch = f::start(&mut root, List::with_capacity(0));
    let mut out = super::welcome::deliver(&mut root, watch, c::Delivery::Me(Box::new(me(projects))));
    let mut opening = Queue::uncapped();
    crate::step(
        &mut root,
        &f::env(limits),
        Event::Went { place: Place::Address(Address::Inbox { filter }) },
        &mut opening,
    );
    while let Some(request) = opening.pop() {
        out.push(request);
    }
    let mut watches = List::with_capacity(4);
    let mut decisions = List::with_capacity(4);
    let mut standing = None;
    let mut cards = None;
    for request in &out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request
            && let Some((watch, with_parts)) = crate::tests::documents::inbox_open(down)
        {
            if with_parts {
                cards = Some(watch);
            } else {
                standing = Some(watch);
            }
        }
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Open { watch, subject: jig_client::Watchable::Family { record, .. }, .. },
                },
        } = request
        {
            let watching = wire::decode_watching(&record.bytes, &w::CEILINGS).unwrap();
            if let w::Watch::Findings(subject) = &watching.watch {
                let w::FindingsFilter::Triage(filter) = &subject.filter else { panic!("triage watch") };
                assert_eq!(filter.state, Some(w::FindingState::New));
                assert!(filter.mine);
                watches.push((subject.project, *watch)).unwrap();
            }
            if let w::Watch::Decided(subject) = &watching.watch {
                decisions.push((subject.project, *watch)).unwrap();
            }
        }
    }
    let inbox = [standing.expect("standing inbox watch"), cards.expect("inbox card watch")];
    f::inbox_entries_on(&mut root, &inbox, List::with_capacity(0));
    (root, inbox, watches.into_boxed(), decisions.into_boxed())
}
fn row(number: u32, at: u64) -> w::FindingRow {
    w::FindingRow {
        number,
        at,
        kind: w::FindingKind::Feedback,
        severity: w::Severity::High,
        area: None,
        state: w::FindingState::New,
        title: TITLE.into(),
        holder: w::Holder::Party(w::HolderParty { number: f::PARTY }),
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
    }
}
fn document(project: u32, rows: Box<[w::FindingRow]>, cut: bool) -> w::Findings {
    let holder = row(1, 0).holder.clone();
    w::Findings {
        reds_owed: 0,
        project,
        rows: List::from_boxed(rows),
        areas: List::from_boxed(Box::new([w::AreaRow {
            name: b"view".as_slice().into(),
            words: b"What the person sees".as_slice().into(),
            owner: Some(w::AreaOwner::Party(w::AreaParty { number: f::PARTY })),
            holder: Some(holder.clone()),
        }])),
        triager: None,
        holder,
        cut,
        areas_from: None,
        roles_from: None,
    }
}
fn deliver(root: &mut Domain, watch: Token, document: w::Findings) -> Queue<Request> {
    event(
        root,
        Event::Client {
            event: jig_client::Event::Up {
                up: Up::FamilyDelivered {
                    watch,
                    record: jig_client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: wire::findings(&document),
                    },
                    digest: [0; 32],
                },
            },
        },
    )
}
#[test]
fn team_areas_read_the_findings_document_and_its_triager() {
    use pages::team::{self, HeldArea, HeldAreas, Holder};
    let filter = Filter { project: Some(f::PROJECT), ..Filter::ALL };
    let (mut root, _, watches, _) = setup_watches_with(1, &f::limits(), filter);
    assert_eq!(team::areas(&root, 1), None, "unread is not empty");
    let task = w::Holder::Task(w::HolderTask { number: 40 });
    let person = w::Holder::Party(w::HolderParty { number: 2 });
    let mut parts = document(1, Box::new([]), false);
    parts.areas = List::with_capacity(3);
    for (name, holder) in [(b"tests".as_slice(), Some(task)), (b"core", Some(person)), (b"docs", None)] {
        parts
            .areas
            .push(w::AreaRow {
                name: name.into(),
                words: name.into(),
                owner: Some(w::AreaOwner::Task(w::AreaTask { number: 40 })),
                holder,
            })
            .unwrap();
    }
    parts.triager = Some(w::AreaOwner::Task(w::AreaTask { number: 41 }));
    parts.holder = w::Holder::Task(w::HolderTask { number: 41 });
    deliver(&mut root, watches[0].1, parts.clone());
    assert_eq!(
        team::areas(&root, 1),
        Some(HeldAreas {
            rows: Box::new([
                HeldArea { name: b"tests".as_slice().into(), holder: Some(Holder::Task(40)) },
                HeldArea { name: b"core".as_slice().into(), holder: Some(Holder::Party(2)) },
                HeldArea { name: b"docs".as_slice().into(), holder: None },
            ]),
            triager: Some(Holder::Task(41)),
        })
    );
    assert_eq!(team::areas(&root, 2), None, "documents belong to their project");
    parts.triager = None;
    deliver(&mut root, watches[0].1, parts.clone());
    assert_eq!(team::areas(&root, 1).unwrap().triager, None, "no configured triager, despite fallback holder");
    parts.triager = Some(w::AreaOwner::Role(w::AreaRole { number: 3 }));
    parts.holder = w::Holder::Role(w::HolderRole { number: 3 });
    deliver(&mut root, watches[0].1, parts);
    assert_eq!(team::areas(&root, 1).unwrap().triager, Some(Holder::Role(3)));
}

const GROUP_WORDS: &[u8] = "Three bugs?\nFindings: 2/2 2/8\nGroup: bugs · in temper\nChoice: A".as_bytes();

fn group_page(person: bool, words: &[u8]) -> c::ReadValue {
    let words = c::DocumentText::complete(c::Text::new(words.into(), 512).unwrap());
    if person {
        let c::ReadValue::PersonTask(mut task) = f::acts::person(c::ActKind::Answer) else { panic!("person fixture") };
        task.spec.specification.words = words;
        task.since = Some(Wall::from_nanos(40));
        c::ReadValue::PersonTask(task)
    } else {
        let c::ReadValue::Question(mut question) = f::acts::question() else { panic!("question fixture") };
        question.words = words;
        question.since = Wall::from_nanos(40);
        c::ReadValue::Question(question)
    }
}
fn open_findings(out: &Queue<Request>) -> Option<Token> {
    let mut found = None;
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Open { watch, subject: jig_client::Watchable::Family { record, .. }, .. },
                },
        } = request
            && let w::Watch::Findings(subject) = wire::decode_watching(&record.bytes, &w::CEILINGS).unwrap().watch
            && let w::FindingsFilter::Triage(filter) = subject.filter
            && !filter.mine
        {
            assert_eq!(subject.project, 2);
            assert_eq!(filter.state, Some(w::FindingState::New));
            assert!(found.is_none(), "one open findings watch per project");
            found = Some(*watch);
        }
    }
    found
}
fn group_inbox(limits: &crate::Limits) -> (Domain, [Token; 2]) {
    let (mut root, inbox, _, decisions) = setup_watches_with(2, limits, Filter::ALL);
    for (project, watch) in decisions {
        let document =
            w::Decisions { project, rows: List::with_capacity(0), asked: List::with_capacity(0), cut: false };
        event(
            &mut root,
            Event::Client {
                event: jig_client::Event::Up {
                    up: Up::FamilyDelivered {
                        watch,
                        record: jig_client::Family {
                            family: wire::FORGE,
                            version: wire::CLIENT_VERSION,
                            bytes: wire::decisions(&document),
                        },
                        digest: [0; 32],
                    },
                },
            },
        );
    }
    (root, inbox)
}
fn group_setup(person: bool, words: &[u8]) -> (Domain, [Token; 2], Option<Token>) {
    let (mut root, inbox) = group_inbox(&f::limits());
    let object = if person { c::ObjectKey::PersonTask(f::acts::TASK) } else { f::acts::QUESTION };
    let entries = List::from_boxed(Box::new([f::inbox_entry(object, c::InboxGroup::Questions, 2, 1)]));
    let out = f::inbox_entries_on(&mut root, &inbox, entries);
    let mut open = None;
    for request in &out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Read { read, .. } } } =
            request
        {
            let out = event(
                &mut root,
                Event::Client {
                    event: jig_client::Event::Up {
                        up: Up::ReadDone {
                            read: *read,
                            result: jig_client::Readout::Jig(c::ReadResult::Value(group_page(person, words))),
                        },
                    },
                },
            );
            if let Some(watch) = open_findings(&out) {
                open = Some(watch);
            }
        }
    }
    (root, inbox, open)
}
fn closed(out: &Queue<Request>, token: Token) -> bool {
    for request in out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch } } } =
            request
            && *watch == token
        {
            return true;
        }
    }
    false
}
fn group_need(root: &Domain) -> Need<'_> {
    Need::Existing(pages::needs::Need::Card(root.pages().inbox().unwrap().cards.get(0).unwrap()))
}
fn severity_row(number: u32, at: u64, severity: w::Severity) -> w::FindingRow {
    let mut parts = row(number, at);
    parts.severity = severity;
    parts
}

#[test]
fn groups_watch_whole_questions_hold_then_match_rows_in_line_order() {
    for person in [false, true] {
        let (mut root, inbox, open) = group_setup(person, GROUP_WORDS);
        let open = open.expect("whole question opens project 2's new findings, not mine");
        assert!(!group_need(&root).ready(&root));
        assert!(root.pages().needs().findings().group(group_need(&root)).is_none());
        deliver(
            &mut root,
            open,
            document(
                2,
                Box::new([severity_row(8, 10, w::Severity::Low), severity_row(2, 30, w::Severity::High)]),
                true,
            ),
        );
        let store = root.pages().needs().findings();
        let need = group_need(&root);
        assert!(need.ready(&root));
        let group = store.group(need).unwrap();
        assert_eq!(group.project, 2);
        assert_eq!(&*group.noun, b"bugs");
        assert_eq!(&*group.phrase, b"in temper");
        let [first, second] = group.rows.as_ref() else { panic!("two named rows") };
        assert_eq!((first.number, second.number), (2, 8));
        assert_eq!(group.severity(), w::Severity::High);
        assert_eq!(group.oldest(), Wall::from_nanos(10));
        assert_eq!(need.severity(store), Some(w::Severity::High));
        deliver(
            &mut root,
            open,
            document(
                2,
                Box::new([severity_row(8, 10, w::Severity::Low), severity_row(2, 30, w::Severity::Medium)]),
                false,
            ),
        );
        assert_eq!(group_need(&root).severity(root.pages().needs().findings()), Some(w::Severity::Medium));
        deliver(&mut root, open, document(2, Box::new([severity_row(8, 10, w::Severity::Low)]), false));
        assert_eq!(group_need(&root).severity(root.pages().needs().findings()), Some(w::Severity::Low));
        deliver(&mut root, open, document(2, Box::new([]), false));
        assert!(group_need(&root).ready(&root));
        assert!(root.pages().needs().findings().group(group_need(&root)).is_none());
        assert_eq!(group_need(&root).severity(root.pages().needs().findings()), None);
        let out = f::inbox_entries_on(&mut root, &inbox, List::with_capacity(0));
        assert!(closed(&out, open));
    }
}

fn read_value(root: &mut Domain, read: Token, value: c::ReadValue) -> Queue<Request> {
    event(
        root,
        Event::Client {
            event: jig_client::Event::Up {
                up: Up::ReadDone { read, result: jig_client::Readout::Jig(c::ReadResult::Value(value)) },
            },
        },
    )
}

fn standing_task(number: u64) -> c::Task {
    let mut standing = f::chat::task();
    standing.chip.task = number;
    standing.chip.title = f::chat::document_text(b"Triager");
    standing.chip.executor = c::ChipExecutor::Agent { charter: 1, scope: None, kind: None };
    standing.chip.details.details.executor = c::Executor::Agent { charter: 1 };
    standing.flags.ended_by = c::EndedBy::Standing;
    standing.project = 2;
    standing.requester = c::Requester::Person(f::PARTY);
    standing.priority = None;
    standing.goal = None;
    standing.lineage = List::with_capacity(0);
    standing.lineage_chips = List::with_capacity(0);
    standing
}

#[test]
fn standing_person_groups_read_whole_words_then_open_in_line_order() {
    const STANDING: u64 = 55;
    for cut in [false, true] {
        let mut limits = f::limits();
        limits.client.domain.long_text = 512;
        let (mut root, inbox) = group_inbox(&limits);
        let object = c::ObjectKey::PersonTask(f::acts::TASK);
        let out = f::inbox_entries_on(
            &mut root,
            &inbox,
            List::from_boxed(Box::new([f::inbox_entry(object, c::InboxGroup::PersonTasks, 2, 1)])),
        );
        let mut person_read = None;
        for request in &out {
            if let Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: Down::Read { read, what: jig_client::Readable::Jig(c::Read::PersonTask { task }) },
                    },
            } = request
            {
                assert_eq!(*task, f::acts::TASK);
                assert!(person_read.replace(*read).is_none());
            }
        }
        let read = person_read.expect("the inbox reads its person task");
        let c::ReadValue::PersonTask(mut person) = group_page(true, GROUP_WORDS) else { panic!("person fixture") };
        person.requester = c::Requester::Task(STANDING);
        person.task.details.details.executor = c::Executor::Person(person.address);
        person.spec.specification.words.cut = cut;
        let out = read_value(&mut root, read, c::ReadValue::PersonTask(person));
        let mut open = open_findings(&out);
        let mut whole = None;
        let mut source = None;
        for request in &out {
            if let Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down { down: Down::Read { read, what: jig_client::Readable::Jig(what) } },
            } = request
            {
                if let c::Read::Task { task } = what {
                    assert_eq!(*task, STANDING);
                    source = Some(*read);
                } else if let c::Read::TaskText { task, field, from } = what {
                    assert_eq!((*task, *field, *from), (f::acts::TASK, c::TaskTextField::Specification, 0));
                    whole = Some(*read);
                } else {
                    panic!("unexpected read {what:?}");
                }
            }
        }
        let standing = standing_task(STANDING);
        read_value(
            &mut root,
            source.expect("read the standing requester"),
            c::ReadValue::Task(Box::new(standing.clone())),
        );
        assert_eq!(root.pages().inbox().unwrap().cards.get(0).unwrap().document(), Some(&standing));
        assert_eq!(whole.is_some(), cut);
        if cut {
            assert!(open.is_none(), "cut words must be read whole before watching findings");
            assert!(root.pages().needs().findings().group(group_need(&root)).is_none());
            let out = read_value(
                &mut root,
                whole.unwrap(),
                c::ReadValue::TaskText(Box::new(c::TaskText {
                    task: f::acts::TASK,
                    field: c::TaskTextField::Specification,
                    from: 0,
                    total: u64::try_from(GROUP_WORDS.len()).unwrap(),
                    next: None,
                    text: c::Text::new(GROUP_WORDS.into(), 512).unwrap(),
                })),
            );
            open = open_findings(&out);
        }
        assert!(!group_need(&root).ready(&root), "wait for the project's open findings");
        deliver(
            &mut root,
            open.expect("whole standing question watches open findings"),
            document(
                2,
                Box::new([severity_row(8, 10, w::Severity::Low), severity_row(2, 30, w::Severity::High)]),
                false,
            ),
        );
        let store = root.pages().needs().findings();
        let need = group_need(&root);
        assert!(need.ready(&root));
        let open = root.pages().needs().open(root.pages().inbox().unwrap());
        let [card] = open.as_ref() else { panic!("one open person card") };
        assert_eq!(card.object, object);
        let group = store.group(need).expect("a standing role's person task is a group");
        assert_eq!(group.project, 2);
        assert_eq!(&*group.noun, b"bugs");
        assert_eq!(&*group.phrase, b"in temper");
        let [first, second] = group.rows.as_ref() else { panic!("two findings") };
        assert_eq!((first.number, second.number), (2, 8));
        assert_eq!(need.severity(store), Some(w::Severity::High));
    }
}

#[test]
fn groups_end_or_refuse_to_plain_questions() {
    for (delivered, end) in [
        (false, c::WatchEnd::Closed),
        (false, c::WatchEnd::NotAllowed),
        (true, c::WatchEnd::Closed),
        (true, c::WatchEnd::NotAllowed),
    ] {
        let (mut root, _, open) = group_setup(false, GROUP_WORDS);
        let open = open.unwrap();
        assert!(!group_need(&root).ready(&root));
        if delivered {
            deliver(&mut root, open, document(2, Box::new([row(2, 30)]), false));
            assert!(root.pages().needs().findings().group(group_need(&root)).is_some());
        }
        let out = event(
            &mut root,
            Event::Client { event: jig_client::Event::Up { up: Up::WatchEnded { watch: open, end } } },
        );
        assert!(group_need(&root).ready(&root));
        assert!(root.pages().needs().findings().group(group_need(&root)).is_none());
        assert_eq!(group_need(&root).severity(root.pages().needs().findings()), None);
        assert_eq!(open_findings(&out), None, "no repeated refused watch");
    }
}

#[test]
fn groups_ignore_other_projects_closed_and_missing_rows_and_allow_no_label() {
    let (mut root, _, open) = group_setup(false, b"Q?\nFindings: 2/8 1/2 2/10 2/2\nChoice: A");
    let mut closed = row(8, 5);
    closed.state = w::FindingState::Backlog;
    deliver(&mut root, open.unwrap(), document(2, Box::new([closed, row(2, 30)]), true));
    let group = root.pages().needs().findings().group(group_need(&root)).unwrap();
    assert_eq!(group.rows.len(), 1);
    assert_eq!(group.rows[0].number, 2);
    assert!(group.noun.is_empty());
    assert!(group.phrase.is_empty());
}

#[test]
fn groups_with_no_project_or_watch_or_whole_words_are_plain() {
    let (root, _, _) = group_setup(false, GROUP_WORDS);
    let template = root.pages().inbox().unwrap().cards.get(0).unwrap();
    for project in [None, Some(99)] {
        let mut card = template.clone();
        card.project = project;
        let need = Need::Existing(pages::needs::Need::Card(&card));
        assert!(need.ready(&root));
        assert!(root.pages().needs().findings().group(need).is_none());
    }
    for person in [false, true] {
        let (mut root, _, open) = group_setup(person, GROUP_WORDS);
        let open = open.unwrap();
        deliver(&mut root, open, document(2, Box::new([row(2, 30)]), false));
        let card = root.pages.inbox.as_mut().unwrap().cards.get_mut(0).unwrap();
        if let Some(c::ReadValue::Question(question)) = card.page.as_mut() {
            question.words.cut = true;
        } else if let Some(c::ReadValue::PersonTask(task)) = card.page.as_mut() {
            task.spec.specification.words.cut = true;
        } else {
            panic!("question card");
        }
        let out = event(&mut root, Event::ScreenLeft);
        assert!(group_need(&root).ready(&root));
        assert!(root.pages().needs().findings().group(group_need(&root)).is_none());
        assert!(closed(&out, open));
    }
}
