use crate::pages::work::{self, Belongs, Card, Change, Facts, Filters, Goal, Item, Landing, Where};
use skein_lib::{List, Set, Wall};

mod attention;

const NOW: u64 = 1_209_600;
const WEEK_AGO: u64 = 604_800;

const fn wall(seconds: u64) -> Wall {
    Wall::from_nanos(seconds.saturating_mul(1_000_000_000))
}

fn list<T: Clone>(items: &[T]) -> List<T> {
    List::from_boxed(items.into())
}

fn facts(goals: &[Goal], changes: &[Change], chats: &[u64]) -> Facts {
    let mut landed_default = List::uncapped();
    let mut seen = Set::with_capacity(u32::try_from(changes.len()).unwrap());
    for change in changes {
        if !seen.insert(change.task).unwrap() {
            continue;
        }
        match change.at {
            Where::Landed { at, default_branch: true } => {
                landed_default
                    .push(Landing {
                        milestone: None,
                        signed: change.signed.clone(),
                        task: change.task,
                        commit: [0xab; 32],
                        at,
                        belongs: change.belongs,
                    })
                    .unwrap();
            }
            Where::Landed { default_branch: false, .. } | Where::Queued { .. } => {}
        }
    }
    Facts {
        known: answered(),
        goals: list(goals),
        changes: list(changes),
        chats: list(chats),
        landed_default,
        ..Facts::default()
    }
}

fn answered() -> work::Known {
    work::Known { goals: true, needs: true, milestones: true, chats: true, changes: true }
}

fn goal(task: u64, live: bool) -> Goal {
    Goal { task, live, milestone: None, ended_at: None }
}

fn queued(task: u64, place: u32, belongs: Belongs) -> Change {
    Change { signed: None, task, at: Where::Queued { place }, belongs }
}

fn landed(task: u64, at: u64, belongs: Belongs) -> Change {
    Change { signed: None, task, at: Where::Landed { at: wall(at), default_branch: true }, belongs }
}

fn card(item: Item, changes: &[u64]) -> Card {
    let mut rows = List::with_capacity(u32::try_from(changes.len()).unwrap());
    for task in changes {
        rows.push(work::Row { task: *task, signed: None }).unwrap();
    }
    Card { item, changes: rows, goals: List::uncapped(), attention: None, reds_owed: 0 }
}

struct Expected {
    in_flight: List<Card>,
    landed: List<u64>,
    filters: Filters,
}

fn work(in_flight: &[Card], landed: &[u64], filters: Filters) -> Expected {
    Expected { in_flight: list(in_flight), landed: list(landed), filters }
}

struct Case {
    name: &'static str,
    facts: Facts,
    wall: Wall,
    want: Expected,
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table compares Work for each placement rule and the whole project")]
fn each_item_is_placed_by_its_own_facts() {
    let cases = [
        Case {
            name: "empty project",
            facts: Facts { known: answered(), ..Facts::default() },
            wall: wall(NOW),
            want: work(&[], &[], Filters::default()),
        },
        Case {
            name: "live goals get cards; ended goals still count",
            facts: facts(&[goal(1, true), goal(2, false)], &[], &[]),
            wall: wall(NOW),
            want: work(&[card(Item::Goal(1), &[])], &[], Filters { goals: 2, ..Filters::default() }),
        },
        Case {
            name: "a live goal's queued change has no card of its own",
            facts: facts(&[goal(1, true)], &[queued(11, 1, Belongs::Goal(1))], &[]),
            wall: wall(NOW),
            want: work(&[card(Item::Goal(1), &[11])], &[], Filters { goals: 1, changes: 1, ..Filters::default() }),
        },
        Case {
            name: "an ended goal's queued change has its own card",
            facts: facts(&[goal(1, false)], &[queued(11, 1, Belongs::Goal(1))], &[]),
            wall: wall(NOW),
            want: work(&[card(Item::Change(11), &[])], &[], Filters { goals: 1, changes: 1, ..Filters::default() }),
        },
        Case {
            name: "an unlisted goal's queued change has its own card",
            facts: facts(&[], &[queued(11, 1, Belongs::Goal(1))], &[]),
            wall: wall(NOW),
            want: work(&[card(Item::Change(11), &[])], &[], Filters { changes: 1, ..Filters::default() }),
        },
        Case {
            name: "a listed chat holds its queued change",
            facts: facts(&[], &[queued(11, 1, Belongs::Chat(1))], &[1]),
            wall: wall(NOW),
            want: work(&[card(Item::Chat(1), &[11])], &[], Filters { changes: 1, chats: 1, ..Filters::default() }),
        },
        Case {
            name: "an unlisted chat's queued change has its own card",
            facts: facts(&[], &[queued(11, 1, Belongs::Chat(1))], &[]),
            wall: wall(NOW),
            want: work(&[card(Item::Change(11), &[])], &[], Filters { changes: 1, ..Filters::default() }),
        },
        Case {
            name: "a queued change belonging to nothing has its own card",
            facts: facts(&[], &[queued(11, 1, Belongs::Nothing)], &[]),
            wall: wall(NOW),
            want: work(&[card(Item::Change(11), &[])], &[], Filters { changes: 1, ..Filters::default() }),
        },
        Case {
            name: "a chat with only old landed work counts without an In flight card",
            facts: facts(&[], &[landed(11, WEEK_AGO - 1, Belongs::Chat(1))], &[1]),
            wall: wall(NOW),
            want: work(&[], &[], Filters { changes: 1, chats: 1, ..Filters::default() }),
        },
        Case {
            name: "an empty chat gets no card",
            facts: facts(&[], &[], &[1, 2]),
            wall: wall(NOW),
            want: work(&[], &[], Filters { ..Filters::default() }),
        },
        Case {
            name: "a goal holds queued changes by place then all its landed changes newest first",
            facts: facts(
                &[goal(1, true)],
                &[
                    landed(14, WEEK_AGO - 1, Belongs::Goal(1)),
                    queued(12, 2, Belongs::Goal(1)),
                    landed(13, NOW, Belongs::Goal(1)),
                    queued(11, 1, Belongs::Goal(1)),
                    landed(15, NOW + 1, Belongs::Goal(1)),
                ],
                &[],
            ),
            wall: wall(NOW),
            want: work(
                &[card(Item::Goal(1), &[11, 12, 15, 13, 14])],
                &[13],
                Filters { goals: 1, changes: 5, ..Filters::default() },
            ),
        },
        Case {
            name: "a chat holds queued changes by place then landed changes newest first",
            facts: facts(
                &[],
                &[
                    landed(14, NOW - 1, Belongs::Chat(1)),
                    queued(12, 2, Belongs::Chat(1)),
                    landed(13, NOW, Belongs::Chat(1)),
                    queued(11, 1, Belongs::Chat(1)),
                ],
                &[1],
            ),
            wall: wall(NOW),
            want: work(
                &[card(Item::Chat(1), &[11, 12, 13, 14])],
                &[13, 14],
                Filters { changes: 4, chats: 1, ..Filters::default() },
            ),
        },
        Case {
            name: "In flight uses each card's own task, never its changes' tasks or queue place",
            facts: facts(
                &[goal(1, true)],
                &[queued(11, 1, Belongs::Goal(1)), queued(12, 3, Belongs::Nothing), queued(13, 2, Belongs::Chat(2))],
                &[2],
            ),
            wall: wall(NOW),
            want: work(
                &[card(Item::Change(12), &[]), card(Item::Chat(2), &[13]), card(Item::Goal(1), &[11])],
                &[],
                Filters { goals: 1, changes: 3, chats: 1 },
            ),
        },
        Case {
            name: "In flight uses the higher task across all three kinds",
            facts: facts(&[goal(3, true)], &[queued(1, 2, Belongs::Nothing), queued(11, 1, Belongs::Chat(2))], &[2]),
            wall: wall(NOW),
            want: work(
                &[card(Item::Goal(3), &[]), card(Item::Chat(2), &[11]), card(Item::Change(1), &[])],
                &[],
                Filters { goals: 1, changes: 2, chats: 1 },
            ),
        },
        Case {
            name: "Landed includes wall",
            facts: facts(&[], &[landed(1, NOW, Belongs::Nothing)], &[]),
            wall: wall(NOW),
            want: work(&[], &[1], Filters { changes: 1, ..Filters::default() }),
        },
        Case {
            name: "Landed includes exactly seven days ago",
            facts: facts(&[], &[landed(1, WEEK_AGO, Belongs::Nothing)], &[]),
            wall: wall(NOW),
            want: work(&[], &[1], Filters { changes: 1, ..Filters::default() }),
        },
        Case {
            name: "Landed excludes one second before the week",
            facts: facts(&[], &[landed(1, WEEK_AGO - 1, Belongs::Nothing)], &[]),
            wall: wall(NOW),
            want: work(&[], &[], Filters { changes: 1, ..Filters::default() }),
        },
        Case {
            name: "Landed excludes the future",
            facts: facts(&[], &[landed(1, NOW + 1, Belongs::Nothing)], &[]),
            wall: wall(NOW),
            want: work(&[], &[], Filters { changes: 1, ..Filters::default() }),
        },
        Case {
            name: "Landed sorts newest first, then lower task",
            facts: facts(
                &[],
                &[
                    landed(1, NOW - 1, Belongs::Nothing),
                    landed(3, NOW, Belongs::Nothing),
                    landed(2, NOW, Belongs::Nothing),
                ],
                &[],
            ),
            wall: wall(NOW),
            want: work(&[], &[2, 3, 1], Filters { changes: 3, ..Filters::default() }),
        },
        Case {
            name: "the week saturates at the epoch",
            facts: facts(&[], &[landed(1, 0, Belongs::Nothing)], &[]),
            wall: wall(1),
            want: work(&[], &[1], Filters { changes: 1, ..Filters::default() }),
        },
        Case {
            name: "the week preserves nanoseconds",
            facts: Facts {
                landed_default: list(&[
                    Landing {
                        milestone: None,
                        signed: None,
                        task: 1,
                        commit: [0xab; 32],
                        at: wall(WEEK_AGO),
                        belongs: Belongs::Nothing,
                    },
                    Landing {
                        milestone: None,
                        signed: None,
                        task: 2,
                        commit: [0xab; 32],
                        at: Wall::from_nanos(wall(WEEK_AGO).as_nanos() + 1),
                        belongs: Belongs::Nothing,
                    },
                ]),
                changes: list(&[
                    Change {
                        signed: None,
                        task: 1,
                        at: Where::Landed { at: wall(WEEK_AGO), default_branch: true },
                        belongs: Belongs::Nothing,
                    },
                    Change {
                        signed: None,
                        task: 2,
                        at: Where::Landed { at: Wall::from_nanos(wall(WEEK_AGO).as_nanos() + 1), default_branch: true },
                        belongs: Belongs::Nothing,
                    },
                ]),
                known: answered(),
                ..Facts::default()
            },
            wall: Wall::from_nanos(wall(NOW).as_nanos() + 1),
            want: work(&[], &[2], Filters { changes: 2, ..Filters::default() }),
        },
        Case {
            name: "first goal row wins, including ended before live",
            facts: facts(&[goal(1, false), goal(1, true)], &[queued(11, 1, Belongs::Goal(1))], &[]),
            wall: wall(NOW),
            want: work(&[card(Item::Change(11), &[])], &[], Filters { goals: 1, changes: 1, ..Filters::default() }),
        },
        Case {
            name: "first live goal row wins over its ended row",
            facts: facts(&[goal(2, true), goal(2, false), goal(1, true)], &[], &[]),
            wall: wall(NOW),
            want: work(
                &[card(Item::Goal(2), &[]), card(Item::Goal(1), &[])],
                &[],
                Filters { goals: 2, ..Filters::default() },
            ),
        },
        Case {
            name: "first change row wins before sorting, including its owner and state",
            facts: facts(&[goal(1, true)], &[queued(11, 2, Belongs::Goal(1)), landed(11, NOW, Belongs::Chat(2))], &[2]),
            wall: wall(NOW),
            want: work(&[card(Item::Goal(1), &[11])], &[], Filters { goals: 1, changes: 1, ..Filters::default() }),
        },
        Case {
            name: "duplicate chat rows count once",
            facts: facts(&[], &[queued(11, 1, Belongs::Chat(2)), queued(12, 2, Belongs::Nothing)], &[2, 2, 3]),
            wall: wall(NOW),
            want: work(
                &[card(Item::Change(12), &[]), card(Item::Chat(2), &[11])],
                &[],
                Filters { goals: 0, changes: 2, chats: 1 },
            ),
        },
        Case {
            name: "task numbers are deduplicated within each kind alone",
            facts: facts(&[goal(1, true)], &[queued(1, 1, Belongs::Chat(1))], &[1]),
            wall: wall(NOW),
            want: work(
                &[card(Item::Goal(1), &[]), card(Item::Chat(1), &[1])],
                &[],
                Filters { goals: 1, changes: 1, chats: 1 },
            ),
        },
        milestone_project(true),
        milestone_project(false),
        Case {
            name: "an undrawn milestone leaves its live goal a card",
            facts: facts(&[Goal { milestone: Some(100), ..goal(3, true) }], &[], &[]),
            wall: wall(NOW),
            want: work(&[card(Item::Goal(3), &[])], &[], Filters { goals: 1, ..Filters::default() }),
        },
        whole_project(),
    ];
    for case in cases {
        let before = case.facts.clone();
        let got = work::place(&case.facts, case.wall);
        assert_eq!(got.in_flight, case.want.in_flight, "{}", case.name);
        assert_eq!(got.filters, case.want.filters, "{}", case.name);
        let mut tasks = List::uncapped();
        for row in &got.landed {
            tasks.push(row.change).unwrap();
        }
        assert_eq!(tasks.as_slice(), case.want.landed.as_slice(), "{}", case.name);
        assert_eq!(case.facts, before, "{} leaves its facts alone", case.name);
    }
}

fn milestone_project(live: bool) -> Case {
    let mut facts = facts(
        &[
            Goal { milestone: Some(100), ..goal(5, true) },
            Goal { milestone: Some(100), ..goal(3, true) },
            Goal { milestone: Some(100), ..goal(4, false) },
            goal(99, true),
            goal(101, true),
        ],
        &[queued(1, 1, Belongs::Goal(3)), landed(2, NOW, Belongs::Goal(3))],
        &[],
    );
    facts.milestones = list(&[work::Milestone { task: 100, live, ended_at: None }]);
    let mut milestone = card(Item::Milestone(100), &[]);
    milestone.goals = list(&[
        work::GoalLine { task: 3, changes: card(Item::Goal(3), &[1]).changes },
        work::GoalLine { task: 5, changes: List::uncapped() },
    ]);
    Case {
        name: if live {
            "live milestone holds its goals and only their queued changes, placed by its own task"
        } else {
            "ended milestone leaves live goals their own cards"
        },
        facts,
        wall: wall(NOW),
        want: work(
            if live {
                list(&[card(Item::Goal(101), &[]), milestone, card(Item::Goal(99), &[])]).into_boxed()
            } else {
                list(&[
                    card(Item::Goal(101), &[]),
                    card(Item::Goal(99), &[]),
                    card(Item::Goal(5), &[]),
                    card(Item::Goal(3), &[1, 2]),
                ])
                .into_boxed()
            }
            .as_ref(),
            &[2],
            Filters { goals: 5, changes: 2, ..Filters::default() },
        ),
    }
}

// The whole story's work.html: two goals, an independent change, and a chat.
fn whole_project() -> Case {
    Case {
        name: "the whole small project",
        facts: facts(
            &[goal(1, true), goal(2, true)],
            &[
                queued(11, 1, Belongs::Goal(1)),
                queued(12, 3, Belongs::Nothing),
                queued(13, 2, Belongs::Chat(3)),
                landed(14, NOW - 20, Belongs::Goal(1)),
                landed(15, NOW - 10, Belongs::Goal(2)),
                landed(16, NOW, Belongs::Nothing),
                landed(17, NOW - 30, Belongs::Chat(3)),
                landed(18, WEEK_AGO - 1, Belongs::Goal(2)),
                landed(19, WEEK_AGO - 2, Belongs::Nothing),
            ],
            &[3, 4, 5],
        ),
        wall: wall(NOW),
        want: work(
            &[
                card(Item::Change(12), &[]),
                card(Item::Chat(3), &[13, 17]),
                card(Item::Goal(2), &[15, 18]),
                card(Item::Goal(1), &[11, 14]),
            ],
            &[16, 15, 14, 17],
            Filters { goals: 2, changes: 9, chats: 1 },
        ),
    }
}

use crate::{Address, Domain, Event, Place, Request, tests::fixtures as f};
use jig_client::{Down, Readable, Readout, Up, Watchable, contract as c};
use skein_lib::{Queue, Token};
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record},
};

