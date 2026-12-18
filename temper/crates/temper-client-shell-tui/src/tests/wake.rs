//! The signed TUI host's wake (temper/docs/design/client/tui/README.md, 4).
use super::*;

const OLD_STREAM: [u8; 16] = [7; 16];
const NEW_STREAM: [u8; 16] = [8; 16];
const SLEEP: Duration = Duration::from_secs(2 * 60 * 60);
const AWAKE: Duration = Duration::from_secs(1);

fn foot(host: &mut Host, state: &str) {
    let frame = text(host);
    assert!(frame.lines().last().expect("bottom row").trim_start().starts_with(state), "{frame}");
}

fn clocks(host: &mut Host, elapsed: Duration, wall_elapsed: Duration) -> bool {
    let now = host.env.now.saturating_add(elapsed);
    let wall = Wall::from_nanos(host.env.wall.as_nanos() + wall_elapsed.as_nanos());
    host.sample_clocks(now, wall)
}

fn hello(host: &mut Host, stream: [u8; 16], heartbeat: Duration) -> Duties {
    let bytes = opened_stream(host.env.limits.client.domain.owners, launchpad_me(true), stream, heartbeat);
    host.report(Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::Record(bytes) }))
}

fn stream_duties(duties: &Duties) -> Vec<&Request> {
    duties.asked.iter().filter(|request| matches!(request, Request::CloseStream | Request::OpenStream { .. })).collect()
}

fn wake(host: &mut Host) {
    foot(host, "● Live");
    assert!(clocks(host, AWAKE, SLEEP), "the wall clock advanced two hours while monotonic advanced one second");
    let duties = host.report(Report::Wake);
    assert!(
        matches!(
            stream_duties(&duties).as_slice(),
            [Request::CloseStream, Request::OpenStream { replaces: Some(OLD_STREAM), .. }]
        ),
        "one close and one replacement in the wake's own report: {:?}",
        duties.asked
    );
    assert!(all_openings(&duties).is_empty(), "watches wait for the new hello");
    foot(host, "● Offline");
}

fn reopened(duties: &Duties, subject: &w::Subject, old_watch: u64) -> u64 {
    let new_watch = watch(duties, subject);
    assert_ne!(new_watch, old_watch);
    let open = all_openings(duties).into_iter().find(|open| open.watch == new_watch).expect("new watch");
    assert_eq!(open.stream, NEW_STREAM);
    assert_eq!(open.holds.map(|digest| digest.bytes), Some([0; 32]), "the delivered digest is named on reopen");
    new_watch
}

#[test]
fn a_wake_replaces_the_stream_and_reopens_a_chats_watches() {
    const BEFORE: &[u8] = b"Before sleep";
    const AFTER: &[u8] = b"After sleep";
    let (mut host, _, _, _) = back::answered_home();
    let (old_watch, _) = follow::open_chat(&mut host);
    let subject = w::Subject::Task(w::SubjectTask { task: follow::CHAT });
    let task = |title| w::DeliveryValue::Task(Box::new(close::task_with_title(follow::CHAT, title, false, None)));
    let delivered = delivery(&mut host, old_watch, &task(BEFORE));
    admit_with(&mut host, delivered, true);

    wake(&mut host);
    let replacement = hello(&mut host, NEW_STREAM, Duration::from_secs(30));
    assert!(
        replacement.asked.iter().any(|request| matches!(request, Request::Exchange { message: Message::Batch(_), .. }))
    );
    let duties = admit_with(&mut host, replacement, true);
    let watch = reopened(&duties, &subject, old_watch);
    foot(&mut host, "● Live");
    host.report(delivery_with_digest(watch, &task(AFTER), [1; 32]));
    let current = host.root.pages().chat().unwrap().task(host.root.client()).unwrap();
    assert_eq!(current.chip.title.bytes(), AFTER);
}

#[test]
fn a_wake_reopens_the_launchpads_chats_list() {
    let (mut host, chats, _, opening) = back::answered_home();
    let subject = home_subject(&opening);
    assert!(text(&mut host).contains("Newest"));

    wake(&mut host);
    let replacement = hello(&mut host, NEW_STREAM, Duration::from_secs(30));
    let replacement = admit_with(&mut host, replacement, true);
    let watch = reopened(&replacement, &subject, chats);
    host.report(delivery_with_digest(watch, &w::DeliveryValue::Tasks(back::empty_tasks()), [1; 32]));
    foot(&mut host, "● Live");
    assert!(!text(&mut host).contains("Newest"), "the old row was replaced");
}

