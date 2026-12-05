//! The standing task's own scope and required Now (domain/tasks/standing.md, 6).
use crate::{run_helpers, settings_support as support};
use jig_core_world::{
    client_peer::ClientPeer,
    fixtures,
    reads::{Parties, ask as read, latest},
    world::{Boot, Setup, World},
};
use jig_domain_authority as authority;
use jig_domain_brief::{Core as Section, GatherPlaced};
use jig_domain_contract::ops;
use jig_domain_core::engine::application;
use jig_domain_core::{self as core, reads};
use jig_domain_notes as notes;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{List, ReplyTo, Token, Wall};

fn start(ending: people::EndedBy, resume: bool, kept: Vec<notes::Entry>) -> (World, u64, u64) {
    start_with_spend(ending, resume, kept, 40)
}

fn start_with_spend(ending: people::EndedBy, resume: bool, kept: Vec<notes::Entry>, spend: u64) -> (World, u64, u64) {
    let (mut config, limits) = support::run_configuration();
    config.core.defaults.charters[0].policy.resume = resume;
    let mut rows = jig_test_profile::fixtures::account_rows(&config.core.settings.llm_providers).into_vec();
    for entry in kept {
        rows.push(root::Record::Core(core::Record::Notes(notes::Record::Line(notes::Line {
            name: entry.name,
            scope: entry.scope.clone(),
            description: entry.description.clone(),
            revision: entry.revision,
        }))));
        rows.push(root::Record::Core(core::Record::Notes(notes::Record::Entry(entry))));
    }
    let mut world = World::new(Setup {
        configuration: Some(config),
        limits,
        rows: Some(rows.into_boxed_slice()),
        boot: Boot::Empty,
        ..Setup::default()
    });
    world.client_peer = Some(ClientPeer::default());
    let signed = support::sign_in(&mut world);
    world.sign_in = Some(signed);
    world.send(root::Event::Engine(jig_domain_core::Event::Application(application::In::Period {
        project: 1,
        period: 1,
        budget: 100,
        next: None,
    })));
    run_helpers::hello(&mut world);
    let task = create(&mut world, signed, 101, ending, spend);
    (world, signed, task)
}

#[expect(clippy::unnecessary_wraps, reason = "the store's transcript renderer returns optional text")]
fn transcript_text(bytes: &[u8]) -> Option<Box<[u8]>> {
    Some(bytes.into())
}

fn create(world: &mut World, signed: u64, key: u8, ending: people::EndedBy, spend: u64) -> u64 {
    let mut ask = fixtures::chat(world, 1, b"Keep watching".as_slice().into());
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
        ask.ops.get_mut(0)
    else {
        panic!("creation fixture")
    };
    let member = &mut batch[0];
    member.flags.ended_by = ending;
    member.flags.conversation = ending == people::EndedBy::Requester;
    member.tracked = None;
    member.budget = people::Budget::Named;
    member.authority.spend = spend;
    member.authority.tools = 2047;
    let answer = support::ask(world, signed, key, ask);
    let people::Reply::Outcome(people::Outcome::Created { first, .. }) = answer else { panic!("created: {answer:?}") };
    assert_eq!(
        world.assigned.as_ref().expect("assigned").task,
        first,
        "phase {:?}; trace {:?}",
        fixtures::live_row(world, first).phase,
        world.trace
    );
    first
}

fn wake(world: &mut World, key: u8) -> u64 {
    let task = world.assigned.as_ref().expect("assigned").task;
    let signed = world.sign_in.expect("signed in");
    let answer = support::ask(
        world,
        signed,
        key,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task,
                words: b"Continue".as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Words,
            },
        ),
    );
    let people::Reply::Outcome(people::Outcome::Said { message, .. }) = answer else {
        panic!(
            "wake {key}: {answer:?}; phase {:?}; immediate {:?}",
            fixtures::live_row(world, task).phase,
            world.client_peer.as_ref().expect("peer").now
        )
    };
    message
}

fn section(world: &World, wanted: Section) -> Option<&[u8]> {
    world.assigned.as_ref().expect("assigned").brief.iter().find_map(|section| match section {
        GatherPlaced::Core { kind, text } if *kind == wanted => Some(text.as_ref()),
        _ => None,
    })
}

