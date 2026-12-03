use crate::pages::work::{self, Belongs, Card, Change, Chat, Facts, Filters, Goal, Item, Landing, Where};
use skein_lib::{List, Set, Wall};
use temper_client_protocol_wire::v1::Record;

mod attention;

const NOW: u64 = 1_209_600;
const WEEK_AGO: u64 = 604_800;

const fn wall(seconds: u64) -> Wall {
    Wall::from_nanos(seconds.saturating_mul(1_000_000_000))
}

fn list<T: Clone>(items: &[T]) -> List<T> {
    List::from_boxed(items.into())
}

fn facts(goals: &[Goal], changes: &[Change], chats: &[Chat]) -> Facts {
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
    work::Known { goals: true, needs: true, milestones: true, chats: true, changes: true, drafts: true }
}

fn goal(task: u64, live: bool) -> Goal {
    Goal { task, live, milestone: None, ended_at: None }
}

fn chat(task: u64, activity: u64, draft: bool) -> Chat {
    Chat { task, activity: wall(activity), draft }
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
    Card { item, changes: rows, goals: List::uncapped(), attention: None }
}

struct Expected {
    in_flight: List<Card>,
    drafts: List<Card>,
    landed: List<u64>,
    filters: Filters,
}

fn work(in_flight: &[Card], drafts: &[Card], landed: &[u64], filters: Filters) -> Expected {
    Expected { in_flight: list(in_flight), drafts: list(drafts), landed: list(landed), filters }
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
            want: work(&[], &[], &[], Filters::default()),
        },
        Case {
            name: "live goals get cards; ended goals still count",
            facts: facts(&[goal(1, true), goal(2, false)], &[], &[]),
            wall: wall(NOW),
            want: work(&[card(Item::Goal(1), &[])], &[], &[], Filters { goals: 2, ..Filters::default() }),
        },
        Case {
            name: "a live goal's queued change has no card of its own",
            facts: facts(&[goal(1, true)], &[queued(11, 1, Belongs::Goal(1))], &[]),
            wall: wall(NOW),
            want: work(&[card(Item::Goal(1), &[11])], &[], &[], Filters { goals: 1, changes: 1, ..Filters::default() }),
        },
        Case {
            name: "an ended goal's queued change has its own card",
            facts: facts(&[goal(1, false)], &[queued(11, 1, Belongs::Goal(1))], &[]),
            wall: wall(NOW),
            want: work(
                &[card(Item::Change(11), &[])],
                &[],
                &[],
                Filters { goals: 1, changes: 1, ..Filters::default() },
            ),
        },
        Case {
            name: "an unlisted goal's queued change has its own card",
            facts: facts(&[], &[queued(11, 1, Belongs::Goal(1))], &[]),
            wall: wall(NOW),
            want: work(&[card(Item::Change(11), &[])], &[], &[], Filters { changes: 1, ..Filters::default() }),
        },
        Case {
            name: "a listed chat holds its queued change",
            facts: facts(&[], &[queued(11, 1, Belongs::Chat(1))], &[chat(1, 10, false)]),
            wall: wall(NOW),
            want: work(&[card(Item::Chat(1), &[11])], &[], &[], Filters { changes: 1, chats: 1, ..Filters::default() }),
        },
        Case {
            name: "an unlisted chat's queued change has its own card",
            facts: facts(&[], &[queued(11, 1, Belongs::Chat(1))], &[]),
            wall: wall(NOW),
            want: work(&[card(Item::Change(11), &[])], &[], &[], Filters { changes: 1, ..Filters::default() }),
        },
        Case {
            name: "a queued change belonging to nothing has its own card",
            facts: facts(&[], &[queued(11, 1, Belongs::Nothing)], &[]),
            wall: wall(NOW),
            want: work(&[card(Item::Change(11), &[])], &[], &[], Filters { changes: 1, ..Filters::default() }),
        },
        Case {
            name: "a chat with only old landed work counts without an In flight card",
            facts: facts(&[], &[landed(11, WEEK_AGO - 1, Belongs::Chat(1))], &[chat(1, 10, false)]),
            wall: wall(NOW),
            want: work(&[], &[], &[], Filters { changes: 1, chats: 1, ..Filters::default() }),
        },
        Case {
            name: "a draft with a queued change belongs to both sections",
            facts: facts(&[], &[queued(11, 1, Belongs::Chat(1))], &[chat(1, 10, true)]),
            wall: wall(NOW),
            want: work(
                &[card(Item::Chat(1), &[11])],
                &[card(Item::Draft(1), &[])],
                &[],
                Filters { drafts: 1, changes: 1, chats: 1, goals: 0 },
            ),
        },
        Case {
            name: "a draft alone is no chat with work; an empty chat gets no card",
            facts: facts(&[], &[], &[chat(1, 10, true), chat(2, 20, false)]),
            wall: wall(NOW),
            want: work(&[], &[card(Item::Draft(1), &[])], &[], Filters { drafts: 1, ..Filters::default() }),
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
                &[],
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
                &[chat(1, 10, false)],
            ),
            wall: wall(NOW),
            want: work(
                &[card(Item::Chat(1), &[11, 12, 13, 14])],
                &[],
                &[13, 14],
                Filters { changes: 4, chats: 1, ..Filters::default() },
            ),
        },
        Case {
            name: "In flight uses each card's own task, never its changes' tasks or queue place",
            facts: facts(
                &[goal(1, true)],
                &[queued(11, 1, Belongs::Goal(1)), queued(12, 3, Belongs::Nothing), queued(13, 2, Belongs::Chat(2))],
                &[chat(2, 40, false)],
            ),
            wall: wall(NOW),
            want: work(
                &[card(Item::Change(12), &[]), card(Item::Chat(2), &[13]), card(Item::Goal(1), &[11])],
                &[],
                &[],
                Filters { goals: 1, changes: 3, chats: 1, drafts: 0 },
            ),
        },
        Case {
            name: "In flight uses the higher task across all three kinds",
            facts: facts(
                &[goal(3, true)],
                &[queued(1, 2, Belongs::Nothing), queued(11, 1, Belongs::Chat(2))],
                &[chat(2, 20, false)],
            ),
            wall: wall(NOW),
            want: work(
                &[card(Item::Goal(3), &[]), card(Item::Chat(2), &[11]), card(Item::Change(1), &[])],
                &[],
                &[],
                Filters { goals: 1, changes: 2, chats: 1, drafts: 0 },
            ),
        },
        Case {
            name: "drafts use newest activity, then lower task",
            facts: facts(&[], &[], &[chat(3, 10, true), chat(2, 20, true), chat(1, 20, true)]),
            wall: wall(NOW),
            want: work(
                &[],
                &[card(Item::Draft(1), &[]), card(Item::Draft(2), &[]), card(Item::Draft(3), &[])],
                &[],
                Filters { drafts: 3, ..Filters::default() },
            ),
        },
        Case {
            name: "Landed includes wall",
            facts: facts(&[], &[landed(1, NOW, Belongs::Nothing)], &[]),
            wall: wall(NOW),
            want: work(&[], &[], &[1], Filters { changes: 1, ..Filters::default() }),
        },
        Case {
            name: "Landed includes exactly seven days ago",
            facts: facts(&[], &[landed(1, WEEK_AGO, Belongs::Nothing)], &[]),
            wall: wall(NOW),
            want: work(&[], &[], &[1], Filters { changes: 1, ..Filters::default() }),
        },
        Case {
            name: "Landed excludes one second before the week",
            facts: facts(&[], &[landed(1, WEEK_AGO - 1, Belongs::Nothing)], &[]),
            wall: wall(NOW),
            want: work(&[], &[], &[], Filters { changes: 1, ..Filters::default() }),
        },
        Case {
            name: "Landed excludes the future",
            facts: facts(&[], &[landed(1, NOW + 1, Belongs::Nothing)], &[]),
            wall: wall(NOW),
            want: work(&[], &[], &[], Filters { changes: 1, ..Filters::default() }),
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
            want: work(&[], &[], &[2, 3, 1], Filters { changes: 3, ..Filters::default() }),
        },
        Case {
            name: "the week saturates at the epoch",
            facts: facts(&[], &[landed(1, 0, Belongs::Nothing)], &[]),
            wall: wall(1),
            want: work(&[], &[], &[1], Filters { changes: 1, ..Filters::default() }),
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
            want: work(&[], &[], &[2], Filters { changes: 2, ..Filters::default() }),
        },
        Case {
            name: "first goal row wins, including ended before live",
            facts: facts(&[goal(1, false), goal(1, true)], &[queued(11, 1, Belongs::Goal(1))], &[]),
            wall: wall(NOW),
            want: work(
                &[card(Item::Change(11), &[])],
                &[],
                &[],
                Filters { goals: 1, changes: 1, ..Filters::default() },
            ),
        },
        Case {
            name: "first live goal row wins over its ended row",
            facts: facts(&[goal(2, true), goal(2, false), goal(1, true)], &[], &[]),
            wall: wall(NOW),
            want: work(
                &[card(Item::Goal(2), &[]), card(Item::Goal(1), &[])],
                &[],
                &[],
                Filters { goals: 2, ..Filters::default() },
            ),
        },
        Case {
            name: "first change row wins before sorting, including its owner and state",
            facts: facts(
                &[goal(1, true)],
                &[queued(11, 2, Belongs::Goal(1)), landed(11, NOW, Belongs::Chat(2))],
                &[chat(2, 30, false)],
            ),
            wall: wall(NOW),
            want: work(&[card(Item::Goal(1), &[11])], &[], &[], Filters { goals: 1, changes: 1, ..Filters::default() }),
        },
        Case {
            name: "first chat row wins, including draft and activity",
            facts: facts(
                &[],
                &[queued(11, 1, Belongs::Chat(2)), queued(12, 2, Belongs::Nothing)],
                &[chat(2, 10, true), chat(2, 90, false), chat(3, 20, true)],
            ),
            wall: wall(NOW),
            want: work(
                &[card(Item::Change(12), &[]), card(Item::Chat(2), &[11])],
                &[card(Item::Draft(3), &[]), card(Item::Draft(2), &[])],
                &[],
                Filters { drafts: 2, goals: 0, changes: 2, chats: 1 },
            ),
        },
        Case {
            name: "task numbers are deduplicated within each kind alone",
            facts: facts(&[goal(1, true)], &[queued(1, 1, Belongs::Chat(1))], &[chat(1, 30, true)]),
            wall: wall(NOW),
            want: work(
                &[card(Item::Goal(1), &[]), card(Item::Chat(1), &[1])],
                &[card(Item::Draft(1), &[])],
                &[],
                Filters { drafts: 1, goals: 1, changes: 1, chats: 1 },
            ),
        },
        milestone_project(true),
        milestone_project(false),
        Case {
            name: "an undrawn milestone leaves its live goal a card",
            facts: facts(&[Goal { milestone: Some(100), ..goal(3, true) }], &[], &[]),
            wall: wall(NOW),
            want: work(&[card(Item::Goal(3), &[])], &[], &[], Filters { goals: 1, ..Filters::default() }),
        },
        whole_project(),
    ];
    for case in cases {
        let before = case.facts.clone();
        let got = work::place(&case.facts, case.wall);
        assert_eq!(got.in_flight, case.want.in_flight, "{}", case.name);
        assert_eq!(got.drafts, case.want.drafts, "{}", case.name);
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
            &[],
            &[2],
            Filters { goals: 5, changes: 2, ..Filters::default() },
        ),
    }
}

