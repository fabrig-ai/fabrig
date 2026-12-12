use jig_client_protocol_wire::Record as _;
#[path = "tests/back.rs"]
mod back;
#[path = "tests/bare_word.rs"]
mod bare_word;
#[path = "tests/close.rs"]
mod close;
#[path = "tests/copy.rs"]
mod copy;
#[path = "tests/copy_start.rs"]
mod copy_start;

#[path = "tests/talk.rs"]
mod talk;

#[path = "tests/own.rs"]
mod own;

#[path = "tests/chat_send.rs"]
mod chat_send;
#[path = "tests/editing.rs"]
mod editing;
#[path = "tests/events.rs"]
mod events;
#[path = "tests/files.rs"]
mod files;
#[path = "tests/follow.rs"]
mod follow;
#[path = "tests/goal.rs"]
mod goal;
#[path = "tests/kept.rs"]
mod kept;
#[path = "tests/keys.rs"]
mod keys;
#[path = "tests/lending.rs"]
mod lending;
#[path = "tests/loading.rs"]
mod loading;
#[path = "tests/named.rs"]
mod named;
#[path = "tests/paste.rs"]
mod paste;
#[path = "tests/playground.rs"]
mod playground;
#[path = "tests/project.rs"]
mod project;
#[path = "tests/refused.rs"]
mod refused;
#[path = "tests/rename.rs"]
mod rename;
#[path = "tests/wake.rs"]
mod wake;

use crate::{
    host::{Duties, Host, Report, Settings, Start},
    limits,
};
use jig_client::{Message, Request};
use jig_client_protocol_wire as w;
use jig_client_test_records as records;
use skein_lib::{Duration, List, Reader, Secret, Time, Wall, Writer};
use skein_ui_screen::{Rgb, Size};
use skein_ui_screen_terminal::Key;
use smith_transcript::Record;
use temper_client_domain::{
    self as root, Address, Place,
    pages::{
        Act,
        terminal::{self, Command, Font, Theme},
    },
};
use temper_client_tui::{BoxEnd, BoxStage, ComposerPlace, Event, Local, Note, Own, Row, Scheme, Tab, Told, WalkStep};
use temper_client_view::shared::NeedTarget;

fn settings() -> Settings {
    let mut limits = limits::tui();
    // The largest frames in these fixtures are the 120 by 40 launchpad open checks.
    limits.most = Size { columns: 120, rows: 40 };
    Settings { limits, download_directory: false }
}

fn host() -> Host {
    Host::new(&settings(), 7, Time::ZERO, Wall::EPOCH)
}

/// Fresh hosts sharing only the settings and words checked by the first host.
struct Hosts {
    settings: Settings,
    host: Host,
    first: bool,
}
impl Hosts {
    fn new() -> Self {
        let settings = settings();
        let host = Host::new(&settings, 7, Time::ZERO, Wall::EPOCH);
        Self { settings, host, first: true }
    }

    fn next(&mut self) -> &mut Host {
        if self.first {
            self.first = false;
        } else {
            let words = self.host.view.words().clone();
            self.host = Host::with_checked_words(&self.settings, words, 7, Time::ZERO, Wall::EPOCH);
        }
        &mut self.host
    }
}

fn start(host: &mut Host, credential: Option<Secret>) -> Duties {
    start_look(host, credential, None, false)
}

fn start_look(host: &mut Host, credential: Option<Secret>, background: Option<Rgb>, boxed: bool) -> Duties {
    start_at(host, credential, background, boxed, crate::start::testing::origin(), None)
}

const START_SIZE: Size = Size { columns: 80, rows: 24 };

fn start_at(
    host: &mut Host,
    credential: Option<Secret>,
    background: Option<Rgb>,
    boxed: bool,
    address: temper_client_tui::Origin,
    project: Option<u32>,
) -> Duties {
    host.report(Report::Start(Start {
        working: Box::default(),
        set_up: false,
        box_log: Box::default(),
        site: Box::default(),
        front: false,
        size: START_SIZE,
        scheme: Some(Scheme::Dark),
        background,
        plain: false,
        version: Box::default(),
        boxed,
        address,
        local: false,
        note: None,
        project,
        kept: Vec::new(),
        credential,
    }))
}

fn link(address: &str) -> Vec<Key> {
    vec![
        Key::Paste(format!("http://{address}/jig/v1/sign-in/link?secret={}", "A".repeat(43)).into_bytes().into()),
        Key::Enter,
    ]
}

fn text(host: &mut Host) -> String {
    String::from_utf8(host.frame().text().into_vec()).expect("UTF-8 frame")
}

fn has_option(host: &Host, name: &[u8]) -> bool {
    host.tree().nodes().iter().any(|node| node.role == skein_ui::Role::MenuItem && node.name.as_deref() == Some(name))
}

fn empty(duties: &Duties) {
    assert_eq!(duties.asked.len(), 0);
    assert!(duties.keep.is_none());
    assert!(duties.note.is_none());
    assert!(!duties.local);
    assert!(duties.read.is_none());
    assert!(duties.save.is_none());
    assert!(duties.address.is_none());
    assert!(duties.visited.is_none());
    assert!(duties.open.is_none());
    assert!(!duties.listen);
    assert!(!duties.unlisten);
    assert!(duties.answer.is_none());
    assert!(!duties.close);
    assert!(duties.stop.is_none());
    assert!(duties.lend.is_none());
    assert!(!duties.unlend);
}

#[test]
fn a_handshake_report_changes_the_hosts_bottom_row_and_clearing_restores_it() {
    use temper_client_tui::{Handshake, Origin};
    for signed_in in [false, true] {
        let mut host = host();
        start_at(
            &mut host,
            signed_in.then(|| Secret::new(Box::new([7; 40]))),
            None,
            false,
            Origin::parse(b"https://dev.fabrig.ai").expect("origin"),
            None,
        );
        if signed_in {
            let hello = hello_for_me(&host, launchpad_me(true));
            let duties = host
                .report(Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::Record(hello) }));
            admit(&mut host, duties);
            host.report(Report::Heard(jig_client::Event::StreamGone));
        }
        let before = text(&mut host);
        empty(&host.report(Report::Handshake { failed: Some(Handshake::Untrusted) }));
        assert_eq!(host.state.as_ref().expect("started").handshake(), Some(Handshake::Untrusted));
        let frame = text(&mut host);
        assert!(
            frame
                .lines()
                .last()
                .expect("bottom row")
                .trim_start()
                .starts_with("● Offline: dev.fabrig.ai's certificate isn't trusted"),
            "signed in {signed_in}: {frame}"
        );
        empty(&host.report(Report::Handshake { failed: None }));
        assert_eq!(text(&mut host), before);
    }
}

#[test]
fn a_box_line_report_is_told_to_the_tui() {
    use temper_client_tui::{BoxLine, BoxState};

    let mut host = host();
    start(&mut host, None);
    let step = b"forgejo-3".as_slice();
    let line = b"forge is restarting".as_slice();
    empty(&host.report(Report::Front(BoxLine::Restarting { step: step.into() })));
    empty(&host.report(Report::Front(BoxLine::Log { line: line.into() })));

    let state = host.state.as_ref().expect("started TUI");
    assert_eq!(state.box_state(), BoxState::Restarting { step });
    assert_eq!(state.box_lines().collect::<Vec<_>>(), vec![line]);
}

#[test]
fn a_started_group_is_noticed_for_six_seconds_but_a_dormant_group_is_not() {
    use temper_client_tui::{BoxLine, BoxState, Notice};
    for started in [false, true] {
        let mut host = host();
        start_local(&mut host, true, true, None, None);
        host.clocks(Time::from_nanos(10), Wall::EPOCH);
        host.report(Report::Front(BoxLine::Starting { name: b"Forgejo".as_slice().into() }));
        host.report(Report::Front(if started {
            BoxLine::Started { name: b"Forgejo".as_slice().into() }
        } else {
            BoxLine::Dormant { name: b"Forgejo".as_slice().into() }
        }));
        assert_eq!(host.state().box_state(), BoxState::Running);
        assert_eq!(host.state().notice(), started.then_some(&Notice::Started { name: b"Forgejo".as_slice().into() }));
        assert_eq!(host.notice_end, started.then_some(Time::from_nanos(6_000_000_010)));
        if started {
            assert_eq!(host.deadline(), host.notice_end);
            host.clocks(Time::from_nanos(6_000_000_009), Wall::EPOCH);
            host.report(Report::Due);
            assert!(host.state().notice().is_some());
            host.clocks(Time::from_nanos(6_000_000_010), Wall::EPOCH);
            host.report(Report::Due);
            assert!(host.state().notice().is_none());
        }
    }
}

#[test]
fn the_fronts_setup_log_path_and_site_reach_the_tui() {
    for front in [false, true] {
        let mut host = host();
        host.report(Report::Start(Start {
            working: Box::default(),
            set_up: true,
            box_log: b"/data/box/logs/box.log".as_slice().into(),
            site: b"127.0.0.1:8443".as_slice().into(),
            plain: false,
            version: Box::default(),
            front,
            size: Size { columns: 80, rows: 24 },
            scheme: Some(Scheme::Dark),
            background: None,
            boxed: front,
            address: temper_client_tui::Origin::Http("127.0.0.1:8367".parse().expect("fixture socket")),
            local: front,
            note: None,
            project: None,
            kept: Vec::new(),
            credential: None,
        }));
        assert_eq!(host.state().set_up(), front);
        assert_eq!(host.state().site(), if front { b"127.0.0.1:8443".as_slice() } else { b"" });
        assert_eq!(host.state().box_log(), if front { b"/data/box/logs/box.log".as_slice() } else { b"" });
    }
}

#[test]
fn box_stages_in_a_live_or_replayed_turn_use_its_wall() {
    use crate::journey::{Facts, Recorder, Replay};
    use temper_client_tui::BoxStage;
    let facts = Facts {
        working: Box::default(),
        download_directory: false,
        seed: 7,
        now: Time::ZERO,
        wall: Wall::EPOCH,
        size: Size { rows: 24, columns: 80 },
        scheme: Some(Scheme::Dark),
        background: None,
        plain: false,
        version: Box::default(),
        address: temper_client_tui::Origin::Http("127.0.0.1:8367".parse().expect("fixture socket")),
        local: true,
        front: true,
        set_up: false,
        box_log: Box::default(),
        site: b"127.0.0.1:8443".as_slice().into(),
        boxed: true,
        note: None,
        project: None,
        kept: Vec::new(),
        credential: None,
    };
    let (mut host, start) = facts.start();
    let mut recorder = Recorder::new(&facts);
    let mut frames = Vec::new();
    for (seconds, report, deadline, want) in [
        (1_u64, start, None, "Starting the box…"),
        (6, Report::Stage(BoxStage::Fetching { done: 0, total: None }), Some(7), "Starting the box…"),
        (7, Report::Due, Some(21), "Downloading temper-box, once for this build  0.0 MB"),
        (8, Report::Stage(BoxStage::Fetching { done: 12_300_000, total: None }), Some(23), "12.3 MB"),
        (23, Report::Due, None, "waiting for 127.0.0.1:8443…"),
    ] {
        let now = Time::from_nanos(seconds * 1_000_000_000);
        let wall = Wall::from_nanos((seconds + 5_000) * 1_000_000_000);
        host.clocks(now, wall);
        recorder.turn(now, wall);
        recorder.report(&mut host, report);
        assert!(text(&mut host).contains(want), "turn at {seconds}s says {want}");
        let next = host.deadline();
        assert_eq!(next, deadline.map(|seconds| Time::from_nanos(seconds * 1_000_000_000)));
        recorder.mark(&mut host);
        recorder.deadline(next);
        frames.push(host.frame().print());
    }
    let saved = recorder.save(&mut host);
    let mut replay = Replay::new(&saved).expect("ordered front recording");
    for frame in frames {
        let mark = replay.next().expect("the turn uses the same deadline in replay").expect("recorded mark");
        assert_eq!(mark.frame.print(), frame, "the turn draws the same row in replay");
    }
    assert!(replay.next().expect("final replay deadline checked").is_some(), "recorded end");
    assert!(replay.next().expect("replay ended").is_none());
}

#[test]
fn control_t_records_the_frame_before_calls_are_shown() {
    use crate::journey::{Facts, Line, Recorder, lines, prove};
    let facts = Facts {
        working: Box::default(),
        download_directory: false,
        seed: 7,
        now: Time::ZERO,
        wall: Wall::EPOCH,
        size: Size { rows: 24, columns: 120 },
        scheme: Some(Scheme::Dark),
        background: None,
        plain: false,
        version: Box::default(),
        address: temper_client_tui::Origin::Http("127.0.0.1:8367".parse().expect("fixture socket")),
        local: false,
        front: false,
        set_up: false,
        box_log: Box::default(),
        site: Box::default(),
        boxed: false,
        note: None,
        project: None,
        kept: Vec::new(),
        credential: Some(Secret::new(Box::new([7; 40]))),
    };
    let (mut host, start) = facts.start();
    let mut recorder = Recorder::new(&facts);
    let mut report = |host: &mut Host, now: Time, report| {
        let wall = Wall::from_nanos(now.as_nanos());
        host.clocks(now, wall);
        recorder.turn(now, wall);
        let mut asked = Vec::new();
        let mut pending = std::collections::VecDeque::from([report]);
        while let Some(report) = pending.pop_front() {
            for request in recorder.report(host, report).asked {
                pending.extend(background_reply(&request));
                asked.push(request);
            }
        }
        recorder.deadline(host.deadline());
        host.frame();
        Duties { asked, ..Duties::default() }
    };
    report(&mut host, Time::ZERO, start);
    let hello = hello_for_me(&host, launchpad_me(true));
    let live = Time::from_nanos(1);
    let mut duties = report(
        &mut host,
        live,
        Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::Record(hello) }),
    );
    let now = Time::from_nanos(host.env.limits.client.domain.backoff.first.as_nanos());
    duties.asked.extend(report(&mut host, now, Report::Due).asked);
    let chats = watch(&duties, &home_subject(&duties));
    report(&mut host, now, delivery_report(chats, &w::DeliveryValue::Tasks(home_tasks(false))));
    // The recorder's fake supplies the chat rows, not the other launchpad reads.
    let now = now.max(live.saturating_add(START_WAIT));
    report(&mut host, now, Report::Due);
    report(&mut host, now, Report::Key(Key::Down));
    report(&mut host, now, Report::Key(Key::Enter));
    assert_eq!(host.root.pages().address(), &Address::Chat { task: NEWEST });
    let before = host.frame().print();
    let key = Key::Control(b't');
    report(&mut host, now, Report::Key(key.clone()));

    let saved = recorder.save(&mut host);
    let records = lines(&saved).expect("recording");
    let at = records.iter().position(|line| matches!(line, Line::Key { key: found, .. } if found == &key)).unwrap();
    assert!(matches!(&records[at], Line::Key { event: Some(event), .. } if event.as_ref() == b"Calls"));
    assert!(
        matches!(&records[at - 1], Line::Mark(Some(frame)) if *frame == before),
        "Ctrl-t marks the frame it acts on"
    );
    assert!(text(&mut host).contains("every call shown · Ctrl-t hides them"));
    assert!(prove(&saved).is_ok(), "replay proves the toggle and the frame it marked");
}

#[test]
fn a_pasted_link_is_checked_before_it_is_sent() {
    let rows = [
        (vec![Key::Paste(b"not a link".as_slice().into()), Key::Enter], false, "That is not a sign-in link"),
        (link("127.0.0.1:9000"), false, "That link is for 127.0.0.1:9000"),
        (link("127.0.0.1:8367"), true, "Signing in…"),
        (
            vec![
                Key::Paste(format!("http://127.0.0.1:8367/sign-in?secret={LOCAL_SECRET}").into_bytes().into()),
                Key::Enter,
            ],
            true,
            "Signing in…",
        ),
        (
            vec![
                Key::Paste(format!("http://127.0.0.1:9000/sign-in?secret={LOCAL_SECRET}").into_bytes().into()),
                Key::Enter,
            ],
            false,
            "That link is for 127.0.0.1:9000",
        ),
    ];
    for (keys, sends, line) in rows {
        let mut host = host();
        ask(&start(&mut host, None));
        host.frame();
        let mut asked = Vec::new();
        for key in keys {
            let duties = host.report(Report::Key(key));
            assert!(duties.keep.is_none());
            asked.extend(duties.asked);
        }
        if sends {
            assert_eq!(asked.len(), 1);
            assert!(matches!(
                asked.first(),
                Some(Request::Exchange { credential: None, message: Message::SignInLink(secret), .. })
                    if w::LinkSignIn::decode(&w::CEILINGS, &mut skein_lib::Reader::new(secret))
                        .expect("link record").secret.expose() == [0; 32]
            ));
            assert!(!text(&mut host).contains(&"A".repeat(43)));
        } else {
            assert!(asked.is_empty(), "{line}: {asked:?}");
        }
        assert!(text(&mut host).contains(line), "{line}: {}", text(&mut host));
    }
}

#[test]
fn the_credential_is_kept_and_erased_as_the_link_says() {
    for (held, signed_out) in [(false, false), (true, false), (true, true)] {
        let mut host = host();
        let credential = held.then(|| Secret::new(vec![7; 40].into_boxed_slice()));
        let duties = start(&mut host, credential.clone());
        assert!(duties.keep.is_none());
        if held {
            assert!(duties.asked.iter().any(|request| matches!(request,
                Request::OpenStream { credential: offered, .. } if offered == &credential
            )));
        } else {
            ask(&duties);
        }
        if signed_out {
            let duties =
                host.report(Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::SignedOut }));
            assert_eq!(duties.keep, Some(None));
            assert!(text(&mut host).contains("Signed out."));
            assert!(host.report(Report::Due).keep.is_none());
        }
    }
}

#[test]
fn reports_keep_their_order() {
    let mut host = host();
    assert_eq!(host.frame().size(), Size { columns: 0, rows: 0 });
    ask(&start(&mut host, None));
    host.frame();
    assert_eq!(host.event_of(&Key::Enter), Some(Event::SignIn));
    assert_eq!(host.event_of(&Key::Char('h')), Some(Event::Typed { value: b"h".as_slice().into() }));
    assert_eq!(host.event_of(&Key::Control(b'c')), None);
    // Reading an event leaves the field and focus unchanged.
    assert_eq!(host.event_of(&Key::Char('h')), Some(Event::Typed { value: b"h".as_slice().into() }));
    for key in link("127.0.0.1:8367") {
        let duties = host.report(Report::Key(key));
        for request in duties.asked {
            if let Request::Exchange { exchange, .. } = request {
                host.report(Report::Heard(jig_client::Event::Lost { exchange }));
            }
        }
    }
    assert!(text(&mut host).contains("no answer from the engine"));
    let size = Size { columns: 40, rows: 12 };
    host.report(Report::Resize(size));
    assert_eq!(host.frame().size(), size);
    assert!(host.report(Report::Key(Key::Control(b'c'))).close);
    assert_eq!(host.deadline(), None);
    empty(&host.report(Report::Key(Key::Enter)));
    empty(&host.report(Report::Resize(Size { columns: 1, rows: 1 })));
    empty(&host.report(Report::Due));
    assert_eq!(host.frame().size(), size);
    host.report(Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::SignedOut }));
    host.report(Report::Kept { written: false });
}

#[test]
fn the_tui_layout_uses_the_frames_width_limit() {
    const MOST_COLUMNS: u16 = temper_client_tui::HALVES - 1;
    const NARROWER_COLUMNS: u16 = MOST_COLUMNS - 1;
    let mut settings = settings();
    settings.limits.most.columns = MOST_COLUMNS;
    let mut host = Host::new(&settings, 7, Time::ZERO, Wall::EPOCH);
    // The usual start reports a terminal one column wider than this frame can draw.
    start(&mut host, None);
    assert_eq!(host.state.as_ref().unwrap().columns(), MOST_COLUMNS);
    for (columns, expected) in [(NARROWER_COLUMNS, NARROWER_COLUMNS), (temper_client_tui::HALVES, MOST_COLUMNS)] {
        host.report(Report::Resize(Size { columns, rows: 24 }));
        assert_eq!(host.state.as_ref().unwrap().columns(), expected);
        assert_eq!(host.frame().size().columns, expected);
    }
}

#[test]
fn the_shipped_limits_are_valid() {
    let limits = limits::tui();
    assert!(limits::valid(&limits));
    let _ = Host::new(&Settings { limits: limits.clone(), download_directory: false }, 7, Time::ZERO, Wall::EPOCH);
    let mut too_small = limits;
    too_small.view.nodes = 0;
    assert!(!limits::valid(&too_small));
}

#[test]
fn the_run_is_made_from_the_shipped_limits() {
    use skein_ui_screen_terminal::{Depth, Terminal};
    let limits = limits::tui();
    assert!(limits::valid(&limits));
    let settings = limits::terminal(&limits, Depth::Indexed, true);
    assert_eq!(settings.interval, limits.interval);
    assert_eq!(settings.depth, Depth::Indexed);
    assert_eq!(settings.most, limits.most);
    assert_eq!(settings.paste, limits.native.client.client.domain.long_text);
    assert_eq!(settings.paste, 131_072);
    assert!(Terminal::operations(&settings).is_some());
    let mut too_large = limits;
    too_large.most = Size { rows: u16::MAX, columns: u16::MAX };
    assert!(!limits::valid(&too_large));
}

fn ask(duties: &Duties) -> skein_lib::Token {
    let exchanges = duties
        .asked
        .iter()
        .filter_map(|request| {
            if let Request::Exchange { exchange, message: Message::ApprovalAsk(_), credential: None } = request {
                Some(*exchange)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(exchanges.len(), 1, "one approval ask");
    exchanges[0]
}

fn reply(host: &mut Host, exchange: skein_lib::Token, message: Box<[u8]>) -> Duties {
    host.report(Report::Heard(jig_client::Event::Reply { exchange, message }))
}

fn approval_bytes(code: &[u8], tail: &[u8]) -> Box<[u8]> {
    use jig_client_protocol_wire as w;
    let record = w::ApprovalAskAnswer::Asked(w::ApprovalAsked {
        secret: Secret::new(Box::new([7; 32])),
        code: *b"WDJBMJHT",
        expires: 600_000_000_000,
    });
    let mut writer = skein_lib::Writer::new(
        usize::try_from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            .expect("test length"),
    );
    record.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("test record");
    let mut bytes = writer.finish().into_vec();
    let offset = bytes.windows(8).position(|part| part == b"WDJBMJHT").expect("code");
    bytes.splice(offset..offset + 8, code.iter().copied().filter(|byte| *byte != b'-'));
    bytes.extend_from_slice(tail);
    bytes.into_boxed_slice()
}

#[test]
fn approval_is_asked_once_per_opening() {
    for held in [false, true] {
        let mut host = host();
        let duties = start(&mut host, held.then(|| Secret::new(Box::new([7; 40]))));
        let exchange = if held {
            assert!(
                !duties
                    .asked
                    .iter()
                    .any(|request| matches!(request, Request::Exchange { message: Message::ApprovalAsk(_), .. }))
            );
            let duties =
                host.report(Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::SignedOut }));
            ask(&duties)
        } else {
            ask(&duties)
        };
        assert_eq!(host.report(Report::Resize(Size { columns: 80, rows: 24 })).asked.len(), 0);
        host.frame();
        assert!(host.report(Report::Key(Key::Enter)).asked.is_empty(), "no second ask while asking");
        reply(&mut host, exchange, approval_bytes(b"WDJBMJHT", b""));
        host.tell(temper_client_tui::Told::Link { link: jig_client::Link::Live, at: host.env.wall });
        // A fresh screen replaces an ask the root still holds from the earlier opening.
        let duties =
            host.report(Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::SignedOut }));
        let exchange = ask(&duties);
        assert!(host.report(Report::Key(Key::Control(b'c'))).close);
        assert!(reply(&mut host, exchange, approval_bytes(b"BCDFGHJK", b"")).open.is_none());
        assert_eq!(host.report(Report::Due).asked.len(), 0);
    }
}

#[test]
fn approval_addresses_use_only_the_tuis_authority_and_a_valid_code() {
    let mut hosts = Hosts::new();
    for (address, code, tail, opens) in [
        ("127.0.0.1:8367", "WDJB-MJHT", "", true),
        ("127.0.0.1:9000", "WDJB-MJHT", "", true),
        ("127.0.0.1:8367", "wdjb-mjht", "", false),
        ("127.0.0.1:8367", "WDJB-MJH0", "", false),
        ("127.0.0.1:8367", "WDJB-MJHT&next=http://x", "", false),
        ("127.0.0.1:8367", "WDJB-MJHT", "http://evil.example/", false),
    ] {
        let host = hosts.next();
        let duties = host.report(Report::Start(Start {
            working: Box::default(),
            set_up: false,
            box_log: Box::default(),
            site: Box::default(),
            front: false,
            size: Size { columns: 80, rows: 24 },
            scheme: Some(Scheme::Dark),
            background: None,
            plain: false,
            version: Box::default(),
            boxed: false,
            address: temper_client_tui::Origin::Http(address.parse().expect("fixture socket")),
            local: false,
            note: None,
            project: None,
            kept: Vec::new(),
            credential: None,
        }));
        let exchange = ask(&duties);
        let duties = reply(host, exchange, approval_bytes(code.as_bytes(), tail.as_bytes()));
        let expected =
            opens.then(|| format!("http://{address}/terminal?code=WDJB-MJHT").into_bytes().into_boxed_slice());
        assert_eq!(duties.open, expected, "{address} {code} {tail}");
        let repeated = host.report(Report::Resize(Size { columns: 80, rows: 24 }));
        assert!(repeated.open.is_none());
        assert!(repeated.asked.is_empty(), "no ask until Enter or a new opening");
    }
}