const GOALS_LABEL: u32 = 8;
const MILESTONES_LABEL: u32 = 9;

struct Fixture {
    root: Domain,
    out: Queue<Request>,
    me: Token,
    roots: Option<Token>,
    ways: Option<Token>,
    goals: Token,
    chats: Token,
    changes: Token,
    needs: Token,
    milestones: Option<Token>,
    approvals: Token,
}
impl Fixture {
    fn new() -> Self {
        Self::open(false)
    }
    fn open(with_milestones: bool) -> Self {
        Self::at(with_milestones, Address::Goals { project: f::PROJECT, filter: crate::GoalsFilter::All })
    }
    fn at(with_milestones: bool, address: Address) -> Self {
        let mut root = crate::unlinked(&work_limits(), f::SEED);
        let watch = f::start(&mut root, List::uncapped());
        let mut me = f::chats::me();
        let project = me.projects.get_mut(0).unwrap();
        let mut template = project.templates.get(0).unwrap().clone();
        template.number = jig_client::shapes::GOAL;
        template.tracked = Some(1);
        template.label = GOALS_LABEL;
        let chat = project.templates.get(0).unwrap().clone();
        let mut milestone = template.clone();
        milestone.number = crate::milestones::TEMPLATE;
        milestone.label = MILESTONES_LABEL;
        project.templates = if with_milestones { list(&[chat, template, milestone]) } else { list(&[chat, template]) };
        let mut initial = super::welcome::deliver(&mut root, watch, c::Delivery::Me(Box::new(me)));
        let approvals = crate::tests::approvals::opening(&initial).expect("session approvals");
        let mut out = super::welcome::event(&mut root, Event::Went { place: Place::Address(address) });
        let mut roots = None;
        let mut ways = None;
        let mut goals = None;
        let mut chats = None;
        let mut changes = None;
        let mut needs = None;
        let mut milestones = None;
        for request in &out {
            if let Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } },
            } = request
            {
                match subject {
                    Watchable::Jig(c::Subject::Tasks { query, .. }) => {
                        if query.work_roots {
                            roots = Some(*watch);
                        } else if query.label == Some(MILESTONES_LABEL) {
                            milestones = Some(*watch);
                        } else if query.tracked == Some(true) {
                            goals = Some(*watch);
                        } else {
                            chats = Some(*watch);
                        }
                    }
                    Watchable::Family { .. } => {
                        if Some(subject.clone()) == crate::forge::changes::watch(f::PROJECT, &f::limits().forge) {
                            changes = Some(*watch);
                        } else if Some(subject.clone())
                            == crate::pages::project_ways::watch(f::PROJECT, &f::limits().forge)
                        {
                            ways = Some(*watch);
                        }
                    }
                    Watchable::Jig(c::Subject::Inbox { project: Some(f::PROJECT), .. }) => {
                        assert!(needs.replace(*watch).is_none(), "one project needs watch");
                    }
                    Watchable::Jig(_) => {}
                }
            }
        }
        while let Some(request) = initial.pop() {
            out.push(request);
        }
        Self {
            root,
            out,
            me: watch,
            roots,
            ways,
            goals: goals.unwrap_or(Token::new(0)),
            chats: chats.unwrap_or(Token::new(0)),
            changes: changes.unwrap(),
            needs: needs.unwrap(),
            milestones,
            approvals,
        }
    }
    fn up(&mut self, up: Up) {
        let mut out = super::welcome::event(&mut self.root, Event::Client { event: jig_client::Event::Up { up } });
        while let Some(request) = out.pop() {
            self.out.push(request);
        }
    }
    fn answer(&mut self, read: Token, value: c::ReadValue) {
        self.up(Up::ReadDone { read, result: Readout::Jig(c::ReadResult::Value(value)) });
    }
    fn live(&mut self, watch: Token, rows: &[c::TaskLine]) {
        self.live_at(watch, rows, 0);
    }
    fn live_at(&mut self, watch: Token, rows: &[c::TaskLine], ended_mark: u64) {
        self.up(Up::Watched {
            watch,
            event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
                live_tail: None,
                ended_mark,
                rows: list(rows),
                more: false,
            }))),
        });
    }
    fn offer_ways(&mut self, project: u32) {
        self.up(Up::FamilyDelivered {
            watch: self.ways.expect("ways watch"),
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::ways_panel(&temper_fixtures::client_documents::offered_ways(
                    project,
                    &[b"goal", b"gather"],
                )),
            },
            digest: [0; 32],
        });
    }
    fn lists(&mut self) {
        self.lists_answering_needs(true);
    }
    fn lists_answering_needs(&mut self, needs: bool) {
        let mut ended_goal = super::chats::chat_line();
        ended_goal.chip.task = 2;
        ended_goal.last_activity = wall(20);
        let mut live_goal = ended_goal.clone();
        live_goal.chip.task = 1;
        live_goal.last_activity = wall(10);
        self.live(self.goals, &[live_goal]);
        let mut chat = super::chats::chat_line();
        chat.chip.task = 3;
        chat.last_activity = wall(30);
        chat.parts = list(&[super::chats::document_part(Some(b"Draft"))]);
        self.live(self.chats, &[chat.clone()]);
        let mut reads = List::uncapped();
        for request in &self.out {
            if let Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Jig(what) } },
            } = request
            {
                reads.push((*read, what.clone())).unwrap();
            }
        }
        for (read, what) in reads.into_boxed() {
            if let c::Read::Tasks { query, .. } = what {
                let rows = match query.label {
                    Some(MILESTONES_LABEL) => List::with_capacity(0),
                    Some(GOALS_LABEL) => list(&[ended_goal.clone()]),
                    _ => list(&[chat.clone()]),
                };
                self.answer(
                    read,
                    c::ReadValue::Tasks(Box::new(c::TaskPage {
                        ended_mark: 0,
                        live: List::uncapped(),
                        live_after: None,
                        ended: c::EndedGroup::Rows { rows, after: None, cut: false },
                    })),
                );
            } else if let c::Read::Notes { .. } | c::Read::Inbox { .. } = what {
                panic!("Work rows read no notes or inbox pages");
            }
        }
        if needs {
            self.up(Up::WatchEnded { watch: self.needs, end: c::WatchEnd::NotAllowed });
        }
    }
    fn panel(&mut self) -> w::ChangesPanel {
        let mut queued = List::with_capacity(4);
        for task in 11..=14 {
            queued
                .push(w::ChangesQueued {
                    goal: if task == 11 { Some(origin(1)) } else { None },
                    chat: if task == 12 { Some(origin(3)) } else { None },
                    milestone: None,
                    task,
                    title: b"Change".as_slice().into(),
                    ready_since: wall(40).as_nanos(),
                    checks_since: None,
                })
                .unwrap();
        }
        let panel = w::ChangesPanel {
            catching_up: None,
            landed_default: List::with_capacity(0),
            landed_default_more: 0,
            landed_signoffs: None,
            project: f::PROJECT,
            landing: b"main".as_slice().into(),
            queues: list(&[w::ChangesQueue {
                batch: List::with_capacity(0),
                waiting: 0,
                home: false,
                way: w::Way::Queue,
                in_flight: None,
                repository: b"owner/repo".as_slice().into(),
                branch: b"main".as_slice().into(),
                red: false,
                changes: queued,
            }]),
            more: 0,
            landed: list(&[w::ChangesLanded {
                work: None,
                goal: Some(origin(1)),
                chat: None,
                milestone: None,
                signed: List::with_capacity(8),
                commit: [0xab; 32],
                default_branch: true,
                task: 15,
                title: b"Landed".as_slice().into(),
                at: wall(NOW).as_nanos(),
            }]),
            landed_more: 0,
            attending: List::with_capacity(0),
            attending_more: 0,
        };
        self.deliver_panel(&panel);
        panel
    }
    fn deliver_panel(&mut self, panel: &w::ChangesPanel) {
        let bytes = wire::changes_panel(panel);
        let digest = skein_lib::sha256::digest(&bytes);
        self.up(Up::FamilyDelivered {
            watch: self.changes,
            record: jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
            digest,
        });
    }
}

