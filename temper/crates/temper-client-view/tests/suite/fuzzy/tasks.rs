//! Paged census under reordered watch delivery and navigation (client/pages/tasks.md, 1).
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::wildcard_enum_match_arm,
    clippy::arithmetic_side_effects,
    reason = "an ordinary Rust test generates and inspects pages with std collections and iterators"
)]
mod transcript;
use core::ops::Range;
use jig_client::{Down, Readable, Readout, UnlinkedRequest, Up, Watchable, contract as c};
use skein_lib::{Env, List, Queue, Rng, Time, Token, Wall};
use temper_client_domain::{
    self as d, Action, Address, Domain, Event, Place, Request,
    address::TasksView,
    pages::{
        Act,
        tasks::{Phase, RowsState},
    },
};
use temper_client_view_kit as fixture;

const FIRST: u32 = fixture::PROJECT;
const SECOND: u32 = 2;
const PACE: u64 = 2_000_000_000;
const SEEDS: u64 = 96;
const ROWS: u32 = 16;

struct World {
    root: Domain,
    limits: d::Limits,
    now: u64,
    row: c::TaskLine,
    seed: u64,
}

#[derive(Clone, Copy)]
struct Watches {
    summary: Token,
    rows: Token,
}

impl World {
    fn new(seed: u64) -> Self {
        let mut limits = fixture::domain_limits();
        limits.client.domain.rows = ROWS;
        let (mut root, me, _) = fixture::root_at(Address::Accounts, &limits);
        let mut frame = fixture::fixture_me(b"First project");
        let mut second = frame.projects.get(0).expect("first project").clone();
        second.project = SECOND;
        frame.projects = List::from_boxed(Box::new([frame.projects.get(0).expect("fixture fact").clone(), second]));
        fixture::deliver_me(&mut root, me, frame);
        let link =
            jig_client_protocol_link::Limits::new(limits.client.domain, limits.client.exchanges).expect("fixture fact");
        let row =
            jig_client_protocol_link::translate::queries::line(&jig_client_test_records::task_line_record(), &link)
                .expect("Jig task line fixture translates");
        Self { root, limits, now: 0, row, seed }
    }

    fn event(&mut self, event: Event) -> Queue<Request> {
        let mut out = Queue::uncapped();
        let env = Env { now: Time::from_nanos(self.now), wall: Wall::EPOCH, limits: self.limits };
        d::step(&mut self.root, &env, event, &mut out);
        out
    }

    fn fire(&mut self, now: u64) -> Queue<Request> {
        self.now = now;
        let mut out = Queue::uncapped();
        let env = Env { now: Time::from_nanos(now), wall: Wall::EPOCH, limits: self.limits };
        d::fire(&mut self.root, &env, &mut out);
        out
    }

    fn go(&mut self, address: &Address) -> Queue<Request> {
        let out = self.event(Event::Went { place: Place::Address(address.clone()) });
        assert_eq!(self.root.pages().address(), address, "seed {}: the address owns the picks", self.seed);
        out
    }

    fn move_to(&mut self, act: Act, expected: &Address, replace: bool) -> Queue<Request> {
        let out = self.event(Event::Act { action: Action::Pages(act) });
        assert!(
            out.iter().any(|r| match r {
                Request::Show { address, replace: mode } => address == expected && *mode == replace,
                _ => false,
            }),
            "seed {}: the act requests the expected address and history operation",
            self.seed
        );
        assert!(out.iter().all(|r| down(r).is_none()), "the act only requests a move");
        self.go(expected)
    }

    fn same_census(&self, out: &Queue<Request>, watches: Watches) {
        self.quiet(out);
        for request in out {
            match down(request) {
                Some(Down::Close { watch }) => assert!(*watch != watches.summary && *watch != watches.rows),
                Some(Down::Open { subject: Watchable::Jig(c::Subject::Summary { .. }), .. }) => panic!("kept summary"),
                Some(Down::Open { subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. }) => {
                    assert!(query.label.is_some(), "kept census");
                }
                _ => {}
            }
        }
    }

