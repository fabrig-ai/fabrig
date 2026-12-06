use skein_ui::{Builder, DrawingKind, Fraction, Key, NodeId, Patch, Role, Run, State, View};

use super::fixtures::{self, LIMITS, OWNER};
use crate::{
    mapping::Primary,
    page::{Op, Page},
};

fn page() -> Page<'static> {
    Page::new(fixtures::look(), &LIMITS, b"/bundle/digest/", Primary::Control)
}
const MAIN: NodeId = NodeId(2); // page, main
fn main(builder: &mut Builder) {
    builder.open(Role::Page);
    builder.open(Role::Main);
}
fn end(builder: &mut Builder) {
    builder.close();
    builder.close();
}
fn field(builder: &mut Builder, value: &[u8], written: u64) {
    builder.open(Role::TextField);
    builder.name(b"Title");
    builder.value(value, written);
    builder.close();
}
const BUTTON: NodeId = NodeId(3); // page, main, button
fn button(builder: &mut Builder, name: &[u8]) {
    builder.open(Role::Button);
    builder.name(name);
    builder.bind(fixtures::binding(1));
    builder.close();
}
fn list(builder: &mut Builder, keys: &[u64]) {
    main(builder);
    builder.open(Role::List);
    for key in keys {
        builder.open(Role::Item);
        builder.key(Key { owner: OWNER, kind: 0, a: *key, b: 0 });
        builder.text(Run::Plain, if *key == 1 { b"One" } else { b"Two" });
        builder.close();
    }
    builder.close();
    end(builder);
}
const DRAWING: NodeId = NodeId(3); // page, main, drawing
fn drawing(builder: &mut Builder, data: &[u8]) {
    main(builder);
    builder.drawing(DrawingKind { owner: OWNER, kind: 0 }, b"Chart", data, 128);
    builder.text(Run::Plain, b"Fallback");
    builder.close();
    end(builder);
}

#[test]
fn an_insert_builds_the_golden_page() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(
        &fixtures::patches(&mut view, 0, |b| {
            main(b);
            button(b, b"Go");
            field(b, b"Old", 0);
            end(b);
        }),
        &mut Vec::new(),
    );
    assert_eq!(page.html(), include_str!("golden/insert.html").trim_end());
}

fn sibling_inserts(builder: &mut Builder, added: bool) {
    main(builder);
    button(builder, b"Go");
    if added {
        field(builder, b"First", 0);
        field(builder, b"Second", 0);
    }
    end(builder);
}

#[test]
fn sibling_insertions_register_only_their_new_parts_once() {
    // After the page, main and button, the diff allocates IDs in preorder.
    const FIRST_FIELD: NodeId = NodeId(4);
    const SECOND_FIELD: NodeId = NodeId(5);
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(&fixtures::patches(&mut view, 0, |b| sibling_inserts(b, false)), &mut Vec::new());
    let mut ops = Vec::new();
    page.apply(&fixtures::patches(&mut view, 1, |b| sibling_inserts(b, true)), &mut ops);
    let mut registered = Vec::new();
    for op in &ops {
        if let Op::Insert { node, parent: MAIN, .. } = op {
            crate::page::mount_parts(std::slice::from_ref(node), |_| {}, |node| registered.push(*node));
        }
    }
    assert_eq!(registered, [SECOND_FIELD, FIRST_FIELD]); // inserts run from the last sibling back
}

#[test]
fn a_markdown_table_builds_the_golden_page() {
    const READER_LEVELS: u32 = 5; // ui/markdown.md: table, row, cell, link, text.
    assert_eq!(
        markdown_page(skein_ui_fixtures::MARKDOWN_TABLE, 1, READER_LEVELS),
        include_str!("golden/markdown-table.html").trim_end()
    );
}

#[test]
fn numbered_markdown_builds_the_golden_page() {
    const READER_LEVELS: u32 = 6; // ui/markdown.md: two list/item pairs, link, text.
    assert_eq!(
        markdown_page(skein_ui_fixtures::MARKDOWN_NUMBERED_LIST, 2, READER_LEVELS),
        include_str!("golden/markdown-numbered.html").trim_end()
    );
}

fn markdown_page(input: &[u8], nesting: u32, reader_levels: u32) -> String {
    const PARENTS: u32 = 2; // page and main above the reader.
    let bytes = u32::try_from(input.len()).expect("fixture markdown length fits u32");
    let nodes = skein_ui::markdown::max_nodes(bytes).expect("fixture markdown node bound fits") + PARENTS;
    let limits = skein_ui::Limits {
        nodes,
        depth: reader_levels + PARENTS, // ui/markdown.md: caller reserves the reader's levels.
        text_per_node: skein_ui::markdown::max_text_bytes(bytes).expect("fixture markdown text bound fits"),
        text_bytes: skein_ui::markdown::max_text_bytes(bytes).expect("fixture markdown text bound fits"),
        patches: nodes * 4, // ui/README.md, 7: at most four patches per node.
        markdown_depth: nesting,
        ..LIMITS
    };
    let mut page = Page::new(fixtures::look(), &limits, b"/bundle/digest/", Primary::Control);
    let mut view = View::new(&limits);
    let mut builder = view.builder();
    main(&mut builder);
    skein_ui::markdown::read(input, 0, &mut builder);
    end(&mut builder);
    let mut out = skein_lib::Queue::with_capacity(limits.patches);
    view.finish(builder, 0, &mut out);
    let mut patches = Vec::new();
    for _patch in 0..out.len() {
        patches.push(out.pop().expect("one patch per remaining queue entry"));
    }
    page.apply(&patches, &mut Vec::new());
    page.html()
}

#[test]
fn a_remove_takes_its_subtree() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(
        &fixtures::patches(&mut view, 0, |b| {
            main(b);
            b.open(Role::Region);
            button(b, b"Go");
            b.close();
            end(b);
        }),
        &mut Vec::new(),
    );
    page.apply(
        &fixtures::patches(&mut view, 1, |b| {
            main(b);
            end(b);
        }),
        &mut Vec::new(),
    );
    assert_eq!(page.html(), include_str!("golden/remove.html").trim_end());
}

#[test]
fn a_move_keeps_the_element() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(&fixtures::patches(&mut view, 0, |b| list(b, &[1, 2])), &mut Vec::new());
    page.apply(&fixtures::patches(&mut view, 1, |b| list(b, &[2, 1])), &mut Vec::new());
    assert_eq!(page.html(), include_str!("golden/move.html").trim_end());
}

#[test]
fn a_value_patch_writes_the_field() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(
        &fixtures::patches(&mut view, 0, |b| {
            main(b);
            field(b, b"Old", 0);
            end(b);
        }),
        &mut Vec::new(),
    );
    page.apply(
        &fixtures::patches(&mut view, 1, |b| {
            main(b);
            field(b, b"New", 1);
            end(b);
        }),
        &mut Vec::new(),
    );
    assert_eq!(page.html(), include_str!("golden/value.html").trim_end());
}

