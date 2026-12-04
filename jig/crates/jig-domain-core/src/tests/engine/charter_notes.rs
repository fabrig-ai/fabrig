//! Application-only charter erasure through held store loads and page writes.

use super::{Engine, Event, Request, application, engine, entry, environment, fixtures, fresh_engine, line};
use crate::engine::{Peer, store};
use crate::{Key, Limits, Record, Write};
use jig_domain_notes as notes;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Map, Queue, Token};

const CHARTER: u32 = 12;
const OTHER: u32 = 13;
const LIVE: u64 = 21;
const ENDED: u64 = 22;
const OTHER_LIVE: u64 = 23;
const UNKNOWN: u64 = 24;
const OWNER: Token = Token::new(67);

const fn goal(task: u64) -> notes::Scope {
    notes::Scope::Goal { project: 1, goal: task }
}

fn owner(task: u64, charter: u32) -> tasks::TaskRecord {
    let mut row = fixtures::ended_report(task, tasks::Party::Person(1));
    row.agent_mut().expect("agent owner").charter = charter;
    row
}

fn live(task: u64, charter: u32) -> tasks::TaskRecord {
    let mut row = owner(task, charter);
    row.phase = tasks::Phase::Waiting;
    row.ended_at = None;
    row.result_position = 0;
    row
}

struct World {
    engine: Engine,
    env: Env<Limits>,
    records: Map<Key, Record>,
}

impl World {
    fn new() -> Self {
        let mut env = environment();
        env.limits.load_slots = 1;
        env.limits.notes.load_rows = 2;
        let mut engine = fresh_engine(&env.limits);
        fixtures::restore(&mut engine.core, &env.limits, Box::new([live(LIVE, CHARTER), live(OTHER_LIVE, OTHER)]));
        for (number, charter) in [(LIVE, CHARTER), (OTHER_LIVE, OTHER)] {
            assert_eq!(engine.core.tasks.task(number).unwrap().executor(), tasks::Executor::Agent { charter });
        }
        assert!(engine.core.tasks.task(ENDED).is_none());
        let ended = Record::Tasks(tasks::Stored::Ended(Box::new(owner(ENDED, CHARTER))));
        let mut records = Map::with_capacity(19);
        assert!(records.insert(ended.key(), ended).expect("ended fixture fits").is_none());
        for (name, scope) in [
            (1, goal(LIVE)),
            (2, goal(ENDED)),
            (3, goal(ENDED)),
            (4, goal(ENDED)),
            (5, goal(OTHER_LIVE)),
            (6, notes::Scope::Project { project: 1 }),
            (7, notes::Scope::Party { party: 1 }),
            (8, goal(UNKNOWN)),
            (9, notes::Scope::Goal { project: 2, goal: LIVE }),
        ] {
            let mut line = line(name);
            let mut entry = entry(name);
            line.scope = scope.clone();
            entry.scope = scope;
            if name == 7 {
                entry.body = Box::new([]);
            }
            for record in [notes::Record::Line(line), notes::Record::Entry(entry)] {
                let record = Record::Notes(record);
                assert!(records.insert(record.key(), record).expect("note fixtures fit").is_none());
            }
        }
        Self { engine, env, records }
    }

    fn step(&mut self, event: Event) -> Queue<Request> {
        let mut out = Queue::uncapped();
        engine::step(&mut self.engine, &self.env, event, &mut out);
        engine::reclaim(&mut self.engine);
        out
    }

    fn read(&self, range: store::Range) -> store::Answer {
        match range {
            store::Range::Notes(range @ notes::Range::Goals { .. }) => {
                let mut records = List::with_capacity(self.env.limits.notes.load_rows);
                for (key, record) in &self.records {
                    if let Key::Notes(key) = key
                        && range.contains(key)
                        && records.push(record.clone()).is_err()
                    {
                        return super::notes_records(records.into_boxed(), true);
                    }
                }
                super::notes_records(records.into_boxed(), false)
            }
            store::Range::Record(key @ Key::Tasks(tasks::Key::Ended(_))) => {
                let records: Box<[Record]> = match self.records.get(&key) {
                    Some(row) => Box::new([row.clone()]),
                    None => Box::new([]),
                };
                super::notes_records(records, false)
            }
            range @ (store::Range::Record(_)
            | store::Range::Proposal { .. }
            | store::Range::Window { .. }
            | store::Range::Notes(_)
            | store::Range::Read(_)
            | store::Range::Output { .. }
            | store::Range::Start { .. }) => panic!("unexpected store range: {range:?}"),
        }
    }

