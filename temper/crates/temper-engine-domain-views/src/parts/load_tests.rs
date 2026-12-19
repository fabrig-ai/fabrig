#![expect(
    clippy::disallowed_methods,
    clippy::arithmetic_side_effects,
    clippy::wildcard_enum_match_arm,
    reason = "step tests serve the loads from a fixture with ordinary iterators"
)]
use super::attention::chat_tests::{PRODUCING, PROJECT, changes, chat_facts};
use super::*;
use jig_domain_contract::parts::{RelatedTask, TaskFacts};
use jig_domain_core::documents::{PartAsk, TaskLine};
use skein_lib::{Env, Queue, Time};
use skein_lib::{List, Reader};
use temper_client_protocol_wire::v1::{self as w, Record as _};
use temper_engine_domain_store::Record;

const CONNECTOR: u16 = 1;
const GOAL: u64 = 1; // The chat fixture's own task.
const OTHER_GOAL: u64 = 9;

/// One note of the goal's scope: its name, description and the wall its entry last changed.
type Note = (u64, &'static [u8], u64);

fn scope(goal: u64) -> notes::Scope {
    notes::Scope::Goal { project: PROJECT, goal }
}

fn line(goal: u64, (name, description, _): Note) -> notes::Line {
    notes::Line { scope: scope(goal), name, description: description.into(), revision: 1 }
}

fn entry(goal: u64, (name, description, changed): Note) -> notes::Entry {
    notes::Entry {
        name,
        scope: scope(goal),
        description: description.into(),
        body: b"body".as_slice().into(),
        references: List::with_capacity(0),
        author: notes::Author::Task { task: 1, attempt: 1 },
        revision: 1,
        changed: Wall::from_nanos(changed),
    }
}

fn ask_for(memory: &mut Memory, forge: &forge::Domain, row: &TaskLine, facts: &TaskFacts, kind: u32) -> Next {
    let ask = core::PartsAsk {
        token: Token::new(1),
        party: 1,
        kinds: List::from_boxed(Box::new([PartAsk { owner: wire::FORGE, kind, version: wire::CLIENT_VERSION }])),
        rows: List::from_boxed(Box::new([row.clone()])),
        facts: List::from_boxed(Box::new([facts.clone()])),
    };
    let inputs = Inputs { card_paths: Map::with_capacity(0), recipe_words: Map::with_capacity(0) };
    super::ask(memory, forge, CONNECTOR, CONNECTOR, ask, inputs, Full::NONE)
}

fn plain() -> forge::Domain {
    changes(PROJECT, PRODUCING, PRODUCING)
}

/// What a read of the goal's part came to: the part's bytes, and the store loads it took.
struct Read {
    part: MadePart,
    loads: usize,
}

/// Answer each load a part read asks for from `kept`, the notes of the goal's scope.
fn read(
    memory: &mut Memory,
    forge: &forge::Domain,
    kept: &[Note],
    row: &TaskLine,
    facts: &TaskFacts,
    kind: u32,
) -> Read {
    let limits = jig_test_profile::limits().engine.notes;
    let mut loads = 0;
    let mut next = ask_for(memory, forge, row, facts, kind);
    loop {
        match next {
            Next::Lines { parts, .. } => {
                let [part] = parts.as_slice() else { panic!("one part: {parts:?}") };
                return Read { part: part.clone(), loads };
            }
            Next::Load { flight, range } => {
                loads += 1;
                let rows: Box<[Record]> = match range {
                    Range::Core(CoreRange::ApplicationNotes(notes::Range::Lines { .. })) => {
                        let mut index = kept.to_vec();
                        index.sort_by_key(|note| note.0); // The store pages an index by name.
                        index
                            .into_iter()
                            .map(|note| Record::Core(core::Record::Notes(notes::Record::Line(line(GOAL, note)))))
                            .collect()
                    }
                    Range::Core(CoreRange::ApplicationNotes(notes::Range::Entry { name })) => {
                        let note = kept.iter().find(|note| note.0 == name).expect("a named note");
                        Box::new([Record::Core(core::Record::Notes(notes::Record::Entry(entry(GOAL, *note))))])
                    }
                    other => panic!("a part reads notes alone: {other:?}"),
                };
                next = loaded(memory, forge, CONNECTOR, &limits, flight, rows, None, None);
            }
        }
    }
}

fn goal_part(read: &Read) -> w::GoalPart {
    let MadePart::Made(bytes) = &read.part else { panic!("a made goal part: {:?}", read.part) };
    wire::decode_goal_part(bytes, &w::CEILINGS).expect("goal part")
}

fn chat_document(read: &Read) -> Option<Box<[u8]>> {
    let MadePart::Made(bytes) = &read.part else { panic!("a made chat part: {:?}", read.part) };
    w::ChatPart::decode(&w::CEILINGS, &mut Reader::new(bytes)).expect("chat part").document
}

#[test]
fn a_goal_part_reports_its_newest_report_note() {
    const OLD: Note = (1, b"report: Landing slices", 10);
    const NEW: Note = (2, b"report: Two of three landed", 11);
    const SAME_TIME_LATER_NAME: Note = (3, b"report: All landed", 11);
    const WORK: Note = (4, b"work: scratch", 99);
    for (story, kept, expected) in [
        ("no notes", &[][..], None),
        ("a note that is no report", &[WORK][..], None),
        ("a report reads its headline", &[OLD][..], Some((&b"Landing slices"[..], 10))),
        ("the newest change wins", &[NEW, OLD][..], Some((&b"Two of three landed"[..], 11))),
        ("a tie goes to the later name", &[NEW, SAME_TIME_LATER_NAME][..], Some((&b"All landed"[..], 11))),
        ("a later scratch note is no report", &[OLD, WORK][..], Some((&b"Landing slices"[..], 10))),
    ] {
        let (row, facts) = chat_facts();
        let got = read(&mut Memory::new(), &plain(), kept, &row, &facts, wire::GOAL_PART);
        let part = goal_part(&got);
        let report = part.report.as_ref().map(|report| (report.headline.as_ref(), report.at));
        assert_eq!(report, expected, "{story}");
    }
}

#[test]
fn a_chat_part_keeps_its_first_note_that_is_no_scratch() {
    const WORK: Note = (1, b"work: scratch", 10);
    const FIRST: Note = (2, b"The chat document", 11);
    const LATER: Note = (3, b"Later document", 12);
    const EDITED: Note = (2, b"Edited document", 13);
    for (story, kept, expected) in [
        ("no notes", &[][..], None),
        ("only scratch", &[WORK][..], None),
        ("the first note that is no scratch", &[WORK, FIRST, LATER][..], Some(&b"The chat document"[..])),
        (
            "a later scratch note changes nothing",
            &[WORK, FIRST, LATER, (4, b"work: later", 14)][..],
            Some(&b"The chat document"[..]),
        ),
        ("an edit of the first note", &[WORK, EDITED, LATER][..], Some(&b"Edited document"[..])),
    ] {
        let (row, facts) = chat_facts();
        let got = read(&mut Memory::new(), &plain(), kept, &row, &facts, wire::CHAT_PART);
        assert_eq!(chat_document(&got).as_deref(), expected, "{story}");
    }
}

#[test]
fn kept_notes_avoid_every_load_until_a_note_of_the_scope_is_saved() {
    const REPORT: Note = (1, b"report: Landing slices", 10);
    let saved_line = |goal| core::Record::Notes(notes::Record::Line(line(goal, REPORT)));
    let saved_entry = |goal| core::Record::Notes(notes::Record::Entry(entry(goal, REPORT)));
    let (row, facts) = chat_facts();
    for (story, record, kept) in [
        ("a line of the goal's scope", saved_line(GOAL), false),
        ("an entry of the goal's scope", saved_entry(GOAL), false),
        ("a line of another goal's scope", saved_line(OTHER_GOAL), true),
    ] {
        let mut memory = Memory::new();
        let first = read(&mut memory, &plain(), &[REPORT], &row, &facts, wire::GOAL_PART);
        assert_eq!(first.loads, 2, "{story}: the index, then the report's entry");
        let again = read(&mut memory, &plain(), &[REPORT], &row, &facts, wire::GOAL_PART);
        assert_eq!(again.loads, 0, "{story}: kept notes avoid all loads");
        saved(&mut memory, &record);
        let after = read(&mut memory, &plain(), &[REPORT], &row, &facts, wire::GOAL_PART);
        assert_eq!(after.loads, if kept { 0 } else { 2 }, "{story}");
    }
}

const MILESTONE: u64 = 7;

fn hold(branch: &[u8], task: u64) -> forge::Hold {
    let what = temper_engine_domain_translate::branch_what(branch, 128).expect("branch parts");
    forge::Hold {
        name: forge::Name { forge: 1, repository: 1, what },
        task,
        writer: None,
        design_writers: Box::new([]),
        beside: None,
        dot_goal: forge::DotGoal::Unrecorded,
        drift: None,
        caught_up: None,
        start_head: None,
    }
}

fn goal_with(requester: tasks::Party, above: Option<(u64, tasks::Executor)>, held: Option<forge::Hold>) -> w::GoalPart {
    let (mut row, mut facts) = chat_facts();
    row.requester = requester;
    if let Some((number, executor)) = above {
        let mut chain = List::with_capacity(1);
        chain
            .push(RelatedTask {
                number,
                title: row.chip.title.clone(),
                executor,
                tracked: None,
                waiting: false,
                application_delegate: false,
                hold: None,
                ended_at: None,
                status: None,
            })
            .expect("one requester");
        facts.requester_chain = chain;
    }
    let mut forge = changes(PROJECT, PRODUCING, PRODUCING);
    if let Some(row) = held {
        let env =
            Env { now: Time::ZERO, wall: Wall::from_nanos(20), limits: temper_engine_step_kit::start::limits().forge };
        forge::step(
            &mut forge,
            &env,
            forge::Event::Restore { record: forge::Stored::Hold(row) },
            &mut Queue::uncapped(),
        );
    }
    let mut memory = Memory::new();
    memory.entry(row.project, row.chip.number).notes = Some(Notes { report: None, document: None });
    let got = read(&mut memory, &forge, &[], &row, &facts, wire::GOAL_PART);
    goal_part(&got)
}

#[test]
fn a_goal_part_names_the_live_milestone_it_is_below() {
    const GATHERING: tasks::Executor =
        tasks::Executor::Procedure { connector: jig_domain_core::RECURRING, code: jig_domain_core::GATHERING };
    const AGENT: tasks::Executor = tasks::Executor::Agent { charter: 1 };
    for (story, requester, above, expected) in [
        ("below a person", tasks::Party::Person(1), None, None),
        ("below a milestone", tasks::Party::Task(MILESTONE), Some((MILESTONE, GATHERING)), Some(MILESTONE)),
        ("below a task that gathers nothing", tasks::Party::Task(MILESTONE), Some((MILESTONE, AGENT)), None),
        ("below a milestone not live", tasks::Party::Task(MILESTONE), None, None),
    ] {
        assert_eq!(goal_with(requester, above, None).milestone, expected, "{story}");
    }
}

#[test]
fn a_goal_part_shows_its_own_branch_only_while_its_goal_holds_it() {
    const GOAL_BRANCH: &[u8] = b"temper/1/g1";
    for (story, held, expected) in [
        ("a goal that holds no branch", None, false),
        ("a goal holding its branch", Some(hold(GOAL_BRANCH, GOAL)), true),
        ("another goal's branch", Some(hold(b"temper/9/g9", OTHER_GOAL)), false),
        ("a run's branch is no goal branch", Some(hold(b"temper/1/r1", GOAL)), false),
    ] {
        assert_eq!(goal_with(tasks::Party::Person(1), None, held).own_branch, expected, "{story}");
    }
}