#[test]
fn facts_gather_answered_lists_and_each_kind_and_owner() {
    let mut fixture = Fixture::new();
    assert!(!work::facts(&fixture.root, f::PROJECT).unwrap().known.all(), "unread");
    fixture.lists();
    assert!(!work::facts(&fixture.root, f::PROJECT).unwrap().known.all(), "changes unread");
    fixture.panel();
    for request in &fixture.out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down { down: Down::Read { what: Readable::Jig(c::Read::Task { .. }), .. } },
        } = request
        {
            panic!("changes need no task reads");
        }
    }
    let facts = work::facts(&fixture.root, f::PROJECT).expect("all lists answered");
    assert_eq!(facts.goals, list(&[goal(1, true), goal(2, false)]));
    assert_eq!(facts.chats, list(&[3]), "live/closed duplicate kept once");
    for (task, expected) in [
        (11, Belongs::Goal(1)),
        (12, Belongs::Chat(3)),
        (13, Belongs::Nothing),
        (14, Belongs::Nothing),
        (15, Belongs::Goal(1)),
    ] {
        let mut found = None;
        for row in &facts.changes {
            if row.task == task {
                found = Some(row);
            }
        }
        let found = found.unwrap();
        assert_eq!(found.belongs, expected, "task {task}");
        if task == 15 {
            assert_eq!(found.at, Where::Landed { at: wall(NOW), default_branch: true });
        } else {
            assert_eq!(found.at, Where::Queued { place: u32::try_from(task - 10).unwrap() });
        }
    }
    assert_eq!(work::facts(&fixture.root, 99), None);
}

#[test]
fn a_filter_is_shown_by_its_count() {
    use work::Shown;
    for (counts, expected) in [
        (Filters::default(), Shown { goals: false, changes: false, chats: false }),
        (Filters { goals: 1, changes: 0, chats: 0 }, Shown { goals: true, changes: false, chats: false }),
        (Filters { goals: 0, changes: 1, chats: 0 }, Shown { goals: false, changes: true, chats: false }),
        (Filters { goals: 0, changes: 0, chats: 1 }, Shown { goals: false, changes: false, chats: true }),
    ] {
        assert_eq!(work::shown(&counts), expected);
    }
}

fn work_limits() -> crate::Limits {
    let mut limits = f::limits();
    // Work opens three lists, their provenance and reports at once.
    limits.client.domain.handles = 64;
    limits.client.domain.reads = 32;
    limits.client.exchanges = 32;
    limits
}

#[test]
fn refused_or_ended_lists_answer_with_no_rows() {
    for reason in [c::WatchEnd::NotAllowed, c::WatchEnd::SubjectEnded] {
        let mut fixture = Fixture::new();
        let mut reads = List::uncapped();
        for request in &fixture.out {
            if let Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: Down::Read { read, what: Readable::Jig(c::Read::Tasks { .. }) },
                    },
            } = request
            {
                reads.push(*read).unwrap();
            }
        }
        for read in reads.into_boxed() {
            fixture.up(Up::ReadDone { read, result: Readout::Jig(c::ReadResult::None(c::ReadNone::Unreachable)) });
        }
        for watch in [fixture.goals, fixture.needs, fixture.chats, fixture.changes] {
            fixture.up(Up::WatchEnded { watch, end: reason });
        }
        let facts = work::facts(&fixture.root, f::PROJECT).unwrap();
        assert!(facts.known.all());
        let placed = work::place(&facts, wall(NOW));
        assert!(placed.known);
        assert!(placed.in_flight.is_empty());
        assert!(placed.landed.is_empty());
        assert_eq!(placed.filters, Filters::default());
    }
}
#[test]
fn brief_history_groups_goals_but_keeps_chat_and_unread_changes() {
    let mut facts = Facts { known: answered(), ..Facts::default() };
    for (task, at, belongs) in [
        (22, NOW - 10_800, Belongs::Goal(7)),
        (30, NOW - 7_200, Belongs::Chat(9)),
        (21, NOW - 3_600, Belongs::Goal(7)),
        (40, NOW - 7_200, Belongs::Nothing),
        (21, NOW - 3_600, Belongs::Goal(7)),
        (50, WEEK_AGO, Belongs::Nothing),
        (51, WEEK_AGO - 1, Belongs::Nothing),
        (52, NOW + 1, Belongs::Goal(8)),
    ] {
        facts
            .landed_default
            .push(Landing {
                milestone: None,
                signed: None,
                task,
                at: wall(at),
                commit: [u8::try_from(task).unwrap(); 32],
                belongs,
            })
            .unwrap();
    }
    for (task, at, belongs, default_branch) in [
        (21, WEEK_AGO - 1, Belongs::Goal(7), false),
        (22, WEEK_AGO, Belongs::Goal(7), false),
        (21, NOW, Belongs::Goal(7), false),
        (23, NOW, Belongs::Goal(7), true),
        (24, WEEK_AGO - 1, Belongs::Goal(7), false),
        (25, NOW + 1, Belongs::Goal(7), false),
        (26, NOW, Belongs::Chat(9), false),
        (27, NOW, Belongs::Nothing, false),
    ] {
        facts
            .changes
            .push(Change { signed: None, task, at: Where::Landed { at: wall(at), default_branch }, belongs })
            .unwrap();
    }
    let got = work::place(&facts, wall(NOW));
    assert_eq!(
        got.landed.as_slice(),
        &[
            work::Landed {
                milestone: None,
                signed: None,
                item: Item::Goal(7),
                change: 21,
                at: wall(NOW - 3_600),
                commit: [21; 32]
            },
            work::Landed {
                milestone: None,
                signed: None,
                item: Item::Change(30),
                change: 30,
                at: wall(NOW - 7_200),
                commit: [30; 32]
            },
            work::Landed {
                milestone: None,
                signed: None,
                item: Item::Change(40),
                change: 40,
                at: wall(NOW - 7_200),
                commit: [40; 32]
            },
            work::Landed {
                milestone: None,
                signed: None,
                item: Item::Change(50),
                change: 50,
                at: wall(WEEK_AGO),
                commit: [50; 32]
            },
        ]
    );
    assert_eq!(got.filters.changes, 7, "default-branch history adds no filter rows");
}