    fn open(&mut self, project: u32, released: Option<Watches>) -> Watches {
        let out = self.go(&Address::Tasks { project, task: None, view: TasksView::all(), raw: false });
        let mut summary = None;
        let mut rows = None;
        let mut closed = Vec::new();
        for request in &out {
            match down(request) {
                Some(Down::Open {
                    watch, subject: Watchable::Jig(c::Subject::Summary { project: subject }), ..
                }) => {
                    assert_eq!(*subject, project, "seed {}", self.seed);
                    assert_eq!(summary.replace(*watch), None, "one summary watch");
                }
                Some(Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. })
                    if query.label.is_none() =>
                {
                    assert_eq!(query.project, Some(project), "seed {}", self.seed);
                    assert_eq!(rows.replace(*watch), None, "one census watch");
                }
                Some(Down::Close { watch }) => closed.push(*watch),
                _ => {}
            }
        }
        let opened = Watches { summary: summary.expect("summary watch"), rows: rows.expect("rows watch") };
        if let Some(old) = released {
            assert!(
                closed.contains(&old.summary) && closed.contains(&old.rows),
                "seed {}: leave closes census watches",
                self.seed
            );
            assert_ne!(old.summary, opened.summary);
            assert_ne!(old.rows, opened.rows);
        }
        self.quiet(&out);
        opened
    }

    fn deliver(&mut self, watch: Token, delivery: c::Delivery) -> Queue<Request> {
        self.event(Event::Client {
            event: jig_client::Event::Up { up: Up::Watched { watch, event: c::WatchEvent::Delivered(delivery) } },
        })
    }

    fn lines(&self, project: u32, numbers: Range<u64>) -> List<c::TaskLine> {
        let mut rows = List::uncapped();
        for number in numbers {
            let mut line = self.row.clone();
            line.project = project;
            line.chip.task = number;
            line.chip.details.details.project = project;
            line.chip.phase = c::Phase::Due;
            line.chip.details.phase = c::ChipPhase::Active(c::RunStage::Due);
            rows.push(line).expect("fixture fact");
        }
        rows
    }

    fn window(&mut self, watch: Token, project: u32, head: Range<u64>) -> Queue<Request> {
        self.deliver(
            watch,
            c::Delivery::Tasks(Box::new(c::Tasks {
                live_tail: None,
                rows: self.lines(project, head),
                more: true,
                ended_mark: 0,
            })),
        )
    }

    fn first_cut(&mut self, watches: Watches, project: u32, head: Range<u64>, count: u32, counts_first: bool) -> Token {
        if counts_first {
            let out = self.deliver(watches.summary, summary(count));
            self.quiet(&out);
        }
        let out = self.window(watches.rows, project, head);
        let first = self.one_read(&out, project, c::PhaseClass::Working, None);
        if !counts_first {
            let out = self.deliver(watches.summary, summary(count));
            self.quiet(&out);
        }
        first
    }

    fn answer(&mut self, read: Token, rows: List<c::TaskLine>, live_after: Option<c::Cursor>) -> Queue<Request> {
        let page = c::TaskPage { live: rows, live_after, ended_mark: 0, ended: c::EndedGroup::None };
        self.event(Event::Client {
            event: jig_client::Event::Up {
                up: Up::ReadDone {
                    read,
                    result: Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(Box::new(page)))),
                },
            },
        })
    }

    fn one_read(&self, out: &Queue<Request>, project: u32, phase: c::PhaseClass, after: Option<&c::Cursor>) -> Token {
        let reads = census_reads(out);
        assert_eq!(reads.len(), 1, "seed {}: exactly one live query in flight", self.seed);
        let (read, query, live, ended) = reads[0];
        assert_eq!((query.project, query.phase, query.order), (Some(project), Some(phase), c::QueryOrder::Number));
        assert_eq!(live.as_ref(), after, "seed {}: next opaque cursor", self.seed);
        assert!(ended.is_none(), "never walk the ended index");
        read
    }

    fn quiet(&self, out: &Queue<Request>) {
        assert!(census_reads(out).is_empty(), "seed {}: unpaced or stale traversal", self.seed);
    }

    fn finish_traversal(
        &mut self,
        mut read: Token,
        project: u32,
        numbers: Range<u64>,
        page_rows: u64,
        migrating: bool,
    ) {
        let mut start = numbers.start;
        let mut out = loop {
            let end = (start + page_rows).min(numbers.end);
            let after =
                (end < numbers.end).then(|| c::Cursor::new(Box::from(end.to_be_bytes()), 8).expect("fixture fact"));
            let out = self.answer(read, self.lines(project, start..end), after.clone());
            let Some(after) = after else { break out };
            read = self.one_read(&out, project, c::PhaseClass::Working, Some(&after));
            start = end;
        };
        for phase in [c::PhaseClass::Waiting, c::PhaseClass::Held, c::PhaseClass::Closing] {
            let read = self.one_read(&out, project, phase, None);
            let mut rows = List::uncapped();
            if migrating && phase == c::PhaseClass::Held {
                // The same task left Working between two phase reads. It counts once.
                let mut row =
                    self.lines(project, numbers.start..numbers.start + 1).get(0).expect("fixture fact").clone();
                row.chip.phase = c::Phase::Held;
                row.chip.details.phase = c::ChipPhase::Held { reason: c::HoldCategory::Stopped, revision: 1 };
                rows.push(row).expect("fixture fact");
            }
            out = self.answer(read, rows, None);
        }
        self.quiet(&out);
        let tasks = self.root.pages().tasks().expect("fixture fact");
        let actual: Vec<_> = tasks.rows().expect("fixture fact").iter().map(|row| row.chip.task).collect();
        assert_eq!(
            actual,
            numbers.collect::<Vec<_>>(),
            "seed {}: no duplicate, missing, or foreign rows after traversal",
            self.seed
        );
    }
}