fn call(world: &mut World, completion: u32, action: ops::Op) -> core::CallPart {
    let key = world.call_key(completion);
    world.send(world.run_act(key, ReplyTo::new(Token::new(u64::from(completion))), action, None));
    let (_, found, answer) = world.answers.last().expect("named answer");
    assert_eq!(*found, key);
    answer.clone()
}

fn note(scope: notes::Scope, name: u64, headline: Option<&[u8]>, body: &[u8], recalled: Option<u32>) -> ops::Op {
    ops::Op::Note {
        entry: notes::New {
            name,
            scope,
            description: b"now".as_slice().into(),
            body: body.into(),
            references: List::with_capacity(0),
            author: notes::Author::Party { party: support::OWNER },
        },
        recalled,
        headline: headline.map(Box::from),
        records: Box::new([]),
    }
}

#[test]
fn a_standing_task_owns_its_now_scope_and_its_project_member_reads_it() {
    let (mut world, signed, task) = start(people::EndedBy::Standing, false, vec![]);
    let scope = notes::Scope::Goal { project: 1, goal: task };
    let answer = call(&mut world, 1, note(scope.clone(), 0, Some(b"Waiting for the answer"), b"", None));
    let core::CallPart::NoteWritten { name, revision: 1, .. } = answer else { panic!("own scope: {answer:?}") };
    let answer = {
        world.run_read_at(
            2,
            core::reads::Standing::Itself,
            core::reads::Read::Recall { by: notes::Recall::Name { name }, page: 0 },
        );
        let (_, key, answer) = world.answers.last().expect("recall answer");
        assert_eq!(*key, world.call_key(2));
        answer.clone()
    };
    let core::CallPart::NoteRecalled { entries, more: false } = answer else { panic!("own recall: {answer:?}") };
    assert_eq!(entries[0].body.as_ref(), b"Waiting for the answer");
    assert_eq!(entries[0].author, notes::Author::Task { task, attempt: world.call_key(1).attempt });
    world.end(tasks::End::Parked, 0);
    let message = wake(&mut world, 71);
    assert!(section(&world, Section::Now).expect("next Now").ends_with(b"Waiting for the answer"));
    let answer = call(&mut world, 1, note(scope.clone(), name, Some(b"Answer arrived"), b"", Some(1)));
    assert!(matches!(answer, core::CallPart::NoteWritten { revision: 2, .. }));
    world.turn(1, 0, Some(message), b"Updated the Now");
    world.end(tasks::End::Parked, 0);
    let message = wake(&mut world, 72);
    let now = std::str::from_utf8(section(&world, Section::Now).expect("updated Now")).expect("Now text");
    assert!(now.contains(&format!("Note {name}, revision 2, written at ")));
    assert!(now.ends_with("Answer arrived"));
    world.turn(1, 0, Some(message), b"Read the updated Now");
    world.end(tasks::End::Parked, 0);

    world.send(fixtures::sign_in(Token::new(900), 1, b"now-reader", b"reader", b"Reader"));
    let (
        _,
        root::Delivery::Party(core::engine::party::Out::Reply {
            reply: people::Reply::SignedIn { person, sign_in: member, .. },
            ..
        }),
    ) = world.client_peer.as_mut().expect("client peer").delivered.pop().expect("member sign in")
    else {
        panic!("member signs in")
    };
    world.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::people_input(
        people::Event::Roles {
            project: 1,
            holdings: Box::new([
                people::Holding { person: support::OWNER, role: people::Role::Owner },
                people::Holding { person, role: people::Role::Member },
            ]),
        },
    )));
    world.sign_in = Some(member);
    let client_peer = world.client_peer.take();
    world.reads = Some(Parties::new(world.store.applied));
    read(
        &mut world,
        1,
        reads::Read::ScopedNotes { scope: scope.clone(), description: Some(b"now".as_slice().into()), from: None },
    );
    let reads::Answer::Page(page) = latest(&world) else { panic!("notes page") };
    let [reads::PageRow::Note(entry)] = page.rows.as_slice() else { panic!("one Now") };
    assert_eq!(entry.number, name);
    assert_eq!(entry.revision, 2);
    assert_eq!(entry.body.bytes.as_ref(), b"Answer arrived");

    world.client_peer = client_peer;
    world.sign_in = Some(signed);
    let other = create(&mut world, signed, 102, people::EndedBy::Result, 40);
    assert_ne!(other, task);
    let before = world.store.rows[&root::Key::Core(core::Key::Notes(notes::Key::Entry { name }))].clone();
    let denied = core::CallPart::ToolDenied {
        answer: authority::Answer::Refuse,
        findings: Box::new([authority::Finding::Scope { source: authority::Source::Task }]),
    };
    assert_eq!(call(&mut world, 1, note(scope, name, Some(b"Not mine"), b"", Some(2))), denied);
    assert_eq!(
        {
            world.run_read_at(
                2,
                core::reads::Standing::Itself,
                core::reads::Read::Recall { by: notes::Recall::Name { name }, page: 0 },
            );
            let (_, key, answer) = world.answers.last().expect("recall answer");
            assert_eq!(*key, world.call_key(2));
            answer.clone()
        },
        denied
    );
    assert_eq!(world.store.rows[&root::Key::Core(core::Key::Notes(notes::Key::Entry { name }))], before);
    fixtures::finish_chat(&mut world, 0, b"Scope checked");
    world.close();
}

