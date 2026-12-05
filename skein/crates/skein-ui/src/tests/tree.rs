use crate::Binding;
use crate::Limits;
use crate::{Builder, DrawingKind, Key, Owner, Role, Run, State, Style};

use skein_lib::{List, Token};

use super::fixtures::LIMITS;

#[test]
fn nodes_are_preorder_and_sizes_include_descendants() {
    let mut builder = Builder::new(&LIMITS);
    builder.open(Role::Page);
    builder.open(Role::List);
    builder.open(Role::Item);
    builder.key(Key { owner: Owner { number: 65_536 }, kind: 1, a: 7, b: 0 });
    builder.text(Run::Plain, b"one");
    builder.close();
    builder.open(Role::Item);
    builder.close();
    builder.close();
    builder.close();
    let tree = builder.finish();
    let mut roles = List::with_capacity(5);
    for node in tree.nodes() {
        roles.push(node.role).expect("five nodes");
    }
    assert_eq!(roles.as_slice(), [Role::Page, Role::List, Role::Item, Role::Text, Role::Item]);
    let mut sizes = List::with_capacity(5);
    for node in tree.nodes() {
        sizes.push(node.size).expect("five nodes");
    }
    assert_eq!(sizes.as_slice(), [5, 4, 2, 1, 1]);
}

#[test]
fn a_fields_own_write_count_and_semantic_attributes_are_kept() {
    let mut builder = Builder::new(&LIMITS);
    builder.open(Role::TextField);
    builder.name(b"Amount");
    builder.value(b"42", 19);
    builder.state(State::Invalid);
    builder.state(State::Invalid);
    builder.style(Style { owner: Owner { number: 3 }, token: 2 });
    let binding = Binding { owner: Owner { number: 8 }, token: Token::new(5) };
    builder.bind(binding);
    let shortcut = crate::Shortcut { key: b'a', modifier: crate::Modifier::Primary };
    builder.shortcut(shortcut);
    builder.close();
    let tree = builder.finish();
    let node = tree.get(0).expect("field exists");
    let value = node.value.as_ref().expect("value exists");
    assert_eq!(value.written, 19);
    assert_eq!(value.text.as_ref(), b"42");
    assert_eq!(node.states.as_slice(), [State::Invalid]);
    assert_eq!(node.binding, Some(binding));
    assert_eq!(node.shortcut, Some(shortcut));
}

#[test]
fn a_drawing_keeps_opaque_data_and_readable_fallback() {
    let mut builder = Builder::new(&LIMITS);
    let kind = DrawingKind { owner: Owner { number: 2 }, kind: 1 };
    builder.drawing(kind, b"Activity", b"1234", 4);
    builder.text(Run::Strong, b"four changes");
    builder.close();
    let tree = builder.finish();
    let node = tree.get(0).expect("drawing exists");
    assert_eq!(node.size, 2);
    assert_eq!(node.name.as_deref(), Some(b"Activity".as_slice()));
    assert_eq!(node.drawing.as_ref().expect("drawing data").data.as_ref(), b"1234");
}

#[test]
fn a_drawing_fills_its_owners_byte_bound() {
    const OWNER_BYTES: u32 = 4;
    let mut builder = Builder::new(&LIMITS);
    builder.drawing(DrawingKind { owner: Owner { number: 65_536 }, kind: 1 }, b"name", b"1234", OWNER_BYTES);
    builder.close();
    let tree = builder.finish();
    let drawing = tree.get(0).expect("drawing").drawing.as_ref().expect("drawing data");
    assert_eq!(u32::try_from(drawing.data.len()).unwrap(), OWNER_BYTES);
}

#[test]
fn a_drawing_fills_the_trees_byte_bound() {
    let limits = Limits { drawing_bytes: 8, ..LIMITS };
    let mut builder = Builder::new(&limits);
    builder.drawing(DrawingKind { owner: Owner { number: 65_536 }, kind: 1 }, b"name", b"12345678", 16);
    builder.close();
    let tree = builder.finish();
    let drawing = tree.get(0).expect("drawing").drawing.as_ref().expect("drawing data");
    assert_eq!(u32::try_from(drawing.data.len()).unwrap(), limits.drawing_bytes);
}