#[test]
fn a_text_patch_replaces_the_runs() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(
        &fixtures::patches(&mut view, 0, |b| {
            main(b);
            b.text(Run::Plain, b"Old");
            end(b);
        }),
        &mut Vec::new(),
    );
    page.apply(
        &fixtures::patches(&mut view, 1, |b| {
            main(b);
            b.text(Run::Strong, b"New");
            end(b);
        }),
        &mut Vec::new(),
    );
    assert_eq!(page.html(), include_str!("golden/text.html").trim_end());
}

#[test]
fn an_attribute_patch_updates_the_element() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(
        &fixtures::patches(&mut view, 0, |b| {
            main(b);
            button(b, b"Old");
            end(b);
        }),
        &mut Vec::new(),
    );
    page.apply(
        &fixtures::patches(&mut view, 1, |b| {
            main(b);
            b.open(Role::Button);
            b.name(b"New");
            b.state(State::Disabled);
            b.close();
            end(b);
        }),
        &mut Vec::new(),
    );
    assert_eq!(page.html(), include_str!("golden/attribute.html").trim_end());
}

#[test]
fn an_attribute_patch_keeps_a_tag_it_can_update() {
    let (mut page, mut view, mut ops) = (page(), View::new(&LIMITS), Vec::new());
    page.apply(
        &fixtures::patches(&mut view, 0, |b| {
            main(b);
            button(b, b"Old");
            end(b);
        }),
        &mut Vec::new(),
    );
    page.apply(
        &fixtures::patches(&mut view, 1, |b| {
            main(b);
            button(b, b"New");
            end(b);
        }),
        &mut ops,
    );
    let kinds: Vec<_> = ops
        .iter()
        .map(|op| match op {
            Op::Attributes { .. } => "attributes",
            Op::Insert { .. }
            | Op::Remove { .. }
            | Op::Move { .. }
            | Op::Replace { .. }
            | Op::Text { .. }
            | Op::Value { .. }
            | Op::Choice { .. }
            | Op::Options { .. }
            | Op::Href { .. }
            | Op::Focus { .. }
            | Op::Reveal { .. }
            | Op::ScrollEnd { .. }
            | Op::HoldView { .. }
            | Op::PutView { .. }
            | Op::Measure { .. }
            | Op::ScrollScreen { .. }
            | Op::Component { .. } => "other",
        })
        .collect();
    assert_eq!(kinds, ["attributes"]);
}

fn button_page(builder: &mut Builder, words: &[u8]) {
    main(builder);
    button(builder, words);
    end(builder);
}

#[test]
fn a_plain_page_never_walks_nodes_for_options() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(&fixtures::patches(&mut view, 0, |b| button_page(b, b"Old")), &mut Vec::new());
    page.apply(&fixtures::patches(&mut view, 1, |b| button_page(b, b"New")), &mut Vec::new());
    // Neither mount nor the nonempty update needs an options scan.
    assert_eq!(page.option_visits(), 0);
}

#[test]
fn a_changed_tag_replaces_the_element() {
    let (mut page, mut view, mut ops) = (page(), View::new(&LIMITS), Vec::new());
    page.apply(
        &fixtures::patches(&mut view, 0, |b| {
            main(b);
            end(b);
        }),
        &mut Vec::new(),
    );
    page.apply(
        &fixtures::patches(&mut view, 1, |b| {
            b.open(Role::Region);
            b.open(Role::Main);
            b.close();
            b.close();
        }),
        &mut ops,
    );
    let kinds: Vec<_> = ops
        .iter()
        .map(|op| match op {
            Op::Replace { .. } => "replace",
            Op::Insert { .. }
            | Op::Remove { .. }
            | Op::Move { .. }
            | Op::Attributes { .. }
            | Op::Text { .. }
            | Op::Value { .. }
            | Op::Choice { .. }
            | Op::Options { .. }
            | Op::Href { .. }
            | Op::Focus { .. }
            | Op::Reveal { .. }
            | Op::ScrollEnd { .. }
            | Op::HoldView { .. }
            | Op::PutView { .. }
            | Op::Measure { .. }
            | Op::ScrollScreen { .. }
            | Op::Component { .. } => "other",
        })
        .collect();
    assert_eq!(kinds, ["replace"]);
}

fn disclosure(builder: &mut Builder) {
    main(builder);
    builder.open(Role::Disclosure);
    builder.name(b"Choices");
}

// Preorder: page, main, disclosure, dialog, region, button.
const FOCUS_DIALOG: NodeId = NodeId(4);
const FOCUS_SUBTREE: NodeId = NodeId(5);
const FOCUS_BUTTON: NodeId = NodeId(6);

#[test]
fn a_removal_taking_the_focus_moves_it_to_an_ancestor() {
    let (mut page, mut view, mut ops) = (page(), View::new(&LIMITS), Vec::new());
    page.apply(
        &fixtures::patches(&mut view, 0, |b| {
            disclosure(b);
            b.open(Role::Dialog);
            b.open(Role::Region);
            button(b, b"Go");
            b.close();
            b.close();
            b.close();
            end(b);
        }),
        &mut Vec::new(),
    );
    page.focused(FOCUS_BUTTON);
    page.apply(
        &fixtures::patches(&mut view, 1, |b| {
            disclosure(b);
            b.open(Role::Dialog);
            b.close();
            b.close();
            end(b);
        }),
        &mut ops,
    );
    assert_eq!(ops, vec![Op::Remove { node: FOCUS_SUBTREE }, Op::Focus { node: FOCUS_DIALOG }]);
}

#[test]
fn a_removal_inside_a_disclosure_moves_the_focus_to_the_disclosure() {
    // Preorder: page, main, disclosure, form, button.
    const DISCLOSURE: NodeId = NodeId(3);
    const FORM: NodeId = NodeId(4);
    const INSIDE: NodeId = NodeId(5);
    let (mut page, mut view, mut ops) = (page(), View::new(&LIMITS), Vec::new());
    page.apply(
        &fixtures::patches(&mut view, 0, |b| {
            disclosure(b);
            b.open(Role::Form);
            button(b, b"Go");
            b.close();
            b.close();
            end(b);
        }),
        &mut Vec::new(),
    );
    page.focused(INSIDE);
    page.apply(
        &fixtures::patches(&mut view, 1, |b| {
            disclosure(b);
            b.close();
            end(b);
        }),
        &mut ops,
    );
    assert_eq!(ops, vec![Op::Remove { node: FORM }, Op::Focus { node: DISCLOSURE }]);
}

#[test]
fn a_removal_taking_the_focus_falls_back_to_the_main() {
    let (mut page, mut view, mut ops) = (page(), View::new(&LIMITS), Vec::new());
    page.apply(
        &fixtures::patches(&mut view, 0, |b| {
            main(b);
            button(b, b"Go");
            end(b);
        }),
        &mut Vec::new(),
    );
    page.focused(BUTTON);
    page.apply(
        &fixtures::patches(&mut view, 1, |b| {
            main(b);
            end(b);
        }),
        &mut ops,
    );
    assert_eq!(ops, vec![Op::Remove { node: BUTTON }, Op::Focus { node: MAIN }]);
}

