//! The browser half replays operations and copies events into the pure half.
//! Patches preserve mounted controls (skein/docs/design/ui/web/patches.md, 1).

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use skein_ui::{Act, NodeId};
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{
    Document, Element, HtmlElement, HtmlInputElement, HtmlOptionElement, HtmlSelectElement, HtmlTextAreaElement,
    KeyboardEvent, MouseEvent, Node, ResizeObserver, ResizeObserverEntry, WheelEvent,
};

use super::{Escape, Event, Op, Page, measure::pixels, scroll};
use crate::{
    dom::{Child, Element as Model},
    inbox::Inbox,
};

mod components;
pub use components::{Component, Constructor};

// A report may render and measure a bound log before its scroll listener returns.
type Listener = (String, bool, bool, Closure<dyn Fn(web_sys::Event)>);
const OPEN_FOLDING_DISCLOSURES: &str = "details[open][data-folds-away]";

/// Owns the mount's listeners and resize observer until the page ends.
pub struct Dom {
    document: Rc<Mounted>,
    listeners: Vec<Listener>,
    fold: RefCell<super::fold::Fold>,
    _resize: Closure<dyn FnMut(js_sys::Array, ResizeObserver)>,
}

impl Dom {
    #[expect(clippy::too_many_lines, reason = "The listeners share one event dispatch path (ui/web/patches.md, 1).")]
    pub fn new<R: 'static>(
        mount: Element,
        page: &Rc<RefCell<Page<'static>>>,
        inbox: &Rc<Inbox<R>>,
        wrap: fn(NodeId, Act) -> R,
        components: &'static [Constructor],
    ) -> Self {
        let document = Rc::new(Mounted {
            document: mount.owner_document().expect("mount has its document"),
            page: Rc::clone(page),
            mount,
            nodes: RefCell::new(BTreeMap::new()),
            observer: RefCell::new(None),
            constructors: components,
            components: RefCell::new(BTreeMap::new()),
            views: RefCell::new(BTreeMap::new()),
            report: {
                let inbox = Rc::clone(inbox);
                Rc::new(move |node, act| inbox.raise(wrap(node, act)))
            },
        });
        let (target, model) = (Rc::clone(&document), Rc::clone(page));
        let resize = Closure::new(move |entries: js_sys::Array, _: ResizeObserver| {
            for entry in entries.iter() {
                let entry: ResizeObserverEntry = entry.unchecked_into();
                if let Some(node) = target.id(&entry.target()) {
                    let size = entry.content_rect();
                    let mut ops = Vec::new();
                    model.borrow_mut().resized(node, pixels(size.width()), pixels(size.height()), &mut ops);
                    target.apply(&ops);
                }
            }
        });
        let observer = ResizeObserver::new(resize.as_ref().unchecked_ref()).expect("resize observer is available");
        *document.observer.borrow_mut() = Some(observer);
        let mut listeners = Vec::new();
        for (kind, on_document, capture) in [
            ("click", true, true),
            ("mousedown", false, true),
            ("input", false, true),
            ("compositionend", false, true),
            ("keydown", false, true),
            ("keydown", true, true),
            ("keydown", true, false),
            ("change", false, true),
            ("cancel", false, true),
            ("close", false, true),
            ("focusin", false, true),
            ("scroll", false, true),
            ("wheel", false, true),
        ] {
            let (target, model, reports) = (Rc::clone(&document), Rc::clone(page), Rc::clone(inbox));
            let listener = Closure::new(move |event: web_sys::Event| {
                let Some(element) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                    return;
                };
                let in_component = element.closest("[data-component]").expect("component selector").is_some();
                if let Some(key) = event.dyn_ref::<KeyboardEvent>() {
                    let name = key.key();
                    let (whole_document, intercept) = match name.as_str() {
                        "PageUp" | "PageDown" => (true, true),
                        "Escape" | "ArrowLeft" | "ArrowRight" => (true, false),
                        _ => (false, true),
                    };
                    if whole_document != on_document
                        || intercept != capture
                        || (whole_document && intercept && in_component)
                        || (!capture && event.default_prevented())
                    {
                        return;
                    }
                    if name == "Escape" && !(key.ctrl_key() || key.meta_key() || key.alt_key() || key.shift_key()) {
                        target.escape(&event, &element);
                        return;
                    }
                }
                if let Some(mouse) = event.dyn_ref::<MouseEvent>()
                    && event.type_() == "click"
                {
                    target.click(mouse, &element, in_component, &reports, wrap);
                    return;
                }
                if in_component && event.type_() != "keydown" {
                    return;
                }
                if let Some(wheel) = event.dyn_ref::<WheelEvent>() {
                    target.wheel(&element, wheel);
                    return;
                }
                if event.type_() == "mousedown" {
                    if target.nearest(&element).is_some_and(|node| model.borrow().press_keeps_focus(node)) {
                        event.prevent_default();
                    }
                    return;
                }
                let node = target.nearest(&element);
                let events = read(&event, &element, node, &target);
                for data in events {
                    let mut ops = Vec::new();
                    let act = model.borrow_mut().act(data, &mut ops);
                    if act.is_some() || !ops.is_empty() || event.type_() == "cancel" {
                        event.prevent_default();
                    }
                    target.apply(&ops);
                    if let Some((node, act)) = act {
                        if let Act::Submit = &act {
                            let mut before = Vec::new();
                            let input = model.borrow_mut().act(
                                Event::Input {
                                    node,
                                    value: value(&element).into_bytes().into_boxed_slice(),
                                    composing: false,
                                },
                                &mut before,
                            );
                            target.apply(&before);
                            if let Some((node, input)) = input {
                                reports.raise(wrap(node, input));
                            }
                        }
                        reports.raise(wrap(node, act));
                    }
                }
            });
            let event_target: &web_sys::EventTarget =
                if on_document { document.document.as_ref() } else { document.mount.as_ref() };
            event_target
                .add_event_listener_with_callback_and_bool(kind, listener.as_ref().unchecked_ref(), capture)
                .expect("mount accepts its listener");
            listeners.push((kind.into(), on_document, capture, listener));
        }
        Self { document, listeners, fold: RefCell::new(super::fold::Fold::default()), _resize: resize }
    }

    /// Release the page's borrow before replay: focus may report synchronously.
    pub fn apply(&self, ops: &[Op]) {
        self.apply_with_focus(ops, false);
    }

    /// Apply an in-place navigation without scrolling to focus targets.
    /// Explicit reveals, log scrolling and native dialog focus are unchanged.
    pub fn apply_keeping_scroll(&self, ops: &[Op]) {
        self.apply_with_focus(ops, true);
    }

    fn apply_with_focus(&self, ops: &[Op], prevent_focus_scroll: bool) {
        let location = self.document.document.default_view().expect("mounted document has its window").location();
        let address = format!(
            "{}{}",
            location.pathname().expect("page path is readable"),
            location.search().expect("page query is readable")
        );
        let address_moved = self.fold.borrow_mut().moved(address.as_bytes());
        self.document.apply_with_focus(ops, prevent_focus_scroll, address_moved);
    }
}