#[test]
fn approval_enter_replaces_only_an_ended_or_pasted_take() {
    use jig_client_protocol_wire as w;
    let mut hosts = Hosts::new();
    for answer in [
        w::ApprovalSignInAnswer::Refused,
        w::ApprovalSignInAnswer::Expired,
        w::ApprovalSignInAnswer::Used,
        w::ApprovalSignInAnswer::Unknown,
        w::ApprovalSignInAnswer::Full(w::ApprovalFull { sign_ins: 2, earliest: 400, until: 300 }),
        w::ApprovalSignInAnswer::Waiting,
    ] {
        let waiting = answer == w::ApprovalSignInAnswer::Waiting;
        let host = hosts.next();
        let exchange = ask(&start(host, None));
        let duties = reply(host, exchange, approval_bytes(b"WDJBMJHT", b""));
        let take = duties
            .asked
            .iter()
            .find_map(|request| {
                if let Request::Exchange { exchange, message: Message::SignInApproval(_), .. } = request {
                    Some(*exchange)
                } else {
                    None
                }
            })
            .expect("approval take");
        let mut writer = skein_lib::Writer::new(
            usize::try_from(answer.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
                .expect("test length"),
        );
        answer.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("take answer");
        reply(host, take, writer.finish());
        host.frame();
        let duties = host.report(Report::Key(Key::Enter));
        if waiting {
            assert_eq!(duties.asked.len(), 0);
            assert_eq!(
                host.state().signing(),
                &temper_client_tui::Signing::Refused(temper_client_tui::Refusal::NotALink)
            );
            for key in link("127.0.0.1:8367") {
                host.report(Report::Key(key));
            }
            assert!(host.state().pasted());
            ask(&host.report(Report::Key(Key::Enter)));
        } else {
            let exchange = ask(&duties);
            let duties = reply(host, exchange, approval_bytes(b"BCDFGHJK", b""));
            assert_eq!(duties.open.as_deref(), Some(b"http://127.0.0.1:8367/terminal?code=BCDF-GHJK".as_slice()));
            assert!(!host.state().pasted());
        }
    }
    for answer in [
        Some(w::ApprovalAskAnswer::Refused),
        Some(w::ApprovalAskAnswer::NotReady),
        Some(w::ApprovalAskAnswer::Busy),
        None,
    ] {
        let host = hosts.next();
        let exchange = ask(&start(host, None));
        if let Some(answer) = answer {
            let mut writer = skein_lib::Writer::new(
                usize::try_from(answer.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
                    .expect("length"),
            );
            answer.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("answer");
            reply(host, exchange, writer.finish());
        } else {
            host.report(Report::Heard(jig_client::Event::Lost { exchange }));
        }
        host.frame();
        ask(&host.report(Report::Key(Key::Enter)));
    }
}

#[test]
fn approval_deadline_includes_the_views_tick() {
    use jig_client_protocol_wire as w;
    let mut host = host();
    let exchange = ask(&start(&mut host, None));
    let duties = reply(&mut host, exchange, approval_bytes(b"WDJBMJHT", b""));
    let take = duties
        .asked
        .iter()
        .find_map(|request| {
            if let Request::Exchange { exchange, message: Message::SignInApproval(_), .. } = request {
                Some(*exchange)
            } else {
                None
            }
        })
        .expect("take");
    host.clocks(Time::from_nanos(11), Wall::from_nanos(59_999_999_999));
    let answer = w::ApprovalSignInAnswer::Waiting;
    let mut writer = skein_lib::Writer::new(
        usize::try_from(answer.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).expect("length"),
    );
    answer.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("answer");
    reply(&mut host, take, writer.finish());
    let tick = host.view.tick().expect("expiry tick");
    let delta = tick.as_nanos().saturating_sub(host.env.wall.as_nanos());
    let expected = host.env.now.saturating_add(skein_lib::Duration::from_nanos(delta));
    assert!(expected < temper_client_domain::next_deadline(&host.root).expect("take deadline"));
    assert_eq!(host.deadline(), Some(expected));
}

#[test]
fn approval_opened_reports_reach_the_tui() {
    let mut host = host();
    let exchange = ask(&start(&mut host, None));
    reply(&mut host, exchange, approval_bytes(b"WDJBMJHT", b""));
    assert_eq!(host.state().browser(), Some(temper_client_tui::Browser::Opening));
    for opened in [false, true] {
        empty(&host.report(Report::Opened { opened }));
        assert_eq!(
            host.state().browser(),
            Some(if opened { temper_client_tui::Browser::Opened } else { temper_client_tui::Browser::None })
        );
    }
    let page = b"http://127.0.0.1:8367/Project".as_slice();
    let other = b"http://127.0.0.1:8367/chats/9".as_slice();
    for (approval, pages, results) in [
        (false, vec![page], vec![(false, Some(page))]),
        (false, vec![page], vec![(true, None)]),
        (false, vec![page, other], vec![(false, Some(page)), (false, Some(other))]),
        (true, vec![page], vec![(false, None), (false, Some(page))]),
    ] {
        let mut host = if approval {
            let mut host = self::host();
            let exchange = ask(&start(&mut host, None));
            reply(&mut host, exchange, approval_bytes(b"WDJBMJHT", b""));
            host
        } else {
            signed_host(true).0
        };
        for address in pages {
            let duties = give(&mut host, Event::Open { address: address.into() });
            assert_eq!(duties.open.as_deref(), Some(address));
        }
        for (opened, note) in results {
            host.report(Report::Opened { opened });
            assert_eq!(host.state().not_opened(), note, "approval={approval}, opened={opened}");
        }
    }
}

#[test]
fn the_opener_gets_one_argument_and_no_terminal_descriptors() {
    use crate::opener::{self, Opener};
    use skein_io::kernel::{Fd, Pipe, Way};
    for (program, address, env) in [
        ("/usr/bin/xdg-open", "http://127.0.0.1:8367/terminal?code=WDJB-MJHT", vec!["DISPLAY=:1", "PATH=/usr/bin"]),
        ("/usr/bin/open", "http://127.0.0.1:9000/terminal?code=BCDF-GHJK", vec!["HOME=/person"]),
        ("/usr/bin/xdg-open", "http://127.0.0.1:8367/Project", vec!["DISPLAY=:1"]),
    ] {
        let opener = Opener {
            program: program.as_bytes().into(),
            env: env.iter().map(|value| Box::from(value.as_bytes())).collect(),
        };
        let root = Fd::new(91);
        let spawn = opener::spawn(&opener, address.as_bytes(), root);
        assert_eq!(spawn.program, opener.program);
        assert_eq!(spawn.args.as_ref(), &[Box::<[u8]>::from(address.as_bytes())]);
        assert_eq!(spawn.env, opener.env);
        assert_eq!(spawn.root, root);
        assert_eq!(spawn.dir.as_ref(), b".");
        assert_eq!(
            spawn.pipes.as_ref(),
            &[
                Pipe { child: 0, way: Way::Null, parent: None },
                Pipe { child: 1, way: Way::Null, parent: None },
                Pipe { child: 2, way: Way::Null, parent: None },
            ]
        );
    }
}

// The answer's expiry is five minutes; the host's slack is one minute.
const UNTIL: u64 = 300_000_000_000;
const SECOND: u64 = 1_000_000_000;
const LOCAL_SECRET: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
const FRESH_SECRET: &str = "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE";

pub(crate) fn sign_in_bytes(answer: &w::SignInAnswer) -> Box<[u8]> {
    let mut writer = skein_lib::Writer::new(
        usize::try_from(answer.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            .expect("answer length"),
    );
    answer.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("answer fits");
    writer.finish()
}

pub(crate) fn signed_in_answer() -> w::SignInAnswer {
    w::SignInAnswer::SignedIn(w::SignedIn { token: Some(Secret::new(Box::new([7; 40]))), party: 7, expires: UNTIL })
}

fn local_link(address: &str, secret: &str) -> Secret {
    Secret::new(format!("http://{address}/sign-in?secret={secret}").into_bytes().into())
}

fn route_link(address: &str, secret: &str) -> Secret {
    Secret::new(format!("http://{address}/jig/v1/sign-in/link?secret={secret}").into_bytes().into())
}

enum LocalAct {
    Found(Option<Secret>),
    Answer(w::SignInAnswer),
    Lost,
    Due(u64),
    End(u64),
    Paste,
    Approve,
    Connect,
}
#[derive(Clone, Copy)]
enum LocalWant {
    Read,
    Ask,
    Send,
    SendHeld,
    Connecting,
    Wait,
    Keep,
    Pasted,
    Taking,
    Until,
    Ended,
    Quiet,
}
struct LocalRow {
    front: bool,
    name: &'static str,
    local: bool,
    note: Option<Note>,
    held: bool,
    first: LocalWant,
    steps: Vec<(LocalAct, LocalWant)>,
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table holds the engine-link outcomes and sign-out judgements")]
fn the_engines_link_signs_in_and_falls_back() {
    use LocalAct::{Answer, Approve, Connect, Due, End, Found, Lost, Paste};
    use LocalWant::{Ask, Connecting, Ended, Keep, Pasted, Quiet, Read, Send, SendHeld, Taking, Until, Wait};
    let found = || Found(Some(route_link("127.0.0.1:8367", LOCAL_SECRET)));
    let fresh = || Found(Some(route_link("127.0.0.1:8367", FRESH_SECRET)));
    let row = |name, steps| LocalRow { front: false, name, local: true, note: None, held: false, first: Read, steps };
    let mut rows = vec![
        row("fresh", vec![]),
        LocalRow { front: false, name: "disabled", local: false, note: None, held: false, first: Ask, steps: vec![] },
        LocalRow {
            front: false,
            name: "signed out note",
            local: true,
            note: Some(Note::SignedOut),
            held: false,
            first: Ask,
            steps: vec![],
        },
        row("no file", vec![(Found(None), Ask)]),
        row("garbage", vec![(Found(Some(Secret::new(b"garbage".as_slice().into()))), Ask)]),
        row("other address", vec![(Found(Some(route_link("127.0.0.1:9000", LOCAL_SECRET))), Ask)]),
        row("signed in", vec![(found(), Send), (Answer(signed_in_answer()), Keep), (Connect, Until)]),
        row(
            "page signed in",
            vec![
                (Found(Some(local_link("127.0.0.1:8367", LOCAL_SECRET))), Send),
                (Answer(signed_in_answer()), Keep),
                (Connect, Until),
            ],
        ),
        row(
            "used then same then fresh",
            vec![
                (found(), Send),
                (Answer(w::SignInAnswer::LinkUsed), Wait),
                (Due(SECOND - 1), Quiet),
                (Due(SECOND), Read),
                (found(), Wait),
                (Due(2 * SECOND), Read),
                (fresh(), Send),
                (Answer(signed_in_answer()), Keep),
                (Connect, Until),
            ],
        ),
        row(
            "resend after fallback",
            vec![
                (found(), Send),
                (Answer(w::SignInAnswer::NotReady), Ask),
                (Due(SECOND), Send),
                (Answer(signed_in_answer()), Keep),
                (Connect, Until),
            ],
        ),
        row(
            "three used",
            vec![
                (found(), Send),
                (Answer(w::SignInAnswer::LinkUsed), Wait),
                (Due(SECOND), Read),
                (fresh(), Send),
                (Answer(w::SignInAnswer::LinkUsed), Wait),
                (Due(2 * SECOND), Read),
                (found(), Send),
                (Answer(w::SignInAnswer::LinkUsed), Ask),
            ],
        ),
        row(
            "same reads spent",
            vec![
                (found(), Send),
                (Answer(w::SignInAnswer::LinkExpired), Wait),
                (Due(SECOND), Read),
                (found(), Wait),
                (Due(2 * SECOND), Read),
                (found(), Ask),
            ],
        ),
    ];
    for (name, answer) in [
        ("unknown", w::SignInAnswer::LinkUnknown),
        ("refused", w::SignInAnswer::Refused),
        ("not ready", w::SignInAnswer::NotReady),
        ("busy", w::SignInAnswer::Busy),
        ("full", w::SignInAnswer::Full(w::SignInsFull { sign_ins: 2, earliest: 400, link_until: 300 })),
    ] {
        rows.push(row(name, vec![(found(), Send), (Answer(answer), Ask)]));
    }
    rows.push(row("lost", vec![(found(), Send), (Lost, Ask)]));
    for (name, answer) in [("front not ready", w::SignInAnswer::NotReady), ("front busy", w::SignInAnswer::Busy)] {
        rows.push(LocalRow {
            front: true,
            name,
            local: true,
            note: None,
            held: false,
            first: Read,
            steps: vec![
                (found(), Send),
                (Answer(answer), Connecting),
                (Due(SECOND), Send),
                (Answer(signed_in_answer()), Keep),
                (Connect, Until),
            ],
        });
    }
    for (name, wall, want) in [
        ("before slack", 239_999_999_999, Ended),
        ("at slack", 240_000_000_000, Read),
        ("at expiry", UNTIL, Read),
        ("after expiry", UNTIL + 1, Read),
    ] {
        rows.push(LocalRow {
            front: false,
            name,
            local: true,
            note: Some(Note::Until(Wall::from_nanos(UNTIL))),
            held: true,
            first: Quiet,
            steps: vec![(End(wall), want), (Due(SECOND), Quiet)],
        });
    }
    for (name, wall, want) in
        [("signed in then ended", 239_999_999_999, Ended), ("signed in then expired", 240_000_000_000, Read)]
    {
        rows.push(row(
            name,
            vec![
                (found(), Send),
                (Answer(signed_in_answer()), Keep),
                (Connect, Until),
                (End(wall), want),
                (Due(SECOND), Quiet),
            ],
        ));
    }
    rows.push(LocalRow {
        front: false,
        name: "no held note",
        local: true,
        note: None,
        held: true,
        first: Quiet,
        steps: vec![(End(UNTIL), Read)],
    });
    rows.push(LocalRow {
        front: false,
        name: "held signed out",
        local: true,
        note: Some(Note::SignedOut),
        held: true,
        first: Quiet,
        steps: vec![(End(UNTIL), Ask)],
    });
    rows.push(LocalRow {
        front: false,
        name: "paste after sign out",
        local: true,
        note: Some(Note::SignedOut),
        held: false,
        first: Ask,
        steps: vec![(Paste, Pasted), (Answer(signed_in_answer()), Keep), (Connect, Until)],
    });
    rows.push(LocalRow {
        front: false,
        name: "approval after sign out",
        local: true,
        note: Some(Note::SignedOut),
        held: false,
        first: Ask,
        steps: vec![(Approve, Taking), (Answer(signed_in_answer()), Keep), (Connect, Until), (Due(SECOND), Quiet)],
    });
    rows.push(LocalRow {
        front: false,
        name: "same expiry already noted",
        local: true,
        note: Some(Note::Until(Wall::from_nanos(UNTIL))),
        held: false,
        first: Read,
        steps: vec![(found(), Send), (Answer(signed_in_answer()), Keep), (Connect, Quiet)],
    });
    rows.push(LocalRow {
        front: false,
        name: "held has no expiry",
        local: true,
        note: None,
        held: true,
        first: Quiet,
        steps: vec![(Connect, Quiet)],
    });
    rows.extend([
        LocalRow {
            front: true,
            name: "front fresh",
            local: true,
            note: None,
            held: false,
            first: Read,
            steps: vec![(found(), Send), (Answer(signed_in_answer()), Keep)],
        },
        LocalRow {
            front: true,
            name: "front held",
            local: true,
            note: None,
            held: true,
            first: Read,
            steps: vec![
                (found(), SendHeld),
                (Answer(w::SignInAnswer::SignedIn(w::SignedIn { token: None, party: 7, expires: UNTIL })), Quiet),
            ],
        },
        LocalRow {
            front: true,
            name: "front held reread",
            local: true,
            note: None,
            held: true,
            first: Read,
            steps: vec![
                (found(), SendHeld),
                (Answer(w::SignInAnswer::LinkUsed), Wait),
                (Due(SECOND), Read),
                (fresh(), SendHeld),
            ],
        },
        LocalRow {
            front: true,
            name: "front held then expiry",
            local: true,
            note: None,
            held: true,
            first: Read,
            steps: vec![
                (found(), SendHeld),
                (Answer(w::SignInAnswer::SignedIn(w::SignedIn { token: None, party: 7, expires: UNTIL })), Quiet),
                (Connect, Until),
                (End(UNTIL), Read),
                (fresh(), Send),
            ],
        },
        LocalRow {
            front: true,
            name: "front signed-out note",
            local: true,
            note: Some(Note::SignedOut),
            held: false,
            first: Read,
            steps: vec![],
        },
    ]);
    let mut failures = Vec::new();
    let settings = settings();
    for row in rows {
        local_row(&settings, row, &mut failures);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn start_local(host: &mut Host, front: bool, local: bool, credential: Option<Secret>, note: Option<Note>) -> Duties {
    host.report(Report::Start(Start {
        working: Box::default(),
        set_up: false,
        box_log: Box::default(),
        site: Box::default(),
        front,
        size: Size { columns: 80, rows: 24 },
        scheme: Some(Scheme::Dark),
        background: None,
        plain: false,
        version: Box::default(),
        boxed: false,
        address: temper_client_tui::Origin::Http("127.0.0.1:8367".parse().expect("fixture socket")),
        local,
        kept: Vec::new(),
        credential,
        note,
        project: None,
    }))
}

fn local_row(settings: &Settings, row: LocalRow, failures: &mut Vec<String>) {
    let mut host = Host::new(settings, 7, Time::ZERO, Wall::EPOCH);
    let duties =
        start_local(&mut host, row.front, row.local, row.held.then(|| Secret::new(Box::new([7; 40]))), row.note);
    if host.state().front() != row.front {
        failures.push(format!("{}: front state", row.name));
    }
    local_check(&mut host, &duties, row.first, row.name, failures);
    let mut exchange = local_exchange(&duties);
    for (act, want) in row.steps {
        let duties = match act {
            LocalAct::Found(link) => host.report(Report::Local { link }),
            LocalAct::Answer(answer) => reply(&mut host, exchange, sign_in_bytes(&answer)),
            LocalAct::Lost => host.report(Report::Heard(jig_client::Event::Lost { exchange })),
            LocalAct::Due(now) => {
                host.clocks(Time::from_nanos(now), Wall::from_nanos(now));
                host.report(Report::Due)
            }
            LocalAct::End(wall) => {
                host.clocks(Time::ZERO, Wall::from_nanos(wall));
                host.report(Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::SignedOut }))
            }
            LocalAct::Approve => reply(&mut host, exchange, approval_bytes(b"WDJBMJHT", b"")),
            LocalAct::Paste => {
                host.frame();
                host.report(Report::Key(Key::Paste(route_link("127.0.0.1:8367", LOCAL_SECRET).into_exposed())));
                host.report(Report::Key(Key::Enter))
            }
            LocalAct::Connect => connect(&mut host),
        };
        local_check(&mut host, &duties, want, row.name, failures);
        if duties.asked.iter().any(|request| {
            matches!(
                request,
                Request::Exchange {
                    message: Message::SignInLink(_) | Message::SignInApproval(_) | Message::ApprovalAsk(_),
                    ..
                }
            )
        }) {
            exchange = local_exchange(&duties);
        }
    }
}
fn local_exchange(duties: &Duties) -> skein_lib::Token {
    duties
        .asked
        .iter()
        .find_map(|request| {
            if let Request::Exchange {
                exchange,
                message: Message::SignInLink(_) | Message::SignInApproval(_) | Message::ApprovalAsk(_),
                ..
            } = request
            {
                Some(*exchange)
            } else {
                None
            }
        })
        .unwrap_or(skein_lib::Token::new(u64::MAX))
}
fn local_check(host: &mut Host, duties: &Duties, want: LocalWant, name: &str, failures: &mut Vec<String>) {
    let asks = duties
        .asked
        .iter()
        .filter(|request| matches!(request, Request::Exchange { message: Message::ApprovalAsk(_), .. }))
        .count();
    let sends = duties
        .asked
        .iter()
        .filter(|request| {
            matches!(request, Request::Exchange { message: Message::SignInLink(_), credential, .. }
                if if matches!(want, LocalWant::SendHeld) {
                    credential.as_ref().is_some_and(|held| held.expose() == [7; 40])
                } else { credential.is_none() })
        })
        .count();
    let (read, ask, send, note, keep) = match want {
        LocalWant::Read => (true, 0, 0, None, None),
        LocalWant::Ask => (false, 1, 0, None, None),
        LocalWant::Send | LocalWant::SendHeld | LocalWant::Pasted => (false, 0, 1, None, None),
        LocalWant::Connecting | LocalWant::Wait | LocalWant::Quiet | LocalWant::Taking => (false, 0, 0, None, None),
        LocalWant::Keep => (false, 0, 0, None, Some(Some(Secret::new(Box::new([7; 40]))))),
        LocalWant::Until => (false, 0, 0, Some(Note::Until(Wall::from_nanos(UNTIL))), None),
        LocalWant::Ended => (false, 1, 0, Some(Note::SignedOut), Some(None)),
    };
    if (duties.local, asks, sends, duties.note) != (read, ask, send, note) {
        failures.push(format!(
            "{name}: local/approval/sign-in/note expected {read}/{ask}/{send}/{note:?}, got {}/{asks}/{sends}/{:?}",
            duties.local, duties.note
        ));
    }
    if matches!(want, LocalWant::Taking)
        && !duties.asked.iter().any(|request| {
            matches!(request, Request::Exchange { message: Message::SignInApproval(_), credential: None, .. })
        })
    {
        failures.push(format!("{name}: approval take absent"));
    }
    if (keep.is_some() || matches!(want, LocalWant::Quiet | LocalWant::SendHeld)) && duties.keep != keep {
        failures.push(format!("{name}: credential duty"));
    }
    if matches!(want, LocalWant::Read | LocalWant::Wait | LocalWant::Connecting)
        && host.state().local() != Local::Signing
    {
        failures.push(format!("{name}: local signing screen"));
    }
    let frame = host.frame();
    let print = frame.print();
    let print = core::str::from_utf8(&print).expect("UTF-8 print");
    let text = String::from_utf8(frame.text().into_vec()).expect("UTF-8 frame");
    if matches!(want, LocalWant::Connecting) && !text.contains("Connecting") {
        failures.push(format!("{name}: connecting text"));
    }
    if matches!(want, LocalWant::Read) && !host.state().front() && !text.contains("Connecting to 127.0.0.1:8367") {
        failures.push(format!("{name}: connecting text"));
    }
    if matches!(want, LocalWant::Wait)
        && host.deadline() != Some(host.env.now.saturating_add(skein_lib::Duration::from_secs(1)))
    {
        failures.push(format!("{name}: one-second reread deadline"));
    }
    if !matches!(want, LocalWant::Pasted) && (text.contains("Signing in…") || text.contains("This link was refused"))
    {
        failures.push(format!("{name}: file's sign-in or refusal drawn"));
    }
    if !matches!(want, LocalWant::Pasted) && host.state().signing() != &temper_client_tui::Signing::Idle {
        failures.push(format!("{name}: file's exchange told the paste UI"));
    }
    for secret in [LOCAL_SECRET, FRESH_SECRET] {
        if text.contains(secret) || print.contains(secret) {
            failures.push(format!("{name}: file's secret drawn"));
        }
    }
}

pub(crate) fn stream_bytes(event: &w::StreamEvent) -> Box<[u8]> {
    let mut writer = skein_lib::Writer::new(
        usize::try_from(event.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            .expect("stream size"),
    );
    event.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("stream fits");
    writer.finish()
}
pub(crate) fn hello_bytes() -> Box<[u8]> {
    hello_for_owners(limits::tui().native.client.client.domain.owners, records::frame_record())
}
pub(crate) fn me_bytes(_duties: &Duties) -> Box<[u8]> {
    let watch = 0;
    let text = |bytes: &[u8]| w::DocumentText { bytes: bytes.into(), cut: false };
    let me = w::Me {
        charters: List::with_capacity(0),
        party: w::MeParty { number: 7, kind: w::PartyKind::Person, login: text(b"owner"), name: text(b"Owner") },
        projects: Box::new([]),
        needs: w::Needs { questions: 0, proposals: 0, escalations: 0, person_tasks: 0, words: 0 },
        needs_total: 0,
        updates: w::Count { value: 0, limited: false },
        results_seen: 0,
        cut: false,
        retention: Duration::from_secs(1000),
        deployment_role: None,
        providers: Box::new([]),
        providers_cut: false,
        key_bytes: 256,
        redirect_bytes: 256,
        words_bytes: 8192,
        sign_in_expires: 86_400_000_000_000,
        budgets: jig_client_protocol_wire::Budgets::On,
    };
    let value = w::DeliveryValue::Me(me);
    let mut writer = Writer::new(
        usize::try_from(value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).expect("Me size"),
    );
    value.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("Me fits");
    let document =
        w::Owned { owner: w::Owner::Jig, version: jig_client_protocol_wire::VERSION, record: writer.finish() };
    let delivery = w::StreamEvent::Delivery(w::Delivery { watch, document, digest: [0; 32] });
    stream_bytes(&delivery)
}
fn connect(host: &mut Host) -> Duties {
    if host.root.client().link().credential.is_none() {
        return host.report(Report::Due);
    }
    host.report(Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::Record(hello_bytes()) }))
}

fn pieces(items: &[Box<[u8]>]) -> Box<[u8]> {
    let size = items.iter().map(|item| item.len() + 4).sum();
    let mut writer = Writer::new(size);
    for item in items {
        skein_codec::piece::write(&mut writer, item).expect("fixture piece");
    }
    writer.finish()
}

pub(crate) fn launchpad_me(projects: bool) -> w::Me {
    launchpad_me_with(if projects { &[3, 5] } else { &[] })
}

pub(crate) fn launchpad_me_with(numbers: &[u32]) -> w::Me {
    launchpad_me_with_goal_template(numbers, false)
}

fn launchpad_me_with_goal_template(numbers: &[u32], goals: bool) -> w::Me {
    let mut me = records::frame_record();
    me.retention = Duration::from_secs(1000);
    if !numbers.is_empty() {
        let template = w::Template {
            cadence: None,
            name: None,
            number: 5,
            shown: records::wire_text(b"Ask temper"),
            executor: w::TemplateExecutor::Charter(w::TemplateCharter { value: 5 }),
            contract: w::TaskContractDocument::Report(w::TaskContractDocumentReport { words: 32 }),
            shallower: 1,
            budget: w::TemplateBudget::AsAllowed(w::TemplateAsAllowed { cap: None }),
            deadline: w::TemplateDeadline::None,
            tracked: None,
            flags: w::TaskFlags {
                ended_by: w::EndedBy::Result,
                conversation: true,
                listed: true,
                retention: w::Retention::Kept,
            },
            label: 7,
            grace: None,
            llm: None,
            resources: List::with_capacity(0),
        };
        let mut writer = Writer::new(
            usize::try_from(template.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
                .expect("template size"),
        );
        template.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("template fits");
        let asking = writer.finish();
        let mut chat = template;
        chat.number = jig_client::shapes::CHAT;
        chat.shown = records::wire_text(b"Chat");
        chat.label = 8;
        let chat = chat;
        let mut writer = Writer::new(
            usize::try_from(chat.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
                .expect("chat template size"),
        );
        chat.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("chat template fits");
        let chat_bytes = writer.finish();
        let templates = if goals {
            let mut goal = chat;
            goal.number = jig_client::shapes::GOAL;
            goal.label = 9;
            let mut writer = Writer::new(goal.measure(&w::CEILINGS).unwrap().try_into().unwrap());
            goal.write(&w::CEILINGS, &mut writer).expect("goal template fits");
            pieces(&[asking, chat_bytes, writer.finish()])
        } else {
            pieces(&[asking, chat_bytes])
        };
        let mut charters = List::with_capacity(1);
        charters.push(5).expect("one charter");
        let creating = w::CreatingBounds {
            within: w::BoundsCreate {
                authority: records::wire_owner_authority_document(),
                pool_left: 100,
                charters,
                procedures: List::with_capacity(0),
                latest: None,
                budget: 100,
                maximum_budget: 100,
                maximum_deadline: None,
            },
            beyond: w::Beyond::Refused(w::BeyondRefused { value: w::Refusal::NotOffered }),
        };
        let mut projects = Vec::new();
        for &project in numbers {
            let project = w::MeProject {
                left_out: 0,
                members: 0,
                project,
                name: records::wire_text(b"Project"),
                role: w::HeldRole::Owner,
                pool: None,
                templates: templates.clone(),
                creating: Some(creating.clone()),
                models: List::with_capacity(0),
                defaults: List::with_capacity(0),
                public: None,
            };
            projects.push(project_bytes(&project));
        }
        me.projects = pieces(&projects);
    }
    me
}

fn project_bytes(project: &w::MeProject) -> Box<[u8]> {
    let mut writer = Writer::new(
        usize::try_from(project.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            .expect("project size"),
    );
    project.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("project fits");
    writer.finish()
}

pub(crate) fn watch(duties: &Duties, subject: &w::Subject) -> u64 {
    maybe_watch(duties, subject).unwrap_or_else(|| panic!("requested watch {subject:?}: {:?}", duties.asked))
}
fn openings(message: &Message) -> Vec<w::Open> {
    match message {
        Message::Watch(bytes) => vec![w::Open::decode(&w::CEILINGS, &mut Reader::new(bytes)).expect("watch")],
        Message::Batch(bytes) => w::Batch::decode(&w::CEILINGS, &mut Reader::new(bytes))
            .expect("batch")
            .members
            .into_boxed()
            .into_vec()
            .into_iter()
            .filter_map(|member| match member {
                w::Member::Open(open) => Some(open),
                w::Member::Read(_) | w::Member::Close(_) => None,
            })
            .collect(),
        Message::LinkAsk(_)
        | Message::Authorize(_)
        | Message::ApprovalAsk(_)
        | Message::ApprovalRead(_)
        | Message::ApprovalDecide(_)
        | Message::SignInApproval(_)
        | Message::Request(_)
        | Message::Read(_)
        | Message::Unwatch(_)
        | Message::StreamGone(_)
        | Message::SignInLink(_)
        | Message::SignInService
        | Message::SignOut => vec![],
    }
}
fn all_openings(duties: &Duties) -> Vec<w::Open> {
    duties
        .asked
        .iter()
        .flat_map(|request| if let Request::Exchange { message, .. } = request { openings(message) } else { vec![] })
        .collect()
}
fn maybe_watch(duties: &Duties, subject: &w::Subject) -> Option<u64> {
    if *subject == w::Subject::Me {
        return Some(0);
    }
    duties.asked.iter().rev().find_map(|request| {
        let Request::Exchange { message, .. } = request else { return None };
        openings(message).into_iter().rev().find_map(|open| {
            if open.subject.owner == w::Owner::Jig
                && w::Subject::decode(&w::CEILINGS, &mut Reader::new(open.subject.record.as_ref())).expect("subject")
                    == *subject
            {
                Some(open.watch)
            } else {
                None
            }
        })
    })
}

fn delivery(host: &mut Host, watch: u64, value: &w::DeliveryValue) -> Duties {
    host.report(delivery_report(watch, value))
}

pub(crate) fn delivery_report(watch: u64, value: &w::DeliveryValue) -> Report {
    delivery_with_digest(watch, value, [0; 32])
}

fn delivery_with_digest(watch: u64, value: &w::DeliveryValue, digest: [u8; 32]) -> Report {
    let mut writer = Writer::new(
        usize::try_from(value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            .expect("delivery size"),
    );
    value.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("delivery fits");
    let document =
        w::Owned { owner: w::Owner::Jig, version: jig_client_protocol_wire::VERSION, record: writer.finish() };
    let event = w::StreamEvent::Delivery(w::Delivery { watch, document, digest });
    Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::Record(stream_bytes(&event)) })
}

fn signed_host(projects: bool) -> (Host, u64, Duties) {
    signed_host_look(projects, None, false)
}

fn signed_host_look(projects: bool, background: Option<Rgb>, boxed: bool) -> (Host, u64, Duties) {
    signed_host_at(projects, background, boxed, Wall::EPOCH)
}

fn signed_host_at(projects: bool, background: Option<Rgb>, boxed: bool, wall: Wall) -> (Host, u64, Duties) {
    signed_host_with(launchpad_me(projects), background, boxed, wall, None)
}

fn signed_host_with(
    me: w::Me,
    background: Option<Rgb>,
    boxed: bool,
    wall: Wall,
    project: Option<u32>,
) -> (Host, u64, Duties) {
    let (mut host, duties) = signed_host_pending(me, background, boxed, wall, project);
    let duties = admit(&mut host, duties);
    let me = watch(&duties, &w::Subject::Me);
    (host, me, duties)
}

fn signed_host_pending(
    me: w::Me,
    background: Option<Rgb>,
    boxed: bool,
    wall: Wall,
    project: Option<u32>,
) -> (Host, Duties) {
    // These fixtures exercise the TUI, not the native shell's capacity checks.
    let native = temper_client_shell_terminal::limits::native();
    let view = temper_client_tui::limits(&native.client, &skein_ui::Limits::EMPTY, limits::LINK).unwrap();
    let limits = limits::Limits {
        native,
        view,
        most: Size { columns: 120, rows: 40 },
        paste: native.client.client.domain.long_text,
        interval: limits::INTERVAL,
    };
    let shared = temper_client_view::words::Words::english(
        temper_client_protocol_wire::FORGE,
        native.client.client.domain.text,
        temper_client_view::words::Shell::Terminal,
    )
    .unwrap();
    let words = temper_client_tui::words::Words::english(shared, &native.client).unwrap();
    let mut host =
        Host::with_checked_words(&Settings { limits, download_directory: false }, words, 7, Time::ZERO, Wall::EPOCH);
    start_at(
        &mut host,
        Some(Secret::new(Box::new([7; 40]))),
        background,
        boxed,
        crate::start::testing::origin(),
        project,
    );
    host.clocks(Time::ZERO, wall);
    let hello = hello_for_me(&host, me);
    let duties =
        host.report(Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::Record(hello) }));
    (host, duties)
}

const START_WAIT: Duration = Duration::from_secs(3);

fn started_launchpad() -> Host {
    let (mut host, _, _) = signed_host(true);
    finish_launchpad_wait(&mut host);
    host
}

// The row fixtures go Live at the epoch and only deliver the reads they exercise.
fn finish_launchpad_wait(host: &mut Host) {
    launchpad_due(host, START_WAIT);
}

fn launchpad_due(host: &mut Host, since_start: Duration) {
    let now = host.env.now.max(Time::ZERO.saturating_add(since_start));
    host.clocks(now, Wall::from_nanos(since_start.as_nanos()));
    let duties = host.report(Report::Due);
    admit(host, duties);
}

#[test]
fn the_live_hosts_due_draws_the_launchpad_sections() {
    const LIVE: Wall = Wall::from_nanos(Duration::from_secs(60).as_nanos());
    const END: Wall = Wall::from_nanos(LIVE.as_nanos() + START_WAIT.as_nanos());
    let (mut host, _, _) = signed_host_at(true, None, false, LIVE);
    let reading = text(&mut host);
    assert!(reading.contains("Reading Project…"), "{reading}");
    assert_eq!(host.view.tab(), None, "{reading}");
    assert_eq!(host.view.tick(), Some(END));
    host.clocks(Time::ZERO.saturating_add(START_WAIT), END);
    host.report(Report::Due);
    let drawn = text(&mut host);
    assert!(!drawn.contains("Reading Project…"), "{drawn}");
    assert_eq!(host.view.tab(), Some(Tab::Chats), "{drawn}");
}

// Four header rows (including the blank row below), two tab rows, three box rows, and the quiet line.
const LAUNCHPAD_BANDS: u16 = 10;

#[test]
fn the_first_launchpad_frame_tells_the_tui_its_body_rows() {
    let mut host = started_launchpad();
    host.frame();
    let rows = START_SIZE.rows - LAUNCHPAD_BANDS;
    assert_eq!(host.focus.rows, rows);
    assert_eq!(host.state().body_rows(), rows);
    assert_eq!(host.laid_for, [0, rows]);
}

fn framed_launchpad() -> Host {
    let mut host = started_launchpad();
    host.frame();
    host
}

#[test]
fn resizing_lays_the_launchpad_for_its_new_body_rows() {
    const RESIZED: Size = Size { columns: 110, rows: 32 };
    let mut host = framed_launchpad();
    host.report(Report::Resize(RESIZED));
    host.frame();
    // These bands are the same height at both widths.
    let rows = RESIZED.rows - LAUNCHPAD_BANDS;
    assert_eq!(host.laid_for, [START_SIZE.rows - LAUNCHPAD_BANDS, rows]);
    assert_eq!(host.state().body_rows(), rows);
    assert_eq!(host.focus.rows, rows);
}

#[test]
fn a_wrapping_box_takes_one_row_from_the_body() {
    // The box needs two columns for its prompt and one for the caret.
    const ONE_LINE: usize = START_SIZE.columns as usize - 3;
    let mut host = started_launchpad();
    typed(&mut host, &[b'x'; ONE_LINE]);
    host.frame();
    host.report(Report::Key(Key::Char('x')));
    host.frame();
    let before = START_SIZE.rows - LAUNCHPAD_BANDS;
    assert_eq!(host.state().body_rows(), before - 1);
    assert_eq!(host.laid_for, [before, before - 1]);
}

#[test]
fn the_commands_list_takes_rows_from_the_body() {
    let mut host = framed_launchpad();
    let before = host.state().body_rows();
    host.report(Report::Key(Key::Char('/')));
    host.frame();
    assert!(host.state().body_rows() < before);
}

const NEWEST: u64 = 9;
const OLDER: u64 = 8;
const BACKGROUND: Rgb = Rgb { red: 0x19, green: 0x18, blue: 0x16 };
const BAND: Rgb = Rgb { red: 0x2d, green: 0x2c, blue: 0x2a };
const ACCENT: Rgb = Rgb { red: 0xb1, green: 0xb9, blue: 0xf9 };

fn chat_chip(task: u64, title: &[u8]) -> w::Chip {
    chat_chip_stage(task, title, w::RunStage::Idle)
}

fn chat_chip_stage(task: u64, title: &[u8], stage: w::RunStage) -> w::Chip {
    let leaves = stage == w::RunStage::Due;
    chat_chip_with_delegates(task, title, stage, leaves.then_some(0))
}

fn chat_chip_with_delegates(task: u64, title: &[u8], stage: w::RunStage, delegates: Option<u32>) -> w::Chip {
    let working = stage == w::RunStage::Due;
    let chip = records::owner_chip_record(
        w::ChipPhase::Active(w::ChipPhaseActive { value: stage }),
        if working { w::Phase::Due } else { w::Phase::Idle },
    );
    let mut reader = Reader::new(chip.rows.as_ref());
    let mut rows = Vec::new();
    while let Some(bytes) = skein_codec::piece::split(&mut reader).expect("chip piece") {
        let mut fact = w::Fact::decode(&w::CEILINGS, &mut Reader::new(&bytes)).expect("chip fact");
        if let w::Fact::Chip(row) = fact {
            let mut row = row;
            let mut fields = row.value;
            fields.task = task;
            fields.title = records::wire_text(title);
            row.value = fields;
            fact = w::Fact::Chip(row);
        } else if let Some(delegates) = delegates
            && let w::Fact::ChipDetails(row) = fact
        {
            let mut row = row;
            let mut fields = row.value;
            fields.live_delegates = delegates;
            row.value = fields;
            fact = w::Fact::ChipDetails(row);
        }
        rows.push(fact);
    }
    records::chip_from_rows(&rows)
}

fn left_off_host() -> Host {
    home_host(false)
}

#[test]
fn typing_open_opens_the_selected_launchpad_chat() {
    for size in [Size { columns: 80, rows: 24 }, Size { columns: 120, rows: 40 }] {
        for selected in [true, false] {
            let mut host = left_off_host();
            host.report(Report::Resize(size));
            host.frame();
            if selected {
                host.report(Report::Key(Key::Down));
                host.frame();
                assert_eq!(host.state().picked().map(|(row, _)| row), Some(Row::Chat { task: NEWEST }));
            }
            let address = if selected {
                b"http://127.0.0.1:8367/chats/9".as_slice()
            } else {
                b"http://127.0.0.1:8367/Project".as_slice()
            };
            check_typed_open(&mut host, size, address);
        }
    }
}

const MILESTONE_WAY: &[u8] = b"milestone";
const MILESTONE_TITLE: &[u8] = b"Guide a new person through the playground";
const WORK_HEADING: &str = "Your work in flight";

fn project_task_watches(duties: &Duties, project: u32) -> impl Iterator<Item = (w::TaskQuery, u64)> {
    all_openings(duties).into_iter().filter_map(move |open| {
        if open.subject.owner == w::Owner::Jig
            && let w::Subject::Tasks(tasks) =
                w::Subject::decode(&w::CEILINGS, &mut Reader::new(&open.subject.record)).unwrap()
            && tasks.query.project == Some(project)
        {
            Some((tasks.query, open.watch))
        } else {
            None
        }
    })
}

fn work_watch(duties: &Duties, project: u32) -> Option<u64> {
    project_task_watches(duties, project).find_map(|(query, watch)| query.work_roots.then_some(watch))
}

fn ended_work_read(message: &Message) -> Option<w::ReadTasks> {
    let Message::Read(bytes) = message else { return None };
    let owned = w::Owned::decode(&w::CEILINGS, &mut Reader::new(bytes)).unwrap();
    if owned.owner != w::Owner::Jig {
        return None;
    }
    let w::Read::Tasks(read) = w::Read::decode(&w::CEILINGS, &mut Reader::new(&owned.record)).unwrap() else {
        return None;
    };
    (read.query.work_roots && read.query.phase == Some(w::PhaseClass::Ended)).then_some(read)
}

fn ended_work_reads(duties: &Duties) -> Vec<(ReplySlot, w::ReadTasks)> {
    let mut reads = Vec::new();
    for request in &duties.asked {
        let Request::Exchange { exchange, message, .. } = request else { continue };
        if let Message::Batch(bytes) = message {
            for (member, message) in batch_members(bytes) {
                if let Some(read) = ended_work_read(&message) {
                    reads.push((ReplySlot { exchange: *exchange, member: Some(member) }, read));
                }
            }
        } else if let Some(read) = ended_work_read(message) {
            reads.push((ReplySlot { exchange: *exchange, member: None }, read));
        }
    }
    reads
}

fn one_ended_work_read(duties: &Duties, project: u32, after: Option<&w::Cursor>) -> ReplySlot {
    let reads = ended_work_reads(duties);
    let [(slot, read)] = reads.as_slice() else { panic!("expected one ended-work read, got {}", reads.len()) };
    assert_eq!(read.query.project, Some(project));
    assert_eq!(read.query.order, w::QueryOrder::Ended);
    assert_eq!(read.ended.as_ref(), after);
    assert!(read.live.is_none() && read.query.requester.is_none() && read.query.parts.is_empty());
    *slot
}

fn ended_work_page(host: &mut Host, slot: ReplySlot, rows: Box<[u8]>, after: Option<w::Cursor>) {
    read_reply(
        host,
        slot,
        &w::ReadValue::Tasks(w::TaskPage {
            live: Box::default(),
            live_after: None,
            ended: w::EndedGroup::Rows(w::EndedRows { rows, cut: after.is_some(), after }),
            ended_mark: 0,
        }),
    );
    if slot.member.is_some() {
        host.report(Report::Heard(jig_client::Event::Done { exchange: slot.exchange }));
    }
}

fn assert_no_goals_watch(duties: &Duties, project: u32) {
    assert!(
        !project_task_watches(duties, project).any(|(query, _)| {
            query.tracked == Some(true) && query.requester.is_some() && query.order == w::QueryOrder::Activity
        }),
        "no goals-only Status tab watch"
    );
}

fn deliver_work_documents(host: &mut Host, duties: &Duties, project: u32) {
    use temper_client_protocol_wire as wire;
    use temper_fixtures::client_documents::{empty_changes, offered_ways};
    let ways = root::pages::project_ways::watch(project, &host.env.limits.forge).unwrap();
    back::family(host, back::family_watch(duties, &ways), wire::ways_panel(&offered_ways(project, &[MILESTONE_WAY])));
    let changes = root::forge::changes::watch(project, &host.env.limits.forge).unwrap();
    back::family(host, back::family_watch(duties, &changes), wire::changes_panel(&empty_changes(project)));
}

fn milestone_row(project: u32) -> w::TaskLine {
    use f::Record as _;
    use temper_client_protocol_wire::{self as wire, v1 as f};
    let mut row = records::task_line_record_with_chip(chat_chip(NEWEST, MILESTONE_TITLE));
    row.project = project;
    row.ended_at = None;
    row.flags.conversation = false;
    row.requester = w::Requester::Task(w::RequesterTask { value: OLDER });
    row.work = NEWEST;
    row.recipes = Some(w::WorkRecipes {
        name: MILESTONE_WAY.into(),
        source: b"fixture.way".as_slice().into(),
        revision: 1,
        shown: MILESTONE_WAY.into(),
    });
    let part = f::WorkPart {
        attention: None,
        reds_owed: 0,
        closing: f::GoalClosing::None,
        live_tasks: None,
        waiting_tasks: 0,
        source_chat: Some(b"Plan a walk through the playground".as_slice().into()),
    };
    row.parts = List::from_boxed(Box::new([
        w::RowPart::Value(w::Owned {
            owner: w::Owner::Family(w::Family { number: wire::FORGE }),
            version: wire::CLIENT_VERSION,
            record: part.encode(&f::CEILINGS).unwrap(),
        }),
        w::RowPart::Nothing, // The work-roots watch also asks for ChangePart.
    ]));
    row
}

fn deliver_work_rows(host: &mut Host, watch: u64, rows: &[w::TaskLine]) {
    let encoded: Vec<_> = rows.iter().map(|row| row.encode(&w::CEILINGS).unwrap()).collect();
    let tasks = w::Tasks { rows: pieces(&encoded), ..back::empty_tasks() };
    let arrived = delivery(host, watch, &w::DeliveryValue::Tasks(tasks));
    admit(host, arrived);
}

fn deliver_milestone(host: &mut Host, watch: u64, project: u32) {
    deliver_work_rows(host, watch, &[milestone_row(project)]);
}

fn status_with_work_open(project: u32) -> (Host, u64) {
    let (mut host, _, _, _) = back::answered_home();
    host.report(Report::Key(Key::BackTab));
    let opened = host.report(Report::Key(Key::BackTab));
    let duties = admit(&mut host, opened);
    deliver_brief(&mut host, &duties);
    deliver_work_documents(&mut host, &duties, project);
    (host, work_watch(&duties, project).expect("the Status tab's work roots"))
}

fn milestone_host() -> Host {
    const PROJECT: u32 = 3;
    let (mut host, roots) = status_with_work_open(PROJECT);
    deliver_milestone(&mut host, roots, PROJECT);
    host
}

fn work_change_chip(task: u64, title: &[u8]) -> w::Chip {
    let w::Fact::Chip(mut root) = records::chip_root_fact() else { panic!("a chip root") };
    let connector = temper_client_protocol_wire::FORGE;
    root.value.task = task;
    root.value.title = records::wire_text(title);
    root.value.executor = w::ChipExecutor::Procedure(w::ChipExecutorProcedure { connector, kind: 2 });
    root.value.phase = w::Phase::Idle;
    let phase = w::ChipPhase::Active(w::ChipPhaseActive { value: w::RunStage::Idle });
    let mut details = records::wire_owner_chip_details_row();
    details.value.executor = w::Executor::Procedure(w::ExecutorProcedure { connector, code: 2 });
    records::chip_from_rows(&[
        w::Fact::Chip(root),
        w::Fact::ChipPhase(w::ChipPhaseRow { parent: Some(0), value: w::ChipPhaseOwnerFields { phase, details: 2 } }),
        w::Fact::ChipDetails(Box::new(details)),
    ])
}

#[test]
fn launchpad_work_counts_ordinary_parts_but_never_change_jobs() {
    use f::Record as _;
    use temper_client_protocol_wire::{self as wire, v1 as f};
    const PROJECT: u32 = 3;
    const CHANGE: u64 = 10;
    const TITLE: &[u8] = b"Fix coverage";
    const WORK_PARTS: u32 = 4; // Three finished ordinary delegates and one still running.
    const DONE: u32 = 3;
    const CLOSERS: u32 = 1;
    const WRITERS: u32 = 1;
    let (mut host, roots) = status_with_work_open(PROJECT);
    let mut milestone = milestone_row(PROJECT);
    let mut change = milestone.clone();
    milestone.delegates_total = WORK_PARTS + CLOSERS;
    milestone.delegates_done = DONE + CLOSERS;
    milestone.ordinary_delegates = Some(w::OrdinaryDelegates { done: DONE, running: 1, waiting: 0, total: WORK_PARTS });
    change.chip = work_change_chip(CHANGE, TITLE);
    change.work = CHANGE;
    change.recipes.as_mut().unwrap().name = b"change".as_slice().into();
    change.delegates_total = WRITERS;
    change.delegates_done = 0;
    change.ordinary_delegates = Some(w::OrdinaryDelegates { done: 0, running: WRITERS, waiting: 0, total: WRITERS });
    let part = f::ChangePart {
        attention: None,
        goal_branch_landing: None,
        recipe: None,
        step: Some(f::ChangeStep::Building),
        doing: Some(b"implementing".as_slice().into()),
    };
    *change.parts.get_mut(1).expect("change part slot") = w::RowPart::Value(w::Owned {
        owner: w::Owner::Family(w::Family { number: wire::FORGE }),
        version: wire::CLIENT_VERSION,
        record: part.encode(&f::CEILINGS).unwrap(),
    });
    deliver_work_rows(&mut host, roots, &[milestone, change]);

    let page = text(&mut host);
    let work = page.split_once(WORK_HEADING).expect("Your work in flight is shown").1;
    let milestone = work.lines().find(|line| line.trim_start().starts_with("milestone")).expect("milestone row");
    let change = work.lines().find(|line| line.trim_start().starts_with("change")).expect("change row");
    assert!(milestone.contains("3 of 4"), "{milestone}");
    assert!(change.contains("implementing"), "{change}");
    assert!(!change.contains(" of "), "{change}");
}

#[test]
fn launchpad_status_tab_opens_on_its_first_frame_and_keeps_its_reads() {
    const PROJECT: u32 = 3;
    const HOME: Address = Address::Home { project: PROJECT };
    let (mut host, _, _, initial) = back::answered_home();
    let status = root::forge::status::watch(PROJECT, &host.env.limits.forge).unwrap();
    assert!(root::pages::launchpad::answered(&host.root, PROJECT));
    assert_eq!(host.view.tab(), Some(Tab::Chats));
    assert_eq!(host.status_tab_events.as_slice(), [false; 0]);
    assert_eq!(back::maybe_family_watch(&initial, &status), None);
    assert_eq!(work_watch(&initial, PROJECT), None);
    assert!(ended_work_reads(&initial).is_empty());
    assert_no_goals_watch(&initial, PROJECT);
    assert!(host.root.pages().launchpad_status_tab().is_none());

    host.report(Report::Key(Key::BackTab));
    let opened = host.report(Report::Key(Key::BackTab));
    assert_eq!(host.status_tab_events, [true]);
    assert_eq!(host.view.tab(), Some(Tab::Status));
    assert!(host.root.pages().launchpad_status_tab().is_some());
    let reading = text(&mut host);
    assert!(reading.contains("Reading Project's brief…"), "{reading}");
    let opened = admit(&mut host, opened);
    let roots = work_watch(&opened, PROJECT).expect("the Status tab's work roots");
    one_ended_work_read(&opened, PROJECT, None);
    assert_no_goals_watch(&opened, PROJECT);
    deliver_brief(&mut host, &opened);
    let answered = text(&mut host);
    for words in
        ["One piece of work landed since you last looked.", "The CSV export landed.", "Written by the status agent at"]
    {
        assert!(answered.contains(words), "{answered}");
    }
    assert!(!answered.contains("Reading") && !answered.contains(WORK_HEADING), "{answered}");
    deliver_milestone(&mut host, roots, PROJECT);
    assert!(!text(&mut host).contains(WORK_HEADING), "the ways and changes have not answered");
    deliver_work_documents(&mut host, &opened, PROJECT);
    let page = text(&mut host);
    let work = page.split_once(WORK_HEADING).expect("Your work in flight is shown").1;
    assert!(work.lines().any(|line| line.trim_start().starts_with("milestone  Guide a new person")), "{page}");
    assert_eq!(host.status_tab_events, [true], "deliveries did not change visibility");

    let hidden = host.report(Report::Key(Key::Tab));
    assert_eq!(host.view.tab(), Some(Tab::Config));
    assert_eq!(host.status_tab_events, [true, false]);
    let shown = host.report(Report::Key(Key::BackTab));
    assert_eq!(host.status_tab_events, [true, false, true]);
    let chat = show_page(&mut host, Address::Chat { task: NEWEST });
    assert_eq!(host.status_tab_events, [true, false, true, false]);
    assert!(host.root.pages().launchpad_status_tab().is_none());
    let returned = show_page(&mut host, HOME);
    assert_eq!(host.status_tab_events, [true, false, true, false, true]);
    for duties in [&hidden, &shown, &chat, &returned] {
        assert_eq!(back::maybe_family_watch(duties, &status), None);
        assert_eq!(work_watch(duties, PROJECT), None);
        assert!(ended_work_reads(duties).is_empty());
        assert_no_goals_watch(duties, PROJECT);
    }
    let text = text(&mut host);
    assert!(
        !text.contains("Reading") && text.contains("The CSV export landed.") && text.contains(WORK_HEADING),
        "{text}"
    );
}

#[test]
fn launchpad_status_tab_hides_for_a_talk_a_place_and_another_project() {
    for destination in ["talk", "place", "project"] {
        let mut host = milestone_host();
        assert_eq!(host.status_tab_events, [true]);
        let departed = match destination {
            "talk" => show_page(&mut host, Address::Talk { project: 3, task: NEWEST }),
            "place" => {
                typed(&mut host, b"/ask");
                let left = give(&mut host, Event::Send);
                assert!(host.state().place().is_some());
                left
            }
            "project" => {
                typed(&mut host, b"/project Project");
                let left = give(&mut host, Event::Send);
                assert_eq!(host.root.pages().address(), &Address::Home { project: 5 });
                left
            }
            _ => unreachable!("fixture destination"),
        };
        assert_ne!(host.view.tab(), Some(Tab::Status), "{destination}");
        assert_eq!(host.status_tab_events, [true, false], "{destination}");
        admit(&mut host, departed);
        assert_eq!(host.status_tab_events, [true, false], "{destination} stayed hidden");
        if destination == "project" {
            let status = root::forge::status::watch(5, &host.env.limits.forge).unwrap();
            assert!(host.root.pages().launchpad_status_tab().is_none());
            host.report(Report::Key(Key::BackTab));
            let opened = host.report(Report::Key(Key::BackTab));
            let opened = admit(&mut host, opened);
            assert!(back::maybe_family_watch(&opened, &status).is_some());
            assert!(work_watch(&opened, 5).is_some());
            one_ended_work_read(&opened, 5, None);
            assert_no_goals_watch(&opened, 5);
        }
    }
}

#[test]
fn launchpad_status_show_more_reads_once_and_keeps_the_composer() {
    const PROJECT: u32 = 3;
    const OLDER_WORK: u64 = 120;
    const DRAFT: &[u8] = b"A composer draft";
    for key in [Key::Enter, Key::Right] {
        let (mut host, _, _, _) = back::answered_home();
        host.report(Report::Key(Key::BackTab));
        let opened = host.report(Report::Key(Key::BackTab));
        let first = one_ended_work_read(&opened, PROJECT, None);
        let opened = admit_watches(&mut host, opened);
        deliver_brief(&mut host, &opened);
        deliver_work_documents(&mut host, &opened, PROJECT);
        let arrived =
            delivery(&mut host, work_watch(&opened, PROJECT).unwrap(), &w::DeliveryValue::Tasks(back::empty_tasks()));
        admit(&mut host, arrived);
        let cursor = w::Cursor { value: b"older work".as_slice().into() };
        ended_work_page(&mut host, first, Box::default(), Some(cursor.clone()));

        let more = Row::ShowMoreEnded { project: PROJECT };
        assert_eq!(host.view.first_row(), Some(more), "an empty cut page still has a row");
        typed(&mut host, DRAFT);
        let in_box = host.report(Report::Key(Key::Right));
        assert!(ended_work_reads(&in_box).is_empty());
        assert!(!host.view.list_focused());
        host.report(Report::Key(Key::Up));
        assert_eq!(host.view.picked(), Some((more, true)));
        let page = host.report(Report::Key(key.clone()));
        let next = one_ended_work_read(&page, PROJECT, Some(&cursor));
        let repeated = host.report(Report::Key(key.clone()));
        assert!(ended_work_reads(&repeated).is_empty(), "the read is already pending");
        assert!(page.open.is_none() && repeated.open.is_none());
        assert_eq!(host.view.picked(), Some((more, true)));
        assert_eq!(host.words(), DRAFT);

        let mut row = records::task_line_record_with_chip(chat_chip(OLDER_WORK, b"An older piece"));
        row.project = PROJECT;
        row.work = OLDER_WORK;
        row.flags.conversation = false;
        row.ended_at = Some(1);
        let rows = pieces(&[row.encode(&w::CEILINGS).unwrap()]);
        let after = w::Cursor { value: b"oldest work".as_slice().into() };
        ended_work_page(&mut host, next, rows, Some(after));
        assert_eq!(host.view.tab(), Some(Tab::Status));
        assert_eq!(host.view.picked(), Some((more, true)));
        host.report(Report::Key(Key::Up));
        assert_eq!(host.view.picked(), Some((Row::Goal { task: OLDER_WORK }, true)));
        assert_eq!(host.words(), DRAFT);
    }
}

fn pick_milestone(host: &mut Host) {
    host.frame();
    host.report(Report::Key(Key::Up));
    host.frame();
}

#[test]
fn typing_open_opens_the_selected_launchpad_milestone() {
    for size in [Size { columns: 80, rows: 24 }, Size { columns: 120, rows: 40 }] {
        let mut host = milestone_host();
        host.report(Report::Resize(size));
        pick_milestone(&mut host);
        assert_eq!(host.state().picked().map(|(row, _)| row), Some(Row::Goal { task: NEWEST }));
        check_typed_open(&mut host, size, b"http://127.0.0.1:8367/tasks/9");
    }
}

#[test]
fn a_milestones_row_opens_its_task_on_the_web() {
    const URL: &[u8] = b"http://127.0.0.1:8367/tasks/9";
    for key in [Key::Enter, Key::Right, Key::Char('o')] {
        let mut host = milestone_host();
        pick_milestone(&mut host);
        let duties = host.report(Report::Key(key.clone()));
        assert_eq!(duties.open.as_deref(), Some(URL), "{key:?}");
        assert_eq!(host.state().picked(), Some((Row::Goal { task: NEWEST }, true)));
    }
}

fn check_typed_open(host: &mut Host, size: Size, address: &[u8]) {
    key_words(host, "/web");
    let duties = host.report(Report::Key(Key::Enter));
    assert_eq!(duties.open.as_deref(), Some(address), "{size:?}: focused page");
    host.report(Report::Opened { opened: false });
    assert_eq!(host.state().not_opened(), Some(address));
    let address = core::str::from_utf8(address).expect("ordinary address");
    assert!(text(host).contains(&format!("Open {address} in your browser.")));
}

#[test]
fn launchpad_selection_clears_after_command_composition() {
    for (words, key) in [("/web", Key::Delete), ("/", Key::Escape), ("/web", Key::Escape), ("/new", Key::Enter)] {
        let mut host = left_off_host();
        host.frame();
        host.report(Report::Key(Key::Down));
        host.frame();
        key_words(&mut host, words);
        assert_eq!(host.state().picked().map(|(row, _)| row), Some(Row::Chat { task: NEWEST }), "{words}: composing");
        if key == Key::Delete {
            // Removing the leading slash makes the words stop keeping the row.
            host.report(Report::Key(Key::Home));
        }
        host.report(Report::Key(key));
        host.frame();
        assert_eq!(host.state().picked(), None, "{words}: cleared");
    }
}

fn start_with_kept(host: &mut Host, kept: Vec<jig_client::Record>, scheme: Option<Scheme>) {
    host.start(
        Start {
            working: Box::default(),
            set_up: false,
            box_log: Box::default(),
            site: Box::default(),
            front: false,
            size: Size { columns: 80, rows: 24 },
            scheme,
            background: None,
            plain: false,
            version: Box::default(),
            boxed: false,
            address: temper_client_tui::Origin::Http("127.0.0.1:8367".parse().expect("fixture socket")),
            local: false,
            note: None,
            project: None,
            kept,
            credential: None,
        },
        &mut Duties::default(),
    );
    // Only the other record reaches jig's store reader, which drops its invalid bytes.
    let mut dropped = 0;
    while let Some(request) = host.out.pop() {
        if let root::Request::Dropped { count } = request {
            dropped += count;
        }
    }
    assert_eq!(dropped, 1, "only the other record reaches the root's store reader");
}

#[test]
fn a_kept_theme_starts_the_next_host_in_it() {
    use temper_client_tui::theme::{THEME_KEY, ThemeChoice};
    for (bytes, scheme, expected) in [
        (Some(b"light".as_slice()), None, Scheme::Light),
        (Some(b"junk".as_slice()), None, Scheme::Dark),
        (Some(b"junk".as_slice()), Some(Scheme::Light), Scheme::Light),
        (None, None, Scheme::Dark),
    ] {
        let mut host = host();
        let mut kept = vec![jig_client::Record { key: b"other".as_slice().into(), bytes: Box::new([]) }];
        if let Some(bytes) = bytes {
            kept.push(jig_client::Record { key: THEME_KEY.into(), bytes: b"dark".as_slice().into() });
            kept.push(jig_client::Record { key: THEME_KEY.into(), bytes: bytes.into() });
        }
        start_with_kept(&mut host, kept, scheme);
        host.report(Report::Due);
        assert_eq!(
            host.root.pages().look().theme,
            match expected {
                Scheme::Light => Theme::Light,
                Scheme::Dark => Theme::Dark,
            }
        );
        assert_eq!(host.theme, temper_client_tui::theme(expected, None));
        let expected_choice = bytes.map_or(ThemeChoice::Auto, ThemeChoice::read);
        assert_eq!(host.choice, expected_choice);
        assert_eq!(host.state().theme_choice(), expected_choice);
        assert_eq!(host.state().terminal_scheme(), scheme);
    }
}

#[test]
fn a_kept_thinking_preference_starts_the_next_host_in_it() {
    use temper_client_tui::THINKING_KEY;
    let mut hosts = Hosts::new();
    for (bytes, shown) in [
        (Some(b"shown".as_slice()), true),
        (Some(b"hidden".as_slice()), false),
        (Some(b"unreadable".as_slice()), false),
        (None, false),
    ] {
        let host = hosts.next();
        let mut kept = vec![jig_client::Record { key: b"other".as_slice().into(), bytes: Box::new([]) }];
        if let Some(bytes) = bytes {
            kept.push(jig_client::Record { key: THINKING_KEY.into(), bytes: bytes.into() });
        }
        start_with_kept(host, kept, None);
        assert_eq!(host.state().thinking_shown(), shown, "{bytes:?}");
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one ordered-write story takes choices before answering root and host writes"
)]
fn a_theme_write_answer_never_reaches_the_root() {
    use temper_client_tui::theme::{THEME_KEY, ThemeChoice};
    for (closing, erase_first) in [(false, false), (true, false), (false, true)] {
        let (mut host, _, _) = signed_host(false);
        let first = jig_client::Key { asker: jig_client::Asker::JIG, number: 1001 };
        let second = jig_client::Key { asker: jig_client::Asker::JIG, number: 1002 };
        let send = |key| root::Event::Client {
            event: jig_client::Event::Send {
                key,
                name: None,
                request: jig_client::Ask::Jig(Box::new(jig_client::contract::Ask::Stop {
                    project: 3,
                    task: 9,
                    reason: jig_client::contract::Text::new(Box::from(b"Parking the task".as_slice()), u32::MAX)
                        .expect("fixture reason fits"),
                })),
            },
        };
        key_words(&mut host, "/theme");
        host.report(Report::Key(Key::Enter));
        host.frame();
        host.report(Report::Key(Key::Down));
        host.step(send(first));
        if erase_first {
            let duties = host.report(Report::Due);
            assert!(matches!(duties.asked.as_slice(), [Request::Save { .. }]));
            host.heard(jig_client::Event::NotStored);
            assert!(host.root.client().pending(first).is_none());
        }
        let duties = host.report(Report::Key(Key::Enter));
        let writes: Vec<_> = duties
            .asked
            .iter()
            .filter(|request| matches!(request, Request::Save { .. } | Request::Erase { .. }))
            .collect();
        let [root_write, Request::Save { records }] = writes.as_slice() else {
            panic!("root write followed by theme save: {writes:?}");
        };
        if erase_first {
            assert!(matches!(root_write, Request::Erase { .. }));
        } else {
            let Request::Save { records: root_records } = root_write else {
                panic!("root save");
            };
            assert!(!root_records.as_slice().iter().any(|record| record.key.as_ref() == THEME_KEY));
        }
        assert_eq!(
            records.as_slice(),
            &[jig_client::Record { key: THEME_KEY.into(), bytes: b"light".as_slice().into() }]
        );
        assert_eq!(host.theme, temper_client_tui::theme(Scheme::Light, None));
        host.step(send(second));
        let duties = host.report(Report::Due);
        assert_eq!(duties.asked.iter().filter(|request| matches!(request, Request::Save { .. })).count(), 1);
        if closing {
            assert!(host.report(Report::Key(Key::Control(b'c'))).close);
        }
        let requests = |duties: &Duties| {
            duties
                .asked
                .iter()
                .filter(|request| matches!(request, Request::Exchange { message: Message::Request(_), .. }))
                .count()
        };
        assert_eq!(requests(&host.report(Report::Heard(jig_client::Event::Stored))), 0);
        let before = host.root.client().pending(second).expect("second root write waits");
        let refused = host.report(Report::Heard(jig_client::Event::NotStored));
        assert!(refused.asked.is_empty(), "host refusal emits no root duties: {:?}", refused.asked);
        empty(&refused);
        assert_eq!(
            host.root.client().pending(second),
            Some(before),
            "host refusal cannot answer the root's next write"
        );
        assert_eq!(
            requests(&host.report(Report::Heard(jig_client::Event::Stored))),
            if erase_first { 1 } else { 2 },
            "three answers release only the root's saved requests"
        );
        assert_eq!(host.root_writes.len(), 0);
        if !closing {
            key_words(&mut host, "/theme");
            host.report(Report::Key(Key::Enter));
            host.frame();
            host.report(Report::Key(Key::Down));
            let duties = host.report(Report::Key(Key::Enter));
            let [Request::Save { records }] = duties.asked.as_slice() else {
                panic!("next choice writes whole");
            };
            assert_eq!(
                records.as_slice(),
                &[jig_client::Record { key: THEME_KEY.into(), bytes: b"dark".as_slice().into() }]
            );
            host.report(Report::Heard(jig_client::Event::Stored));
            let look = host.root.pages().look();
            let mut duties = Duties::default();
            host.keep_theme(ThemeChoice::Auto, &mut duties);
            assert_eq!(host.root.pages().look(), look, "keeping a theme preserves the root's other look fields");
            assert_eq!(host.choice, ThemeChoice::Auto);
            let [Request::Save { records }] = duties.asked.as_slice() else {
                panic!("Auto is saved too");
            };
            assert_eq!(
                records.as_slice(),
                &[jig_client::Record { key: THEME_KEY.into(), bytes: b"auto".as_slice().into() }]
            );
        }
    }
}

#[test]
fn the_theme_list_takes_keeps_and_notices_a_choice() {
    use temper_client_tui::theme::{THEME_KEY, ThemeChoice};
    let (mut host, _, _) = signed_host(false);
    for (command, sent) in [("/theme", false), ("/th", false), ("/theme", true), ("/th", true)] {
        key_words(&mut host, command);
        let duties = if sent { give(&mut host, Event::Send) } else { host.report(Report::Key(Key::Enter)) };
        empty(&duties);
        host.frame();
        assert!(host.state().theme_list());
        assert_eq!((host.words()).len(), 0);
        assert_eq!(host.event_of(&Key::Enter), Some(Event::Theme { choice: Some(ThemeChoice::Auto) }));
        empty(&host.report(Report::Key(Key::Escape)));
        assert!(!host.state().theme_list());
    }
    give(&mut host, Event::Own { command: Own::Theme });
    host.frame();
    host.report(Report::Key(Key::Down));
    let duties = host.report(Report::Key(Key::Enter));
    let [Request::Save { records }] = duties.asked.as_slice() else {
        panic!("one theme saved: {:?}", duties.asked);
    };
    let kept = records.as_slice().to_vec();
    assert_eq!(kept, [jig_client::Record { key: THEME_KEY.into(), bytes: b"light".as_slice().into() }]);
    assert_eq!(host.root.pages().look().theme, Theme::Light);
    assert_eq!(host.state().theme_choice(), ThemeChoice::Light);
    assert_eq!(
        host.state().notice(),
        Some(&temper_client_tui::Notice::Theme { choice: ThemeChoice::Light, terminal: Some(Scheme::Dark) })
    );
    assert!(text(&mut host).contains("Theme: light."));
    assert!(!host.state().theme_list());
    assert_eq!((host.words()).len(), 0);
    assert_eq!(host.theme, temper_client_tui::theme(Scheme::Light, None));
    let palette = temper_client_tui::theme::palette(Scheme::Light);
    let frame = host.frame();
    assert!(
        (0..frame.size().rows)
            .filter_map(|row| frame.row(row))
            .flatten()
            .any(|cell| palette.iter().any(|(_, colour)| cell.paint.fore == Some(*colour)))
    );
    host.report(Report::Heard(jig_client::Event::Stored));
    give(&mut host, Event::Own { command: Own::Theme });
    host.frame();
    assert_eq!(host.event_of(&Key::Enter), Some(Event::Theme { choice: Some(ThemeChoice::Light) }));
    host.report(Report::Key(Key::Char('h')));
    assert!(!host.state().theme_list());
    assert_eq!(host.words(), b"h");
    give(&mut host, Event::Own { command: Own::Theme });
    host.frame();
    host.report(Report::Key(Key::Up));
    host.report(Report::Key(Key::Enter));
    assert_eq!(host.state().theme_choice(), ThemeChoice::Auto);
    assert_eq!(host.root.pages().look().theme, Theme::Dark);

    let mut restarted = self::host();
    restarted.report(Report::Start(Start {
        working: Box::default(),
        set_up: false,
        box_log: Box::default(),
        site: Box::default(),
        front: true,
        size: Size { columns: 80, rows: 24 },
        scheme: None,
        background: None,
        plain: false,
        version: Box::default(),
        boxed: true,
        address: temper_client_tui::Origin::Http("127.0.0.1:8367".parse().expect("fixture socket")),
        local: false,
        note: None,
        project: None,
        kept,
        credential: None,
    }));
    restarted.report(Report::Local { link: Some(local_link("127.0.0.1:8367", LOCAL_SECRET)) });
    give(&mut restarted, Event::Own { command: Own::Theme });
    restarted.frame();
    assert_eq!(restarted.state().theme_choice(), ThemeChoice::Light);
    assert_eq!(restarted.event_of(&Key::Enter), Some(Event::Theme { choice: Some(ThemeChoice::Light) }));
    restarted.report(Report::Key(Key::Up));
    restarted.report(Report::Key(Key::Enter));
    assert_eq!(restarted.state().terminal_scheme(), None);
    assert_eq!(restarted.state().theme_choice(), ThemeChoice::Auto);
    assert_eq!(restarted.root.pages().look().theme, Theme::Dark);
    assert!(text(&mut restarted).contains("Theme: auto, dark: your terminal doesn't say."));
}

#[test]
fn config_changes_and_saves_only_the_picked_preference() {
    use temper_client_tui::{
        Preference, THINKING_KEY,
        theme::{THEME_KEY, ThemeChoice},
    };
    let mut host = left_off_host();
    host.frame();
    host.report(Report::Key(Key::Down));
    host.report(Report::Key(Key::Char('4')));
    assert_eq!(host.view.tab(), Some(Tab::Config));
    assert!(!host.state().thinking_shown());
    assert_eq!(host.state().theme_choice(), ThemeChoice::Auto);
    let scheme = host.state().terminal_scheme().unwrap_or(Scheme::Dark);
    for (preference, key, saved_key, bytes, shown, choice, value) in [
        (
            Preference::Thinking,
            Key::Enter,
            THINKING_KEY,
            b"shown".as_slice(),
            true,
            ThemeChoice::Auto,
            "shown in the conversation",
        ),
        (Preference::Thinking, Key::Right, THINKING_KEY, b"hidden", false, ThemeChoice::Auto, "hidden"),
        (
            Preference::Thinking,
            Key::Char(' '),
            THINKING_KEY,
            b"shown",
            true,
            ThemeChoice::Auto,
            "shown in the conversation",
        ),
        (Preference::Theme, Key::Enter, THEME_KEY, b"light", true, ThemeChoice::Light, "light"),
        (Preference::Theme, Key::Right, THEME_KEY, b"dark", true, ThemeChoice::Dark, "dark"),
        (Preference::Theme, Key::Char(' '), THEME_KEY, b"auto", true, ThemeChoice::Auto, "auto"),
    ] {
        if preference == Preference::Theme && choice == ThemeChoice::Light {
            empty(&host.report(Report::Key(Key::Down)));
        }
        let row = Some((Row::Preference { preference }, true));
        assert_eq!(host.view.picked(), row);
        empty(&host.report(Report::Key(Key::Char('o'))));
        assert_eq!(host.state().notice(), None, "o has no action on a preference");
        let duties = host.report(Report::Key(key));
        let [Request::Save { records }] = duties.asked.as_slice() else {
            panic!("one preference saved: {:?}", duties.asked);
        };
        assert_eq!(records.as_slice(), [jig_client::Record { key: saved_key.into(), bytes: bytes.into() }]);
        assert_eq!(host.state().thinking_shown(), shown);
        assert_eq!(host.state().theme_choice(), choice);
        let now = choice.scheme(Some(scheme));
        assert_eq!(host.root.pages().look().theme, if now == Scheme::Light { Theme::Light } else { Theme::Dark });
        assert_eq!(host.theme, temper_client_tui::theme(now, None));
        assert_eq!(host.state().notice(), None);
        assert_eq!(host.view.picked(), row);
        let name = match preference {
            Preference::Thinking => "Thinking",
            Preference::Theme => "Theme",
            Preference::Dial | Preference::StatusAgent | Preference::RunConfinement => {
                unreachable!("this table changes the local preferences")
            }
        };
        let frame = text(&mut host);
        assert!(
            frame
                .lines()
                .any(|line| line.split_once(name).is_some_and(|(_, tail)| tail.trim_start().starts_with(value))),
            "{frame}"
        );
        empty(&host.report(Report::Heard(jig_client::Event::Stored)));
    }
}

const DIAL_PROJECT: u32 = 1;

fn config_host(projects: &[(u32, &[u8])]) -> (Host, Duties) {
    let numbers: Vec<_> = projects.iter().map(|(number, _)| *number).collect();
    let mut me = launchpad_me_with(&numbers);
    let mut reader = Reader::new(&me.projects);
    let mut named = Vec::new();
    for (_, name) in projects {
        let piece = skein_codec::piece::split(&mut reader).unwrap().unwrap();
        let mut project = w::MeProject::decode(&w::CEILINGS, &mut Reader::new(&piece)).unwrap();
        project.name = records::wire_text(name);
        named.push(project_bytes(&project));
    }
    me.projects = pieces(&named);
    let (mut host, _, _) = signed_host_with(me, None, false, Wall::EPOCH, None);
    finish_launchpad_wait(&mut host);
    host.frame();
    let opened = host.report(Report::Key(Key::BackTab));
    (host, opened)
}

fn dial_host() -> (Host, u64) {
    let (mut host, opened) = config_host(&[(DIAL_PROJECT, b"fabrig")]);
    let opened = admit(&mut host, opened);
    let subject = root::forge::dial::watch(&host.env.limits.forge).unwrap();
    let watch = back::family_watch(&opened, &subject);
    dial_document(&mut host, watch, None);
    host.report(Report::Key(Key::Down));
    host.report(Report::Key(Key::End));
    (host, watch)
}

fn dial_document(host: &mut Host, watch: u64, position: Option<root::pages::how::ReachDial>) {
    use temper_client_protocol_wire::{
        self as wire,
        v1::{DialRow, Dials},
    };
    let mut rows = List::with_capacity(1);
    if let Some(position) = position {
        rows.push(DialRow { project: DIAL_PROJECT, position }).unwrap();
    }
    back::family(host, watch, wire::dials(&Dials { rows }));
}

fn change_dial(host: &mut Host, key: Key, position: root::pages::how::ReachDial) -> skein_lib::Token {
    use temper_client_protocol_wire::v1 as f;
    let duties = host.report(Report::Key(key));
    assert!(host.root_writes.iter().all(|from_root| *from_root), "no local preference record");
    let duties = stored(host, duties);
    let writes = copy_start::forge_writes(&duties);
    let [(exchange, scope, request)] = writes.as_slice() else { panic!("one dial write: {writes:?}") };
    assert_eq!(*scope, w::Scope::Project(w::ScopeProject { value: DIAL_PROJECT }));
    assert_eq!(*request, f::Request::SetDial(f::SetDial { project: DIAL_PROJECT, position }));
    *exchange
}

fn dial_words(host: &mut Host, value: &str) {
    let frame = text(host);
    let row =
        frame.lines().find(|line| line.trim_start_matches([' ', '❯']).starts_with("Your dial ")).expect("dial row");
    let columns = row.split_once("Your dial").unwrap().1.trim_start();
    assert!(columns.starts_with(value), "{row}");
}

#[test]
fn config_cycles_the_dial_with_enter_space_and_right() {
    use temper_client_protocol_wire::v1::{Outcome, ReachDial};
    let (mut host, watch) = dial_host();
    for (key, position, value, notice) in [
        (Key::Enter, ReachDial::HandsOff, "hands-off", "Your dial on fabrig is hands-off."),
        (Key::Char(' '), ReachDial::HandsOn, "hands-on", "Your dial on fabrig is hands-on."),
        (Key::Right, ReachDial::AsSet, "as set", "Your dial on fabrig is as set."),
    ] {
        let exchange = change_dial(&mut host, key.clone(), position.clone());
        dial_words(&mut host, value);
        empty(&host.report(Report::Key(key)));
        dial_document(&mut host, watch, Some(position));
        let answered = copy_start::answer(&mut host, exchange, Outcome::Dial);
        stored(&mut host, answered);
        let frame = text(&mut host);
        let quiet = frame.lines().find(|line| line.contains("● Live")).expect("quiet line");
        assert!(quiet.contains(notice), "{quiet}");
    }
}

fn dial_unchanged(host: &mut Host) {
    let frame = text(host);
    let quiet = frame.lines().last().expect("quiet line");
    assert!(quiet.contains("Your dial didn't change. Try again."), "{frame}");
    dial_words(host, "as set");
}

#[test]
fn a_refused_dial_write_restores_the_document_value() {
    use temper_client_protocol_wire::v1 as f;
    let (mut host, _) = dial_host();
    let exchange = change_dial(&mut host, Key::Enter, f::ReachDial::HandsOff);
    copy_start::answer(
        &mut host,
        exchange,
        f::Outcome::ForgeRefused(f::ForgeRefused { reason: f::ForgeReason::TooLarge }),
    );
    dial_unchanged(&mut host);
}

#[test]
fn a_lost_dial_write_restores_the_document_value() {
    use temper_client_protocol_wire::v1::ReachDial;
    let (mut host, _) = dial_host();
    let _exchange = change_dial(&mut host, Key::Enter, ReachDial::HandsOff);
    let now = host.env.now.saturating_add(PAST_CONFIG_RETENTION);
    let wall = Wall::from_nanos(host.env.wall.as_nanos().saturating_add(PAST_CONFIG_RETENTION.as_nanos()));
    host.clocks(now, wall);
    host.report(Report::Due);
    dial_unchanged(&mut host);
}

const STATUS_AGENT_KIND: u32 = 23;
const STATUS_AGENT_OTHER: u32 = 2;
const STATUS_AGENT_REVISION: u32 = 1;
const PAST_CONFIG_RETENTION: Duration = Duration::from_secs(1001); // Me offers 1000 seconds of retention.
const STATUS_AGENT_UNCHANGED: &str = "The status agent didn't change. Try again.";

fn config_setting_read(duties: &Duties, project: u32) -> ReplySlot {
    use temper_client_protocol_wire::v1 as f;
    for (slot, read) in follow::forge_reads(duties) {
        if read == f::Read::Setting(f::SettingRead { kind: STATUS_AGENT_KIND, scope: project, number: 1 }) {
            return slot;
        }
    }
    panic!("status agent setting read for project {project}: {:?}", duties.asked);
}

fn config_read(host: &mut Host, duties: Duties, project: u32, on: Option<bool>) {
    use temper_client_protocol_wire::{self as wire, v1 as f};
    let duties = admit_watches(host, duties);
    let read = config_setting_read(&duties, project);
    let record = wire::setting_answer(&f::SettingAnswer {
        revision: on.map(|_| STATUS_AGENT_REVISION),
        value: on.map(|on| Box::from([u8::from(on)])),
        files: List::with_capacity(0),
        areas_from: None,
        combine_from: None,
        stock: None,
        inactive: List::with_capacity(0),
    });
    let answer = w::ReadAnswer::Value(w::Owned {
        owner: w::Owner::Family(w::Family { number: wire::FORGE }),
        version: wire::CLIENT_VERSION,
        record,
    });
    reply_slot(host, read, answer.encode(&w::CEILINGS).unwrap());
    if read.member.is_some() {
        host.report(Report::Heard(jig_client::Event::Done { exchange: read.exchange }));
    }
}

fn status_agent_host(projects: &[(u32, &[u8])]) -> Host {
    let (mut host, opened) = config_host(projects);
    config_read(&mut host, opened, DIAL_PROJECT, None);
    host.report(Report::Key(Key::Down));
    host.report(Report::Key(Key::End));
    host
}

fn change_status_agent(host: &mut Host, key: Key) -> skein_lib::Token {
    let duties = host.report(Report::Key(key));
    let duties = stored(host, duties);
    let requests = sent_ask(&duties);
    let [(exchange, w::Ask::ChangeSettings(_))] = requests.as_slice() else {
        panic!("one status setting change: {requests:?}")
    };
    *exchange
}

fn status_agent_words(host: &mut Host, value: &str, notice: Option<&str>) {
    let frame = text(host);
    let row = frame
        .lines()
        .find(|line| line.trim_start_matches([' ', '❯']).starts_with("Status agent "))
        .expect("status agent row");
    assert!(row.split_once("Status agent").unwrap().1.trim_start().starts_with(value), "{row}");
    if let Some(notice) = notice {
        let quiet = frame.lines().last().expect("quiet line");
        assert!(quiet.contains(notice), "{quiet}");
    }
}

fn status_agent_saved() -> w::Final {
    w::Final::Done(w::Done {
        outcome: w::Outcome::SettingsChanged(w::OutcomeSettingsChanged { revision: STATUS_AGENT_REVISION }),
    })
}

fn status_agent_refused() -> w::Final {
    w::Final::Refused(w::Refused { refusal: w::Refusal::NotOffered, at: None })
}

#[test]
fn config_status_agent_changes_with_enter_space_and_right() {
    let mut host = status_agent_host(&[(DIAL_PROJECT, b"fabrig")]);
    for (key, on, value, notice) in [
        (Key::Enter, true, "on", "The status agent is on for fabrig."),
        (Key::Char(' '), false, "off", "The status agent is off for fabrig."),
        (Key::Right, true, "on", "The status agent is on for fabrig."),
    ] {
        let exchange = change_status_agent(&mut host, key);
        status_agent_words(&mut host, value, None);
        empty(&host.report(Report::Key(Key::Enter)));
        let answered = reply(&mut host, exchange, final_bytes(&status_agent_saved()));
        status_agent_words(&mut host, value, Some(notice));
        config_read(&mut host, answered, DIAL_PROJECT, Some(on));
    }
}

#[test]
fn a_refused_status_agent_write_restores_the_read_value() {
    let mut host = status_agent_host(&[(DIAL_PROJECT, b"fabrig")]);
    let exchange = change_status_agent(&mut host, Key::Enter);
    let answered = reply(&mut host, exchange, final_bytes(&status_agent_refused()));
    config_setting_read(&answered, DIAL_PROJECT);
    status_agent_words(&mut host, "off", Some(STATUS_AGENT_UNCHANGED));
}

#[test]
fn a_lost_status_agent_write_restores_the_read_value() {
    let mut host = status_agent_host(&[(DIAL_PROJECT, b"fabrig")]);
    let _exchange = change_status_agent(&mut host, Key::Enter);
    let now = host.env.now.saturating_add(PAST_CONFIG_RETENTION);
    let wall = Wall::from_nanos(host.env.wall.as_nanos().saturating_add(PAST_CONFIG_RETENTION.as_nanos()));
    host.clocks(now, wall);
    host.report(Report::Due);
    status_agent_words(&mut host, "off", Some(STATUS_AGENT_UNCHANGED));
}

#[test]
fn a_status_agent_answer_stays_with_its_original_project() {
    for (answer, notice) in
        [(status_agent_saved(), "The status agent is on for fabrig."), (status_agent_refused(), STATUS_AGENT_UNCHANGED)]
    {
        let mut host = status_agent_host(&[(DIAL_PROJECT, b"fabrig"), (STATUS_AGENT_OTHER, b"shop")]);
        let exchange = change_status_agent(&mut host, Key::Enter);
        typed(&mut host, b"/project shop");
        let switched = give(&mut host, Event::Send);
        assert_eq!(host.root.pages().address(), &Address::Home { project: STATUS_AGENT_OTHER });
        admit(&mut host, switched);
        let opened = host.report(Report::Key(Key::BackTab));
        config_read(&mut host, opened, STATUS_AGENT_OTHER, None);
        let answered = reply(&mut host, exchange, final_bytes(&answer));
        status_agent_words(&mut host, "off", Some(notice));
        config_read(&mut host, answered, DIAL_PROJECT, Some(true));
        status_agent_words(&mut host, "off", Some(notice));
    }
}

fn person_chat(host: &mut Host) {
    let duties = give(host, Event::Act { act: Act::Go { address: Address::Chat { task: NEWEST } } });
    let task_watch = watch(&duties, &w::Subject::Task(w::SubjectTask { task: NEWEST }));
    let activity = read_exchange(&duties, "activity");
    let mut task = records::task_record();
    task.project = 3;
    task.chip = chat_chip(NEWEST, b"Newest");
    task.activity = 1;
    task.result = None;
    delivery(host, task_watch, &w::DeliveryValue::Task(Box::new(task)));
    let source = w::ActivityLine {
        task: NEWEST,
        position: 1,
        at: 0,
        line: w::Activity::Words(w::ActivityWords {
            message: 1,
            by: w::Requester::Person(w::RequesterPerson { value: 7 }),
            kind: w::MessageKind::Words,
            words: b"Person words".as_slice().into(),
        }),
    };
    let row = w::DecodedActivityLine { source, decoded: None };
    read_reply(host, activity, &w::ReadValue::Activity(records::activity_rows(&[row])));
}

const REPLY_TURN: jig_client::contract::TurnName = jig_client::contract::TurnName { attempt: 44, number: 1 };

fn reply_host() -> Host {
    reply_host_draft(true)
}
fn pane_document() -> w::NotePage {
    draft_note(format!("# Draft\n\n{}", "line\n\n".repeat(40)).into_bytes().into())
}
fn draft_note(body: Box<[u8]>) -> w::NotePage {
    let note = w::Note {
        number: 1,
        revision: w::Revision { value: 1 },
        scope: w::NoteScope::Task(w::NoteScopeTask { project: 3, task: 7 }),
        description: records::wire_text(b"Draft"),
        body: w::DocumentText { bytes: body, cut: false },
        writer: w::NoteAuthor::Task(w::NoteAuthorTask { task: 7, attempt: 1 }),
        tasks: List::with_capacity(0),
        changed: None,
        acts: Box::default(),
        cut: false,
    };
    let mut writer = Writer::new(
        usize::try_from(note.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    note.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
    w::NotePage { cut: false, rows: pieces(&[writer.finish()]), before: None, after: None }
}
fn reply_host_draft(draft: bool) -> Host {
    reply_host_with_draft(draft.then(pane_document))
}
fn reply_host_with_draft(draft: Option<w::NotePage>) -> Host {
    let has_draft = draft.is_some();
    let host = reply_host_with_text(
        draft,
        "Choose.\n\n1. Move it at once — no mixed state\n2. Side by side\n3. Tell me something else".as_bytes(),
        false,
    );
    if has_draft {
        assert_eq!(temper_client_tui::reply_number(&host.view, b"3"), Some(Event::ReplyAside { turn: REPLY_TURN }));
    }
    host
}
fn reply_host_with_text(draft: Option<w::NotePage>, words: &[u8], home: bool) -> Host {
    use smith_transcript as s;
    let (mut host, me_watch, duties) = signed_host(true);
    if home {
        back::family(
            &mut host,
            playground::forges_watch(&duties),
            goal::forges(temper_client_protocol_wire::v1::Mode::Owned),
        );
    }
    let mut me = launchpad_me(true);
    let mut reader = Reader::new(&me.projects);
    let project = skein_codec::piece::split(&mut reader).unwrap().unwrap();
    let mut project = w::MeProject::decode(&w::CEILINGS, &mut Reader::new(&project)).unwrap();
    let mut reader = Reader::new(&project.templates);
    let template = skein_codec::piece::split(&mut reader).unwrap().unwrap();
    let mut template = w::Template::decode(&w::CEILINGS, &mut Reader::new(&template)).unwrap();
    template.number = 5;
    let template = template;
    let mut writer = Writer::new(
        usize::try_from(template.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    template.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
    project.templates = [project.templates.as_ref(), pieces(&[writer.finish()]).as_ref()].concat().into();
    me.projects = pieces(&[project_bytes(&project)]);
    let duties = delivery(&mut host, me_watch, &w::DeliveryValue::Me(me));
    admit(&mut host, duties);
    let duties = give(&mut host, Event::Act { act: Act::Go { address: Address::Chat { task: 7 } } });
    let duties = admit_watches(&mut host, duties);
    let task_watch = watch(&duties, &w::Subject::Task(w::SubjectTask { task: 7 }));
    let activity = read_exchange(&duties, "activity");
    let mut task = records::task_record();
    task.project = 3;
    task.chip = reply_chip(7, b"Choices");
    task.activity = 1;
    task.result = None;
    task.waits_on = w::WaitsOn::News;
    task.acts = message_offer();
    let duties = delivery(&mut host, task_watch, &w::DeliveryValue::Task(Box::new(task)));
    let duties = admit_watches(&mut host, duties);
    if let Some(page) = draft {
        let read = read_exchange(&duties, "notes");
        read_reply(&mut host, read, &w::ReadValue::Notes(page));
    }
    let mut turn = s::decode_archived(&s::CEILINGS, &records::full_turn()).unwrap();
    let text = s::Block::Text(s::Text { text: words.into(), replay: None });
    turn.messages = List::from_boxed(Box::new([s::Message {
        role: s::Role::Assistant,
        blocks: List::from_boxed(Box::new([text])),
    }]));
    let mut writer =
        Writer::new(usize::try_from(turn.measure(&smith_transcript::CEILINGS).expect("bounded transcript")).unwrap());
    turn.write(&smith_transcript::CEILINGS, &mut writer).unwrap();
    let mut page = records::activity_rows(&[records::turn_line(1, 0, 1, &writer.finish())]);
    page.after = None;
    page.cut = false;
    read_reply(&mut host, activity, &w::ReadValue::Activity(page));
    host.frame();
    host
}

fn reply_chip(task: u64, title: &[u8]) -> w::Chip {
    let chip = chat_chip(task, title);
    let mut reader = Reader::new(chip.rows.as_ref());
    let mut rows = Vec::new();
    while let Some(bytes) = skein_codec::piece::split(&mut reader).unwrap() {
        let mut fact = w::Fact::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
        if let w::Fact::Chip(row) = fact {
            let mut row = row;
            let mut fields = row.value;
            fields.executor = w::ChipExecutor::Agent(w::ChipExecutorAgent { charter: 5, scope: None, kind: None });
            row.value = fields;
            fact = w::Fact::Chip(row);
        } else if let w::Fact::ChipDetails(row) = fact {
            let mut row = row;
            let mut fields = row.value;
            fields.live_delegates = 0;
            row.value = fields;
            fact = w::Fact::ChipDetails(row);
        }
        rows.push(fact);
    }
    records::chip_from_rows(&rows)
}

fn message_offer() -> Box<[u8]> {
    let offer = w::Offered { act: w::ActKind::Message, admission: w::Admission::Allowed, effect: None };
    let mut writer = Writer::new(usize::try_from(offer.measure(&w::CEILINGS).expect("bounded fixture")).unwrap());
    offer.write(&w::CEILINGS, &mut writer).expect("offer fits");
    pieces(&[writer.finish()])
}

fn give(host: &mut Host, event: Event) -> Duties {
    let mut duties = Duties::default();
    host.event(event, &mut duties);
    let more = host.report(Report::Due);
    duties.asked.extend(more.asked);
    duties.close |= more.close;
    stored(host, duties)
}

fn stored(host: &mut Host, mut duties: Duties) -> Duties {
    let mut pending = std::collections::VecDeque::from(core::mem::take(&mut duties.asked));
    while let Some(request) = pending.pop_front() {
        if matches!(&request, Request::Save { .. } | Request::Erase { .. }) {
            pending.extend(host.report(Report::Heard(jig_client::Event::Stored)).asked);
        }
        duties.asked.push(request);
    }
    duties
}

fn no_box_writes(duties: &Duties) {
    assert!(duties.keep.is_none());
    assert!(duties.note.is_none());
    assert!(duties.asked.iter().all(|request| !matches!(request, Request::Save { .. } | Request::Erase { .. })));
}

fn typed(host: &mut Host, words: &[u8]) {
    give(host, Event::Typed { value: words.into() });
}

fn key_words(host: &mut Host, words: &str) {
    let mut echoed = String::from_utf8(host.words().to_vec()).expect("UTF-8 composer");
    host.frame();
    for character in words.chars() {
        empty(&host.report(Report::Key(Key::Char(character))));
        echoed.push(character);
        assert!(text(host).contains(&format!("❯ {echoed}")), "composer must echo {echoed:?}");
    }
}

#[test]
fn no_project_composer_accepts_commands() {
    let (mut host, _, _) = signed_host(false);
    key_words(&mut host, "/");
    let frame = text(&mut host);
    for command in ["/theme", "/help", "/quit", "Close temper"] {
        assert!(frame.contains(command), "offered command list: {command}\n{frame}");
    }
    key_words(&mut host, "quit");
    assert!(text(&mut host).contains("❯ /quit"));
    assert!(host.report(Report::Key(Key::Enter)).close, "/quit must close from the launchpad");
    assert!(host.words().is_empty(), "closing clears the command composer");
    for (words, complete) in [("/q", false), ("/q", true), ("/qu", true), ("/exit", false)] {
        let (mut host, _, _) = signed_host(false);
        key_words(&mut host, words);
        if complete {
            host.frame();
            empty(&host.report(Report::Key(Key::Tab)));
            assert_eq!(host.words(), b"/quit", "Tab completes the listed closing command");
        }
        assert!(host.report(Report::Key(Key::Enter)).close, "{words} must close from the launchpad");
        assert!(host.words().is_empty(), "closing clears the command composer");
    }
    for words in ["/ex", "/exi"] {
        let (mut host, _, _) = signed_host(false);
        key_words(&mut host, words);
        assert!(!text(&mut host).contains("Close temper"), "an alias prefix draws no list");
        host.frame();
        empty(&host.report(Report::Key(Key::Tab)));
        assert_eq!(host.words(), words.as_bytes(), "Tab never completes the hidden alias");
        empty(&host.report(Report::Key(Key::Enter)));
        assert_eq!(
            host.state().notice(),
            Some(&temper_client_tui::Notice::Unknown { words: words.as_bytes().into() }),
            "an alias prefix is unknown"
        );
        assert!(host.words().is_empty(), "unknown commands clear the composer");
        assert!(!text(&mut host).contains("Close temper"), "an unknown command draws no list");
    }
    for words in ["/theme", "/help", "/zz", "hello", "q", "/"] {
        no_project_keys(words);
    }
    no_project_lifecycle();
}

#[test]
fn a_command_prefix_moves_and_acts_only_on_matching_rows() {
    for keys in [&[][..], &[Key::Down, Key::Down, Key::Up][..]] {
        let mut host = left_off_host();
        key_words(&mut host, "/w");
        for key in keys {
            empty(&host.report(Report::Key(key.clone())));
            assert_command_focus(&mut host, "/web");
        }
        empty(&host.report(Report::Key(Key::Tab)));
        assert_eq!(host.words(), b"/web");
    }
    let mut host = left_off_host();
    key_words(&mut host, "/w");
    assert_command_focus(&mut host, "/web");
    assert!(host.report(Report::Key(Key::Enter)).open.is_some());
    assert_eq!(host.root.pages().listing(), None);
    assert_eq!(host.words(), b"");
}

fn assert_command_focus(host: &mut Host, command: &str) {
    let frame = text(host);
    assert!(frame.lines().any(|line| line == "❯ /w"), "the composer keeps focus\n{frame}");
    assert!(frame.lines().any(|line| line.starts_with(&format!("❯ {command} "))), "active {command}\n{frame}");
}

fn no_project_lifecycle() {
    for signing_out in [false, true] {
        let (mut host, me, _) = signed_host(false);
        let revision = host.state().revision();
        let written = host.state().box_written();
        key_words(&mut host, "/he");
        assert!(host.state().revision() > revision, "typing redraws the TUI-owned composer");
        assert_eq!(host.state().box_written(), written, "typing preserves the editor's write count");
        assert!(host.state().field().is_empty(), "commands stay separate from sign-in text");
        let revision = host.state().revision();
        empty(&host.report(Report::Due));
        assert_eq!(host.state().revision(), revision, "an unchanged live link preserves the composer");
        assert_eq!(host.words(), b"/he");
        if signing_out {
            host.report(Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::SignedOut }));
            host.frame();
            empty(&host.report(Report::Key(Key::Char('q'))));
            assert_eq!(host.state().field(), b"q", "sign-in typing uses its own field");
            assert_eq!(host.state().command_words(), b"/he", "sign-out keeps command words");
            assert_eq!(host.state().box_written(), written);
        } else {
            delivery(&mut host, me, &w::DeliveryValue::Me(launchpad_me(true)));
            assert_eq!(host.root.pages().address(), &Address::Home { project: 3 });
            assert_eq!(host.words(), b"/he", "navigation carries words into the project composer");
            assert!(text(&mut host).contains("❯ /he"));
            assert!(host.state().command_words().is_empty(), "navigation clears the no-project composer");
            assert!(host.state().box_written() > written);
        }
    }
}

#[test]
fn keys_typed_during_the_file_sign_in_stay_in_the_box() {
    for (front, first) in [(true, "Welcome. Set temper up"), (false, "Connecting to 127.0.0.1:8367")] {
        let mut host = host();
        let start = start_local(&mut host, front, true, None, None);
        assert!(start.local);
        assert!(text(&mut host).contains(first));
        empty(&host.report(Report::Key(Key::Char('x'))));
        assert!(text(&mut host).contains("❯ x"), "first frame, front {front}");
        assert_eq!((host.state().field()).len(), 0);
        let signing = host.report(Report::Local { link: Some(local_link("127.0.0.1:8367", LOCAL_SECRET)) });
        let exchange = local_exchange(&signing);
        assert_eq!(signing.asked.len(), 1, "only the sign-in request");
        empty(&host.report(Report::Key(Key::Enter)));
        assert!(text(&mut host).contains("Still signing in"));
        assert_eq!(host.words(), b"x");
        let duties = reply(&mut host, exchange, sign_in_bytes(&signed_in_answer()));
        admit(&mut host, duties);
        assert_eq!(host.words(), b"x", "the sign-in's link change keeps words");
        empty(&host.report(Report::Key(Key::Enter)));
        assert_eq!(host.words(), b"x", "Enter before the hello keeps words");
        assert!(text(&mut host).contains("Still signing in"));
        let hello = hello_for_me(&host, launchpad_me(false));
        let duties =
            host.report(Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::Record(hello) }));
        let duties = admit(&mut host, duties);
        let me = watch(&duties, &w::Subject::Me);
        assert_eq!(host.words(), b"x", "no project keeps words");
        assert!(text(&mut host).contains("❯ x"));
        let duties = delivery(&mut host, me, &w::DeliveryValue::Me(launchpad_me(true)));
        admit(&mut host, duties);
        assert_eq!(host.root.pages().address(), &Address::Home { project: 3 });
        assert_eq!(host.root.pages().chats().expect("Home composer").words.as_ref(), b"x");
        assert!(text(&mut host).contains("❯ x"));
        let duties = host.report(Report::Key(Key::Enter));
        let duties = admit(&mut host, duties);
        let (_, work) = copy_start::one_start(&duties);
        assert_eq!(work.words.as_ref(), b"x");
    }
}

#[test]
fn local_commands_run_before_sign_in() {
    for front in [false, true] {
        for (row, command) in ["/theme", "/help", "/log"].into_iter().enumerate() {
            if command == "/log" && !front {
                continue;
            }
            for send in [false, true] {
                let mut host = host();
                assert!(start_local(&mut host, front, true, None, None).local);
                assert!(temper_client_tui::landing(&host.root));
                if front {
                    host.report(Report::Stage(BoxStage::Fetching { done: 1, total: None }));
                }
                let duties = startup_command(&mut host, command, row, send);
                empty(&duties);
                assert_eq!(host.words(), b"", "{command} (send={send}, front={front}) must clear the box");
                assert_eq!(host.state().field(), b"");
                match command {
                    "/theme" => check_startup_theme(&mut host),
                    "/help" => check_startup_help(&mut host, front),
                    "/log" => {
                        let frame = text(&mut host);
                        assert!(frame.lines().any(|line| line.trim() == "/log"));
                        assert!(frame.contains("Nothing yet."));
                        empty(&startup_command(&mut host, command, row, send));
                        assert_eq!(host.words(), b"", "closing the log must clear the box");
                        let frame = text(&mut host);
                        assert!(!frame.lines().any(|line| line.trim() == "/log"));
                        assert!(!frame.contains("Nothing yet."));
                    }
                    _ => unreachable!("startup command"),
                }
            }
        }
    }
}

fn startup_command(host: &mut Host, command: &str, row: usize, send: bool) -> Duties {
    if send {
        typed(host, command.as_bytes());
        return give(host, Event::Send);
    }
    key_words(host, "/");
    assert!(has_option(host, command.as_bytes()), "{command} must be offered");
    for _ in 0..row {
        empty(&host.report(Report::Key(Key::Down)));
    }
    host.report(Report::Key(Key::Enter))
}

fn check_startup_theme(host: &mut Host) {
    use temper_client_tui::theme::{THEME_KEY, ThemeChoice};
    assert!(host.state().theme_list());
    host.frame();
    for _ in 0..2 {
        empty(&host.report(Report::Key(Key::Down)));
    }
    let duties = host.report(Report::Key(Key::Enter));
    let [Request::Save { records }] = duties.asked.as_slice() else {
        panic!("one theme saved: {:?}", duties.asked);
    };
    assert_eq!(records.as_slice(), &[jig_client::Record { key: THEME_KEY.into(), bytes: b"dark".as_slice().into() }]);
    assert_eq!(host.state().theme_choice(), ThemeChoice::Dark);
    assert!(!host.state().theme_list());
    assert!(text(host).contains("Theme: dark."));
}

fn check_startup_help(host: &mut Host, front: bool) {
    assert_eq!(host.root.pages().notes(), &[terminal::Note::Help]);
    let frame = text(host);
    let commands: Vec<_> = frame
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            line.starts_with('/').then_some(line)
        })
        .collect();
    let expected = if front {
        &[
            "/theme  Auto, light or dark",
            "/help   Commands and keys",
            "/log    The box's recent log",
            "/quit   Close temper and stop the box",
        ][..]
    } else {
        &["/theme  Auto, light or dark", "/help   Commands and keys", "/quit   Close temper"][..]
    };
    assert_eq!(commands, expected, "{frame}");
}

#[test]
fn quit_before_sign_in_closes_or_stops_the_box() {
    use crate::host::Stop;
    for (front, stage) in
        [(false, BoxStage::Finding), (true, BoxStage::Fetching { done: 1, total: None }), (true, BoxStage::Running)]
    {
        for (command, send) in [("/quit", false), ("/quit", true), ("/exit", true)] {
            let mut host = host();
            assert!(start_local(&mut host, front, true, None, None).local);
            if front {
                host.report(Report::Stage(stage.clone()));
            }
            let duties = startup_command(&mut host, command, if front { 3 } else { 2 }, send);
            assert_eq!(duties.close, !front, "{stage:?}: {command} (send={send})");
            assert_eq!(duties.stop, front.then_some(Stop::First), "{stage:?}: {command} (send={send})");
            assert!(!host.state().quitting());
            if front {
                assert_eq!(host.state().box_stage(), &BoxStage::Stopping);
            }
        }
    }
}

#[test]
fn other_words_wait_for_sign_in() {
    for (front, words) in
        [(false, "/log"), (false, "/new"), (false, "/x"), (true, "/web"), (true, "/sign-in"), (true, "/theme x")]
    {
        let mut host = host();
        assert!(start_local(&mut host, front, true, None, None).local);
        if front {
            host.report(Report::Stage(BoxStage::Running));
        }
        host.frame();
        empty(&host.report(Report::Key(Key::Paste(words.as_bytes().into()))));
        assert!(text(&mut host).contains(&format!("❯ {words}")));
        assert_eq!(host.event_of(&Key::Enter), Some(Event::Send), "{words} must have no menu row");
        let written = host.state().box_written();
        empty(&host.report(Report::Key(Key::Enter)));
        assert_eq!(host.words(), words.as_bytes());
        assert_eq!(host.state().box_written(), written);
        assert_eq!(host.state().notice(), Some(&temper_client_tui::Notice::SigningIn));
        assert_eq!(host.root.pages().notes(), &[]);
        assert!(text(&mut host).contains("Still signing in"));
    }
}

#[test]
fn a_box_set_up_before_starts_then_leaves_the_screen_at_me() {
    for projects in [false, true] {
        let mut host = host();
        let start = host.report(Report::Start(Start {
            working: Box::default(),
            set_up: true,
            box_log: b"/srv/temper/box/logs/box.log".as_slice().into(),
            site: Box::default(),
            front: true,
            size: Size { columns: 80, rows: 24 },
            scheme: Some(Scheme::Dark),
            background: None,
            plain: false,
            version: Box::default(),
            boxed: true,
            address: temper_client_tui::Origin::Http("127.0.0.1:8367".parse().expect("fixture socket")),
            local: true,
            kept: Vec::new(),
            credential: None,
            note: None,
            project: None,
        }));
        assert!(start.local);
        assert!(text(&mut host).contains("Starting temper"));
        empty(&give(&mut host, Event::Log));
        assert!(text(&mut host).contains("Nothing yet."));
        empty(&host.report(Report::Key(Key::Char('a'))));
        assert!(text(&mut host).contains("❯ a"));
        empty(&host.report(Report::Key(Key::Enter)));
        assert_eq!(host.words(), b"a");
        assert!(text(&mut host).contains("Still signing in"));
        let signing = host.report(Report::Local { link: Some(local_link("127.0.0.1:8367", LOCAL_SECRET)) });
        host.report(Report::Stage(BoxStage::Running));
        assert!(text(&mut host).contains("temper starting…"));
        let duties = reply(&mut host, local_exchange(&signing), sign_in_bytes(&signed_in_answer()));
        admit(&mut host, duties);
        assert!(text(&mut host).contains("✓ temper started"));
        assert!(text(&mut host).contains("▸ Signing in…"));
        let hello = hello_for_me(&host, launchpad_me(projects));
        let duties =
            host.report(Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::Record(hello) }));
        let duties = admit(&mut host, duties);
        let _ = duties;
        assert!(!text(&mut host).contains("Starting temper"));
        let drawn = text(&mut host);
        assert!(!drawn.contains("Starting temper"), "{drawn}");
        assert_eq!(host.words(), b"a");
        if projects {
            assert_eq!(host.root.pages().address(), &Address::Home { project: 3 });
            assert!(!drawn.contains("Welcome. Set temper up"));
        } else {
            assert!(drawn.contains("Welcome. Set temper up"), "{drawn}");
        }
        host.report(Report::Heard(jig_client::Event::StreamGone));
        host.report(Report::Heard(jig_client::Event::Unwatch { handle: root::pages::me_handle() }));
        host.report(Report::Resize(Size { columns: 79, rows: 24 }));
        assert!(host.root.pages().me(host.root.client()).is_none());
        assert!(!text(&mut host).contains("Starting temper"), "never returns after losing me");
    }
}

