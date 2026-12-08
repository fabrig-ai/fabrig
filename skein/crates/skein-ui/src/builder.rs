//! One node per call with bounded open parents (skein's ui/README.md, section 5).
//! `open` enters a parent, `close` records its subtree size, and `finish` hands
//! over a complete tree. Attributes change the innermost open node. Capacity
//! errors assert before allocating bytes: the caller's counts must cover all
//! page nodes, fallback children and fragment nodes.

use crate::Binding;
use crate::Limits;
use crate::tree::length;
use crate::{
    Drawing, DrawingKind, EntryKind, Fraction, Key, MenuButton, Modifier, Node, Picture, Region, Role, Run, Shortcut,
    SlotRef, Sort, Source, Spans, State, Style, TextRun, Tree, Value,
};

use alloc::boxed::Box;
use core::mem::replace;
use skein_lib::{List, Stack, bytes::copy_of, usize_of};

/// A fragment position's identity during one build.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SlotId(pub u32);

/// An unfilled fragment request, in preorder within one splice pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slot {
    pub id: SlotId,
    pub reference: SlotRef,
    /// Zero for a page's slot, one for a fragment's slot, two left loading.
    pub depth: u8,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PlacedSlot {
    slot: Slot,
    index: u32,
}

#[derive(Debug)]
struct OpenNode {
    index: u32,
    // This node's own charged bytes, excluding its children.
    text_bytes: u32,
}

/// A tree under construction and its bounded parent stack.
#[derive(Debug)]
pub struct Builder {
    pub(crate) tree: Tree,
    pub(crate) limits: Limits,
    open: Stack<OpenNode>,
    text_bytes: u32,
    bindings: u32,
    focused: bool,
    slots: List<PlacedSlot>,
    next_slot: u32,
    spare: List<Node>,
}

impl Builder {
    /// Reserve storage for a tree whose counts the caller has computed.
    #[must_use]
    pub fn new(limits: &Limits) -> Builder {
        Builder {
            tree: Tree::new(limits.nodes),
            limits: *limits,
            open: Stack::with_capacity(limits.depth),
            text_bytes: 0,
            bindings: 0,
            focused: false,
            slots: List::with_capacity(limits.slots),
            next_slot: 0,
            spare: List::with_capacity(if limits.slots > 0 { limits.nodes } else { 0 }),
        }
    }

    /// Empty a spare tree while retaining its node allocation.
    #[must_use]
    pub fn reuse(tree: Tree, limits: &Limits) -> Builder {
        let room = List::with_capacity(if limits.slots > 0 { limits.nodes } else { 0 });
        Self::lend(tree, room, limits)
    }

    pub(crate) fn lend(mut tree: Tree, room: List<Node>, limits: &Limits) -> Builder {
        let capacity = if limits.slots > 0 { limits.nodes } else { 0 };
        assert!(room.capacity() == capacity, "splice room has the configured capacity");
        assert!(room.is_empty(), "splice room is empty between builds");
        assert!(tree.nodes.capacity() == limits.nodes, "spare tree has the configured capacity");
        tree.nodes.clear();
        Builder {
            tree,
            limits: *limits,
            open: Stack::with_capacity(limits.depth),
            text_bytes: 0,
            bindings: 0,
            focused: false,
            slots: List::with_capacity(limits.slots),
            next_slot: 0,
            spare: room,
        }
    }

    /// Retain a complete previously displayed subtree as presentation only.
    /// No bindings, addresses, shortcuts, or requests from it are carried forward.
    pub fn hold_subtree(&mut self, nodes: &[Node]) {
        self.hold(nodes, true);
    }

    fn hold(&mut self, nodes: &[Node], inert: bool) {
        let (first, children) = nodes.split_first().expect("a held subtree has a root");
        assert!(usize_of(first.size) == nodes.len(), "hold takes one complete subtree");
        let mut node = first.clone();
        node.binding = None;
        node.link = None;
        node.external = None;
        node.shortcut = None;
        node.focus = None;
        node.end_request = None;
        node.slot = None;
        for run in node.text.iter_mut() {
            if let Run::Link { .. } = run.run {
                run.run = Run::Plain;
            }
        }
        for at in 0..node.states.len() {
            if node.states.get(at) == Some(&State::ToLogEnd) {
                let _: Option<State> = node.states.swap_remove(at);
                break;
            }
        }
        self.open_with_runs(node.role, 0);
        self.charge(0, node.text_bytes());
        *self.node_mut() = node;
        if inert {
            self.state(State::Inert);
        }
        let mut rest = children;
        while let Some(child) = rest.first() {
            let (subtree, tail) = rest.split_at_checked(usize_of(child.size)).expect("complete child subtree");
            self.hold(subtree, false);
            rest = tail;
        }
        self.close();
    }