#[test]
fn a_drawing_shows_its_fallback_before_its_first_resize() {
    let (mut page, mut view) =
        (Page::new(fixtures::drawing_look(), &LIMITS, b"/", Primary::Control), View::new(&LIMITS));
    page.apply(&fixtures::patches(&mut view, 0, |b| drawing(b, b"one")), &mut Vec::new());
    assert_eq!(page.html(), include_str!("golden/fallback.html").trim_end());
}

#[test]
fn a_resize_draws_the_scene_and_keeps_the_fallback() {
    let (mut page, mut view) =
        (Page::new(fixtures::drawing_look(), &LIMITS, b"/", Primary::Control), View::new(&LIMITS));
    page.apply(&fixtures::patches(&mut view, 0, |b| drawing(b, b"one")), &mut Vec::new());
    page.resized(DRAWING, 100, 50, &mut Vec::new());
    assert_eq!(page.html(), include_str!("golden/drawing.html").trim_end());
}

#[test]
fn a_drawing_reserves_its_scene_on_resize_and_says_its_size() {
    for (look, width, height) in [
        (fixtures::drawing_look(), None, None),
        (fixtures::scene_height_look(), None, Some(fixtures::DRAWING_HEIGHT)),
        (fixtures::scene_size_look(), Some(fixtures::DRAWING_WIDTH), Some(fixtures::DRAWING_HEIGHT)),
    ] {
        let (mut page, mut view) = (Page::new(look, &LIMITS, b"/", Primary::Control), View::new(&LIMITS));
        assert!(page.scene.is_none());
        page.apply(
            &fixtures::patches(&mut view, 0, |b| {
                main(b);
                end(b);
            }),
            &mut Vec::new(),
        );
        page.resized(MAIN, 100, 50, &mut Vec::new());
        assert!(page.scene.is_none(), "a tree with no drawing reserves no scene");
        page.apply(&fixtures::patches(&mut view, 1, |b| drawing(b, b"one")), &mut Vec::new());
        assert!(page.scene.is_none(), "a drawing reserves no scene before resize");
        assert!(!page.html().contains("data-drawn"));
        page.resized(DRAWING, 100, 50, &mut Vec::new());
        let scene = page.scene.as_ref().expect("resized drawing has a scene");
        assert_eq!(scene.width(), width);
        assert_eq!(scene.height(), height);
        let html = page.html();
        assert!(html.contains("data-drawn=\"\""));
        assert_eq!(html.contains("data-scene-width=\"\""), width.is_some());
        assert_eq!(html.contains("data-scene-height=\"\""), height.is_some());
        if let Some(height) = height {
            let scene_width = width.unwrap_or(100);
            assert!(html.contains(&format!(
                "<svg aria-hidden=\"true\" width=\"{scene_width}\" height=\"{height}\" viewBox=\"0 0 {scene_width} {height}\">"
            )));
            let scaled_height = u16::try_from(u32::from(height) * 100 / u32::from(scene_width)).unwrap();
            page.resized(DRAWING, 100, scaled_height, &mut Vec::new());
            assert_eq!(page.html(), html, "measuring the scene's scaled height changes nothing");
        }
    }
}

#[test]
fn changed_drawing_data_draws_again_at_its_last_size() {
    let (mut page, mut view) =
        (Page::new(fixtures::drawing_look(), &LIMITS, b"/", Primary::Control), View::new(&LIMITS));
    page.apply(&fixtures::patches(&mut view, 0, |b| drawing(b, b"one")), &mut Vec::new());
    page.resized(DRAWING, 100, 50, &mut Vec::new());
    page.apply(&fixtures::patches(&mut view, 1, |b| drawing(b, b"two")), &mut Vec::new());
    assert_eq!(page.html(), include_str!("golden/drawing-changed.html").trim_end());
}

#[test]
fn a_refused_drawing_keeps_its_fallback_visible() {
    let (mut page, mut view) =
        (Page::new(fixtures::drawing_look(), &LIMITS, b"/", Primary::Control), View::new(&LIMITS));
    page.apply(&fixtures::patches(&mut view, 0, |b| drawing(b, b"refuse")), &mut Vec::new());
    page.resized(DRAWING, 100, 50, &mut Vec::new());
    assert_eq!(page.html(), include_str!("golden/fallback.html").trim_end());
}

// Preorder: page, main, first link, second link.
const FIRST_LINK: NodeId = NodeId(3);
const SECOND_LINK: NodeId = NodeId(4);

#[test]
fn links_are_reported_in_preorder() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(
        &fixtures::patches(&mut view, 0, |b| {
            main(b);
            for n in 1..=2 {
                b.open(Role::Link);
                b.link(fixtures::binding(n));
                b.close();
            }
            end(b);
        }),
        &mut Vec::new(),
    );
    assert_eq!(page.links(), &[FIRST_LINK, SECOND_LINK]);
}

#[test]
fn a_text_patch_does_not_walk_the_link_order() {
    let mut page = linked_page();
    let before = page.link_order_visits();
    page.apply(&[Patch::Text { node: MAIN, text: Box::new([]) }], &mut Vec::new());
    assert_eq!((page.link_order_visits() - before, page.links()), (0, [FIRST_LINK].as_slice()));
}

fn linked_page() -> Page<'static> {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(
        &fixtures::patches(&mut view, 0, |b| {
            main(b);
            b.open(Role::Link);
            b.link(fixtures::binding(1));
            b.close();
            end(b);
        }),
        &mut Vec::new(),
    );
    page
}

#[test]
fn a_links_href_only_changes_when_the_owners_path_changes() {
    let mut page = linked_page();
    let mut ops = Vec::new();
    page.set_href(FIRST_LINK, b"/notes/1", &mut ops);
    assert_eq!(ops, [Op::Href { node: FIRST_LINK, path: b"/notes/1".as_slice().into() }]);
    assert_eq!(page.html(), include_str!("golden/href.html").trim_end());
    ops.clear();
    page.set_href(FIRST_LINK, b"/notes/1", &mut ops);
    assert!(ops.is_empty(), "an unchanged path leaves the DOM alone");
    page.set_href(FIRST_LINK, b"/notes/2", &mut ops);
    assert_eq!(ops, [Op::Href { node: FIRST_LINK, path: b"/notes/2".as_slice().into() }]);
    assert!(page.html().contains("href=\"/notes/2\""));
}

// The first two view builds, with no semantic patches from the second.
const FIRST_LINK_REVISION: u64 = 0;
const SECOND_LINK_REVISION: u64 = 1;
fn drawn_links() -> Page<'static> {
    let mut page = linked_page();
    page.resolve_links(FIRST_LINK_REVISION, |_| Some(b"/notes/1".as_slice().into()), &mut Vec::new());
    page
}

#[test]
fn an_unchanged_draw_does_not_visit_held_links() {
    let mut page = drawn_links();
    let mut ops = Vec::new();
    let mut visited = Vec::new();
    page.apply(&[], &mut ops);
    page.resolve_links(
        FIRST_LINK_REVISION,
        |node| {
            visited.push(node);
            None
        },
        &mut ops,
    );
    assert_eq!(visited, [] as [NodeId; 0]);
}

