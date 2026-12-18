use super::{
    PartNames, Reading, Reads, Ready, Role, Work, answered, append_signers, application, indexed, notes,
    open_questions, recalled, refused,
};
use jig_domain_contract::parts::{RelatedTask, Text};
use jig_domain_core::reads::Answer;
use jig_domain_core_vocabulary::{people, tasks};
use skein_lib::{Env, List, Queue, Time, Token, Wall};
use temper_engine_step_kit::start::limits;

const PROJECT: u32 = 1;

struct Note {
    name: u64,
    role: u64,
    description: &'static [u8],
    body: Box<[u8]>,
}

fn note(name: u64, role: u64, description: &'static [u8], body: &[u8]) -> Note {
    Note { name, role, description, body: body.into() }
}

/// The words the status procedure builds from `roles` (task, open questions) after its findings, reading `notes`:
/// the index says `more` pages are left, and the entries named in `failing` fail to load.
fn words(roles: &[(u64, u32)], notes: &[Note], more: u32, failing: &[u64]) -> Box<[u8]> {
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits() };
    let (mut state, mut names, mut work) = (Reads::default(), PartNames::default(), Queue::uncapped());
    let mut prefix = List::uncapped();
    forge_append(&mut prefix, b"Milestones:\n- Search: complete\n");
    let mut found = List::with_capacity(8);
    for &(task, questions) in roles {
        found.push(Role { task, questions }).expect("at most eight roles");
    }
    let token = Token::new(5);
    let reading = Reading {
        project: PROJECT,
        party: 1,
        words: prefix,
        findings: b"Open findings: none\n".as_slice().into(),
        signers: Box::new([]),
        roles: found,
        at: 0,
        name: None,
        heading: false,
    };
    assert!(state.reading.insert(token, reading) == Ok(None), "one pending reading");
    let mut ready = answered(&mut state, &mut work, &mut names, &env, token, Answer::RunText(None), None);
    while ready.is_none() {
        let Some(Work::Engine(jig_domain_core::Event::Application(request))) = work.pop() else {
            panic!("a notes read")
        };
        ready = if let application::In::Index { owner, scopes, .. } = request {
            let mut lines = List::uncapped();
            for scope in &scopes {
                let notes::Scope::Goal { goal, .. } = scope else { panic!("a role's scope") };
                for note in notes {
                    if note.role == *goal {
                        let line = notes::Line {
                            scope: scope.clone(),
                            name: note.name,
                            description: note.description.into(),
                            revision: 1,
                        };
                        lines.push(line).expect("bounded fixture");
                    }
                }
            }
            indexed(&mut state, &mut work, &env, owner, lines, more)
        } else if let application::In::Recall { owner, by: notes::Recall::Name { name }, .. } = request {
            if failing.contains(&name) {
                refused(&mut state, &mut work, &env, owner)
            } else {
                let mut entries = List::uncapped();
                for note in notes {
                    if note.name == name {
                        let scope = notes::Scope::Goal { project: PROJECT, goal: note.role };
                        let entry = notes::Entry {
                            name,
                            scope,
                            description: note.description.into(),
                            body: note.body.clone(),
                            references: List::with_capacity(0),
                            author: notes::Author::Task { task: note.role, attempt: 1 },
                            revision: 1,
                            changed: Wall::EPOCH,
                        };
                        entries.push(entry).expect("bounded fixture");
                    }
                }
                recalled(&mut state, &mut work, &env, owner, entries)
            }
        } else {
            panic!("not a notes read: {request:?}")
        };
    }
    let Some(Ready { words, .. }) = ready else { unreachable!("the loop ends with the words") };
    words.into_boxed()
}

fn repeated(piece: &str, times: usize) -> Box<[u8]> {
    let mut words = List::uncapped();
    for _ in 0..times {
        forge_append(&mut words, piece.as_bytes());
    }
    words.into_boxed()
}

fn contains(words: &[u8], part: &[u8]) -> bool {
    skein_lib::bytes::find(words, part).is_some()
}

fn forge_append(words: &mut List<u8>, bytes: &[u8]) {
    temper_engine_domain_forge::routing::append(words, bytes);
}