fn kept(name: u64, description: &[u8], body: &[u8]) -> notes::Entry {
    notes::Entry {
        name,
        scope: notes::Scope::Goal { project: 1, goal: 1 },
        description: description.into(),
        body: body.into(),
        references: List::with_capacity(0),
        author: notes::Author::Party { party: support::OWNER },
        revision: 3,
        changed: Wall::from_nanos(123_456_789),
    }
}

#[test]
fn a_standing_wake_on_another_endpoint_ends_fresh_with_now_and_the_note_index() {
    use super::sessions;
    let (mut world, run, child) = sessions::opened();
    jig_core_world::stories::per_wake::park(&mut world, run, None);
    let now_body = b"Watch the build.\nKeep the second line whole.\n";
    let mut now = kept(20, b"now", now_body);
    now.scope = notes::Scope::Goal { project: 1, goal: run.0 };
    world.seed(Box::new([
        root::Record::Core(core::Record::Notes(notes::Record::Line(notes::Line {
            name: now.name,
            scope: now.scope.clone(),
            description: now.description.clone(),
            revision: now.revision,
        }))),
        root::Record::Core(core::Record::Notes(notes::Record::Entry(now))),
    ]));
    let mut proof = world.domain.core().runs.proof(run.0).expect("saved run proof").clone();
    proof.endpoint = Some(2);
    world.seed(Box::new([root::Record::Core(core::Record::Core(core::CoreRecord::RunProof(proof)))]));
    sessions::restart(&mut world, child);
    sessions::say(&mut world, run.0, 80);
    assert_eq!(sessions::ends(&world, run.0), [(run.1, tasks::SessionEnd::Fresh)]);
    let assigned = world.assigned.as_ref().expect("new session assigned");
    assert_eq!(assigned.task, run.0);
    assert!(!assigned.run.policy.resume);
    assert!(assigned.transcript.is_empty());
    let now = std::str::from_utf8(section(&world, Section::Now).expect("Now whole")).expect("Now text");
    let (_, body) = now.split_once("\n\n").expect("body separator");
    assert_eq!(body.as_bytes(), now_body);
    let index = section(&world, Section::NotesIndex).expect("note index");
    assert!(index.windows(b"now".len()).any(|bytes| bytes == b"now"));
    assert_eq!(section(&world, Section::TranscriptTail), None);
    let key = root::Key::Core(core::Key::Core(core::CoreKey::RunProof(assigned.task)));
    let root::Record::Core(core::Record::Core(core::CoreRecord::RunProof(proof))) = &world.store.rows[&key] else {
        panic!("durable run proof")
    };
    assert_eq!(proof.endpoint, Some(assigned.run.policy.model.endpoint));
    world.close();
}