impl Drop for Dom {
    fn drop(&mut self) {
        self.document.remove_components();
        if let Some(observer) = self.document.observer.borrow_mut().take() {
            observer.disconnect();
        }
        for (kind, on_document, capture, listener) in &self.listeners {
            let event_target: &web_sys::EventTarget =
                if *on_document { self.document.document.as_ref() } else { self.document.mount.as_ref() };
            event_target
                .remove_event_listener_with_callback_and_bool(kind, listener.as_ref().unchecked_ref(), *capture)
                .expect("registered listener can be removed");
        }
    }
}

#[derive(Clone)]
struct Group {
    element: Element,
    roots: Vec<Node>,
}
struct Mounted {
    document: Document,
    page: Rc<RefCell<Page<'static>>>,
    mount: Element,
    nodes: RefCell<BTreeMap<NodeId, Group>>,
    observer: RefCell<Option<ResizeObserver>>,
    constructors: &'static [Constructor],
    components: RefCell<BTreeMap<NodeId, components::Instance>>,
    views: RefCell<BTreeMap<NodeId, Vec<(NodeId, f64)>>>,
    report: Rc<dyn Fn(NodeId, Act)>,
}

impl Mounted {
    fn click<R>(
        &self,
        mouse: &MouseEvent,
        element: &Element,
        in_component: bool,
        reports: &Inbox<R>,
        wrap: fn(NodeId, Act) -> R,
    ) {
        self.fold_away(Some(element));
        let target = self.node_in_mount(element);
        let mut ops = Vec::new();
        let close = self.page.borrow_mut().act(Event::PressPastForm { target }, &mut ops);
        let landed = if let Some(node) = target
            && !in_component
        {
            let data = click_event(mouse, element, node, self);
            self.page.borrow_mut().act(data, &mut ops)
        } else {
            self.press_outside(&mut ops);
            None
        };
        // Folding a form or a menu does not cancel the outside control's default press.
        if landed.is_some() {
            mouse.prevent_default();
        }
        self.apply(&ops);
        if close.is_some() || landed.is_some() {
            reports.raise_all(close.into_iter().chain(landed).map(|(node, act)| wrap(node, act)));
        }
    }

    fn node_in_mount(&self, element: &Element) -> Option<NodeId> {
        self.mount.contains(Some(element)).then(|| self.nearest(element)).flatten()
    }

    fn escape(&self, event: &web_sys::Event, element: &Element) {
        let focus = self.node_in_mount(element);
        let disclosure_open = self.mount.query_selector(OPEN_FOLDING_DISCLOSURES).expect("panel selector").is_some();
        let mut ops = Vec::new();
        let escape = self.page.borrow_mut().escape(focus, disclosure_open, &mut ops);
        let report = match escape {
            Escape::FoldDisclosures => {
                self.fold_away(None);
                None
            }
            Escape::Press(node) => self.page.borrow_mut().press(node, &mut ops),
            Escape::Pass => None,
        };
        if escape != Escape::Pass || !ops.is_empty() {
            event.prevent_default();
        }
        self.apply(&ops);
        if let Some((node, act)) = report {
            (self.report)(node, act);
        }
    }

    fn press_outside(&self, ops: &mut Vec<Op>) {
        let focus_taken = self.document.active_element().is_some_and(|active| {
            active.tag_name() != "BODY"
                && self
                    .page
                    .borrow()
                    .menu
                    .is_some_and(|menu| self.group(menu).roots.iter().all(|root| !root.contains(Some(&active))))
        });
        self.page.borrow_mut().act(Event::PressOutside { focus_taken }, ops);
    }