#[test]
fn a_new_link_revision_resolves_paths_without_patches() {
    let mut page = drawn_links();
    let mut ops = Vec::new();
    page.apply(&[], &mut ops);
    page.resolve_links(SECOND_LINK_REVISION, |_| Some(b"/notes/2".as_slice().into()), &mut ops);
    assert_eq!(ops, [Op::Href { node: FIRST_LINK, path: b"/notes/2".as_slice().into() }]);
}

mod events;
mod lists;

const FOCUS_HEADING: NodeId = NodeId(3); // page, main, heading
fn focus_heading(b: &mut Builder, count: u64) {
    main(b);
    b.open(Role::Heading { level: 1 });
    b.focus(count);
    b.close();
    end(b);
}

#[test]
fn a_focus_request_focuses_its_node() {
    let (mut page, mut view, mut ops) = (page(), View::new(&LIMITS), Vec::new());
    page.apply(&fixtures::patches(&mut view, 0, |b| focus_heading(b, 1)), &mut ops);
    assert_eq!(ops.iter().rev().nth(1), Some(&Op::Focus { node: FOCUS_HEADING }));
}

#[test]
fn a_focus_request_brings_its_node_into_view() {
    let (mut page, mut view, mut ops) = (page(), View::new(&LIMITS), Vec::new());
    page.apply(&fixtures::patches(&mut view, 0, |b| focus_heading(b, 1)), &mut ops);
    assert!(ops.ends_with(&[Op::Focus { node: FOCUS_HEADING }, Op::Reveal { node: FOCUS_HEADING }]));
}

fn moved_focus_ops() -> Vec<Op> {
    let (mut page, mut view, mut ops) = (page(), View::new(&LIMITS), Vec::new());
    page.apply(&fixtures::patches(&mut view, 0, |b| focus_heading(b, 1)), &mut Vec::new());
    page.apply(&fixtures::patches(&mut view, 1, |b| focus_heading(b, 2)), &mut ops);
    ops
}

#[test]
fn a_moved_focus_count_focuses_again() {
    let ops = moved_focus_ops();
    assert_eq!(ops.iter().rev().nth(1), Some(&Op::Focus { node: FOCUS_HEADING }));
}

#[test]
fn a_moved_focus_count_brings_its_node_into_view_again() {
    let ops = moved_focus_ops();
    assert!(ops.ends_with(&[Op::Focus { node: FOCUS_HEADING }, Op::Reveal { node: FOCUS_HEADING }]));
}

#[test]
fn an_unchanged_focus_count_does_not_focus_again() {
    let (mut page, mut view, mut ops) = (page(), View::new(&LIMITS), Vec::new());
    page.apply(&fixtures::patches(&mut view, 0, |b| focus_heading(b, 1)), &mut Vec::new());
    page.apply(&fixtures::patches(&mut view, 1, |b| focus_heading(b, 1)), &mut ops);
    assert_eq!(ops, []);
}

#[test]
fn a_described_cell_keeps_its_description_after_its_children() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(
        &fixtures::patches(&mut view, 0, |b| {
            main(b);
            b.open(Role::Cell);
            b.description(b"Help");
            b.text(Run::Plain, b"Value");
            b.close();
            end(b);
        }),
        &mut Vec::new(),
    );
    assert_eq!(
        page.html(),
        r#"<div><main data-node="2"><td data-node="3" aria-describedby="skein-ui-description-3"><span data-node="4">Value</span><span id="skein-ui-description-3">Help</span></td></main></div>"#
    );
}

#[test]
fn a_changed_description_updates_its_companion() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    for (count, words) in [(0, b"Old".as_slice()), (1, b"Help & <b>")] {
        page.apply(
            &fixtures::patches(&mut view, count, |b| {
                main(b);
                b.open(Role::TextField);
                b.description(words);
                b.close();
                end(b);
            }),
            &mut Vec::new(),
        );
    }
    assert_eq!(
        page.html(),
        r#"<div><main data-node="2"><input data-node="3" type="text" aria-describedby="skein-ui-description-3"><span id="skein-ui-description-3">Help &amp; &lt;b&gt;</span></main></div>"#
    );
}

const COUNTED_FIRST: NodeId = NodeId(4); // page, main, list, first item
const COUNTED_SECOND: NodeId = NodeId(5); // page, main, list, first item, second item
fn counted_items(b: &mut Builder, count: Option<u32>) {
    main(b);
    b.open(Role::List);
    if let Some(count) = count {
        b.count(count);
    }
    for position in [1, 2] {
        b.open(Role::Item);
        b.position(position);
        b.close();
    }
    b.close();
    end(b);
}

#[test]
fn a_changed_count_sets_each_items_setsize_again() {
    let (mut page, mut view, mut ops) = (page(), View::new(&LIMITS), Vec::new());
    page.apply(&fixtures::patches(&mut view, 0, |b| counted_items(b, Some(10))), &mut Vec::new());
    page.apply(&fixtures::patches(&mut view, 1, |b| counted_items(b, Some(20))), &mut ops);
    let sizes: Vec<_> = ops
        .iter()
        .filter_map(|op| match op {
            Op::Attributes { node, element, .. } => element.attribute("aria-setsize").map(|size| (*node, size)),
            Op::Insert { .. }
            | Op::Remove { .. }
            | Op::Move { .. }
            | Op::Replace { .. }
            | Op::Text { .. }
            | Op::Value { .. }
            | Op::Choice { .. }
            | Op::Options { .. }
            | Op::Href { .. }
            | Op::Focus { .. }
            | Op::Reveal { .. }
            | Op::ScrollEnd { .. }
            | Op::HoldView { .. }
            | Op::PutView { .. }
            | Op::Measure { .. }
            | Op::ScrollScreen { .. }
            | Op::Component { .. } => None,
        })
        .collect();
    assert_eq!(sizes, [(COUNTED_FIRST, "20"), (COUNTED_SECOND, "20")]);
}

#[test]
fn a_removed_count_removes_each_items_setsize() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(&fixtures::patches(&mut view, 0, |b| counted_items(b, Some(10))), &mut Vec::new());
    page.apply(&fixtures::patches(&mut view, 1, |b| counted_items(b, None)), &mut Vec::new());
    assert_eq!(
        page.html(),
        r#"<div><main data-node="2"><ul data-node="3"><li data-node="4" aria-posinset="1"></li><li data-node="5" aria-posinset="2"></li></ul></main></div>"#
    );
}

#[test]
fn an_options_description_follows_its_select() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(
        &fixtures::patches(&mut view, 0, |b| {
            main(b);
            b.open(Role::Select);
            b.open(Role::Option);
            b.name(b"One");
            b.description(b"Help");
            b.close();
            b.close();
            end(b);
        }),
        &mut Vec::new(),
    );
    assert_eq!(
        page.html(),
        r#"<div><main data-node="2"><select data-node="3"><option data-node="4" aria-describedby="skein-ui-description-4">One</option></select><span id="skein-ui-description-4">Help</span></main></div>"#
    );
}

