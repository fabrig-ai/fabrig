use super::*;
use crate::pages::work::piece::timeline::{Dot, Kind, Landing, Line};
use skein_lib::{Duration, Time};

const FORGE_CUT: [u8; 17] = [8; 17];
const RED_CUT: [u8; 41] = [7; 41];
const JIG_CUT: &[u8] = &[6; 24];
const PART_TITLE: &[u8] = b"Files on the engine";
const LEAF_TITLE: &[u8] = b"Record attention";
const DEEP_TITLE: &[u8] = b"Close the remaining work";
const OTHER: u64 = 29;

const fn at(seconds: u64) -> Wall {
    Wall::from_nanos(seconds.saturating_mul(1_000_000_000))
}

fn line_at(lines: &[Line], index: usize) -> &Line {
    lines.get(index).expect("timeline line in the requested window")
}

fn assert_walls(lines: &[Line], seconds: &[u64]) {
    assert_eq!(lines.len(), seconds.len());
    for (line, seconds) in lines.iter().zip(seconds) {
        assert_eq!(line.wall, at(*seconds), "{:?}", line.kind);
    }
}

fn history_read(out: &Queue<Request>, task: u64, cursor: Option<[u8; 17]>) -> Token {
    let want = w::Read::History(w::HistoryRead {
        project: f::PROJECT,
        of: w::HistoryOf::ChangeWall(w::HistoryTask { task }),
        since: None,
        until: None,
        after: cursor,
    });
    family_read(out, &want)
}

fn reds_read(out: &Queue<Request>, cursor: Option<[u8; 41]>) -> Token {
    family_read(out, &w::Read::RedHistory(w::RedHistoryRead { project: f::PROJECT, task: ROOT, cursor }))
}

fn timeline_read(out: &Queue<Request>, cursor: Option<&[u8]>) -> Token {
    reading(
        out,
        &c::Read::Timeline {
            task: ROOT,
            after: match cursor {
                Some(cursor) => Some(Box::from(cursor)),
                None => None,
            },
        },
    )
}

fn family_read(out: &Queue<Request>, wanted: &w::Read) -> Token {
    for request in out {
        if let Some(Down::Read { read, what: Readable::Family { scope, record, .. } }) = down(request)
            && let Ok(value) = w::Reading::decode(&w::CEILINGS, &mut skein_lib::Reader::new(&record.bytes))
            && value.read == *wanted
        {
            assert_eq!(
                (*scope, record.family, record.version),
                (c::Scope::Project(f::PROJECT), wire::FORGE, wire::CLIENT_VERSION)
            );
            return *read;
        }
    }
    panic!("expected {wanted:?} in {out:?}");
}

fn family_reply(world: &mut World, read: Token, record: Box<[u8]>) -> Queue<Request> {
    let result = Readout::Family { family: wire::FORGE, record: Some(record) };
    up(&mut world.root, Up::ReadDone { read, result })
}

fn jpage(world: &mut World, read: Token, events: &[j::TimelineEvent], next: Option<&[u8]>) -> Queue<Request> {
    let limits = f::limits().client;
    let bounds = jig_client_protocol_link::Limits::new(limits.domain, limits.exchanges).unwrap();
    let page = j::TimelinePage {
        events: list(events),
        next: match next {
            Some(cursor) => Some(j::Cursor { value: cursor.into() }),
            None => None,
        },
    };
    let record = j::ReadValue::Timeline(Box::new(page)).encode(bounds.wire()).unwrap();
    let value = jig_client_protocol_link::translate::reads::value(&record, &bounds).expect("Jig's timeline reply");
    world.value(read, value)
}

fn history(world: &mut World, read: Token, events: &[w::HistoryEvent], after: Option<[u8; 17]>) -> Queue<Request> {
    let result = w::HistoryReply::Page(w::HistoryPage { events: list(events), after, upper: 64, whole_since: None });
    family_reply(world, read, wire::history_answer(&w::HistoryAnswer { result }))
}

