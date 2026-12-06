//! Bands, bounded row buffers and the preorder walk (skein/docs/design/ui/screen.md, section 5).

mod canvas;
mod pin;
mod roles;
mod table;
mod words;

use skein_lib::{List, Stack};
use skein_ui::{Node, Role, Run, State, Tree};

use crate::{Align, Arrange, Cell, Focus, Frame, Mark, Paint, Place, RegionLook, Size, StyleLook};
use canvas::{Canvas, Viewport};

#[derive(Clone, Copy, Debug)]
struct Info {
    parent: Option<u32>,
    paint: Paint,
    look: Option<RegionLook>,
    border_title: Option<u32>,
    title: bool,
    align: Align,
    band: Option<Paint>,
    label: bool,
    mark: Option<Mark>,
    described: Option<Paint>,
    option_description_indent: Option<u16>,
    region_paint: Paint,
    spaced: bool,
    pin: Option<u32>,
}

impl Info {
    fn description_paint(&self) -> Paint {
        match self.described {
            Some(paint) => paint.over(self.region_paint),
            None => self.paint,
        }
    }
}

fn look(node: &Node, theme: &crate::Theme) -> Option<RegionLook> {
    for look in &theme.regions {
        if Some(look.region) == node.region {
            return Some(*look);
        }
    }
    None
}

fn information(tree: &Tree, theme: &crate::Theme) -> List<Info> {
    let mut out: List<Info> = List::with_capacity(tree.len());
    let mut parents: List<u32> = List::with_capacity(tree.len());
    for at in 0..tree.len() {
        for _ancestor in 0..parents.len() {
            let parent = *parents.last().expect("ancestor exists");
            if parent.saturating_add(tree.get(parent).expect("ancestor exists").size) > at {
                break;
            }
            parents.truncate(parents.len().saturating_sub(1));
        }
        let node = tree.get(at).expect("preorder node exists");
        let placed = look(node, theme);
        let mut region = theme.base;
        let mut in_region = placed.is_some();
        let mut tokens = Paint::NONE;
        let mut heading = false;
        if let Role::Heading { .. } = node.role {
            heading = true;
        }
        let mut title = false;
        let mut in_title = false;
        for ancestor in &parents {
            let n = tree.get(*ancestor).expect("ancestor exists");
            let data = out.get(*ancestor).expect("ancestor information exists");
            if let Some(look) = data.look {
                region = look.paint.over(region);
                in_region = true;
            }
            tokens = styles(n, theme).over(tokens);
            if let Role::Heading { .. } = n.role {
                heading = true;
            }
            title = title || data.border_title == Some(at);
            in_title = in_title || data.title;
        }
        if let Some(look) = placed {
            region = look.paint.over(region);
        }
        tokens = styles(node, theme).over(tokens);
        let parent = parents.last().copied();
        let paint =
            if heading && !title && !in_title { tokens.over(theme.heading.over(region)) } else { tokens.over(region) };
        let (mut align, mut band, mut label, mut mark, mut described) = match parent {
            Some(parent) => {
                let data = out.get(parent).expect("parent information exists");
                (data.align, data.band, data.label, data.mark, data.described)
            }
            None => (Align::Start, None, true, None, None),
        };
        let mut spaced = false;
        let mut pinned = false;
        let mut option_description_indent = None;
        for token in &node.styles {
            for look in &theme.styles {
                if *token == look.style {
                    label = look.label;
                    mark = look.mark.or(mark);
                    described = look.described.or(described);
                    option_description_indent = look.option_description_indent.or(option_description_indent);
                    spaced = spaced || look.spaced;
                    pinned = pinned || look.pinned;
                    if look.align == Align::End {
                        align = Align::End;
                    }
                    if look.band {
                        band = Some(paint);
                    }
                }
            }
        }
        out.push(Info {
            parent,
            paint,
            look: placed,
            border_title: match placed {
                Some(look) => title_node(tree, at, look),
                None => None,
            },
            title,
            align,
            band,
            label,
            mark,
            described,
            option_description_indent,
            region_paint: region,
            spaced,
            pin: if pinned && !in_region { Some(at) } else { None },
        })
        .expect("one entry per node");
        parents.push(at).expect("ancestors fit nodes");
    }
    out
}

fn styles(node: &Node, theme: &crate::Theme) -> Paint {
    let mut paint = Paint::NONE;
    for token in &node.styles {
        for look in &theme.styles {
            if *token == look.style {
                paint = look.paint.over(paint);
            }
        }
    }
    paint
}

fn actionable(role: Role) -> bool {
    match role {
        Role::Button
        | Role::Link
        | Role::TextField
        | Role::TextArea
        | Role::Choice
        | Role::Check
        | Role::Option
        | Role::Tab
        | Role::MenuItem => true,
        Role::Page
        | Role::Banner
        | Role::Navigation
        | Role::Main
        | Role::Complementary
        | Role::ContentInfo
        | Role::Form
        | Role::Search
        | Role::Region
        | Role::Group
        | Role::Heading { .. }
        | Role::Paragraph
        | Role::Text
        | Role::List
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
        | Role::Log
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
        | Role::Slot
        | Role::Drawing => false,
    }
}

