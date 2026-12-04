use crate::tests::kit::Goldens;
use crate::tests::{
    fixtures::{Fixture, ReadPage, task_line},
    tree::{
        cards::drive,
        pages::deliver,
        work_pages::{entered, list},
    },
};
use crate::{
    Event, Request,
    state::{action::Act, address::Address},
};
use jig_client::contract::*;
use jig_client::thread::window::End;
use skein_lib::{Token, Wall};
const FIRST: u64 = 8;
const SECOND: u64 = 9;
const PERSON: u64 = 1;
const PROJECT: u32 = 4;
const LATER: Wall = Wall::from_nanos(99);
fn line(task: u64, at: Wall) -> TaskLine {
    let mut chip = crate::tests::tree::work_pages::chip(task);
    chip.phase = Phase::Idle;
    chip.details = Box::new(ChipPhaseFacts {
        phase: ChipPhase::Active(RunStage::Idle),
        details: Box::new(crate::tests::tree::fragments::chip::details()),
    });
    task_line(chip, PROJECT, Requester::Person(PERSON), at)
}
fn older(domain: &mut Fixture) -> (jig_client::Handle, Read) {
    let out = drive(
        domain,
        Event::Act {
            action: Act::More {
                window: Token::new(crate::state::page::conversations::CONVERSATIONS_WINDOW),
                end: End::After,
            },
        },
    );
    for request in out {
        if let Request::Client { asked: jig_client::Event::Read { handle, read: jig_client::Readable::Jig(read) } } =
            request
        {
            return (handle, read);
        }
    }
    panic!("one ended task query read");
}
#[test]
fn conversations_keep_the_owners_order_without_reading_the_ended_group() {
    let (mut domain, out) = entered(Address::Conversations { project: None });
    let mut watched = None;
    for request in &out {
        if let Request::Client { asked: jig_client::Event::Read { .. } } = request {
            panic!("opening conversations must not read ended tasks");
        }
        if let Request::Client {
            asked:
                jig_client::Event::Watch { handle, subject: jig_client::Watchable::Jig(Subject::Tasks { query, .. }) },
        } = request
        {
            assert_eq!(*query, crate::state::queries::conversations(PERSON, 1, None));
            watched = Some(*handle);
        }
    }
    let watch = watched.expect("live task query watched");
    let rows = list([line(FIRST, Wall::EPOCH), line(SECOND, LATER)]);
    deliver(
        &mut domain,
        watch,
        Delivery::Tasks(Box::new(Tasks { live_tail: None, ended_mark: 0, rows: rows.clone(), more: false })),
    );
    assert_eq!(domain.conversation_rows().rows, rows);
}
#[test]
fn older_reads_the_ended_query_then_its_exact_opaque_continuation() {
    let (mut domain, _) = entered(Address::Conversations { project: Some(PROJECT) });
    let (handle, read) = older(&mut domain);
    let mut query = crate::state::queries::conversations(PERSON, 1, Some(PROJECT));
    query.phase = Some(PhaseClass::Ended);
    query.order = QueryOrder::Ended;
    assert_eq!(read, Read::Tasks { query: query.clone(), live: None, ended: None });
    let next = Cursor::new(b"opaque next".as_slice().into(), 32).unwrap();
    let rows = list([line(FIRST, Wall::EPOCH)]);
    drive(
        &mut domain,
        ReadPage {
            read: handle,
            result: ReadResult::Value(ReadValue::Tasks(Box::new(TaskPage {
                ended_mark: 0,
                live: list([]),
                live_after: None,
                ended: EndedGroup::Rows { rows: rows.clone(), after: Some(next.clone()), cut: true },
            }))),
        },
    );
    assert_eq!(domain.conversation_rows().rows, rows);
    assert!(domain.conversation_rows().cut);
    let words = crate::tests::tree::cards::words();
    let (tree, _) = crate::tests::tree::pages::build(&domain, 1, words);
    let mut earlier = false;
    for node in tree.nodes() {
        earlier |= node.name.as_deref() == Some(b"Read earlier");
        assert_ne!(node.name.as_deref(), Some(b"Read later".as_slice()));
    }
    assert!(earlier);
    assert_eq!(older(&mut domain).1, Read::Tasks { query, live: None, ended: Some(next) });
}

#[test]
fn a_project_tasks_section_keeps_queries_filtered_by_requester_and_label() {
    let query = crate::state::queries::conversations(PERSON, 1, Some(PROJECT));
    let subject = Subject::Tasks { query, window: 2 };
    let section = crate::state::page::Section::Project {
        project: PROJECT,
        section: crate::state::address::ProjectSection::Tasks,
    };
    assert!(crate::state::page::shown::uses(section, &subject));
}

#[test]
fn a_kept_conversation_names_its_dependencies_without_promising_that_words_resume_it() {
    let mut goldens = Goldens::new("state/conversations/a_kept_conversation");
    let (mut domain, out) = entered(Address::Conversations { project: None });
    let mut watched = None;
    for request in out {
        if let Request::Client {
            asked: jig_client::Event::Watch { handle, subject: jig_client::Watchable::Jig(Subject::Tasks { .. }) },
        } = request
        {
            watched = Some(handle);
        }
    }
    let mut kept = line(FIRST, Wall::EPOCH);
    kept.waits_on = WaitsOn::Dependencies { pending: list([7]), count: 1 };
    deliver(
        &mut domain,
        watched.unwrap(),
        Delivery::Tasks(Box::new(Tasks { live_tail: None, ended_mark: 0, rows: list([kept]), more: false })),
    );
    let (tree, _) = crate::tests::tree::pages::build(&domain, 1, crate::tests::tree::cards::words());
    goldens.check(&tree);
}
