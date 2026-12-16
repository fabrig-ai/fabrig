use super::fixtures as f;
use crate::{Event, Tui};
use skein_ui::{Act, LogEdge, NodeId, Role};

#[test]
fn each_act_is_its_event() {
    let tui = Tui::new(f::ADDRESS);
    let mut sign_in = f::view();
    f::build(&mut sign_in, &tui, &f::signed_out());
    let field = f::find(sign_in.tree(), Role::TextField, b"Link").id;
    let unbound = f::find(sign_in.tree(), Role::Heading { level: 1 }, b"temper").id;
    let mut first = f::view();
    f::build(&mut first, &tui, &f::live(Some(f::me(&[]))).0);
    let rows = [
        (
            &sign_in,
            field,
            Act::Input { value: Box::from(*b"pasted") },
            Some(Event::Typed { value: Box::from(*b"pasted") }),
        ),
        (&sign_in, field, Act::Submit, Some(Event::SignIn)),
        (&sign_in, field, Act::Press, None),
        (&sign_in, field, Act::Toggle, None),
        (&sign_in, field, Act::Drawing { data: Box::from([]) }, None),
        (&sign_in, field, Act::Near { edge: LogEdge::Foot }, None),
        (&sign_in, unbound, Act::Press, None),
        (&sign_in, unbound, Act::Input { value: Box::from([]) }, None),
        (&sign_in, NodeId(0), Act::Submit, None),
        (&first, NodeId(u32::MAX), Act::Press, None),
    ];
    for (view, node, act, expected) in rows {
        assert_eq!(crate::event(view, node, act), expected);
    }
    // A field removed from the displayed tree keeps no event binding.
    f::build(&mut sign_in, &tui, &f::live(Some(f::me(&[]))).0);
    assert_eq!(crate::event(&sign_in, field, Act::Submit), None);
}

#[test]
fn up_and_down_enter_the_launchpad_list_but_not_on_other_screens() {
    use crate::{Arrow, Row};
    use temper_client_domain::{Address, Event as DomainEvent, Place};
    let launchpad = super::launchpad::home(Some(false), &[super::launchpad::line(9, b"A chat", 1, false)]);
    let mut chat = f::live(Some(f::me(&[b"Hello"]))).0;
    f::event(&mut chat, DomainEvent::Went { place: Place::Address(Address::Chat { task: 9 }) });
    for (root, up) in [
        (&f::signed_out(), None),
        (&launchpad, Some(Event::Picked { row: Some(Row::Chat { task: 9 }) })),
        (&chat, None),
    ] {
        let mut view = f::view();
        f::build(&mut view, &Tui::new(f::ADDRESS), root);
        assert_eq!(crate::arrow(&view, Arrow::Up), up);
        assert_eq!(crate::arrow(&view, Arrow::Down), up);
    }
}

#[test]
fn left_at_the_box_start_names_back_for_each_kind_of_chat() {
    use super::fixtures::conversation as c;
    use crate::Told;

    let mut tui = Tui::new(f::ADDRESS);
    for (input, expected) in [
        (c::Input::empty(), Event::Back),
        (c::Input { session: true, ..c::Input::empty() }, Event::Back),
        (c::Input { task: Some(Box::new(c::cancelled_task())), ..c::Input::empty() }, Event::Back),
        (c::Input { talk: true, ..c::Input::empty() }, Event::Leave),
    ] {
        let mut view = f::view();
        f::build(&mut view, &tui, &c::root(&input));
        let node = view.box_node().unwrap();
        assert_eq!(crate::back(&view, node, 0), Some(expected.clone()));
        assert_eq!(view.ctrl_b_back(node), Some(expected));
    }

    tui.step(Told::Place { place: Some(crate::ComposerPlace::Ask) });
    let mut view = f::view();
    f::build(&mut view, &tui, &f::live(Some(f::me(&[b"Hello"]))).0);
    let node = view.box_node().unwrap();
    assert_eq!(crate::back(&view, node, 0), Some(Event::Back));
    assert_eq!(view.ctrl_b_back(node), None);
}

#[test]
fn ctrl_b_gives_no_back_event_with_draft_words() {
    use super::fixtures::conversation as c;
    use temper_client_domain as d;
    let mut root = c::root(&c::Input::empty());
    c::chat_event(
        &mut root,
        d::Event::Act { action: d::Action::Pages(d::pages::Act::MessageWords { words: b"fix the".as_slice().into() }) },
    );
    let mut view = f::view();
    f::build(&mut view, &Tui::new(f::ADDRESS), &root);
    assert_eq!(view.ctrl_b_back(view.box_node().unwrap()), None);
}

#[test]
fn an_opened_picker_keeps_the_empty_boxs_back_keys() {
    use super::fixtures::conversation as c;
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(crate::Told::ThemeList { open: true });
    let mut view = f::view();
    f::build(&mut view, &tui, &c::root(&c::Input::empty()));
    let node = view.box_node().unwrap();
    assert_eq!((crate::back(&view, node, 0), view.ctrl_b_back(node)), (None, None));
}

#[test]
fn the_own_commands_have_their_names() {
    let names = [
        b"/talk".as_slice(),
        b"/ask",
        b"/project",
        b"/waiting",
        b"/send",
        b"/files",
        b"/web",
        b"/change",
        b"/rename",
        b"/close",
        b"/sign-in",
        b"/theme",
    ];
    assert_eq!(names.len(), crate::Own::ALL.len());
    for (command, name) in crate::Own::ALL.into_iter().zip(names) {
        assert_eq!(command.name(), name, "{command:?}");
    }
}