fn focus_requests(tree: &Tree, focus: &mut Focus) {
    for node in tree.nodes() {
        if let Some(request) = node.focus
            && request > focus.honoured
        {
            focus.node = Some(node.id);
            focus.honoured = request;
            focus.caret = match &node.value {
                Some(value) => u32::try_from(value.text.len()).expect("node text fits u32"),
                None => 0,
            };
        }
    }
    if let Some(id) = focus.node {
        let valid = match tree.find(id) {
            Some(node) => actionable(node.role) && tree.bound(node.id).is_some() && !tree.disabled(node.id),
            None => false,
        };
        if !valid {
            focus.node = None;
        }
    }
}

/// Lays the tree into the frame, honours focus requests and keeps the focus visible
/// (skein/docs/design/ui/screen.md, section 5).
pub fn render(tree: &Tree, theme: &crate::Theme, size: Size, focus: &mut Focus, frame: &mut Frame) {
    render_with_body(tree, theme, size, focus, frame);
}

/// Renders the frame and returns the body's measured rows, before viewport clipping or pinning.
pub fn render_with_body(tree: &Tree, theme: &crate::Theme, size: Size, focus: &mut Focus, frame: &mut Frame) -> u32 {
    focus_requests(tree, focus);
    focus.active = match crate::options::menu(tree, focus.node) {
        Some(menu) => crate::options::active(tree, menu.id, focus.active),
        None => None,
    };
    focus.rows = 0;
    focus.side_rows = 0;
    frame.clear(size, Cell { glyph: ' ', paint: theme.base });
    let size = frame.size();
    if size.rows == 0 || size.columns == 0 {
        focus.scroll = 0;
        focus.side_scroll = 0;
        focus.anchor = None;
        frame.set_scroll(0);
        return 0;
    }
    let info = information(tree, theme);
    let mut bands = List::with_capacity(tree.len());
    let mut beside = None;
    for at in 0..tree.len() {
        if let Some(look) = info.get(at).expect("node information exists").look {
            match look.place {
                Place::Top | Place::Bottom => {
                    let mut canvas = Canvas::new(size.columns, theme.base, Viewport::measure(), tree.len());
                    walk(tree, &info, Some(at), theme, focus, &mut canvas, frame);
                    bands
                        .push(Band { at, place: look.place, rows: canvas.rows(), shown: 0, origin: 0 })
                        .expect("bands fit nodes");
                }
                Place::Body => {}
                Place::Side { percent } => {
                    if beside.is_none() {
                        beside = Some((at, percent));
                    }
                }
            }
        }
    }
    let mut left = size.rows;
    // Bottom bands reserve their room before top bands (5.2).
    for band in bands.iter_mut().rev() {
        if band.place == Place::Bottom {
            reserve(band, &mut left);
        }
    }
    for band in bands.iter_mut() {
        if band.place == Place::Top {
            reserve(band, &mut left);
        }
    }
    let body_rows = left;
    focus.rows = body_rows;
    let mut top = 0_u16;
    let mut bottom = size.rows;
    for band in bands.iter_mut().rev() {
        if band.place == Place::Bottom {
            bottom = bottom.saturating_sub(band.shown);
            band.origin = bottom;
        }
    }
    for band in bands.iter_mut() {
        if band.place == Place::Top {
            band.origin = top;
            top = top.saturating_add(band.shown);
        }
        let viewport = Viewport { first: 0, origin: band.origin, left: 0, height: band.shown, draw: true };
        let mut canvas = Canvas::new(size.columns, theme.base, viewport, tree.len());
        walk(tree, &info, Some(band.at), theme, focus, &mut canvas, frame);
    }
    let side_columns = match beside {
        Some((_at, percent)) => percent_columns(percent, size.columns),
        None => 0,
    };
    let body_columns = size.columns.saturating_sub(side_columns);
    let body = Viewport { first: 0, origin: top, left: 0, height: body_rows, draw: true };
    let measured = lay_body(tree, &info, theme, focus, body, body_columns, frame);
    if body_rows != 0
        && side_columns != 0
        && let Some((at, _percent)) = beside
    {
        let viewport = Viewport { first: 0, origin: top, left: body_columns, height: body_rows, draw: true };
        lay_side(tree, &info, at, theme, focus, viewport, side_columns, frame);
    } else {
        focus.side_scroll = 0;
    }
    measured
}

fn lay_body(
    tree: &Tree,
    info: &List<Info>,
    theme: &crate::Theme,
    focus: &mut Focus,
    mut view: Viewport,
    columns: u16,
    frame: &mut Frame,
) -> u32 {
    let mut measured = Canvas::new(columns, theme.base, Viewport::measure(), tree.len());
    let continues = body_logs(tree, info, focus);
    if !focus.follow && view.height != 0 {
        measured.measure_items();
    }
    if view.height != 0 && pin::has_candidate(info) {
        measured.measure_pins(tree.len());
    }
    walk(tree, info, None, theme, focus, &mut measured, frame);
    let rows = measured.rows();
    let last = rows.saturating_sub(u32::from(view.height.max(1)));
    let start = if focus.follow { last } else { measured.anchored_row(focus).unwrap_or(focus.scroll).min(last) };
    view.first = keep_focus(start, view.height, measured.focus_rows());
    let following_end = view.first == last && !continues && rows > u32::from(view.height);
    if following_end {
        focus.follow = true;
    }
    // Decide against the full body. Reserving the pinned row does not select another pin.
    if let Some(at) = measured.pin_above(view.first) {
        pin::draw(tree, info, at, view.origin, columns, theme.base, frame);
        view.origin = view.origin.saturating_add(1);
        view.height = view.height.saturating_sub(1);
        if view.height != 0 {
            if following_end {
                view.first = rows.saturating_sub(u32::from(view.height));
            }
            view.first = keep_focus(view.first, view.height, measured.focus_rows());
        }
    }
    focus.scroll = view.first;
    focus.anchor = if focus.follow || view.height == 0 { None } else { measured.anchor_at(view.first) };
    frame.set_scroll(focus.scroll);
    let mut canvas = Canvas::new(columns, theme.base, view, tree.len());
    walk(tree, info, None, theme, focus, &mut canvas, frame);
    rows
}