    // The page owns panel folding, without an application report (ui/web/patches.md, 1).
    // A target is an outside press; no target is Escape, with focus restored inside.
    fn fold_away(&self, target: Option<&Element>) {
        let details = self.mount.query_selector_all(OPEN_FOLDING_DISCLOSURES).expect("panel selector");
        for index in (0..details.length()).rev() {
            let detail: Element = details.item(index).expect("selected panel exists").unchecked_into();
            if target.is_some_and(|target| detail.contains(Some(target))) {
                continue;
            }
            let restore =
                target.is_none() && self.document.active_element().is_some_and(|active| detail.contains(Some(&active)));
            detail.remove_attribute("open").expect("panel can be folded");
            if restore && let Some(summary) = detail.query_selector(":scope > summary").expect("summary selector") {
                summary.unchecked_ref::<HtmlElement>().focus().expect("panel summary accepts focus");
            }
        }
    }
    fn group(&self, node: NodeId) -> Group {
        self.nodes.borrow().get(&node).expect("operation names a mounted node").clone()
    }
    fn subtree_group(&self, node: NodeId) -> Group {
        let mut group = self.group(node);
        for child in self.nodes.borrow().values() {
            if group.element.contains(Some(&child.element)) {
                for root in &child.roots {
                    if !group.element.contains(Some(root))
                        && !group.roots.iter().any(|held| held.is_same_node(Some(root)))
                    {
                        group.roots.push(root.clone());
                    }
                }
            }
        }
        group
    }
    fn id(&self, element: &Element) -> Option<NodeId> {
        let node = NodeId(element.get_attribute("data-node")?.parse().ok()?);
        self.nodes.borrow().contains_key(&node).then_some(node)
    }
    fn nearest(&self, element: &Element) -> Option<NodeId> {
        if let Some(button) = element.closest("[aria-controls]").expect("menu button selector")
            && let Some(id) = button.get_attribute("aria-controls")
            && let Some(number) = id.strip_prefix("skein-ui-menu-")
        {
            return number.parse().ok().map(NodeId);
        }
        if let Some(node) = element.closest("[data-node]").expect("node selector").and_then(|e| self.id(&e)) {
            return Some(node);
        }
        self.nodes.borrow().iter().find_map(|(node, group)| group.element.is_same_node(Some(element)).then_some(*node))
    }
    fn make(&self, model: &Model, svg: bool) -> Vec<Node> {
        if model.tag.is_empty() {
            return self.children(&model.children, svg);
        }
        let svg = svg || model.tag == "svg";
        let element = if svg {
            self.document.create_element_ns(Some("http://www.w3.org/2000/svg"), &model.tag)
        } else {
            self.document.create_element(&model.tag)
        }
        .expect("mapping supplies an element name");
        attributes(&element, model, false);
        for child in self.children(&model.children, svg) {
            element.append_child(&child).expect("new element accepts its child");
        }
        vec![element.into()]
    }
    fn children(&self, children: &[Child], svg: bool) -> Vec<Node> {
        children
            .iter()
            .flat_map(|child| match child {
                Child::Element(element) => self.make(element, svg),
                Child::Text(text) => vec![self.document.create_text_node(text).into()],
            })
            .collect()
    }
    fn scan(&self, root: &Element) {
        let elements = root.query_selector_all("[data-node]").expect("node selector");
        for index in 0..elements.length() {
            let element: Element = elements.item(index).expect("selected element").unchecked_into();
            self.register_semantic(&element);
        }
    }
    fn register_semantic(&self, element: &Element) {
        if let Some(id) = element.get_attribute("data-node") {
            self.register(NodeId(id.parse().expect("node id is decimal")), element);
        }
    }
    fn register(&self, node: NodeId, element: &Element) {
        let mut roots: Vec<Node> = vec![element.clone().into()];
        if let Some(id) = element.get_attribute("id") {
            if id.starts_with("skein-ui-label-") {
                if let Some(label) = element.previous_element_sibling()
                    && label.get_attribute("for").as_ref() == Some(&id)
                {
                    roots.insert(0, label.into());
                } else if let Some(label) = element.next_element_sibling()
                    && label.get_attribute("for").as_ref() == Some(&id)
                {
                    roots.push(label.into());
                }
            }
            if id.starts_with("skein-ui-menu-")
                && let Some(button) = element.previous_element_sibling()
                && button.get_attribute("aria-controls").as_ref() == Some(&id)
            {
                roots.insert(0, button.into());
            }
        }
        if let Some(id) = element.get_attribute("aria-describedby")
            && let Some(description) = self.document.get_element_by_id(&id)
            && !element.contains(Some(&description))
        {
            roots.push(description.into());
        }
        self.nodes.borrow_mut().insert(node, Group { element: element.clone(), roots });
        if element.tag_name().eq_ignore_ascii_case("figure")
            && let Some(observer) = self.observer.borrow().as_ref()
        {
            observer.observe(element);
        }
    }
    fn options(&self, field: NodeId, menu: Option<NodeId>, active: Option<NodeId>) {
        let element = self.group(field).element;
        if let Some(menu) = menu {
            element.set_attribute("aria-autocomplete", "list").expect("autocomplete attribute");
            element
                .set_attribute("aria-controls", &format!("skein-ui-options-{}", menu.0))
                .expect("controls attribute");
            let items = self.group(menu).element.query_selector_all("[role=option]").expect("option selector");
            for index in 0..items.length() {
                let item = items.item(index).expect("option within list").unchecked_into::<Element>();
                if self.id(&item) == active {
                    item.set_attribute("aria-selected", "true").expect("selected attribute");
                } else {
                    item.remove_attribute("aria-selected").expect("selected attribute");
                }
            }
        } else {
            element.remove_attribute("aria-autocomplete").expect("autocomplete attribute");
            element.remove_attribute("aria-controls").expect("controls attribute");
        }
        if let Some(active) = active {
            element
                .set_attribute("aria-activedescendant", &format!("skein-ui-option-{}", active.0))
                .expect("active descendant attribute");
        } else {
            element.remove_attribute("aria-activedescendant").expect("active descendant attribute");
        }
    }
    fn affected_trees(&self, op: &Op, trees: &mut Vec<NodeId>) {
        let mut affected = Vec::new();
        match op {
            Op::Insert { parent, .. } if *parent != NodeId(0) => {
                affected.push(self.group(*parent).element);
            }
            Op::Move { node, parent, .. } => {
                if *parent != NodeId(0) {
                    affected.push(self.group(*parent).element);
                }
                if let Some(parent) = self
                    .group(*node)
                    .element
                    .parent_element()
                    .and_then(|parent| parent.closest("[data-node]").expect("parent selector"))
                {
                    affected.push(parent);
                }
            }
            Op::Remove { node } | Op::Replace { node, .. } | Op::Attributes { node, .. } => {
                let element = self.group(*node).element;
                affected.push(element.clone());
                if let Some(parent) =
                    element.parent_element().and_then(|parent| parent.closest("[data-node]").expect("parent selector"))
                {
                    affected.push(parent);
                }
            }
            Op::Insert { .. }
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
            | Op::Component { .. } => {}
        }
        for element in affected {
            if let Some(node) = self.id(&element)
                && !trees.contains(&node)
            {
                trees.push(node);
            }
        }
    }
    fn apply(&self, ops: &[Op]) {
        self.apply_with_focus(ops, false, false);
    }

    fn apply_with_focus(&self, ops: &[Op], prevent_focus_scroll: bool, address_moved: bool) {
        let mut trees = Vec::new();
        scroll::replay(ops, |part| match part {
            scroll::Turn::Now(op) => {
                self.affected_trees(op, &mut trees);
                self.apply_one(op, prevent_focus_scroll);
            }
            scroll::Turn::FinishWrites { requested_focus } => {
                if address_moved {
                    self.restore_disclosures();
                }
                self.finish_writes(std::mem::take(&mut trees), requested_focus);
            }
            scroll::Turn::Follow(node) => {
                self.views.borrow_mut().remove(&node);
                scroll::to_end(&self.group(node).element);
            }
            scroll::Turn::Restore(node) => self.put_view(node),
            scroll::Turn::Measure(node) => self.measure(node),
        });
    }