fn reds(world: &mut World, read: Token, result: w::RedHistoryResult) -> Queue<Request> {
    family_reply(world, read, w::RedHistoryAnswer { result }.encode(&w::CEILINGS).unwrap())
}

fn red_page(events: &[w::RedEvent], next: Option<[u8; 41]>) -> w::RedHistoryResult {
    w::RedHistoryResult::Page(w::RedHistory { events: list(events), next })
}

fn forge_event(task: u64, wall: u64, number: u64, what: w::HistoryWhat) -> w::HistoryEvent {
    w::HistoryEvent {
        project: f::PROJECT,
        number,
        at: at(wall).as_nanos(),
        source_at: None,
        change: task,
        repository: w::HistoryRepository { forge: 1, repository: 7 },
        landing: None,
        head: None,
        base: None,
        operation: number,
        attempt: 0,
        what,
        destination: None,
    }
}

fn jig_event(task: j::TimelineTask, wall: u64, number: u64, kind: j::TimelineKind) -> j::TimelineEvent {
    j::TimelineEvent { number, at: at(wall).as_nanos(), task, kind }
}

fn named(task: u64, title: &[u8]) -> j::TimelineTask {
    j::TimelineTask { task, title: title.into() }
}

fn own(wall: u64, number: u64, kind: j::TimelineKind) -> j::TimelineEvent {
    jig_event(named(ROOT, b"Files between chats and people"), wall, number, kind)
}

fn actor(party: u64) -> j::Actor {
    j::Actor::Party(j::ActorParty { value: party })
}

fn need() -> j::TimelineNeedKey {
    j::TimelineNeedKey {
        task: PART_A,
        object: j::InboxObject::Question(j::InboxObjectQuestion { message: CLOSER_ASK }),
    }
}

fn need_asked(wall: u64) -> j::TimelineEvent {
    jig_event(
        named(CLOSER, DEEP_TITLE),
        wall,
        1,
        j::TimelineKind::NeedAsked(j::TimelineNeedAsked {
            need: need(),
            question: j::TimelineQuestion::Question(j::TimelineQuestionWords {
                words: j::DocumentText { bytes: b"Finish without a preview?".as_slice().into(), cut: false },
            }),
        }),
    )
}

fn answered(party: u64, choice: Option<&[u8]>) -> j::TimelineKind {
    let object = if choice.is_some() {
        j::InboxObject::PersonTask
    } else {
        j::InboxObject::Question(j::InboxObjectQuestion { message: party })
    };
    let need = j::TimelineNeedKey { task: ROOT, object };
    j::TimelineKind::NeedAnswered(j::TimelineNeedAnswered {
        need,
        actor: actor(party),
        choice: match choice {
            Some(choice) => Some(Box::from(choice)),
            None => None,
        },
    })
}

fn words(by: u64) -> j::TimelineKind {
    let snippet = if by == f::PARTY { Some(b"Please keep the previous route".as_slice().into()) } else { None };
    j::TimelineKind::Words(j::TimelineWords { sender: by, snippet })
}

fn done() -> j::TimelineKind {
    j::TimelineKind::Ended(j::TimelineEnded { ending: j::TimelineEnding::Done })
}