#[test]
fn signed_names_the_reader_members_and_unlisted_parties() {
    for (parties, words) in [
        (b"".as_slice(), None),
        (&[1], Some("signed by you")),
        (&[5, 1], Some("signed by you and Sam")),
        (&[1, 5, 6], Some("signed by you, Sam and Kit")),
        (&[5, 9], Some("signed by Sam and one other")),
        (&[9, 10], Some("signed by two others")),
        (&[7], Some("signed by login")),
        (&[5, 6, 9, 10], Some("signed by Sam, Kit and two others")),
        (&[9, 10, 11, 12, 13, 14, 15, 16, 17, 18], Some("signed by 10 others")),
    ] {
        let mut signers = List::uncapped();
        for party in parties {
            let name = match party {
                5 => Some(b"Sam".as_slice()),
                6 => Some(b"Kit".as_slice()),
                7 => Some(b"login".as_slice()),
                _ => None,
            };
            signers.push(signer(u64::from(*party), name)).unwrap();
        }
        let words = match words {
            Some(words) => Some(words.as_bytes()),
            None => None,
        };
        assert_eq!(work::signed(1, signers.as_slice()).as_deref(), words);
    }
}

#[test]
fn landed_rows_keep_their_own_signers_on_cards_and_the_newest_goal_landing() {
    let mut old = landed(11, NOW - 2, Belongs::Goal(1));
    old.signed = Some(b"signed by Sam".as_slice().into());
    let mut newest = landed(12, NOW - 1, Belongs::Goal(1));
    newest.signed = Some(b"signed by you".as_slice().into());
    let mut chat_change = landed(13, NOW, Belongs::Chat(3));
    chat_change.signed = Some(b"signed by Kit".as_slice().into());
    let placed = work::place(
        &facts(&[goal(1, true)], &[old, newest, chat_change, queued(14, 1, Belongs::Chat(3))], &[3]),
        wall(NOW),
    );
    assert_eq!(placed.landed.get(1).unwrap().signed.as_deref(), Some(b"signed by you".as_slice()));
    assert_eq!(placed.landed.get(0).unwrap().signed.as_deref(), Some(b"signed by Kit".as_slice()));
    let goal_rows = &placed.in_flight.get(1).unwrap().changes;
    assert_eq!(goal_rows.get(0).unwrap().signed.as_deref(), Some(b"signed by you".as_slice()));
    assert_eq!(goal_rows.get(1).unwrap().signed.as_deref(), Some(b"signed by Sam".as_slice()));
    let chat_rows = &placed.in_flight.get(0).unwrap().changes;
    assert_eq!(chat_rows.get(0).unwrap().signed, None, "queued");
    assert_eq!(chat_rows.get(1).unwrap().signed.as_deref(), Some(b"signed by Kit".as_slice()));
}

#[test]
fn facts_name_signers_from_rows_independently_of_the_rails_project_read() {
    for answer in 0_u32..4 {
        let mut fixture = Fixture::new();
        fixture.lists();
        let mut panel = fixture.panel();
        let mut row = panel.landed.get(0).unwrap().clone();
        row.goal = Some(origin(1));
        row.milestone = Some(origin(100));
        row.signed = list(&[w::ChangesSigned { name: Some(b"Sam".as_slice().into()), party: 5, head: [1; 32], at: 0 }]);
        let row = row;
        panel.landed = list(core::slice::from_ref(&row));
        panel.landed_default = list(&[row]);
        let panel = panel;
        fixture.up(Up::FamilyDelivered {
            watch: fixture.changes,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::changes_panel(&panel),
            },
            digest: [0; 32],
        });
        let mut reads = List::uncapped();
        for request in &fixture.out {
            if let Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: Down::Read { read, what: Readable::Jig(c::Read::Project { project }) },
                    },
            } = request
            {
                assert_eq!(*project, f::PROJECT);
                reads.push(*read).unwrap();
            }
        }
        assert_eq!(reads.len(), 1, "the rail's read serves Work, with no second read");
        let read = *reads.get(0).unwrap();
        if answer == 1 {
            let mut project = super::team::project(
                Box::new([super::team::member(5, c::PartyKind::Person, b"Different", c::HeldRole::Member)]),
                false,
            );
            project.number = f::PROJECT;
            fixture.answer(read, c::ReadValue::Project(Box::new(project)));
        } else if answer == 2 {
            fixture.up(Up::ReadDone { read, result: Readout::Jig(c::ReadResult::None(c::ReadNone::Refused)) });
        } else if answer == 3 {
            fixture.up(Up::ReadDone { read, result: Readout::Limit });
        }
        let facts = work::facts(&fixture.root, f::PROJECT).unwrap();
        let expected = Some(b"signed by Sam".as_slice());
        assert_eq!(
            facts.landed_default.get(0).unwrap().milestone,
            Some(work::LandedMilestone { task: 100, name: b"Store shape".as_slice().into(), completed: None })
        );
        assert_eq!(facts.changes.get(4).unwrap().signed.as_deref(), expected, "card fact, answer {answer}");
        assert_eq!(facts.landed_default.get(0).unwrap().signed.as_deref(), expected, "landed fact, answer {answer}");
    }
}

fn origin(task: u64) -> w::ChangeFrom {
    w::ChangeFrom { task, title: b"Store shape".as_slice().into() }
}
fn signer(party: u64, name: Option<&[u8]>) -> w::ChangesSigned {
    w::ChangesSigned {
        party,
        name: match name {
            Some(name) => Some(name.into()),
            None => None,
        },
        head: [1; 32],
        at: 0,
    }
}

#[test]
fn in_flight_waits_for_the_project_needs_watch_and_accepts_refusal() {
    let mut fixture = Fixture::new();
    fixture.lists_answering_needs(false);
    fixture.panel();
    let facts = work::facts(&fixture.root, f::PROJECT).unwrap();
    assert!(!facts.known.needs);
    assert!(work::place(&facts, wall(NOW)).in_flight.is_empty());
    fixture.up(Up::WatchEnded { watch: fixture.needs, end: c::WatchEnd::NotAllowed });
    let facts = work::facts(&fixture.root, f::PROJECT).unwrap();
    assert!(facts.known.needs);
    let work = work::place(&facts, wall(NOW));
    assert!(work.in_flight.as_slice().contains(&card(Item::Goal(1), &[11, 15])));
    assert!(work.known);
}

#[test]
fn too_large_project_needs_answer_work_without_leaving_the_watch() {
    let mut fixture = Fixture::new();
    fixture.lists_answering_needs(false);
    fixture.panel();
    fixture.out.clear();
    assert!(!work::facts(&fixture.root, f::PROJECT).unwrap().known.needs);

    let watch = fixture.needs;
    fixture.up(Up::Watched {
        watch,
        event: c::WatchEvent::TooLarge {
            refused: c::TooLarge { field: "Owned.record", bound: 1024 },
            digest: Some([1; 32]),
        },
    });
    assert!(work::facts(&fixture.root, f::PROJECT).unwrap().known.needs);
    for request in &fixture.out {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch: closed } },
        } = request
        {
            assert_ne!(*closed, watch, "the refusal must not close the project-needs watch");
        }
    }

    let inbox = super::goals::inbox_with_selection(&[(c::ObjectKey::PersonTask(1), &[1])]);
    fixture.up(Up::Watched {
        watch,
        event: c::WatchEvent::Document { value: c::Delivery::Inbox(Box::new(inbox)), digest: [2; 32] },
    });
    let goals = fixture.root.pages().goals().expect("Work's goals");
    assert!(goals.needs_known());
    assert!(goals.needs_person(1), "the later inbox fills the project's selection");
}