fn down(request: &Request) -> Option<&Down> {
    if let Request::Unlinked { request: UnlinkedRequest::Down { down } } = request { Some(down) } else { None }
}

type CensusRead<'a> = (Token, &'a c::TaskQuery, &'a Option<c::Cursor>, &'a Option<c::Cursor>);
fn census_reads(out: &Queue<Request>) -> Vec<CensusRead<'_>> {
    out.iter()
        .filter_map(|request| {
            if let Some(Down::Read { read, what: Readable::Jig(c::Read::Tasks { query, live, ended }) }) = down(request)
                && let Some(
                    c::PhaseClass::Working | c::PhaseClass::Waiting | c::PhaseClass::Held | c::PhaseClass::Closing,
                ) = query.phase
            {
                Some((*read, query, live, ended))
            } else {
                None
            }
        })
        .collect()
}

fn summary(queued: u32) -> c::Delivery {
    c::Delivery::Summary(c::ProjectSummary {
        names: List::uncapped(),
        queued,
        idle: 0,
        waiting: 0,
        closing: 0,
        paused: 0,
        stuck: 0,
    })
}

const PERSON: u64 = 19;
const PERSON_WORDS: &[u8] = b"Is this release ready?";
const PERSON_FIELD: c::TaskTextField = c::TaskTextField::Specification;

