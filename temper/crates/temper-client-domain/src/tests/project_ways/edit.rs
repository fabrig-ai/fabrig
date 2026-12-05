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
    if ready {
        draft.ready().expect("expected a clean, matching preview")
    } else {
        let Preview::Reading(handle) = draft.preview() else { panic!("unexpected preview: {:?}", draft.preview()) };
        *handle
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
                let Edit::Pending { .. } = state(&f) else { panic!("stale Save answered the pending Save") };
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

const HOTFIX: &[u8] = b"hotfix";
const WRITE_DEFAULT: &[u8] = GOAL;

fn editing() -> Fixture {
    let mut f = fixture();
    go(&mut f.root, Address::Settings { project: f::PROJECT });
    let mut settings = panel(f::PROJECT);
    let mut landing = row(CHANGE);
    landing.exit = Some(w::ExitKind::Landing);
    landing.takes = List::from_boxed(Box::new([w::ExitTake::Diff]));
    let mut delegation = row(GOAL);
    delegation.exit = Some(w::ExitKind::Delegate);
    delegation.takes = List::from_boxed(Box::new([w::ExitTake::Words]));
    settings.offered = List::from_boxed(Box::new([landing, row(MILESTONE), delegation]));
    settings.written_default = Some(w::WrittenDefault { key: Some(WRITE_DEFAULT.into()) });
    settings.gallery = List::from_boxed(Box::new([
        w::GalleryRow {
            name: HOTFIX.into(),
            kind: w::GalleryKind::Way,
            line: b"A small fix".as_slice().into(),
            needs: None,
            files: List::from_boxed(Box::new([b".temper/ways/hotfix.toml".as_slice().into()])),
            path: None,
        },
        w::GalleryRow {
            name: b"held".as_slice().into(),
            kind: w::GalleryKind::Way,
            line: Box::default(),
            needs: Some(b"Needs a model".as_slice().into()),
            files: List::with_capacity(0),
            path: None,
        },
    ]));
    show(&mut f, &settings);
    f
}

fn read_batch(f: &mut Fixture, act: Act, names: &[&[u8]], default: Option<&[u8]>) -> (Token, w::WaysBatchRead) {
    queue(f, f::PROJECT, act)
        .iter()
        .find_map(|request| {
            if let Request::Unlinked {
                request:
                    UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Family { scope, record, .. } } },
            } = request
                && let w::Read::WaysBatch(batch) = wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read
            {
                assert_eq!(*scope, c::Scope::Project(f::PROJECT));
                assert_eq!(batch.project, f::PROJECT);
                assert_eq!(batch.offer.as_slice().len(), names.len());
                for (offered, expected) in batch.offer.iter().zip(names) {
                    assert_eq!(offered.as_ref(), *expected);
                }
                assert_eq!(batch.default.as_deref(), default);
                assert!(batch.files.is_empty(), "the engine composes named gallery files");
                Some((*read, batch))
            } else {
                None
            }
        })
        .expect("an effective edit asks for the whole batch")
}

fn exit_takes(kind: &w::ExitKind) -> List<w::ExitTake> {
    List::from_boxed(Box::new([match kind {
        w::ExitKind::Landing => w::ExitTake::Diff,
        w::ExitKind::Delegate => w::ExitTake::Words,
    }]))
}

fn preview_exits(f: &mut Fixture, read: Token, batch: &w::WaysBatchRead, exits: &[(&[u8], w::ExitKind)]) {
    let ways = List::from_boxed(
        batch
            .offer
            .iter()
            .map(|name| {
                let mut way = row(name);
                way.exit = exits.iter().find_map(|(exit, kind)| (*exit == name.as_ref()).then(|| kind.clone()));
                if let Some(kind) = &way.exit {
                    way.takes = exit_takes(kind);
                }
                way
            })
            .collect(),
    );
    let exits = List::from_boxed(
        exits
            .iter()
            .map(|(name, kind)| w::ChatExit {
                name: (*name).into(),
                kind: kind.clone(),
                headline: (*name).into(),
                line: None,
                takes: exit_takes(kind),
            })
            .collect(),
    );
    let answer = w::WaysBatchAnswer { ways, exits, faults: List::with_capacity(0), past: 0 };
    up(
        &mut f.root,
        Up::ReadDone {
            read,
            result: Readout::Family { family: wire::FORGE, record: Some(answer.encode(&w::CEILINGS).unwrap()) },
        },
    );
}