    fn restore_disclosures(&self) {
        let details =
            self.mount.query_selector_all("details[open], details[data-default-open]").expect("disclosure selector");
        for index in 0..details.length() {
            let detail: Element = details.item(index).expect("selected disclosure exists").unchecked_into();
            detail
                .toggle_attribute_with_force("open", detail.has_attribute("data-default-open"))
                .expect("disclosure can return to its default");
        }
    }

    fn apply_one(&self, op: &Op, prevent_focus_scroll: bool) {
        match op {
            Op::Insert { node, parent, before, shown_folded, element } => {
                self.insert(*node, *parent, *before, *shown_folded, element);
            }
            Op::Remove { node } => self.remove(*node),
            Op::Move { node, parent, before, shown_folded } => {
                self.move_group(*node, *parent, *before, *shown_folded);
            }
            Op::Replace { node, element } => self.refresh(*node, element, true, true),
            Op::Attributes { node, element, own_content_changed } => {
                self.refresh(*node, element, false, *own_content_changed);
            }
            Op::Text { node, element } => self.refresh(*node, element, false, true),
            Op::Component { node, component, made } => self.component(*node, *component, made),
            Op::Value { node, value: bytes } => {
                if self.components.borrow().contains_key(node) {
                    return;
                }
                let element = self.group(*node).element;
                let text = String::from_utf8_lossy(bytes);
                if let Some(input) = element.dyn_ref::<HtmlInputElement>() {
                    input.set_value(&text);
                } else if let Some(area) = element.dyn_ref::<HtmlTextAreaElement>() {
                    area.set_value(&text);
                }
            }
            Op::Options { field, menu, active } => self.options(*field, *menu, *active),
            Op::Choice { node, checked } => {
                let element = self.group(*node).element;
                if let Some(option) = element.dyn_ref::<HtmlOptionElement>() {
                    option.set_selected(*checked);
                } else {
                    element.unchecked_into::<HtmlInputElement>().set_checked(*checked);
                }
            }
            Op::Href { node, path } => self
                .group(*node)
                .element
                .set_attribute("href", &String::from_utf8_lossy(path))
                .expect("href is an attribute"),
            Op::Focus { node } => {
                let group = self.group(*node);
                let element = if group.element.get_attribute("role").as_deref() == Some("menu") {
                    group.roots[0].clone().unchecked_into::<Element>()
                } else if group.element.tag_name() == "DETAILS" {
                    group
                        .element
                        .query_selector(":scope > summary")
                        .expect("summary selector")
                        .expect("disclosure has a summary")
                } else {
                    group.element
                };
                if !element.has_attribute("tabindex")
                    && !["INPUT", "TEXTAREA", "BUTTON", "A", "SELECT", "SUMMARY"].contains(&element.tag_name().as_str())
                {
                    element.set_attribute("tabindex", "-1").expect("focus target accepts tabindex");
                }
                let target = element.unchecked_into::<HtmlElement>();
                if prevent_focus_scroll {
                    let options = web_sys::FocusOptions::new();
                    options.set_prevent_scroll(true);
                    target.focus_with_options(&options).expect("focus target is mounted");
                } else {
                    target.focus().expect("focus target is mounted");
                }
            }
            Op::Reveal { node } => {
                let options = web_sys::ScrollIntoViewOptions::new();
                options.set_block(web_sys::ScrollLogicalPosition::Nearest);
                options.set_inline(web_sys::ScrollLogicalPosition::Nearest);
                self.group(*node).element.scroll_into_view_with_scroll_into_view_options(&options);
            }
            Op::HoldView { node } => self.hold_view(*node),
            Op::ScrollEnd { .. } | Op::PutView { .. } | Op::Measure { .. } => {
                unreachable!("log work follows the writes");
            }
            Op::ScrollScreen { node, down } => self.scroll_screen(*node, *down),
        }
    }

    fn finish_writes(&self, trees: Vec<NodeId>, requested_focus: Option<NodeId>) {
        for node in trees {
            let tree = self.nodes.borrow().get(&node).map(|group| group.element.clone());
            if let Some(tree) = tree
                && tree.get_attribute("role").as_deref() == Some("treeitem")
            {
                self.tree_groups(&tree);
            }
        }
        let dialogs: Vec<_> = self
            .nodes
            .borrow()
            .values()
            .filter_map(|group| group.element.dyn_ref::<web_sys::HtmlDialogElement>().cloned())
            .collect();
        let requested = requested_focus.map(|node| self.group(node).element);
        for dialog in dialogs {
            if !dialog.open() && dialog.is_connected() {
                dialog.show_modal().expect("mounted dialog can be modal");
                // The replay gives an explicit target its focus after this turn's writes.
                if !requested.as_ref().is_some_and(|target| dialog.contains(Some(target))) {
                    let options = web_sys::FocusOptions::new();
                    options.set_prevent_scroll(true);
                    dialog.focus_with_options(&options).expect("shown dialog can take opening focus");
                }
            }
        }
    }

    fn measure(&self, node: NodeId) {
        let Some(element) = self.nodes.borrow().get(&node).map(|group| group.element.clone()) else {
            return;
        };
        let mut ops = Vec::new();
        let act = self.page.borrow_mut().act(scroll::measure(&element, node), &mut ops);
        self.apply(&ops);
        if let Some((node, act)) = act {
            (self.report)(node, act);
        }
    }

    fn scroll_screen(&self, node: NodeId, down: bool) {
        let element = self.group(node).element;
        let screen = (f64::from(element.client_height()) - self.line_height(&element)).max(1.0);
        scroll_to(&element, f64::from(element.scroll_top()) + if down { screen } else { -screen });
    }

    fn line_height(&self, element: &Element) -> f64 {
        let style = self
            .document
            .default_view()
            .expect("window")
            .get_computed_style(element)
            .expect("log style")
            .expect("mounted log has style");
        style
            .get_property_value("line-height")
            .expect("line height")
            .trim_end_matches("px")
            .parse::<f64>()
            .unwrap_or_else(|_| {
                style
                    .get_property_value("font-size")
                    .expect("font size")
                    .trim_end_matches("px")
                    .parse::<f64>()
                    .expect("computed font size")
                    * 1.2
            })
    }

