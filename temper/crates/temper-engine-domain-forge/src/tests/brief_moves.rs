//! Forge brief sections' own rules, once run against the fake forge.
use super::*;
use skein_forge::api::{Answer, Read};
use temper_engine_domain_forge_change as change;

const HEAD: [u8; 32] = fixtures::HEAD;
const ITEM: BriefItem = BriefItem { repository: REPO.repository, number: 1 };

fn changed_domain() -> Domain {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.pull = Some(1);
    row.change.last_head = Some(HEAD);
    row.change.state = change::State::Checking { head: HEAD };
    outputs(&mut d, Event::Change { row });
    d
}

fn no_call(d: &mut Domain, why: &str) {
    for request in ready(d) {
        assert!(!matches!(request, Request::Call { .. } | Request::BriefClient { .. }), "{why}: {request:?}");
    }
}

#[test]
fn a_brief_section_refuses_a_head_that_moved_before_its_gather() {
    let moved: Box<[u8]> = Box::from(b"the change's head moved".as_slice());
    let source = || BriefSource::Reviews { item: ITEM, head: BriefCommit([2; 32]) };
    let mut d = changed_domain();
    let owner = Token::new(93);
    let out = outputs(&mut d, Event::GatherBrief { owner, source: source(), parts: 1, bytes: 128, max_job_bytes: 0 });
    assert!(
        out.contains(&Request::BriefReady {
            owner,
            read: BriefRead::Failed(BriefUnread { fate: BriefFate::Capacity, words: moved.clone() })
        }),
        "{out:?}"
    );
    no_call(&mut d, "a stale pinned section does not read the provider");
    let section = Token::new(94);
    let out =
        outputs(&mut d, Event::GatherBriefHeld { section, source: source(), parts: 1, bytes: 128, max_job_bytes: 0 });
    assert!(
        out.contains(&Request::BriefSized {
            section,
            size: Err(BriefUnread { fate: BriefFate::Capacity, words: moved })
        }),
        "{out:?}"
    );
    no_call(&mut d, "a stale held section does not read the provider");
}

fn pull_item(body: Box<[u8]>) -> Answer {
    Answer::Item {
        item: skein_forge::api::Summary {
            labels: Box::default(),
            kind: skein_forge::api::Kind::Pull,
            author: 7,
            key: None,
            updated: env().now,
            number: 1,
            title: b"Small fix".as_slice().into(),
            body,
            state: skein_forge::api::State::Open,
        },
        comments: Box::default(),
        more: false,
    }
}

fn held_pull(section: Token) -> (Domain, Token) {
    let mut d = changed_domain();
    let gathered = outputs(
        &mut d,
        Event::GatherBriefHeld {
            section,
            source: BriefSource::Pull { item: ITEM, head: BriefCommit(HEAD) },
            parts: 1,
            bytes: 512,
            max_job_bytes: 0,
        },
    );
    let [Request::BriefClient { event: skein_forge_client::Event::Read { owner, read: Read::Item { .. }, .. } }] =
        gathered.as_ref()
    else {
        panic!("the section's own first read: {gathered:?}")
    };
    (d, *owner)
}

fn answer_read(d: &mut Domain, owner: Token, answer: Answer) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    assert!(brief::brief_answer(d, owner, Ok(answer), LIMITS.client.rows, env().now, &mut out));
    collected(out)
}

/// The size the section was kept at, if the requests say so.
fn sized(requests: &[Request], section: Token) -> Option<u32> {
    for request in requests {
        if let Request::BriefSized { section: found, size: Ok(size) } = request
            && *found == section
        {
            return Some(*size);
        }
    }
    None
}

#[test]
fn a_forge_brief_section_stays_with_its_connector_until_taken() {
    let section = Token::new(94);
    let (mut d, owner) = held_pull(section);
    let mut pull = fixtures::open_pull();
    pull.commit = HEAD;
    pull.base_commit = None;
    answer_read(&mut d, owner, pull_item(vec![b'w'; 200].into()));
    answer_read(&mut d, owner, Answer::Pull(pull));
    let files = Answer::PullFiles { head: HEAD, files: Box::new([]), more: false, cut: false };
    let done = answer_read(&mut d, owner, files);
    assert!(sized(&done, section).expect("the connector kept the gathered words") > 40);
    let cut =
        sized(&outputs(&mut d, Event::CutBrief { section, bytes: 40 }), section).expect("connector cut its words");
    assert!(cut <= 40);
    let taken = outputs(&mut d, Event::TakeBrief { section });
    let [Request::BriefTaken { section: found, bytes: Some(words) }] = taken.as_ref() else { panic!("{taken:?}") };
    assert_eq!(*found, section);
    assert_eq!(words.len(), usize::try_from(cut).expect("bounded cut"));
    assert!(skein_lib::bytes::find(words, b" bytes cut]").is_some(), "the cut says so");
    assert_eq!(
        outputs(&mut d, Event::TakeBrief { section }).as_ref(),
        &[Request::BriefTaken { section, bytes: None }],
        "words are taken once"
    );
}

#[test]
fn dropping_a_forge_section_while_it_gathers_releases_its_token() {
    let section = Token::new(95);
    let (mut d, owner) = held_pull(section);
    assert!(!d.briefs_idle(), "the gathering section holds its read");
    outputs(&mut d, Event::DropBrief { section });
    let mut out = Queue::uncapped();
    assert!(
        !brief::brief_answer(&mut d, owner, Ok(pull_item(Box::default())), LIMITS.client.rows, env().now, &mut out),
        "the read was retired with the section"
    );
    assert!(out.is_empty(), "a dropped section answers no one");
    no_call(&mut d, "a dropped section reads on no further");
    assert!(d.briefs_idle(), "the dropped section holds no token");
    assert_eq!(outputs(&mut d, Event::TakeBrief { section }).as_ref(), &[Request::BriefTaken { section, bytes: None }]);
}