    /// Begin a node; calls between this and `close` build its children.
    pub fn open(&mut self, role: Role) {
        let runs = if role.takes_runs() { self.limits.text_per_node } else { 0 };
        self.open_with_runs(role, runs);
    }

    fn check_node_room(&self) {
        assert!(self.tree.nodes.room() > 0, "tree fits its node capacity");
        assert!(self.open.len() < self.limits.depth, "tree fits its depth capacity");
    }

    fn open_with_runs(&mut self, role: Role, runs: u32) {
        self.check_node_room();
        let index = self.tree.len();
        let node = Node::new(role, &self.limits, runs);
        self.tree.nodes.push(node).expect("tree fits its node capacity");
        self.open.push(OpenNode { index, text_bytes: 0 }).expect("tree fits its depth capacity");
    }

    /// End the innermost node and record its full subtree's size.
    pub fn close(&mut self) {
        let index = self.open.pop().expect("a node is open").index;
        let size = self.tree.len().checked_sub(index).expect("node precedes its children");
        let node = self.tree.nodes.get_mut(index).expect("open node exists");
        assert!(node.role != Role::Meter || node.fraction.is_some(), "a meter has a fraction");
        assert!(node.fraction.is_none() || !node.text.is_empty(), "a fraction has its words");
        node.size = size;
    }

    fn index(&self) -> u32 {
        self.open.top().expect("an attribute has an open node").index
    }
    fn node(&self) -> &Node {
        self.tree.get(self.index()).expect("open node exists")
    }
    fn node_mut(&mut self) -> &mut Node {
        let index = self.index();
        self.tree.nodes.get_mut(index).expect("open node exists")
    }

    fn charge(&mut self, old: u32, new: u32) {
        if old == new {
            return;
        }
        let held = self.open.top().expect("an attribute has an open node").text_bytes;
        let bytes = self.charge_bytes(held, old, new);
        self.open.top_mut().expect("an attribute has an open node").text_bytes = bytes;
    }

    fn charge_bytes(&mut self, held: u32, old: u32, new: u32) -> u32 {
        let node_bytes =
            held.checked_sub(old).expect("old bytes are held").checked_add(new).expect("node bytes fit u32");
        assert!(node_bytes <= self.limits.text_per_node, "node fits its text capacity");
        let total =
            self.text_bytes.checked_sub(old).expect("old bytes are held").checked_add(new).expect("tree bytes fit u32");
        assert!(total <= self.limits.text_bytes, "tree fits its text capacity");
        self.text_bytes = total;
        node_bytes
    }

    /// Build a text leaf with one run, without entering the parent stack.
    pub fn text(&mut self, run: Run, bytes: &[u8]) {
        assert!(run != Run::ValueText, "value text belongs to progress or meters");
        self.check_node_room();
        let mut node = Node::new(Role::Text, &self.limits, 1);
        if !bytes.is_empty() {
            self.charge_bytes(0, 0, length(bytes));
            let text = copy_of(bytes);
            node.text.push(TextRun { run, text }).expect("one run fits the text capacity");
        }
        self.tree.nodes.push(node).expect("tree fits its node capacity");
    }

    /// Append a nonempty run to an open text node, progress or meter; empty spans take no storage.
    pub fn run(&mut self, run: Run, bytes: &[u8]) {
        let role = self.node().role;
        assert!(role.takes_runs(), "runs belong to text nodes, progress or meters");
        assert!(
            run != Run::ValueText || role == Role::Progress || role == Role::Meter,
            "value text belongs to progress or meters"
        );
        if bytes.is_empty() {
            return;
        }
        self.charge(0, length(bytes));
        let text = copy_of(bytes);
        self.node_mut().text.push(TextRun { run, text }).expect("nonempty runs fit the text capacity");
    }

