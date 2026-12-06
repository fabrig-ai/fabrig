//! A project's decided watch receives joined task facts (temper/docs/design/client/forge/records.md, 6).
use super::{change_facts, documents::settle_documents};
use crate::{Delivery, Domain, Event, Limits, PartyInput, PartyRequest, Record, Request, StoreInput, StoreRequest};
use jig_domain_core as core;
use jig_domain_core::test_access;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, ReplyTo, Token, Wall};
use temper_engine_domain_forge as forge;
use temper_protocol_reaches::{Class, Kind, Reach, Reason};

const PROJECT: u32 = 1;
const OTHER_PROJECT: u32 = 2;
const PARTY: u64 = 1;
const SIGN_IN: u64 = 10;
const WATCHER: Token = Token::new(100);
// The shared three-task fixture in change_facts::lineage.
const MILESTONE: u64 = 1;
const GOAL: u64 = 2;
const TASK: u64 = 3;
const MILESTONE_TITLE: &[u8] = b"Store shape";
const TASK_TITLE: &[u8] = b"Change";
const GOAL_TITLE: &[u8] = b"Repair 1 test failing in after";
const END: Wall = Wall::from_nanos(20);

struct World {
    root: Domain,
    env: Env<Limits>,
}

struct Update {
    document: Option<forge::DecisionsView>,
    loads: List<(u64, Token)>,
}

impl World {
    fn new(live: &[tasks::TaskRecord], decisions: &[(u64, Option<u64>)]) -> Self {
        let mut records = List::uncapped();
        for row in [
            people::Stored::Person {
                number: PARTY,
                identity: people::Identity {
                    key: people::IdentityKey { provider: 0, subject: b"decider".as_slice().into() },
                    login: Box::new([]),
                    name: Box::new([]),
                },
            },
            people::Stored::SignIn { number: SIGN_IN, person: PARTY, expires: Wall::from_nanos(100) },
            people::Stored::Roles {
                project: PROJECT,
                holdings: Box::new([people::Holding { person: PARTY, role: people::Role::Owner }]),
            },
        ] {
            records.push(Record::Core(core::Record::People(row))).unwrap();
        }
        for (index, &(task, goal)) in decisions.iter().enumerate() {
            records
                .push(Record::Forge {
                    row: Box::new(forge::Stored::Decided(forge::Decided {
                        goal,
                        project: PROJECT,
                        number: u32::try_from(index.checked_add(1).unwrap()).unwrap(),
                        party: PARTY,
                        task,
                        at: Wall::EPOCH,
                        question: b"Which approach?".as_slice().into(),
                        options: Box::new([b"First".as_slice().into(), b"Second".as_slice().into()]),
                        took: Some(0),
                        why: b"It fits".as_slice().into(),
                        overturned: false,
                        reach: Reach {
                            kind: Kind::Wording,
                            class: Class::Decide,
                            reason: Reason::Kind,
                            under: 0,
                            sets: 0,
                            matched: 0,
                            dial: temper_protocol_reaches::Dial::AsSet,
                            words: None,
                        },
                        answered: None,
                        suggestion: None,
                    })),
                })
                .unwrap();
        }
        let (root, env) = change_facts::root_with(live, records.as_slice());
        Self { root, env }
    }

    fn send(&mut self, event: Event) {
        crate::try_step(&mut self.root, &self.env, event).unwrap();
        self.root.reclaim();
    }

    fn watch(&mut self) -> Update {
        self.send(Event::Party(PartyInput::Watch {
            watcher: WATCHER,
            sign_in: SIGN_IN,
            subject: core::documents::Watched::Application {
                scope: people::ApplicationScope::Project(PROJECT),
                connector: self.root.config.forge_connector,
                subject: Token::new(forge::decided_subject(PROJECT)),
            },
            window: core::documents::Window { rows: 1, after: None },
        }));
        self.update()
    }

