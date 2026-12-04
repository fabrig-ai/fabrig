//! Replies and navigation are interleaved at the Settings page's boundary.
#![expect(clippy::disallowed_methods, reason = "the test selects the scripted requests and checks the page states")]
use super::{
    Address, Down, Event, Fixture, List, OTHER, Queue, Request, Token, Up, c, f, fixture, go, opened, page_event,
    panel, show, up, w, wire,
};
use crate::pages::{
    self,
    project_ways::{Act, Edit, Preview},
};
use jig_client::{Answered, Ask, Family, Handle, Readable, Readout, Told, UnlinkedRequest};
use skein_lib::RequestEnvelope;
use w::Record;

const CHANGE: &[u8] = b"change";
const GOAL: &[u8] = b"goal";
const MILESTONE: &[u8] = b"milestone";
const STALE: &[u8] = b"ways-1";
const CURRENT: &[u8] = b"ways-8";

fn row(name: &[u8]) -> w::WayRow {
    w::WayRow {
        name: name.into(),
        headline: name.into(),
        line: None,
        exit: None,
        takes: List::with_capacity(0),
        path: None,
        faults: List::with_capacity(0),
    }
}

fn setup(f: &mut Fixture, project: u32) {
    let mut panel = panel(project);
    panel.offered = List::from_boxed(Box::new([row(CHANGE), row(MILESTONE), row(GOAL)]));
    panel.written_default = Some(w::WrittenDefault { key: None });
    show(f, &panel);
}

fn queue(f: &mut Fixture, project: u32, act: Act) -> Queue<Request> {
    super::event(&mut f.root, Event::Act { action: crate::Action::Pages(pages::Act::WaysEdit { project, act }) })
}

fn move_earlier(f: &mut Fixture, project: u32, name: &[u8]) -> Token {
    queue(f, project, Act::MoveEarlier { name: name.into() }).iter().find_map(|request| {
        if let Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Family { scope: c::Scope::Project(in_project), record, .. } } } } = request
            && *in_project == project
            && let w::Read::WaysBatch(_) = wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read
        { Some(*read) } else { None }
    }).expect("asked for a preview in the project's scope")
}

fn preview(offer: &[&[u8]], faults: &[&[u8]]) -> Readout {
    let answer = w::WaysBatchAnswer {
        ways: List::from_boxed(offer.iter().map(|name| row(name)).collect()),
        faults: List::from_boxed(faults.iter().map(|words| (*words).into()).collect()),
        past: 0,
        exits: List::with_capacity(0),
    };
    Readout::Family { family: wire::FORGE, record: Some(answer.encode(&w::CEILINGS).unwrap()) }
}

fn state(f: &Fixture) -> &Edit {
    f.root.pages().project_ways().expect("ways page").edit()
}

fn preview_is(f: &Fixture, ready: bool) -> Handle {
    let Edit::Draft(draft) = state(f) else { panic!("expected a draft: {:?}", state(f)) };
    match (ready, draft.preview()) {
        (true, Preview::Ready(handle)) | (false, Preview::Reading(handle)) => *handle,
        _ => panic!("unexpected preview: {:?}", draft.preview()),
    }
}

fn save(f: &mut Fixture, project: u32, preview: Handle) -> Queue<Request> {
    let mut out = queue(f, project, Act::Save { preview });
    let mut stored = super::event(&mut f.root, Event::Client { event: jig_client::Event::Stored });
    while let Some(r) = stored.pop() {
        out.push(r);
    }
    out
}

fn submit(f: &mut Fixture, project: u32, preview: Handle) -> Token {
    save(f, project, preview)
        .iter()
        .find_map(|request| {
            if let Request::Unlinked {
                request:
                    UnlinkedRequest::Down { down: Down::Send { attempt, request: Ask::Family { scope, record }, .. } },
            } = request
                && *scope == c::Scope::Project(project)
                && let w::Request::WriteWays(write) =
                    wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request
            {
                assert_eq!(write.batch.project, project);
                Some(*attempt)
            } else {
                None
            }
        })
        .expect("Save reached its project's wire")
}

fn pushed(f: &mut Fixture, attempt: Token, branch: &[u8]) {
    let outcome = w::Outcome::WaysPushed(w::WaysPushed { branch: branch.into(), commit: [1; 32] });
    up(
        &mut f.root,
        Up::Answer {
            attempt,
            envelope: RequestEnvelope::Final,
            answer: Some(Answered::Family(Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::answer(&w::Answer { outcome }),
            })),
            why: None,
        },
    );
}

#[test]
fn stale_previews_and_saves_never_answer_the_current_project() {
    for stale_preview_first in [true, false] {
        for (project, through_ask) in [(f::PROJECT, true), (OTHER, true), (OTHER, false)] {
            let mut f = fixture();
            go(&mut f.root, Address::Settings { project: f::PROJECT });
            setup(&mut f, f::PROJECT);
            move_earlier(&mut f, f::PROJECT, GOAL);
            let stale = preview_is(&f, false);
            let read = move_earlier(&mut f, f::PROJECT, GOAL);
            let stale_page =
                Told::Page { handle: stale, page: preview(&[CHANGE, GOAL, MILESTONE], &[b"not this order"]) };
            let fresh = Up::ReadDone { read, result: preview(&[GOAL, CHANGE, MILESTONE], &[]) };
            // A reply already queued by the client can meet the page even after Unwatch.
            if stale_preview_first {
                page_event(&mut f, pages::Event::Told { told: stale_page });
                up(&mut f.root, fresh);
            } else {
                up(&mut f.root, fresh);
                page_event(&mut f, pages::Event::Told { told: stale_page });
            }
            let ready = preview_is(&f, true);
            let stale_save = save(&mut f, f::PROJECT, stale);
            for request in &stale_save {
                if let Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Send { .. } } } = request {
                    panic!("a stale Save control sent the new preview");
                }
            }
            let old_attempt = submit(&mut f, f::PROJECT, ready);
            if through_ask {
                go(&mut f.root, Address::Ask { project: f::PROJECT });
                let Edit::Clean = state(&f) else { panic!("Ask kept a Settings Save") };
            }
            let out = go(&mut f.root, Address::Settings { project });
            if project != f::PROJECT {
                f.watch = opened(&out, &pages::project_ways::watch(project, &f::limits().forge).unwrap())
                    .expect("other project's watch");
                up(&mut f.root, Up::Watched { watch: f.watch, event: c::WatchEvent::Opened });
                setup(&mut f, project);
            }
            let read = move_earlier(&mut f, project, MILESTONE);
            up(&mut f.root, Up::ReadDone { read, result: preview(&[MILESTONE, CHANGE, GOAL], &[]) });
            let ready = preview_is(&f, true);
            let new_attempt = submit(&mut f, project, ready);
            if through_ask {
                pushed(&mut f, old_attempt, STALE);
                let Edit::Pending(_) = state(&f) else { panic!("stale Save answered the pending Save") };
                pushed(&mut f, new_attempt, CURRENT);
            } else {
                pushed(&mut f, new_attempt, CURRENT);
                pushed(&mut f, old_attempt, STALE);
            }
            let Edit::Pushed(result) = state(&f) else { panic!("current Save did not report its branch") };
            assert_eq!(result.branch.as_ref(), CURRENT);
        }
    }
}