    /// Give a progress or meter its fraction, its runs saying it in words.
    pub fn fraction(&mut self, fraction: Fraction) {
        assert!(
            self.node().role == Role::Progress || self.node().role == Role::Meter,
            "fractions belong to progress or meters"
        );
        assert!(fraction.total > 0, "a fraction's total is above zero");
        assert!(fraction.done <= fraction.total, "a fraction's done is at most its total");
        self.node_mut().fraction = Some(fraction);
    }

    /// Give the open node a name where its text does not name it.
    pub fn name(&mut self, bytes: &[u8]) {
        let old = match &self.node().name {
            Some(name) => length(name),
            None => 0,
        };
        self.charge(old, length(bytes));
        let name = copy_of(bytes);
        self.node_mut().name = Some(name);
    }

    /// Describe the open node beyond its name, within its text bound.
    pub fn description(&mut self, bytes: &[u8]) {
        let old = match &self.node().description {
            Some(description) => length(description),
            None => 0,
        };
        self.charge(old, length(bytes));
        let description = copy_of(bytes);
        self.node_mut().description = Some(description);
    }
    /// Hint what to write in an empty text field or text area.
    pub fn placeholder(&mut self, bytes: &[u8]) {
        assert!(self.node().role.is_text_field(), "placeholders belong to text fields or text areas");
        let old = match &self.node().placeholder {
            Some(placeholder) => length(placeholder),
            None => 0,
        };
        self.charge(old, length(bytes));
        let placeholder = copy_of(bytes);
        self.node_mut().placeholder = Some(placeholder);
    }
    /// Give the open node words a shell with a pointer shows on hover, within its text bound.
    pub fn hint(&mut self, bytes: &[u8]) {
        let old = match &self.node().hint {
            Some(hint) => length(hint),
            None => 0,
        };
        self.charge(old, length(bytes));
        let hint = copy_of(bytes);
        self.node_mut().hint = Some(hint);
    }
    /// Give a menu's button its words and name, within the menu's text bound
    /// (ui/tree.md, 1.2, and ui/README.md, 13).
    pub fn menu_button(&mut self, words: &[u8], name: &[u8]) {
        assert!(self.node().role == Role::Menu, "a menu's button belongs to a menu");
        assert!(!self.node().states.as_slice().contains(&State::Options), "an options menu has no button");
        let old = match &self.node().button {
            Some(button) => length(&button.words).checked_add(length(&button.name)).expect("button bytes fit u32"),
            None => 0,
        };
        let new = length(words).checked_add(length(name)).expect("button bytes fit u32");
        self.charge(old, new);
        let words = copy_of(words);
        let name = copy_of(name);
        self.node_mut().button = Some(MenuButton { words, name });
    }
    /// Offer the keyboard or control for a text field.
    pub fn entry(&mut self, kind: EntryKind) {
        assert!(self.node().role == Role::TextField, "entry kinds belong to text fields");
        self.node_mut().entry = Some(kind);
    }
    /// Request focus after the shell applies the turn's patches.
    pub fn focus(&mut self, count: u64) {
        assert!(!self.focused, "at most one focus request per tree");
        self.node_mut().focus = Some(count);
        self.focused = true;
    }

    /// Request the log's end in view (ui/tree.md, 1.2).
    pub fn end_request(&mut self, count: u64) {
        assert!(self.node().role == Role::Log, "end requests belong to logs");
        self.node_mut().end_request = Some(count);
    }

    /// Count the whole collection when only part of it is shown.
    pub fn count(&mut self, count: u32) {
        assert!(self.node().role.is_collection(), "counts belong to collections");
        self.node_mut().count = Some(count);
    }

    /// Number a list's items, the first one `first` (ui/tree.md, 1.2).
    pub fn ordered(&mut self, first: u32) {
        assert!(self.node().role == Role::List, "orders belong to lists");
        self.node_mut().ordered = Some(first);
    }
    /// Place an item in its whole collection, starting at one.
    pub fn position(&mut self, position: u32) {
        assert!(self.node().role.is_positioned(), "positions belong to items or rows");
        assert!(position > 0, "positions start at one");
        self.node_mut().position = Some(position);
    }
    /// Span rows and columns from a cell.
    pub fn spans(&mut self, spans: Spans) {
        assert!(self.node().role.is_cell(), "spans belong to cells or headers");
        assert!(spans.rows > 0 && spans.columns > 0, "spans start at one");
        self.node_mut().spans = Some(spans);
    }