fn no_project_keys(words: &str) {
    let (mut host, _, _) = signed_host(false);
    key_words(&mut host, words);
    let written = host.state().box_written();
    let duties = host.report(Report::Key(if words == "/" { Key::Escape } else { Key::Enter }));
    empty(&duties);
    match words {
        "/theme" => {
            assert!(host.state().theme_list());
            host.frame();
            host.report(Report::Key(Key::Down));
            let duties = host.report(Report::Key(Key::Enter));
            assert!(matches!(duties.asked.as_slice(), [Request::Save { .. }]));
            empty(&host.report(Report::Heard(jig_client::Event::Stored)));
            assert_eq!(host.root.pages().look().theme, Theme::Light);
        }
        "/help" => {
            assert_eq!(host.root.pages().notes().last(), Some(&terminal::Note::Help));
            assert!(text(&mut host).contains("/quit"), "help must render its commands");
        }
        "/zz" => {
            assert_eq!(
                host.state().notice(),
                Some(&temper_client_tui::Notice::Unknown { words: b"/zz".as_slice().into() })
            );
            assert!(text(&mut host).contains("Unknown command /zz · /help lists them"));
        }
        "hello" | "q" => {
            assert_eq!(host.words(), words.as_bytes(), "ordinary words send nothing");
            assert_eq!(host.state().box_written(), written);
        }
        "/" => assert!(!text(&mut host).contains("Close temper"), "Escape dismisses the list"),
        _ => unreachable!("named composer case"),
    }
    if words.starts_with('/') {
        assert!(host.words().is_empty(), "command execution and Escape clear the composer");
        assert!(host.state().box_written() > written);
        assert!(text(&mut host).contains("❯ / for commands"));
        key_words(&mut host, "/he");
        host.frame();
        empty(&host.report(Report::Key(Key::Tab)));
        assert_eq!(host.words(), b"/help", "Tab completes into the same composer");
        assert!(text(&mut host).contains("❯ /help"));
    }
    host.frame();
    assert!(host.report(Report::Key(Key::Control(b'c'))).close, "Ctrl+C closes anywhere");
}