#[test]
fn gallery_adds_by_name_and_put_back_restores_the_written_non_landing_default() {
    let mut f = editing();
    no_read(&queue(&mut f, f::PROJECT, Act::Add { name: b"held".as_slice().into() }));
    let (read, batch) =
        read_batch(&mut f, Act::Add { name: HOTFIX.into() }, &[CHANGE, MILESTONE, GOAL, HOTFIX], Some(WRITE_DEFAULT));
    preview_exits(&mut f, read, &batch, &[(CHANGE, w::ExitKind::Landing), (GOAL, w::ExitKind::Delegate)]);
    let (read, batch) = read_batch(&mut f, Act::Remove { name: GOAL.into() }, &[CHANGE, MILESTONE, HOTFIX], None);
    preview_exits(&mut f, read, &batch, &[(CHANGE, w::ExitKind::Landing)]);
    let (read, batch) =
        read_batch(&mut f, Act::Restore { name: GOAL.into() }, &[CHANGE, MILESTONE, GOAL, HOTFIX], Some(WRITE_DEFAULT));
    preview_exits(&mut f, read, &batch, &[(CHANGE, w::ExitKind::Landing), (GOAL, w::ExitKind::Delegate)]);
    let ready = preview_is(&f, true);
    let out = save(&mut f, f::PROJECT, ready);
    let (_, write) = sent(&out).expect("review's keyed write");
    assert_eq!(write, w::Request::WriteWays(w::WriteWays { batch }));
    assert!(sent(&save(&mut f, f::PROJECT, ready)).is_none(), "one write per pending review");
}

fn no_read(out: &Queue<Request>) {
    for request in out {
        if let Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Read { .. } } } = request {
            panic!("an unavailable edit asked for a preview");
        }
    }
}

#[test]
fn removal_uses_current_preview_exits_instead_of_counting_direct_starts() {
    let mut f = editing();
    let (read, batch) = read_batch(&mut f, Act::Remove { name: GOAL.into() }, &[CHANGE, MILESTONE], None);
    no_read(&queue(&mut f, f::PROJECT, Act::Remove { name: CHANGE.into() }));
    assert_eq!(f.root.pages().project_ways().unwrap().removal(CHANGE), super::project_ways::Removal::Unknown);
    preview_exits(&mut f, read, &batch, &[(CHANGE, w::ExitKind::Landing)]);
    assert_eq!(f.root.pages().project_ways().unwrap().removal(CHANGE), super::project_ways::Removal::LastExit);
    no_read(&queue(&mut f, f::PROJECT, Act::Remove { name: CHANGE.into() }));
    let (read, batch) = read_batch(&mut f, Act::Remove { name: MILESTONE.into() }, &[CHANGE], None);
    preview_exits(&mut f, read, &batch, &[(CHANGE, w::ExitKind::Landing)]);
    no_read(&queue(&mut f, f::PROJECT, Act::Remove { name: CHANGE.into() }));
}