    // A wheel's movement and follow decision share one turn, as a page key's do (ui/web/patches.md, 1).
    fn wheel(&self, element: &Element, event: &WheelEvent) {
        if !event.cancelable()
            || event.default_prevented()
            || event.ctrl_key()
            || event.meta_key()
            || event.alt_key()
            || event.shift_key()
            || event.delta_x() != 0.0
            || event.delta_y() == 0.0
            || !event.delta_y().is_finite()
        {
            return;
        }
        let Some(log) = element.closest("[role=log]").expect("log selector") else { return };
        let Some(node) = self.id(&log) else { return };
        if log.scroll_height() <= log.client_height() {
            return;
        }
        // A nested pane or control keeps its own native scrolling.
        let mut child = Some(element.clone());
        while let Some(element) = child {
            if element == log {
                break;
            }
            if ["TEXTAREA", "INPUT", "SELECT"].contains(&element.tag_name().as_str()) {
                return;
            }
            if element.scroll_height() > element.client_height() {
                let style = self
                    .document
                    .default_view()
                    .expect("window")
                    .get_computed_style(&element)
                    .expect("pane style")
                    .expect("mounted pane has style");
                let overflow = style.get_property_value("overflow-y").expect("vertical overflow");
                if ["auto", "scroll"].contains(&overflow.as_str()) {
                    return;
                }
            }
            child = element.parent_element();
        }
        let unit = match event.delta_mode() {
            0 => 1.0,
            1 => self.line_height(&log),
            2 => f64::from(log.client_height()),
            _ => return,
        };
        event.prevent_default();
        scroll_to(&log, f64::from(log.scroll_top()) + event.delta_y() * unit);
        self.measure(node);
    }

    // Four deepest entries reaching the screen bound the notes per log (ui/web/patches.md, 1).
    fn hold_view(&self, node: NodeId) {
        let element = self.group(node).element;
        let bounds = element.get_bounding_client_rect();
        let mut notes = Vec::new();
        self.view_entries(&element, bounds.top(), bounds.bottom(), &mut notes);
        self.views.borrow_mut().insert(node, notes);
    }

    fn view_entries(&self, element: &Element, top: f64, bottom: f64, notes: &mut Vec<(NodeId, f64)>) {
        let children = element.children();
        for index in 0..children.length() {
            if notes.len() == 4 {
                break;
            }
            let child = children.item(index).expect("child element");
            // The owner's reading status stays at the head while entries arrive below it.
            if child.get_attribute("role").as_deref() == Some("status") {
                continue;
            }
            let bounds = child.get_bounding_client_rect();
            // A display:contents wrapper has no box, but its entries do.
            if bounds.width() <= 0.0 && bounds.height() <= 0.0 {
                self.view_entries(&child, top, bottom, notes);
                continue;
            }
            if bounds.bottom() <= top || bounds.top() >= bottom {
                continue;
            }
            let before = notes.len();
            self.view_entries(&child, top, bottom, notes);
            if notes.len() == before
                && let Some(node) = self.id(&child)
            {
                notes.push((node, bounds.top()));
            }
        }
    }

    fn put_view(&self, node: NodeId) {
        let Some(notes) = self.views.borrow_mut().remove(&node) else {
            return;
        };
        let log = self.group(node).element;
        for (entry, top) in notes {
            let element = self.nodes.borrow().get(&entry).map(|group| group.element.clone());
            if let Some(element) = element
                && log.contains(Some(&element))
            {
                // Reading the rectangle flushes layout and the browser's own anchoring first.
                let moved = element.get_bounding_client_rect().top() - top;
                scroll_to(&log, f64::from(log.scroll_top()) + moved);
                break;
            }
        }
    }