const COMPONENT_BODY: NodeId = NodeId(3); // page, main, body
fn component_body(builder: &mut Builder, value: &[u8], written: u64) {
    main(builder);
    builder.open(Role::TextArea);
    builder.name(b"Body");
    builder.style(skein_ui::Style { owner: OWNER, token: 0 });
    builder.value(value, written);
    builder.close();
    end(builder);
}
fn component_page() -> Page<'static> {
    Page::new(
        crate::Look {
            components: &[(OWNER, Role::TextArea, skein_ui::Style { owner: OWNER, token: 0 })],
            ..fixtures::look()
        },
        &LIMITS,
        b"/",
        Primary::Control,
    )
}
#[test]
fn a_component_node_keeps_its_host_and_data_node() {
    let (mut page, mut view) = (component_page(), View::new(&LIMITS));
    page.apply(&fixtures::patches(&mut view, 0, |b| component_body(b, b"Old", 0)), &mut Vec::new());
    page.apply(&fixtures::patches(&mut view, 1, |b| component_body(b, b"New", 1)), &mut Vec::new());
    assert_eq!(
        page.html(),
        r#"<div><main data-node="2"><textarea data-node="3" aria-label="Body" class="test-mark" data-component="0">New</textarea></main></div>"#
    );
}
#[test]
fn a_component_patch_receives_the_new_value() {
    let (mut page, mut view, mut ops) = (component_page(), View::new(&LIMITS), Vec::new());
    page.apply(&fixtures::patches(&mut view, 0, |b| component_body(b, b"Old", 0)), &mut Vec::new());
    page.apply(&fixtures::patches(&mut view, 1, |b| component_body(b, b"New", 1)), &mut ops);
    let values: Vec<_> = ops
        .iter()
        .filter_map(|op| match op {
            Op::Component { node, made, .. } => Some((*node, made.value.as_ref().map(|value| value.text.as_ref()))),
            Op::Insert { .. }
            | Op::Remove { .. }
            | Op::Move { .. }
            | Op::Replace { .. }
            | Op::Attributes { .. }
            | Op::Text { .. }
            | Op::Value { .. }
            | Op::Choice { .. }
            | Op::Options { .. }
            | Op::Href { .. }
            | Op::Focus { .. }
            | Op::Reveal { .. }
            | Op::HoldView { .. }
            | Op::PutView { .. }
            | Op::Measure { .. }
            | Op::ScrollScreen { .. }
            | Op::ScrollEnd { .. } => None,
        })
        .collect();
    assert_eq!(values, vec![(COMPONENT_BODY, Some(b"New".as_slice()))]);
}

fn nested_tree(b: &mut Builder, children: &[(u64, &[u8])]) {
    main(b);
    b.open(Role::Tree);
    b.open(Role::TreeItem);
    b.name(b"Parent");
    for (key, name) in children {
        if *key == 0 {
            b.open(Role::Paragraph);
        } else {
            b.open(Role::TreeItem);
        }
        if *key != 0 {
            b.key(Key { owner: OWNER, kind: 0, a: *key, b: 0 });
        }
        b.name(name);
        b.close();
    }
    b.close();
    b.close();
    end(b);
}

#[test]
fn nested_tree_runs_keep_other_children_direct_and_leaves_ungrouped() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(
        &fixtures::patches(&mut view, 0, |b| {
            nested_tree(b, &[(1, b"One"), (2, b"Two"), (0, b"Between"), (3, b"Three")]);
        }),
        &mut Vec::new(),
    );
    assert_eq!(page.html(), include_str!("golden/tree-runs.html").trim_end());
}

#[test]
fn keyed_tree_children_insert_move_update_and_remove_through_groups() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    let stages: &[&[(u64, &[u8])]] = &[
        &[],
        &[(1, b"One")],
        &[(1, b"One"), (2, b"Two")],
        &[(2, b"Two"), (1, b"One")],
        &[(2, b"Changed"), (1, b"One")],
        &[(1, b"One")],
        &[],
    ];
    let mut snapshots = String::new();
    for (revision, children) in stages.iter().enumerate() {
        let patches = fixtures::patches(&mut view, u64::try_from(revision).expect("fixture revision fits u64"), |b| {
            nested_tree(b, children);
        });
        let mut ops = Vec::new();
        page.apply(&patches, &mut ops);
        let html = page.html();
        snapshots.push_str(&html);
        snapshots.push('\n');
        assert_eq!(html.matches("role=\"group\"").count(), usize::from(!children.is_empty()), "{html}");
        for (_, name) in *children {
            assert!(html.contains(&format!("aria-label=\"{}\"", String::from_utf8_lossy(name))), "{html}");
        }
        match revision {
            1 | 2 => assert!(ops.iter().any(|op| matches!(op, Op::Insert { parent: NodeId(4), .. }))),
            3 => {
                assert!(ops.iter().any(|op| matches!(op, Op::Move { parent: NodeId(4), .. })));
                assert!(
                    html.find("Two").expect("second tree item is rendered")
                        < html.find("One").expect("first tree item is rendered")
                );
            }
            4 => assert!(ops.iter().any(|op| matches!(op, Op::Attributes { node: NodeId(6), .. }))),
            5 | 6 => assert!(ops.iter().any(|op| matches!(op, Op::Remove { .. }))),
            _ => {}
        }
    }
    assert_eq!(snapshots, include_str!("golden/tree-patches.html"));
}

#[test]
fn a_nested_tree_set_size_is_derived_from_its_group() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(
        &fixtures::patches(&mut view, 0, |b| {
            main(b);
            b.open(Role::Tree);
            b.count(10);
            b.open(Role::TreeItem);
            b.open(Role::TreeItem);
            b.close();
            b.close();
            b.close();
            end(b);
        }),
        &mut Vec::new(),
    );
    assert_eq!(page.html().matches("aria-setsize=\"10\"").count(), 1);
    assert!(page.html().contains("<div role=\"group\"><div data-node=\"5\" role=\"treeitem\"></div></div>"));
}

#[test]
fn a_field_name_patch_adds_changes_and_removes_its_visible_label() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    for (revision, name) in
        [None, Some(b"Title".as_slice()), Some(b"Changed & <name>".as_slice()), None].iter().enumerate()
    {
        let patches = fixtures::patches(&mut view, u64::try_from(revision).expect("fixture revision fits u64"), |b| {
            main(b);
            b.open(Role::TextField);
            if let Some(name) = name {
                b.name(name);
            }
            b.value(b"kept", 0);
            b.close();
            end(b);
        });
        let mut ops = Vec::new();
        page.apply(&patches, &mut ops);
        let html = page.html();
        assert!(!html.contains("aria-label"));
        assert_eq!(html.matches("<label ").count(), usize::from(name.is_some()));
        if revision > 0 {
            assert!(ops.iter().any(|op| matches!(op, Op::Attributes { node: NodeId(3), element, .. } if crate::dom::print(element).contains("<label ") == name.is_some())));
        }
        if revision == 2 {
            assert!(html.contains("<label for=\"skein-ui-label-3\">Changed &amp; &lt;name&gt;</label><input"));
        }
    }
}