    fn erase(&mut self, refuse_continuation: bool) -> (u64, u64, Result<(), application::EraseCharterNotesFailure>) {
        const MAX_STEPS: u32 = 32;
        let mut out =
            self.step(Event::Application(application::In::EraseCharterNotes { owner: OWNER, charter: CHARTER }));
        for _ in 0..MAX_STEPS {
            let mut next = None;
            let mut answer = None;
            while let Some(request) = out.pop() {
                match request {
                    Request::Write(Write::Erase(key @ Key::Notes(_))) => {
                        assert!(next.is_none(), "the next load is held after the page erasures");
                        assert!(self.records.remove(&key).is_some(), "erase each note key once: {key:?}");
                    }
                    Request::Held(Peer::Store(store::Out::Load { load, range })) => {
                        assert!(next.replace((load, range)).is_none(), "only one load in flight");
                    }
                    Request::Held(Peer::Application(application::Out::CharterNotesErased {
                        owner,
                        scopes,
                        notes,
                        result,
                    })) => {
                        assert_eq!(owner, OWNER);
                        assert!(answer.replace((scopes, notes, result)).is_none(), "one terminal");
                    }
                    other @ (Request::Write(_)
                    | Request::Ask(..)
                    | Request::AskApplication(_)
                    | Request::AskDecided(..)
                    | Request::Held(_)
                    | Request::Now(_)) => panic!("unexpected port output: {other:?}"),
                }
            }
            if let Some(answer) = answer {
                assert!(next.is_none(), "terminal ends the walk");
                return answer;
            }
            let (load, range) = next.expect("walk progresses to a load or answers");
            let answer =
                if refuse_continuation && let store::Range::Notes(notes::Range::Goals { after: Some(_) }) = &range {
                    store::Answer::Failed(store::Failure::Busy)
                } else {
                    self.read(range)
                };
            out = self.step(Event::Store(store::In::Loaded { load, result: answer }));
        }
        panic!("walk did not reach a terminal");
    }

    fn assert_notes(&self, expected: &[u64]) {
        let mut entries = List::with_capacity(self.records.len());
        let mut lines = List::with_capacity(self.records.len());
        for (key, _) in &self.records {
            if let Key::Notes(key) = key {
                match key {
                    notes::Key::Entry { name } => entries.push(*name).expect("bounded entries"),
                    notes::Key::Line { name, .. } => lines.push(*name).expect("bounded lines"),
                }
            }
        }
        let mut lines = lines.into_boxed();
        lines.sort_unstable();
        assert_eq!(entries.as_slice(), expected);
        assert_eq!(lines.as_ref(), expected);
    }
}

#[test]
fn a_charter_erases_its_live_and_ended_tasks_notes_once_through_the_application_port() {
    let mut world = World::new();
    let (scopes, notes, result) = world.erase(false);
    assert_eq!((scopes, notes), (2, 4));
    result.expect("the walk succeeds");
    world.assert_notes(&[5, 6, 7, 8, 9]);

    let (scopes, notes, result) = world.erase(false);
    assert_eq!((scopes, notes), (0, 0));
    result.expect("the walk succeeds");
}

#[test]
fn a_charter_request_waits_for_the_notes_child_to_finish_its_current_operation() {
    const READER: Token = Token::new(68);
    let env = environment();
    let mut world = World { engine: fresh_engine(&env.limits), env, records: Map::with_capacity(0) };
    let scopes = List::from_boxed(Box::new([notes::Scope::Deployment]));
    let out = world.step(Event::Application(application::In::Index { owner: READER, scopes, most: 1 }));
    let load = super::notes_page(&out, super::notes_lines());

    let out = world.step(Event::Application(application::In::EraseCharterNotes { owner: OWNER, charter: CHARTER }));
    assert!(out.is_empty(), "the request waits, with no refusal or competing page load: {out:?}");

    let result = super::notes_records(Box::new([]), false);
    let out = world.step(Event::Store(store::In::Loaded { load, result }));
    let first = super::notes_page(&out, notes::Range::Goals { after: None });
    let result = world.read(store::Range::Notes(notes::Range::Goals { after: None }));
    let mut out = world.step(Event::Store(store::In::Loaded { load: first, result }));
    let Some(Request::Held(Peer::Application(application::Out::CharterNotesErased {
        owner: OWNER,
        scopes: 0,
        notes: 0,
        result: Ok(()),
    }))) = out.pop()
    else {
        panic!("the resumed walk answers on its empty page");
    };
    assert!(out.is_empty());
}

#[test]
fn a_refused_charter_page_reports_its_reason_and_keeps_preceding_erasures() {
    let mut world = World::new();
    let (scopes, notes, result) = world.erase(true);
    let Err(application::EraseCharterNotesFailure::Load(store::Failure::Busy)) = result else {
        panic!("the terminal preserves the store's refusal: {result:?}");
    };
    assert_eq!((scopes, notes), (2, 2));
    world.assert_notes(&[3, 4, 5, 6, 7, 8, 9]);
}