fn open_history(
    world: &mut World,
    task: c::Task,
    live_parts: &[c::TaskLine],
    ended_parts: &[c::TaskLine],
) -> (Queue<Request>, Token) {
    let out = world.document(task);
    let reds = red_watch(&out, ROOT);
    let watched = parts_watch(&out, ROOT);
    deliver(&mut world.root, watched, live(live_parts, false));
    let out = world.value(parts_read(&out, ROOT, Some(c::PhaseClass::Ended), None), ended(ended_parts, None));
    (out, reds)
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one joined window checks the three ordered owners and their first earlier demand"
)]
fn a_timeline_joins_ordered_heads_and_groups_first_starts_across_a_cut() {
    let mut world = World::open(ROOT);
    let mut a = line(PART_A, ROOT, PART_TITLE, Some(1), false, NO_PARTS);
    let mut b = line(PART_B, ROOT, LEAF_TITLE, None, false, NO_PARTS);
    // These known non-change rows need no forge lookup. A deeper need still
    // comes through the one authorized Jig timeline (not a read on its relay).
    a.parts = list(&[c::RowPart::Nothing]);
    b.parts = list(&[c::RowPart::Nothing]);
    let (open, _) = open_history(&mut world, root_task(CUSTOM), &[a, b], &[]);
    let jig = timeline_read(&open, None);
    let red = reds_read(&open, None);
    let forge = history_read(&open, ROOT, None);
    let first = jpage(
        &mut world,
        jig,
        &[
            need_asked(440),
            own(420, 22, answered(OTHER, Some(b"Wait"))),
            own(410, 21, answered(f::PARTY, None)),
            own(400, 20, words(f::PARTY)),
            own(390, 19, j::TimelineKind::Amended(j::TimelineActor { actor: actor(OTHER) })),
            own(
                380,
                16,
                j::TimelineKind::Held(j::TimelineHeld { actor: Some(actor(f::PARTY)), why: j::HoldCategory::Stopped }),
            ),
            own(370, 15, j::TimelineKind::Released(j::TimelineActor { actor: actor(f::PARTY) })),
            own(240, 17, words(OTHER)),
            own(240, 18, j::TimelineKind::Held(j::TimelineHeld { actor: None, why: j::HoldCategory::Stalled })),
            jig_event(named(PART_A, PART_TITLE), 140, 2, j::TimelineKind::FirstStart),
        ],
        Some(JIG_CUT),
    );
    assert!(first.is_empty(), "the other owners have not sent a head");
    let cut = history(&mut world, forge, &[], Some(FORGE_CUT));
    let forge = history_read(&cut, ROOT, Some(FORGE_CUT));
    let out = history(&mut world, forge, &[forge_event(ROOT, 360, 12, w::HistoryWhat::Ready)], None);
    assert!(out.is_empty(), "no history is read for a non-change part or the deeper asker");
    assert_eq!(world.piece().timeline().lines(), []);
    let out = reds(
        &mut world,
        red,
        red_page(
            &[
                w::RedEvent { finding: 18, at: at(450).as_nanos(), kind: w::RedEventKind::Cleared },
                w::RedEvent {
                    finding: 18,
                    at: at(240).as_nanos(),
                    kind: w::RedEventKind::Filed(w::RedFiled { tests: Some(3) }),
                },
            ],
            None,
        ),
    );
    let jig = timeline_read(&out, Some(JIG_CUT));
    jpage(
        &mut world,
        jig,
        &[
            jig_event(named(PART_B, LEAF_TITLE), 140, 1, j::TimelineKind::FirstStart),
            own(
                110,
                4,
                j::TimelineKind::Delegated(j::TimelineDelegated {
                    first: false,
                    members: list(&[named(PART_B, LEAF_TITLE)]),
                }),
            ),
            own(
                100,
                2,
                j::TimelineKind::Delegated(j::TimelineDelegated {
                    first: true,
                    members: list(&[named(PART_A, PART_TITLE), named(PART_C, b"Former part")]),
                }),
            ),
            own(
                80,
                1,
                j::TimelineKind::Made(j::TimelineMade {
                    actor: Some(actor(f::PARTY)),
                    requester: Some(actor(f::PARTY)),
                    source: Some(named(41, b"Files from a chat")),
                }),
            ),
        ],
        None,
    );
    let timeline = world.piece().timeline();
    let lines = timeline.lines();
    assert_walls(lines, &[450, 440, 420, 410, 400, 390, 380, 370, 360, 240, 240, 240]);
    let Kind::RedCleared { .. } = &line_at(lines, 0).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 0).kind)
    };
    let Kind::NeedAsked { asker: Some(asker), question: c::TimelineQuestion::Question { .. } } =
        &line_at(lines, 1).kind
    else {
        panic!("expected timeline kind: {:?}", line_at(lines, 1).kind)
    };
    assert_eq!(asker.title.as_ref(), DEEP_TITLE);
    assert!(asker.address.is_none());
    let Kind::NeedAnswered { by_you: false, choice: Some(choice) } = &line_at(lines, 2).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 2).kind)
    };
    assert_eq!(choice.as_ref(), b"Wait");
    let Kind::NeedAnswered { by_you: true, choice: None } = &line_at(lines, 3).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 3).kind)
    };
    let Kind::Words { by_you: true, snippet: Some(words) } = &line_at(lines, 4).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 4).kind)
    };
    assert_eq!(words.as_ref(), b"Please keep the previous route");
    assert_eq!(line_at(lines, 4).kind.dot(), Dot::You);
    let Kind::Amended { by_you: false, by: None } = &line_at(lines, 5).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 5).kind)
    };
    let Kind::Words { by_you: false, snippet: None } = &line_at(lines, 9).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 9).kind)
    };
    let Kind::Held { by_you: false, why: c::HoldCategory::Stalled } = &line_at(lines, 10).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 10).kind)
    };
    let Kind::RedFiled { tests: Some(3), .. } = &line_at(lines, 11).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 11).kind)
    };
    assert!(timeline.more());

    world.act(Act::ShowEarlierWork { task: PART_B });
    assert_eq!(world.piece().timeline().lines().len(), 12);
    world.act(Act::ShowEarlierWork { task: ROOT });
    let lines = world.piece().timeline().lines();
    let Kind::PartsStarted { parts } = &line_at(lines, 12).kind else {
        panic!("one combined start: {:?}", line_at(lines, 12))
    };
    let [a, b] = parts.as_slice() else { panic!("both first starts: {parts:?}") };
    assert_eq!((&*a.title, &*b.title), (PART_TITLE, LEAF_TITLE), "ties break by task before event identity");
    assert_eq!(a.address, Some(Address::Work { task: PART_A }));
    assert_eq!(b.address, Some(Address::Task { task: PART_B }));
    let Kind::PartsAdded { parts } = &line_at(lines, 13).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 13).kind)
    };
    assert_eq!(parts.len(), 1);
    let Kind::PartsPlanned { count: 2, titles } = &line_at(lines, 14).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 14).kind)
    };
    assert!(titles.get(1).unwrap().address.is_none());
    let Kind::Started { by_you: true, chat: Some(chat) } = &line_at(lines, 15).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 15).kind)
    };
    assert_eq!(chat.address, Some(Address::Chat { task: 41 }));
    assert_eq!(lines.len(), 16, "once per sentence, not once per record");
    assert!(!world.piece().timeline().more());
}