    /// Give a column header its order.
    pub fn sort(&mut self, sort: Sort) {
        assert!(self.node().role == Role::ColumnHeader, "sort belongs to column headers");
        self.node_mut().sort = Some(sort);
    }

    /// Add a semantic state once.
    pub fn state(&mut self, state: State) {
        if state == State::InlineActs {
            assert!(self.node().role == Role::Paragraph, "inline acts belong to a paragraph");
        }
        if state == State::ShownFolded {
            self.check_shown_folded();
        }
        if state == State::Options {
            assert!(self.node().role == Role::Menu, "options belongs to menus");
            assert!(self.node().button.is_none(), "an options menu has no button");
        }
        if state == State::Required {
            assert!(self.node().role.takes_required(), "required belongs to fields");
        }
        if state == State::Completed {
            assert!(self.node().role == Role::Item, "completed belongs to items");
        }
        if state == State::Continues {
            assert!(
                self.node().role == Role::Log || self.node().role == Role::List,
                "continues belongs to logs or lists"
            );
        }
        if state == State::FoldsAway {
            let role = self.node().role;
            assert!(
                role == Role::Disclosure || role == Role::Form || role == Role::Dialog,
                "folds away belongs to disclosures, forms and dialogs"
            );
        }
        if state == State::ToLogEnd {
            assert!(self.node().role == Role::Button, "to log end belongs to buttons");
        }
        if !self.node().states.as_slice().contains(&state) {
            self.node_mut().states.push(state).expect("states fit the node capacity");
        }
    }

    fn check_shown_folded(&mut self) {
        let current = self.open.pop().expect("a node is open");
        let parent = self.open.top().expect("shown folded has a parent").index;
        self.open.push(current).expect("open node fits its previous room");
        assert!(
            self.tree.get(parent).expect("parent exists").role == Role::Disclosure,
            "shown folded belongs to disclosure children"
        );
        let first = parent.checked_add(1).expect("child index fits u32");
        let mut next = first;
        for at in first..self.index() {
            if at == next {
                let child = self.tree.get(at).expect("earlier child exists");
                assert!(
                    child.states.as_slice().contains(&State::ShownFolded),
                    "shown folded children precede ordinary children"
                );
                next = at.checked_add(child.size).expect("subtree end fits u32");
            }
        }
    }

    /// Add a style token once, within the configured count.
    pub fn style(&mut self, style: Style) {
        if !self.node().styles.as_slice().contains(&style) {
            self.node_mut().styles.push(style).expect("styles fit their capacity");
        }
    }

    pub fn region(&mut self, region: Region) {
        assert!(self.node().role.takes_region(), "region names belong to landmarks, regions, dialogs, tabs or logs");
        self.node_mut().region = Some(region);
    }
    pub fn shortcut(&mut self, shortcut: Shortcut) {
        assert!(
            shortcut.key.is_ascii_lowercase()
                || shortcut.key.is_ascii_digit()
                || shortcut == Shortcut::ESCAPE
                || shortcut == Shortcut::LEFT
                || shortcut == Shortcut::RIGHT
                || shortcut == Shortcut { key: b'\\', modifier: Modifier::Primary },
            "shortcut keys are letters or digits, primary backslash, plain arrows, or Escape"
        );
        assert!(self.node().binding.is_some() || self.node().link.is_some(), "shortcut nodes are bound");
        self.node_mut().shortcut = Some(shortcut);
    }
    /// Hand a shortcut from the built background to a foreground control.
    /// A modal uses this when the background stays in the tree while inert.
    pub fn reassign_shortcut(&mut self, shortcut: Shortcut) {
        for node in self.tree.nodes.iter_mut() {
            if node.shortcut == Some(shortcut) {
                node.shortcut = None;
            }
        }
        self.shortcut(shortcut);
    }
    pub fn picture(&mut self, picture: Picture) {
        assert!(self.node().role == Role::Image, "pictures belong to images");
        let old = self.image_bytes();
        self.charge(old, 0);
        self.node_mut().source = Some(Source::Picture(picture));
    }

