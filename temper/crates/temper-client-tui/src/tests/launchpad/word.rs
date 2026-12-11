//! temper/docs/design/client/tui/pages/launchpad.md, 7, *Commands from a bare word*.
use super::{CHAT, PROJECT, build, chat_words, f, list_home, pick};
use crate::{Arrow, Event, Row, Told, Tui, View, look};
use skein_ui::{Act, Node, Role, State};
use skein_ui_screen::options;
use temper_client_domain::{self as d, Domain, pages::chat_name};

fn with_words(root: &mut Domain, value: &[u8]) -> View {
    chat_words(root, value);
    build(root, &Tui::new(f::ADDRESS))
}

#[expect(clippy::disallowed_methods, reason = "the test selects menu rows from the tree")]
fn commands(view: &View) -> impl Iterator<Item = &Node> {
    view.tree().nodes().iter().filter(|node| node.role == Role::MenuItem)
}

fn first_active(view: &View, name: &[u8]) {
    let tree = view.tree();
    let menu = options::menu(tree, view.box_node()).expect("commands follow the box");
    assert_eq!(menu.name.as_deref(), Some(b"Commands".as_slice()));
    assert_eq!(options::active(tree, menu.id, None), Some(f::find(tree, Role::MenuItem, name).id));
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test compares the ordered menu rows to the fixture")]
fn bare_words_list_only_enabled_matching_commands() {
    let mut talk = list_home();
    let mut speed = super::super::commands::launchpad_with_speeds();
    for (root, value, names) in [
        (&mut talk, b"t".as_slice(), [b"/talk".as_slice(), b"/theme"].as_slice()),
        (&mut list_home(), b"new".as_slice(), [b"/new".as_slice()].as_slice()),
        (&mut speed, b"sp".as_slice(), [b"/speed".as_slice()].as_slice()),
    ] {
        let view = with_words(root, value);
        let tree = view.tree();
        assert!(tree.nodes().iter().any(|node| node.region == Some(look::LIST)));
        assert!(!tree.nodes().iter().any(|node| node.region == Some(look::BOTTOM)));
        assert!(!tree.nodes().iter().any(|node| node.styles.as_slice().contains(&look::LIST_HEAD)));
        let mut rows = commands(&view);
        for name in names {
            let item = rows.next().expect("one row per matching command");
            assert_eq!(item.name.as_deref(), Some(*name));
            assert_eq!(item.styles.as_slice(), [look::COMMAND]);
            assert!(!item.states.as_slice().contains(&State::Disabled));
            assert_eq!(crate::event(&view, item.id, Act::Press), Some(Event::Typed { value: (*name).into() }));
        }
        assert!(rows.next().is_none());
        first_active(&view, names.first().expect("at least one command"));
    }
}

#[expect(clippy::disallowed_methods, reason = "the test locates the quiet line by its region")]
fn quiet(view: &View, value: &[u8]) {
    let tree = view.tree();
    let box_node = tree.find(view.box_node().expect("composer drawn")).unwrap();
    assert_eq!(box_node.value.as_ref().unwrap().text.as_ref(), value);
    assert!(tree.nodes().iter().any(|node| node.region == Some(look::BOTTOM)));
    assert!(options::menu(tree, Some(box_node.id)).is_none());
}

#[test]
fn nonmatching_or_whitespace_words_leave_the_quiet_line() {
    let mut root = list_home();
    for value in [b"spea".as_slice(), b"t ", b"t x", b"T", "t\u{2003}".as_bytes()] {
        quiet(&with_words(&mut root, value), value);
    }
}

#[test]
fn slash_prefix_keeps_all_offered_rows_in_place() {
    let view = with_words(&mut list_home(), b"/t");
    let names = ["/talk", "/ask", "/new", "/project", "/web", "/theme", "/help", "/quit"];
    let mut rows = commands(&view);
    for name in names {
        let item = rows.next().expect("all offered commands stay in place");
        assert_eq!(item.name.as_deref(), Some(name.as_bytes()));
        let matching = ["/talk", "/theme"].contains(&name);
        assert_eq!(item.styles.as_slice(), [if matching { look::COMMAND } else { look::FAINT }]);
        assert_eq!(item.states.as_slice().contains(&State::Disabled), !matching);
    }
    assert!(rows.next().is_none());
    first_active(&view, b"/talk");
    assert_eq!(crate::escape(&view), Some(Event::Dismiss));
}

#[test]
fn bare_words_do_not_suggest_outside_the_project_launchpad() {
    use super::super::foot::{TaskState, root_state};
    const WORD: &[u8] = b"t";
    const DRAFT: &[u8] = b"th";
    let mut chat = root_state(true, true, true, false, false, TaskState::Idle);
    page_act(&mut chat, d::pages::Act::MessageWords { words: WORD.into() });
    let (none, _) = f::live(Some(f::me(&[])));
    let mut no_project = Tui::new(f::ADDRESS);
    no_project.step(Told::CommandWords { value: WORD.into() });
    let mut home = list_home();
    chat_words(&mut home, WORD);
    let mut place = Tui::new(f::ADDRESS);
    place.step(Told::Place { place: Some(crate::ComposerPlace::Ask) });
    let mut tui = Tui::new(f::ADDRESS);
    for (root, tui) in [(&chat, &tui), (&none, &no_project), (&home, &place)] {
        quiet(&build(root, tui), WORD);
    }

    let mut renaming = list_home();
    chat_words(&mut renaming, DRAFT);
    pick(&mut tui, Some(Row::Chat { task: CHAT }), true);
    page_act(
        &mut renaming,
        d::pages::Act::ChatName(chat_name::Act::Open { project: PROJECT, task: CHAT, words: WORD.into() }),
    );
    let view = build(&renaming, &tui);
    quiet(&view, DRAFT);
    let field = view.tree().find(view.row_name_node().expect("the rename is drawn on the row")).unwrap();
    assert_eq!(field.value.as_ref().unwrap().text.as_ref(), WORD);
}

fn page_act(root: &mut Domain, act: d::pages::Act) {
    f::event(root, d::Event::Act { action: d::Action::Pages(act) });
}

#[test]
fn a_bare_commands_list_owns_the_arrow_keys() {
    let view = with_words(&mut list_home(), b"t");
    for key in [Arrow::Up, Arrow::Down, Arrow::Tab] {
        assert_eq!(crate::arrow(&view, key), None, "{key:?}");
    }
}