pub(super) const BINDING_ROLES: &[(Role, bool)] = &[
    (Role::Page, false),
    (Role::Banner, false),
    (Role::Navigation, false),
    (Role::Main, false),
    (Role::Complementary, false),
    (Role::ContentInfo, false),
    (Role::Form, false),
    (Role::Search, false),
    (Role::Region, false),
    (Role::Group, false),
    (Role::Heading { level: 1 }, false),
    (Role::Paragraph, false),
    (Role::Text, false),
    (Role::List, true),
    (Role::Item, false),
    (Role::Table, false),
    (Role::Row, false),
    (Role::Cell, false),
    (Role::ColumnHeader, false),
    (Role::RowHeader, false),
    (Role::Select, false),
    (Role::Option, true),
    (Role::Term, false),
    (Role::Description, false),
    (Role::Button, true),
    (Role::Link, true),
    (Role::TextField, true),
    (Role::TextArea, true),
    (Role::Choice, true),
    (Role::ChoiceGroup, false),
    (Role::Check, true),
    (Role::Dialog, false),
    (Role::Status, false),
    (Role::Alert, false),
    (Role::Log, true),
    (Role::Tree, false),
    (Role::TreeItem, false),
    (Role::Tabs, false),
    (Role::Tab, true),
    (Role::Progress, false),
    (Role::Time, false),
    (Role::Code, false),
    (Role::Quote, false),
    (Role::Separator, false),
    (Role::Menu, false),
    (Role::MenuItem, true),
    (Role::Disclosure, false),
    (Role::Image, false),
    (Role::Figure, false),
    (Role::Slot, false),
    (Role::Drawing, true),
];

#[test]
fn bindings_are_kept_on_roles_a_person_acts_on() {
    for &(role, allowed) in BINDING_ROLES {
        if allowed {
            let mut builder = Builder::new(&LIMITS);
            builder.open(role);
            let binding = Binding { owner: Owner { number: 1 }, token: Token::new(1) };
            builder.bind(binding);
            builder.close();
            assert_eq!(builder.finish().get(0).unwrap().binding, Some(binding), "{role:?}");
        }
    }
}

#[test]
fn a_page_and_its_text_fill_the_node_capacity() {
    let limits = Limits { nodes: 2, ..LIMITS };
    let mut builder = Builder::new(&limits);
    builder.open(Role::Page);
    builder.text(Run::Plain, b"child");
    builder.close();
    assert_eq!(builder.finish().used().nodes, limits.nodes);
}

#[test]
fn a_page_and_its_region_fill_the_depth_capacity() {
    let limits = Limits { depth: 2, ..LIMITS };
    let mut builder = Builder::new(&limits);
    builder.open(Role::Page);
    builder.open(Role::Region);
    builder.close();
    builder.close();
    assert_eq!(builder.finish().used().depth, limits.depth);
}

#[test]
fn a_name_and_value_fill_the_nodes_byte_bound() {
    let limits = Limits { text_per_node: 6, ..LIMITS };
    let mut builder = Builder::new(&limits);
    builder.open(Role::TextField);
    builder.name(b"name");
    builder.value(b"12", 1);
    builder.close();
    assert_eq!(builder.finish().used().text_per_node, limits.text_per_node);
}

#[test]
fn two_texts_fill_the_trees_byte_bound() {
    let limits = Limits { text_bytes: 6, ..LIMITS };
    let mut builder = Builder::new(&limits);
    builder.text(Run::Plain, b"one");
    builder.text(Run::Plain, b"two");
    assert_eq!(builder.finish().used().text_bytes, limits.text_bytes);
}

