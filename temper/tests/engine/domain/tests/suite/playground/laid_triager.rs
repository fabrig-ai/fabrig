//! A laid standing Triager opens parked, then starts a fresh session from its Now.
use super::{Driver, core, engine, forge, history, laid};
use core::{notes, reads, settings as settings_core, tasks as t};
use laid::{CURSOR, PERSON, PROJECT};
use skein_fake_llm_domain::api as llm;
use temper_engine_domain_forge::playground_story::{Requester, Seed, SeedTriager};
use temper_engine_domain_settings::playground::laying::Numbers;
use temper_engine_domain_world::host_tool::host_tool;
use temper_engine_domain_world::observed_run::ObservedRun;

const TRIAGER: &[u8] = b"triager";
const WORDS: &[u8] = b"Watch the board's incoming work.\n\nWays: change\n";
const FILES: [(&[u8], &[u8]); 2] = [
    (b".temper/charters/triager.md", b"+++\nsettings = \"standing-role\"\n+++\nTriage incoming work.\n"),
    (
        b".temper/roles/triager.toml",
        b"charter = 'triager'\nbrief = \"Watch the board's incoming work.\"\nbudget = '25'\nways = ['change']\n",
    ),
];

pub(super) fn put_files(peer: &mut super::ForgeStand, repository: u32, branch: &[u8]) {
    for (path, bytes) in FILES {
        peer.advance_file(repository, branch, path, bytes);
    }
}

const HEADLINE: &[u8] = b"Watching cursor jitter";
const NOW: &[u8] = b"Watching cursor jitter\nThe fix is in checks.";
const REVISED_HEADLINE: &str = "Still watching cursor jitter";
const REVISED_DETAIL: &str = "The check has not finished yet.";
const REVISED_NOW: &[u8] = b"Still watching cursor jitter\nThe check has not finished yet.";
const STANDING_LABEL: u32 = 3; // The stock standing role template's label.
const STANDING_CHARTER: u32 = 13; // The project Triager's settings charter.
const FIRST_NOTE: u32 = 1;
const REVISED_NOTE: u32 = 2;
const FIRST_TURN: u32 = 1; // The fixture renders a single conversation turn.

pub(super) fn add_to(seed: &mut Seed) {
    let cursor = seed.pieces.iter_mut().find(|piece| piece.name.as_ref() == CURSOR).expect("the checking cursor fix");
    cursor.requester = Requester::Triager;
    let script = laid::script(WORDS, &[b"The cursor fix is in checks."]);
    seed.triager = Some(SeedTriager {
        name: TRIAGER.into(),
        words: WORDS.into(),
        now: NOW.into(),
        conversation: laid::conversation(&script, WORDS),
        times: laid::past(75, 1),
    });
}

fn opened() -> (Driver, Numbers, SeedTriager) {
    let mut seed =
        Seed { chats: Box::new([]), pieces: Box::new([laid::cursor(Requester::Triager)]), triager: None, brief: None };
    add_to(&mut seed);
    let (mut driver, numbers) = laid::lay_and_open(&seed);
    driver.sign_in();
    driver.settle();
    (driver, numbers, seed.triager.expect("the Triager is in the seed"))
}

#[test]
fn a_laid_triager_opens_parked_with_its_change_and_status() {
    let (mut driver, numbers, seed) = opened();
    let triager = laid::task(&numbers, TRIAGER);
    let change = laid::task(&numbers, CURSOR);
    let role = driver.task(triager).expect("the standing task restored");
    let attempt = role.attempt;
    let task_revision = role.settings.task;
    assert_eq!(role.flags.ended_by, t::EndedBy::Standing);
    assert!(role.flags.listed && !role.flags.conversation);
    assert_eq!(role.label, STANDING_LABEL);
    assert_eq!(role.tracked, None);
    assert_eq!(role.executor(), t::Executor::Agent { charter: STANDING_CHARTER });
    assert_eq!(role.wake.results, t::ResultsWake::Each);
    assert_eq!(role.requester, t::Party::Person(PERSON));
    assert_eq!(role.phase, t::Phase::Active(t::Active::Idle));
    assert_eq!(role.last_answer(), Some(attempt));
    assert!(role.open_attempt().is_none());
    let grant = temper_protocol_ways::read_grant(&role.spec.words).expect("valid grant").expect("Triager's grant");
    let [way] = grant.ways.as_ref() else { panic!("one granted way") };
    assert_eq!(way.as_ref(), b"change");
    assert_eq!(role.delegates.as_ref(), [change]);
    let child = driver.task(change).expect("the Triager's checking change restored");
    assert_eq!(child.requester, t::Party::Task(triager));
    assert_eq!((child.root, child.work), (triager, change));
    let edge_key = engine::Key::Core(core::Key::Tasks(t::Key::Delegate { requester: triager, task: change }));
    assert!(driver.store.rows.contains_key(&edge_key));
    assert!(matches!(
        driver.store.change(change).expect("laid change").change.state,
        temper_engine_domain_forge_change::State::Checking { .. }
    ));

    check_setting(&mut driver, triager, task_revision);
    let note = read_now(&mut driver, triager);
    let note_number = numbers.note(TRIAGER).expect("numbered Now");
    assert_eq!((note.number, note.revision), (note_number, FIRST_NOTE));
    assert_eq!(note.scope, core::documents::NoteLocation::Goal { project: PROJECT, task: triager });
    assert_eq!(note.writer, notes::Author::Task { task: triager, attempt });
    assert_eq!(note.body.bytes.as_ref(), NOW);
    assert!(
        driver.store.rows.values().any(|record| matches!(record,
            engine::Record::Core(core::Record::Tasks(t::Stored::Activity(activity))) if activity.task == triager
                && matches!(&activity.line, t::Line::NowWritten { attempt: wrote, line }
                    if *wrote == attempt && line.as_ref() == HEADLINE)
        )),
        "the first headline is in the Triager's activity"
    );
    let answer = laid::read(&mut driver, reads::Read::Turn { task: triager, attempt, turn: FIRST_TURN });
    let reads::Answer::Ended(ended) = answer else { panic!("the parked turn is readable: {answer:?}") };
    let reads::EndedValue::Turn(turn) = ended.value else { panic!("the parked turn is readable: {ended:?}") };
    assert_eq!([turn.transcript], seed.conversation.as_ref());
}