#[test]
fn a_notice_stands_six_seconds_and_a_newer_replaces_it() {
    use temper_client_tui::Notice;
    const LOADING_TICK: Duration = Duration::from_secs(1);
    let deadline_with_loading = |host: &Host, since: Time, notice_end| {
        let tick = Some(since.saturating_add(LOADING_TICK));
        skein_lib::earliest(root::next_deadline(&host.root), skein_lib::earliest(tick, notice_end))
    };
    let mut host = started_launchpad();
    let started = host.env.now;
    let lifetime = Duration::from_secs(6);
    let first = Notice::Unknown { words: b"/qiut".as_slice().into() };
    let end = started.saturating_add(lifetime);
    typed(&mut host, b"/qiut");
    empty(&give(&mut host, Event::Send));
    assert_eq!(host.state().notice(), Some(&first));
    assert_eq!(host.notice_end, Some(end));
    assert_eq!(host.deadline(), deadline_with_loading(&host, started, Some(end)));
    assert_eq!((host.words()).len(), 0);
    assert_eq!((host.root.pages().notes()).len(), 0);
    assert!(host.root.pages().listing().is_none());
    let frame = text(&mut host);
    let line = frame.lines().find(|line| line.contains("Unknown command /qiut")).expect("quiet notice");
    assert!(line.contains("● Live"), "notice and link share the quiet line");
    assert_eq!(frame.matches("Unknown command").count(), 1);
    host.frame();
    empty(&host.report(Report::Key(Key::Char('x'))));
    assert_eq!(host.state().notice(), Some(&first), "a key leaves the notice");
    typed(&mut host, b"");
    give(&mut host, Event::Send);
    assert_eq!(host.state().notice(), Some(&first), "a send leaves the notice");
    let replaced = started.saturating_add(Duration::from_secs(3));
    host.clocks(replaced, Wall::from_nanos(replaced.as_nanos()));
    host.report(Report::Due);
    assert_eq!(host.state().notice(), Some(&first), "a due before the end leaves it");
    typed(&mut host, b"/other");
    give(&mut host, Event::Send);
    let second = Notice::Unknown { words: b"/other".as_slice().into() };
    let later = replaced.saturating_add(lifetime);
    assert_eq!(host.state().notice(), Some(&second));
    assert_eq!(host.notice_end, Some(later));
    assert_eq!(host.deadline(), deadline_with_loading(&host, replaced, Some(later)));
    host.clocks(end, Wall::from_nanos(end.as_nanos()));
    host.report(Report::Due);
    assert_eq!(host.state().notice(), Some(&second), "the replaced end cannot lower it");
    host.clocks(later, Wall::from_nanos(later.as_nanos()));
    host.report(Report::Due);
    assert_eq!(host.state().notice(), None);
    assert_eq!(host.notice_end, None);
    assert_eq!(host.deadline(), deadline_with_loading(&host, later, None));
    assert!(!text(&mut host).contains("Unknown command"));
    // With no background retry pending, the notice itself is the next deadline.
    let (mut quiet, _, _) = signed_host(false);
    typed(&mut quiet, b"/zz");
    give(&mut quiet, Event::Send);
    assert_eq!(quiet.deadline(), Some(Time::ZERO.saturating_add(lifetime)));
    for (words, seconds) in [(b"/zy".as_slice(), 6), (b"/zz".as_slice(), 7)] {
        let mut host = started_launchpad();
        let end = host.env.now.saturating_add(Duration::from_secs(seconds));
        typed(&mut host, words);
        give(&mut host, Event::Send);
        assert_eq!(host.state().notice(), Some(&Notice::Unknown { words: words.into() }));
        assert_eq!((host.words()).len(), 0);
        assert_eq!((host.root.pages().notes()).len(), 0);
        host.clocks(end, Wall::from_nanos(end.as_nanos()));
        host.report(Report::Due);
        assert_eq!(host.state().notice(), None, "at and past the end");
    }
}