    fn update(&mut self) -> Update {
        let mut update = Update { document: None, loads: List::uncapped() };
        for request in settle_documents(&mut self.root, &self.env) {
            if let Request::Party(PartyRequest::Deliver(Delivery::ForgeDocument { watcher: WATCHER, document })) =
                request
            {
                let forge::Document::Decisions(view) = *document else {
                    panic!("decided watch received another subject")
                };
                assert!(update.document.replace(view).is_none());
            } else if let Request::Store(StoreRequest::Engine(core::engine::store::Out::Load {
                load,
                range: core::engine::store::Range::Read(range),
            })) = request
                && let core::reads::Scope::Task { task } = range.scope
            {
                assert_eq!(range.party, PARTY, "the watch reads as its party");
                update.loads.push((task, load)).unwrap();
            }
        }
        if update.document.is_some() {
            self.send(Event::Party(PartyInput::Delivered { watcher: WATCHER }));
        }
        update
    }

    fn answer(&mut self, load: Token, row: Option<tasks::TaskRecord>) -> Update {
        self.answer_joined(load, row, Box::new([]))
    }

    fn answer_joined(
        &mut self,
        load: Token,
        row: Option<tasks::TaskRecord>,
        linked: Box<[Box<tasks::TaskRecord>]>,
    ) -> Update {
        use core::engine::store;
        let rows: Box<[core::reads::Row]> = match row {
            Some(row) => {
                let mut ancestors = List::uncapped();
                for record in &linked {
                    ancestors.push(record.number).unwrap();
                }
                Box::new([core::reads::Row {
                    value: core::Record::Tasks(tasks::Stored::Ended(Box::new(row))),
                    owner: None,
                    summary: None,
                    ancestors: ancestors.into_boxed(),
                    related: None,
                    unjoined: None,
                    ended_read: None,
                    linked,
                    inbox: None,
                }])
            }
            None => Box::new([]),
        };
        let input = store::In::Loaded { load, result: store::Answer::Rows(store::Rows::Read { rows, next: None }) };
        self.send(Event::Store(StoreInput::Engine(input)));
        self.update()
    }

    fn task(&mut self, event: tasks::Event) -> Update {
        crate::tests::queue_task(&mut self.root, event);
        self.send(Event::Resume);
        self.update()
    }

    fn amend(&mut self, number: u64, words: &[u8]) -> Update {
        let row = test_access::core(&self.root.engine).tasks.task(number).unwrap();
        let spec = tasks::Spec { words: words.into(), ..row.spec.clone() };
        self.task(tasks::Event::Amend {
            reads_project: true,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(number)),
            by: tasks::Party::Person(PARTY),
            operation: tasks::Amend {
                task: number,
                message: row.last_message.checked_add(1).unwrap(),
                funder: None,
                stop_run: false,
                amendment: Box::new(tasks::Amendment {
                    wake_mark: None,
                    cadence: None,
                    name: None,
                    tracked: None,
                    addressed: None,
                    instructions: None,
                    release: None,
                    spec: Some(spec),
                    wake: None,
                    dependencies: None,
                    authority: None,
                    llm: None,
                    reason: b"Make the title clearer".as_slice().into(),
                }),
            },
        })
    }
}

impl Update {
    fn document(self) -> forge::DecisionsView {
        self.document.expect("decided watch delivered a document")
    }

    fn load(&self, task: u64) -> Token {
        let [(requested, owner)] = self.loads.as_slice() else {
            panic!("one ended load for {task}: {:?}; document: {:?}", self.loads, self.document)
        };
        assert_eq!(*requested, task);
        *owner
    }
}

fn ended(mut row: tasks::TaskRecord, ending: tasks::Ending) -> tasks::TaskRecord {
    row.phase = tasks::Phase::Ended(ending);
    row.ended_at = Some(END);
    row
}

fn done() -> tasks::Ending {
    tasks::Ending::Done(tasks::TaskResult::Report { words: Box::new([]) })
}

fn cancelled() -> tasks::Ending {
    tasks::Ending::Cancelled { by: tasks::Party::Task(GOAL), at: END, reason: Box::new([]), result: None }
}

