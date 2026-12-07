//! Patches applied in place, with the host deciding each document operation.
//! Log measurements and view keeping follow skein/docs/design/ui/web/patches.md, 1.

use std::collections::BTreeMap;

use skein_lib::{List, usize_of};
use skein_ui::{
    Act, Attribute, Limits, LogEdge, Made, Modifier, NodeId, Patch, Role, Shortcut, State,
    scene::{Point, Scene},
};

mod components;
#[cfg(any(test, target_arch = "wasm32"))]
mod fold;
#[cfg(any(test, target_arch = "wasm32"))]
mod measure;
#[cfg(any(test, target_arch = "wasm32"))]
mod scroll;
#[cfg(target_arch = "wasm32")]
pub mod web;

use crate::{
    Look,
    dom::{self, Child, Element},
    mapping::{Primary, Words},
    svg,
};

/// The platform replays operations in order, with a tree's focus request (`Focus` then `Reveal`)
/// and log settlement and measurement following writes.
#[derive(Clone, PartialEq, Eq, Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "component operations carry a whole node without a separate allocation (ui/web/elements.md, 5)"
)]
pub enum Op {
    Insert { node: NodeId, parent: NodeId, before: Option<NodeId>, shown_folded: bool, element: Element },
    Remove { node: NodeId },
    Move { node: NodeId, parent: NodeId, before: Option<NodeId>, shown_folded: bool },
    Replace { node: NodeId, element: Element },
    Attributes { node: NodeId, element: Element, own_content_changed: bool },
    Text { node: NodeId, element: Element },
    Value { node: NodeId, value: Box<[u8]> },
    Choice { node: NodeId, checked: bool },
    Options { field: NodeId, menu: Option<NodeId>, active: Option<NodeId> },
    Href { node: NodeId, path: Box<[u8]> },
    Focus { node: NodeId },
    Reveal { node: NodeId },
    ScrollEnd { node: NodeId },
    HoldView { node: NodeId },
    PutView { node: NodeId },
    Measure { node: NodeId },
    ScrollScreen { node: NodeId, down: bool },
    Component { node: NodeId, component: usize, made: Made },
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "scene dimensions, log following and pending scrolls are independent"
)]
struct Held {
    made: Made,
    parent: NodeId,
    children: Vec<NodeId>,
    element: Element,
    size: Option<(u16, u16)>,
    drawn: Option<Element>,
    scene_width: bool,
    scene_height: bool,
    href: Option<Box<[u8]>>,
    follow_log: bool,
    end_requested: bool,
    measured: Option<(i32, i32, i32)>,
    near_head: Option<(i32, i32)>,
    near_foot: Option<(i32, i32)>,
    input: Box<[u8]>,
}

#[derive(Clone, Copy)]
struct Options {
    field: NodeId,
    active: Option<NodeId>,
}

// Insert companions before looking them up. Registration gets only the new parts,
// not their parent or any of their existing siblings.
#[cfg(any(test, target_arch = "wasm32"))]
pub(super) fn mount_parts<T>(parts: &[T], mut mount: impl FnMut(&T), register: impl FnMut(&T)) {
    parts.iter().for_each(&mut mount);
    parts.iter().for_each(register);
}

/// The semantic nodes and their document model, sharing the view's limits.
pub struct Page<'a> {
    look: Look<'a>,
    prefix: &'a [u8],
    primary: Primary,
    words: Words<'a>,
    nodes: BTreeMap<NodeId, Held>,
    roots: Vec<NodeId>,
    links: Vec<NodeId>,
    href_revision: Option<u64>,
    #[cfg(test)]
    link_order_visits: usize,
    focused: Option<NodeId>,
    pub(crate) scene: Option<Scene>,
    limits: Limits,
    limit: u32,
    act_bytes: u32,
    menu: Option<NodeId>,
    options: BTreeMap<NodeId, Options>,
    option_menus: usize,
    #[cfg(test)]
    option_visits: usize,
    option_enter: Option<NodeId>,
    composition_end: Option<(NodeId, Box<[u8]>)>,
}

impl<'a> Page<'a> {
    #[must_use]
    pub fn new(look: Look<'a>, limits: &Limits, prefix: &'a [u8], primary: Primary) -> Self {
        Self {
            look,
            prefix,
            primary,
            words: Words::ENGLISH,
            nodes: BTreeMap::new(),
            roots: Vec::new(),
            links: Vec::new(),
            href_revision: None,
            #[cfg(test)]
            link_order_visits: 0,
            focused: None,
            scene: None,
            limits: *limits,
            limit: limits.nodes,
            act_bytes: limits.drawing_bytes,
            menu: None,
            options: BTreeMap::new(),
            option_menus: 0,
            #[cfg(test)]
            option_visits: 0,
            option_enter: None,
            composition_end: None,
        }
    }

    /// Set the page part's words before its first patch.
    pub fn words(&mut self, words: Words<'a>) {
        assert!(self.nodes.is_empty(), "the page's words come before its first patch");
        self.words = words;
    }