#[test]
fn slots_paragraphs_statuses_and_lists_split_tree_item_runs() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(
        &fixtures::patches(&mut view, 0, |b| {
            main(b);
            b.open(Role::Tree);
            b.open(Role::TreeItem);
            for role in [Role::Slot, Role::Paragraph, Role::Status, Role::List] {
                b.open(Role::TreeItem);
                b.close();
                b.open(role);
                b.close();
            }
            b.close();
            b.close();
            end(b);
        }),
        &mut Vec::new(),
    );
    assert_eq!(page.html(), include_str!("golden/tree-mixed.html").trim_end());
}

fn completed_item(builder: &mut Builder, completed: bool) {
    builder.open(Role::Item);
    if completed {
        builder.state(State::Completed);
    }
    builder.description(b"Item help");
    builder.text(Run::Plain, b"Branch pushed");
    builder.close();
}

#[test]
fn the_pages_words_reach_a_completed_items_span() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.words(crate::mapping::Words { completed: b"done & <met>" });
    page.apply(&fixtures::patches(&mut view, 0, |b| completed_item(b, true)), &mut Vec::new());
    assert_eq!(
        page.html(),
        r#"<li data-node="1" aria-describedby="skein-ui-description-1"><span data-node="2">Branch pushed</span><span id="skein-ui-state-1"> done &amp; &lt;met&gt;</span><span id="skein-ui-description-1">Item help</span></li>"#
    );
}

#[test]
fn completion_attributes_keep_the_items_children_before_its_description() {
    const ITEM: NodeId = NodeId(1); // The item is the root.
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(&fixtures::patches(&mut view, 0, |b| completed_item(b, false)), &mut Vec::new());
    for (revision, completed, expected_own, expected_page) in [
        (
            1,
            true,
            r#"<li data-node="1" aria-describedby="skein-ui-description-1"><span id="skein-ui-state-1"> completed</span><span id="skein-ui-description-1">Item help</span></li>"#,
            r#"<li data-node="1" aria-describedby="skein-ui-description-1"><span data-node="2">Branch pushed</span><span id="skein-ui-state-1"> completed</span><span id="skein-ui-description-1">Item help</span></li>"#,
        ),
        (
            2,
            false,
            r#"<li data-node="1" aria-describedby="skein-ui-description-1"><span id="skein-ui-description-1">Item help</span></li>"#,
            r#"<li data-node="1" aria-describedby="skein-ui-description-1"><span data-node="2">Branch pushed</span><span id="skein-ui-description-1">Item help</span></li>"#,
        ),
    ] {
        let mut ops = Vec::new();
        page.apply(&fixtures::patches(&mut view, revision, |b| completed_item(b, completed)), &mut ops);
        assert_eq!(ops.len(), 1);
        match &ops[0] {
            Op::Attributes { node, element, .. } => {
                assert_eq!(*node, ITEM);
                assert_eq!(crate::dom::print(element), expected_own);
            }
            Op::Insert { .. }
            | Op::Remove { .. }
            | Op::Move { .. }
            | Op::Replace { .. }
            | Op::Text { .. }
            | Op::Value { .. }
            | Op::Choice { .. }
            | Op::Options { .. }
            | Op::Href { .. }
            | Op::Focus { .. }
            | Op::Reveal { .. }
            | Op::ScrollEnd { .. }
            | Op::HoldView { .. }
            | Op::PutView { .. }
            | Op::Measure { .. }
            | Op::ScrollScreen { .. }
            | Op::Component { .. } => unreachable!("only completion changed"),
        }
        assert_eq!(page.html(), expected_page);
    }
}

#[derive(Clone, Copy)]
enum WordsAttribute {
    Placeholder,
    Hint,
}

fn placeholder_or_hint_field(builder: &mut Builder, attribute: WordsAttribute, words: Option<&[u8]>) {
    builder.open(Role::TextArea);
    builder.name(b"Message");
    if let Some(words) = words {
        match attribute {
            WordsAttribute::Placeholder => builder.placeholder(words),
            WordsAttribute::Hint => builder.hint(words),
        }
    }
    builder.close();
}