#[test]
fn ordinary_clock_changes_leave_the_link_live() {
    const TOGETHER: Duration = Duration::from_secs(10 * 60);
    const BELOW: Duration = Duration::from_secs(60);
    const AT: Duration = Duration::from_secs(61);
    let (mut host, _, _, _) = back::answered_home();
    for (name, elapsed, wall) in [
        ("together", TOGETHER, Some(TOGETHER)),
        ("below the bound", AWAKE, Some(BELOW)),
        ("exactly at the bound", AWAKE, Some(AT)),
        ("wall clock stepped back", AWAKE, None),
    ] {
        let now = host.env.now.saturating_add(elapsed);
        let wall = wall.map_or(Wall::EPOCH, |span| Wall::from_nanos(host.env.wall.as_nanos() + span.as_nanos()));
        assert!(!host.sample_clocks(now, wall), "{name} is not a wake");
        // Input precedes normal monotonic deadlines, even after a long turn.
        let heard =
            host.report(Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::Heartbeat }));
        assert!(stream_duties(&heard).is_empty(), "{name}");
        assert!(stream_duties(&host.report(Report::Due)).is_empty(), "{name}");
        foot(&mut host, "● Live");
    }
}

#[test]
fn a_wake_uses_the_hellos_heartbeat_instead_of_the_default() {
    const HEARTBEAT: Duration = Duration::from_secs(2);
    const BOUND: Duration = HEARTBEAT.saturating_mul(2);
    let mut host = host();
    start(&mut host, Some(Secret::new(Box::new([7; 40]))));
    assert_eq!(host.root.client().silence_span(), Some(host.env.limits.client.domain.heartbeat.saturating_mul(2)));
    let duties = hello(&mut host, OLD_STREAM, HEARTBEAT);
    admit(&mut host, duties);
    assert!(!clocks(&mut host, Duration::ZERO, BOUND), "exactly twice the negotiated heartbeat");
    assert!(clocks(&mut host, Duration::ZERO, BOUND.saturating_add(Duration::from_nanos(1))));
    assert_eq!(stream_duties(&host.report(Report::Wake)).len(), 2);
}

#[test]
fn a_wall_jump_without_a_stream_does_not_ask_for_one() {
    let mut signed_out = host();
    start(&mut signed_out, None);
    assert!(!clocks(&mut signed_out, AWAKE, SLEEP), "signed out");
    foot(&mut signed_out, "● Signed out");

    let (mut offline, _, _, _) = back::answered_home();
    let duties = offline.report(Report::Heard(jig_client::Event::StreamGone));
    assert!(matches!(stream_duties(&duties).as_slice(), [Request::CloseStream]), "normal loss backs off");
    let retry = offline.root.client().next_deadline();
    assert!(!clocks(&mut offline, Duration::ZERO, SLEEP), "backing off");
    assert_eq!(offline.root.client().next_deadline(), retry, "a wall jump neither arms nor moves a link deadline");
    foot(&mut offline, "● Offline");
}

#[test]
fn a_lost_stream_goes_offline_then_live_keeping_the_credential() {
    let (mut host, _, _, _) = back::answered_home();
    assert!(text(&mut host).contains("Newest"));
    foot(&mut host, "● Live");
    let duties = host.report(Report::Heard(jig_client::Event::StreamGone));
    assert!(duties.keep.is_none());
    foot(&mut host, "● Offline");
    let offline = text(&mut host);
    assert!(offline.contains("Newest"), "the launchpad stays drawn while offline: {offline}");
    // The watches' backoffs may fall due before the stream's own.
    loop {
        let at = host.deadline().expect("the stream's retry deadline");
        host.clocks(at, host.env.wall);
        let due = host.report(Report::Due);
        assert!(due.keep.is_none());
        if stream_duties(&due).iter().any(|request| matches!(request, Request::OpenStream { .. })) {
            break;
        }
    }
    let replacement = hello(&mut host, NEW_STREAM, Duration::from_secs(30));
    assert!(replacement.keep.is_none(), "the held credential is kept as it was");
    let admitted = admit_with(&mut host, replacement, true);
    assert!(admitted.keep.is_none());
    foot(&mut host, "● Live");
    assert!(text(&mut host).contains("Newest"));
}