    fn insert(&self, node: NodeId, parent: NodeId, before: Option<NodeId>, shown_folded: bool, model: &Model) {
        let semantic = super::semantic(model);
        if parent == NodeId(0) && semantic.attribute("data-node").is_none() {
            attributes(&self.mount, semantic, true);
            for child in self.children(&semantic.children, false) {
                self.mount.append_child(&child).expect("mount accepts the page");
            }
            if model.tag.is_empty() {
                for part in model.children.iter().filter_map(|child| match child {
                    Child::Element(part) if part.attribute("id").is_some() => Some(part),
                    Child::Element(_) | Child::Text(_) => None,
                }) {
                    let parent = self.mount.parent_node().expect("mount has a parent");
                    for root in self.make(part, false) {
                        parent
                            .insert_before(&root, self.mount.next_sibling().as_ref())
                            .expect("description follows the mount");
                    }
                }
            }
            self.register(node, &self.mount);
            self.scan(&self.mount);
            return;
        }
        let parent = if parent == NodeId(0) { self.mount.clone() } else { self.destination(parent, shown_folded) };
        let anchor = before
            .map(|node| self.group(node).roots[0].clone())
            .filter(|anchor| anchor.parent_node().is_some_and(|owner| owner.is_same_node(Some(&parent))))
            .or_else(|| if shown_folded { None } else { trailing_own(&parent) });
        super::mount_parts(
            &self.make(model, false),
            |root| {
                let description =
                    root.dyn_ref::<Element>().is_some_and(|root| root.id().starts_with("skein-ui-description-"));
                if description && parent.tag_name() == "SELECT" {
                    parent
                        .parent_node()
                        .expect("select has a parent")
                        .insert_before(root, parent.next_sibling().as_ref())
                        .expect("option description follows select");
                } else {
                    parent.insert_before(root, anchor.as_ref()).expect("insert anchor belongs to parent");
                }
            },
            |root| {
                if let Some(element) = root.dyn_ref::<Element>() {
                    self.register_semantic(element);
                    self.scan(element);
                }
            },
        );
    }
    fn destination(&self, node: NodeId, shown_folded: bool) -> Element {
        let element = self.group(node).element;
        if element.get_attribute("role").as_deref() == Some("treeitem") {
            let active = self.document.active_element().filter(|active| element.contains(Some(active)));
            let selection = active.as_ref().and_then(selection);
            Self::ungroup_tree(&element);
            if let Some(active) = active {
                active.unchecked_ref::<HtmlElement>().focus().expect("ungrouped focus remains mounted");
                if let Some((start, end, direction)) = selection {
                    restore_selection(&active, start, end, &direction);
                }
            }
        }
        if shown_folded {
            element.first_element_child().expect("disclosure has a summary")
        } else if element.tag_name() == "PRE" {
            element.query_selector("code").expect("code selector").expect("pre holds code")
        } else {
            element
        }
    }
    fn ungroup_tree(element: &Element) {
        let children = element.children();
        let groups: Vec<_> = (0..children.length())
            .filter_map(|index| children.item(index))
            .filter(|child| {
                child.get_attribute("role").as_deref() == Some("group") && !child.has_attribute("data-node")
            })
            .collect();
        for group in groups {
            while let Some(child) = group.first_child() {
                element.insert_before(&child, Some(&group)).expect("tree child stays in order");
            }
            element.remove_child(&group).expect("tree owns its group");
        }
    }
    fn tree_groups(&self, element: &Element) {
        let active = self.document.active_element().filter(|active| element.contains(Some(active)));
        let selection = active.as_ref().and_then(selection);
        Self::ungroup_tree(element);
        let children = element.child_nodes();
        let children: Vec<_> = (0..children.length()).filter_map(|index| children.item(index)).collect();
        let mut wrapper: Option<Element> = None;
        for child in children {
            if !child.parent_node().is_some_and(|parent| parent.is_same_node(Some(element))) {
                continue;
            }
            let item = child.dyn_ref::<Element>().filter(|child| {
                child.get_attribute("role").as_deref() == Some("treeitem") && child.has_attribute("data-node")
            });
            if let Some(item) = item {
                let group = wrapper.get_or_insert_with(|| {
                    let group = self.document.create_element("div").expect("group element");
                    group.set_attribute("role", "group").expect("group role");
                    element.insert_before(&group, Some(&child)).expect("group precedes its run");
                    group
                });
                for root in self.group(self.id(item).expect("tree item is registered")).roots {
                    group.append_child(&root).expect("group accepts tree item and companions");
                }
            } else {
                wrapper = None;
            }
        }
        if let Some(active) = active {
            active.unchecked_ref::<HtmlElement>().focus().expect("grouped focus remains mounted");
            if let Some((start, end, direction)) = selection {
                restore_selection(&active, start, end, &direction);
            }
        }
    }
    fn remove(&self, node: NodeId) {
        let group = self.subtree_group(node);
        let removed: Vec<_> = self
            .nodes
            .borrow()
            .iter()
            .filter_map(|(id, child)| {
                group
                    .roots
                    .iter()
                    .any(|root| root.contains(Some(&child.element)))
                    .then_some((*id, child.element.clone()))
            })
            .collect();
        for (id, element) in removed {
            self.views.borrow_mut().remove(&id);
            if let Some(observer) = self.observer.borrow().as_ref() {
                observer.unobserve(&element);
            }
            self.remove_component(id);
            self.nodes.borrow_mut().remove(&id);
        }
        for root in group.roots {
            root.parent_node().expect("removed node has parent").remove_child(&root).expect("held child");
        }
    }
    fn move_group(&self, node: NodeId, parent: NodeId, before: Option<NodeId>, shown_folded: bool) {
        let group = self.subtree_group(node);
        let active = self
            .document
            .active_element()
            .filter(|element| group.roots.iter().any(|root| root.contains(Some(element))));
        let selection = active.as_ref().and_then(selection);
        let parent = self.destination(parent, shown_folded);
        let anchor = before
            .map(|node| self.group(node).roots[0].clone())
            .filter(|anchor| anchor.parent_node().is_some_and(|owner| owner.is_same_node(Some(&parent))))
            .or_else(|| if shown_folded { None } else { trailing_own(&parent) });
        for root in group.roots {
            let description =
                root.dyn_ref::<Element>().is_some_and(|root| root.id().starts_with("skein-ui-description-"));
            if parent.tag_name() == "SELECT" && description {
                parent
                    .parent_node()
                    .expect("select has a parent")
                    .insert_before(&root, parent.next_sibling().as_ref())
                    .expect("option description follows select");
            } else {
                parent.insert_before(&root, anchor.as_ref()).expect("move anchor belongs to parent");
            }
        }
        if let Some(element) = active {
            element.unchecked_ref::<HtmlElement>().focus().expect("moved focus remains mounted");
            if let Some((start, end, direction)) = selection {
                restore_selection(&element, start, end, &direction);
            }
        }
    }
    fn refresh(&self, node: NodeId, model: &Model, replace: bool, own_content_changed: bool) {
        let mut group = self.group(node);
        let own = super::semantic(model);
        if own.attribute("data-component").is_none() {
            self.remove_component(node);
        }
        if replace {
            let replacement: Element = self.make(own, false)[0].clone().unchecked_into();
            let children = self.semantic_children(&group.element);
            let destination = if replacement.tag_name() == "PRE" {
                replacement.query_selector("code").expect("code selector").expect("code destination")
            } else {
                replacement.clone()
            };
            for child in children {
                let in_summary = child.parent_element().is_some_and(|parent| parent.tag_name() == "SUMMARY");
                let destination = if in_summary {
                    replacement.first_element_child().expect("disclosure has a summary")
                } else {
                    destination.clone()
                };
                let anchor = if in_summary { None } else { trailing_own(&destination) };
                destination.insert_before(&child, anchor.as_ref()).expect("replacement accepts semantic children");
            }
            group
                .element
                .parent_node()
                .expect("replacement parent")
                .replace_child(&replacement, &group.element)
                .expect("replace held node");
            let old = group.element.clone();
            for root in &mut group.roots {
                if root.is_same_node(Some(&old)) {
                    *root = replacement.clone().into();
                }
            }
            if let Some(observer) = self.observer.borrow().as_ref() {
                observer.unobserve(&old);
                if replacement.tag_name().eq_ignore_ascii_case("figure") {
                    observer.observe(&replacement);
                }
            }
            group.element = replacement;
            self.nodes.borrow_mut().insert(node, group.clone());
        } else {
            attributes(&group.element, own, group.element.is_same_node(Some(&self.mount)));
            if own_content_changed
                && group.element.tag_name() != "TEXTAREA"
                && own.attribute("data-component").is_none()
            {
                self.content(&group.element, own);
            }
        }
        self.companions(node, model);
    }
    fn semantic_children(&self, element: &Element) -> Vec<Node> {
        let mut result = Vec::new();
        let children = element.children();
        for index in 0..children.length() {
            let child = children.item(index).expect("element child");
            if let Some(node) = self.id(&child) {
                result.extend(self.group(node).roots);
            } else {
                result.extend(self.semantic_children(&child));
            }
        }
        result
    }
    fn content(&self, element: &Element, model: &Model) {
        let mut kept = Vec::new();
        let semantic = self.semantic_children(element);
        let nodes = element.child_nodes();
        let children: Vec<_> = (0..nodes.length()).map(|index| nodes.item(index).expect("child node")).collect();
        for child in children {
            // Companions stay with children; a disclosure keeps its focusable summary.
            let preserve = semantic.iter().any(|root| root.is_same_node(Some(&child)))
                || child.dyn_ref::<Element>().is_some_and(|e| {
                    e.tag_name() == "SUMMARY" || e.query_selector("[data-node]").expect("node selector").is_some()
                });
            if preserve {
                kept.push(child);
            } else {
                element.remove_child(&child).expect("own child");
            }
        }
        let mut anchor = kept.first().cloned();
        for child in &model.children {
            if let Child::Element(part) = child
                && let Some(wrapper) = kept.iter().find_map(|node| {
                    node.dyn_ref::<Element>().filter(|e| {
                        !e.has_attribute("data-node")
                            && e.tag_name().eq_ignore_ascii_case(&part.tag)
                            && !semantic.iter().any(|root| root.is_same_node(Some(node)))
                    })
                })
            {
                if part.tag == "summary" {
                    attributes(wrapper, part, false);
                }
                self.content(wrapper, part);
                continue;
            }
            for node in self.children(
                std::slice::from_ref(child),
                element.namespace_uri().as_deref() == Some("http://www.w3.org/2000/svg"),
            ) {
                let trailing = node.dyn_ref::<Element>().is_some_and(|e| {
                    (element.tag_name() != "SUMMARY" && e.id().starts_with("skein-ui-description-"))
                        || e.id().starts_with("skein-ui-state-")
                });
                let before = if trailing { None } else { anchor.as_ref() };
                element.insert_before(&node, before).expect("own content surrounds semantic children");
                if !trailing {
                    anchor = node.next_sibling();
                }
            }
        }
    }
    fn option_description(&self, node: NodeId, model: &Model) {
        let group = self.group(node);
        let parent = group.element.closest("select").expect("select selector").expect("option has a select");
        let container = parent.parent_node().expect("select has a parent");
        for companion in group.roots.iter().skip(1) {
            companion
                .parent_node()
                .expect("description is mounted")
                .remove_child(companion)
                .expect("remove description");
        }
        let mut roots = vec![group.element.clone().into()];
        if model.tag.is_empty() {
            for part in model.children.iter().filter_map(|child| match child {
                Child::Element(part) if part.attribute("data-node").is_none() => Some(part),
                Child::Element(_) | Child::Text(_) => None,
            }) {
                for root in self.make(part, false) {
                    container
                        .insert_before(&root, parent.next_sibling().as_ref())
                        .expect("option description follows select");
                    roots.push(root);
                }
            }
        }
        self.nodes.borrow_mut().get_mut(&node).expect("mounted option").roots = roots;
    }
    fn companions(&self, node: NodeId, model: &Model) {
        let group = self.group(node);
        if group.element.tag_name() == "OPTION" {
            self.option_description(node, model);
            return;
        }
        let parent = group.element.parent_node().expect("mapped node is mounted");
        let mut anchor = group.roots.last().and_then(Node::next_sibling);
        let parts: Vec<&Model> = if model.tag.is_empty() {
            model
                .children
                .iter()
                .filter_map(|c| match c {
                    Child::Element(e) => Some(e),
                    Child::Text(_) => None,
                })
                .collect()
        } else {
            vec![model]
        };
        let mut roots = Vec::new();
        for (index, part) in parts.iter().enumerate().rev() {
            let root: Node = if part.attribute("data-node").is_some() || !model.tag.is_empty() {
                group.element.clone().into()
            } else if let Some(existing) = group
                .roots
                .get(index)
                .and_then(|n| n.dyn_ref::<Element>())
                .filter(|e| !e.is_same_node(Some(&group.element)) && e.tag_name().eq_ignore_ascii_case(&part.tag))
            {
                attributes(existing, part, false);
                self.content(existing, part);
                existing.clone().into()
            } else {
                self.make(part, false)[0].clone()
            };
            if !same(root.next_sibling().as_ref(), anchor.as_ref()) {
                parent.insert_before(&root, anchor.as_ref()).expect("companion belongs beside its node");
            }
            anchor = Some(root.clone());
            roots.insert(0, root);
        }
        for old in &group.roots {
            if !roots.iter().any(|root| root.is_same_node(Some(old))) {
                parent.remove_child(old).expect("old companion");
            }
        }
        self.nodes.borrow_mut().get_mut(&node).expect("mounted node").roots = roots;
    }
}

