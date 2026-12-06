//! Held launchpad reads (temper/docs/design/client/tui/pages/loading.md, 2).
use super::*;
use root::pages::launchpad::Part;
use temper_client_tui::look;

const SECOND: Duration = Duration::from_secs(1);
const LATER: Duration = Duration::from_secs(4); // One second after START_WAIT.

fn held(part: Part, tabs: usize) -> (Host, back::HomeWatches) {
    let (mut host, watches, _) = back::home_except(Some(part));
    finish_launchpad_wait(&mut host);
    for _ in 0..tabs {
        let duties = host.report(Report::Key(Key::Tab));
        admit(&mut host, duties);
    }
    (host, watches)
}

fn says_only(host: &mut Host, expected: &str) {
    let frame = text(host);
    let mut body = frame.lines().skip_while(|line| !line.contains("Tab switches")).skip(2);
    assert_eq!(body.next().map(str::trim), Some(expected), "{frame}");
    for line in body.take_while(|line| !line.starts_with('─')) {
        assert!(line.trim().is_empty(), "another body line: {line}\n{frame}");
    }
    assert!(!frame.contains("c shows closed") && !frame.contains("No open chats"), "{frame}");
    let nodes = host.tree().nodes();
    let hint = nodes
        .iter()
        .enumerate()
        .find_map(|(index, node)| {
            if node.role != skein_ui::Role::Paragraph {
                return None;
            }
            let end = index.checked_add(usize::try_from(node.size).unwrap()).unwrap();
            nodes[index..end]
                .iter()
                .any(|child| child.text.iter().any(|run| run.text.as_ref() == expected.as_bytes()))
                .then_some(node)
        })
        .expect("the loading paragraph");
    assert_eq!(hint.styles.as_slice(), &[look::HINT]);
}

#[test]
fn a_held_tab_ticks_from_the_first_project_frame() {
    for (part, tabs, at_bound, one_second_later) in [
        (Part::Chats, 0, "Reading chats · 3 s", "Reading chats · 4 s"),
        (Part::Needs, 1, "Reading what needs you · 3 s", "Reading what needs you · 4 s"),
        (Part::Team, 2, "Reading the team · 3 s", "Reading the team · 4 s"),
    ] {
        let (mut host, _) = held(part, tabs);
        says_only(&mut host, at_bound);
        assert_eq!(host.view.tick(), Some(Wall::from_nanos(LATER.as_nanos())));
        launchpad_due(&mut host, LATER);
        says_only(&mut host, one_second_later);
    }
}

#[test]
fn late_answers_replace_the_tabs_reading_line_with_rows() {
    for (part, tabs, answer, shown) in [
        (Part::Chats, 0, w::DeliveryValue::Tasks(home_tasks(false)), "Newest"),
        (Part::Needs, 1, w::DeliveryValue::Inbox(back::project_inbox(true)), "A question to answer"),
        (Part::Team, 2, w::DeliveryValue::Tasks(talk::role_tasks()), "Porter"),
    ] {
        let (mut host, watches) = held(part, tabs);
        let watch = watches.watch(part);
        let arrived = delivery(&mut host, watch, &answer);
        admit(&mut host, arrived);
        let drawn = text(&mut host);
        assert!(drawn.contains(shown) && !drawn.contains("Reading"), "{drawn}");
    }
}

#[test]
fn a_lasting_tab_refusal_replaces_the_tick_with_failure() {
    for (part, tabs, line) in [
        (Part::Chats, 0, "Couldn't read chats."),
        (Part::Needs, 1, "Couldn't read what needs you."),
        (Part::Team, 2, "Couldn't read the team."),
    ] {
        let (mut host, watches) = held(part, tabs);
        let watch = watches.watch(part);
        let ended = w::StreamEvent::Ended(w::WatchEnded { watch, why: w::WatchEnd::NotAllowed });
        host.report(Report::Heard(jig_client::Event::Streamed {
            message: jig_client::Streamed::Record(stream_bytes(&ended)),
        }));
        says_only(&mut host, line);
        assert_eq!(host.view.tick(), None);
    }
}

#[test]
fn another_projects_first_frame_starts_its_own_wait_time() {
    let (mut host, _, _, _) = back::answered_home();
    launchpad_due(&mut host, LATER);
    typed(&mut host, b"/project Project");
    give(&mut host, Event::Send);
    says_only(&mut host, "Reading chats…");
    launchpad_due(&mut host, LATER.saturating_add(SECOND));
    says_only(&mut host, "Reading chats · 1 s");
}

#[test]
fn the_brief_ticks_from_the_status_tabs_first_frame() {
    let (mut host, _, _, _) = back::answered_home();
    launchpad_due(&mut host, LATER);
    host.report(Report::Key(Key::BackTab));
    let status = host.report(Report::Key(Key::BackTab));
    let status = admit(&mut host, status);
    assert_eq!(host.view.tab(), Some(Tab::Status));
    assert!(text(&mut host).contains("Reading Project's brief…"));
    launchpad_due(&mut host, LATER.saturating_add(SECOND));
    let still_reading = text(&mut host);
    assert!(still_reading.contains("Reading Project's brief · 1 s"), "{still_reading}");
    deliver_brief(&mut host, &status);
    let answered = text(&mut host);
    assert!(answered.contains("The CSV export landed.") && !answered.contains("Reading"), "{answered}");
}

#[test]
fn before_me_the_launchpad_says_where_it_is_connecting() {
    let mut host = host();
    start_at(&mut host, Some(Secret::new(Box::new([7; 40]))), None, false, crate::start::testing::origin(), None);
    let drawn = text(&mut host);
    assert!(drawn.contains("Connecting to 127.0.0.1:8367"), "{drawn}");
    assert!(drawn.lines().last().unwrap().contains("Connecting"), "{drawn}");
    assert_eq!(host.view.tab(), None);
}