#[test]
fn spare_node_storage_is_reused_and_replaced_bytes_are_recounted() {
    let limits = Limits { text_bytes: 5, ..LIMITS };
    let mut builder = Builder::new(&limits);
    builder.open(Role::TextArea);
    builder.value(b"long", 1);
    builder.value(b"small", 2);
    builder.close();
    let tree = builder.finish();
    let storage = tree.nodes().as_ptr();
    let mut builder = Builder::reuse(tree, &limits);
    builder.text(Run::Plain, b"again");
    let tree = builder.finish();
    assert_eq!(tree.nodes().as_ptr(), storage);
    assert_eq!(tree.len(), 1);
    assert!(crate::valid(&limits));
}

#[test]
fn runs_and_link_addresses_keep_their_owner_tokens() {
    let mut builder = Builder::new(&LIMITS);
    builder.open(Role::Link);
    let link = Binding { owner: Owner { number: 1 }, token: Token::new(77) };
    builder.link(link);
    builder.open(Role::Text);
    builder.run(Run::Plain, b"read ");
    builder.run(Run::Emphasis, b"more");
    builder.close();
    builder.close();
    let tree = builder.finish();
    assert_eq!(tree.get(0).expect("link").link, Some(link));
    assert_eq!(tree.get(1).expect("text").text.len(), 2);
}

#[test]
fn an_empty_text_leaf_keeps_its_place_without_runs() {
    // A root paragraph and its single text child take two nodes and levels.
    const NODES: u32 = 2;
    const DEPTH: u32 = 2;
    let limits = Limits { nodes: NODES, depth: DEPTH, text_bytes: 0, text_per_node: 0, ..LIMITS };
    let mut builder = Builder::new(&limits);
    builder.open(Role::Paragraph);
    builder.text(Run::Strong, b"");
    builder.close();
    let tree = builder.finish();
    assert_eq!(tree.len(), NODES);
    assert_eq!(tree.get(0).expect("paragraph").size, NODES);
    let leaf = tree.get(1).expect("empty text leaf");
    assert_eq!(leaf.role, Role::Text);
    assert_eq!(leaf.size, 1);
    assert_eq!(leaf.name, None);
    assert!(leaf.text.is_empty());
    assert_eq!(leaf.text.capacity(), 1);
}

#[test]
fn nested_text_replacements_keep_each_nodes_byte_account() {
    // The parent holds a five-byte name and three-byte description; its child holds
    // a three-byte name and one-byte run. Both fill their shared byte bound.
    const PARENT_BYTES: u32 = 8;
    const TREE_BYTES: u32 = 12;
    let limits = Limits { text_per_node: PARENT_BYTES, text_bytes: TREE_BYTES, ..LIMITS };
    let mut builder = Builder::new(&limits);
    builder.open(Role::Paragraph);
    builder.name(b"abc");
    builder.description(b"one");
    builder.open(Role::Text);
    builder.name(b"kid");
    builder.run(Run::Emphasis, b"x");
    builder.close();
    builder.name(b"label");
    builder.close();
    let used = builder.finish().used();
    assert_eq!(used.text_per_node, PARENT_BYTES);
    assert_eq!(used.text_bytes, TREE_BYTES);
}

#[test]
fn a_built_text_leaf_reserves_one_run() {
    let mut builder = Builder::new(&LIMITS);
    builder.text(Run::Plain, b"one");
    let tree = builder.finish();
    let node = tree.get(0).expect("text node exists");
    assert_eq!(node.text.capacity(), 1);
}

#[test]
fn an_image_keeps_its_owners_picture() {
    let mut builder = Builder::new(&LIMITS);
    builder.open(Role::Image);
    builder.name(b"A mark");
    let picture = crate::Picture { owner: Owner { number: 3 }, number: 7 };
    builder.picture(picture);
    builder.close();
    let tree = builder.finish();
    assert_eq!(tree.get(0).unwrap().source, Some(crate::Source::Picture(picture)));
    assert_eq!(crate::Made::of(tree.get(0).unwrap()).attribute.source, Some(crate::Source::Picture(picture)));
}