// Own state words and descriptions follow all semantic children (ui/web/elements.md).
fn trailing_own(element: &Element) -> Option<Node> {
    let id = element.get_attribute("data-node")?;
    let state = format!("skein-ui-state-{id}");
    let description = format!("skein-ui-description-{id}");
    let children = element.children();
    (0..children.length())
        .filter_map(|index| children.item(index))
        .find(|child| child.id() == state || child.id() == description)
        .map(Into::into)
}

fn attributes(element: &Element, model: &Model, mount: bool) {
    let disclosure = model.tag == "details";
    if disclosure {
        let default_open = model.attribute("data-default-open").is_some();
        if default_open != element.has_attribute("data-default-open") {
            element.toggle_attribute_with_force("open", default_open).expect("disclosure can take its default");
        }
    }
    let old = element.get_attribute_names();
    for name in old.iter().filter_map(|n| n.as_string()) {
        let native_open = name == "open" && ["DIALOG", "DETAILS"].contains(&element.tag_name().as_str());
        if model.attribute(&name).is_none() && !(native_open || name == "tabindex" || (mount && name == "id")) {
            element.remove_attribute(&name).expect("mapped attribute can be removed");
        }
    }
    for (name, value) in &model.attributes {
        if name == "open" && disclosure {
            continue;
        }
        if element.get_attribute(name).as_ref() != Some(value) {
            element.set_attribute(name, value).expect("mapped attribute can be set");
        }
    }
    if let Some(option) = element.dyn_ref::<HtmlOptionElement>() {
        option.set_selected(model.attribute("selected").is_some());
    }
    if let Some(input) = element.dyn_ref::<HtmlInputElement>()
        && ["checkbox", "radio"].contains(&input.type_().as_str())
    {
        input.set_checked(model.attribute("checked").is_some());
    }
}
fn same(left: Option<&Node>, right: Option<&Node>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => left.is_same_node(Some(right)),
        (None, None) => true,
        _ => false,
    }
}
fn value(element: &Element) -> String {
    if let Some(input) = element.dyn_ref::<HtmlInputElement>() {
        input.value()
    } else if let Some(area) = element.dyn_ref::<HtmlTextAreaElement>() {
        area.value()
    } else {
        String::new()
    }
}
fn selection(element: &Element) -> Option<(u32, u32, String)> {
    if let Some(input) = element.dyn_ref::<HtmlInputElement>() {
        Some((input.selection_start().ok()??, input.selection_end().ok()??, input.selection_direction().ok()??))
    } else if let Some(area) = element.dyn_ref::<HtmlTextAreaElement>() {
        Some((area.selection_start().ok()??, area.selection_end().ok()??, area.selection_direction().ok()??))
    } else {
        None
    }
}
fn restore_selection(element: &Element, start: u32, end: u32, direction: &str) {
    if let Some(input) = element.dyn_ref::<HtmlInputElement>() {
        input.set_selection_range_with_direction(start, end, direction).expect("moved input preserves its selection");
    }
    if let Some(area) = element.dyn_ref::<HtmlTextAreaElement>() {
        area.set_selection_range_with_direction(start, end, direction).expect("moved area preserves its selection");
    }
}
fn read(event: &web_sys::Event, element: &Element, node: Option<NodeId>, document: &Mounted) -> Vec<Event> {
    let mut out = Vec::new();
    if let Some(key) = event.dyn_ref::<KeyboardEvent>() {
        let in_component = element.closest("[data-component]").expect("component selector").is_some();
        let in_field = in_component
            || ["INPUT", "TEXTAREA", "SELECT"].contains(&element.tag_name().as_str())
            || element.dyn_ref::<HtmlElement>().is_some_and(HtmlElement::is_content_editable);
        out.push(Event::Key {
            key: key.key().into_bytes().into_boxed_slice(),
            code: key.code().into_bytes().into_boxed_slice(),
            control: key.ctrl_key(),
            meta: key.meta_key(),
            alt: key.alt_key(),
            shift: key.shift_key(),
            in_field,
            composing: key.is_composing(),
        });
        if in_component {
            return out;
        }
        if key.key() == "Enter"
            && let Some(node) = node
        {
            out.push(Event::Enter { node, shift: key.shift_key(), composing: key.is_composing() });
        }
        return out;
    }
    let Some(node) = node else {
        return out;
    };
    match event.type_().as_str() {
        "input" => out.push(Event::Input {
            node,
            value: value(element).into_bytes().into_boxed_slice(),
            composing: event.dyn_ref::<web_sys::InputEvent>().is_some_and(web_sys::InputEvent::is_composing),
        }),
        "compositionend" => {
            out.push(Event::CompositionEnd { node, value: value(element).into_bytes().into_boxed_slice() });
        }
        "change" => {
            if let Some(select) = element.dyn_ref::<HtmlSelectElement>() {
                if let Ok(index) = u32::try_from(select.selected_index())
                    && let Some(option) = select.options().item(index)
                    && let Some(option) = document.id(&option)
                {
                    out.push(Event::Choose { select: node, option });
                }
            } else {
                out.push(Event::Change { node });
            }
        }
        "cancel" => out.push(Event::Cancel { dialog: node }),
        "close" => out.push(Event::Closed { dialog: node }),
        "focusin" => out.push(Event::Focused { node }),
        "scroll" => out.push(scroll::measure(element, node)),
        _ => {}
    }
    out
}
fn click_event(mouse: &MouseEvent, element: &Element, node: NodeId, document: &Mounted) -> Event {
    if element.closest("svg").expect("SVG selector").is_some() {
        drawing_event(mouse, node, document)
    } else {
        Event::Click {
            node,
            modifier: mouse.ctrl_key()
                || mouse.meta_key()
                || mouse.alt_key()
                || mouse.shift_key()
                || mouse.button() != 0,
        }
    }
}
fn drawing_event(mouse: &MouseEvent, node: NodeId, document: &Mounted) -> Event {
    let figure = document.group(node).element;
    let marks = figure
        .query_selector_all("svg g, svg line, svg polyline, svg path, svg rect, svg circle, svg text")
        .expect("mark selector");
    let mut under = Vec::new();
    for element in
        document.document.elements_from_point(coordinate(mouse.client_x()), coordinate(mouse.client_y())).iter()
    {
        let element: Element = element.unchecked_into();
        for index in 0..marks.length() {
            if marks.item(index).expect("mark index").is_same_node(Some(&element)) {
                under.push(index);
                break;
            }
        }
    }
    let bounds = figure.get_bounding_client_rect();
    Event::Drawing {
        node,
        under: under.into_boxed_slice(),
        x: pixels(f64::from(mouse.client_x()) - bounds.left()),
        y: pixels(f64::from(mouse.client_y()) - bounds.top()),
    }
}

fn coordinate(value: i32) -> f32 {
    value.to_string().parse().expect("CSS coordinate is a number")
}

impl scroll::Scroll for Element {
    fn top(&self) -> i32 {
        self.scroll_top()
    }

    fn height(&self) -> i32 {
        self.scroll_height()
    }

    fn viewport(&self) -> i32 {
        self.client_height()
    }

    fn set_top(&self, top: i32) {
        self.set_scroll_top(top);
    }
}

fn scroll_to(element: &Element, top: f64) {
    js_sys::Reflect::set(element, &"scrollTop".into(), &wasm_bindgen::JsValue::from_f64(top))
        .expect("scroll position is writable");
}