#[test]
fn busy_live_goals_use_the_same_milestone_as_goals_groups() {
    let (mut root, limits, goals, milestones) = super::milestones::opened_project();
    let mut out = Queue::uncapped();
    let mut child = super::goals::line(200, wall(10));
    let mut milestone = super::goals::line(100, wall(10));
    milestone.parts = list(&[temper_fixtures::milestones::part(
        None,
        w::MilestoneTotals {
            task: 100,
            done: 0,
            failed: 0,
            closed: 0,
            live: 1,
            ended: None,
            last_landing: None,
            spent: 0,
            reds: 0,
        },
        &[(child.clone(), None)],
        0,
    )]);
    let mut deliver = |watch, row: &c::TaskLine| {
        crate::step(
            &mut root,
            &f::env(&limits),
            Event::Client {
                event: jig_client::Event::Up {
                    up: Up::Watched {
                        watch,
                        event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
                            live_tail: None,
                            ended_mark: 0,
                            rows: list(core::slice::from_ref(row)),
                            more: false,
                        }))),
                    },
                },
            },
            &mut out,
        );
    };
    deliver(milestones, &milestone);
    child.parts = list(&[c::RowPart::Failed(c::PartFailure::Busy)]);
    deliver(goals, &child);
    let mut facts = work::facts(&root, f::PROJECT).unwrap();
    assert_eq!(facts.goals.as_slice(), [Goal { milestone: Some(100), ..goal(200, true) }]);
    // The other lists gate drawing, not the gathered membership.
    facts.known = answered();
    let placed = work::place(&facts, wall(NOW));
    assert_eq!(placed.in_flight.len(), 1);
    assert_eq!(placed.in_flight.get(0).unwrap().item, Item::Milestone(100));
    assert_eq!(placed.in_flight.get(0).unwrap().goals.len(), 1);
    let held = root.pages().goals().unwrap();
    assert_eq!(
        crate::pages::goals::groups(&[child], root.pages().milestones(), held).as_slice(),
        [crate::pages::goals::GroupRow::Milestone(100)]
    );
}

#[test]
fn the_window_keeps_each_pieces_newest_landing_whole() {
    use work::recent::{Clock, select, subject};

    const HOUR: u64 = 3_600_000_000_000;
    const CURRENT: u64 = 48 * HOUR + HOUR / 2;
    const NOW: u64 = CURRENT + HOUR / 2;
    const FIRST: u64 = CURRENT - 23 * HOUR;
    const ZONE: i32 = -210;
    const CUSTOM: u64 = 14;
    const OTHER_WAY: u64 = 15;
    const LEGACY_GOAL: u64 = 13;
    const OTHER_CHANGE: u64 = 16;
    const OLDER: u64 = 17;
    const NEWEST: u64 = 18;
    const TIED: u64 = 19;
    const FUTURE: u64 = 20;
    const NO_WAY: u64 = 21;
    const EXPIRED: u64 = 22;
    const SAM: u64 = 5;
    const KIT: u64 = 6;

    let newest = w::ChangesLanded {
        task: NEWEST,
        at: CURRENT,
        title: b"New pull title".as_slice().into(),
        commit: [0x33; 32],
        signed: list(&[signer(KIT, Some(b"Kit"))]),
        default_branch: true,
        chat: None,
        milestone: None,
        goal: Some(origin(LEGACY_GOAL)),
        work: Some(w::WorkLanding {
            piece: w::ChangeFrom { task: CUSTOM, title: b"Custom work".as_slice().into() },
            inside: None,
        }),
    };
    let other = w::ChangesLanded {
        task: OTHER_CHANGE,
        work: Some(w::WorkLanding {
            piece: w::ChangeFrom { task: OTHER_WAY, title: b"Independent way".as_slice().into() },
            inside: Some(origin(CUSTOM)),
        }),
        goal: None,
        ..newest.clone()
    };
    let no_way = w::ChangesLanded {
        task: NO_WAY,
        at: FIRST,
        work: None,
        title: b"Change without a way".as_slice().into(),
        ..newest.clone()
    };
    let rows = list(&[
        other.clone(),
        w::ChangesLanded {
            task: OLDER,
            at: CURRENT - HOUR,
            commit: [0x11; 32],
            signed: list(&[signer(SAM, Some(b"Sam"))]),
            ..newest.clone()
        },
        w::ChangesLanded { task: TIED, commit: [0x22; 32], ..newest.clone() },
        newest.clone(),
        w::ChangesLanded { task: FUTURE, at: NOW + 1, commit: [0x44; 32], ..newest.clone() },
        no_way.clone(),
        w::ChangesLanded { task: EXPIRED, at: FIRST - 1, ..no_way.clone() },
    ]);
    let selected = select(&rows, &Clock::new(Wall::from_nanos(NOW), ZONE));
    assert_eq!(selected.rows.as_slice(), &[&other, &newest, &no_way]);
    let subjects =
        [(OTHER_WAY, b"Independent way".as_slice()), (CUSTOM, b"Custom work"), (NO_WAY, b"Change without a way")];
    for (row, expected) in selected.rows.as_slice().iter().zip(subjects) {
        assert_eq!(subject(row), expected);
    }
    // The first boundary is included; the superseded row in the previous hour is not counted.
    assert_eq!(selected.hours, [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2]);
}

const OTHER_PROJECT: u32 = f::PROJECT + 1;
const OPEN_GOAL: u64 = 201;
const OTHER_GOAL: u64 = 202;
const OPEN_MILESTONE: u64 = 203;
const NESTED_GOAL: u64 = 204;
const LANDED_TASK: u64 = 211;
const RUNNING_TASK: u64 = 212;
const DONE_TASK: u64 = 213;
const WAITING_TASK: u64 = 214;
const CLOSED_TASK: u64 = 215;
const CANCELLED_TASK: u64 = 216;
const GRANDCHILD: u64 = 217;
const OTHER_TASK: u64 = 218;
const OLD_TASK: u64 = 219;
const FINISHED: Wall = wall(61);
const OBSERVED: Wall = wall(32);
const REFRESH: u64 = 1;

fn piece(task: u64, parent: Option<u64>) -> c::TaskLine {
    let mut row = super::goals::line(task, wall(NOW));
    temper_fixtures::client_documents::way_root(&mut row, b"goal");
    if let Some(parent) = parent {
        row.requester = c::Requester::Task(parent);
        row.work = parent;
    }
    // Three ordinary delegates live, two done, two failed; a closer also ran.
    row.ordinary_delegates = c::OrdinaryDelegates { total: 7, done: 2, running: 3, waiting: 0 };
    row.delegates_total = 8;
    row.delegates_done = 3;
    row.chip.details.details.live_delegates = 3;
    row
}

fn row_part(bytes: Box<[u8]>) -> c::RowPart {
    c::RowPart::Value(jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes })
}

fn dashboard() -> Fixture {
    let mut f = expansion_at(Address::Home { project: f::PROJECT });
    let subject = crate::forge::status::watch(f::PROJECT, &work_limits().forge).unwrap();
    let mut status_watch = None;
    for request in &wire_requests(&f.out) {
        if let Down::Open { watch, subject: opened, .. } = request
            && *opened == subject
        {
            status_watch = Some(*watch);
        }
    }
    let watch = status_watch.expect("Home watches status");
    let mut document = f::status::document(3, 1, Some(2));
    document.read = Some(200); // After the previous look and the brief, before the third landing.
    document.read_main = 2;
    f.up(Up::FamilyDelivered { watch, record: f::status::record(&document), digest: [0; 32] });
    f.out = Queue::uncapped();
    f
}

fn home_act(f: &mut Fixture, act: crate::pages::home::Act) -> Queue<Request> {
    super::welcome::event(&mut f.root, Event::Act { action: crate::Action::Pages(crate::pages::Act::Home(act)) })
}

fn expansion_at(address: Address) -> Fixture {
    let mut f = Fixture::at(true, address);
    f.panel();
    f.up(Up::WatchEnded { watch: f.needs, end: c::WatchEnd::NotAllowed });
    f.offer_ways(f::PROJECT);
    let mut milestone = piece(OPEN_MILESTONE, None);
    milestone.ordinary_delegates = c::OrdinaryDelegates { total: 9, done: 2, running: 2, waiting: 3 };
    milestone.delegates_total = 10;
    milestone.chip.details.details.live_delegates = 5;
    milestone.parts = list(&[row_part(
        w::WorkPart {
            source_chat: None,
            attention: None,
            reds_owed: 0,
            closing: w::GoalClosing::None,
            live_tasks: None,
            waiting_tasks: 1, // The ordinary tally, not the retained part, decides the split.
        }
        .encode(&w::CEILINGS)
        .unwrap(),
    )]);
    f.live(
        f.roots.unwrap(),
        &[milestone, piece(OPEN_GOAL, None), piece(OTHER_GOAL, None), piece(NESTED_GOAL, Some(OPEN_MILESTONE))],
    );
    f
}

#[test]
fn a_moving_change_root_uses_its_change_part_until_the_row_goes_away() {
    use work::Doing::{Building, InReview, Repairing, Resolving, Running};

    let mut f = expansion_at(Address::WorkOverview { project: f::PROJECT });
    let roots = f.roots.unwrap();
    let mut change = piece(OPEN_GOAL, None);
    change.chip.executor = c::ChipExecutor::Procedure { connector: wire::FORGE, kind: 2 };
    for (step, expected) in [
        (None, Running),
        (Some(w::ChangeStep::Repairing), Repairing),
        (Some(w::ChangeStep::Resolving), Resolving),
        (Some(w::ChangeStep::Reviewing), InReview),
        (Some(w::ChangeStep::Building), Building),
    ] {
        let part = w::ChangePart { recipe: None, attention: None, step, goal_branch_landing: None, doing: None };
        change.parts = list(&[c::RowPart::Nothing, row_part(part.encode(&w::CEILINGS).unwrap())]);
        f.live(roots, core::slice::from_ref(&change));
        assert_eq!(change_root_doing(&f), Some(expected));
    }

    change.parts = list(&[c::RowPart::Nothing, c::RowPart::Unknown]);
    f.live(roots, core::slice::from_ref(&change));
    assert_eq!(change_root_doing(&f), Some(Building));
    f.live(roots, &[]);
    f.live(roots, &[change]);
    assert_eq!(change_root_doing(&f), Some(Running));
}