fn open_person(w: &mut World, watches: Watches, project: u32, view: TasksView) -> Token {
    let out = w.go(&Address::Tasks { project, task: Some(PERSON), view, raw: false });
    w.same_census(&out, watches);
    let watch = out
        .iter()
        .find_map(|request| {
            if let Some(Down::Open { watch, subject: Watchable::Jig(c::Subject::Task { task: PERSON }), .. }) =
                down(request)
            {
                Some(*watch)
            } else {
                None
            }
        })
        .expect("person task document watch");
    let mut task = fixture::task::document();
    task.project = project;
    task.chip.task = PERSON;
    task.chip.details.details.project = project;
    task.chip.executor = c::ChipExecutor::Party { party: PERSON };
    task.chip.details.details.executor = c::Executor::Person(c::PersonAddress::Party(PERSON));
    task.requester = c::Requester::Person(PERSON);
    task.result = None;
    task.chip.details.details.ending = None;
    task.spec.specification.words.cut = true;
    let out = w.deliver(watch, c::Delivery::Task(Box::new(task)));
    w.same_census(&out, watches);
    let detail = w.root.pages().task_detail().expect("selected person task");
    assert_eq!(detail.state(), d::pages::task_detail::State::Live);
    assert!(detail.person_words().is_none());
    assert!(detail.thread().is_none() && detail.output().is_none());
    out.iter()
        .find_map(|request| {
            if let Some(Down::Read {
                read,
                what: Readable::Jig(c::Read::TaskText { task: PERSON, field: PERSON_FIELD, from: 0 }),
            }) = down(request)
            {
                Some(*read)
            } else {
                None
            }
        })
        .expect("person task reads its cut words whole")
}

fn person_reply(w: &mut World, read: Token, words: &[u8]) -> Queue<Request> {
    let bound = u32::try_from(words.len()).expect("fixture bound");
    w.event(Event::Client {
        event: jig_client::Event::Up {
            up: Up::ReadDone {
                read,
                result: Readout::Jig(c::ReadResult::Value(c::ReadValue::TaskText(Box::new(c::TaskText {
                    task: PERSON,
                    field: PERSON_FIELD,
                    from: 0,
                    total: u64::from(bound),
                    next: None,
                    text: c::Text::new(words.into(), bound).expect("fixture words"),
                })))),
            },
        },
    })
}

fn settle_person(w: &mut World, watches: Watches, retired: Token, current: Token) {
    assert_ne!(retired, current, "a new selection does not use a retired exchange");
    let out = person_reply(w, retired, b"Words from the retired selection");
    w.same_census(&out, watches);
    assert_eq!(w.root.pages().task_detail().expect("selected person task").person_words(), None);
    let out = person_reply(w, current, PERSON_WORDS);
    w.same_census(&out, watches);
    assert_eq!(w.root.pages().task_detail().expect("selected person task").person_words(), Some(PERSON_WORDS));
}