#[test]
fn terminal_forge_evidence_refines_jig_endings_without_copying_gate_proofs() {
    let mut world = World::open(ROOT);
    let mut head = root_task(CUSTOM);
    head.chip.phase = c::Phase::Done;
    head.chip.details.phase = c::ChipPhase::Ended;
    head.chip.details.details.ending = Some(landing(MERGE));
    head.chip.details.details.ended_at = Some(at(502));
    let mut aside = landed(line(PART_A, ROOT, PART_TITLE, Some(1), false, NO_PARTS));
    aside.chip.details.details.ending = Some(c::ChipEnding::Done(c::ResultValue::Report(title(b"No edits now"))));
    aside.ended_at = Some(at(504));
    let (open, _) = open_history(&mut world, head, &[], &[aside]);
    let root_forge = history_read(&open, ROOT, None);
    let red = reds_read(&open, None);
    let jig = timeline_read(&open, None);
    let mut passed_gate = forge_event(
        ROOT,
        490,
        34,
        w::HistoryWhat::GateEnded(w::HistoryGateEnded {
            gate: 1,
            key: [0; 32],
            verdict: w::HistoryGateVerdict::Passed,
        }),
    );
    passed_gate.landing = Some(w::HistoryInLanding { task: 41, round: 1, unit: 1 });
    let mut proved =
        forge_event(ROOT, 480, 33, w::HistoryWhat::Proved(w::HistoryProved { proofs: List::with_capacity(0) }));
    proved.landing = passed_gate.landing.clone();
    let mut formed = forge_event(
        ROOT,
        470,
        32,
        w::HistoryWhat::Formed(w::HistoryFormed {
            members: list(&[w::HistoryMember { change: ROOT, unit: 1, head: [0xab; 32] }]),
            place: 1,
        }),
    );
    formed.landing = passed_gate.landing.clone();
    let out = history(&mut world, root_forge, &[passed_gate, proved, formed], Some(FORGE_CUT));
    // Only one change history is admitted at a time; the direct child takes
    // the slot while the head's ordered buffer has records.
    let aside_forge = history_read(&out, PART_A, None);
    let no_change =
        forge_event(PART_A, 460, 45, w::HistoryWhat::Ended(w::HistoryEnded { ending: w::HistoryEnding::NoChange }));
    let child_ready = forge_event(PART_A, 465, 44, w::HistoryWhat::Ready);
    history(&mut world, aside_forge, &[child_ready, no_change], None);
    jpage(&mut world, jig, &[jig_event(named(PART_A, PART_TITLE), 504, 3, done()), own(502, 7, done())], None);
    assert_eq!(world.piece().timeline().lines(), []);
    let out = reds(&mut world, red, red_page(&[], None));
    let forge = history_read(&out, ROOT, Some(FORGE_CUT));
    let mut landed = forge_event(ROOT, 450, 42, w::HistoryWhat::Landed);
    landed.head = Some([0xab; 32]);
    landed.destination =
        Some(w::HistoryDestination { branch: b"releases/next".as_slice().into(), landing_branch: Some(true) });
    history(&mut world, forge, &[landed], None);
    let piece = world.piece();
    let lines = piece.timeline().lines();
    assert_walls(lines, &[480, 470, 460, 450]);
    let Kind::ChecksPassed { .. } = &line_at(lines, 0).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 0).kind)
    };
    let Kind::ChecksStarted { .. } = &line_at(lines, 1).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 1).kind)
    };
    let Kind::Ended { state: Ending::SetAside, part: Some(part), .. } = &line_at(lines, 2).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 2).kind)
    };
    assert_eq!(part.address, Some(Address::Work { task: PART_A }));
    assert_eq!(line_at(lines, 2).kind.dot(), Dot::Aside);
    let Kind::Ended { state: Ending::Landed, branch: Some(branch), .. } = &line_at(lines, 3).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 3).kind)
    };
    assert_eq!(branch.as_ref(), b"releases/next");
    assert_eq!(line_at(lines, 3).commit, Some(*b"abababa"));
    assert_eq!(
        piece.landing(),
        Some(&Landing {
            branch: Some(b"releases/next".as_slice().into()),
            landing_branch: Some(true),
            commit: Some(*b"abababa")
        })
    );
    assert_eq!(piece.end(), Some(End { state: Ending::Landed, at: Some(at(450)), commit: Some(*b"abababa") }));
    assert_eq!(
        piece.parts().first().expect("direct part").end(),
        Some(End { state: Ending::SetAside, at: Some(at(460)), commit: None })
    );
    assert_eq!(piece.parts().first().expect("direct part").landing(), None);
}