#[test]
fn a_roots_source_chat_comes_from_its_work_part() {
    let mut f = expansion_at(Address::WorkOverview { project: f::PROJECT });
    let roots = f.roots.unwrap();
    let work_part = |source_chat: Option<&[u8]>| {
        let part = w::WorkPart {
            source_chat: match source_chat {
                Some(chat) => Some(Box::from(chat)),
                None => None,
            },
            attention: None,
            reds_owed: 0,
            closing: w::GoalClosing::None,
            live_tasks: None,
            waiting_tasks: 0,
        };
        list(&[row_part(part.encode(&w::CEILINGS).unwrap())])
    };
    let mut from_chat = piece(OPEN_GOAL, None);
    from_chat.parts = work_part(Some(b"Hand over the checked change"));
    let mut alone = piece(OTHER_GOAL, None);
    alone.parts = work_part(None);
    let mut unknown = piece(NESTED_GOAL, None);
    unknown.parts = list(&[c::RowPart::Unknown]);
    f.live(roots, &[from_chat, alone, unknown]);
    let flight = work::flight(&f.root, f::PROJECT).unwrap();
    assert_eq!(flight.pieces.len(), 3);
    for piece in &flight.pieces {
        let expected = match piece.task {
            OPEN_GOAL => Some(b"Hand over the checked change".as_slice()),
            OTHER_GOAL | NESTED_GOAL => None,
            task => panic!("unexpected piece {task}"),
        };
        assert_eq!(piece.source_chat.as_deref(), expected, "task {}", piece.task);
    }
}

fn change_root_doing(f: &Fixture) -> Option<work::Doing> {
    let flight = work::flight(&f.root, f::PROJECT).unwrap();
    let [piece] = flight.pieces.as_slice() else { panic!("one change root") };
    assert_eq!(piece.state, work::WorkState::Moving);
    piece.doing
}

fn toggle(fixture: &mut Fixture, project: u32, task: u64) -> List<Down> {
    let out = super::welcome::event(
        &mut fixture.root,
        Event::Act { action: crate::Action::Pages(crate::pages::Act::ToggleWorkRow { project, task }) },
    );
    wire_requests(&out)
}

fn wire_requests(out: &Queue<Request>) -> List<Down> {
    let mut wire = List::uncapped();
    for request in out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request {
            wire.push(down.clone()).unwrap();
        }
    }
    wire
}

fn query(task: u64) -> c::TaskQuery {
    c::TaskQuery {
        project: Some(f::PROJECT),
        requester: None,
        root: None,
        parent: Some(task),
        label: None,
        phase: None,
        executor: None,
        tracked: None,
        work_roots: false,
        order: c::QueryOrder::Number,
        parts: list(&[temper_client_domain_forge::parts::asks(wire::CHANGE_PART)]),
    }
}

fn ended_query(task: u64) -> Readable {
    Readable::Jig(c::Read::Tasks {
        query: c::TaskQuery { phase: Some(c::PhaseClass::Ended), order: c::QueryOrder::Ended, ..query(task) },
        live: None,
        ended: None,
    })
}

fn open_goal(fixture: &mut Fixture, task: u64) -> (Token, Token) {
    let wire = toggle(fixture, f::PROJECT, task);
    let [Down::Open { watch, subject, holds: None }, Down::Read { read, what }] = wire.as_slice() else {
        panic!("expected one delegate watch and ended read, got {wire:?}");
    };
    assert_eq!(
        *subject,
        Watchable::Jig(c::Subject::Tasks { query: query(task), window: work_limits().client.domain.rows })
    );
    assert_eq!(*what, ended_query(task));
    (*watch, *read)
}

fn task(parent: u64, number: u64, state: work::DirectTaskState, clock_goal: Option<u64>) -> c::TaskLine {
    use work::DirectTaskState as State;
    let mut row = super::goals::line(number, FINISHED);
    row.requester = c::Requester::Task(parent);
    let words = row.chip.title.clone();
    row.chip.phase = match state {
        State::Landed | State::Done => c::Phase::Done,
        State::Closed => c::Phase::Failed,
        State::Live(state) => {
            if state.waits() {
                c::Phase::Waiting
            } else {
                c::Phase::Running
            }
        }
    };
    row.chip.details.phase = match state {
        State::Landed | State::Done | State::Closed => c::ChipPhase::Ended,
        State::Live(_) if row.chip.phase == c::Phase::Waiting => {
            c::ChipPhase::Waiting { dependencies: List::uncapped(), more: false, holds: false }
        }
        State::Live(_) => c::ChipPhase::Active(c::RunStage::Running { attempt: 1 }),
    };
    row.chip.details.details.ending = match state {
        State::Landed => Some(c::ChipEnding::Done(c::ResultValue::Change {
            kind: 1,
            part: c::Part { connector: wire::FORGE, kind: c::PartKind::Result, key: c::PartKey::Number(number) },
            words,
        })),
        State::Done => Some(c::ChipEnding::Done(c::ResultValue::Words(words))),
        State::Closed => Some(c::ChipEnding::Failed(words)),
        State::Live(_) => None,
    };
    if row.chip.details.details.ending.is_some() {
        row.ended_at = Some(FINISHED);
        row.chip.details.details.ended_at = row.ended_at;
    }
    let change = w::ChangePart {
        recipe: None,
        attention: None,
        step: None,
        goal_branch_landing: match clock_goal {
            Some(goal) => Some(w::GoalBranchLanding { goal, at: OBSERVED.as_nanos() }),
            None => None,
        },
        doing: None,
    };
    row.parts = list(&[row_part(change.encode(&w::CEILINGS).unwrap())]);
    row
}

fn cancelled(parent: u64) -> c::TaskLine {
    let mut row = task(parent, CANCELLED_TASK, work::DirectTaskState::Closed, None);
    row.chip.phase = c::Phase::Cancelled;
    row.chip.details.details.ending = Some(c::ChipEnding::Cancelled {
        reason: row.chip.title.clone(),
        result: None,
        by: c::Requester::Task(parent),
        at: FINISHED,
    });
    row
}

fn delegate_page(ended_mark: u64, rows: &[c::TaskLine]) -> c::ReadValue {
    history_page(ended_mark, rows, None)
}

fn shown_tasks(fixture: &Fixture, task: u64) -> List<(u64, work::DirectTaskState, Option<Wall>)> {
    let tasks = fixture.root.pages().work_direct_tasks(task).expect("goal open");
    let rows = tasks.rows(&fixture.root);
    let mut summary = List::with_capacity(rows.len());
    for row in &rows {
        summary.push((row.task, row.state, row.landed_at)).unwrap();
    }
    summary
}

#[test]
fn dashboard_delegates_open_independently_and_merge_by_number() {
    use work::DirectTaskState::{Closed, Done, Landed, Live};
    let running = Live(work::RowState::Live(work::Doing::Running));
    let waiting = Live(work::RowState::Waiting);
    let mut f = dashboard();
    open_goal(&mut f, OPEN_MILESTONE);
    assert!(f.root.pages().work_row_open(OPEN_MILESTONE));
    assert!(f.root.pages().work_direct_tasks(OPEN_MILESTONE).is_some());
    for (project, task) in [(f::PROJECT, NESTED_GOAL), (f::PROJECT, OTHER_TASK), (OTHER_PROJECT, OPEN_GOAL)] {
        assert_eq!(toggle(&mut f, project, task).as_slice(), &[]);
        assert!(!f.root.pages().work_row_open(task));
    }
    let (a, a_read) = open_goal(&mut f, OPEN_GOAL);
    let (b, b_read) = open_goal(&mut f, OTHER_GOAL);
    f.answer(b_read, delegate_page(0, &[task(OTHER_GOAL, OTHER_TASK, Landed, Some(OPEN_GOAL))]));
    f.live(b, &[]);
    let mut old = task(OPEN_GOAL, OLD_TASK, Landed, None);
    old.parts = list(&[row_part(Box::new([0]))]); // Previous ChangePart, with no attention and no clock.
    let named = |task_number, state, jig: Option<Box<[u8]>>| {
        let mut row = task(OPEN_GOAL, task_number, state, None);
        row.recipe = jig;
        let change = w::ChangePart {
            recipe: Some(b"qualify".as_slice().into()),
            attention: None,
            goal_branch_landing: None,
            step: None,
            doing: None,
        };
        row.parts = list(&[row_part(change.encode(&w::CEILINGS).unwrap())]);
        row
    };
    let ended = [
        named(CLOSED_TASK, Closed, Some(b"declared".as_slice().into())),
        task(OPEN_GOAL, RUNNING_TASK, Done, None),
        cancelled(OPEN_GOAL),
        task(OPEN_GOAL, LANDED_TASK, Landed, Some(OPEN_GOAL)),
        old,
        named(DONE_TASK, Done, None),
    ];
    f.answer(a_read, delegate_page(0, &ended));
    let live = [
        task(OPEN_GOAL, WAITING_TASK, waiting, None),
        task(RUNNING_TASK, GRANDCHILD, running, None),
        task(OPEN_GOAL, RUNNING_TASK, running, None),
    ];
    f.live(a, &live);
    let expected = [
        (LANDED_TASK, Landed, Some(OBSERVED)),
        (RUNNING_TASK, running, None),
        (DONE_TASK, Done, None),
        (WAITING_TASK, waiting, None),
        (CLOSED_TASK, Closed, None),
        (OLD_TASK, Landed, None),
    ];
    assert_eq!(shown_tasks(&f, OPEN_GOAL).as_slice(), &expected);
    let rows = f.root.pages().work_direct_tasks(OPEN_GOAL).unwrap().rows(&f.root);
    for row in &rows {
        let expected = match row.task {
            CLOSED_TASK => Some(b"declared".as_slice()),
            DONE_TASK => Some(b"qualify".as_slice()),
            _ => None,
        };
        assert_eq!(row.recipe.as_deref(), expected, "child {}", row.task);
    }
    assert_eq!(shown_tasks(&f, OTHER_GOAL).as_slice(), &[(OTHER_TASK, Landed, None)]);
    f.out = Queue::uncapped();
    let mut parent = piece(OPEN_GOAL, None);
    for changed in [wall(NOW), wall(NOW + 1)] {
        parent.last_activity = changed;
        f.live(
            f.roots.unwrap(),
            &[
                parent.clone(),
                piece(OTHER_GOAL, None),
                piece(OPEN_MILESTONE, None),
                piece(NESTED_GOAL, Some(OPEN_MILESTONE)),
            ],
        );
        assert_eq!(shown_tasks(&f, OPEN_GOAL).as_slice(), &expected);
        assert!(f.root.pages().work_row_open(OTHER_GOAL));
    }
    assert_eq!(wire_requests(&f.out).as_slice(), &[]);
    f.up(Up::Watched {
        watch: a,
        event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
            live_tail: None,
            ended_mark: REFRESH,
            rows: list(&live),
            more: false,
        }))),
    });
    let refresh = wire_requests(&f.out);
    let [Down::Read { read, what }] = refresh.as_slice() else {
        panic!("expected just the ended refresh: {refresh:?}")
    };
    assert_eq!(*what, ended_query(OPEN_GOAL));
    assert_eq!(shown_tasks(&f, OPEN_GOAL).as_slice(), &expected, "the former ended page stays while refreshing");
    f.answer(*read, delegate_page(REFRESH, &ended));
    assert_eq!(toggle(&mut f, f::PROJECT, OPEN_GOAL).as_slice(), &[Down::Close { watch: a }]);
    assert!(!f.root.pages().work_row_open(OPEN_GOAL));
    assert_eq!(shown_tasks(&f, OTHER_GOAL).as_slice(), &[(OTHER_TASK, Landed, None)]);
}