fn keep_focus(start: u32, height: u16, focused: Option<(u32, u32)>) -> u32 {
    if height != 0
        && let Some((first, end)) = focused
    {
        if first < start {
            return first;
        }
        if end > start.saturating_add(u32::from(height)) {
            return end.saturating_sub(u32::from(height)).min(first);
        }
    }
    start
}

fn percent_columns(percent: u8, columns: u16) -> u16 {
    let columns = u32::from(percent).checked_mul(u32::from(columns)).expect("u8 times u16 fits u32");
    let columns = columns.checked_div(100).expect("divisor is nonzero");
    u16::try_from(columns).expect("valid percent leaves at most the frame's columns")
}

#[expect(clippy::too_many_arguments, reason = "the side walk borrows the renderer's tree, looks, focus and viewport")]
fn lay_side(
    tree: &Tree,
    info: &List<Info>,
    at: u32,
    theme: &crate::Theme,
    focus: &mut Focus,
    mut viewport: Viewport,
    columns: u16,
    frame: &mut Frame,
) {
    let data = info.get(at).expect("side information exists");
    let look = data.look.expect("side has a look");
    for row in viewport.origin..viewport.origin.saturating_add(viewport.height) {
        for column in viewport.left..viewport.left.saturating_add(columns) {
            frame.put(crate::Position { row, column }, Cell { glyph: ' ', paint: data.paint });
        }
        if let Some(border) = look.border {
            frame.put(
                crate::Position { row, column: viewport.left },
                Cell { glyph: border.down, paint: border.paint.over(data.paint) },
            );
        }
    }
    let divider = u16::from(look.border.is_some());
    viewport.left = viewport.left.saturating_add(divider);
    let inner = columns.saturating_sub(divider);
    if focus.side_scroll != 0 {
        let mut measured = Canvas::new(inner, data.paint, Viewport::measure(), tree.len());
        walk(tree, info, Some(at), theme, focus, &mut measured, frame);
        let last = measured.rows().saturating_sub(u32::from(viewport.height));
        focus.side_scroll = focus.side_scroll.min(last);
    }
    focus.side_rows = viewport.height;
    viewport.first = focus.side_scroll;
    let mut canvas = Canvas::new(inner, data.paint, viewport, tree.len());
    walk(tree, info, Some(at), theme, focus, &mut canvas, frame);
}

fn body_logs(tree: &Tree, info: &List<Info>, focus: &mut Focus) -> bool {
    let mut skip = 0;
    let mut continues = false;
    for at in 0..tree.len() {
        if at < skip {
            continue;
        }
        let node = tree.get(at).expect("body node exists");
        if let Some(look) = info.get(at).expect("node information exists").look
            && look.place != Place::Body
        {
            skip = at.saturating_add(node.size);
            continue;
        }
        if node.role == Role::Log {
            if let Some(request) = node.end_request
                && request > focus.ended
            {
                focus.follow = true;
                focus.ended = request;
            }
            continues = continues || node.states.as_slice().contains(&State::Continues);
        }
    }
    if continues {
        focus.follow = false;
    }
    continues
}

#[derive(Debug)]
struct Band {
    at: u32,
    place: Place,
    rows: u32,
    shown: u16,
    origin: u16,
}

fn reserve(band: &mut Band, left: &mut u16) {
    band.shown = u16::try_from(band.rows.min(u32::from(*left))).expect("room fits u16");
    *left = left.saturating_sub(band.shown);
}

#[derive(Debug)]
struct Parent {
    pin: Option<u32>,
    item: Option<canvas::ItemStart>,
    end: u32,
    indent: u16,
    next: Option<u64>,
    region: Option<RegionLook>,
    spaced: bool,
    children: bool,
    start: u32,
    region_paint: Paint,
    table: Option<table::Columns>,
}

