use crate::engine::{Peer, store as engine_store};
use crate::reads;
use crate::tests::*;
use tasks::timeline::{TimelineEvent, TimelineKind, TimelineTask};

#[test]
fn timeline_completion_proves_project_visibility_and_hides_other_parties_words() {
    let (mut core, limits) = watch_core();
    let owner = core.tasks.task(1).expect("live task").project;
    for project in [owner, owner + 99] {
        let Peer::Store(engine_store::Out::Load { load, range: engine_store::Range::Read(range) }) =
            read_start(&mut core, &limits, 10, reads::Read::Timeline { task: 1, after: None })
        else {
            panic!("retained read")
        };
        let task = TimelineTask { task: 1, title: Box::from(&b"title"[..]) };
        let mut events = List::with_capacity(2);
        events
            .push(TimelineEvent {
                task: task.clone(),
                number: 2,
                at: Wall::from_nanos(10),
                kind: TimelineKind::Words { sender: range.party, snippet: Some(Box::from(&b"mine"[..])) },
            })
            .unwrap();
        events
            .push(TimelineEvent {
                task,
                number: 1,
                at: Wall::from_nanos(9),
                kind: TimelineKind::Words { sender: range.party + 1, snippet: Some(Box::from(&b"private"[..])) },
            })
            .unwrap();
        let answer = loaded_answer(
            &mut core,
            &limits,
            load,
            engine_store::Answer::Rows(engine_store::Rows::Timeline(Box::new(reads::TimelineRows {
                task: 1,
                project,
                page: Ok(reads::TimelinePage { events, next: None }),
            }))),
        )
        .expect("one terminal");
        if project == owner {
            let reads::Answer::Timeline(page) = answer else { panic!("{answer:?}") };
            assert_eq!(
                page.events.get(0).unwrap().kind,
                TimelineKind::Words { sender: range.party, snippet: Some(Box::from(&b"mine"[..])) }
            );
            assert_eq!(
                page.events.get(1).unwrap().kind,
                TimelineKind::Words { sender: range.party + 1, snippet: None }
            );
        } else {
            assert_eq!(answer, reads::Answer::None(reads::Why::Unknown));
        }
        core.reclaim();
    }
}