#[test]
fn dashboard_removal_fences_the_old_delegate_answers() {
    use work::DirectTaskState::Done;
    let mut f = dashboard();
    let (old_watch, old_read) = open_goal(&mut f, OPEN_GOAL);
    f.live(old_watch, &[]);
    f.live(f.roots.unwrap(), &[piece(OTHER_GOAL, None)]);
    assert_eq!(wire_requests(&f.out).as_slice(), &[Down::Close { watch: old_watch }]);
    assert!(!f.root.pages().work_row_open(OPEN_GOAL));
    f.live(f.roots.unwrap(), &[piece(OPEN_GOAL, None)]);
    let (watch, read) = open_goal(&mut f, OPEN_GOAL);
    assert_ne!(watch, old_watch);
    assert_ne!(read, old_read);
    let row = task(OPEN_GOAL, DONE_TASK, Done, None);
    f.live(old_watch, core::slice::from_ref(&row));
    f.answer(old_read, delegate_page(0, core::slice::from_ref(&row)));
    assert_eq!(shown_tasks(&f, OPEN_GOAL).as_slice(), &[]);
    f.answer(read, delegate_page(0, &[row]));
    assert_eq!(shown_tasks(&f, OPEN_GOAL).as_slice(), &[(DONE_TASK, Done, None)]);
}

#[test]
fn dashboard_expansion_ends_at_address_and_identity_boundaries() {
    enum Boundary {
        Leave,
        Project,
        Identity,
    }
    for boundary in [Boundary::Leave, Boundary::Project, Boundary::Identity] {
        let mut f = dashboard();
        toggle(&mut f, f::PROJECT, OPEN_MILESTONE);
        let (watch, _) = open_goal(&mut f, OPEN_GOAL);
        f.live(watch, &[]);
        let out = match boundary {
            Boundary::Leave => super::welcome::event(
                &mut f.root,
                Event::Went { place: Place::Address(Address::Changes { project: f::PROJECT }) },
            ),
            Boundary::Project => {
                let mut me = f.root.pages().me(f.root.client()).unwrap().clone();
                let primary = me.projects.get(0).expect("first project").clone();
                let other = c::MeProject { project: OTHER_PROJECT, ..primary.clone() };
                me.projects = list(&[primary, other]);
                super::welcome::deliver(&mut f.root, f.me, c::Delivery::Me(Box::new(me)));
                super::welcome::event(
                    &mut f.root,
                    Event::Went { place: Place::Address(Address::Home { project: OTHER_PROJECT }) },
                )
            }
            Boundary::Identity => {
                let mut me = f.root.pages().me(f.root.client()).unwrap().clone();
                me.party.number += 1;
                super::welcome::deliver(&mut f.root, f.me, c::Delivery::Me(Box::new(me)))
            }
        };
        assert!(wire_requests(&out).as_slice().contains(&Down::Close { watch }));
        assert!(!f.root.pages().work_row_open(OPEN_MILESTONE));
        assert!(!f.root.pages().work_row_open(OPEN_GOAL));
    }
}

#[test]
fn brief_and_refresh_leave_dashboard_delegate_reads_closed() {
    use crate::pages::home::{Act, Mode};
    let mut f = dashboard();
    let (milestone, _) = open_goal(&mut f, OPEN_MILESTONE);
    let (goal, _) = open_goal(&mut f, OPEN_GOAL);
    f.live(milestone, &[]);
    f.live(goal, &[]);
    let closed = wire_requests(&home_act(&mut f, Act::Choose(Mode::Brief)));
    assert_eq!(closed.len(), 2);
    for (watch, task) in [(milestone, OPEN_MILESTONE), (goal, OPEN_GOAL)] {
        assert!(closed.as_slice().contains(&Down::Close { watch }));
        assert!(!f.root.pages().work_row_open(task));
        assert!(toggle(&mut f, f::PROJECT, task).is_empty(), "a Brief cannot open dashboard detail");
    }
    let refreshed = wire_requests(&home_act(&mut f, Act::Refresh));
    let [Down::Save { .. }, Down::Send { request, .. }] = refreshed.as_slice() else {
        panic!("Refresh keeps and sends one act, with no reads");
    };
    assert_eq!(
        Some(request.clone()),
        crate::forge::status::ask_act(f::PROJECT, w::LookAct::Refresh, &work_limits().forge)
    );
    home_act(&mut f, Act::Choose(Mode::Dashboard));
    assert!(!f.root.pages().work_row_open(OPEN_MILESTONE) && !f.root.pages().work_row_open(OPEN_GOAL));
    let (new, _) = open_goal(&mut f, OPEN_GOAL);
    assert_ne!(new, goal);
}

#[test]
fn folded_work_uses_whole_direct_progress_without_reads() {
    fn progress(f: &Fixture, task: u64) -> Option<work::Progress> {
        let flight = work::flight(&f.root, f::PROJECT).unwrap();
        for piece in &flight.pieces {
            if piece.task == task {
                return piece.progress;
            }
        }
        panic!("missing piece {task}");
    }
    let mut f = dashboard();
    assert_eq!(progress(&f, OPEN_GOAL), Some(work::Progress { total: 7, done: 2, live: 3, waiting: 0 }));
    assert_eq!(progress(&f, OPEN_MILESTONE), Some(work::Progress { total: 9, done: 2, live: 2, waiting: 3 }));
    let mut no_children = piece(OPEN_GOAL, None);
    no_children.ordinary_delegates = c::OrdinaryDelegates::ZERO;
    f.live(f.roots.unwrap(), &[no_children]);
    assert_eq!(progress(&f, OPEN_GOAL), None);
    assert_eq!(wire_requests(&f.out).as_slice(), &[]);
}

const HISTORY_NEWEST: u64 = 231;
const HISTORY_OLDER: u64 = 230;
const HISTORY_OLDEST: u64 = 235;
const HISTORY_MARK: u64 = 10;
const HISTORY_REFRESH: u64 = 11;
const HISTORY_NEWER_MARK: u64 = 12;
const HISTORY_WAY: &[u8] = b"gather";

fn history_address() -> Address {
    Address::WorkOverview { project: f::PROJECT }
}

fn history_query(project: u32) -> c::TaskQuery {
    c::TaskQuery {
        project: Some(project),
        requester: None,
        root: None,
        parent: None,
        label: None,
        phase: Some(c::PhaseClass::Ended),
        executor: None,
        tracked: None,
        work_roots: true,
        order: c::QueryOrder::Ended,
        parts: List::uncapped(),
    }
}

pub(super) type HistoryRead = (Token, c::TaskQuery, Option<c::Cursor>);

pub(super) fn history_reads(out: &Queue<Request>) -> List<HistoryRead> {
    let mut reads = List::uncapped();
    for down in wire_requests(out).into_boxed() {
        if let Down::Read { read, what: Readable::Jig(c::Read::Tasks { query, live, ended }) } = down
            && query.work_roots
            && query.phase == Some(c::PhaseClass::Ended)
        {
            assert!(live.is_none());
            reads.push((read, query, ended)).unwrap();
        }
    }
    reads
}

pub(super) fn next_history(out: &Queue<Request>, project: u32, after: Option<c::Cursor>) -> Token {
    let reads = history_reads(out);
    let [(token, query, cursor)] = reads.as_slice() else { panic!("one history read: {reads:?}") };
    assert_eq!((query, cursor), (&history_query(project), &after));
    *token
}

fn cursor() -> c::Cursor {
    c::Cursor::new(Box::from(b"opaque cursor".as_slice()), jig_client_protocol_wire::CEILINGS.cursor_value).unwrap()
}

pub(super) fn history_page(mark: u64, rows: &[c::TaskLine], after: Option<c::Cursor>) -> c::ReadValue {
    c::ReadValue::Tasks(Box::new(c::TaskPage {
        ended_mark: mark,
        live: List::uncapped(),
        live_after: None,
        ended: c::EndedGroup::Rows { rows: list(rows), cut: after.is_some(), after },
    }))
}

fn ended_piece(task: u64) -> c::TaskLine {
    let mut row = piece(task, None);
    temper_fixtures::client_documents::way_root(&mut row, HISTORY_WAY);
    row.chip.phase = c::Phase::Done;
    row.chip.details.phase = c::ChipPhase::Ended;
    row.chip.details.details.ending = Some(c::ChipEnding::Done(c::ResultValue::Words(row.chip.title.clone())));
    row.ended_at = Some(FINISHED);
    row.chip.details.details.ended_at = row.ended_at;
    row
}