#[test]
fn a_partial_or_stale_preview_and_a_nonlive_or_uneditable_watch_cannot_write() {
    for change in ["permission", "behind", "ended", "partial answer"] {
        let mut f = editing();
        let read = move_earlier(&mut f, f::PROJECT, GOAL);
        let handle = preview_is(&f, false);
        let names = if change == "partial answer" { &[CHANGE, GOAL][..] } else { &[CHANGE, GOAL, MILESTONE][..] };
        up(&mut f.root, Up::ReadDone { read, result: preview(names, &[]) });
        match change {
            "permission" => {
                let super::State::Shown(panel) = f.root.pages().project_ways().unwrap().state() else {
                    panic!("shown")
                };
                let mut panel = panel.as_ref().clone();
                panel.may_change = false;
                show(&mut f, &panel);
            }
            "behind" => {
                let watch = f.watch;
                up(&mut f.root, Up::WatchEnded { watch, end: c::WatchEnd::Dropped });
            }
            "ended" => {
                let watch = f.watch;
                up(&mut f.root, Up::WatchEnded { watch, end: c::WatchEnd::NotAllowed });
            }
            "partial answer" => {
                let Edit::Draft(draft) = state(&f) else { panic!("the draft remains") };
                assert!(draft.ready().is_none());
            }
            _ => unreachable!(),
        }
        assert!(sent(&save(&mut f, f::PROJECT, handle)).is_none(), "{change}");
    }
}

fn sent(out: &Queue<Request>) -> Option<(Token, w::Request)> {
    out.iter().find_map(|request| {
        if let Request::Unlinked {
            request: UnlinkedRequest::Down { down: Down::Send { attempt, request: Ask::Family { scope, record }, .. } },
        } = request
            && *scope == c::Scope::Project(f::PROJECT)
            && record.family == wire::FORGE
        {
            Some((*attempt, wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request))
        } else {
            None
        }
    })
}

fn facts(f: &mut Fixture) {
    let bytes = w::Dismissals { dismissed: List::with_capacity(0) }.encode(&w::CEILINGS).unwrap();
    up(
        &mut f.root,
        Up::FamilyDelivered {
            watch: f.dismissed,
            record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
            digest: [0; 32],
        },
    );
}

fn keep_answer(f: &mut Fixture, attempt: Token, outcome: w::Outcome) -> Queue<Request> {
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
    )
}

fn home_requested(out: &Queue<Request>) -> bool {
    for request in out {
        if let Request::Show { address: Address::Home { project: f::PROJECT }, replace: false } = request {
            return true;
        }
    }
    false
}

#[test]
fn keeping_asks_for_its_fact_once_and_returns_home_only_on_success() {
    let mut f = editing();
    facts(&mut f);
    for result in [w::Outcome::Unknown, w::Outcome::Dismissed] {
        let out = queue(&mut f, f::PROJECT, Act::Keep);
        assert!(!home_requested(&out));
        let stored = super::event(&mut f.root, Event::Client { event: jig_client::Event::Stored });
        let (attempt, ask) = sent(&stored).or_else(|| sent(&out)).expect("keyed keep");
        assert_eq!(
            ask,
            w::Request::Dismiss(w::Dismiss { what: w::PersonFact::Ways(w::WaysKept { project: f::PROJECT }) })
        );
        assert!(sent(&queue(&mut f, f::PROJECT, Act::Keep)).is_none());
        let succeeds = result == w::Outcome::Dismissed;
        let out = keep_answer(&mut f, attempt, result);
        assert_eq!(home_requested(&out), succeeds);
        let expected = if succeeds { super::project_ways::Keep::Kept } else { super::project_ways::Keep::Refused };
        assert_eq!(f.root.pages().project_ways().unwrap().keeping(), expected);
        assert_eq!(
            f.root.forge().dismissed(crate::forge::dismissed::PersonFact::ToBegin { project: f::PROJECT }),
            Some(false)
        );
    }
}

#[test]
fn later_discards_the_in_flight_preview_without_dismissing_or_writing() {
    let mut f = editing();
    facts(&mut f);
    let read = move_earlier(&mut f, f::PROJECT, GOAL);
    let out = queue(&mut f, f::PROJECT, Act::Later);
    assert!(home_requested(&out));
    assert!(sent(&out).is_none());
    let Edit::Clean = state(&f) else { panic!("Later discards the batch") };
    up(&mut f.root, Up::ReadDone { read, result: preview(&[CHANGE, GOAL, MILESTONE], &[]) });
    let Edit::Clean = state(&f) else { panic!("late answer cannot restore the batch") };
}