#[test]
fn setting_then_clearing_a_placeholder_or_hint_updates_its_attributes() {
    const FIELD: NodeId = NodeId(1); // The text area is the root.
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(
        &fixtures::patches(&mut view, 0, |b| placeholder_or_hint_field(b, WordsAttribute::Placeholder, None)),
        &mut Vec::new(),
    );
    for (revision, attribute, words, expected) in [
        (
            1,
            WordsAttribute::Placeholder,
            Some(b"Hint".as_slice()),
            r#"<textarea data-node="1" aria-label="Message" placeholder="Hint"></textarea>"#,
        ),
        (2, WordsAttribute::Placeholder, None, r#"<textarea data-node="1" aria-label="Message"></textarea>"#),
        (
            3,
            WordsAttribute::Hint,
            Some(b"Hint".as_slice()),
            r#"<textarea data-node="1" aria-label="Message" title="Hint"></textarea>"#,
        ),
        (4, WordsAttribute::Hint, None, r#"<textarea data-node="1" aria-label="Message"></textarea>"#),
    ] {
        let mut ops = Vec::new();
        page.apply(
            &fixtures::patches(&mut view, revision, |b| placeholder_or_hint_field(b, attribute, words)),
            &mut ops,
        );
        assert_eq!(ops.len(), 1);
        match &ops[0] {
            Op::Attributes { node, element, .. } => {
                assert_eq!(*node, FIELD);
                assert_eq!(crate::dom::print(element), expected);
            }
            Op::Insert { .. }
            | Op::Remove { .. }
            | Op::Move { .. }
            | Op::Replace { .. }
            | Op::Text { .. }
            | Op::Value { .. }
            | Op::Choice { .. }
            | Op::Options { .. }
            | Op::Href { .. }
            | Op::Focus { .. }
            | Op::Reveal { .. }
            | Op::ScrollEnd { .. }
            | Op::HoldView { .. }
            | Op::PutView { .. }
            | Op::Measure { .. }
            | Op::ScrollScreen { .. }
            | Op::Component { .. } => unreachable!("only the placeholder or hint changed"),
        }
    }
}

fn described_disclosure(builder: &mut Builder, name: &[u8], description: &[u8]) {
    main(builder);
    builder.open(Role::Disclosure);
    builder.name(name);
    builder.description(description);
    builder.open(Role::Paragraph);
    builder.text(Run::Plain, b"Child");
    builder.close();
    builder.close();
    end(builder);
}

#[test]
fn disclosure_attribute_patches_keep_the_summary_before_its_children() {
    for (name, description, expected, expected_summary) in [
        (
            b"Old".as_slice(),
            b"New help".as_slice(),
            r#"<div><main data-node="2"><details data-node="3"><summary>Old<span id="skein-ui-description-3"> New help</span></summary><p data-node="4"><span data-node="5">Child</span></p></details></main></div>"#,
            r#"<details data-node="3"><summary>Old<span id="skein-ui-description-3"> New help</span></summary></details>"#,
        ),
        (
            b"New".as_slice(),
            b"Old help".as_slice(),
            r#"<div><main data-node="2"><details data-node="3"><summary>New<span id="skein-ui-description-3"> Old help</span></summary><p data-node="4"><span data-node="5">Child</span></p></details></main></div>"#,
            r#"<details data-node="3"><summary>New<span id="skein-ui-description-3"> Old help</span></summary></details>"#,
        ),
    ] {
        let (mut page, mut view, mut ops) = (page(), View::new(&LIMITS), Vec::new());
        page.apply(&fixtures::patches(&mut view, 0, |b| described_disclosure(b, b"Old", b"Old help")), &mut Vec::new());
        page.apply(&fixtures::patches(&mut view, 1, |b| described_disclosure(b, name, description)), &mut ops);
        assert_eq!(page.html(), expected);
        assert_eq!(ops.len(), 1);
        match &ops[0] {
            Op::Attributes { node, element, .. } => {
                assert_eq!(*node, NodeId(3));
                assert_eq!(crate::dom::print(element), expected_summary);
            }
            op @ (Op::Insert { .. }
            | Op::Remove { .. }
            | Op::Move { .. }
            | Op::Replace { .. }
            | Op::Text { .. }
            | Op::Value { .. }
            | Op::Choice { .. }
            | Op::Options { .. }
            | Op::Href { .. }
            | Op::Focus { .. }
            | Op::Reveal { .. }
            | Op::ScrollEnd { .. }
            | Op::HoldView { .. }
            | Op::PutView { .. }
            | Op::Measure { .. }
            | Op::ScrollScreen { .. }
            | Op::Component { .. }) => panic!("expected disclosure attributes, got {op:?}"),
        }
    }
}

fn wrapped_disclosure(builder: &mut Builder, name: &[u8], hint: Option<&[u8]>) {
    main(builder);
    builder.open(Role::Disclosure);
    builder.style(fixtures::MARK);
    builder.name(name);
    builder.description(b"2 s");
    if let Some(hint) = hint {
        builder.hint(hint);
    }
    builder.open(Role::Text);
    builder.state(State::ShownFolded);
    builder.run(Run::Plain, b"Week");
    builder.close();
    builder.open(Role::Paragraph);
    builder.text(Run::Plain, b"Sources");
    builder.close();
    builder.close();
    end(builder);
}

#[test]
fn wrapped_summary_name_and_hint_patch_in_place() {
    const DISCLOSURE: NodeId = NodeId(3); // page, main, disclosure
    let mut page = Page::new(fixtures::wrapped_disclosure_look(), &LIMITS, b"/", Primary::Control);
    let mut view = View::new(&LIMITS);
    page.apply(
        &fixtures::patches(&mut view, 0, |b| wrapped_disclosure(b, b"Read <file>", Some(b"Old hint"))),
        &mut Vec::new(),
    );
    for (revision, hint, summary_open) in [
        (1, Some(b"Old hint".as_slice()), r#"<summary title="Old hint">"#),
        (2, Some(b"New & hint".as_slice()), r#"<summary title="New &amp; hint">"#),
        (3, None, "<summary>"),
    ] {
        let mut ops = Vec::new();
        page.apply(&fixtures::patches(&mut view, revision, |b| wrapped_disclosure(b, b"Read <map>", hint)), &mut ops);
        let summary = format!(
            r#"{summary_open}<span id="skein-ui-disclosure-name-3">Read &lt;map&gt;</span><span id="skein-ui-description-3"> 2 s</span>"#
        );
        let details = r#"<details data-node="3" class="test-mark">"#;
        let own = format!("{details}{summary}</summary></details>");
        assert!(
            matches!(ops.as_slice(), [Op::Attributes { node: DISCLOSURE, element, own_content_changed: true }]
                if crate::dom::print(element) == own),
            "revision {revision}: expected an in-place update with {own}, got {ops:?}"
        );
        assert_eq!(
            page.html(),
            format!(
                r#"<div><main data-node="2">{details}{summary}<span data-node="4">Week</span></summary><p data-node="5"><span data-node="6">Sources</span></p></details></main></div>"#
            )
        );
    }
}

fn progress(builder: &mut Builder, done: u64, words: &[u8]) {
    main(builder);
    builder.open(Role::Progress);
    builder.name(b"Fetch");
    builder.run(Run::Plain, words);
    builder.fraction(Fraction { done, total: 100 });
    builder.close();
    end(builder);
}

#[test]
fn a_progress_built_with_runs_has_its_value_text() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(&fixtures::patches(&mut view, 0, |b| progress(b, 42, b"42%")), &mut Vec::new());
    assert_eq!(page.html(), include_str!("golden/progress.html").trim_end());
}

#[test]
fn a_progress_that_moves_keeps_its_element_and_says_its_new_words() {
    const PROGRESS: NodeId = NodeId(3); // page, main, progress
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(&fixtures::patches(&mut view, 0, |b| progress(b, 42, b"42%")), &mut Vec::new());
    let mut ops = Vec::new();
    page.apply(&fixtures::patches(&mut view, 1, |b| progress(b, 43, b"43%")), &mut ops);
    assert_eq!(ops.len(), 2);
    for op in &ops {
        match op {
            Op::Attributes { node, .. } | Op::Text { node, .. } => assert_eq!(*node, PROGRESS),
            Op::Insert { .. }
            | Op::Remove { .. }
            | Op::Move { .. }
            | Op::Replace { .. }
            | Op::Value { .. }
            | Op::Choice { .. }
            | Op::Options { .. }
            | Op::Href { .. }
            | Op::Focus { .. }
            | Op::Reveal { .. }
            | Op::ScrollEnd { .. }
            | Op::HoldView { .. }
            | Op::PutView { .. }
            | Op::Measure { .. }
            | Op::ScrollScreen { .. }
            | Op::Component { .. } => unreachable!("progress updates its existing element"),
        }
    }
    assert_eq!(page.html(), include_str!("golden/progress-moved.html").trim_end());
}

fn ordered_list(builder: &mut Builder, first: Option<u32>) {
    main(builder);
    builder.open(Role::List);
    if let Some(first) = first {
        builder.ordered(first);
    }
    for word in [b"One".as_slice(), b"Two"] {
        builder.open(Role::Item);
        builder.text(Run::Plain, word);
        builder.close();
    }
    builder.close();
    end(builder);
}

#[test]
fn a_lists_order_replaces_its_tag_and_keeps_its_items() {
    for (before, after, tag, start) in [(None, Some(1), "ol", " start=\"1\""), (Some(1), None, "ul", "")] {
        let (mut page, mut view, mut ops) = (page(), View::new(&LIMITS), Vec::new());
        page.apply(&fixtures::patches(&mut view, 0, |b| ordered_list(b, before)), &mut Vec::new());
        page.apply(&fixtures::patches(&mut view, 1, |b| ordered_list(b, after)), &mut ops);
        assert_eq!(list_op_kinds(&ops), ["replace"]);
        assert_eq!(
            page.html(),
            format!(
                r#"<div><main data-node="2"><{tag} data-node="3"{start}><li data-node="4"><span data-node="5">One</span></li><li data-node="6"><span data-node="7">Two</span></li></{tag}></main></div>"#
            )
        );
    }
}

#[test]
fn a_lists_first_number_changes_only_attributes() {
    let (mut page, mut view, mut ops) = (page(), View::new(&LIMITS), Vec::new());
    page.apply(&fixtures::patches(&mut view, 0, |b| ordered_list(b, Some(1))), &mut Vec::new());
    page.apply(&fixtures::patches(&mut view, 1, |b| ordered_list(b, Some(4))), &mut ops);
    assert_eq!(list_op_kinds(&ops), ["attributes"]);
    assert_eq!(
        page.html(),
        r#"<div><main data-node="2"><ol data-node="3" start="4"><li data-node="4"><span data-node="5">One</span></li><li data-node="6"><span data-node="7">Two</span></li></ol></main></div>"#
    );
}

fn list_op_kinds(ops: &[Op]) -> Vec<&str> {
    ops.iter()
        .map(|op| match op {
            Op::Replace { .. } => "replace",
            Op::Attributes { .. } => "attributes",
            Op::Insert { .. }
            | Op::Remove { .. }
            | Op::Move { .. }
            | Op::Text { .. }
            | Op::Value { .. }
            | Op::Choice { .. }
            | Op::Options { .. }
            | Op::Href { .. }
            | Op::Focus { .. }
            | Op::Reveal { .. }
            | Op::ScrollEnd { .. }
            | Op::HoldView { .. }
            | Op::PutView { .. }
            | Op::Measure { .. }
            | Op::ScrollScreen { .. }
            | Op::Component { .. } => "other",
        })
        .collect()
}

#[test]
fn two_drawings_paint_their_fades_by_ids_of_their_own() {
    let (mut page, mut view) =
        (Page::new(fixtures::drawing_look(), &LIMITS, b"/", Primary::Control), View::new(&LIMITS));
    page.apply(
        &fixtures::patches(&mut view, 0, |b| {
            main(b);
            for _ in 0..2 {
                b.drawing(DrawingKind { owner: OWNER, kind: 0 }, b"Chart", b"fade", 128);
                b.text(Run::Plain, b"Fallback");
                b.close();
            }
            end(b);
        }),
        &mut Vec::new(),
    );
    let drawings: Vec<_> =
        view.tree().nodes().iter().filter(|node| node.role == Role::Drawing).map(|node| node.id).collect();
    assert_eq!(drawings.len(), 2, "the two drawings in this page");
    for node in &drawings {
        page.resized(*node, 100, 50, &mut Vec::new());
    }
    let html = page.html();
    assert_eq!(html.matches("<linearGradient ").count(), 2, "one gradient per drawing");
    let figures: Vec<_> =
        html.split("<figure").skip(1).map(|figure| figure.split("</figure>").next().unwrap()).collect();
    assert_eq!(figures.len(), 2, "the two figures in tree order");
    for (node, figure) in drawings.iter().zip(figures) {
        let id = format!("skein-ui-fade-{}-0", node.0);
        assert!(figure.contains(&format!("<linearGradient id=\"{id}\"")), "drawing {} owns its gradient", node.0);
        assert!(
            figure.contains(&format!(
                "<line x1=\"0\" y1=\"0\" x2=\"100\" y2=\"50\" stroke=\"url(#{id})\" data-fade=\"\""
            )),
            "drawing {} paints by its own gradient",
            node.0
        );
        assert_eq!(html.matches(&format!("id=\"{id}\"")).count(), 1, "drawing {} has a unique id", node.0);
    }
}

fn account(builder: &mut Builder, words: Option<&[u8]>) {
    main(builder);
    builder.open(Role::Disclosure);
    builder.name(b"Claude subscription");
    builder.description(b"Ready");
    if let Some(words) = words {
        builder.open(Role::Group);
        builder.state(State::ShownFolded);
        builder.text(Run::Plain, words);
        builder.close();
    }
    builder.open(Role::Paragraph);
    builder.text(Run::Plain, b"Sources");
    builder.close();
    builder.close();
    end(builder);
}

#[test]
fn shown_folded_children_render_after_the_summary_description() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(&fixtures::patches(&mut view, 0, |b| account(b, Some(b"Week"))), &mut Vec::new());
    assert_eq!(page.html(), include_str!("golden/shown-folded.html").trim_end());
}

#[test]
fn shown_folded_inserts_text_changes_and_removals_patch_the_summary() {
    let (mut page, mut view) = (page(), View::new(&LIMITS));
    page.apply(&fixtures::patches(&mut view, 0, |b| account(b, None)), &mut Vec::new());
    let mut ops = Vec::new();
    page.apply(&fixtures::patches(&mut view, 1, |b| account(b, Some(b"Week"))), &mut ops);
    let (head, text) = ops
        .iter()
        .find_map(|op| match op {
            Op::Insert { node, parent: NodeId(3), shown_folded: true, element, .. } => {
                assert_eq!(
                    crate::dom::print(element),
                    format!(
                        r#"<div data-node="{}" role="group"><span data-node="{}">Week</span></div>"#,
                        node.0,
                        node.0 + 1
                    )
                );
                Some((*node, NodeId(node.0 + 1)))
            }
            Op::Insert { .. }
            | Op::Remove { .. }
            | Op::Move { .. }
            | Op::Replace { .. }
            | Op::Attributes { .. }
            | Op::Value { .. }
            | Op::Choice { .. }
            | Op::Options { .. }
            | Op::Href { .. }
            | Op::Focus { .. }
            | Op::Reveal { .. }
            | Op::ScrollEnd { .. }
            | Op::HoldView { .. }
            | Op::PutView { .. }
            | Op::Measure { .. }
            | Op::ScrollScreen { .. }
            | Op::Component { .. }
            | Op::Text { .. } => None,
        })
        .expect("insert routes the shown-folded subtree into the disclosure summary");
    assert!(page.html().contains(&format!(r#"> Ready</span><div data-node="{}" role="group">"#, head.0)));
    ops.clear();
    page.apply(&fixtures::patches(&mut view, 2, |b| account(b, Some(b"Month"))), &mut ops);
    assert!(ops.iter().any(|op| match op {
        Op::Text { node, element } => *node == text && crate::dom::print(element).contains(">Month</span>"),
        Op::Insert { .. }
        | Op::Remove { .. }
        | Op::Move { .. }
        | Op::Replace { .. }
        | Op::Attributes { .. }
        | Op::Value { .. }
        | Op::Choice { .. }
        | Op::Options { .. }
        | Op::Href { .. }
        | Op::Focus { .. }
        | Op::Reveal { .. }
        | Op::ScrollEnd { .. }
        | Op::HoldView { .. }
        | Op::PutView { .. }
        | Op::Measure { .. }
        | Op::ScrollScreen { .. }
        | Op::Component { .. } => false,
    }));
    assert!(page.html().contains(">Month</span></div></summary><p"));
    ops.clear();
    page.apply(&fixtures::patches(&mut view, 3, |b| account(b, None)), &mut ops);
    assert!(ops.iter().any(|op| matches!(op, Op::Remove { node } if *node == head)));
    assert!(page.html().contains("> Ready</span></summary><p"));
}