#[test]
fn a_description_and_name_fill_the_nodes_byte_bound() {
    let limits = Limits { text_per_node: 8, ..LIMITS };
    let mut b = Builder::new(&limits);
    b.open(Role::TextField);
    b.name(b"Name");
    b.description(b"Help");
    b.close();
    assert_eq!(b.finish().used().text_per_node, limits.text_per_node);
}

#[test]
fn a_hint_and_name_fill_the_node_and_tree_byte_bounds() {
    const HEADING_BYTES: u32 = 8; // Four name bytes and four hint bytes.
    for first in [None, Some(b"Old".as_slice())] {
        let limits = Limits { text_per_node: HEADING_BYTES, text_bytes: HEADING_BYTES, ..LIMITS };
        let mut b = Builder::new(&limits);
        b.open(Role::Heading { level: 1 });
        b.name(b"Name");
        if let Some(first) = first {
            b.hint(first);
        }
        b.hint(b"Hint");
        b.close();
        let tree = b.finish();
        let node = tree.get(0).unwrap();
        assert_eq!(node.hint.as_deref(), Some(b"Hint".as_slice()));
        assert_eq!(tree.used().text_per_node, limits.text_per_node);
        assert_eq!(tree.used().text_bytes, limits.text_bytes);
    }
}

#[test]
fn replacing_a_menu_button_charges_only_the_difference() {
    const MENU_BYTES: u32 = 8; // Four menu name bytes, two button words and two button name bytes.
    for first in [None, Some((b"a".as_slice(), b"old".as_slice())), Some((b"long".as_slice(), b"name".as_slice()))] {
        let limits = Limits { text_per_node: 12, text_bytes: 12, ..LIMITS };
        let mut b = Builder::new(&limits);
        b.open(Role::Menu);
        b.name(b"Menu");
        if let Some((words, name)) = first {
            b.menu_button(words, name);
        }
        b.menu_button(b"Go", b"Do");
        b.close();
        b.open(Role::Menu);
        b.name(b"Next");
        b.close();
        let tree = b.finish();
        let node = tree.get(0).unwrap();
        let button = node.button.as_ref().unwrap();
        assert_eq!(button.words.as_ref(), b"Go");
        assert_eq!(button.name.as_ref(), b"Do");
        assert_eq!(node.text_bytes(), MENU_BYTES);
        assert_eq!(tree.used().text_per_node, MENU_BYTES);
        assert_eq!(tree.used().text_bytes, limits.text_bytes);
    }
}

#[test]
fn a_menu_name_and_both_button_texts_fill_the_node_byte_bound() {
    const MENU_BYTES: u32 = 43; // Menu name, button words and button name together.
    let limits = Limits { text_per_node: MENU_BYTES, text_bytes: MENU_BYTES, ..LIMITS };
    let mut b = Builder::new(&limits);
    b.open(Role::Menu);
    b.name(b"Stock ways");
    b.menu_button(b"You approve", b"Way shown: You approve");
    b.close();
    let used = b.finish().used();
    assert_eq!(used.text_per_node, limits.text_per_node);
    assert_eq!(used.text_bytes, limits.text_bytes);
}

const IMAGE_ADDRESSES: &[(&[u8], bool)] = &[
    (b"/a.png", true),
    (b"//x/a.png", false),
    (b"https://x/a.png", true),
    (b"http://x/a.png", false),
    (b"/a b.png", false),
    (b"https://", false),
    (b"https://?x", false),
    (b"https:///x", false),
    (b"/a\x7f.png", false),
    (b"/a\".png", false),
    (b"/a'.png", false),
    (b"/a<.png", false),
];

#[test]
fn an_image_address_must_be_a_path_or_https() {
    for &(address, expected) in IMAGE_ADDRESSES {
        assert_eq!(crate::markdown::safe_image_address(address), expected, "{address:?}");
        if expected {
            let mut b = Builder::new(&LIMITS);
            b.open(Role::Image);
            b.image_address(address);
            b.close();
            drop(b.finish());
        }
    }
}