fn sent_ask(duties: &Duties) -> Vec<(skein_lib::Token, w::Ask)> {
    duties
        .asked
        .iter()
        .filter_map(|request| {
            if let Request::Exchange { exchange, message: Message::Request(bytes), .. } = request {
                let request = w::Keyed::decode(&w::CEILINGS, &mut Reader::new(bytes)).expect("request");
                if request.owner == w::Owner::Jig {
                    return Some((
                        *exchange,
                        w::Ask::decode(&w::CEILINGS, &mut Reader::new(request.request.as_ref())).expect("ask"),
                    ));
                }
            }
            None
        })
        .collect()
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table holds the host's look, navigation and closing rules")]
fn the_host_goes_to_the_launchpad_and_follows_the_root() {
    let mut failures = Vec::new();
    for row in [
        "first project once",
        "project appears",
        "project lost",
        "dark look",
        "light look",
        "theme",
        "band",
        "neutral band",
        "boxed",
        "unboxed",
        "started copy chat",
        "show chat",
        "show ask",
        "show talk",
        "show without project",
        "new",
        "exit",
    ] {
        let (mut host, me, _) =
            signed_host_look(row != "project appears", (row == "band").then_some(BACKGROUND), row == "boxed");
        let passed = match row {
            "first project once" => {
                let before = host.state().focus();
                delivery(&mut host, me, &w::DeliveryValue::Me(launchpad_me(true)));
                host.root.pages().address() == &Address::Home { project: 3 } && host.state().focus() == before
            }
            "project appears" => {
                let stayed = host.root.pages().address() == &Address::Inbox { filter: root::address::Filter::ALL };
                delivery(&mut host, me, &w::DeliveryValue::Me(launchpad_me(true)));
                stayed && host.root.pages().address() == &Address::Home { project: 3 }
            }
            "project lost" => {
                delivery(&mut host, me, &w::DeliveryValue::Me(launchpad_me(false)));
                let inbox = host.root.pages().address() == &Address::Inbox { filter: root::address::Filter::ALL };
                let mut next = launchpad_me(true);
                let mut reader = Reader::new(&next.projects);
                let _ = skein_codec::piece::split(&mut reader).expect("first project");
                let project = skein_codec::piece::split(&mut reader).expect("second project").expect("project");
                next.projects = pieces(&[project]);
                delivery(&mut host, me, &w::DeliveryValue::Me(next));
                inbox && host.root.pages().address() == &Address::Home { project: 5 }
            }
            "dark look" | "light look" => {
                let mut host = self::host();
                let light = row == "light look";
                host.report(Report::Start(Start {
                    working: Box::default(),
                    set_up: false,
                    box_log: Box::default(),
                    site: Box::default(),
                    front: false,
                    size: Size { columns: 80, rows: 24 },
                    scheme: Some(if light { Scheme::Light } else { Scheme::Dark }),
                    background: None,
                    plain: false,
                    version: Box::default(),
                    boxed: false,
                    address: temper_client_tui::Origin::Http("127.0.0.1:8367".parse().expect("fixture socket")),
                    local: false,
                    kept: vec![],
                    credential: None,
                    note: None,
                    project: None,
                }));
                let look = host.root.pages().look();
                look.terminal
                    && look.theme == if light { Theme::Light } else { Theme::Dark }
                    && look.font == Font::DejaVu
                    && !look.night.on()
            }
            "theme" => {
                typed(&mut host, b"/theme");
                give(&mut host, Event::Send);
                host.frame();
                host.report(Report::Key(Key::Down));
                host.report(Report::Key(Key::Enter));
                let palette = temper_client_tui::theme::palette(Scheme::Light);
                let light = host.root.pages().look().theme == Theme::Light;
                let frame = host.frame();
                light
                    && (0..frame.size().rows)
                        .filter_map(|row| frame.row(row))
                        .flatten()
                        .any(|cell| palette.iter().any(|(_, colour)| cell.paint.fore == Some(*colour)))
            }
            "band" | "neutral band" => {
                let back =
                    Some(if row == "band" { BAND } else { temper_client_tui::theme::neutral_band(Scheme::Dark) });
                let prompt = "❯ Person words";
                person_chat(&mut host);
                let frame = host.frame();
                (0..frame.size().rows).filter_map(|row| frame.row(row)).any(|cells| {
                    cells.windows(prompt.chars().count()).any(|cells| {
                        let [mark, words @ ..] = cells else { unreachable!("the prompt has a mark") };
                        cells.iter().map(|cell| cell.glyph).eq(prompt.chars())
                            && mark.paint.fore == Some(ACCENT)
                            && mark.paint.bold
                            && mark.paint.back == back
                            && words.iter().all(|cell| cell.paint.back == back && cell.paint.fore.is_none())
                    })
                })
            }
            "boxed" | "unboxed" => host.state().boxed() == (row == "boxed"),
            "started copy chat" => {
                typed(&mut host, b"Please help");
                let duties = give(&mut host, Event::Send);
                let (exchange, _) = copy_start::one_start(&duties);
                let before = host.state().focus();
                let duties = copy_start::answer(&mut host, exchange, copy_start::started());
                host.root.pages().address() == &Address::Chat { task: NEWEST }
                    && host.state().focus() > before
                    && duties.asked.iter().any(|request| {
                        if let Request::Exchange { message, .. } = request {
                            !openings(message).is_empty()
                        } else {
                            false
                        }
                    })
            }
            "show without project" => {
                let (mut host, _, _) = signed_host(false);
                let before = host.state().focus();
                host.out.push(root::Request::Show { address: Address::Accounts, replace: false });
                host.report(Report::Due);
                host.root.pages().address() == &Address::Inbox { filter: root::address::Filter::ALL }
                    && host.state().focus() == before
            }
            "show chat" | "show ask" | "show talk" => {
                let address = match row {
                    "show chat" => Address::Chat { task: 9 },
                    "show ask" => Address::Ask { project: 5 },
                    "show talk" => Address::Talk { project: 5, task: 9 },
                    _ => unreachable!("named navigation row"),
                };
                host.out.push(root::Request::Show { address: address.clone(), replace: true });
                let before = host.state().focus();
                host.report(Report::Due);
                host.root.pages().address()
                    == &if row == "show chat" || row == "show talk" { address } else { Address::Home { project: 5 } }
                    && host.state().focus() > before
            }
            "new" => {
                host.step(root::Event::Went { place: Place::Address(Address::Chat { task: 9 }) });
                host.report(Report::Due);
                give(&mut host, Event::Command { command: Command::New });
                host.root.pages().address() == &Address::Home { project: 3 }
            }
            "exit" => {
                let duties = give(&mut host, Event::Command { command: Command::Exit });
                duties.close && duties.asked.is_empty() && host.root.pages().look().terminal
            }
            _ => unreachable!("named row"),
        };
        if !passed {
            failures.push(row);
        }
    }
    assert!(failures.is_empty(), "host rows: {failures:?}");
}

pub(crate) const FIRST_PROJECT: u32 = 1;
pub(crate) const SECOND_PROJECT: u32 = 2;
const ABSENT_PROJECT: u32 = 7;

fn project_host(kept: Option<u32>) -> (Host, u64, Duties) {
    signed_host_with(launchpad_me_with(&[FIRST_PROJECT, SECOND_PROJECT]), None, false, Wall::EPOCH, kept)
}

fn show_page(host: &mut Host, address: Address) -> Duties {
    host.out.push(root::Request::Show { address, replace: true });
    host.report(Report::Due)
}

#[test]
fn the_launchpad_opens_on_the_kept_project_if_named() {
    for (kept, project) in
        [(Some(SECOND_PROJECT), SECOND_PROJECT), (Some(ABSENT_PROJECT), FIRST_PROJECT), (None, FIRST_PROJECT)]
    {
        let (host, _, _) = project_host(kept);
        assert_eq!(host.root.pages().address(), &Address::Home { project }, "kept {kept:?}");
    }
}

#[test]
fn the_launchpad_uses_the_last_visit_after_project_loss() {
    let (mut host, me, _) = project_host(None);
    show_page(&mut host, Address::Talk { project: SECOND_PROJECT, task: NEWEST });
    delivery(&mut host, me, &w::DeliveryValue::Me(launchpad_me_with(&[FIRST_PROJECT])));
    let reset = host.root.pages().address().clone();
    delivery(&mut host, me, &w::DeliveryValue::Me(launchpad_me_with(&[FIRST_PROJECT, SECOND_PROJECT])));
    assert_eq!(
        (reset, host.root.pages().address()),
        (Address::Inbox { filter: root::address::Filter::ALL }, &Address::Home { project: SECOND_PROJECT }),
    );
}

#[test]
fn visits_follow_the_launchpad_chat_and_talk_on_screen() {
    let (mut host, _, initial) = project_host(None);
    let opening = show_page(&mut host, Address::Chat { task: NEWEST });
    let task_watch = watch(&opening, &w::Subject::Task(w::SubjectTask { task: NEWEST }));
    let mut task = records::task_record();
    task.project = SECOND_PROJECT;
    task.chip = chat_chip(NEWEST, b"Newest");
    let chat = delivery(&mut host, task_watch, &w::DeliveryValue::Task(Box::new(task)));
    let idle = host.report(Report::Due);
    let showing_role = show_page(&mut host, Address::Talk { project: FIRST_PROJECT, task: NEWEST });
    assert_eq!(
        [initial.visited, opening.visited, chat.visited, idle.visited, showing_role.visited],
        [Some(FIRST_PROJECT), None, Some(SECOND_PROJECT), None, Some(FIRST_PROJECT)],
    );
}

#[test]
fn opening_on_the_kept_project_does_not_visit_again() {
    let (_, _, duties) = project_host(Some(SECOND_PROJECT));
    assert_eq!(duties.visited, None);
}

#[test]
fn the_welcome_and_sign_in_do_not_visit_projects() {
    for front in [false, true] {
        let mut host = host();
        // Supply a page behind either the sign-in or the front's welcome.
        start_local(&mut host, front, front, None, None);
        let duties = show_page(&mut host, Address::Talk { project: SECOND_PROJECT, task: NEWEST });
        assert_eq!(duties.visited, None, "front {front}");
    }
}

#[derive(Clone, Copy, Debug)]
enum LaunchAt {
    Home,
    Aside,
    NewChat,
}

#[derive(Debug)]
enum LaunchWant {
    Copy,
    Started { label: u32, words: &'static [u8], from: Address },
    Place(ComposerPlace),
    Unknown,
    Reply,
    Opened,
}

#[test]
fn the_launchpad_takes_its_own_words() {
    for (words, at, want) in [
        (b"/draft Plan raft".as_slice(), LaunchAt::Home, LaunchWant::Unknown),
        (b"/draft", LaunchAt::Home, LaunchWant::Unknown),
        (b"/d", LaunchAt::Home, LaunchWant::Unknown),
        (b"/", LaunchAt::Home, LaunchWant::Place(ComposerPlace::Ask)),
        (b"/ask", LaunchAt::Home, LaunchWant::Place(ComposerPlace::Ask)),
        (b"/a", LaunchAt::Home, LaunchWant::Place(ComposerPlace::Ask)),
        (b"/web", LaunchAt::Home, LaunchWant::Opened),
        (
            b"/ask Please help",
            LaunchAt::Home,
            LaunchWant::Started { label: 7, words: b"Please help", from: Address::Home { project: 3 } },
        ),
        (
            b"/ask What landed?",
            LaunchAt::NewChat,
            LaunchWant::Started { label: 7, words: b"What landed?", from: Address::Home { project: 3 } },
        ),
        (b"/chats 1", LaunchAt::Home, LaunchWant::Copy),
        (b"/chats 9", LaunchAt::Home, LaunchWant::Copy),
        (b"/new hello", LaunchAt::Home, LaunchWant::Copy),
        (b"/tell The export button is grey", LaunchAt::Home, LaunchWant::Copy),
        (b"Use a comma", LaunchAt::Aside, LaunchWant::Reply),
    ] {
        let aside = matches!(at, LaunchAt::Aside);
        let mut host = if aside { waiting_at(false) } else { one_chat_host() };
        if matches!(at, LaunchAt::NewChat) {
            host.went(Address::NewChat);
            let duties = host.report(Report::Due);
            admit(&mut host, duties);
        }
        let object = aside.then(|| shared_question(&host));
        if let Some(object) = object {
            host.tell(Told::Walk { first: NeedTarget::Object(object) });
            give(&mut host, Event::Aside { object });
        }
        typed(&mut host, words);
        let duties = give(&mut host, Event::Send);
        match want {
            LaunchWant::Copy => assert_eq!(copy_start::one_start(&duties).1.words.as_ref(), words),
            LaunchWant::Started { label, words: expected, from } => {
                assert_eq!(host.root.pages().address(), &from, "{words:?}");
                assert_eq!(host.state().notice(), None, "{words:?}");
                let mut duties = admit(&mut host, duties);
                if sent_ask(&duties).is_empty() {
                    // Returning from New Chat can fill the exchange slots with page reads.
                    host.clocks(
                        host.env.now.saturating_add(host.env.limits.client.domain.backoff.first),
                        host.env.wall,
                    );
                    let more = host.report(Report::Due);
                    duties.asked.extend(admit(&mut host, more).asked);
                }
                let asks = sent_ask(&duties);
                let [(exchange, w::Ask::Create(create))] = asks.as_slice() else {
                    panic!("{at:?}, {words:?}: {asks:?}")
                };
                let mut reader = Reader::new(create.tasks.as_ref());
                let bytes = skein_codec::piece::split(&mut reader).expect("task piece").expect("created task");
                let task = w::NewTask::decode(&w::CEILINGS, &mut Reader::new(&bytes)).expect("new task");
                assert_eq!((create.project, task.label, task.spec.words.as_ref()), (3, label, expected), "{words:?}");
                reply(&mut host, *exchange, created_bytes(NEWEST));
                assert_eq!(host.root.pages().address(), &Address::Chat { task: NEWEST }, "started chat opened");
                assert!(host.words().is_empty(), "started chat box cleared");
            }
            LaunchWant::Place(command) => {
                assert!(host.words().is_empty(), "{words:?}");
                assert_eq!(host.state().place(), Some(command), "{words:?}");
            }
            LaunchWant::Unknown => {
                assert!(duties.asked.is_empty(), "the removed command starts nothing");
                assert_eq!(host.root.pages().address(), &Address::Home { project: 3 });
                assert_eq!(host.state().place(), None);
                assert_eq!(host.state().notice(), Some(&temper_client_tui::Notice::Unknown { words: words.into() }));
            }
            LaunchWant::Opened => {
                assert_eq!(duties.open.as_deref(), Some(b"http://127.0.0.1:8367/Project".as_slice()));
                assert_eq!((host.words()).len(), 0);
            }
            LaunchWant::Reply => {
                let object = object.expect("aside question");
                let answered =
                    host.root.pages().needs().answered(Wall::EPOCH, root::pages::needs::ANSWERED_ON_HOME, Some(3));
                assert!(
                    answered.iter().any(|line| line.subject == root::pages::needs::Subject::Object(object)
                        && line.label == root::pages::needs::Label::Reply(b"Use a comma".as_slice().into())),
                    "reply words reach card"
                );
                assert!(
                    host.state().walk().is_some_and(|walk| walk.shown(&NeedTarget::Object(object))),
                    "answered need marked shown"
                );
                assert_eq!((host.words()).len(), 0);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct ReplySlot {
    exchange: skein_lib::Token,
    member: Option<u16>,
}
impl ReplySlot {
    fn report(self, message: Box<[u8]>) -> Report {
        self.answer(Some(message))
    }

    fn answer(self, message: Option<Box<[u8]>>) -> Report {
        let event = if let Some(member) = self.member {
            let part = w::BatchReply { member, reply: message };
            let mut writer = Writer::new(
                usize::try_from(part.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
                    .expect("part size"),
            );
            part.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("part bytes");
            jig_client::Event::Part { exchange: self.exchange, message: writer.finish() }
        } else if let Some(message) = message {
            jig_client::Event::Reply { exchange: self.exchange, message }
        } else {
            jig_client::Event::Lost { exchange: self.exchange }
        };
        Report::Heard(event)
    }
}
fn batch_members(bytes: &[u8]) -> Vec<(u16, Message)> {
    let batch = w::Batch::decode(&w::CEILINGS, &mut Reader::new(bytes)).expect("batch");
    batch
        .members
        .into_boxed()
        .into_vec()
        .into_iter()
        .enumerate()
        .map(|(place, record)| {
            let mut writer = Writer::new(
                usize::try_from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture") - 1)
                    .expect("member size"),
            );
            let message = match record {
                w::Member::Read(record) => {
                    record.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("read");
                    Message::Read(writer.finish())
                }
                w::Member::Open(record) => {
                    record.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("open");
                    Message::Watch(writer.finish())
                }
                w::Member::Close(record) => {
                    record.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("close");
                    Message::Unwatch(writer.finish())
                }
            };
            (u16::try_from(place).expect("member"), message)
        })
        .collect()
}
fn reply_slot(host: &mut Host, slot: ReplySlot, bytes: Box<[u8]>) -> Duties {
    host.report(slot.report(bytes))
}

fn wanted_read(message: &Message, wanted: &str) -> bool {
    if let Message::Read(bytes) = message {
        let owned = w::Owned::decode(&w::CEILINGS, &mut Reader::new(bytes)).expect("read envelope");
        if owned.owner == w::Owner::Jig {
            let read = w::Read::decode(&w::CEILINGS, &mut Reader::new(owned.record.as_ref())).expect("read");
            if wanted == "updates" && matches!(&read, w::Read::Inbox(read) if read.group == w::InboxReadGroup::Updates)
            {
                return true;
            }
            if matches!(
                (&read, wanted),
                (w::Read::Inbox(_), "inbox")
                    | (w::Read::Question(_), "question")
                    | (w::Read::Activity(_), "activity")
                    | (w::Read::Notes(_), "notes")
                    | (w::Read::Proposal(_), "proposal")
                    | (w::Read::Tasks(_), "closed chats")
            ) {
                return true;
            }
        }
    }
    false
}
fn read_exchange(duties: &Duties, wanted: &str) -> ReplySlot {
    for request in &duties.asked {
        if let Request::Exchange { exchange, message, .. } = request {
            if wanted_read(message, wanted) {
                return ReplySlot { exchange: *exchange, member: None };
            }
            if let Message::Batch(bytes) = message {
                for (member, message) in batch_members(bytes) {
                    if wanted_read(&message, wanted) {
                        return ReplySlot { exchange: *exchange, member: Some(member) };
                    }
                }
            }
        }
    }
    panic!("fixture read {wanted}: {:?}", duties.asked)
}

fn read_reply(host: &mut Host, exchange: ReplySlot, value: &w::ReadValue) -> Duties {
    let answer = read_value(value);
    let mut writer = Writer::new(usize::try_from(answer.measure(&w::CEILINGS).unwrap()).unwrap());
    answer.write(&w::CEILINGS, &mut writer).expect("answer fits");
    reply_slot(host, exchange, writer.finish())
}

fn read_value(value: &w::ReadValue) -> w::ReadAnswer {
    let mut writer = Writer::new(
        usize::try_from(value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            .expect("read size"),
    );
    value.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("read fits");
    w::ReadAnswer::Value(w::Owned {
        owner: w::Owner::Jig,
        version: jig_client_protocol_wire::VERSION,
        record: writer.finish(),
    })
}

#[test]
fn reply_keys_send_choices_or_keep_the_composer() {
    for (case, typed_words, keys, message, typed_aside, aside, kept) in [
        ("menu", b"".as_slice(), &[Key::Enter][..], Some(b"Move it at once".as_slice()), false, false, b"".as_slice()),
        ("menu two", b"", &[Key::Down, Key::Enter][..], Some(b"Side by side"), false, false, b""),
        ("menu else", b"", &[Key::Down, Key::Down, Key::Enter][..], None, false, true, b""),
        ("number one", b"1", &[Key::Enter][..], Some(b"Move it at once"), false, false, b""),
        ("number two", b"2", &[Key::Enter][..], Some(b"Side by side"), false, false, b""),
        ("number else", b"3", &[Key::Enter][..], None, false, true, b""),
        ("words", b"my own words", &[Key::Enter][..], Some(b"my own words"), true, true, b""),
        ("not a number", b"1 ", &[Key::Enter][..], Some(b"1 "), true, true, b""),
        ("out of range", b"4", &[Key::Enter][..], Some(b"4"), true, true, b""),
        ("leading zero", b"01", &[Key::Enter][..], Some(b"01"), true, true, b""),
        ("escape", b"", &[Key::Escape][..], None, false, true, b""),
        ("escape number", b"2", &[Key::Escape][..], None, false, true, b"2"),
        ("escaped number sent", b"2", &[Key::Escape, Key::Enter][..], Some(b"2"), false, true, b""),
        ("erased words", b"x", &[Key::Backspace][..], None, true, true, b""),
        ("erased number", b"2", &[Key::Backspace, Key::Enter][..], Some(b"Move it at once"), false, false, b""),
        ("edited number", b"2x", &[Key::Backspace, Key::Enter][..], Some(b"2"), true, true, b""),
    ] {
        let mut host = reply_host();
        host.report(Report::Key(Key::Paste(typed_words.into())));
        host.frame();
        assert_eq!(host.words(), typed_words, "{case}: typed words before Enter");
        if keys.first() == Some(&Key::Escape) {
            assert_eq!(host.event_of(&Key::Escape), Some(Event::ReplyAside { turn: REPLY_TURN }), "{case}");
        }
        let key_event = host.event_of(&Key::Enter);
        let number_event = temper_client_tui::reply_number(&host.view, typed_words);
        let before = host.state().box_written();
        assert_eq!(host.state().reply_aside(), typed_aside.then_some(REPLY_TURN), "{case}: aside on typing");
        let mut duties = Duties::default();
        for key in keys {
            duties = host.report(Report::Key(key.clone()));
            host.frame();
        }
        let duties = stored(&mut host, duties);
        let asks = sent_ask(&duties);
        if let Some(words) = message {
            let [(_, w::Ask::Message(sent))] = asks.as_slice() else {
                panic!("{case}: {asks:?}; key={key_event:?}; number={number_event:?}; words={:?}", host.words())
            };
            assert_eq!((sent.task, sent.words.as_ref()), (7, words), "{case}: choice words, not the number");
            assert!(host.state().box_written() > before, "{case}: box write advances");
        } else {
            assert!(asks.is_empty(), "{case}: no send");
        }
        assert_eq!(host.state().reply_aside(), aside.then_some(REPLY_TURN), "{case}");
        assert_eq!(host.words(), kept, "{case}: composer");
        if aside {
            host.frame();
            assert_eq!(temper_client_tui::reply_number(&host.view, b"1"), None, "{case}: set aside");
        }
    }
}

const HANDOFF_WORDS: &[u8] = b"Help me add a landing rule.\nRequire two reviews on main.";

fn handoff_host() -> Host {
    let reply = [b"Here you go:\n```chat\n", HANDOFF_WORDS, b"\n```"].concat();
    reply_host_with_text(None, &reply, true)
}

#[test]
fn chat_handoff_opens_the_launchpad_box_with_unsent_words() {
    for input in [b"".as_slice(), b"1"] {
        let mut host = handoff_host();
        host.report(Report::Key(Key::Paste(input.into())));
        host.frame();
        let duties = host.report(Report::Key(Key::Enter));
        no_box_writes(&duties);
        let asks = sent_ask(&duties);
        assert!(asks.is_empty(), "the hand-off sent {asks:?}");
        assert_eq!(host.root.pages().address(), &Address::Home { project: 3 });
        assert_eq!(host.words(), HANDOFF_WORDS);
        assert!(host.root.pages().chats().unwrap().start.is_none());
    }
}

#[test]
fn chat_handoff_can_be_set_aside_without_sending() {
    for (input, key, kept) in [
        (b"2".as_slice(), Some(Key::Enter), b"".as_slice()),
        (b"", Some(Key::Escape), b""),
        (b"My own words", None, b"My own words"),
    ] {
        let mut host = handoff_host();
        no_box_writes(&host.report(Report::Key(Key::Paste(input.into()))));
        host.frame();
        if let Some(key) = key {
            no_box_writes(&host.report(Report::Key(key)));
            host.frame();
        }
        assert_eq!(host.root.pages().address(), &Address::Chat { task: 7 });
        assert_eq!(host.state().reply_aside(), Some(REPLY_TURN));
        assert_eq!(host.words(), kept);
        assert_eq!(temper_client_tui::reply_number(&host.view, b"1"), None);
    }
}

fn waiting_host() -> Host {
    waiting_at(true)
}

fn shared_question(host: &Host) -> jig_client::contract::ObjectKey {
    let prompts = temper_client_view::shared::need_prompts(&host.root, host.view.words().view());
    let NeedTarget::Object(object) = prompts.first().expect("fixture question").target else {
        panic!("a question has an object key");
    };
    object
}

fn inbox_subject(window: u32, project: Option<u32>, cards: bool) -> w::Subject {
    let mut parts = List::with_capacity(1);
    if cards {
        parts
            .push(w::PartAsk {
                owner: w::Family { number: temper_client_protocol_wire::FORGE },
                version: temper_client_protocol_wire::CLIENT_VERSION,
                kind: temper_client_protocol_wire::NEED_PART,
            })
            .unwrap();
    }
    w::Subject::Inbox(w::SubjectInbox { window, project, parts })
}

fn deliver_waiting_inbox(host: &mut Host, watches: &Duties, chat: bool, value: &w::DeliveryValue) -> Duties {
    let window = host.root.pages().inbox().expect("waiting inbox").window;
    let cards = watch(watches, &inbox_subject(window, (!chat).then_some(3), true));
    let mut duties = if chat {
        let rows = host.env.limits.client.domain.rows;
        let standing = watch(watches, &inbox_subject(rows, None, false));
        delivery(host, standing, value)
    } else {
        Duties::default()
    };
    duties.asked.extend(delivery(host, cards, value).asked);
    duties
}

fn waiting_at(chat: bool) -> Host {
    waiting_with_copy(chat, None)
}

fn waiting_with_copy(chat: bool, copy_answer: Option<&temper_client_protocol_wire::v1::CopyAnswer>) -> Host {
    let (mut host, _, mut watches) = signed_host(true);
    // The fixture supplies the terminal look so event rows isolate event translation.
    host.step(root::Event::LookKept { look: terminal::Look { terminal: true, ..terminal::Look::default() } });
    if !chat {
        host.step(root::Event::Went { place: Place::Address(Address::Home { project: 3 }) });
    }
    let duties = host.report(Report::Due);
    watches.asked.extend(admit(&mut host, duties).asked);
    if chat {
        host.step(root::Event::Went { place: Place::Address(Address::Chat { task: 7 }) });
    }
    let duties = host.report(Report::Due);
    let duties = admit(&mut host, duties);
    watches.asked.extend(duties.asked);
    if !chat {
        host.clocks(Time::from_nanos(host.env.limits.client.domain.backoff.first.as_nanos()), Wall::EPOCH);
        let duties = host.report(Report::Due);
        watches.asked.extend(admit(&mut host, duties).asked);
    }
    let task_watch = chat.then(|| watch(&watches, &w::Subject::Task(w::SubjectTask { task: 7 })));
    let duties = if let Some(task_watch) = task_watch {
        let mut task = records::task_record();
        task.project = 3;
        task.acts = message_offer();
        task.chip = records::owner_chip_record(
            w::ChipPhase::Active(w::ChipPhaseActive { value: w::RunStage::Idle }),
            w::Phase::Active,
        );
        task.waits_on = w::WaitsOn::Party(w::WaitsOnParty {
            whom: w::Whom::Person(w::WhomPerson { value: 7 }),
            entries: 1,
            task: 7,
            kind: w::WaitedFor::Question,
        });
        delivery(&mut host, task_watch, &w::DeliveryValue::Task(Box::new(task)))
    } else {
        Duties::default()
    };
    let duties = admit(&mut host, duties);
    watches.asked.extend(duties.asked);
    let entry = w::InboxEntry {
        parts: if chat { List::with_capacity(0) } else { List::from_boxed(Box::new([w::RowPart::Unknown])) },
        card: (!chat).then_some(w::Card::LeftOff),
        projects: List::with_capacity(0),
        reply: None,
        task: records::stored_link_record(),
        project: Some(3),
        object: w::InboxObject::Question(w::InboxObjectQuestion { message: 7 }),
        activity: None,
        at: None,
        bound: None,
        unread: None,
        cursor: records::live_inbox_cursor_record(),
    };
    let mut writer = Writer::new(
        usize::try_from(entry.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            .expect("entry size"),
    );
    entry.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("entry fits");
    let entries = pieces(&[writer.finish()]);
    let mut inbox = records::owner_inbox_record();
    inbox.party = 7;
    if !chat {
        inbox.needs = entries.clone();
        inbox.cached_needs = 1;
        inbox.updates = Box::default();
    }
    let duties = deliver_waiting_inbox(&mut host, &watches, chat, &w::DeliveryValue::Inbox(inbox));
    let duties = admit_watches(&mut host, duties);
    let duties = if chat {
        let query = read_exchange(&duties, "inbox");
        let page = w::InboxPage { selection: None, cut: false, rows: entries, before: None, after: None };
        let duties = read_reply(&mut host, query, &w::ReadValue::Inbox(page));
        admit_watches(&mut host, duties)
    } else {
        duties
    };
    let query = read_exchange(&duties, "question");
    let mut question = records::read_wire_question();
    question.words = w::DocumentText {
        bytes: b"Which?\nChoice: Comma (recommended)\nChoice: Semicolon".as_slice().into(),
        cut: false,
    };
    let offered = w::Offered { act: w::ActKind::Answer, admission: w::Admission::Allowed, effect: None };
    let mut writer = Writer::new(
        usize::try_from(offered.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            .expect("offer size"),
    );
    offered.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("offer fits");
    question.acts = pieces(&[writer.finish()]);
    read_reply(&mut host, query, &w::ReadValue::Question(question));
    if let Some(answer) = copy_answer {
        let copy = copy::copy_watch(&watches, 7);
        let arrived = copy::copy_delivery(&mut host, copy, answer);
        admit(&mut host, arrived);
    }
    if !chat {
        finish_launchpad_wait(&mut host);
    }
    host
}

// Watch terminals free credit for the fixture's reads, whose values it supplies separately.
fn admit_watches(host: &mut Host, mut duties: Duties) -> Duties {
    let mut pending = std::collections::VecDeque::from(core::mem::take(&mut duties.asked));
    while let Some(request) = pending.pop_front() {
        if let Request::Exchange { exchange, message: Message::Batch(bytes), .. } = &request {
            let mut finished = true;
            for (member, message) in batch_members(bytes) {
                if matches!(message, Message::Read(_)) {
                    finished = false;
                    continue;
                }
                let single = Request::Exchange { exchange: *exchange, credential: None, message };
                let Some(Report::Heard(jig_client::Event::Reply { message, .. })) = background_single(&single) else {
                    panic!("watch reply")
                };
                pending
                    .extend(host.report(ReplySlot { exchange: *exchange, member: Some(member) }.report(message)).asked);
            }
            if finished {
                pending.extend(host.report(Report::Heard(jig_client::Event::Done { exchange: *exchange })).asked);
            }
        } else if matches!(
            &request,
            Request::Exchange { message: Message::Watch(_) | Message::Unwatch(_), .. }
                | Request::Save { .. }
                | Request::Erase { .. }
        ) {
            for report in background_reply(&request) {
                pending.extend(host.report(report).asked);
            }
        }
        duties.asked.push(request);
    }
    duties
}

fn admit(host: &mut Host, duties: Duties) -> Duties {
    admit_with(host, duties, false)
}

fn admit_with(host: &mut Host, mut duties: Duties, projects: bool) -> Duties {
    let mut pending = std::collections::VecDeque::from(core::mem::take(&mut duties.asked));
    while let Some(request) = pending.pop_front() {
        for report in background_reply_with(&request, projects) {
            pending.extend(host.report(report).asked);
        }
        duties.asked.push(request);
    }
    duties
}

pub(crate) fn background_reply(request: &Request) -> Vec<Report> {
    background_reply_with(request, false)
}

fn background_reply_with(request: &Request, projects: bool) -> Vec<Report> {
    if let Request::Exchange { exchange, message: Message::Batch(bytes), .. } = request {
        let mut reports = Vec::new();
        for (member, message) in batch_members(bytes) {
            let reply =
                background_single_with(&Request::Exchange { exchange: *exchange, credential: None, message }, projects)
                    .expect("batch member reply");
            let Report::Heard(jig_client::Event::Reply { message, .. }) = reply else { panic!("member reply") };
            reports.push(ReplySlot { exchange: *exchange, member: Some(member) }.report(message));
        }
        reports.push(Report::Heard(jig_client::Event::Done { exchange: *exchange }));
        reports
    } else {
        background_single_with(request, projects).into_iter().collect()
    }
}
fn background_single(request: &Request) -> Option<Report> {
    background_single_with(request, false)
}

fn background_single_with(request: &Request, projects: bool) -> Option<Report> {
    let Request::Exchange { exchange, message, .. } = request else {
        return matches!(request, Request::Save { .. } | Request::Erase { .. })
            .then_some(Report::Heard(jig_client::Event::Stored));
    };
    let read = if projects && let Some(answer) = project_answer(message) {
        answer
    } else if let Message::Read(bytes) = message
        && let owned = w::Owned::decode(&w::CEILINGS, &mut Reader::new(bytes)).expect("read envelope")
        && owned.owner != w::Owner::Jig
        && let envelope =
            w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(owned.record.as_ref())).expect("family read")
        && matches!(temper_client_protocol_wire::decode_reading(envelope.record.as_ref(), &temper_client_protocol_wire::v1::CEILINGS).as_ref().map(|record| &record.read), Some(temper_client_protocol_wire::v1::Read::Setting(setting)) if setting.kind == 7)
    {
        use temper_client_protocol_wire::{self as wire, v1 as f};
        let record = wire::setting_answer(&f::SettingAnswer {
            areas_from: None,
            combine_from: None,
            files: List::with_capacity(0),
            revision: None,
            value: None,
            stock: None,
            inactive: List::with_capacity(0),
        });
        w::ReadAnswer::Value(w::Owned { owner: owned.owner.clone(), version: wire::CLIENT_VERSION, record })
    } else {
        w::ReadAnswer::None(w::ReadAnswerNone { value: w::ReadNone::Unknown })
    };
    let size = match message {
        Message::Watch(_) => {
            w::OpenAnswer::Admitted.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")
        }
        Message::Unwatch(_) => {
            w::CloseAnswer::Closed.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")
        }
        Message::Read(_) => read.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
        Message::Batch(_)
        | Message::Authorize(_)
        | Message::LinkAsk(_)
        | Message::ApprovalAsk(_)
        | Message::ApprovalRead(_)
        | Message::ApprovalDecide(_)
        | Message::Request(_)
        | Message::StreamGone(_)
        | Message::SignInLink(_)
        | Message::SignInApproval(_)
        | Message::SignInService
        | Message::SignOut => return None,
    };
    let mut writer = Writer::new(usize::try_from(size).expect("answer size"));
    match message {
        Message::Watch(_) => {
            w::OpenAnswer::Admitted.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("watch admitted");
        }
        Message::Unwatch(_) => {
            w::CloseAnswer::Closed.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("watch closed");
        }
        Message::Read(_) => read.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("read answer"),
        Message::Batch(_)
        | Message::Authorize(_)
        | Message::LinkAsk(_)
        | Message::ApprovalAsk(_)
        | Message::ApprovalRead(_)
        | Message::ApprovalDecide(_)
        | Message::Request(_)
        | Message::StreamGone(_)
        | Message::SignInLink(_)
        | Message::SignInApproval(_)
        | Message::SignInService
        | Message::SignOut => unreachable!("background answer"),
    }
    Some(Report::Heard(jig_client::Event::Reply { exchange: *exchange, message: writer.finish() }))
}

fn project_answer(message: &Message) -> Option<w::ReadAnswer> {
    let Message::Read(bytes) = message else { return None };
    let owned = w::Owned::decode(&w::CEILINGS, &mut Reader::new(bytes)).unwrap();
    if owned.owner != w::Owner::Jig {
        return None;
    }
    let w::Read::Project(read) = w::Read::decode(&w::CEILINGS, &mut Reader::new(&owned.record)).unwrap() else {
        return None;
    };
    let mut project = records::owner_project_record();
    project.number = read.project;
    Some(read_value(&w::ReadValue::Project(project)))
}

fn created_bytes(task: u64) -> Box<[u8]> {
    let outcome = w::DocumentOutcome::Created(w::OutcomeCreated { first: task, last: task, given: None });
    let outcome = w::Outcome::Document(w::OutcomeDocument { value: outcome });
    final_bytes(&w::Final::Done(w::Done { outcome }))
}

fn final_bytes(answer: &w::Final) -> Box<[u8]> {
    let mut writer = Writer::new(
        usize::try_from(answer.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            .expect("final size"),
    );
    answer.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("final fits");
    keyed_bytes(w::Owned { owner: w::Owner::Jig, version: jig_client_protocol_wire::VERSION, record: writer.finish() })
}

fn keyed_bytes(document: w::Owned) -> Box<[u8]> {
    let answer = w::KeyedAnswer::FinalAnswer(document);
    let mut writer = Writer::new(
        usize::try_from(answer.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            .expect("answer size"),
    );
    answer.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("answer fits");
    writer.finish()
}

fn hello_for_me(host: &Host, me: w::Me) -> Box<[u8]> {
    hello_for_owners(host.env.limits.client.domain.owners, me)
}

fn hello_for_owners(owners: &[jig_client::Spoken], me: w::Me) -> Box<[u8]> {
    opened_stream(owners, me, [7; 16], Duration::from_secs(30))
}

fn opened_stream(owners: &[jig_client::Spoken], me: w::Me, stream: [u8; 16], heartbeat: Duration) -> Box<[u8]> {
    let mut served = List::with_capacity(u32::try_from(owners.len() + 1).expect("owner count"));
    served
        .push(w::Served {
            owner: w::Owner::Jig,
            first: jig_client_protocol_wire::VERSION,
            last: jig_client_protocol_wire::VERSION,
        })
        .expect("Jig owner");
    let mut layouts = Vec::new();
    for owner in owners {
        layouts.push(jig_client_test_records::family_layout(owner.family, owner.layout));
        let family = w::Family { number: owner.family };
        served
            .push(w::Served { owner: w::Owner::Family(family), first: owner.version, last: owner.version })
            .expect("family owner");
    }
    stream_bytes(&jig_client_test_records::opened_with_layouts(w::Hello { stream, served, heartbeat }, me, &layouts))
}

enum FrontAct {
    Key(Key),
    Event(Event),
    Send(&'static [u8]),
    Line(temper_client_tui::BoxLine),
}

enum FrontWant {
    Quit { close: bool, asking: bool },
    Stop,
    Log { shown: bool, unknown: Option<&'static [u8]> },
    Line(temper_client_tui::BoxLine),
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table checks the front’s quit, command and box-line rules")]
fn in_front_quitting_asks_while_work_runs() {
    use temper_client_tui::{BoxLine, BoxState, Told};
    let close = || FrontAct::Key(Key::Control(b'c'));
    let asked = || FrontWant::Quit { close: false, asking: true };
    let closed = || FrontWant::Quit { close: true, asking: false };
    let mut rows = vec![
        ("bare working", false, true, vec![(close(), closed())]),
        ("front idle", true, false, vec![(close(), FrontWant::Stop)]),
        ("ask twice", true, true, vec![(close(), asked()), (close(), FrontWant::Stop)]),
        ("quit", true, true, vec![(FrontAct::Send(b"/quit"), asked()), (FrontAct::Send(b"/quit"), FrontWant::Stop)]),
        ("exit alias", true, true, vec![(FrontAct::Send(b"/exit"), asked())]),
        (
            "stay",
            true,
            true,
            vec![
                (close(), asked()),
                (FrontAct::Event(Event::Stay), FrontWant::Quit { close: false, asking: false }),
                (close(), asked()),
            ],
        ),
        ("stop", true, true, vec![(close(), asked()), (FrontAct::Event(Event::Stop), FrontWant::Stop)]),
    ];
    let gave_up = BoxLine::GaveUp { step: b"forge".as_slice().into() };
    rows.push((
        "given up",
        true,
        true,
        vec![(FrontAct::Line(gave_up.clone()), FrontWant::Line(gave_up)), (close(), FrontWant::Stop)],
    ));
    for (name, front, words) in [
        ("log", true, b"/log".as_slice()),
        ("log begun", true, b"/lo"),
        ("bare log", false, b"/log"),
        ("bare log begun", false, b"/lo"),
    ] {
        let mut steps = vec![(
            FrontAct::Send(words),
            FrontWant::Log { shown: front, unknown: if front { None } else { Some(words) } },
        )];
        if front {
            for shown in [false, true] {
                steps.push((FrontAct::Send(words), FrontWant::Log { shown, unknown: None }));
            }
        }
        rows.push((name, front, true, steps));
    }
    let printed = local_link("127.0.0.1:8367", FRESH_SECRET);
    for (name, line) in [
        ("link", BoxLine::Link { url: printed }),
        ("box log", BoxLine::Log { line: b"recent".as_slice().into() }),
        ("restarting", BoxLine::Restarting { step: b"forge".as_slice().into() }),
        ("running", BoxLine::Running { step: b"forge".as_slice().into() }),
        ("gave-up", BoxLine::GaveUp { step: b"forge".as_slice().into() }),
    ] {
        rows.push((name, true, true, vec![(FrontAct::Line(line.clone()), FrontWant::Line(line))]));
    }
    let mut failures = Vec::new();
    for (name, front, running, steps) in rows {
        let mut host = if running { home_host(true) } else { signed_host(true).0 };
        if front {
            host.tell(Told::Front { set_up: false, box_log: Box::default(), site: b"fabrig.ai".as_slice().into() });
            host.report(Report::Stage(BoxStage::Running));
        }
        // Running must clear a known restart, rather than leave an already running box alone.
        host.report(Report::Front(BoxLine::Restarting { step: b"forge".as_slice().into() }));
        for (act, want) in steps {
            let duties = match act {
                FrontAct::Key(key) => host.report(Report::Key(key)),
                FrontAct::Event(event) => give(&mut host, event),
                FrontAct::Send(words) => {
                    typed(&mut host, words);
                    give(&mut host, Event::Send)
                }
                FrontAct::Line(line) => host.report(Report::Front(line)),
            };
            let passed = match want {
                FrontWant::Quit { close, asking } => {
                    duties.close == close && duties.stop.is_none() && host.state().quitting() == asking
                }
                FrontWant::Stop => {
                    duties.stop == Some(crate::host::Stop::First)
                        && !duties.close
                        && host.state().box_stage() == &BoxStage::Stopping
                        && !host.state().quitting()
                }
                FrontWant::Log { shown, unknown } => {
                    duties.asked.is_empty()
                        && !duties.close
                        && host.state().log_shown() == shown
                        && host.state().notice()
                            == unknown.map(|words| temper_client_tui::Notice::Unknown { words: words.into() }).as_ref()
                        && host.words().is_empty()
                }
                FrontWant::Line(line) => {
                    !duties.close
                        && match line {
                            BoxLine::Link { url } => host.state().printed() == Some(&url),
                            BoxLine::Log { line } => {
                                host.state().box_lines().collect::<Vec<_>>() == vec![line.as_ref()]
                            }
                            BoxLine::Restarting { step } => {
                                host.state().box_state() == BoxState::Restarting { step: &step }
                            }
                            BoxLine::Starting { name } => {
                                host.state().box_state() == BoxState::Starting { name: &name }
                            }
                            BoxLine::Started { .. } | BoxLine::Dormant { .. } | BoxLine::Running { .. } => {
                                host.state().box_state() == BoxState::Running
                            }
                            BoxLine::GaveUp { step } => host.state().box_state() == BoxState::GaveUp { step: &step },
                        }
                }
            };
            if !passed {
                failures.push(name);
            }
        }
    }
    assert!(failures.is_empty(), "front rows: {failures:?}");
}

#[path = "tests/quit.rs"]
mod quit;

#[test]
fn front_stages_wait_for_an_asked_end_and_quits_stop_twice() {
    use crate::host::Stop;
    let settings = settings();
    let ended = BoxStage::Ended { end: BoxEnd::Exited { code: 0 } };
    for stage in [
        BoxStage::Finding,
        BoxStage::Fetching { done: 7, total: None },
        BoxStage::Fetching { done: 7, total: Some(10) },
        BoxStage::Starting,
        BoxStage::Running,
        BoxStage::Stopping,
        BoxStage::Failed { why: b"cannot fetch".as_slice().into() },
        ended.clone(),
        BoxStage::Ended { end: BoxEnd::Killed { signal: 9 } },
    ] {
        for command in [false, true] {
            let mut host = Host::new(&settings, 7, Time::ZERO, Wall::EPOCH);
            let duties = host.report(Report::Start(Start {
                working: Box::default(),
                set_up: true,
                box_log: Box::default(),
                site: Box::default(),
                front: true,
                size: Size { columns: 80, rows: 24 },
                scheme: Some(Scheme::Dark),
                background: None,
                plain: false,
                version: Box::default(),
                address: temper_client_tui::Origin::Http("127.0.0.1:8367".parse().expect("fixture socket")),
                local: true,
                boxed: false,
                kept: Vec::new(),
                credential: None,
                note: None,
                project: None,
            }));
            assert!(duties.local && duties.asked.is_empty());
            assert!(host.state().front());
            assert_eq!(host.state().box_stage(), &BoxStage::Finding);
            let duties = host.report(Report::Stage(stage.clone()));
            assert!(!duties.close, "an unasked end stays open");
            assert_eq!(host.state().box_stage(), &stage);
            let quit = |host: &mut Host| {
                if command {
                    typed(host, b"/quit");
                    give(host, Event::Send)
                } else {
                    host.report(Report::Key(Key::Control(b'c')))
                }
            };
            let first = quit(&mut host);
            if matches!(stage, BoxStage::Ended { .. }) {
                assert!(first.close && first.stop.is_none());
                continue;
            }
            assert_eq!(
                first.stop,
                Some(if stage == BoxStage::Stopping { Stop::Second } else { Stop::First }),
                "{stage:?}, /quit={command}"
            );
            assert!(!first.close);
            // Failed is terminal for the displayed stage, but the host still waits on its stop duty.
            if !matches!(stage, BoxStage::Failed { .. }) {
                assert_eq!(host.state().box_stage(), &BoxStage::Stopping);
            }
            let second = quit(&mut host);
            assert_eq!(second.stop, Some(Stop::Second));
            assert!(!second.close);
            assert!(host.report(Report::Stage(ended.clone())).close);
        }
    }
}

fn working_chip(task: u64, title: &[u8]) -> w::Chip {
    chat_chip_stage(task, title, w::RunStage::Due)
}

pub(crate) fn home_host(running: bool) -> Host {
    launchpad_with_rows(&home_tasks(running))
}

fn one_chat_host() -> Host {
    let mut tasks = home_tasks(false);
    let mut reader = Reader::new(&tasks.rows);
    skein_codec::piece::split(&mut reader).expect("older chat");
    let newest = skein_codec::piece::split(&mut reader).expect("newest chat").expect("one chat");
    tasks.rows = pieces(&[newest]);
    launchpad_with_rows(&tasks)
}

fn launchpad_with_rows(tasks: &w::Tasks) -> Host {
    watched_home(tasks).0
}

fn watched_home(tasks: &w::Tasks) -> (Host, u64) {
    let (host, live, _) = observed_home(tasks, false);
    (host, live)
}

fn observed_home(tasks: &w::Tasks, answer_projects: bool) -> (Host, u64, Duties) {
    observe_home(Some(tasks), answer_projects, true)
}

fn observe_home(tasks: Option<&w::Tasks>, answer_projects: bool, answer_needs: bool) -> (Host, u64, Duties) {
    // A project may still offer goal templates; the Status tab must not open a goals-only watch.
    let me = launchpad_me_with_goal_template(&[3, 5], answer_projects);
    let (mut host, duties) = signed_host_pending(me, None, false, Wall::EPOCH, None);
    let mut duties = admit_with(&mut host, duties, answer_projects);
    // The first wave can fill the exchange slots; give its watch retry a turn.
    host.clocks(Time::from_nanos(host.env.limits.client.domain.backoff.first.as_nanos()), Wall::EPOCH);
    let again = host.report(Report::Due);
    duties.asked.extend(admit_with(&mut host, again, answer_projects).asked);
    let subject = home_subject(&duties);
    // Navigation replaces the rail's watch; rows go to the current page's watch.
    if let Some(tasks) = tasks {
        for _ in 0..host.env.limits.client.domain.watches {
            let watched = watch(&duties, &subject);
            let arrived = delivery(&mut host, watched, &w::DeliveryValue::Tasks(tasks.clone()));
            duties.asked.extend(admit_with(&mut host, arrived, answer_projects).asked);
            let chats = host.root.pages().chats().expect("launchpad chats");
            if chats.live(host.root.client()).is_some() {
                break;
            }
            let due = root::next_deadline(&host.root).expect("chat watch retry");
            host.clocks(due, Wall::EPOCH);
            let again = host.report(Report::Due);
            duties.asked.extend(admit_with(&mut host, again, answer_projects).asked);
        }
    }
    let live = watch(&duties, &subject);
    if answer_needs {
        let window = host.root.pages().inbox().expect("launchpad inbox").window;
        let inbox_watch = watch(&duties, &inbox_subject(window, Some(3), true));
        let arrived = delivery(&mut host, inbox_watch, &w::DeliveryValue::Inbox(back::project_inbox(false)));
        duties.asked.extend(admit_with(&mut host, arrived, answer_projects).asked);
    }
    if !answer_projects {
        // These fixtures exercise Home's rows after the incomplete start reads.
        host.clocks(host.env.now, Wall::from_nanos(START_WAIT.as_nanos()));
        host.draw();
        host.frame();
    }
    (host, live, duties)
}

fn deliver_brief(host: &mut Host, duties: &Duties) {
    let subject = root::forge::status::watch(3, &host.env.limits.forge).expect("status watch");
    back::family(host, back::family_watch(duties, &subject), brief_document());
}

fn brief_document() -> Box<[u8]> {
    use temper_client_protocol_wire::{self as wire, v1 as f};
    let status = f::ProjectStatus {
        project: 3,
        landed: 1,
        main: 1,
        last_landed: Some(1),
        last_main: Some(1),
        read: None,
        read_main: 0,
        writing: false,
        recent_main: List::with_capacity(0),
        writing_since: None,
        brief_deferred: false,
        status_agent: true,
        previous: Some(0),
        seen: 0,
        seen_main: 0,
        queued: 0,
        red: false,
        branch: b"main".as_slice().into(),
        unpaid: false,
        brief: Some(f::StatusBrief {
            points: List::from_boxed(Box::new([
                b"One change landed.".as_slice().into(),
                b"The CSV export landed.".as_slice().into(),
            ])),

            purposes: List::with_capacity(0),
            at: 1,
            landed: 1,
            main: 1,
            tones: List::with_capacity(0),
        }),
    };
    wire::project_status(&status)
}

pub(crate) fn home_tasks(running: bool) -> w::Tasks {
    let mut rows = Vec::new();
    for (task, title, activity) in [(OLDER, b"Older".as_slice(), 1), (NEWEST, b"Newest".as_slice(), 2)] {
        let mut row = records::task_line_record();
        row.chip = if running { working_chip(task, title) } else { chat_chip(task, title) };
        if running {
            row.waits_on = w::WaitsOn::Nothing;
        }
        row.project = 3;
        row.parts = skein_lib::List::from_boxed(Box::new([w::RowPart::Unknown, w::RowPart::Unknown]));
        row.last_activity = activity;
        row.ended_at = None;
        let row = row;
        let mut writer = Writer::new(
            usize::try_from(row.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
                .expect("chat size"),
        );
        row.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("chat fits");
        rows.push(writer.finish());
    }
    w::Tasks { live_tail: None, ended_mark: 0, rows: pieces(&rows), more: false }
}

fn tasks_with_parts(tasks: &w::Tasks, count: u32) -> w::Tasks {
    let mut tasks = tasks.clone();
    let mut reader = Reader::new(&tasks.rows);
    let mut rows = Vec::new();
    while let Some(bytes) = skein_codec::piece::split(&mut reader).expect("row piece") {
        let mut row = w::TaskLine::decode(&w::CEILINGS, &mut Reader::new(&bytes)).expect("row");
        row.parts = skein_lib::List::with_capacity(count);
        for _ in 0..count {
            row.parts.push(w::RowPart::Unknown).expect("part slot");
        }
        let row = row;
        let mut writer = Writer::new(
            row.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture").try_into().expect("row size"),
        );
        row.write(&jig_client_protocol_wire::CEILINGS, &mut writer).expect("row encodes");
        rows.push(writer.finish());
    }
    tasks.rows = pieces(&rows);
    tasks
}

pub(crate) fn home_subject(duties: &Duties) -> w::Subject {
    all_openings(duties)
        .into_iter()
        .find_map(|open| {
            if open.subject.owner != w::Owner::Jig {
                return None;
            }
            let subject =
                w::Subject::decode(&w::CEILINGS, &mut Reader::new(open.subject.record.as_ref())).expect("subject");
            matches!(&subject, w::Subject::Tasks(tasks) if tasks.query.label == Some(8)).then_some(subject)
        })
        .expect("launchpad's chats watch")
}

#[test]
fn the_terminal_control_o_cycles_the_pane() {
    use root::pages::chat::document::Mode;
    use skein_ui_screen_terminal::Decoder;

    let mut decoder = Decoder::new(1);
    let mut keys = skein_lib::Queue::with_capacity(1);
    decoder.read(b"\x0f", &mut keys);
    let key = keys.pop().expect("the terminal's Ctrl-o");
    let mut host = reply_host_draft(true);
    give(&mut host, Event::Act { act: Act::Mode { mode: Mode::Split } });
    for mode in [Mode::Draft, Mode::Chat, Mode::Split] {
        host.frame();
        assert_eq!(host.event_of(&key), Some(Event::Act { act: Act::Mode { mode } }));
        host.report(Report::Key(key.clone()));
        assert_eq!(host.root.pages().chat().expect("chat with a draft").mode, mode);
    }
}

#[test]
fn control_p_does_not_cycle_the_pane() {
    use root::pages::chat::document::Mode;

    let mut host = reply_host_draft(true);
    give(&mut host, Event::Act { act: Act::Mode { mode: Mode::Split } });
    host.frame();
    let key = Key::Control(b'p');
    assert!(!matches!(host.event_of(&key), Some(Event::Act { act: Act::Mode { .. } })));
    host.report(Report::Key(key));
    assert_eq!(host.root.pages().chat().expect("chat with a draft").mode, Mode::Split);
}

#[test]
fn pane_keys_preserve_words_and_choose_the_visible_mode() {
    use root::pages::chat::document::Mode;
    for (name, draft, writing, columns, mode, words, next) in [
        ("no pane", false, false, 80, Mode::Split, "", None),
        ("folded", true, false, 80, Mode::Chat, "", Some(Mode::Split)),
        ("writing", true, true, 80, Mode::Split, "", Some(Mode::Draft)),
        ("typed words", true, false, 80, Mode::Split, "my words", Some(Mode::Draft)),
        ("list", true, false, 80, Mode::Draft, "/", Some(Mode::Chat)),
        ("narrow folded", true, false, 79, Mode::Chat, "/", Some(Mode::Draft)),
        ("narrow split shown as all", true, false, 79, Mode::Split, "", Some(Mode::Chat)),
    ] {
        let mut host = reply_host_draft(draft && !writing);
        if writing {
            give(&mut host, Event::Act { act: Act::AddDraft });
        }
        give(&mut host, Event::Act { act: Act::Mode { mode } });
        host.report(Report::Resize(Size { columns, rows: 24 }));
        typed(&mut host, words.as_bytes());
        host.frame();
        let want = next.map(|mode| Event::Act { act: Act::Mode { mode } });
        assert_eq!(host.event_of(&Key::Control(b'o')), want, "{name}");
        host.report(Report::Key(Key::Control(b'o')));
        assert_eq!(host.root.pages().chat().unwrap().mode, next.unwrap_or(mode), "{name}");
        assert_eq!(host.words(), words.as_bytes(), "{name}: composer unchanged");
    }
}

#[test]
fn draft_is_unknown_even_on_ask_temper() {
    let mut host = reply_host_draft(true);
    typed(&mut host, b"/draft");
    host.frame();
    host.report(Report::Key(Key::Enter));
    assert!(text(&mut host).contains("Unknown command /draft · /help lists them"));
    let chat = host.root.pages().chat().unwrap();
    assert!(chat.draft.is_some());
    assert_eq!(chat.mode, root::pages::chat::document::Mode::Chat);
}

#[test]
fn a_pane_switch_changes_follow_and_starts_drafts_at_the_head() {
    use root::pages::chat::document::Mode;
    let mut host = reply_host_draft(true);
    for (before, after, columns, all) in [
        (Mode::Chat, Mode::Draft, 80, true),
        (Mode::Split, Mode::Draft, 80, true),
        (Mode::Draft, Mode::Chat, 80, false),
        (Mode::Draft, Mode::Split, 80, false),
        (Mode::Chat, Mode::Split, 79, true),
    ] {
        host.report(Report::Resize(Size { columns, rows: 24 }));
        give(&mut host, Event::Act { act: Act::Mode { mode: before } });
        host.frame();
        host.focus.scroll = 10;
        host.focus.follow = all;
        give(&mut host, Event::Act { act: Act::Mode { mode: after } });
        host.frame();
        assert_eq!(host.focus.follow, !all, "{before:?} -> {after:?}");
        if all {
            assert_eq!(host.focus.scroll, 0, "draft begins at its head");
        }
    }
}

#[test]
fn resizing_the_pane_starts_drafts_then_follows_the_chat() {
    let mut host = reply_host_draft(true);
    give(&mut host, Event::Act { act: Act::Mode { mode: root::pages::chat::document::Mode::Split } });
    host.report(Report::Resize(Size { columns: 80, rows: 24 }));
    host.frame();
    host.focus.scroll = 10;
    host.focus.follow = true;
    host.report(Report::Resize(Size { columns: 79, rows: 24 }));
    host.frame();
    assert_eq!(host.focus.scroll, 0, "resizing half to all starts at the head");
    assert!(!host.focus.follow);
    host.report(Report::Resize(Size { columns: 80, rows: 24 }));
    host.frame();
    assert!(host.focus.follow, "resizing back follows the conversation");
}

#[test]
fn start_gives_the_look_then_launchpad_once_but_a_theme_only_gives_the_look() {
    use core::mem::discriminant;
    let mut host = host();
    start(&mut host, None);
    let look = terminal::Look { terminal: true, ..terminal::Look::default() };
    assert_eq!(
        host.events.get(..3),
        Some(
            [
                discriminant(&root::Event::Start {
                    address: Address::Inbox { filter: root::address::Filter::ALL },
                    kept: List::with_capacity(0),
                    with: None,
                }),
                discriminant(&root::Event::LookKept { look }),
                discriminant(&root::Event::Launchpad),
            ]
            .as_slice()
        )
    );
    assert_eq!(host.events.iter().filter(|event| **event == discriminant(&root::Event::Launchpad)).count(), 1);
    host.events.clear();
    host.keep_theme(temper_client_tui::theme::ThemeChoice::Light, &mut Duties::default());
    assert_eq!(host.events, [discriminant(&root::Event::LookKept { look })]);
}

#[test]
fn down_and_enter_open_the_newest_chat_in_the_project() {
    let tasks = home_tasks(false);
    let mut host = launchpad_with_rows(&tasks);
    assert!(!text(&mut host).contains("/chats "));
    host.report(Report::Key(Key::Down));
    host.frame();
    assert_eq!(host.state().picked().map(|(row, _)| row), Some(Row::Chat { task: NEWEST }));
    host.report(Report::Key(Key::Enter));
    assert_eq!(host.root.pages().address(), &Address::Chat { task: NEWEST });
}