#[expect(clippy::too_many_lines, reason = "the preorder walk keeps region entry, role layout and region exit together")]
fn walk(
    tree: &Tree,
    info: &List<Info>,
    root: Option<u32>,
    theme: &crate::Theme,
    focus: &Focus,
    out: &mut Canvas,
    frame: &mut Frame,
) {
    let (begin, end) = match root {
        Some(at) => (at, at.saturating_add(tree.get(at).expect("band root exists").size)),
        None => (0, tree.len()),
    };
    let mut parents: Stack<Parent> = Stack::with_capacity(tree.len());
    let mut skip = begin;
    for at in begin..end {
        if at < skip {
            continue;
        }
        for _ancestor in 0..parents.len() {
            if parents.top().expect("ancestor exists").end > at {
                break;
            }
            let parent = parents.pop().expect("ancestor exists");
            out.finish_annotated(tree, info, frame);
            out.forget_empty_pin(parent.pin);
            out.cancel_gap(parent.end);
            if let Some(region) = parent.region {
                out.leave_region(region, frame);
            }
            out.end_item(parent.item);
        }
        let n = tree.get(at).expect("preorder node exists");
        let data = *info.get(at).expect("node information exists");
        let until = at.saturating_add(n.size);
        if let Some(look) = data.look {
            let separate = match look.place {
                Place::Top | Place::Bottom | Place::Side { .. } => root != Some(at),
                Place::Body => false,
            };
            if separate {
                skip = until;
                continue;
            }
        }
        if let Some(parent) = parents.top_mut()
            && parent.spaced
        {
            if parent.children {
                out.finish_annotated(tree, info, frame);
                if out.rows() > parent.start {
                    out.gap(parent.end, parent.region_paint);
                }
            }
            parent.children = true;
        }
        let indent = match parents.top() {
            Some(p) => p.indent,
            None => 0,
        };
        if data.title {
            let indent = indent.saturating_add(2);
            descriptions(tree, at, until, indent, info, theme, focus, out, frame);
            skip = until;
            continue;
        }
        let item = out.start_item(n.key);
        let mut region = data.look;
        if let Some(look) = region {
            let look = match look.place {
                // The renderer draws the side's divider; its canvas keeps the padding alone.
                Place::Side { .. } => RegionLook { border: None, ..look },
                Place::Top | Place::Body | Place::Bottom => look,
            };
            region = Some(look);
            out.enter_region(look, data.paint, frame);
            if look.border.is_some()
                && let Some(title) = data.border_title
            {
                let mut title_line = Canvas::first_line(out.columns(), theme.base, tree.len());
                let mut end_line = Canvas::first_line(out.columns(), theme.base, tree.len());
                content_part(tree, title, info, theme, false, Some(Align::Start), &mut title_line, frame);
                content_part(tree, title, info, theme, false, Some(Align::End), &mut end_line, frame);
                title_line.finish(frame);
                end_line.finish(frame);
                out.title(&title_line, &end_line, look, frame);
            }
            if look.arrange == Arrange::Spread {
                spread(tree, at, info, theme, focus, out, frame);
                out.leave_region(look, frame);
                out.end_item(item);
                skip = until;
                continue;
            }
        }
        out.start(indent);
        if n.role == Role::Row
            && let Some(table) = parent_table(parents.top())
        {
            table.row(tree, at, info, theme, focus, out, frame);
            skip = until;
            continue;
        }
        if n.role == Role::Menu && crate::options::field(tree, n.id).is_some() {
            options_menu(tree, at, info, theme, focus, out, frame);
            if let Some(look) = region {
                out.leave_region(look, frame);
            }
            skip = until;
            continue;
        }
        let mut number = None;
        if n.role == Role::Item
            && let Some(parent) = parents.top_mut()
        {
            number = parent.next;
            if let Some(next) = &mut parent.next {
                *next = next.saturating_add(1);
            }
        }
        let table = open_table(tree, at, info, theme, out, frame);
        out.note_pin(data.pin);
        let within_item = out.within_item();
        let description_indent = out.description_indent();
        let child_indent = node(tree, at, info, theme, focus, number, out, frame);
        match child_indent {
            Some(indent) => {
                if n.role == Role::Item {
                    skip = roles::item_text_end(tree, at);
                    descriptions(tree, at.saturating_add(1), skip, indent, info, theme, focus, out, frame);
                }
                if !(n.role.is_list_item() || n.role == Role::Disclosure && n.name.is_some()) {
                    let described_indent = if within_item { description_indent } else { indent };
                    descriptions(tree, at, at.saturating_add(1), described_indent, info, theme, focus, out, frame);
                }
                let next = ordered(n);
                parents
                    .push(Parent {
                        pin: data.pin,
                        item,
                        end: until,
                        indent,
                        next,
                        region,
                        spaced: data.spaced,
                        children: false,
                        start: out.rows(),
                        region_paint: data.region_paint,
                        table,
                    })
                    .expect("parents fit nodes");
            }
            None => {
                let indent = if n.role == Role::Row && roles::empty_header_row(tree, at) {
                    out.indent()
                } else {
                    description_indent
                };
                descriptions(tree, at, until, indent, info, theme, focus, out, frame);
                out.forget_empty_pin(data.pin);
                if let Some(look) = region.take() {
                    out.leave_region(look, frame);
                }
                out.end_item(item);
                skip = until;
            }
        }
    }
    for _ancestor in 0..parents.len() {
        let parent = parents.pop().expect("ancestor exists");
        out.finish_annotated(tree, info, frame);
        out.forget_empty_pin(parent.pin);
        out.cancel_gap(parent.end);
        if let Some(region) = parent.region {
            out.leave_region(region, frame);
        }
        out.end_item(parent.item);
    }
    out.finish(frame);
}

fn parent_table(parent: Option<&Parent>) -> Option<&table::Columns> {
    parent?.table.as_ref()
}

fn open_table(
    tree: &Tree,
    at: u32,
    info: &List<Info>,
    theme: &crate::Theme,
    out: &mut Canvas,
    frame: &mut Frame,
) -> Option<table::Columns> {
    if tree.get(at).expect("node exists").role != Role::Table {
        return None;
    }
    out.finish_annotated(tree, info, frame);
    Some(table::Columns::new(tree, at, info, theme, out.room().saturating_sub(out.indent()), frame))
}

#[expect(clippy::manual_find, reason = "step code scans without closures")]
fn title_node(tree: &Tree, at: u32, look: RegionLook) -> Option<u32> {
    let border = look.border?;
    if !border.title {
        return None;
    }
    let root = tree.get(at).expect("region exists");
    for child in at.saturating_add(1)..at.saturating_add(root.size) {
        if tree.get(child).expect("descendant exists").role == (Role::Heading { level: 1 }) {
            return Some(child);
        }
    }
    None
}