    #[expect(
        clippy::too_many_lines,
        reason = "patch ordering keeps log state changes before the final measurements (ui/web/patches.md, 1)"
    )]
    pub fn apply(&mut self, patches: &[Patch], ops: &mut Vec<Op>) {
        if patches.is_empty() {
            return;
        }
        for (node, held) in &self.nodes {
            if held.made.attribute.role == Role::Log && !held.follow_log {
                ops.push(Op::HoldView { node: *node });
            }
        }
        let mut focus = None;
        let mut reorder_links = false;
        for patch in patches {
            match patch {
                Patch::Insert { nodes, .. } => {
                    for made in nodes {
                        reorder_links |= internal_link(&made.attribute);
                        if made.attribute.focus.is_some() {
                            focus = Some(made.id);
                        }
                    }
                }
                Patch::Attribute { node, attribute } => {
                    if attribute.focus.is_some() && attribute.focus != self.held(*node).made.attribute.focus {
                        focus = Some(*node);
                    }
                }
                Patch::Remove { .. } | Patch::Move { .. } | Patch::Text { .. } | Patch::Value { .. } => {}
            }
            match patch {
                Patch::Insert { parent, before, nodes } => self.insert(*parent, *before, nodes, ops),
                Patch::Remove { node } => reorder_links |= self.remove(*node, ops),
                Patch::Move { node, parent, before } => {
                    reorder_links |= !self.links.is_empty();
                    let old_parent = self.held(*node).parent;
                    self.detach(*node, old_parent);
                    self.attach(*node, *parent, *before);
                    self.nodes.get_mut(node).expect("held node").parent = *parent;
                    ops.push(Op::Move {
                        node: *node,
                        parent: *parent,
                        before: *before,
                        shown_folded: self.shown_folded(*node),
                    });
                }
                Patch::Text { node, text } => {
                    self.held(*node);
                    self.nodes.get_mut(node).expect("held node").made.text.clone_from(text);
                    self.remap(*node);
                    ops.push(Op::Text { node: *node, element: self.own_element(*node) });
                }
                Patch::Attribute { node, attribute } => {
                    let was_shown_folded = self.shown_folded(*node);
                    let held = self.nodes.get_mut(node).expect("held node");
                    reorder_links |= internal_link(attribute) != internal_link(&held.made.attribute);
                    match (option_menu(&held.made.attribute), option_menu(attribute)) {
                        (false, true) => self.option_menus += 1,
                        (true, false) => self.option_menus -= 1,
                        (false, false) | (true, true) => {}
                    }
                    if (attribute.role == Role::Log || (attribute.role == Role::List && attribute.bound))
                        && held.made.attribute.states.as_slice().contains(&State::Busy)
                        && !attribute.states.as_slice().contains(&State::Busy)
                    {
                        held.near_head = None;
                        held.near_foot = None;
                    }
                    if attribute.role == Role::Log {
                        if attribute.end_request.is_some() && attribute.end_request != held.made.attribute.end_request {
                            held.end_requested = true;
                            held.follow_log = true;
                        } else if attribute.states.as_slice().contains(&State::Continues) && !held.end_requested {
                            held.follow_log = false;
                        }
                    }
                    let was_drawn = held.drawn.is_some();
                    held.made.attribute = attribute.as_ref().clone();
                    let previous = self.remap(*node);
                    self.draw(*node);
                    let element = self.own_element(*node);
                    let old = semantic(&previous);
                    let new = semantic(&element);
                    if new.tag == old.tag {
                        let removed_component =
                            old.attribute("data-component").is_some() && new.attribute("data-component").is_none();
                        let own_content_changed = was_drawn || removed_component || old.children != new.children;
                        ops.push(Op::Attributes { node: *node, element, own_content_changed });
                    } else {
                        ops.push(Op::Replace { node: *node, element });
                    }
                    if was_shown_folded != self.shown_folded(*node) {
                        let parent = self.held(*node).parent;
                        let children = &self.held(parent).children;
                        let at = children.iter().position(|child| child == node).expect("child belongs to parent");
                        ops.push(Op::Move {
                            node: *node,
                            parent,
                            before: children.get(at + 1).copied(),
                            shown_folded: self.shown_folded(*node),
                        });
                    }
                }
                Patch::Value { node, value } => {
                    self.held(*node);
                    let held = self.nodes.get_mut(node).expect("held node");
                    held.made.value.clone_from(value);
                    held.input = value.as_ref().map_or_else(Box::<[u8]>::default, |value| value.text.clone());
                    self.remap(*node);
                    let value = value.as_ref().map_or_else(|| Vec::new().into_boxed_slice(), |v| v.text.clone());
                    ops.push(Op::Value { node: *node, value });
                }
            }
            match patch {
                Patch::Attribute { node, .. }
                | Patch::Text { node, .. }
                | Patch::Value { node, .. }
                | Patch::Move { node, .. } => self.component_op(*node, ops),
                Patch::Insert { .. } | Patch::Remove { .. } => {}
            }
        }
        self.sync_options(ops);
        self.collection_sizes(ops);
        self.href_revision = None;
        if reorder_links {
            self.reorder_links();
        }
        if let Some(node) = focus.filter(|node| self.nodes.contains_key(node)) {
            self.focused = Some(node);
            ops.push(Op::Focus { node });
            ops.push(Op::Reveal { node });
        }
        self.finish_logs(ops);
    }

    fn finish_logs(&self, ops: &mut Vec<Op>) {
        for (node, held) in &self.nodes {
            if held.made.attribute.role == Role::Log {
                if held.follow_log {
                    ops.push(Op::ScrollEnd { node: *node });
                } else {
                    ops.push(Op::PutView { node: *node });
                }
            }
        }
        for (node, held) in &self.nodes {
            if (held.made.attribute.role == Role::Log || held.made.attribute.role == Role::List)
                && held.made.attribute.bound
            {
                ops.push(Op::Measure { node: *node });
            }
        }
    }

    /// The mount's focus listener reports the nearest semantic node.
    pub fn focused(&mut self, node: NodeId) {
        self.held(node);
        self.focused = Some(node);
    }

    pub fn resized(&mut self, node: NodeId, width: u16, height: u16, ops: &mut Vec<Op>) {
        self.held(node);
        let held = self.nodes.get_mut(&node).expect("held node");
        if held.made.attribute.drawing.is_none() {
            return;
        }
        if held.size == Some((width, height)) {
            return;
        }
        held.size = Some((width, height));
        self.draw(node);
        self.attribute_op(node, true, ops);
    }

    #[must_use]
    pub fn html(&self) -> String {
        let mut outer = Element::new("");
        for root in &self.roots {
            outer.append(self.render(*root));
        }
        dom::print(&outer)
    }

    #[must_use]
    pub fn links(&self) -> &[NodeId] {
        &self.links
    }

    #[cfg(test)]
    pub(crate) const fn link_order_visits(&self) -> usize {
        self.link_order_visits
    }

    fn reorder_links(&mut self) {
        self.links.clear();
        let mut order = Vec::new();
        for root in &self.roots {
            self.preorder(*root, &mut order);
        }
        #[cfg(test)]
        {
            self.link_order_visits += order.len();
        }
        for node in order {
            if internal_link(&self.held(node).made.attribute) {
                self.links.push(node);
            }
        }
    }

    /// Resolve internal links after patches or a change to the owner's bindings.
    /// The owner changes `revision` whenever a link's path could have changed,
    /// even if its view produced no patches.
    pub fn resolve_links(
        &mut self,
        revision: u64,
        mut href: impl FnMut(NodeId) -> Option<Box<[u8]>>,
        ops: &mut Vec<Op>,
    ) {
        if self.href_revision == Some(revision) {
            return;
        }
        for at in 0..self.links.len() {
            let node = self.links[at];
            if let Some(path) = href(node) {
                self.set_href(node, &path, ops);
            }
        }
        self.href_revision = Some(revision);
    }

    pub fn set_href(&mut self, node: NodeId, path: &[u8], ops: &mut Vec<Op>) {
        let held = self.nodes.get_mut(&node).expect("held node");
        if held.href.as_deref() == Some(path) {
            return;
        }
        held.href = Some(path.into());
        if held.made.attribute.linked && held.made.attribute.external.is_none() {
            // An address update changes only the href, not derived list or option attributes.
            semantic_mut(&mut held.element).set("href", &String::from_utf8_lossy(path));
        }
        ops.push(Op::Href { node, path: path.into() });
    }

    fn collection_sizes(&mut self, ops: &mut Vec<Op>) {
        let items: Vec<_> = self
            .nodes
            .iter()
            .filter_map(|(node, held)| held.made.attribute.role.is_list_item().then_some(*node))
            .collect();
        for node in items {
            let mut parent = self.held(node).parent;
            let mut count = None;
            while parent != NodeId(0) {
                let held = self.held(parent);
                if self.held(node).made.attribute.role == Role::TreeItem && held.made.attribute.role == Role::TreeItem {
                    break;
                }
                if held.made.attribute.role.is_list() {
                    count = held.made.attribute.count.map(|count| count.to_string());
                    break;
                }
                parent = held.parent;
            }
            let held = self.nodes.get_mut(&node).expect("held item");
            let element = semantic_mut(&mut held.element);
            if element.attribute("aria-setsize") == count.as_deref() {
                continue;
            }
            if let Some(count) = count {
                element.set("aria-setsize", &count);
            } else {
                element.remove("aria-setsize");
            }
            self.attribute_op(node, false, ops);
        }
    }

    fn held(&self, node: NodeId) -> &Held {
        self.nodes.get(&node).expect("patch names a held node")
    }

    fn siblings(&mut self, parent: NodeId) -> &mut Vec<NodeId> {
        if parent == NodeId(0) {
            &mut self.roots
        } else {
            self.held(parent);
            &mut self.nodes.get_mut(&parent).expect("held parent").children
        }
    }

    fn attach(&mut self, node: NodeId, parent: NodeId, before: Option<NodeId>) {
        let siblings = self.siblings(parent);
        let index = before.map_or(siblings.len(), |before| {
            siblings.iter().position(|sibling| *sibling == before).expect("patch names a held sibling")
        });
        siblings.insert(index, node);
    }

    fn detach(&mut self, node: NodeId, parent: NodeId) {
        let siblings = self.siblings(parent);
        let index = siblings.iter().position(|sibling| *sibling == node).expect("held child has its parent");
        siblings.remove(index);
    }

    fn insert(&mut self, parent: NodeId, before: Option<NodeId>, nodes: &[Made], ops: &mut Vec<Op>) {
        assert!(!nodes.is_empty(), "insert holds a subtree");
        let mut open = Vec::new();
        for (index, made) in nodes.iter().enumerate() {
            assert!(self.nodes.len() < usize_of(self.limit), "page fits the view's node limit");
            while open.last().is_some_and(|(_, end)| index >= *end) {
                open.pop();
            }
            let node_parent = open.last().map_or(parent, |(node, _)| *node);
            let element = components::element(made, &self.look, self.prefix, self.primary, &self.words);
            let held = Held {
                made: made.clone(),
                parent: node_parent,
                children: Vec::new(),
                element,
                size: None,
                drawn: None,
                scene_width: false,
                scene_height: false,
                href: None,
                follow_log: !made.attribute.states.as_slice().contains(&State::Continues),
                end_requested: false,
                measured: None,
                near_head: None,
                near_foot: None,
                input: made.value.as_ref().map_or_else(Box::<[u8]>::default, |value| value.text.clone()),
            };
            if option_menu(&made.attribute) {
                self.option_menus += 1;
            }
            assert!(self.nodes.insert(made.id, held).is_none(), "inserted node has a fresh identity");
            self.attach(made.id, node_parent, if index == 0 { before } else { None });
            let end = index + usize_of(made.size);
            assert!(made.size > 0 && end <= nodes.len(), "insert subtree is contained");
            open.push((made.id, end));
        }
        let node = nodes[0].id;
        ops.push(Op::Insert {
            node,
            parent,
            before,
            shown_folded: self.shown_folded(node),
            element: self.render(node),
        });
        for made in nodes {
            self.component_op(made.id, ops);
        }
    }

    fn preorder(&self, node: NodeId, out: &mut Vec<NodeId>) {
        out.push(node);
        for child in &self.held(node).children {
            self.preorder(*child, out);
        }
    }

    fn find_in(&self, node: NodeId, test: &impl Fn(&Attribute) -> bool) -> Option<NodeId> {
        let held = self.held(node);
        if test(&held.made.attribute) {
            return Some(node);
        }
        held.children.iter().find_map(|child| self.find_in(*child, test))
    }

    fn remove(&mut self, node: NodeId, ops: &mut Vec<Op>) -> bool {
        let parent = self.held(node).parent;
        let mut removed = Vec::new();
        self.preorder(node, &mut removed);
        let took_focus = self.focused.is_some_and(|focus| removed.contains(&focus));
        let mut ancestor = parent;
        let mut focus = None;
        if took_focus {
            while ancestor != NodeId(0) {
                let held = self.held(ancestor);
                if held.made.attribute.role.is_focusable() {
                    focus = Some(ancestor);
                    break;
                }
                ancestor = held.parent;
            }
        }
        self.detach(node, parent);
        if self.menu.is_some_and(|menu| removed.contains(&menu)) {
            self.menu = None;
        }
        let mut removed_link = false;
        for node in removed {
            let held = self.nodes.remove(&node).expect("removed subtree was held");
            removed_link |= internal_link(&held.made.attribute);
            if option_menu(&held.made.attribute) {
                self.option_menus -= 1;
            }
        }
        ops.push(Op::Remove { node });
        if took_focus {
            if focus.is_none() {
                let mut order = Vec::new();
                for root in &self.roots {
                    self.preorder(*root, &mut order);
                }
                focus = order.into_iter().find(|node| self.held(*node).made.attribute.role == Role::Main);
            }
            self.focused = focus;
            if let Some(node) = focus {
                ops.push(Op::Focus { node });
            }
        }
        removed_link
    }

    fn remap(&mut self, node: NodeId) -> Element {
        let held = self.nodes.get_mut(&node).expect("held node");
        let mapped = components::element(&held.made, &self.look, self.prefix, self.primary, &self.words);
        let previous = std::mem::replace(&mut held.element, mapped);
        if held.made.attribute.role == Role::Menu && !held.made.attribute.states.as_slice().contains(&State::Options) {
            menu_element(&mut held.element, self.menu == Some(node));
        }
        if held.made.attribute.linked
            && held.made.attribute.external.is_none()
            && let Some(path) = &held.href
        {
            semantic_mut(&mut held.element).set("href", &String::from_utf8_lossy(path));
        }
        previous
    }

    fn draw(&mut self, node: NodeId) {
        let held = self.nodes.get_mut(&node).expect("held node");
        held.drawn = None;
        held.scene_width = false;
        held.scene_height = false;
        if components::index(&held.made, &self.look).is_some() {
            return;
        }
        if let Some(drawing) = &held.made.attribute.drawing
            && let Some((width, height)) = held.size
        {
            let scene = self.scene.get_or_insert_with(|| Scene::new(&self.limits));
            scene.clear();
            if (self.look.draw)(drawing.kind, &drawing.data, width, height, scene) && !scene.refused() {
                held.scene_width = scene.width().is_some();
                held.scene_height = scene.height().is_some();
                held.drawn =
                    Some(svg::draw(scene, self.look.names, width, height, &format!("skein-ui-fade-{}", node.0)));
            }
        }
    }

    fn own_element(&self, node: NodeId) -> Element {
        let held = self.held(node);
        let mut element = held.element.clone();
        if held.made.attribute.role == Role::Log && !held.follow_log {
            semantic_mut(&mut element).set("data-log-away", "");
        }
        if let Some(svg) = &held.drawn {
            let core = semantic_mut(&mut element);
            core.set("data-drawn", "");
            if held.scene_width {
                core.set("data-scene-width", "");
            }
            if held.scene_height {
                core.set("data-scene-height", "");
            }
            core.children.insert(0, Child::Element(svg.clone()));
        }
        element
    }

    fn attribute_op(&self, node: NodeId, own_content_changed: bool, ops: &mut Vec<Op>) {
        ops.push(Op::Attributes { node, element: self.own_element(node), own_content_changed });
    }

    fn shown_folded(&self, node: NodeId) -> bool {
        self.held(node).made.attribute.states.as_slice().contains(&State::ShownFolded)
    }

    fn render(&self, node: NodeId) -> Element {
        let mut element = self.own_element(node);
        let core = semantic_mut(&mut element);
        let destination = if core.tag == "pre" {
            match core.children.first_mut().expect("code has a code element") {
                Child::Element(contents) => contents,
                Child::Text(_) => unreachable!("code is an element"),
            }
        } else {
            core
        };
        let description = if self.held(node).made.attribute.role.describes_inside()
            && self.held(node).made.attribute.description.is_some()
        {
            destination.children.pop()
        } else {
            None
        };
        let state = if self.held(node).made.attribute.states.as_slice().contains(&State::Completed) {
            destination.children.pop()
        } else {
            None
        };
        let mut tree_group = None;
        let mut option_descriptions = Vec::new();
        for child in &self.held(node).children {
            let rendered = self.render(*child);
            if self.held(node).made.attribute.role == Role::Disclosure && self.shown_folded(*child) {
                match destination.children.first_mut().expect("disclosure has a summary") {
                    Child::Element(summary) => summary.append(rendered),
                    Child::Text(_) => unreachable!("summary is an element"),
                }
                continue;
            }
            if self.held(node).made.attribute.role == Role::TreeItem {
                if self.held(*child).made.attribute.role == Role::TreeItem {
                    let group = tree_group.get_or_insert_with(|| {
                        let mut group = Element::new("div");
                        group.set("role", "group");
                        group
                    });
                    group.append(rendered);
                    continue;
                }
                if let Some(group) = tree_group.take() {
                    destination.append(group);
                }
            }
            if self.held(node).made.attribute.role == Role::Select && rendered.tag.is_empty() {
                for part in rendered.children {
                    match part {
                        Child::Element(part) if part.attribute("data-node").is_some() => destination.append(part),
                        part @ (Child::Element(_) | Child::Text(_)) => option_descriptions.push(part),
                    }
                }
            } else {
                destination.append(rendered);
            }
        }
        if let Some(group) = tree_group {
            destination.append(group);
        }
        if let Some(state) = state {
            destination.children.push(state);
        }
        if let Some(description) = description {
            destination.children.push(description);
        }
        if !option_descriptions.is_empty() {
            if !element.tag.is_empty() {
                let mut pair = Element::new("");
                pair.append(element);
                element = pair;
            }
            element.children.extend(option_descriptions);
        }
        element
    }
}