#[test]
fn a_standing_brief_places_its_first_now_whole_and_bounds_an_oversized_body() {
    let mut elsewhere = kept(1, b"now", b"Other scope");
    elsewhere.scope = notes::Scope::Project { project: 1 };
    let rows = [
        ("none", vec![], None, 0),
        (
            "lowest exact description",
            vec![
                kept(30, b"now", b"Later"),
                kept(20, b"now", b"Where things stand"),
                kept(10, b"now later", b"Wrong description"),
                elsewhere,
            ],
            Some(b"Where things stand".to_vec()),
            0,
        ),
        ("at bound", vec![kept(20, b"now", &vec![b'x'; 4096])], Some(vec![b'x'; 4096]), 0),
        ("over bound", vec![kept(20, b"now", &vec![b'x'; 5000])], Some(vec![b'x'; 4096]), 5000),
        (
            "character edge",
            vec![kept(20, b"now", "界".repeat(1667).as_bytes())],
            Some("界".repeat(1365).into_bytes()),
            5001,
        ),
    ];
    for (label, kept, body, original) in rows {
        let (mut world, _, task) = start(people::EndedBy::Standing, false, kept);
        assert_eq!(task, 1);
        let brief = &world.assigned.as_ref().expect("assigned").brief;
        assert!(matches!(brief.first(), Some(GatherPlaced::Core { kind: Section::Task, .. })), "{label}");
        assert!(matches!(brief.get(1), Some(GatherPlaced::Core { kind: Section::Now, .. })), "{label}");
        let text = std::str::from_utf8(section(&world, Section::Now).expect("Now")).expect("character edge");
        assert!(text.contains("before you park"), "{label}");
        match body {
            Some(body) => {
                assert!(
                    text.starts_with("Note 20, revision 3, written at 123456789 ns since Unix epoch.\n"),
                    "{label}"
                );
                let (_, carried) = text.split_once("\n\n").expect("body separator");
                let marker = if original == 0 {
                    String::new()
                } else {
                    format!("\n[Now: {original} bytes of 4096; shorten it to the bound.]\n")
                };
                let expected = [body.as_slice(), marker.as_bytes()].concat();
                assert_eq!(carried.as_bytes(), expected, "{label}");
            }
            None => assert!(text.starts_with("None written yet.\n"), "{label}"),
        }
        assert!(
            !section(&world, Section::Task)
                .expect("task text")
                .windows(b"[Report:".len())
                .any(|part| part == b"[Report:")
        );
        world.end(tasks::End::Parked, 0);
        world.close();
    }
}

#[test]
fn a_standing_brief_omits_a_normal_tail_but_keeps_the_attempt_it_retries() {
    for (ending, resume) in
        [(people::EndedBy::Standing, false), (people::EndedBy::Standing, true), (people::EndedBy::Requester, false)]
    {
        // Successive runs retain their twenty-unit reserve floor after halving what remains.
        let (mut world, _, _) = start_with_spend(ending, resume, vec![], 80);
        world.store.transcript_text(transcript_text);
        let standing = ending == people::EndedBy::Standing;
        world.turn(1, 1, None, b"A normal attempt");
        world.end(tasks::End::Parked, 1);
        let read = wake(&mut world, 71);
        assert_eq!(
            section(&world, Section::TranscriptTail),
            if standing { None } else { Some(b"A normal attempt".as_slice()) }
        );
        assert_eq!(section(&world, Section::Now).is_some(), standing);
        world.turn(1, 1, Some(read), b"The attempt to retry");
        world.end(tasks::End::Failed(tasks::Class::Transient), 1);
        world.retry_due();
        let tail = section(&world, Section::TranscriptTail).expect("retry's tail");
        assert_eq!(tail, b"The attempt to retry", "{ending:?}, resume {resume}");
        world.turn(1, 1, None, b"The retry succeeded");
        world.end(tasks::End::Parked, 1);
        let read = wake(&mut world, 72);
        if standing {
            assert_eq!(section(&world, Section::TranscriptTail), None, "past failures do not make a wake a retry");
        }
        world.turn(1, 1, Some(read), b"The next wake");
        world.end(tasks::End::Parked, 1);
        world.close();
    }
}

fn now_lines(writes: &[root::Write]) -> Vec<(u64, u64, Box<[u8]>)> {
    writes
        .iter()
        .filter_map(|write| match write {
            root::Write::Save(root::Record::Core(core::Record::Tasks(tasks::Stored::Activity(row)))) => {
                match &row.line {
                    tasks::Line::NowWritten { attempt, line } => Some((row.task, *attempt, line.clone())),
                    _ => None,
                }
            }
            _ => None,
        })
        .collect()
}