#[expect(clippy::too_many_arguments, reason = "role rendering borrows the walk's inputs")]
#[expect(clippy::match_same_arms, reason = "the role contract keeps one arm per newly mapped role")]
fn node(
    tree: &Tree,
    at: u32,
    info: &List<Info>,
    theme: &crate::Theme,
    focus: &Focus,
    number: Option<u64>,
    out: &mut Canvas,
    frame: &mut Frame,
) -> Option<u16> {
    let n = tree.get(at).expect("node exists");
    let data = info.get(at).expect("node information exists");
    let paint = data.paint;
    out.looks(data.align, data.band);
    let focused = focus.node == Some(n.id);
    out.tag_focus(focused);
    let indent = out.indent();
    match n.role {
        Role::Page | Role::Group | Role::Slot => Some(indent),
        Role::Table => Some(indent),
        Role::Row => {
            roles::row(tree, at, info, theme, focused, out, frame);
            None
        }
        Role::Cell => roles::line(tree, at, info, theme, focused, out, frame),
        Role::ColumnHeader => roles::line(tree, at, info, theme, focused, out, frame),
        Role::RowHeader => roles::line(tree, at, info, theme, focused, out, frame),
        Role::Term => roles::line(tree, at, info, theme, focused, out, frame),
        Role::Description => Some(indent.saturating_add(2)),
        Role::Tree => Some(roles::named(tree, at, info, focused, out, frame)),
        Role::TreeItem => Some(roles::item(tree, at, info, theme, focused, None, out, frame)),
        Role::Menu => Some(roles::named(tree, at, info, focused, out, frame)),
        Role::MenuItem => control(tree, at, info, theme, focus, out, frame),
        Role::ChoiceGroup => Some(roles::named(tree, at, info, focused, out, frame)),
        Role::Choice => control(tree, at, info, theme, focus, out, frame),
        Role::Select => Some(roles::named(tree, at, info, focused, out, frame)),
        Role::Option => control(tree, at, info, theme, focus, out, frame),
        Role::Check => control(tree, at, info, theme, focus, out, frame),
        Role::Tabs => Some(roles::named(tree, at, info, focused, out, frame)),
        Role::Tab => control(tree, at, info, theme, focus, out, frame),
        Role::Log => Some(roles::named(tree, at, info, focused, out, frame)),
        Role::Progress | Role::Meter => roles::line(tree, at, info, theme, focused, out, frame),
        Role::Code => roles::line(tree, at, info, theme, focused, out, frame),
        Role::Quote => roles::line(tree, at, info, theme, focused, out, frame),
        Role::Figure => Some(roles::named(tree, at, info, focused, out, frame)),
        Role::Dialog => Some(roles::named(tree, at, info, focused, out, frame)),
        Role::Disclosure => Some(roles::named(tree, at, info, focused, out, frame)),
        Role::Drawing => Some(roles::named(tree, at, info, focused, out, frame)),
        Role::Image => roles::line(tree, at, info, theme, focused, out, frame),
        Role::Banner
        | Role::Navigation
        | Role::Main
        | Role::Complementary
        | Role::ContentInfo
        | Role::Form
        | Role::Search
        | Role::Region
        | Role::List => {
            if let Some(name) = &n.name {
                out.safe(name, paint, focused, frame);
                words::colon(name, paint, out, frame);
                words::states(n, paint, out, frame);
                out.finish_annotated(tree, info, frame);
                Some(indent.saturating_add(2))
            } else {
                Some(indent)
            }
        }
        Role::Item => Some(roles::item(tree, at, info, theme, focused, number, out, frame)),
        Role::Heading { .. } => {
            content(tree, at, info, theme, focused, out, frame);
            words::states(n, paint, out, frame);
            out.finish_annotated(tree, info, frame);
            None
        }
        Role::Paragraph | Role::Text | Role::Time | Role::Status | Role::Alert | Role::Separator => {
            out.line();
            if n.role == Role::Alert {
                out.safe(b"! ", paint, focused, frame);
            }
            if n.role == Role::Separator {
                out.safe(b"--", paint, focused, frame);
            } else {
                content(tree, at, info, theme, focused, out, frame);
            }
            words::states(n, paint, out, frame);
            out.finish_annotated(tree, info, frame);
            None
        }
        Role::Button | Role::Link | Role::TextField | Role::TextArea => {
            control(tree, at, info, theme, focus, out, frame)
        }
    }
}

#[expect(clippy::manual_map, reason = "step code uses an explicit match instead of Option combinators")]
fn ordered(n: &Node) -> Option<u64> {
    if n.role == Role::List {
        match n.ordered {
            Some(first) => Some(u64::from(first)),
            None => None,
        }
    } else {
        None
    }
}