fn semantic(element: &Element) -> &Element {
    if element.tag.is_empty() {
        for child in &element.children {
            if let Child::Element(child) = child
                && child.attribute("data-node").is_some()
            {
                return child;
            }
        }
        if let Some(Child::Element(first)) = element.children.first() {
            return first;
        }
        unreachable!("node fragment has its semantic element");
    }
    element
}

pub(crate) fn semantic_mut(element: &mut Element) -> &mut Element {
    if element.tag.is_empty() {
        let index = element
            .children
            .iter()
            .position(|child| match child {
                Child::Element(child) => child.attribute("data-node").is_some(),
                Child::Text(_) => false,
            })
            .unwrap_or(0);
        match element.children.get_mut(index).expect("fragment has its semantic element") {
            Child::Element(child) => return child,
            Child::Text(_) => unreachable!("semantic element is an element"),
        }
    }
    element
}

/// Platform events as data; shortcut interpretation belongs to the page.
/// For an unmapped press, `focus_taken` preserves an outside control's focus.
#[derive(Clone, Debug)]
pub enum Event {
    Click {
        node: NodeId,
        modifier: bool,
    },
    PressOutside {
        focus_taken: bool,
    },
    PressPastForm {
        target: Option<NodeId>,
    },
    Input {
        node: NodeId,
        value: Box<[u8]>,
        composing: bool,
    },
    CompositionEnd {
        node: NodeId,
        value: Box<[u8]>,
    },
    Enter {
        node: NodeId,
        shift: bool,
        composing: bool,
    },
    Change {
        node: NodeId,
    },
    Choose {
        select: NodeId,
        option: NodeId,
    },
    Cancel {
        dialog: NodeId,
    },
    Closed {
        dialog: NodeId,
    },
    Focused {
        node: NodeId,
    },
    Scrolled {
        node: NodeId,
        top: i32,
        height: i32,
        viewport: i32,
    },
    Drawing {
        node: NodeId,
        under: Box<[u32]>,
        x: u16,
        y: u16,
    },
    Key {
        key: Box<[u8]>,
        code: Box<[u8]>,
        control: bool,
        meta: bool,
        alt: bool,
        shift: bool,
        in_field: bool,
        composing: bool,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Escape {
    Pass,
    FoldDisclosures,
    Press(NodeId),
}

impl Page<'_> {
    pub fn act(&mut self, event: Event, ops: &mut Vec<Op>) -> Option<(NodeId, Act)> {
        let (node, act) = self.event(event, ops)?;
        if act == Act::Press {
            return self.press(node, ops);
        }
        Some((node, act))
    }

    /// A pointer's press on this node leaves the focus where it was (ui/web/patches.md, 1).
    #[must_use]
    pub fn press_keeps_focus(&self, node: NodeId) -> bool {
        let node = self.pressed(node);
        self.held(node).made.attribute.states.as_slice().contains(&State::ToLogEnd)
            || self.options.keys().any(|menu| self.option_items(*menu).contains(&node))
    }

    fn press(&mut self, node: NodeId, ops: &mut Vec<Op>) -> Option<(NodeId, Act)> {
        if self.held(node).made.attribute.states.as_slice().contains(&State::ToLogEnd) {
            let mut logs = Vec::new();
            for (log, held) in &mut self.nodes {
                if held.made.attribute.role == Role::Log {
                    held.end_requested = true;
                    held.follow_log = true;
                    logs.push(*log);
                }
            }
            for log in logs {
                self.attribute_op(log, false, ops);
                ops.push(Op::ScrollEnd { node: log });
            }
        }
        self.held(node).made.attribute.bound.then_some((node, Act::Press))
    }

    fn event(&mut self, event: Event, ops: &mut Vec<Op>) -> Option<(NodeId, Act)> {
        match event {
            Event::Click { node, modifier } => self.click(node, modifier, ops),
            Event::PressOutside { focus_taken } => {
                self.close_menu_outside(None, focus_taken, ops);
                None
            }
            Event::PressPastForm { target } => Some((self.pressed_past_form(target)?, Act::Press)),
            Event::Input { node, value, composing } => {
                let held = self.nodes.get_mut(&node).expect("input names a held node");
                held.input.clone_from(&value);
                if self.composition_end.take().is_some_and(|(ended, text)| ended == node && text == value) {
                    return None;
                }
                let a = &self.held(node).made.attribute;
                if !composing && enabled(a) && a.bound && a.role.is_text_field() {
                    Some((node, Act::Input { value }))
                } else {
                    None
                }
            }
            Event::CompositionEnd { node, value } => {
                let held = self.nodes.get_mut(&node).expect("composition names a held node");
                held.input.clone_from(&value);
                self.composition_end = Some((node, value.clone()));
                let a = &self.held(node).made.attribute;
                if enabled(a) && a.bound && a.role.is_text_field() { Some((node, Act::Input { value })) } else { None }
            }
            Event::Enter { node, shift, composing } => {
                self.composition_end = None;
                if self.option_enter.take() == Some(node) {
                    return None;
                }
                let a = &self.held(node).made.attribute;
                if !composing
                    && enabled(a)
                    && a.bound
                    && a.states.as_slice().contains(&State::SubmitsOnEnter)
                    && (a.role == Role::TextField || (a.role == Role::TextArea && !shift))
                {
                    Some((node, Act::Submit))
                } else {
                    None
                }
            }
            Event::Change { node } => {
                let a = &self.held(node).made.attribute;
                if enabled(a) && a.bound && a.role.is_toggle() {
                    let state = if a.role == Role::Choice { State::Selected } else { State::Pressed };
                    ops.push(Op::Choice { node, checked: a.states.as_slice().contains(&state) });
                    Some((node, Act::Toggle))
                } else {
                    None
                }
            }
            Event::Choose { select, option } => self.choose(select, option, ops),
            Event::Cancel { dialog } => {
                self.held(dialog);
                self.attribute_op(dialog, false, ops);
                if self.menu.is_some() {
                    self.close_menu(true, ops);
                    return None;
                }
                Some((self.escape_in(dialog)?, Act::Press))
            }
            Event::Closed { dialog } => {
                self.held(dialog);
                self.attribute_op(dialog, false, ops);
                None
            }
            Event::Focused { node } => {
                self.focused(node);
                None
            }
            Event::Scrolled { node, top, height, viewport } => self.scrolled(node, top, height, viewport, ops),
            Event::Drawing { node, under, x, y } => {
                self.close_menu_outside(Some(node), false, ops);
                let a = &self.held(node).made.attribute;
                if !enabled(a) || !a.bound || a.role != Role::Drawing || self.held(node).size.is_none() {
                    return None;
                }
                self.draw(node);
                self.held(node).drawn.as_ref()?;
                let mut data = List::with_capacity(self.act_bytes);
                let scene = self.scene.as_ref()?;
                let (box_width, _) = self.held(node).size?;
                let point = scene_point(Point { x, y }, scene.width(), box_width);
                if !scene.refused() && scene.act_at(&under, point, &mut data) {
                    Some((node, Act::Drawing { data: data.into_boxed() }))
                } else {
                    None
                }
            }
            event @ Event::Key { .. } => self.key(event, ops),
        }
    }

    // A measure and a person's scroll share the same rules (ui/web/patches.md, 1).
    fn scrolled(
        &mut self,
        node: NodeId,
        top: i32,
        height: i32,
        viewport: i32,
        ops: &mut Vec<Op>,
    ) -> Option<(NodeId, Act)> {
        let held = self.nodes.get_mut(&node).expect("held node");
        let log = held.made.attribute.role == Role::Log;
        let bound_list = held.made.attribute.role == Role::List && held.made.attribute.bound;
        if (!log && !bound_list) || viewport <= 0 {
            return None;
        }
        let continues = held.made.attribute.states.as_slice().contains(&State::Continues);
        let busy = held.made.attribute.states.as_slice().contains(&State::Busy);
        let at_end = top.saturating_add(viewport) >= height.saturating_sub(1) && !continues;
        let mut changed = false;
        if log {
            if held.measured.is_some_and(|(before, _, _)| top < before) || at_end {
                held.end_requested = false;
            }
            held.measured = Some((top, height, viewport));
            let follow = at_end || held.end_requested;
            changed = held.follow_log != follow;
            held.follow_log = follow;
        }
        let foot = height.saturating_sub(top).saturating_sub(viewport);
        let zone = i64::from(viewport) * 3;
        if i64::from(top) * 2 >= zone {
            held.near_head = if busy { Some((top, height)) } else { None };
        }
        if !continues || i64::from(foot) * 2 >= zone {
            held.near_foot = if busy { Some((foot, height)) } else { None };
        }
        let edge = if !held.made.attribute.bound {
            None
        } else if log && i64::from(top) * 2 < zone && report_near(&mut held.near_head, top, height, viewport, busy) {
            Some(LogEdge::Head)
        } else if continues
            && (log || !busy)
            && i64::from(foot) * 2 < zone
            && report_near(&mut held.near_foot, foot, height, viewport, busy)
        {
            Some(LogEdge::Foot)
        } else {
            None
        };
        if changed {
            self.attribute_op(node, false, ops);
        }
        edge.map(|edge| (node, Act::Near { edge }))
    }

    fn choose(&self, select: NodeId, option: NodeId, ops: &mut Vec<Op>) -> Option<(NodeId, Act)> {
        let held = self.held(select);
        if held.made.attribute.role != Role::Select || !enabled(&held.made.attribute) {
            return None;
        }
        let options: Vec<_> = held
            .children
            .iter()
            .copied()
            .filter(|child| self.held(*child).made.attribute.role == Role::Option)
            .collect();
        if !options.contains(&option) {
            return None;
        }
        for node in options {
            ops.push(Op::Choice {
                node,
                checked: self.held(node).made.attribute.states.as_slice().contains(&State::Selected),
            });
        }
        let a = &self.held(option).made.attribute;
        (enabled(a) && a.bound).then_some((option, Act::Press))
    }

    fn pressed(&self, node: NodeId) -> NodeId {
        let mut at = node;
        while at != NodeId(0) {
            let held = self.held(at);
            if held.made.attribute.role.is_pressable() {
                return at;
            }
            at = held.parent;
        }
        node
    }

    fn click(&mut self, node: NodeId, modifier: bool, ops: &mut Vec<Op>) -> Option<(NodeId, Act)> {
        self.close_menu_outside(Some(node), false, ops);
        let node = self.pressed(node);
        let a = &self.held(node).made.attribute;
        if !enabled(a) {
            return None;
        }
        if a.role == Role::Menu && a.states.as_slice().contains(&State::Options) {
            return None;
        }
        if a.role == Role::Menu {
            let open = self.menu != Some(node);
            self.close_menu(true, ops);
            if open {
                self.menu = Some(node);
                menu_element(&mut self.nodes.get_mut(&node).expect("held menu").element, true);
                self.attribute_op(node, true, ops);
                if let Some(item) = self.menu_items(node).first() {
                    ops.push(Op::Focus { node: *item });
                }
            }
            return None;
        }
        if a.role == Role::Link && (modifier || a.external.is_some()) {
            return None;
        }
        if (a.bound || a.states.as_slice().contains(&State::ToLogEnd)) && a.role.is_pressable() {
            if a.role == Role::MenuItem {
                self.close_menu(true, ops);
            }
            Some((node, Act::Press))
        } else {
            None
        }
    }

    fn key(&mut self, event: Event, ops: &mut Vec<Op>) -> Option<(NodeId, Act)> {
        let Event::Key { key, code, control, meta, alt, shift, in_field, composing } = event else {
            unreachable!("key event")
        };
        self.option_enter = None;
        if shift {
            return None;
        }
        let modifier = if !control && !meta && !alt {
            Some(Modifier::Plain)
        } else if alt && !control && !meta {
            Some(Modifier::Alt)
        } else if !alt
            && match self.primary {
                Primary::Control => control && !meta,
                Primary::Meta => meta && !control,
            }
        {
            Some(Modifier::Primary)
        } else {
            None
        }?;
        if key.as_ref() == b"PageUp" || key.as_ref() == b"PageDown" {
            if modifier == Modifier::Plain && self.menu.is_none() && !self.dialog_open() {
                let mut order = Vec::new();
                for root in &self.roots {
                    self.preorder(*root, &mut order);
                }
                if let Some(node) = order.into_iter().find(|node| {
                    let held = self.held(*node);
                    held.made.attribute.role == Role::Log
                        && held.measured.is_some_and(|(_, height, viewport)| height > viewport)
                }) {
                    ops.push(Op::ScrollScreen { node, down: key.as_ref() == b"PageDown" });
                    ops.push(Op::Measure { node });
                }
            }
            return None;
        }
        if in_field && modifier == Modifier::Plain && !composing {
            let (taken, act) = self.options_key(&key, ops);
            if taken {
                return act;
            }
        }
        if modifier == Modifier::Plain && key.as_ref() == b"Escape" {
            return match self.escape(self.focused, false, ops) {
                Escape::Press(node) => Some((node, Act::Press)),
                Escape::Pass | Escape::FoldDisclosures => None,
            };
        }
        if modifier == Modifier::Plain && self.menu_key(&key, ops) {
            return None;
        }
        if in_field && modifier == Modifier::Plain {
            return None;
        }
        let shortcut = Shortcut { key: shortcut_key(&key, &code)?, modifier };
        let node = self.roots.iter().find_map(|root| self.find_in(*root, &|a| answers(a, shortcut)))?;
        Some((node, Act::Press))
    }

    fn dialog_open(&self) -> bool {
        self.nodes.values().any(|held| held.made.attribute.role == Role::Dialog)
    }

    fn folding_form(&self) -> Option<NodeId> {
        self.roots.iter().find_map(|root| {
            self.find_in(*root, &|a| a.role == Role::Form && a.states.as_slice().contains(&State::FoldsAway))
        })
    }

    fn escape_in(&self, root: NodeId) -> Option<NodeId> {
        self.find_in(root, &|a| answers(a, Shortcut::ESCAPE))
    }

    pub(crate) fn escape(&mut self, focus: Option<NodeId>, disclosure_open: bool, ops: &mut Vec<Op>) -> Escape {
        self.option_enter = None;
        if self.dialog_open() || self.menu_key(b"Escape", ops) {
            return Escape::Pass;
        }
        if disclosure_open {
            return Escape::FoldDisclosures;
        }
        let node = focus
            .and_then(|node| self.form_of(node))
            .and_then(|form| self.escape_in(form))
            .or_else(|| self.folding_form().and_then(|form| self.escape_in(form)));
        node.map_or(Escape::Pass, Escape::Press)
    }

    fn pressed_past_form(&self, target: Option<NodeId>) -> Option<NodeId> {
        let form = self.folding_form()?;
        if self.dialog_open() {
            return None;
        }
        let mut at = target.unwrap_or(NodeId(0));
        while at != NodeId(0) {
            if at == form {
                return None;
            }
            at = self.held(at).parent;
        }
        self.escape_in(form)
    }

    fn options_key(&mut self, key: &[u8], ops: &mut Vec<Op>) -> (bool, Option<(NodeId, Act)>) {
        let Some((menu, options)) = self.focused_options() else {
            return (false, None);
        };
        let Some(active) = options.active else {
            return (false, None);
        };
        if key == b"ArrowDown" || key == b"ArrowUp" {
            let items = self.menu_items(menu);
            let current = items.iter().position(|node| *node == active).expect("active option is enabled");
            let index = if key == b"ArrowDown" {
                (current + 1) % items.len()
            } else {
                (current + items.len() - 1) % items.len()
            };
            self.options.get_mut(&menu).expect("held options").active = Some(items[index]);
            self.options_op(menu, ops);
            return (true, None);
        }
        if key == b"Enter" {
            self.option_enter = Some(options.field);
            return (true, Some((active, Act::Press)));
        }
        if key == b"Tab" {
            let field = self.held(options.field);
            if let Some(name) = self.held(active).made.attribute.name.as_deref()
                && enabled(&field.made.attribute)
                && field.made.attribute.bound
                && !field.input.is_empty()
                && field.input.as_ref() != name
                && name.starts_with(&field.input)
            {
                let value: Box<[u8]> = name.into();
                self.nodes.get_mut(&options.field).expect("held field").input.clone_from(&value);
                ops.push(Op::Value { node: options.field, value: value.clone() });
                return (true, Some((options.field, Act::Input { value })));
            }
            return (true, None);
        }
        (false, None)
    }

    fn form_of(&self, node: NodeId) -> Option<NodeId> {
        let mut at = node;
        while at != NodeId(0) {
            let held = self.held(at);
            if held.made.attribute.role == Role::Form {
                return Some(at);
            }
            at = held.parent;
        }
        None
    }

    fn option_items(&self, menu: NodeId) -> Vec<NodeId> {
        let mut order = Vec::new();
        self.preorder(menu, &mut order);
        order.into_iter().filter(|node| self.held(*node).made.attribute.role == Role::MenuItem).collect()
    }

    fn focused_options(&self) -> Option<(NodeId, Options)> {
        self.options.iter().find_map(|(menu, options)| {
            (Some(options.field) == self.focused
                && enabled(&self.held(options.field).made.attribute)
                && enabled(&self.held(*menu).made.attribute))
            .then_some((*menu, *options))
        })
    }

    #[cfg(test)]
    pub(crate) const fn option_visits(&self) -> usize {
        self.option_visits
    }

    fn sync_options(&mut self, ops: &mut Vec<Op>) {
        // A removed or changed last menu can still have an old field to clear.
        if self.option_menus == 0 && self.options.is_empty() {
            return;
        }
        let previous = std::mem::take(&mut self.options);
        let mut fields = BTreeMap::new();
        let mut order = Vec::new();
        for root in &self.roots {
            self.preorder(*root, &mut order);
        }
        #[cfg(test)]
        {
            self.option_visits += order.len();
        }
        for node in &order {
            let a = &self.held(*node).made.attribute;
            if let Some(form) = self.form_of(*node) {
                if a.role.is_text_field() {
                    fields.insert(form, *node);
                }
                if option_menu(a)
                    && let Some(field) = fields.get(&form).copied()
                {
                    let items = self.menu_items(*node);
                    let active = previous
                        .get(node)
                        .filter(|old| old.field == field)
                        .and_then(|old| old.active)
                        .filter(|active| items.contains(active))
                        .or_else(|| {
                            items.iter().copied().find(|item| {
                                self.held(*item).made.attribute.states.as_slice().contains(&State::Selected)
                            })
                        })
                        .or_else(|| items.first().copied());
                    self.options.insert(*node, Options { field, active });
                }
            }
        }
        for node in order {
            if self.held(node).made.attribute.role != Role::MenuItem {
                continue;
            }
            let option = self.options.keys().any(|menu| self.option_items(*menu).contains(&node));
            let before = self.held(node).element.clone();
            if option {
                crate::mapping::option_element(&mut self.nodes.get_mut(&node).expect("held option").element, node);
            } else if semantic(&before).attribute("role") == Some("option") {
                self.remap(node);
            }
            if self.held(node).element != before {
                let element = self.own_element(node);
                let own_content_changed = semantic(&before).children != semantic(&element).children;
                ops.push(Op::Attributes { node, element, own_content_changed });
            }
        }
        let menus: Vec<_> = self.options.keys().copied().collect();
        for menu in menus {
            self.options_op(menu, ops);
        }
        for old in previous.values() {
            if self.nodes.contains_key(&old.field) && !self.options.values().any(|now| now.field == old.field) {
                options_field(
                    semantic_mut(&mut self.nodes.get_mut(&old.field).expect("remaining field").element),
                    None,
                    None,
                );
                ops.push(Op::Options { field: old.field, menu: None, active: None });
            }
        }
    }

    fn options_op(&mut self, menu: NodeId, ops: &mut Vec<Op>) {
        let options = *self.options.get(&menu).expect("held options");
        options_field(
            semantic_mut(&mut self.nodes.get_mut(&options.field).expect("held field").element),
            Some(menu),
            options.active,
        );
        for item in self.option_items(menu) {
            let element = semantic_mut(&mut self.nodes.get_mut(&item).expect("held option").element);
            if Some(item) == options.active {
                element.set("aria-selected", "true");
            } else {
                element.remove("aria-selected");
            }
        }
        ops.push(Op::Options { field: options.field, menu: Some(menu), active: options.active });
    }

    fn menu_items(&self, node: NodeId) -> Vec<NodeId> {
        let mut order = Vec::new();
        self.preorder(node, &mut order);
        order
            .into_iter()
            .filter(|node| {
                let a = &self.held(*node).made.attribute;
                a.role == Role::MenuItem && enabled(a)
            })
            .collect()
    }

    fn menu_key(&mut self, key: &[u8], ops: &mut Vec<Op>) -> bool {
        if self.menu.is_none()
            && key == b"ArrowDown"
            && let Some(node) = self.focused
            && self.held(node).made.attribute.role == Role::Menu
        {
            self.click(node, false, ops);
            return true;
        }
        let Some(menu) = self.menu else {
            return false;
        };
        if key == b"Escape" {
            self.close_menu(true, ops);
            return true;
        }
        if key == b"ArrowLeft" || key == b"ArrowRight" {
            return true;
        }
        let items = self.menu_items(menu);
        if items.is_empty() {
            return false;
        }
        let current = items.iter().position(|node| Some(*node) == self.focused);
        let index = match key {
            b"ArrowDown" => current.map_or(0, |n| (n + 1) % items.len()),
            b"ArrowUp" => current.map_or(items.len() - 1, |n| (n + items.len() - 1) % items.len()),
            b"Home" => 0,
            b"End" => items.len() - 1,
            _ => return false,
        };
        ops.push(Op::Focus { node: items[index] });
        true
    }

    fn close_menu_outside(&mut self, node: Option<NodeId>, focus_taken: bool, ops: &mut Vec<Op>) {
        let Some(menu) = self.menu else {
            return;
        };
        let mut inside = Vec::new();
        self.preorder(menu, &mut inside);
        if node.is_some_and(|node| inside.contains(&node)) {
            return;
        }
        let restore_focus = !focus_taken && self.focused.is_none_or(|node| inside.contains(&node));
        self.close_menu(restore_focus, ops);
    }

    fn close_menu(&mut self, restore_focus: bool, ops: &mut Vec<Op>) {
        if let Some(node) = self.menu.take() {
            menu_element(&mut self.nodes.get_mut(&node).expect("held menu").element, false);
            self.attribute_op(node, true, ops);
            if restore_focus {
                ops.push(Op::Focus { node });
            }
        }
    }
}

fn scene_point(point: Point, width: Option<u16>, box_width: u16) -> Point {
    let Some(width) = width else {
        return point;
    };
    if box_width == 0 {
        return point;
    }
    let scale = |coordinate| {
        let scaled = u32::from(coordinate)
            .checked_mul(u32::from(width))
            .expect("two u16 coordinates fit u32")
            .checked_div(u32::from(box_width))
            .expect("box width is nonzero");
        u16::try_from(scaled).unwrap_or(u16::MAX)
    };
    Point { x: scale(point.x), y: scale(point.y) }
}

fn internal_link(attribute: &Attribute) -> bool {
    attribute.linked && attribute.external.is_none()
}

fn option_menu(attribute: &Attribute) -> bool {
    attribute.role == Role::Menu && attribute.states.as_slice().contains(&State::Options)
}

fn enabled(attribute: &skein_ui::Attribute) -> bool {
    !attribute.states.as_slice().contains(&State::Disabled)
}
fn report_near(reported: &mut Option<(i32, i32)>, distance: i32, height: i32, viewport: i32, busy: bool) -> bool {
    // A height change can move the view without a person's scroll.
    if busy && reported.is_some_and(|(_, at_height)| at_height != height) {
        *reported = Some((distance, height));
        return false;
    }
    let report = reported.map_or(!busy, |(last, at_height)| {
        (!busy && at_height != height) || (i64::from(last) - i64::from(distance)) * 4 >= i64::from(viewport)
    });
    if report || reported.is_none() {
        *reported = Some((distance, height));
    }
    report
}
fn answers(attribute: &Attribute, shortcut: Shortcut) -> bool {
    enabled(attribute) && attribute.bound && attribute.shortcut == Some(shortcut)
}
fn shortcut_key(key: &[u8], code: &[u8]) -> Option<u8> {
    match key {
        b"ArrowLeft" => return Some(Shortcut::LEFT.key),
        b"ArrowRight" => return Some(Shortcut::RIGHT.key),
        _ => {}
    }
    if key == b"\\" || code == b"Backslash" || code == b"IntlBackslash" {
        return Some(b'\\');
    }
    if key.len() == 1 && key[0].is_ascii_alphanumeric() {
        return Some(key[0].to_ascii_lowercase());
    }
    let letter = code.strip_prefix(b"Key").or_else(|| code.strip_prefix(b"Digit"))?;
    if letter.len() == 1 && letter[0].is_ascii_alphanumeric() { Some(letter[0].to_ascii_lowercase()) } else { None }
}
fn menu_element(element: &mut Element, open: bool) {
    if let Some(Child::Element(button)) = element.children.first_mut() {
        button.set("aria-expanded", if open { "true" } else { "false" });
    }
    let menu = semantic_mut(element);
    if open {
        menu.remove("hidden");
    } else {
        menu.set("hidden", "");
    }
}

fn options_field(element: &mut Element, menu: Option<NodeId>, active: Option<NodeId>) {
    if let Some(menu) = menu {
        element.set("aria-autocomplete", "list");
        element.set("aria-controls", &format!("skein-ui-options-{}", menu.0));
    } else {
        element.remove("aria-autocomplete");
        element.remove("aria-controls");
    }
    if let Some(active) = active {
        element.set("aria-activedescendant", &format!("skein-ui-option-{}", active.0));
    } else {
        element.remove("aria-activedescendant");
    }
}