fn saved_with_now(world: &World, name: u64, revision: u32, body: &[u8], line: &[u8]) {
    let decisions: Vec<_> = world
        .commits
        .iter()
        .filter(|writes| {
            writes.iter().any(|write| {
                matches!(write,
                    root::Write::Save(root::Record::Core(core::Record::Notes(notes::Record::Entry(entry))))
                        if entry.name == name && entry.revision == revision && entry.body.as_ref() == body
                )
            })
        })
        .collect();
    assert_eq!(decisions.len(), 1, "one note saving decision");
    let key = world.call_key(1);
    assert_eq!(
        now_lines(decisions[0]),
        [(key.task, key.attempt, line.into())],
        "the note and its NowWritten share a decision"
    );
}

#[test]
fn a_whole_or_range_now_write_saves_its_headline_in_the_same_decision() {
    let (mut world, _, task) = start(people::EndedBy::Standing, false, vec![]);
    let scope = notes::Scope::Goal { project: 1, goal: task };
    let headline = b"Triaged #34849; waiting on main's gate";
    let answer = call(&mut world, 1, note(scope.clone(), 0, Some(headline), b"One\nTwo\nThree", None));
    let core::CallPart::NoteWritten { name, revision: 1, .. } = answer else { panic!("written: {answer:?}") };
    saved_with_now(&world, name, 1, b"Triaged #34849; waiting on main's gate\nOne\nTwo\nThree", headline);

    // Replacing line 2 leaves lines 3 and 4 untouched: the headline was line 1.
    let headline = "Passed ".to_owned() + &"界".repeat(73); // 80 scalar values, 226 bytes.
    let ops::Op::Note { entry, .. } = note(scope, name, None, b"New detail", Some(1)) else { unreachable!() };
    let answer = call(
        &mut world,
        2,
        ops::Op::NoteLines {
            entry,
            recalled: 1,
            range: notes::LineRange { first: 2, remove: 1, join: false },
            headline: Some(headline.as_bytes().into()),
            records: Box::new([]),
        },
    );
    assert!(matches!(answer, core::CallPart::NoteWritten { revision: 2, .. }), "{answer:?}");
    let body = format!("{headline}\nNew detail\nTwo\nThree");
    saved_with_now(&world, name, 2, body.as_bytes(), headline.as_bytes());
    assert_eq!(world.commits.iter().map(|writes| now_lines(writes).len()).sum::<usize>(), 2);
    world.end(tasks::End::Parked, 0);
    world.close();
}

#[test]
fn a_headline_is_required_only_on_the_standing_tasks_own_now() {
    let (mut world, _, task) = start(people::EndedBy::Standing, false, vec![kept(20, b"now", b"Kept")]);
    let scope = notes::Scope::Goal { project: 1, goal: task };
    let before = world.commits.len();
    let long = "界".repeat(81);
    for (completion, headline) in
        [None, Some(b"".as_slice()), Some(b"   "), Some(b"One\nTwo"), Some(b"One\rTwo"), Some(long.as_bytes())]
            .into_iter()
            .enumerate()
    {
        let whole = note(scope.clone(), 20, headline, b"Not saved", Some(3));
        assert_eq!(
            call(&mut world, u32::try_from(completion).unwrap() + 1, whole),
            core::CallPart::NoteRefused(notes::Refusal::Headline)
        );
    }
    let ops::Op::Note { entry, .. } = note(scope.clone(), 20, None, b"Not inserted", Some(3)) else { unreachable!() };
    let range = ops::Op::NoteLines {
        entry,
        recalled: 3,
        range: notes::LineRange { first: 1, remove: 1, join: false },
        headline: None,
        records: Box::new([]),
    };
    assert_eq!(call(&mut world, 7, range), core::CallPart::NoteRefused(notes::Refusal::Headline));

    let mut other = note(scope.clone(), 0, Some(b"Misplaced"), b"Not saved", None);
    let ops::Op::Note { entry, .. } = &mut other else { unreachable!() };
    entry.description = b"report".as_slice().into();
    assert_eq!(call(&mut world, 8, other), core::CallPart::NoteRefused(notes::Refusal::Headline));
    // Another note described `now` is still not the lowest name.
    let later = note(scope, 0, Some(b"Misplaced"), b"Not saved", None);
    assert_eq!(call(&mut world, 9, later), core::CallPart::NoteRefused(notes::Refusal::Headline));
    no_note_written(&world.commits[before..]);
    world.end(tasks::End::Parked, 0);
    world.close();

    let (mut world, _, task) = start(people::EndedBy::Requester, false, vec![]);
    let scope = notes::Scope::Goal { project: 1, goal: task };
    let before = world.commits.len();
    let other = note(scope, 0, Some(b"Misplaced"), b"Not saved", None);
    assert_eq!(call(&mut world, 1, other), core::CallPart::NoteRefused(notes::Refusal::Headline));
    no_note_written(&world.commits[before..]);
    world.end(tasks::End::Parked, 0);
    world.close();
}