fn check_setting(driver: &mut Driver, triager: u64, previous: u32) {
    use forge::settings::{AreaOwner, Kind};
    use settings_core::application::Follows;

    let revision = driver.root.settings_revision();
    assert_eq!(revision, previous + 1, "the setting advances the head but not the parked task's revision");
    let setting =
        settings_core::Setting::Application { kind: Kind::ProjectTriager.number(), scope: PROJECT, number: 1 };
    let answer = laid::read(driver, reads::Read::Setting { setting, revision, proposal: None, project: None });
    let reads::Answer::Setting(document) = answer else { panic!("the kept Triager setting is readable: {answer:?}") };
    assert_eq!(document.setting, setting);
    assert_eq!(
        document.application.expect("jig retains the application setting's metadata").follows,
        Follows::Changed { revision }
    );
    assert_eq!(driver.root.forge().project_triager(PROJECT), Some(&AreaOwner::Task(triager)));
}

pub(super) fn read_now(driver: &mut Driver, triager: u64) -> core::documents::Note {
    let answer = laid::read(
        driver,
        reads::Read::ScopedNotes {
            scope: notes::Scope::Goal { project: PROJECT, goal: triager },
            description: Some(b"now".as_slice().into()),
            from: None,
        },
    );
    let reads::Answer::Page(page) = answer else { panic!("the Triager's Now is readable: {answer:?}") };
    let [reads::PageRow::Note(note)] = page.rows.as_slice() else { panic!("one scoped Now note: {page:?}") };
    note.clone()
}

#[test]
fn a_laid_triager_revises_its_status_on_new_words() {
    const NEW_WORDS: u8 = b'A';
    let (mut driver, numbers, _) = opened();
    let triager = laid::task(&numbers, TRIAGER);
    let attempt = driver.task(triager).expect("the parked Triager").attempt;
    let note = numbers.note(TRIAGER).expect("numbered Now");
    driver.use_service_window_text();
    history::connect_worker(&mut driver, 1);
    driver.say(triager, NEW_WORDS);
    let run = driver.last_run();
    assert_eq!(run.task, triager);
    assert!(run.attempt > attempt);
    assert_eq!(run.conversation, run.attempt, "a model without cache starts a fresh session");
    assert!(run.transcript.is_empty());
    assert!(
        run.charter()
            .brief
            .sections
            .iter()
            .any(|section| section.title.starts_with(b"Now: ") && section.text.ends_with(NOW)),
        "the fresh brief carries the laid Now"
    );
    revise_now(&mut driver, &run);
    let saved = read_now(&mut driver, triager);
    assert_eq!((saved.number, saved.revision), (note, REVISED_NOTE));
    assert_eq!(saved.body.bytes.as_ref(), REVISED_NOW);
}

fn revise_now(driver: &mut Driver, run: &ObservedRun) {
    let role = run.task;
    let arguments = format!(
        r#"{{"scope":{{"kind":"goal","project":{PROJECT},"goal":{role}}},"description":"now","headline":"{REVISED_HEADLINE}","body":"{REVISED_DETAIL}","name":"{{{{#note}}}}","recalled":"{{{{#revision}}}}"}}"#
    );
    let script = llm::Script {
        cue: [b"## Task\n\n".as_slice(), WORDS, b"\n"].concat().into_boxed_slice(),
        pace: None,
        turns: Box::new([smith_agent_world::fixture::calls(
            Box::new([
                take(b"note", b"Note ", b", revision "),
                take(b"revision", b", revision ", b", written at "),
                llm::Line::Call {
                    name: b"note".as_slice().into(),
                    arguments: arguments.into_bytes().into_boxed_slice(),
                },
            ]),
            1,
        )]),
    };
    let (mut agent, _, _) = laid::scripted_agent(run, script);
    agent.enable_parent_host_calls();
    agent.drive(laid::SCRIPT_STEPS);
    let pending = agent.pending_host_calls();
    let [call] = pending.as_slice() else {
        panic!(
            "the role's script calls note: {:?} ({})",
            agent.answer(),
            String::from_utf8_lossy(agent.answer_detail())
        );
    };
    let (reply, error) = host_tool(driver, run, 1, &call.tool, call.input.bytes());
    assert!(!error, "Now revision: {}", String::from_utf8_lossy(&reply));
    driver.settle();
}

fn take(name: &[u8], before: &[u8], after: &[u8]) -> llm::Line {
    llm::Line::Take {
        name: name.into(),
        before: before.into(),
        after: after.into(),
        source: llm::TakeSource::Conversation,
    }
}