#[test]
fn show_earlier_reopens_instead_of_appending_a_stale_cut_and_refreshes_in_wall_order() {
    let mut world = World::open(ROOT);
    let document = root_task(CUSTOM);
    let (open, red_watch) = open_history(&mut world, document, &[], &[]);
    let mut newest = List::with_capacity(15);
    for id in 0_u64..15 {
        newest
            .push(own(500_u64.saturating_sub(id.saturating_mul(3)), 10_u64.saturating_add(id), words(f::PARTY)))
            .expect("fifteen visible words");
    }
    jpage(&mut world, timeline_read(&open, None), newest.as_slice(), None);
    history(&mut world, history_read(&open, ROOT, None), &[], None);
    let first =
        w::RedEvent { finding: 2, at: at(300).as_nanos(), kind: w::RedEventKind::Filed(w::RedFiled { tests: None }) };
    reds(&mut world, reds_read(&open, None), red_page(core::slice::from_ref(&first), Some(RED_CUT)));
    let opening = list(world.piece().timeline().lines());
    assert_eq!(opening.len(), 12);
    assert!(world.piece().timeline().more());
    let out = world.act(Act::ShowEarlierWork { task: ROOT });
    let page = reds_read(&out, Some(RED_CUT));
    assert_eq!(world.piece().timeline().lines(), opening.as_slice());
    assert!(world.act(Act::ShowEarlierWork { task: ROOT }).is_empty(), "one earlier demand in flight");
    let reopen = reds(&mut world, page, w::RedHistoryResult::Stale);
    assert_eq!(world.piece().timeline().lines(), opening.as_slice(), "the already displayed window stays up");
    jpage(&mut world, timeline_read(&reopen, None), newest.as_slice(), None);
    let backdated = forge_event(ROOT, 495, 63, w::HistoryWhat::Ready);
    history(&mut world, history_read(&reopen, ROOT, None), &[backdated], None);
    assert_eq!(world.piece().timeline().lines(), opening.as_slice(), "wait for the missing head");
    let changed = w::RedEvent {
        finding: 3,
        at: at(496).as_nanos(),
        kind: w::RedEventKind::Filed(w::RedFiled { tests: Some(1) }),
    };
    reds(&mut world, reds_read(&reopen, None), red_page(&[changed, first], None));
    let lines = world.piece().timeline().lines();
    assert_eq!(lines.len(), 18);
    assert_eq!(
        [line_at(lines, 0).wall, line_at(lines, 1).wall, line_at(lines, 2).wall, line_at(lines, 3).wall],
        [at(500), at(497), at(496), at(495)]
    );
    let Kind::Words { .. } = &line_at(lines, 1).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 1).kind)
    };
    let Kind::RedFiled { tests: Some(1), .. } = &line_at(lines, 2).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 2).kind)
    };
    let Kind::Ready { .. } = &line_at(lines, 3).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 3).kind)
    };
    let Kind::RedFiled { tests: None, .. } = &line_at(lines, 17).kind else {
        panic!("expected timeline kind: {:?}", line_at(lines, 17).kind)
    };
    assert!(!world.piece().timeline().more());

    let refresh = world.family(red_watch, red_count(2));
    let pending = reds_read(&refresh, None);
    assert_eq!(world.piece().timeline().lines().len(), 18, "a forge mark refreshes independently of task activity");
    jpage(&mut world, timeline_read(&refresh, None), newest.as_slice(), None);
    history(&mut world, history_read(&refresh, ROOT, None), &[], None);
    reds(&mut world, pending, red_page(&[], None));
    assert_eq!(
        world.piece().timeline().lines().len(),
        15,
        "refresh preserves the expanded demand, not the stale records"
    );
}