    /// Set a checked path or https image address, charged as text bytes.
    pub fn image_address(&mut self, address: &[u8]) {
        assert!(self.node().role == Role::Image, "image addresses belong to images");
        assert!(crate::markdown::safe_image_address(address), "image address is a checked path or https URL");
        let old = self.image_bytes();
        self.charge(old, length(address));
        let address = copy_of(address);
        self.node_mut().source = Some(Source::Address(address));
    }
    fn image_bytes(&self) -> u32 {
        match &self.node().source {
            Some(source) => match source {
                Source::Picture(_) => 0,
                Source::Address(address) => length(address),
            },
            None => 0,
        }
    }

    /// Identify a list item, tree item or slot by its object.
    pub fn key(&mut self, key: Key) {
        assert!(self.node().role.is_keyed(), "keys belong to list items, tree items or slots");
        self.node_mut().key = Some(key);
    }

    /// Set a field's value together with the owner's own-write count.
    pub fn value(&mut self, bytes: &[u8], written: u64) {
        assert!(self.node().role.is_text_field(), "values belong to fields");
        let old = match &self.node().value {
            Some(value) => length(&value.text),
            None => 0,
        };
        self.charge(old, length(bytes));
        let text = copy_of(bytes);
        self.node_mut().value = Some(Value { text, written });
    }

    /// Name a link's address in its owner's vocabulary.
    pub fn link(&mut self, to: Binding) {
        assert!(self.node().role == Role::Link, "addresses belong to links");
        assert!(self.node().external.is_none(), "a link has one address");
        if self.node().link.is_none() && self.node().binding.is_none() {
            self.reserve_binding();
        }
        self.node_mut().link = Some(to);
    }

    /// Give a Markdown link its checked http or https target.
    pub fn external(&mut self, to: &[u8]) {
        assert!(crate::markdown::safe_url(to), "external target is checked http or https");
        self.native_link(to);
    }

    /// Give an application link a root-relative path to open in another tab.
    /// Like an external link, it is followed by the browser, not a bound act.
    pub fn new_tab_path(&mut self, to: &[u8]) {
        assert!(
            to.starts_with(b"/") && !to.contains(&b'\\') && crate::markdown::safe_image_address(to),
            "new tab target is a checked same-origin path"
        );
        self.native_link(to);
    }

    fn native_link(&mut self, to: &[u8]) {
        assert!(self.node().role == Role::Link, "native addresses belong to links");
        assert!(self.node().link.is_none(), "a link has one address");
        let old = match &self.node().external {
            Some(bytes) => length(bytes),
            None => 0,
        };
        self.charge(old, length(to));
        let target = copy_of(to);
        self.node_mut().external = Some(target);
    }

    /// Bind an actable node to its owner's token.
    pub fn bind(&mut self, binding: Binding) {
        assert!(acted_on(self.node().role), "a binding belongs to a role a person acts on");
        if self.node().binding.is_none() && self.node().link.is_none() {
            self.reserve_binding();
        }
        self.node_mut().binding = Some(binding);
    }

    fn reserve_binding(&mut self) {
        assert!(self.bindings < self.limits.bindings, "bindings fit their capacity");
        self.bindings = self.bindings.checked_add(1).expect("binding count fits u32");
    }

    /// Open a drawing; its following child nodes are the fallback in words.
    /// Both the owner's declared byte bound and the tree's bound are checked.
    pub fn drawing(&mut self, kind: DrawingKind, name: &[u8], data: &[u8], owner_bound: u32) {
        let bytes = length(data);
        assert!(bytes <= owner_bound && bytes <= self.limits.drawing_bytes, "drawing fits its owner's byte bound");
        self.open(Role::Drawing);
        if !name.is_empty() {
            self.name(name);
        }
        let data = copy_of(data);
        self.node_mut().drawing = Some(Drawing { kind, data });
    }