#[test]
fn each_roles_now_follows_the_findings_and_a_role_without_one_says_so() {
    let notes = [
        note(1, 41, b"now extra", b"Not an exact description"),
        note(9, 41, b"now", b"Not the lowest-numbered Now"),
        note(4, 41, b"now", b"Repairing the flaky test.\nWaiting for change 52."),
    ];
    assert_eq!(
        &*words(&[(41, 0), (42, 0)], &notes, 0, &[]),
        b"Milestones:\n- Search: complete\nOpen findings: none\nStanding roles:\nRole 41:\nRepairing the flaky test.\nWaiting for change 52.\nRole 42:\nno Now yet\n".as_slice()
    );
}

#[test]
fn a_role_whose_index_was_cut_is_not_said_to_lack_a_now() {
    let said = words(&[(41, 0), (42, 0)], &[note(2, 42, b"now", b"Still working")], 1, &[]);
    assert!(said.ends_with(b"Standing roles:\nRole 42:\nStill working\n"));
    assert!(!contains(&said, b"no Now yet") && !contains(&said, b"Role 41"));
}

#[test]
fn a_now_stops_at_a_character_edge() {
    let body = repeated("界", 400); // 1,200 bytes; byte 1,024 is inside a character.
    let said = words(&[(41, 0)], &[note(1, 41, b"now", &body)], 0, &[]);
    let at = skein_lib::bytes::find(&said, b"Role 41:\n").expect("the role") + b"Role 41:\n".len();
    let mut expected = List::uncapped();
    forge_append(&mut expected, &repeated("界", 341)); // 1,023 complete UTF-8 bytes.
    forge_append(&mut expected, b"\n");
    assert_eq!(&said[at..], &*expected.into_boxed());
}

#[test]
fn a_now_that_fails_to_load_omits_only_its_role() {
    let notes = [note(1, 41, b"now", b"This read fails"), note(2, 42, b"now", b"Still working")];
    let said = words(&[(41, 0), (42, 0)], &notes, 0, &[1]);
    assert!(!contains(&said, b"Role 41:"));
    assert!(said.ends_with(b"Standing roles:\nRole 42:\nStill working\n"));
}

#[test]
fn a_role_counts_its_open_questions_beside_its_unchanged_now() {
    let notes = [note(1, 41, b"now", b"Waiting on my person's answers."), note(2, 42, b"now", b"Waiting.")];
    let said = words(&[(41, 2), (42, 1), (43, 0)], &notes, 0, &[]);
    assert!(said.ends_with(
        b"Standing roles:\nRole 41, 2 questions open to a person:\nWaiting on my person's answers.\nRole 42, 1 question open to a person:\nWaiting.\nRole 43:\nno Now yet\n"
    ));
}

fn delegate(task: u64, executor: tasks::Executor, ended: bool) -> RelatedTask {
    RelatedTask {
        number: task,
        title: Text { bytes: Box::new([]), cut: false },
        executor,
        tracked: None,
        waiting: false,
        application_delegate: false,
        hold: None,
        ended_at: ended.then_some(Wall::EPOCH),
        status: None,
    }
}

#[test]
fn only_live_delegates_a_person_answers_are_questions() {
    let person = tasks::Executor::Person(tasks::PersonAddress::Person(1));
    let agent = tasks::Executor::Agent { charter: 2 };
    let delegates = List::from_boxed(Box::new([
        delegate(1, person, false),
        delegate(2, person, true),
        delegate(3, agent, false),
        delegate(4, person, false),
    ]));
    assert_eq!(open_questions(&delegates), 2);
}

#[test]
fn the_signers_are_named_by_name_then_login_and_a_former_member_is_said_so() {
    let member = |party: u64, login: &[u8], name: &[u8]| jig_domain_core::documents::Member {
        party,
        kind: people::Kind::Person,
        login: Text { bytes: login.into(), cut: false },
        name: Text { bytes: name.into(), cut: false },
        role: people::Role::Member,
    };
    let members = List::from_boxed(Box::new([member(4, b"sam", b"Sam"), member(7, b"seven", b"")]));
    let mut said = List::uncapped();
    append_signers(&mut said, &[4, 7, 9], &members);
    assert_eq!(
        &*said.into_boxed(),
        b"People who signed:\n- person 4: Sam\n- person 7: seven\n- person 9: no longer a member\n".as_slice()
    );
}