fn sweep(seed: u64) {
    let mut cuts = Rng::new(seed ^ 0xc07);
    let mut delivery = Rng::new(seed ^ 0xd311);
    let mut navigation = Rng::new(seed ^ 0x6a7e);
    let total = cuts.between(9, 15);
    let cut = cuts.between(1, total - 1);
    let page_rows = cuts.between(1, 6);
    let next_cut = cuts.between(1, total - 1);
    let mut w = World::new(seed);
    let mut project = FIRST;
    let mut watches = w.open(project, None);
    let count = u32::try_from(total).expect("fixture fact");
    let mut read = w.first_cut(watches, project, 1..1 + cut, count, delivery.chance(500));
    let mut base = 1;
    let move_kind = navigation.below(3);
    let picked = match navigation.below(3) {
        0 => TasksView { kinds: Box::new([b"job".as_slice().into()]), ..TasksView::all() },
        1 => TasksView { states: Box::new([Phase::Queued]), ..TasksView::all() },
        _ => TasksView { kinds: Box::new([b"job".as_slice().into()]), states: Box::new([Phase::Closing]) },
    };
    let picked_list = Address::Tasks { project, task: None, view: picked.clone(), raw: false };
    let out = w.move_to(Act::Go { address: picked_list.clone() }, &picked_list, false);
    w.same_census(&out, watches);
    match move_kind {
        0 => {
            let retired = open_person(&mut w, watches, project, picked.clone());
            let out = w.event(Event::Returned { place: Place::Address(picked_list.clone()) });
            assert_eq!(w.root.pages().address(), &picked_list);
            w.same_census(&out, watches);
            let current = open_person(&mut w, watches, project, picked);
            settle_person(&mut w, watches, retired, current);
            let out = w.go(&picked_list);
            w.same_census(&out, watches);
        }
        1 => {
            let old = read;
            let retired = open_person(&mut w, watches, project, picked);
            let old_watch = watches;
            project = SECOND;
            base = 31;
            watches = w.open(project, Some(old_watch));
            read = w.first_cut(watches, project, base..base + cut, count, delivery.chance(500));
            let current = open_person(&mut w, watches, project, TasksView::all());
            settle_person(&mut w, watches, retired, current);
            assert_ne!(read, old, "seed {seed}: a new project does not reuse an old exchange");
            let out = w.answer(
                old,
                w.lines(FIRST, 1..1 + total),
                Some(c::Cursor::new(b"late".as_slice().into(), 8).expect("fixture fact")),
            );
            w.quiet(&out);
            let out = w.window(old_watch.rows, FIRST, 2..2 + cut);
            w.quiet(&out);
        }
        _ => {}
    }
    w.now = delivery.between(1, PACE - 1);
    let start = base + 1;
    if delivery.chance(500) {
        let out = w.deliver(watches.summary, summary(count + 1));
        w.quiet(&out);
        let out = w.window(watches.rows, project, start..start + next_cut);
        w.quiet(&out);
    } else {
        let out = w.window(watches.rows, project, start..start + next_cut);
        w.quiet(&out);
        let out = w.deliver(watches.summary, summary(count + 1));
        w.quiet(&out);
    }
    w.finish_traversal(read, project, base..base + total, page_rows, true);
    let out = w.fire(PACE - 1);
    w.quiet(&out);
    let out = w.fire(PACE);
    let head = w.one_read(&out, project, c::PhaseClass::Working, None);
    w.finish_traversal(head, project, start..start + total + 1, page_rows, false);
    assert_eq!(w.root.pages().tasks().expect("fixture fact").rows_state(), RowsState::Current, "seed {seed}");
    let out = w.fire(2 * PACE);
    w.quiet(&out);
}

#[test]
fn tasks_census_settles_under_independent_cuts_delivery_order_and_project_moves() {
    for seed in 0..SEEDS {
        sweep(seed);
    }
}

#[test]
fn tasks_raw_replacements_keep_census_paging_and_open_watches() {
    const HEAD: u64 = 1;
    const SELECTED: u64 = 19;
    const MODES: [bool; 4] = [true, false, true, false];
    for seed in 0..SEEDS {
        let mut cuts = Rng::new(seed ^ 0xc07);
        let mut delivery = Rng::new(seed ^ 0xd311);
        let total = cuts.between(9, 15);
        let cut = cuts.between(1, total - 1);
        let page_rows = cuts.between(1, 6);
        let mut w = World::new(seed);
        let watches = w.open(FIRST, None);
        let count = u32::try_from(total).expect("fixture fact");
        let counts_first = delivery.chance(500);
        let read = w.first_cut(watches, FIRST, HEAD..HEAD + cut, count, counts_first);
        let mut detail = Address::Tasks { project: FIRST, task: Some(SELECTED), view: TasksView::all(), raw: false };
        w.go(&detail);
        // The outstanding census read answers between replacements, in either mode.
        let page_after = delivery.below(3);
        for (index, raw) in (0_u64..).zip(MODES) {
            let Address::Tasks { raw: mode, .. } = &mut detail else { panic!("a Tasks detail") };
            *mode = raw;
            let out = w.move_to(Act::TasksRaw, &detail, true);
            assert!(out.iter().all(|r| down(r).is_none()), "seed {seed}: a mode change keeps every handle");
            if index == page_after {
                w.finish_traversal(read, FIRST, HEAD..HEAD + total, page_rows, false);
            }
        }
        // A summary received after the cut schedules another paced pass.
        let expected = if counts_first { RowsState::Current } else { RowsState::CatchingUp };
        assert_eq!(w.root.pages().tasks().expect("fixture fact").rows_state(), expected, "seed {seed}");
    }
}