fn facts(title: &[u8], milestone: Option<&[u8]>, ended: Option<forge::DecidedEnd>) -> forge::DecidedTask {
    let milestone = match milestone {
        Some(title) => Some(forge::ChangeFrom { task: MILESTONE, title: title.into() }),
        None => None,
    };
    forge::DecidedTask { title: title.into(), milestone, ended }
}

#[test]
fn live_decisions_use_chip_titles_and_the_tasks_milestone() {
    let mut rows = change_facts::lineage();
    rows[2].spec.words = b"Change\nThe rest of its words".as_slice().into();
    let mut world = World::new(&rows, &[(TASK, None), (MILESTONE, None)]);
    let show = world.watch();
    assert!(show.loads.is_empty());
    let view = show.document();
    assert_eq!(view.rows[0].facts, Some(facts(TASK_TITLE, Some(MILESTONE_TITLE), None)));
    assert_eq!(view.rows[1].facts, Some(facts(MILESTONE_TITLE, None, None)));
}

#[test]
fn decided_names_the_live_goal_it_started() {
    let mut rows = change_facts::lineage();
    rows[1].spec.words = skein_lib::bytes::concat(&[GOAL_TITLE, b"\nOnly the chip title is shown"]);
    let mut world = World::new(&rows, &[(TASK, Some(GOAL)), (TASK, None)]);
    let show = world.watch();
    assert!(show.loads.is_empty());
    let view = show.document();
    assert_eq!(view.rows[0].goal_title.as_deref(), Some(GOAL_TITLE));
    assert_eq!(view.rows[1].goal_title, None);
}

#[test]
fn loading_an_ended_goal_joins_its_title_and_marks_decided() {
    let [_, mut goal, mut task] = change_facts::lineage();
    goal.spec.words = GOAL_TITLE.into();
    goal.requester = tasks::Party::Person(PARTY);
    goal.root = GOAL;
    goal.depth = 0;
    goal.delegates = Box::new([]);
    task.requester = tasks::Party::Person(PARTY);
    task.root = TASK;
    task.depth = 0;
    let mut world = World::new(&[task], &[(TASK, Some(GOAL))]);
    let show = world.watch();
    let load = show.load(GOAL);
    assert!(show.document.is_none());
    let goal = ended(goal, done());
    let view = world.answer(load, Some(goal.clone())).document();
    assert_eq!(view.rows[0].goal_title.as_deref(), Some(GOAL_TITLE));
    let refresh = world.update().load(GOAL);
    let view = world.answer(refresh, Some(goal)).document();
    assert_eq!(view.rows[0].goal_title.as_deref(), Some(GOAL_TITLE));
    assert!(world.update().loads.is_empty(), "the same ended title does not keep marking the subject");
}

#[test]
fn amending_a_goal_started_by_a_decision_redelivers_its_title() {
    const AMENDED: &[u8] = b"Repair the parser test";
    let mut world = World::new(&change_facts::lineage(), &[(TASK, Some(GOAL))]);
    assert_eq!(world.watch().document().rows[0].goal_title.as_deref(), Some(b"Ship the store".as_slice()));
    let view = world.amend(GOAL, AMENDED).document();
    assert_eq!(view.rows[0].goal_title.as_deref(), Some(AMENDED));
}

#[test]
fn cold_decisions_share_each_ended_load_and_find_ended_milestones() {
    let mut world = World::new(&[], &[(TASK, None), (TASK, None)]);
    let show = world.watch();
    let load = show.load(TASK);
    assert!(show.document.is_none(), "the document waits for the party read");
    let [milestone, goal, task] = change_facts::lineage();
    let show = world.answer_joined(
        load,
        Some(ended(task, done())),
        Box::new([Box::new(ended(goal, done())), Box::new(ended(milestone, done()))]),
    );
    assert!(show.loads.is_empty(), "the duplicate shares the joined read");
    let view = show.document();
    for row in view.rows {
        assert_eq!(
            row.facts,
            Some(facts(TASK_TITLE, Some(MILESTONE_TITLE), Some(forge::DecidedEnd { at: END, done: true })))
        );
    }
}