fn history_open() -> (Fixture, Token) {
    let mut fixture = Fixture::at(false, history_address());
    let read = next_history(&fixture.out, f::PROJECT, None);
    fixture.offer_ways(f::PROJECT);
    fixture.out.clear();
    (fixture, read)
}

fn history_tasks(fixture: &Fixture, project: u32) -> Box<[u64]> {
    let history = work::history(&fixture.root, project).expect("settled history");
    let mut tasks = List::with_capacity(history.pieces.len());
    for row in &history.pieces {
        tasks.push(row.task).unwrap();
    }
    tasks.into_boxed()
}

fn ask_more(fixture: &mut Fixture, project: u32) -> Queue<Request> {
    super::welcome::event(
        &mut fixture.root,
        Event::Act { action: crate::Action::Pages(crate::pages::Act::MoreEndedWork { project }) },
    )
}

#[test]
fn only_work_opens_the_bare_ended_work_roots_query() {
    use temper_client_domain_forge::parts::asks;

    for (address, reads) in [(Address::Home { project: f::PROJECT }, 0), (history_address(), 1)] {
        let fixture = Fixture::at(false, address);
        assert_eq!(history_reads(&fixture.out).len(), reads);
        assert!(fixture.ways.is_some());
        let mut roots = None;
        let mut needs = None;
        let mut changes = None;
        for down in &wire_requests(&fixture.out) {
            if let Down::Open { watch, subject, .. } = down {
                if let Watchable::Jig(c::Subject::Tasks { query, .. }) = subject
                    && query.work_roots
                {
                    roots = Some((query.project, query.parts.clone()));
                }
                if *watch == fixture.needs {
                    needs = Some(*watch);
                }
                if *watch == fixture.changes {
                    changes = Some(subject.clone());
                }
            }
        }
        assert_eq!(roots, Some((Some(f::PROJECT), list(&[asks(wire::WORK_PART), asks(wire::CHANGE_PART)]))));
        assert_eq!(needs, Some(fixture.needs));
        assert_eq!(changes, crate::forge::changes::watch(f::PROJECT, &work_limits().forge));
        if reads > 0 {
            next_history(&fixture.out, f::PROJECT, None);
        }
    }
}

#[test]
fn work_history_replaces_a_prefix_only_for_a_growing_mark() {
    for delivery_first in [false, true] {
        let (mut f, read) = history_open();
        let watch = f.roots.unwrap();
        let first = history_page(HISTORY_MARK, &[ended_piece(HISTORY_OLDER)], Some(cursor()));
        if delivery_first {
            f.live_at(watch, &[], HISTORY_MARK);
            f.answer(read, first);
        } else {
            f.answer(read, first);
            f.live_at(watch, &[], HISTORY_MARK);
        }
        let older = next_history(&ask_more(&mut f, f::PROJECT), f::PROJECT, Some(cursor()));
        f.answer(older, history_page(HISTORY_MARK, &[ended_piece(HISTORY_OLDEST)], None));
        f.live_at(watch, &[piece(OPEN_GOAL, None)], HISTORY_MARK);
        assert!(history_reads(&f.out).is_empty(), "answers in either order and live-only updates do not reread");
        f.live_at(watch, &[], HISTORY_REFRESH);
        let newer = next_history(&f.out, f::PROJECT, None);
        assert_eq!(
            history_tasks(&f, f::PROJECT).as_ref(),
            &[HISTORY_OLDER, HISTORY_OLDEST],
            "keep the whole prefix in index order"
        );
        f.out.clear();
        f.live_at(watch, &[], HISTORY_NEWER_MARK);
        assert!(history_reads(&f.out).is_empty(), "the first-page refresh is still in flight");
        f.answer(newer, history_page(HISTORY_REFRESH, &[ended_piece(HISTORY_OLDER)], None));
        let current = next_history(&f.out, f::PROJECT, None);
        assert_eq!(history_tasks(&f, f::PROJECT).as_ref(), &[HISTORY_OLDER, HISTORY_OLDEST]);
        f.out.clear();
        f.answer(current, history_page(HISTORY_NEWER_MARK, &[ended_piece(HISTORY_NEWEST)], None));
        assert_eq!(history_tasks(&f, f::PROJECT).as_ref(), &[HISTORY_NEWEST]);
        assert!(history_reads(&f.out).is_empty());
    }
}

#[test]
fn changed_work_mark_fences_an_outstanding_continuation() {
    let (mut f, read) = history_open();
    let watch = f.roots.unwrap();
    f.live_at(watch, &[], HISTORY_MARK);
    f.answer(read, history_page(HISTORY_MARK, &[ended_piece(HISTORY_OLDER)], Some(cursor())));
    let older = next_history(&ask_more(&mut f, f::PROJECT), f::PROJECT, Some(cursor()));
    f.live_at(watch, &[], HISTORY_REFRESH);
    assert!(history_reads(&ask_more(&mut f, f::PROJECT)).is_empty(), "only one read in flight");
    f.answer(older, history_page(HISTORY_MARK, &[ended_piece(HISTORY_OLDEST)], None));
    let first = next_history(&f.out, f::PROJECT, None);
    assert_eq!(history_tasks(&f, f::PROJECT).as_ref(), &[HISTORY_OLDER], "do not append the stale page");
    f.answer(first, history_page(HISTORY_REFRESH, &[ended_piece(HISTORY_NEWEST)], None));
    assert_eq!(history_tasks(&f, f::PROJECT).as_ref(), &[HISTORY_NEWEST]);
}

#[test]
fn an_empty_cut_history_keeps_its_cursor_until_refused() {
    let (mut f, read) = history_open();
    f.live_at(f.roots.unwrap(), &[], HISTORY_MARK);
    f.answer(read, history_page(HISTORY_MARK, &[], Some(cursor())));
    let other = ask_more(&mut f, OTHER_PROJECT);
    assert!(history_reads(&other).is_empty());
    let older = next_history(&ask_more(&mut f, f::PROJECT), f::PROJECT, Some(cursor()));
    f.up(Up::ReadDone { read: older, result: Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown)) });
    let restart = next_history(&f.out, f::PROJECT, None);
    f.answer(restart, history_page(HISTORY_MARK, &[ended_piece(HISTORY_NEWEST)], None));
    let history = work::history(&f.root, f::PROJECT).unwrap();
    assert_eq!(history_tasks(&f, f::PROJECT).as_ref(), &[HISTORY_NEWEST]);
    assert!(!history.more && !history.reading);
}

#[test]
fn a_live_work_copy_hides_but_does_not_evict_a_summary() {
    let (mut f, read) = history_open();
    let watch = f.roots.unwrap();
    let live = piece(HISTORY_OLDER, None);
    f.live_at(watch, &[live], HISTORY_MARK);
    let mut summary = ended_piece(HISTORY_OLDER);
    summary.summary_only = true;
    f.answer(read, history_page(HISTORY_MARK, &[summary], None));
    assert!(history_tasks(&f, f::PROJECT).is_empty());
    f.live_at(watch, &[], HISTORY_MARK);
    let history = work::history(&f.root, f::PROJECT).unwrap();
    let [row] = history.pieces.as_slice() else { panic!("retained work summary") };
    assert_eq!(
        (row.task, row.way.as_deref(), row.place, row.ended_at, row.outcome, row.linkable),
        (HISTORY_OLDER, Some(HISTORY_WAY), 2, FINISHED, work::Outcome::Done, false)
    );
    assert!(history_reads(&f.out).is_empty());
}

#[test]
fn leaving_work_or_changing_reader_fences_the_old_reply() {
    enum Boundary {
        Leave,
        Project,
        Reader,
    }
    for (boundary, project) in
        [(Boundary::Leave, f::PROJECT), (Boundary::Project, OTHER_PROJECT), (Boundary::Reader, f::PROJECT)]
    {
        let (mut f, old) = history_open();
        let mut me = f.root.pages().me(f.root.client()).unwrap().clone();
        let address = Address::WorkOverview { project };
        let out = match boundary {
            Boundary::Leave => {
                super::welcome::event(&mut f.root, Event::Went { place: Place::Address(Address::Home { project }) });
                super::welcome::event(&mut f.root, Event::Went { place: Place::Address(address) })
            }
            Boundary::Project => {
                let first = me.projects.get(0).unwrap().clone();
                let other = c::MeProject { project, ..first.clone() };
                me.projects = list(&[first, other]);
                super::welcome::deliver(&mut f.root, f.me, c::Delivery::Me(Box::new(me)));
                super::welcome::event(&mut f.root, Event::Went { place: Place::Address(address) })
            }
            Boundary::Reader => {
                me.party.number += 1;
                super::welcome::deliver(&mut f.root, f.me, c::Delivery::Me(Box::new(me)))
            }
        };
        let read = next_history(&out, project, None);
        let ways = crate::pages::project_ways::watch(project, &work_limits().forge).unwrap();
        // The same project's live watch and offer can stand between Home and Work.
        for down in &wire_requests(&out) {
            if let Down::Open { watch, subject, .. } = down {
                if let Watchable::Jig(c::Subject::Tasks { query, .. }) = subject
                    && query.work_roots
                {
                    f.roots = Some(*watch);
                }
                if *subject == ways {
                    f.ways = Some(*watch);
                }
            }
        }
        f.offer_ways(project);
        f.live_at(f.roots.unwrap(), &[], HISTORY_MARK);
        let mut foreign = ended_piece(HISTORY_OLDER);
        foreign.project = project; // Even a row that passed projection's project check belongs to the old read.
        f.answer(old, history_page(HISTORY_MARK, &[foreign], None));
        assert!(work::history(&f.root, project).is_none());
        let mut fresh = ended_piece(HISTORY_NEWEST);
        fresh.project = project;
        f.answer(read, history_page(HISTORY_MARK, &[fresh], None));
        assert_eq!(history_tasks(&f, project).as_ref(), &[HISTORY_NEWEST]);
    }
}