fn control(
    tree: &Tree,
    at: u32,
    info: &List<Info>,
    theme: &crate::Theme,
    focus: &Focus,
    out: &mut Canvas,
    frame: &mut Frame,
) -> Option<u16> {
    let n = tree.get(at).expect("control exists");
    let own = info.get(at).expect("control information exists").paint;
    let focused = focus.node == Some(n.id);
    let paint = if focused { theme.focus.over(own) } else { own };
    out.clip_line(n.role == Role::TextField);
    out.control(focused, theme.glyphs.focus, paint, frame);
    words::mark(n, paint, out, frame);
    let labelled = !n.role.is_text_field() || info.get(at).expect("control information exists").label;
    if labelled {
        content(tree, at, info, theme, focused, out, frame);
    }
    if n.role.is_text_field() {
        if labelled {
            out.safe(b": ", paint, focused, frame);
        }
        let value_paint = if focused { focused_value_paint(n, theme, own, paint) } else { paint };
        out.field(n, focus, theme, value_paint, frame);
        if labelled {
            words::entry(n, paint, out, frame);
        }
    }
    if labelled {
        if tree.disabled(n.id) && !n.states.as_slice().contains(&State::Disabled) {
            out.safe(words::DISABLED, paint, focused, frame);
        }
        words::states(n, paint, out, frame);
    }
    out.finish_annotated(tree, info, frame);
    out.clip_line(false);
    out.tag_focus(false);
    None
}

fn content(
    tree: &Tree,
    at: u32,
    info: &List<Info>,
    theme: &crate::Theme,
    focused: bool,
    out: &mut Canvas,
    frame: &mut Frame,
) {
    content_part(tree, at, info, theme, focused, None, out, frame);
}

#[expect(clippy::too_many_arguments, reason = "title capture selects runs by their inherited alignment")]
fn content_part(
    tree: &Tree,
    at: u32,
    info: &List<Info>,
    theme: &crate::Theme,
    focused: bool,
    part: Option<Align>,
    out: &mut Canvas,
    frame: &mut Frame,
) {
    let root = tree.get(at).expect("content root exists");
    let end = at.saturating_add(root.size);
    let mut found = false;
    let block = block_look(root.role, theme);
    let link = theme.style(theme.link);
    let backticks = root.role != Role::Code && theme.code.is_none();
    let mut external: Stack<u32> = Stack::with_capacity(tree.len());
    for index in at..end {
        for _link in 0..external.len() {
            let link = *external.top().expect("link exists");
            if link.saturating_add(tree.get(link).expect("link exists").size) > index {
                break;
            }
            external_url(tree, external.pop().expect("link exists"), info, theme, block, focused, out, frame);
        }
        let data = info.get(index).expect("content information exists");
        if let Some(part) = part
            && data.align != part
        {
            continue;
        }
        let node = tree.get(index).expect("content descendant exists");
        if !node.text.is_empty() || index == at && node.name.is_some() {
            out.note_pin(data.pin);
        }
        if node.external.is_some() {
            external.push(index).expect("links fit nodes");
        }
        let mut under = look_paint(block, data.paint);
        if !external.is_empty() {
            under = look_paint(link, under);
        }
        for run in &node.text {
            found = true;
            let mut paint =
                if root.role == Role::Code && run.run == Run::Code { under } else { run_paint(run.run, theme, under) };
            if focused {
                paint = theme.focus.over(paint);
            }
            let ticks = backticks && run.run == Run::Code;
            if ticks {
                out.content(b"`", paint, focused, tree, info, frame);
            }
            out.content(&run.text, paint, focused, tree, info, frame);
            if ticks {
                out.content(b"`", paint, focused, tree, info, frame);
            }
        }
    }
    if !found
        && (part.is_none() || part == Some(info.get(at).expect("root information exists").align))
        && root.role != Role::Progress
        && root.role != Role::Meter
        && let Some(name) = &root.name
    {
        let mut paint = look_paint(block, info.get(at).expect("node information exists").paint);
        if root.external.is_some() {
            paint = look_paint(link, paint);
        }
        if focused {
            paint = theme.focus.over(paint);
        }
        out.content(name, paint, focused, tree, info, frame);
    }
    for _link in 0..external.len() {
        let index = external.pop().expect("link exists");
        if index != at || found || theme.link.is_none() || root.name.as_deref() != root.external.as_deref() {
            external_url(tree, index, info, theme, block, focused, out, frame);
        }
    }
}

fn block_look(role: Role, theme: &crate::Theme) -> Option<&StyleLook> {
    if role == Role::Code {
        theme.style(theme.block)
    } else if role == Role::Quote {
        theme.style(theme.quote)
    } else {
        None
    }
}

fn look_paint(look: Option<&StyleLook>, under: Paint) -> Paint {
    match look {
        Some(look) => look.paint.over(under),
        None => under,
    }
}

fn run_paint(run: Run, theme: &crate::Theme, under: Paint) -> Paint {
    let style = match run {
        Run::Strong => theme.strong,
        Run::Emphasis => theme.emphasis,
        Run::Code => theme.code,
        Run::Plain | Run::Link { .. } | Run::ValueText => None,
    };
    look_paint(theme.style(style), under)
}

#[expect(clippy::too_many_arguments, reason = "the address borrows the inline walk and its enclosing block look")]
fn external_url(
    tree: &Tree,
    at: u32,
    info: &List<Info>,
    theme: &crate::Theme,
    block: Option<&StyleLook>,
    focused: bool,
    out: &mut Canvas,
    frame: &mut Frame,
) {
    let n = tree.get(at).expect("link exists");
    if let Some(url) = &n.external {
        if theme.link.is_some() && label_is_url(tree, at, n.size, url) {
            return;
        }
        let mut paint = look_paint(block, info.get(at).expect("node information exists").paint);
        if let Some(look) = theme.style(theme.link) {
            paint = look.described.unwrap_or(look.paint).over(paint);
        }
        if focused {
            paint = theme.focus.over(paint);
        }
        out.safe(b" <", paint, focused, frame);
        out.safe(url, paint, focused, frame);
        out.safe(b">", paint, focused, frame);
    }
}