// The whole story's work.html: two goals, an independent change, a chat and two drafts.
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
            &[chat(3, 70, false), chat(4, 60, true), chat(5, 50, true)],
        ),
        wall: wall(NOW),
        want: work(
            &[
                card(Item::Change(12), &[]),
                card(Item::Chat(3), &[13, 17]),
                card(Item::Goal(2), &[15, 18]),
                card(Item::Goal(1), &[11, 14]),
            ],
            &[card(Item::Draft(4), &[]), card(Item::Draft(5), &[])],
            &[16, 15, 14, 17],
            Filters { drafts: 2, goals: 2, changes: 9, chats: 1 },
        ),
    }
}

use crate::{Address, Domain, Event, Place, Request, WorkFilter, tests::fixtures as f};
use jig_client::{Down, Readable, Readout, Up, Watchable, contract as c};
use skein_lib::{Queue, Token, Writer};
use temper_client_protocol_wire::{self as wire, v1 as w};

const GOALS_LABEL: u32 = 8;
const MILESTONES_LABEL: u32 = 9;

struct Fixture {
    root: Domain,
    out: Queue<Request>,
    goals: Token,
    chats: Token,
    changes: Token,
    drafts: Token,
    needs: Token,
    milestones: Option<Token>,
    approvals: Token,
}
impl Fixture {
    fn new() -> Self {
        Self::open(false)
    }
    fn open(with_milestones: bool) -> Self {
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
        let mut out = super::welcome::event(
            &mut root,
            Event::Went { place: Place::Address(Address::Work { project: f::PROJECT, filter: WorkFilter::All }) },
        );
        let mut goals = None;
        let mut chats = None;
        let mut changes = None;
        let mut drafts = None;
        let mut needs = None;
        let mut milestones = None;
        for request in &out {
            if let Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } },
            } = request
            {
                match subject {
                    Watchable::Jig(c::Subject::Tasks { query, .. }) => {
                        if query.label == Some(MILESTONES_LABEL) {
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
                        } else if Some(subject.clone()) == crate::forge::drafts::watch(f::PROJECT, &f::limits().forge) {
                            drafts = Some(*watch);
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
            goals: goals.unwrap(),
            chats: chats.unwrap(),
            changes: changes.unwrap(),
            drafts: drafts.unwrap(),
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
        self.up(Up::Watched {
            watch,
            event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
                ended_mark: 0,
                rows: list(rows),
                more: false,
            }))),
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
    fn drafts(&mut self, rows: &[w::LandedDraft]) {
        let panel = w::DraftsPanel { project: f::PROJECT, drafts: list(rows) };
        self.up(Up::FamilyDelivered {
            watch: self.drafts,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::drafts_panel(&panel),
            },
            digest: [0; 32],
        });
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
            project: f::PROJECT,
            landing: b"main".as_slice().into(),
            queues: list(&[w::ChangesQueue {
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
    assert!(!work::facts(&fixture.root, f::PROJECT).unwrap().known.in_flight(), "changes unread");
    fixture.panel();
    fixture.drafts(&[]);
    for request in &fixture.out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down { down: Down::Read { what: Readable::Jig(c::Read::Task { .. }), .. } },
        } = request
        {
            panic!("changes need no task reads");
        }
    }
    // A read document makes the person's chat a draft, independent of its changes.
    let facts = work::facts(&fixture.root, f::PROJECT).expect("all lists answered");
    assert_eq!(facts.goals, list(&[goal(1, true), goal(2, false)]));
    assert_eq!(facts.chats, list(&[chat(3, 30, true)]), "live/closed duplicate kept once");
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
    assert_eq!(work::place(&facts, wall(NOW)).drafts, list(&[card(Item::Draft(3), &[])]));
    assert_eq!(work::facts(&fixture.root, 99), None);
}

#[test]
fn shown_requires_a_count_and_respects_only_its_own_override() {
    use work::{Overrides, Shown};
    for (filters, overrides, want) in [
        (Filters::default(), Overrides::default(), Shown { drafts: false, goals: false, changes: false, chats: false }),
        (
            Filters { drafts: 1, goals: 1, changes: 1, chats: 1 },
            Overrides::default(),
            Shown { drafts: true, goals: true, changes: true, chats: true },
        ),
        (
            Filters { drafts: 1, goals: 1, changes: 1, chats: 1 },
            Overrides { goals: true, changes: false },
            Shown { drafts: true, goals: false, changes: true, chats: true },
        ),
        (
            Filters { drafts: 1, goals: 1, changes: 1, chats: 1 },
            Overrides { goals: false, changes: true },
            Shown { drafts: true, goals: true, changes: false, chats: true },
        ),
    ] {
        assert_eq!(work::shown(&filters, overrides), want);
    }
}

#[test]
fn only_read_hidden_settings_override_filters() {
    use work::Overrides;
    for (value, want) in [
        (Some(None), Overrides::default()),
        (None, Overrides::default()),
        (Some(Some([true, true])), Overrides::default()),
        (Some(Some([false, false])), Overrides { goals: true, changes: true }),
        (Some(Some([false, true])), Overrides { goals: true, changes: false }),
    ] {
        let mut root = crate::unlinked(&work_limits(), f::SEED);
        let watch = f::start(&mut root, List::uncapped());
        let out = super::welcome::deliver(&mut root, watch, c::Delivery::Me(Box::new(f::chats::me())));
        let mut kind7 = None;
        for request in &out {
            if let Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Family { record, .. } } },
            } = request
                && let w::Read::Setting(setting) = &wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read
                && setting.kind == 7
            {
                kind7 = Some(*read);
            }
        }
        if let Some(value) = value {
            let result = match value {
                None => Readout::Jig(c::ReadResult::None(c::ReadNone::Refused)),
                Some([goals, changes]) => {
                    let ways = w::ProjectWays { drafts: true, goals, changes, way: 0 };
                    let mut bytes = Writer::new(
                        usize::try_from(
                            ways.measure(&temper_client_protocol_wire::v1::CEILINGS).expect("within ceilings"),
                        )
                        .unwrap(),
                    );
                    ways.write(&temper_client_protocol_wire::v1::CEILINGS, &mut bytes).unwrap();
                    Readout::Family {
                        family: wire::FORGE,
                        record: Some(wire::setting_answer(&w::SettingAnswer {
                            areas_from: None,
                            combine_from: None,
                            files: List::with_capacity(0),
                            revision: None,
                            value: Some(bytes.finish()),
                        })),
                    }
                }
            };
            super::welcome::event(
                &mut root,
                Event::Client { event: jig_client::Event::Up { up: Up::ReadDone { read: kind7.unwrap(), result } } },
            );
        }
        assert_eq!(work::overrides(&root, f::PROJECT), want, "{value:?}");
        assert_eq!(work::overrides(&root, 99), Overrides::default());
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

fn draft(path: &[u8], ready: bool, goal: Option<u64>, at: u64) -> w::LandedDraft {
    w::LandedDraft {
        forge: 1,
        owner: b"owner".as_slice().into(),
        name: b"repo".as_slice().into(),
        path: path.into(),
        branch: b"main".as_slice().into(),
        commit: b"abc".as_slice().into(),
        title: b"Catch up".as_slice().into(),
        writer: 9,
        at: wall(at).as_nanos(),
        chat: Some(8),
        goal,
        ready,
    }
}
#[test]
fn landed_drafts_place_only_when_listed_and_mix_newest_first_with_chats() {
    let mut facts = facts(&[], &[], &[chat(2, 36_000, true), chat(1, 36_000, true)]);
    for row in [
        draft(b"new.md", true, None, 39_600),
        draft(b"not-ready.md", false, None, 50_000),
        draft(b"started.md", true, Some(42), 50_000),
        draft(b"neither.md", false, Some(42), 50_000),
        draft(b"z.md", true, None, 36_000),
        draft(b"a.md", true, None, 36_000),
    ] {
        facts.landed.push(work::LandedDraft::row(&row)).unwrap();
    }
    let base = facts.landed.get(5).unwrap().clone();
    for row in [
        work::LandedDraft { name: b"aaa".as_slice().into(), ..base.clone() },
        work::LandedDraft { owner: b"aaa".as_slice().into(), ..base.clone() },
        work::LandedDraft { forge: 0, ..base },
    ] {
        facts.landed.push(row).unwrap();
    }
    facts.landed.push(facts.landed.get(0).unwrap().clone()).unwrap();
    let placed = work::place(&facts, wall(NOW));
    assert!(placed.in_flight.is_empty());
    assert_eq!(
        placed.drafts,
        list(&[
            card(Item::Landed(0), &[]),
            card(Item::Draft(1), &[]),
            card(Item::Draft(2), &[]),
            card(Item::Landed(8), &[]),
            card(Item::Landed(7), &[]),
            card(Item::Landed(6), &[]),
            card(Item::Landed(5), &[]),
            card(Item::Landed(4), &[]),
        ])
    );
    assert_eq!(placed.filters.drafts, 8);
    facts.chats.clear();
    let placed = work::place(&facts, wall(NOW));
    assert_eq!(placed.filters.drafts, 6);
    assert!(work::shown(&placed.filters, work::Overrides::default()).drafts);
}
#[test]
fn facts_give_in_flight_before_drafts_and_gather_the_wire_rows() {
    let mut fixture = Fixture::new();
    fixture.lists();
    fixture.panel();
    let facts = work::facts(&fixture.root, f::PROJECT).unwrap();
    let placed = work::place(&facts, wall(NOW));
    assert!(facts.known.in_flight());
    assert!(!placed.known);
    assert!(placed.in_flight.as_slice().contains(&card(Item::Goal(1), &[11, 15])));
    assert!(placed.drafts.is_empty());
    assert!(placed.landed.is_empty());
    assert_eq!(placed.filters, Filters::default());
    let rows = [
        draft(b"ready.md", true, None, 40),
        draft(b"started.md", true, Some(42), 50),
        draft(b"later.md", false, None, 60),
    ];
    fixture.drafts(&rows);
    let facts = work::facts(&fixture.root, f::PROJECT).unwrap();
    let mut expected = List::uncapped();
    for row in &rows {
        expected.push(work::LandedDraft::row(row)).unwrap();
    }
    assert_eq!(facts.landed, expected);
    assert_eq!(work::place(&facts, wall(NOW)).drafts, list(&[card(Item::Landed(0), &[]), card(Item::Draft(3), &[])]));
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
        for watch in [fixture.goals, fixture.needs, fixture.chats, fixture.changes, fixture.drafts] {
            fixture.up(Up::WatchEnded { watch, end: reason });
        }
        let facts = work::facts(&fixture.root, f::PROJECT).unwrap();
        assert!(facts.known.all());
        let placed = work::place(&facts, wall(NOW));
        assert!(placed.known);
        assert!(placed.in_flight.is_empty());
        assert!(placed.drafts.is_empty());
        assert!(placed.landed.is_empty());
        assert_eq!(placed.filters, Filters::default());
    }
}
#[test]
fn work_goals_and_changes_keep_the_drafts_watch_until_leaving() {
    let mut fixture = Fixture::new();
    fixture.lists();
    fixture.panel();
    fixture.drafts(&[draft(b"ready.md", true, None, 40)]);
    fixture.out = Queue::uncapped();
    for address in [
        Address::Goals { project: f::PROJECT, filter: crate::GoalsFilter::All },
        Address::Changes { project: f::PROJECT },
        Address::Work { project: f::PROJECT, filter: WorkFilter::Drafts },
    ] {
        let out = super::welcome::event(&mut fixture.root, Event::Went { place: Place::Address(address) });
        for request in &out {
            if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch } } } =
                request
            {
                assert_ne!(*watch, fixture.drafts);
            }
            if let Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: Down::Open { subject, .. } },
            } = request
            {
                assert_ne!(Some(subject.clone()), crate::forge::drafts::watch(f::PROJECT, &work_limits().forge));
            }
        }
        assert_eq!(work::facts(&fixture.root, f::PROJECT).unwrap().landed.len(), 1);
    }
    let flight = work::place(&work::facts(&fixture.root, f::PROJECT).unwrap(), wall(NOW)).in_flight;
    let out = super::welcome::event(
        &mut fixture.root,
        Event::Went { place: Place::Address(Address::Home { project: f::PROJECT }) },
    );
    let mut closed = false;
    for request in &out {
        if *request
            == (Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch: fixture.drafts } },
            })
        {
            closed = true;
        }
    }
    assert!(closed);
    assert!(fixture.root.pages().drafts().is_none());
    assert_eq!(work::place(&work::facts(&fixture.root, f::PROJECT).unwrap(), wall(NOW)).in_flight, flight);
    super::welcome::event(
        &mut fixture.root,
        Event::Went { place: Place::Address(Address::Work { project: f::PROJECT, filter: WorkFilter::All }) },
    );
    assert_eq!(work::place(&work::facts(&fixture.root, f::PROJECT).unwrap(), wall(NOW)).in_flight, flight);
}

#[test]
fn main_landings_group_goals_but_keep_chat_and_unread_changes_and_count_goal_branches() {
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
    assert_eq!(got.goal_branches, 2, "each goal-branch task once, only in the window");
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
        &facts(&[goal(1, true)], &[old, newest, chat_change, queued(14, 1, Belongs::Chat(3))], &[chat(3, NOW, false)]),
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
        fixture.drafts(&[]);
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
    assert!(!work.known);
    assert!(work.drafts.is_empty());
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