#[test]
fn an_image_address_counts_in_the_nodes_text_bytes() {
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Image);
    b.image_address(b"/a.png");
    b.close();
    assert_eq!(b.finish().get(0).unwrap().text_bytes(), 6);
}

#[test]
fn a_reused_builder_accepts_a_focus_request() {
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Main);
    b.focus(1);
    b.close();
    let mut b = Builder::reuse(b.finish(), &LIMITS);
    b.open(Role::Main);
    b.focus(2);
    b.close();
    assert_eq!(b.finish().get(0).unwrap().focus, Some(2));
}

#[test]
fn required_is_kept_on_each_kind_of_field() {
    for (role, state) in [
        (Role::TextField, State::Required),
        (Role::TextArea, State::Required),
        (Role::Select, State::Required),
        (Role::Check, State::Required),
        (Role::ChoiceGroup, State::Required),
        (Role::Menu, State::Options),
    ] {
        let mut b = Builder::new(&LIMITS);
        b.open(role);
        b.state(state);
        b.close();
        assert_eq!(b.finish().get(0).unwrap().states.as_slice(), [state], "{role:?}");
    }
}

#[test]
fn a_completed_item_keeps_every_state_it_takes() {
    const STATES: &[State] = &[
        State::Disabled,
        State::Expanded,
        State::Busy,
        State::Current,
        State::Invalid,
        State::Pressed,
        State::Selected,
        State::Completed,
        State::SubmitsOnEnter,
    ];
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Item);
    for &state in STATES {
        b.state(state);
    }
    b.close();
    let tree = b.finish();
    assert_eq!(tree.get(0).unwrap().states.as_slice(), STATES);
    assert_eq!(tree.get(0).unwrap().states.capacity(), 10);
}

#[test]
fn a_replaced_placeholder_fills_the_node_and_tree_byte_bounds() {
    const FIELD_BYTES: u32 = 8; // Four name bytes and four placeholder bytes.
    for role in [Role::TextField, Role::TextArea] {
        let limits = Limits { text_per_node: FIELD_BYTES, text_bytes: FIELD_BYTES, ..LIMITS };
        let mut b = Builder::new(&limits);
        b.open(role);
        b.name(b"Name");
        b.placeholder(b"Old");
        b.placeholder(b"Hint");
        b.close();
        let tree = b.finish();
        let node = tree.get(0).unwrap();
        assert_eq!(node.placeholder.as_deref(), Some(b"Hint".as_slice()));
        assert_eq!(tree.used().text_per_node, limits.text_per_node);
        assert_eq!(tree.used().text_bytes, limits.text_bytes);
    }
}

#[test]
fn a_progress_holds_its_fraction_and_its_words() {
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Progress);
    b.run(Run::Plain, b"42");
    b.run(Run::Strong, b"%");
    let fraction = crate::Fraction { done: 42, total: 100 };
    b.fraction(fraction);
    b.close();
    let tree = b.finish();
    let node = tree.get(0).expect("progress exists");
    assert_eq!(node.fraction, Some(fraction));
    assert_eq!(crate::Made::of(node).attribute.fraction, Some(fraction));
    assert_eq!(node.text.len(), 2);
    assert_eq!(node.text.get(0).expect("first run").text.as_ref(), b"42");
    assert_eq!(node.text.get(1).expect("second run").text.as_ref(), b"%");
}

fn shortcut_button(builder: &mut Builder, shortcut: crate::Shortcut) {
    builder.open(Role::Button);
    builder.bind(Binding { owner: Owner { number: 65_536 }, token: Token::new(1) });
    builder.shortcut(shortcut);
    builder.close();
}

#[test]
fn a_button_keeps_its_named_shortcut() {
    for shortcut in [
        crate::Shortcut { key: b'\\', modifier: crate::Modifier::Primary },
        crate::Shortcut::LEFT,
        crate::Shortcut::RIGHT,
    ] {
        let mut builder = Builder::new(&LIMITS);
        shortcut_button(&mut builder, shortcut);
        let tree = builder.finish();
        assert_eq!(tree.get(0).expect("button").shortcut, Some(shortcut));
    }
}