/// Compare the label's runs without collecting a copy of the label.
fn label_is_url(tree: &Tree, at: u32, size: u32, url: &[u8]) -> bool {
    let mut rest = url;
    for index in at..at.saturating_add(size) {
        let node = tree.get(index).expect("link descendant exists");
        for run in &node.text {
            let Some(after) = rest.strip_prefix(run.text.as_ref()) else { return false };
            rest = after;
        }
    }
    rest.is_empty()
}

#[expect(clippy::too_many_arguments, reason = "descriptions follow the consumed subtree in preorder")]
fn descriptions(
    tree: &Tree,
    begin: u32,
    end: u32,
    description_indent: u16,
    info: &List<Info>,
    theme: &crate::Theme,
    focus: &Focus,
    out: &mut Canvas,
    frame: &mut Frame,
) {
    let indent = out.indent();
    for at in begin..end {
        let n = tree.get(at).expect("described node exists");
        if let Some(bytes) = &n.description {
            out.finish(frame);
            out.start(description_indent);
            let data = info.get(at).expect("node information exists");
            if !bytes.is_empty() {
                out.note_pin(data.pin);
            }
            let focused = focus.node == Some(n.id);
            let mut paint = data.description_paint();
            if focused {
                paint = theme.focus.over(paint);
            }
            out.tag_focus(focused);
            out.safe(bytes, paint, focused, frame);
            out.tag_focus(false);
            out.finish(frame);
        }
    }
    out.start(indent);
}

fn first_line(bytes: &[u8]) -> &[u8] {
    for (at, byte) in bytes.iter().enumerate() {
        if *byte == b'\n' || *byte == b'\r' {
            return bytes.get(..at).expect("first line is a prefix");
        }
    }
    bytes
}

fn option_name_width(node: &Node) -> u16 {
    match &node.name {
        Some(name) => canvas::text_width(first_line(name)),
        None => 0,
    }
}

fn option_width(tree: &Tree, at: u32, end: u32) -> u16 {
    let mut longest = 0;
    for item in at.saturating_add(1)..end {
        let node = tree.get(item).expect("menu descendant exists");
        if node.role == Role::MenuItem {
            longest = longest.max(option_name_width(node));
        }
    }
    longest
}

fn focused_value_paint(node: &Node, theme: &crate::Theme, own: Paint, focused: Paint) -> Paint {
    let mut paint = focused;
    for token in &node.styles {
        for look in &theme.styles {
            if *token == look.style
                && let Some(value) = look.focused_value
            {
                paint = value.over(own);
            }
        }
    }
    paint
}

fn active_name_paint(node: &Node, theme: &crate::Theme, region: Paint, composed: Paint) -> Paint {
    let mut paint = composed;
    for token in &node.styles {
        for look in &theme.styles {
            if *token == look.style
                && let Some(name) = look.active_name
            {
                paint = theme.focus.over(theme.active.over(name.over(region)));
            }
        }
    }
    paint
}

fn option_description(
    node: &Node,
    data: &Info,
    active: bool,
    longest: u16,
    theme: &crate::Theme,
    out: &mut Canvas,
    frame: &mut Frame,
) {
    let paint = if active { theme.focus.over(theme.active.over(data.paint)) } else { data.paint };
    if let Some(description) = &node.description {
        let width = option_name_width(node);
        for _space in 0..longest.saturating_sub(width).saturating_add(3) {
            out.safe(b" ", paint, false, frame);
        }
        let mut described = data.description_paint();
        if active {
            described = theme.focus.over(theme.active.over(described));
        }
        out.safe(first_line(description), described, false, frame);
    }
}

/// A named text child aligned End uses the name's row, only if both fit.
fn option_side(tree: &Tree, item: u32, info: &List<Info>, indent: u16, out: &mut Canvas, frame: &mut Frame) {
    let node = tree.get(item).expect("option exists");
    for child in item.saturating_add(1)..item.saturating_add(node.size) {
        let side = tree.get(child).expect("option descendant exists");
        let data = info.get(child).expect("option descendant information exists");
        if data.parent == Some(item)
            && side.role == Role::Text
            && data.align == Align::End
            && let Some(name) = &side.name
        {
            let line = first_line(name);
            let length = canvas::text_width(line);
            let used = indent.saturating_add(2).saturating_add(option_name_width(node));
            if let Some(start) = out.room().checked_sub(length)
                && start.saturating_sub(used) >= 2
            {
                for _space in used..start {
                    out.safe(b" ", data.paint, false, frame);
                }
                if !line.is_empty() {
                    out.note_pin(data.pin);
                }
                out.safe(line, data.paint, false, frame);
            }
            break;
        }
    }
}