#[test]
fn decided_ending_flags_distinguish_done_failed_and_cancelled() {
    for (ending, is_done) in
        [(done(), true), (tasks::Ending::Failed { reason: Box::new([]) }, false), (cancelled(), false)]
    {
        let mut row = change_facts::lineage()[2].clone();
        row.requester = tasks::Party::Person(PARTY);
        let mut world = World::new(&[], &[(TASK, None)]);
        let load = world.watch().load(TASK);
        let view = world.answer(load, Some(ended(row, ending))).document();
        assert_eq!(
            view.rows[0].facts,
            Some(facts(TASK_TITLE, None, Some(forge::DecidedEnd { at: END, done: is_done })))
        );
    }
}

#[test]
fn failed_and_foreign_decision_tasks_keep_rows_without_facts() {
    let mut foreign = ended(change_facts::lineage()[2].clone(), done());
    foreign.project = OTHER_PROJECT;
    for result in [None, Some(foreign)] {
        let mut world = World::new(&[], &[(TASK, None)]);
        let load = world.watch().load(TASK);
        let show = world.answer(load, result);
        assert!(show.loads.is_empty(), "neither retry a failed load nor walk a foreign row");
        let view = show.document();
        assert_eq!(view.rows.len(), 1);
        assert_eq!(view.rows[0].task, TASK);
        assert_eq!(view.rows[0].facts, None);
    }
}

#[test]
fn ending_a_watched_decision_task_delivers_its_ending() {
    let mut world = World::new(&change_facts::lineage(), &[(TASK, None)]);
    world.watch();
    world.env.wall = END;
    let show = world.task(tasks::Event::Cancel {
        reply_to: ReplyTo::new(WATCHER),
        by: tasks::Party::Task(GOAL),
        operation: tasks::Cancel { task: TASK, reason: b"Stop".as_slice().into(), grace: None, message: None },
    });
    let load = show.load(TASK);
    let row = ended(change_facts::lineage()[2].clone(), cancelled());
    let view = world.answer(load, Some(row)).document();
    assert_eq!(
        view.rows[0].facts,
        Some(facts(TASK_TITLE, Some(MILESTONE_TITLE), Some(forge::DecidedEnd { at: END, done: false })))
    );
}

#[test]
fn amending_a_decision_task_or_milestone_delivers_the_new_title() {
    const AMENDED: &[u8] = b"New title";
    for (amended, title, milestone) in [(TASK, AMENDED, MILESTONE_TITLE), (MILESTONE, TASK_TITLE, AMENDED)] {
        let mut world = World::new(&change_facts::lineage(), &[(TASK, None)]);
        world.watch();
        let view = world.amend(amended, AMENDED).document();
        assert_eq!(view.rows[0].facts, Some(facts(title, Some(milestone), None)));
    }
}

#[test]
fn decided_evicts_the_least_recent_document_use_at_4096_tasks() {
    const KEPT: u64 = 4096;
    const TOUCHED: u64 = 1;
    const EVICTED: u64 = 2;
    const NEW: u64 = KEPT + 1;
    let mut world = World::new(&[], &[(TOUCHED, None)]);
    let mut row = ended(change_facts::lineage()[2].clone(), done());
    row.requester = tasks::Party::Person(PARTY);
    for task in 1..=KEPT {
        drop(world.root.page_tasks.decided.insert((PARTY, task), b"Change".as_slice().into()));
    }
    let load = world.watch().load(TOUCHED);
    row.number = TOUCHED;
    let view = world.answer(load, Some(row)).document();
    assert!(view.rows[0].facts.is_some(), "only the party answer admits a cached title");
    drop(world.root.page_tasks.decided.insert((PARTY, NEW), b"New".as_slice().into()));
    for (task, cached) in [(TOUCHED, true), (EVICTED, false), (NEW, true)] {
        assert_eq!(world.root.page_tasks.decided.get((PARTY, task)).is_some(), cached, "cached task {task}");
    }
}
