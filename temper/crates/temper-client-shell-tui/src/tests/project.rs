//! The launchpad's project picker through the host (temper/docs/design/client/tui/pages/launchpad.md, 7).
use super::*;

const HELLO: u32 = 3;
const DEMO: u32 = 2;
const DEVELOP: u32 = 5;
const OPERATIONS: u32 = 9;

fn projects_host() -> Host {
    let (mut host, me_watch, _) = signed_host(false);
    let mut me = launchpad_me(true);
    let first = skein_codec::piece::split(&mut Reader::new(&me.projects)).unwrap().unwrap();
    let mut project = w::MeProject::decode(&w::CEILINGS, &mut Reader::new(&first)).unwrap();
    let projects = [(HELLO, b"Hello".as_slice()), (DEVELOP, b"Develop"), (OPERATIONS, b"Operations"), (DEMO, b"Demo")]
        .map(|(number, name)| {
            project.project = number;
            project.name = records::wire_text(name);
            project_bytes(&project)
        });
    me.projects = pieces(&projects);
    let duties = delivery(&mut host, me_watch, &w::DeliveryValue::Me(me));
    admit(&mut host, duties);
    finish_launchpad_wait(&mut host);
    host
}

fn key(host: &mut Host, key: Key) {
    host.frame();
    no_box_writes(&host.report(Report::Key(key)));
}

fn menu(host: &Host) -> Option<&[u8]> {
    skein_ui_screen::options::menu(host.tree(), host.view.box_node()).and_then(|menu| menu.name.as_deref())
}

#[test]
fn pressing_or_sending_project_opens_its_picker() {
    for (words, enter) in [(b"/p".as_slice(), Some(Key::Enter)), (b"/project", None)] {
        let mut host = projects_host();
        typed(&mut host, words);
        if let Some(enter) = enter {
            key(&mut host, enter);
        } else {
            no_box_writes(&give(&mut host, Event::Send));
        }
        host.frame();
        assert_eq!(host.words(), b"/project ");
        assert_eq!(usize::try_from(host.focus.caret).unwrap(), b"/project ".len());
        assert_eq!(host.focus.node, host.view.box_node());
        assert_eq!(menu(&host), Some(b"Projects".as_slice()));
        let choices: Vec<_> = host
            .tree()
            .nodes()
            .iter()
            .filter(|node| node.role == skein_ui::Role::MenuItem)
            .map(|node| node.name.as_deref().unwrap())
            .collect();
        assert_eq!(choices, [b"/project Develop".as_slice(), b"/project Operations", b"/project Demo"]);
    }
}

#[test]
fn tab_completes_the_active_project_in_its_own_case() {
    for value in [b"/project De".as_slice(), b"/project dE"] {
        let mut host = projects_host();
        typed(&mut host, value);
        key(&mut host, Key::Down); // Skip Operations, which doesn't match.
        key(&mut host, Key::Tab);
        assert_eq!(host.words(), b"/project Demo");
        assert_eq!(host.root.pages().address(), &Address::Home { project: HELLO });
    }
}

#[test]
fn enter_takes_the_active_project_and_clears_the_box() {
    let mut host = projects_host();
    typed(&mut host, b"/project De");
    key(&mut host, Key::Down);
    host.frame();
    let address = Address::Home { project: DEMO };
    assert_eq!(host.event_of(&Key::Enter), Some(Event::Act { act: Act::Go { address: address.clone() } }));
    key(&mut host, Key::Enter);
    assert_eq!(host.root.pages().address(), &address);
    assert_eq!(host.words(), b"");
    assert_eq!(menu(&host), None);
    assert_eq!(host.project_events, [true, false]);
}

#[test]
fn sending_project_words_takes_the_first_ascii_prefix_match() {
    for (words, project) in [(b"/project demo".as_slice(), DEMO), (b"/project de", DEVELOP)] {
        let mut host = projects_host();
        typed(&mut host, words);
        no_box_writes(&give(&mut host, Event::Send));
        assert_eq!(host.root.pages().address(), &Address::Home { project });
        assert_eq!(host.words(), b"");
    }
}

#[test]
fn unmatched_project_words_stay_with_a_notice() {
    for (value, notice) in [
        (b"/project Hello".as_slice(), "No other project is named Hello · /project lists them"),
        (b"/project zed", "No other project is named zed · /project lists them"),
    ] {
        let mut host = projects_host();
        typed(&mut host, value);
        key(&mut host, Key::Enter);
        assert_eq!(host.root.pages().address(), &Address::Home { project: HELLO });
        assert_eq!(host.words(), value);
        assert!(text(&mut host).contains(notice), "{notice}");
    }
}

#[test]
fn escape_lowers_the_project_picker_and_clears_the_box() {
    let mut host = projects_host();
    typed(&mut host, b"/project ");
    key(&mut host, Key::Escape);
    assert_eq!(host.words(), b"");
    assert_eq!(menu(&host), None);
    assert_eq!(host.project_events, [true, false]);
}

#[test]
fn typing_project_words_reports_only_the_open_edge() {
    let mut host = projects_host();
    for character in "/project ".chars() {
        key(&mut host, Key::Char(character));
    }
    key(&mut host, Key::Char('D'));
    assert_eq!(host.project_events, [true]);
}

#[test]
fn replacing_project_words_reports_the_picker_closed() {
    let mut host = projects_host();
    typed(&mut host, b"/project ");
    typed(&mut host, b"x");
    assert_eq!(host.project_events, [true, false]);
}

#[test]
fn leaving_the_launchpad_reports_the_project_picker_closed() {
    const CHAT: u64 = 9;
    let mut host = projects_host();
    typed(&mut host, b"/project ");
    let address = Address::Chat { task: CHAT };
    give(&mut host, Event::Act { act: Act::Go { address: address.clone() } });
    assert_eq!(host.root.pages().address(), &address);
    assert_eq!(host.project_events, [true, false]);
}