fn options_menu(
    tree: &Tree,
    at: u32,
    info: &List<Info>,
    theme: &crate::Theme,
    focus: &Focus,
    out: &mut Canvas,
    frame: &mut Frame,
) {
    let menu = tree.get(at).expect("options menu exists");
    let end = at.saturating_add(menu.size);
    let longest = option_width(tree, at, end);
    let indent = out.indent();
    let start = out.rows();
    let spaced = info.get(at).expect("menu information exists").spaced;
    for item in at.saturating_add(1)..end {
        let node = tree.get(item).expect("menu descendant exists");
        if node.role != Role::MenuItem {
            continue;
        }
        let data = info.get(item).expect("item information exists");
        let active = focus.active == Some(node.id);
        let band = if active { Some(theme.active.over(data.paint)) } else { data.band };
        let mut paint = data.paint;
        if active {
            paint = theme.focus.over(theme.active.over(paint));
        }
        if spaced && out.rows() > start {
            out.gap(end, info.get(at).expect("menu information exists").region_paint);
        }
        out.start(indent);
        out.note_pin(data.pin);
        out.looks(Align::Start, band);
        out.tag_focus(false);
        out.clip_line(true);
        out.line();
        let mut mark = [0; 4];
        let glyph = if active { theme.glyphs.focus } else { ' ' };
        out.safe(glyph.encode_utf8(&mut mark).as_bytes(), paint, false, frame);
        out.safe(b" ", paint, false, frame);
        if let Some(name) = &node.name {
            let name_paint = if active { active_name_paint(node, theme, data.region_paint, paint) } else { paint };
            out.safe(first_line(name), name_paint, false, frame);
        }
        if data.option_description_indent.is_some() {
            option_side(tree, item, info, indent, out, frame);
        } else {
            option_description(node, data, active, longest, theme, out, frame);
        }
        words::option_states(node, paint, out, frame);
        out.finish(frame);
        out.clip_line(false);
        if let Some(hanging) = data.option_description_indent
            && hanging < out.room().saturating_sub(indent)
            && let Some(description) = &node.description
            && !description.is_empty()
        {
            out.start(indent.saturating_add(hanging));
            out.looks(Align::Start, None);
            out.safe(description, data.description_paint(), false, frame);
            out.finish(frame);
        }
    }
    out.cancel_gap(end);
    out.looks(Align::Start, None);
}

fn spread(
    tree: &Tree,
    at: u32,
    info: &List<Info>,
    theme: &crate::Theme,
    focus: &Focus,
    out: &mut Canvas,
    frame: &mut Frame,
) {
    let n = tree.get(at).expect("spread region exists");
    let mut children = List::with_capacity(n.size);
    let mut skip = at.saturating_add(1);
    for child in at.saturating_add(1)..at.saturating_add(n.size) {
        if child < skip {
            continue;
        }
        if !info.get(child).expect("child information exists").title {
            children.push(child).expect("children fit nodes");
        }
        skip = child.saturating_add(tree.get(child).expect("child exists").size);
    }
    let mut right = out.room();
    for (number, child) in children.iter().enumerate().rev() {
        let mut line = Canvas::first_line(out.room(), theme.base, tree.len());
        first_child_line(tree, *child, info, theme, focus, &mut line, frame);
        if number == 0 {
            out.spread_line(&line, 0, right);
        } else {
            let length = line.first_length().min(right);
            right = right.saturating_sub(length);
            out.spread_line(&line, right, length);
            right = right.saturating_sub(2);
        }
    }
    out.blank_line(frame);
}

/// Spread consumes a child's first role line without re-entering band layout.
/// Like the main walk, it descends with an ancestor stack, never recursion.
fn first_child_line(
    tree: &Tree,
    at: u32,
    info: &List<Info>,
    theme: &crate::Theme,
    focus: &Focus,
    out: &mut Canvas,
    frame: &mut Frame,
) {
    let end = at.saturating_add(tree.get(at).expect("spread child exists").size);
    let mut parents: Stack<Parent> = Stack::with_capacity(tree.len());
    let mut skip = at;
    for child in at..end {
        if child < skip {
            continue;
        }
        for _ancestor in 0..parents.len() {
            if parents.top().expect("ancestor exists").end > child {
                break;
            }
            let _parent = parents.pop().expect("ancestor exists");
            out.finish_annotated(tree, info, frame);
        }
        let n = tree.get(child).expect("child descendant exists");
        if info.get(child).expect("child information exists").title {
            skip = child.saturating_add(n.size);
            continue;
        }
        let indent = match parents.top() {
            Some(parent) => parent.indent,
            None => 0,
        };
        out.start(indent);
        if n.role == Role::Row
            && let Some(table) = parent_table(parents.top())
        {
            table.row(tree, child, info, theme, focus, out, frame);
            skip = child.saturating_add(n.size);
            continue;
        }
        let table = open_table(tree, child, info, theme, out, frame);
        let mut number = None;
        if n.role == Role::Item
            && let Some(parent) = parents.top_mut()
        {
            number = parent.next;
            if let Some(next) = &mut parent.next {
                *next = next.saturating_add(1);
            }
        }
        let within_item = out.within_item();
        let description_indent = out.description_indent();
        match node(tree, child, info, theme, focus, number, out, frame) {
            Some(indent) => {
                if !(n.role.is_list_item() || n.role == Role::Disclosure && n.name.is_some()) {
                    let described_indent = if within_item { description_indent } else { indent };
                    descriptions(
                        tree,
                        child,
                        child.saturating_add(1),
                        described_indent,
                        info,
                        theme,
                        focus,
                        out,
                        frame,
                    );
                }
                let next = ordered(n);
                parents
                    .push(Parent {
                        pin: None,
                        item: None,
                        end: child.saturating_add(n.size),
                        indent,
                        next,
                        region: None,
                        spaced: false,
                        children: false,
                        start: 0,
                        region_paint: theme.base,
                        table,
                    })
                    .expect("ancestors fit nodes");
            }
            None => {
                let indent = if n.role == Role::Row && roles::empty_header_row(tree, child) {
                    out.indent()
                } else {
                    description_indent
                };
                descriptions(tree, child, child.saturating_add(n.size), indent, info, theme, focus, out, frame);
                skip = child.saturating_add(n.size);
            }
        }
    }
    out.finish_annotated(tree, info, frame);
}