    /// Leave an owner reference with a named busy fallback. The caller supplies
    /// the phrasebook's loading words, so the builder chooses no language.
    pub fn slot(&mut self, reference: SlotRef, loading_name: &[u8]) {
        assert!(self.next_slot < self.limits.slots, "slots fit their capacity");
        let index = self.tree.len();
        let id = SlotId(self.next_slot);
        self.next_slot = self.next_slot.checked_add(1).expect("slot identities fit u32");
        self.open(Role::Slot);
        self.node_mut().slot = Some(reference);
        self.open(Role::Status);
        self.name(loading_name);
        self.state(State::Busy);
        self.close();
        self.close();
        let slot = Slot { id, reference, depth: 0 };
        self.slots.push(PlacedSlot { slot, index }).expect("slots fit their capacity");
    }

    /// Snapshot the unfilled slots for pass zero or one; pass two remains
    /// visible as loading. Identities survive earlier insertions in a pass.
    #[must_use]
    pub fn slots(&self, pass: u8) -> Box<[Slot]> {
        assert!(pass <= 2, "slots nest at most two deep");
        let mut found = List::with_capacity(self.limits.slots);
        for index in 0..self.tree.len() {
            for placed in &self.slots {
                if placed.index == index && placed.slot.depth == pass {
                    found.push(placed.slot).expect("snapshot fits slot capacity");
                }
            }
        }
        found.into_boxed()
    }

    /// Replace a slot's loading fallback with a fragment's ordinary nodes.
    /// A fragment may leave slots for the next pass; a third fill asserts.
    pub fn splice(&mut self, id: SlotId, mut fragment: Builder) {
        assert!(self.open.is_empty() && fragment.open.is_empty(), "splice only complete trees");
        assert!(self.limits == fragment.limits, "fragments use the whole tree limits");
        assert!(fragment.next_slot == fragment.slots.len(), "fragments are built before their slots are filled");
        assert!(!(self.focused && fragment.focused), "at most one focus request per tree");
        self.focused = self.focused || fragment.focused;
        let mut target = None;
        for placed in &self.slots {
            if placed.slot.id == id {
                target = Some(*placed);
                break;
            }
        }
        let target = target.expect("slot is still unfilled");
        let index = target.index;
        let depth = target.slot.depth;
        assert!(depth < 2, "slots nest at most two deep");
        let removed = self.tree.get(index).expect("slot exists").size.checked_sub(1).expect("slot includes itself");
        let end = index.checked_add(removed).expect("slot end fits u32");
        let end = end.checked_add(1).expect("slot end fits u32");
        let count = self
            .tree
            .len()
            .checked_sub(removed)
            .expect("fallback is in tree")
            .checked_add(fragment.tree.len())
            .expect("tree count fits u32");
        assert!(count <= self.limits.nodes, "spliced tree fits its node capacity");
        let slots = self.next_slot.checked_add(fragment.next_slot).expect("slot count fits u32");
        assert!(slots <= self.limits.slots, "spliced slots fit their capacity");
        let bindings = self.bindings.checked_add(fragment.bindings).expect("binding count fits u32");
        assert!(bindings <= self.limits.bindings, "spliced bindings fit their capacity");
        let mut old_bytes = 0_u32;
        for at in index.checked_add(1).expect("slot child index fits u32")..end {
            old_bytes = old_bytes
                .checked_add(self.tree.get(at).expect("fallback node exists").text_bytes())
                .expect("text count fits u32");
        }
        let bytes = self
            .text_bytes
            .checked_sub(old_bytes)
            .expect("fallback bytes are held")
            .checked_add(fragment.text_bytes)
            .expect("text count fits u32");
        assert!(bytes <= self.limits.text_bytes, "spliced tree fits its text capacity");
        let added = fragment.tree.len();
        for at in 0..self.tree.len() {
            let old = self.tree.nodes.get_mut(at).expect("preorder node exists");
            let mut node = replace(old, Node::vacant());
            if at < index {
                let subtree_end = at.checked_add(node.size).expect("subtree end fits u32");
                if subtree_end > index {
                    node.size = resized(node.size, removed, added);
                }
            }
            if at == index {
                node.size = added.checked_add(1).expect("slot size fits u32");
                self.spare.push(node).expect("spliced tree fits its node capacity");
                for child_at in 0..fragment.tree.len() {
                    let child = fragment.tree.nodes.get_mut(child_at).expect("fragment node exists");
                    let child = replace(child, Node::vacant());
                    self.spare.push(child).expect("spliced tree fits its node capacity");
                }
            } else if at < index || at >= end {
                self.spare.push(node).expect("spliced tree fits its node capacity");
            }
        }
        self.tree.nodes.clear();
        let built = replace(&mut self.spare, List::with_capacity(0));
        let empty = replace(&mut self.tree.nodes, built);
        self.spare = empty;
        assert!(self.spare.capacity() == self.limits.nodes, "splice returns the configured room");
        let old_slots = replace(&mut self.slots, List::with_capacity(self.limits.slots));
        for mut placed in old_slots.into_boxed() {
            if placed.slot.id != id {
                if placed.index >= end {
                    placed.index = resized(placed.index, removed, added);
                }
                self.slots.push(placed).expect("spliced slots fit their capacity");
            }
        }
        for placed in fragment.slots.into_boxed() {
            let slot_id = SlotId(self.next_slot);
            self.next_slot = self.next_slot.checked_add(1).expect("slot identities fit u32");
            let reference = placed.slot.reference;
            let nested = depth.checked_add(1).expect("slot depth fits u8");
            let slot = Slot { id: slot_id, reference, depth: nested };
            let child_index = index
                .checked_add(1)
                .expect("slot child fits u32")
                .checked_add(placed.index)
                .expect("slot index fits u32");
            self.slots.push(PlacedSlot { slot, index: child_index }).expect("spliced slots fit their capacity");
        }
        self.text_bytes = bytes;
        self.bindings = bindings;
        self.check_depth();
    }