fn no_note_written(commits: &[Vec<root::Write>]) {
    assert!(
        commits
            .iter()
            .flatten()
            .all(|write| !matches!(write, root::Write::Save(root::Record::Core(core::Record::Notes(_)))))
    );
    assert!(commits.iter().all(|writes| now_lines(writes).is_empty()));
}

#[test]
fn other_notes_and_refused_now_writes_leave_no_now_line() {
    for case in ["description", "scope", "nonstanding", "refused"] {
        let ending = if case == "nonstanding" { people::EndedBy::Requester } else { people::EndedBy::Standing };
        let (mut world, _, task) = start(ending, false, vec![kept(20, b"now", b"Kept")]);
        let scope = if case == "scope" {
            notes::Scope::Project { project: 1 }
        } else {
            notes::Scope::Goal { project: 1, goal: task }
        };
        let mut action = if case == "refused" {
            note(scope, 20, Some(b"Not saved"), b"", Some(2))
        } else {
            note(scope, 0, None, b"Not a standing task's Now", None)
        };
        if case == "description" {
            let ops::Op::Note { entry, .. } = &mut action else { unreachable!() };
            entry.description = b"now later".as_slice().into();
        }
        let answer = call(&mut world, 1, action);
        if case == "refused" {
            assert!(matches!(answer, core::CallPart::NoteRefused(notes::Refusal::Moved { .. })), "{case}: {answer:?}");
        } else {
            assert!(matches!(answer, core::CallPart::NoteWritten { .. }), "{case}: {answer:?}");
        }
        assert!(world.commits.iter().all(|writes| now_lines(writes).is_empty()), "{case}");
        world.end(tasks::End::Parked, 0);
        world.close();
    }
}

#[test]
fn the_now_period_line_uses_the_tasks_funded_allotment() {
    let (mut world, _, task) = start_with_spend(people::EndedBy::Standing, false, vec![], 80);
    assert!(
        section(&world, Section::Now).expect("Now").starts_with(b"None written yet.\nThis period: spent 0 of 80.\n")
    );
    let answer =
        call(&mut world, 1, note(notes::Scope::Goal { project: 1, goal: task }, 0, Some(b"Watching"), b"", None));
    assert!(matches!(answer, core::CallPart::NoteWritten { .. }));
    world.turn(1, 3, None, b"Spent this period");
    world.end(tasks::End::Parked, 3);
    let read = wake(&mut world, 71);
    let text = std::str::from_utf8(section(&world, Section::Now).expect("Now")).expect("Now text");
    assert_eq!(text.lines().nth(1), Some("This period: spent 3 of 80."));
    assert_eq!(fixtures::live_row(&world, task).numbers.spent, 3);
    world.turn(1, 0, Some(read), b"Read the period");
    world.end(tasks::End::Parked, 0);
    world.send(root::Event::Engine(jig_domain_core::Event::Application(application::In::Period {
        project: 1,
        period: 2,
        budget: 100,
        next: None,
    })));
    let read = wake(&mut world, 72);
    let text = std::str::from_utf8(section(&world, Section::Now).expect("Now")).expect("Now text");
    assert_eq!(text.lines().nth(1), Some("This period: spent 0 of 80."));
    world.turn(1, 0, Some(read), b"Read the renewed period");
    world.end(tasks::End::Parked, 0);
    world.close();
}