fn outline_with_shortcuts(shortcuts: &[crate::Shortcut]) -> Option<crate::outline::Fault> {
    let mut builder = super::fixtures::page();
    builder.open(Role::Main);
    for shortcut in shortcuts {
        shortcut_button(&mut builder, *shortcut);
    }
    builder.close();
    crate::outline::check(&super::fixtures::finish(builder))
}

#[test]
fn opposite_arrows_name_distinct_shortcuts() {
    assert_eq!(outline_with_shortcuts(&[crate::Shortcut::LEFT, crate::Shortcut::RIGHT]), None);
}

#[test]
fn an_arrow_shortcut_may_be_named_only_once() {
    use crate::outline::{Fault, Rule};
    const SECOND_BUTTON: u32 = 4; // page, banner, main, first button, second button
    for shortcut in [crate::Shortcut::LEFT, crate::Shortcut::RIGHT] {
        assert_eq!(
            outline_with_shortcuts(&[shortcut, shortcut]),
            Some(Fault { rule: Rule::ShortcutOnce, node: SECOND_BUTTON })
        );
    }
}

#[test]
fn a_form_or_disclosure_keeps_its_folding_state() {
    for role in [Role::Form, Role::Disclosure] {
        let mut builder = Builder::new(&LIMITS);
        builder.open(role);
        builder.state(State::FoldsAway);
        builder.close();
        let tree = builder.finish();
        assert_eq!(tree.get(0).expect("folding node").states.as_slice(), [State::FoldsAway]);
    }
}

#[test]
fn a_meter_holds_its_required_fraction_and_words() {
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Meter);
    let fraction = crate::Fraction { done: 2900, total: 10000 };
    b.fraction(fraction);
    b.run(Run::Plain, b"29% used");
    b.close();
    let tree = b.finish();
    let node = tree.get(0).expect("meter exists");
    assert_eq!(node.fraction, Some(fraction));
    assert_eq!(crate::Made::of(node).attribute.fraction, Some(fraction));
    assert_eq!(node.text.get(0).expect("value words").text.as_ref(), b"29% used");
    assert!(!crate::takes(Role::Meter, false, &crate::Act::Press));
}

#[test]
fn shown_folded_children_precede_a_disclosures_body() {
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Disclosure);
    for _ in 0_u32..2 {
        b.open(Role::Group);
        b.state(State::ShownFolded);
        b.text(Run::Plain, b"Week");
        b.close();
    }
    b.text(Run::Plain, b"Sources");
    b.close();
    let tree = b.finish();
    assert!(tree.get(1).expect("first child").states.as_slice().contains(&State::ShownFolded));
    assert!(tree.get(3).expect("second child").states.as_slice().contains(&State::ShownFolded));
    assert!(tree.get(5).expect("body child").states.is_empty());
}

#[test]
fn a_foreground_dialog_can_take_escape_without_losing_other_shortcuts() {
    use crate::Shortcut;
    let mut builder = super::fixtures::page();
    builder.open(Role::Main);
    builder.open(Role::Form);
    shortcut_button(&mut builder, Shortcut::ESCAPE);
    shortcut_button(&mut builder, Shortcut::LEFT);
    builder.close();
    builder.close();
    builder.open(Role::Dialog);
    builder.open(Role::Button);
    builder.bind(Binding { owner: Owner { number: 65_536 }, token: Token::new(2) });
    builder.reassign_shortcut(Shortcut::ESCAPE);
    builder.close();
    builder.close();
    let tree = super::fixtures::finish(builder);
    assert_eq!(crate::outline::check(&tree), None);
    assert_eq!(tree.get(4).unwrap().shortcut, None);
    assert_eq!(tree.get(5).unwrap().shortcut, Some(Shortcut::LEFT));
    assert_eq!(tree.get(7).unwrap().shortcut, Some(Shortcut::ESCAPE));
}