    /// Show the owner's explanation when it cannot show the requested part.
    pub fn unshowable(&mut self, id: SlotId, name: &[u8]) {
        let mut fragment = Builder::new(&self.limits);
        fragment.open(Role::Status);
        fragment.name(name);
        fragment.close();
        self.splice(id, fragment);
    }

    fn check_depth(&self) {
        let mut ends = Stack::with_capacity(self.limits.depth);
        for index in 0..self.tree.len() {
            for _level in 0..ends.len() {
                let end = *ends.top().expect("ancestor remains");
                if index < end {
                    break;
                }
                let popped = ends.pop().expect("closed ancestor remains");
                assert!(popped == end, "pop removes the top ancestor");
            }
            let size = self.tree.get(index).expect("node exists").size;
            let end = index.checked_add(size).expect("subtree end fits u32");
            ends.push(end).expect("spliced tree fits its depth capacity");
        }
    }

    pub(crate) fn into_parts(self) -> (Tree, List<Node>) {
        assert!(self.open.is_empty(), "all tree nodes are closed");
        (self.tree, self.spare)
    }

    /// Hand over a tree only after every open node has been closed.
    #[must_use]
    pub fn finish(self) -> Tree {
        assert!(self.open.is_empty(), "all tree nodes are closed");
        self.tree
    }
}

fn resized(value: u32, removed: u32, added: u32) -> u32 {
    value
        .checked_sub(removed)
        .expect("old subtree includes removed children")
        .checked_add(added)
        .expect("spliced index fits u32")
}

// skein's ui/README.md, section 6: every bound node is one a person acts on.
fn acted_on(role: Role) -> bool {
    match role {
        Role::Button
        | Role::Link
        | Role::TextField
        | Role::TextArea
        | Role::Choice
        | Role::Check
        | Role::Tab
        | Role::Option
        | Role::MenuItem
        | Role::Drawing
        | Role::Log
        | Role::List => true,
        Role::Page
        | Role::Banner
        | Role::Navigation
        | Role::Main
        | Role::Complementary
        | Role::ContentInfo
        | Role::Form
        | Role::Search
        | Role::Region
        | Role::Heading { .. }
        | Role::Paragraph
        | Role::Text
        | Role::Item
        | Role::Table
        | Role::Row
        | Role::Cell
        | Role::ColumnHeader
        | Role::RowHeader
        | Role::Select
        | Role::Term
        | Role::Description
        | Role::ChoiceGroup
        | Role::Dialog
        | Role::Status
        | Role::Alert
        | Role::Tree
        | Role::TreeItem
        | Role::Tabs
        | Role::Progress
        | Role::Meter
        | Role::Time
        | Role::Code
        | Role::Quote
        | Role::Separator
        | Role::Menu
        | Role::Disclosure
        | Role::Image
        | Role::Figure
        | Role::Group
        | Role::Slot => false,
    }
}