#[test]
fn a_busy_history_retries_in_place_and_leaving_discards_the_reply() {
    let mut world = World::open(ROOT);
    let (open, _) = open_history(&mut world, root_task(CUSTOM), &[], &[]);
    jpage(&mut world, timeline_read(&open, None), &[own(20, 1, words(f::PARTY))], None);
    reds(&mut world, reds_read(&open, None), red_page(&[], None));
    let result = w::HistoryReply::Busy;
    let out =
        family_reply(&mut world, history_read(&open, ROOT, None), wire::history_answer(&w::HistoryAnswer { result }));
    assert!(out.is_empty(), "a busy owner does not spin a read");
    assert!(!world.piece().timeline().more(), "busy is not evidence that older lines exist");
    let mut env = f::env(&f::limits());
    env.now = Time::ZERO.saturating_add(Duration::from_secs(1));
    let mut retry = Queue::uncapped();
    crate::fire(&mut world.root, &env, &mut retry);
    let read = history_read(&retry, ROOT, None);
    go(&mut world.root, Address::Work { task: PART_A });
    history(&mut world, read, &[forge_event(ROOT, 10, 1, w::HistoryWhat::Ready)], None);
    assert_eq!(world.piece().number(), PART_A);
    assert_eq!(world.piece().timeline().lines(), []);
}
