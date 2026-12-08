//! Debug-only disclosure fixture for the real browser story (skein/docs/design/ui/web/patches.md, 1).
use skein_lib::Token;
use skein_ui::{Binding, Builder, Owner, Role, Run, Shortcut, State};

#[cfg(target_arch = "wasm32")]
use skein_lib::Queue;
#[cfg(target_arch = "wasm32")]
use skein_ui::View;
#[cfg(target_arch = "wasm32")]
use skein_ui_web::{
    Look,
    inbox::Inbox,
    mapping::Primary,
    page::{Page, web::Dom},
};
#[cfg(target_arch = "wasm32")]
use std::{cell::RefCell, rc::Rc};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;

const OWNER: Owner = Owner { number: 1 };

#[cfg(target_arch = "wasm32")]
pub(super) fn start(mount: web_sys::Element, primary: Primary) {
    let limits = skein_ui_example_view::limits::limits();
    let page = Rc::new(RefCell::new(Page::new(
        Look {
            names: &[],
            pictures: &[],
            components: &[],
            elements: &[],
            decorative_text: &[],
            button_labels: &[],
            wrapped_disclosure_names: &[],
            draw: skein_ui_example_view::draw::draw,
        },
        &limits,
        b"folds",
        primary,
    )));
    let document = mount.owner_document().expect("document");
    let component = document.create_element("button").expect("button");
    component.set_attribute("data-component", "fixture").expect("component marker");
    component.set_text_content(Some("Component outside"));
    let clicked = component.clone();
    let listener = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
        clicked.set_attribute("data-pressed", "yes").expect("component press");
    });
    component.add_event_listener_with_callback("click", listener.as_ref().unchecked_ref()).expect("component listener");
    let inbox = Inbox::new();
    let dom = Dom::new(mount, &page, &inbox, |node, act| (node, act), &[]);
    let mut view = View::new(&limits);
    let mut builder = view.builder();
    let mut editing = true;
    let mut options_edits = 0_u64;
    let mut revision = 0_u64;
    let mut focus_options = false;
    build(&mut builder, editing, options_edits, focus_options);
    let mut patches = Queue::with_capacity(limits.patches);
    view.finish(builder, 0, &mut patches);
    let initial: Vec<_> = std::iter::from_fn(|| patches.pop()).collect();
    let mut ops = Vec::new();
    page.borrow_mut().apply(&initial, &mut ops);
    dom.apply(&ops);
    document.get_element_by_id("app").expect("mount").append_child(&component).expect("component mounted");
    // Escape removes the editor's form; the fixture can patch or reset retained disclosures.
    inbox.start(Box::new(move |inbox| {
        let _keep_dom_alive = (&dom, &listener);
        while let Some((node, act)) = inbox.next() {
            if let Some(bound) = view.act(node, act) {
                let document = web_sys::window().expect("window").document().expect("document");
                let status = document.query_selector("[role=status]").expect("status selector").expect("status");
                status.set_text_content(Some(&format!("Pressed {}", bound.binding.token.raw())));
                let token = bound.binding.token.raw();
                match token {
                    5 => editing = false,
                    7 => options_edits = options_edits.checked_add(1).expect("fixture patches fit"),
                    8 => {
                        web_sys::window()
                            .expect("window")
                            .history()
                            .expect("history")
                            .push_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some("?changed"))
                            .expect("same-origin query");
                        focus_options = true;
                    }
                    _ => continue,
                }
                revision = revision.checked_add(1).expect("fixture revision fits");
                let mut builder = view.builder();
                build(&mut builder, editing, options_edits, focus_options);
                view.finish(builder, revision, &mut patches);
                let patches: Vec<_> = std::iter::from_fn(|| patches.pop()).collect();
                let mut ops = Vec::new();
                page.borrow_mut().apply(&patches, &mut ops);
                dom.apply(&ops);
            }
        }
    }));
}

fn button(builder: &mut Builder, name: &[u8], token: u64) {
    builder.open(Role::Button);
    builder.name(name);
    builder.bind(Binding { owner: OWNER, token: Token::new(token) });
}
fn build(builder: &mut Builder, editing: bool, options_edits: u64, focus_options: bool) {
    builder.open(Role::Page);
    builder.open(Role::Main);
    builder.open(Role::Form);
    builder.name(b"Choices");
    button(builder, b"Form escape", 1);
    builder.shortcut(Shortcut::ESCAPE);
    builder.close();
    for (name, inside, folds) in [
        (b"Panel".as_slice(), b"Inside panel".as_slice(), true),
        (b"Plain".as_slice(), b"Inside plain".as_slice(), false),
        (b"Call".as_slice(), b"Inside call".as_slice(), false),
    ] {
        builder.open(Role::Disclosure);
        builder.name(name);
        if folds {
            builder.state(State::FoldsAway);
        }
        button(builder, inside, 2);
        builder.close();
        if folds {
            builder.open(Role::Menu);
            builder.name(b"Actions");
            builder.open(Role::MenuItem);
            builder.name(b"Menu item");
            builder.bind(Binding { owner: OWNER, token: Token::new(3) });
            builder.close();
            builder.close();
        }
        builder.close();
    }
    button(builder, b"Outside", 4);
    builder.close();
    builder.close();
    builder.open(Role::Disclosure);
    builder.name(b"Editor");
    if !focus_options {
        builder.focus(1);
    }
    if editing {
        builder.open(Role::Form);
        builder.name(b"Edit");
        builder.open(Role::TextField);
        builder.name(b"Name");
        builder.bind(Binding { owner: OWNER, token: Token::new(6) });
        builder.close();
        button(builder, b"Close editor", 5);
        builder.shortcut(Shortcut::ESCAPE);
        builder.close();
        builder.close();
    }
    builder.close();
    builder.open(Role::Disclosure);
    builder.name(if options_edits == 0 { b"Options" } else { b"Updated options" });
    if options_edits != 2 {
        builder.state(State::Expanded);
    }
    button(builder, b"Inside options", 9);
    if focus_options {
        builder.focus(0);
    }
    builder.close();
    builder.close();
    button(builder, b"Patch disclosure", 7);
    builder.close();
    button(builder, b"Change query", 8);
    builder.close();
    builder.open(Role::Status);
    builder.text(Run::Plain, b"No presses");
    builder.close();
    builder.close();
    builder.close();
}

#[cfg(test)]
mod tests {
    use super::{Builder, build};

    #[test]
    fn changing_the_query_moves_the_only_focus_request() {
        const UNEDITED: u64 = 0;
        let limits = skein_ui_example_view::limits::limits();
        for (focus_options, expected) in [(false, b"Editor".as_slice()), (true, b"Inside options".as_slice())] {
            let mut builder = Builder::new(&limits);
            build(&mut builder, true, UNEDITED, focus_options);
            let tree = builder.finish();
            let mut requests = tree.nodes().iter().filter(|node| node.focus.is_some());
            assert_eq!(requests.next().and_then(|node| node.name.as_deref()), Some(expected));
            assert!(requests.next().is_none());
        }
    }
}
