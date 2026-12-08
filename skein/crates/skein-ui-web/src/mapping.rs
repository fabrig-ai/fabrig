//! The default semantic tree mapping (ui/web/elements.md).

use skein_ui::{EntryKind, Fraction, Made, Modifier, Role, Run, Shortcut, Source, State, TextRun};

use crate::{
    Look,
    dom::{Child, Element},
};

/// The platform's primary shortcut modifier, read once at startup.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Primary {
    Control,
    Meta,
}

/// The words the page part says for the states no attribute stands for (ui/web/elements.md).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Words<'a> {
    /// Said after a completed item's words.
    pub completed: &'a [u8],
}
impl Words<'static> {
    pub const ENGLISH: Words<'static> = Words { completed: b"completed" };
}

#[must_use]
pub fn element(made: &Made, look: &Look<'_>, prefix: &[u8], primary: Primary, words: &Words<'_>) -> Element {
    let mut e = core_element(made, look, prefix, primary);
    if made.attribute.states.as_slice().contains(&State::Completed) {
        let mut state = Element::new("span");
        state.set("id", &format!("skein-ui-state-{}", made.id.0));
        state.text(b" ");
        state.text(words.completed);
        crate::page::semantic_mut(&mut e).append(state);
    }
    if let Some(description) = &made.attribute.description {
        let id = format!("skein-ui-description-{}", made.id.0);
        let core = crate::page::semantic_mut(&mut e);
        if made.attribute.role != Role::Disclosure {
            core.set("aria-describedby", &id);
        }
        let mut words = Element::new("span");
        words.set("id", &id);
        if made.attribute.role == Role::Disclosure {
            words.text(b" ");
        }
        words.text(description);
        if made.attribute.role == Role::Disclosure {
            match core.children.first_mut().expect("disclosure has a summary") {
                Child::Element(summary) => summary.append(words),
                Child::Text(_) => unreachable!("summary is an element"),
            }
        } else if made.attribute.role.holds_words_inside() {
            core.append(words);
        } else if e.tag.is_empty() {
            e.append(words);
        } else {
            let mut pair = Element::new("");
            pair.append(e);
            pair.append(words);
            e = pair;
        }
    }
    e
}

fn core_element(made: &Made, look: &Look<'_>, prefix: &[u8], primary: Primary) -> Element {
    let a = &made.attribute;
    let mut e = base(a.role, made.id.0);
    override_element(&mut e, made, look);
    decorative_text(&mut e, made, look);
    let wrapped =
        a.role == Role::Disclosure && a.styles.iter().any(|style| look.wrapped_disclosure_names.contains(style));
    if a.role == Role::Disclosure {
        e.append(disclosure_summary(made, wrapped));
    } else {
        name(&mut e, made, look);
    }
    properties(&mut e, made);
    collection(&mut e, made);
    if let Some(placeholder) = &a.placeholder {
        e.set("placeholder", &words(placeholder));
    }
    if let Some(hint) = &a.hint
        && !wrapped
    {
        e.set("title", &words(hint));
    }
    for state in [
        State::Disabled,
        State::Inert,
        State::Expanded,
        State::Collapsed,
        State::Busy,
        State::Current,
        State::Invalid,
        State::Pressed,
        State::Selected,
        State::Required,
        State::Completed,
        State::SubmitsOnEnter,
        State::FoldsAway,
        State::ToLogEnd,
        State::Options,
    ] {
        if a.states.as_slice().contains(&state) {
            state_attribute(&mut e, a.role, a.bound, state);
        }
    }
    let classes: Vec<_> = a
        .styles
        .iter()
        .filter_map(|style| look.names.iter().find_map(|names| names.style(*style)))
        .map(words)
        .collect();
    if !classes.is_empty() {
        e.set("class", &classes.join(" "));
    }
    if let Some(region) = a.region
        && let Some(name) = look.names.iter().find_map(|names| names.region(region))
    {
        e.set("data-region", &words(name));
    }
    shortcut(&mut e, a.shortcut, primary);
    if a.role == Role::Link {
        if let Some(url) = &a.external {
            e.set("href", &words(url));
            e.set("rel", "noopener noreferrer");
            e.set("target", "_blank");
        } else {
            e.set("href", "");
        }
    }
    image(&mut e, made, look, prefix);
    value(&mut e, made);
    for run in &made.text {
        text_run(&mut e, run);
    }
    if a.role == Role::Code {
        let mut code = Element::new("code");
        code.children = std::mem::take(&mut e.children);
        e.append(code);
    }
    if a.role == Role::Progress || a.role == Role::Meter {
        let text: String = made.text.iter().map(|run| words(&run.text)).collect();
        if !text.is_empty() {
            e.set("aria-valuetext", &text);
        }
        if let Some(fraction) = a.fraction {
            e.set("aria-valuemin", "0");
            e.set("aria-valuemax", &fraction.total.to_string());
            e.set("aria-valuenow", &fraction.done.to_string());
            e.set("data-progress", &percent(fraction).to_string());
        }
    }
    if a.role.is_toggle() || (a.role == Role::TextField && a.name.is_some()) {
        return labelled(e, made);
    }
    if a.role == Role::Menu {
        return menu_element(e, made);
    }
    e
}

fn decorative_text(e: &mut Element, made: &Made, look: &Look<'_>) {
    let a = &made.attribute;
    if a.role == Role::Text
        && a.name.is_none()
        && a.description.is_none()
        && made.text.is_empty()
        && a.styles.iter().any(|style| look.decorative_text.contains(style))
    {
        e.set("aria-hidden", "true");
    }
}

fn menu_element(mut e: Element, made: &Made) -> Element {
    let a = &made.attribute;
    if a.role == Role::Menu && a.states.as_slice().contains(&State::Options) {
        e.set("role", "listbox");
        e.set("id", &format!("skein-ui-options-{}", made.id.0));
        return e;
    }
    let id = format!("skein-ui-menu-{}", made.id.0);
    e.set("id", &id);
    e.set("hidden", "");
    let mut button = Element::new("button");
    button.set("type", "button");
    button.set("aria-haspopup", "menu");
    button.set("aria-controls", &id);
    if let Some(menu_button) = &a.button {
        button.set("aria-label", &words(&menu_button.name));
    }
    button.set("aria-expanded", "false");
    if let Some(menu_button) = &a.button {
        button.text(&menu_button.words);
    } else if let Some(name) = &a.name {
        button.text(name);
    }
    let mut pair = Element::new("");
    pair.append(button);
    pair.append(e);
    pair
}

fn percent(fraction: Fraction) -> u128 {
    u128::from(fraction.done)
        .checked_mul(100)
        .expect("a u64 times 100 fits u128")
        .checked_div(u128::from(fraction.total))
        .expect("a fraction's total is above zero")
}

fn labelled(mut e: Element, made: &Made) -> Element {
    let id = format!("skein-ui-label-{}", made.id.0);
    e.remove("aria-label");
    e.set("id", &id);
    let mut label = Element::new("label");
    label.set("for", &id);
    if let Some(name) = &made.attribute.name {
        label.text(name);
    }
    let mut pair = Element::new("");
    if made.attribute.role == Role::TextField {
        pair.append(label);
        pair.append(e);
    } else {
        pair.append(e);
        pair.append(label);
    }
    pair
}

fn collection(e: &mut Element, made: &Made) {
    let a = &made.attribute;
    if let Some(first) = a.ordered {
        if e.tag == "ul" {
            e.tag = "ol".into();
        }
        if e.tag == "ol" {
            e.set("start", &first.to_string());
        }
    }
    if let Some(count) = a.count
        && a.role == Role::Table
    {
        e.set("aria-rowcount", &count.to_string());
    }
    if let Some(position) = a.position {
        e.set(if a.role == Role::Row { "aria-rowindex" } else { "aria-posinset" }, &position.to_string());
    }
    if let Some(sort) = a.sort {
        e.set(
            "aria-sort",
            match sort {
                skein_ui::Sort::Ascending => "ascending",
                skein_ui::Sort::Descending => "descending",
            },
        );
    }
    if let Some(spans) = a.spans {
        if spans.rows > 1 {
            e.set("rowspan", &spans.rows.to_string());
        }
        if spans.columns > 1 {
            e.set("colspan", &spans.columns.to_string());
        }
    }
}

fn properties(e: &mut Element, made: &Made) {
    let a = &made.attribute;
    if let Some(kind) = a.entry {
        e.set(
            "type",
            match kind {
                EntryKind::Text => "text",
                EntryKind::Number => "number",
                EntryKind::Email => "email",
                EntryKind::Telephone => "tel",
                EntryKind::Url => "url",
                EntryKind::Date => "date",
                EntryKind::Time => "time",
                EntryKind::Secret => "password",
            },
        );
    }
    if a.role == Role::Dialog || (a.focus.is_some() && !a.role.has_native_focus()) {
        e.set("tabindex", "-1");
    }
}

fn base(role: Role, id: u32) -> Element {
    let (tag, aria) = tag(role);
    let mut e = Element::new(tag);
    if role != Role::Page {
        e.set("data-node", &id.to_string());
    }
    if let Some(aria) = aria {
        e.set("role", aria);
    }
    match role {
        Role::Heading { level } => {
            if level > 6 || level == 0 {
                e.set("aria-level", &level.to_string());
            }
        }
        Role::ColumnHeader => e.set("scope", "col"),
        Role::RowHeader => e.set("scope", "row"),
        Role::Button => e.set("type", "button"),
        Role::TextField => e.set("type", "text"),
        Role::Choice => e.set("type", "radio"),
        Role::Check => e.set("type", "checkbox"),
        Role::Tab => e.set("href", ""),
        Role::Image => e.set("alt", ""),
        Role::Page
        | Role::Banner
        | Role::Navigation
        | Role::Main
        | Role::Complementary
        | Role::ContentInfo
        | Role::Form
        | Role::Search
        | Role::Region
        | Role::Paragraph
        | Role::Text
        | Role::List
        | Role::Item
        | Role::Table
        | Role::Row
        | Role::Cell
        | Role::Select
        | Role::Option
        | Role::Term
        | Role::Description
        | Role::Link
        | Role::TextArea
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
        | Role::MenuItem
        | Role::Disclosure
        | Role::Figure
        | Role::Group
        | Role::Slot
        | Role::Drawing => {}
    }
    e
}

fn state_attribute(e: &mut Element, role: Role, bound: bool, state: State) {
    match state {
        State::Disabled => e.set(
            if role.has_native_disabled() { "disabled" } else { "aria-disabled" },
            if role.has_native_disabled() { "" } else { "true" },
        ),
        State::Inert => e.set("inert", ""),
        // A modal's light-dismiss requests the same cancel event as Escape.
        State::FoldsAway if role == Role::Dialog => e.set("closedby", "any"),
        State::FoldsAway => e.set("data-folds-away", ""),
        State::ToLogEnd => e.set("data-to-log-end", ""),
        State::Expanded if role == Role::Disclosure && e.tag == "details" => {
            e.set("open", "");
            e.set("data-default-open", "");
        }
        State::Expanded => e.set("aria-expanded", "true"),
        State::Collapsed if role == Role::Button && bound => e.set("aria-expanded", "false"),
        State::Busy => e.set("aria-busy", "true"),
        State::Current => e.set("aria-current", if role == Role::Link { "page" } else { "true" }),
        State::Invalid => e.set("aria-invalid", "true"),
        State::Pressed => e.set(
            if role == Role::Check { "checked" } else { "aria-pressed" },
            if role == Role::Check { "" } else { "true" },
        ),
        State::Selected => e.set(
            if role == Role::Choice {
                "checked"
            } else if role == Role::Option {
                "selected"
            } else {
                "aria-selected"
            },
            if role.is_selectable() { "" } else { "true" },
        ),
        State::Collapsed
        | State::ShownFolded
        | State::Completed
        | State::Continues
        | State::Options
        | State::InlineActs => {}
        State::Required => {
            let native = role.has_native_required();
            e.set(if native { "required" } else { "aria-required" }, if native { "" } else { "true" });
        }
        State::SubmitsOnEnter => e.set("enterkeyhint", "send"),
    }
}

fn text_run(e: &mut Element, run: &TextRun) {
    let tag = match run.run {
        Run::ValueText => return,
        Run::Plain => None,
        Run::Emphasis => Some("em"),
        Run::Strong => Some("strong"),
        Run::Code => Some("code"),
        Run::Link { .. } => Some("a"),
    };
    if let Some(tag) = tag {
        let mut child = Element::new(tag);
        if tag == "a" {
            child.set("href", "");
        }
        child.text(&run.text);
        e.append(child);
    } else {
        e.text(&run.text);
    }
}

fn words(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Accessible roles queried by the browser face, in Chromium's vocabulary.
#[must_use]
pub const fn accessible(role: Role) -> &'static [&'static [u8]] {
    match role {
        Role::Page | Role::Slot | Role::Code => &[b"generic"],
        Role::Banner => &[b"banner"],
        Role::Navigation => &[b"navigation"],
        Role::Main => &[b"main"],
        Role::Complementary => &[b"complementary"],
        Role::ContentInfo => &[b"contentinfo"],
        Role::Form => &[b"form"],
        Role::Search => &[b"search"],
        Role::Region => &[b"region"],
        Role::Group => &[b"group"],
        Role::Heading { .. } => &[b"heading"],
        Role::Paragraph => &[b"paragraph"],
        Role::Text => &[b"StaticText"],
        Role::List => &[b"list"],
        Role::Item => &[b"listitem"],
        Role::Table => &[b"table", b"LayoutTable"],
        Role::Row => &[b"row", b"LayoutTableRow"],
        Role::Cell => &[b"cell", b"LayoutTableCell"],
        Role::ColumnHeader => &[b"columnheader", b"LayoutTableCell"],
        Role::RowHeader => &[b"rowheader", b"LayoutTableCell"],
        Role::Select => &[b"combobox"],
        Role::Option => &[b"option"],
        Role::Term => &[b"term"],
        Role::Description => &[b"definition"],
        Role::Button => &[b"button"],
        Role::Link => &[b"link"],
        Role::TextField => &[b"textbox", b"spinbutton", b"Date", b"InputTime"],
        Role::TextArea => &[b"textbox"],
        Role::Choice => &[b"radio"],
        Role::ChoiceGroup => &[b"radiogroup"],
        Role::Check => &[b"checkbox"],
        Role::Dialog => &[b"dialog"],
        Role::Status => &[b"status"],
        Role::Alert => &[b"alert"],
        Role::Log => &[b"log"],
        Role::Tree => &[b"tree"],
        Role::TreeItem => &[b"treeitem"],
        Role::Tabs => &[b"tablist"],
        Role::Tab => &[b"tab"],
        Role::Progress => &[b"progressbar"],
        Role::Meter => &[b"meter"],
        Role::Time => &[b"time"],
        Role::Quote => &[b"blockquote"],
        Role::Separator => &[b"separator"],
        Role::Menu => &[b"menu", b"listbox"],
        Role::MenuItem => &[b"menuitem", b"option"],
        Role::Disclosure => &[b"group", b"DisclosureTriangle"],
        Role::Image => &[b"image", b"StaticText"],
        Role::Figure | Role::Drawing => &[b"figure"],
    }
}

fn disclosure_summary(made: &Made, wrapped: bool) -> Element {
    let a = &made.attribute;
    let mut summary = Element::new("summary");
    if wrapped && let Some(hint) = &a.hint {
        summary.set("title", &words(hint));
    }
    if let Some(name) = &a.name {
        if wrapped {
            let mut span = Element::new("span");
            span.set("id", &format!("skein-ui-disclosure-name-{}", made.id.0));
            span.text(name);
            summary.append(span);
        } else {
            summary.text(name);
        }
    }
    summary
}

fn name(e: &mut Element, made: &Made, look: &Look<'_>) {
    let a = &made.attribute;
    if let Some(name) = &a.name {
        match a.role {
            Role::Button if a.styles.iter().any(|style| look.button_labels.contains(style)) => {
                e.set("aria-label", &words(name));
            }
            Role::Button | Role::Tab | Role::Option => e.text(name),
            Role::MenuItem => {
                if a.description.is_some() {
                    e.set("aria-label", &words(name));
                    let mut span = Element::new("span");
                    span.text(name);
                    e.append(span);
                } else {
                    e.text(name);
                }
            }
            Role::Disclosure => {}
            Role::Image => e.set("alt", &words(name)),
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
            | Role::Link
            | Role::TextField
            | Role::TextArea
            | Role::Choice
            | Role::ChoiceGroup
            | Role::Check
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
            | Role::Figure
            | Role::Group
            | Role::Slot
            | Role::Drawing => e.set("aria-label", &words(name)),
        }
    }
}

fn image(e: &mut Element, made: &Made, look: &Look<'_>, prefix: &[u8]) {
    let a = &made.attribute;
    if a.role == Role::Image {
        let source = match &a.source {
            Some(Source::Address(address)) => Some(words(address)),
            Some(Source::Picture(picture)) => picture_source(*picture, look, prefix),
            None => None,
        };
        if let Some(source) = source {
            e.set("src", &source);
        } else {
            e.tag = "span".into();
            e.remove("alt");
            if let Some(name) = &a.name {
                e.text(name);
            }
        }
    }
}

fn picture_source(picture: skein_ui::Picture, look: &Look<'_>, prefix: &[u8]) -> Option<String> {
    let owner = look.names.iter().find(|names| names.owner == picture.owner)?;
    let (_, files) = look.pictures.iter().find(|(owner, _)| *owner == picture.owner)?;
    let file = files.get(usize::from(picture.number))?;
    Some(format!("{}pictures/{}/{}", words(prefix), words(owner.prefix), words(file)))
}

fn value(e: &mut Element, made: &Made) {
    let a = &made.attribute;
    if let Some(value) = &made.value {
        match a.role {
            Role::TextArea => e.text(&value.text),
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
            | Role::List
            | Role::Item
            | Role::Table
            | Role::Row
            | Role::Cell
            | Role::ColumnHeader
            | Role::RowHeader
            | Role::Select
            | Role::Option
            | Role::Term
            | Role::Description
            | Role::Button
            | Role::Link
            | Role::TextField
            | Role::Choice
            | Role::ChoiceGroup
            | Role::Check
            | Role::Dialog
            | Role::Status
            | Role::Alert
            | Role::Log
            | Role::Tree
            | Role::TreeItem
            | Role::Tabs
            | Role::Tab
            | Role::Progress
            | Role::Meter
            | Role::Time
            | Role::Code
            | Role::Quote
            | Role::Separator
            | Role::Menu
            | Role::MenuItem
            | Role::Disclosure
            | Role::Image
            | Role::Figure
            | Role::Group
            | Role::Slot
            | Role::Drawing => e.set("value", &words(&value.text)),
        }
    }
}

fn tag(role: Role) -> (&'static str, Option<&'static str>) {
    match role {
        Role::Page | Role::Slot => ("div", None),
        Role::Group => ("div", Some("group")),
        Role::Banner => ("header", None),
        Role::Navigation => ("nav", None),
        Role::Main => ("main", None),
        Role::Complementary => ("aside", None),
        Role::ContentInfo => ("footer", None),
        Role::Form => ("form", None),
        Role::Search => ("search", None),
        Role::Region => ("section", None),
        Role::Heading { level } => match level {
            1 => ("h1", None),
            2 => ("h2", None),
            3 => ("h3", None),
            4 => ("h4", None),
            5 => ("h5", None),
            6 => ("h6", None),
            _ => ("div", Some("heading")),
        },
        Role::Paragraph => ("p", None),
        Role::Text => ("span", None),
        Role::List => ("ul", None),
        Role::Item => ("li", None),
        Role::Table => ("table", None),
        Role::Row => ("tr", None),
        Role::Cell => ("td", None),
        Role::ColumnHeader | Role::RowHeader => ("th", None),
        Role::Select => ("select", None),
        Role::Option => ("option", None),
        Role::Term => ("div", Some("term")),
        Role::Description => ("div", Some("definition")),
        Role::Button => ("button", None),
        Role::Link => ("a", None),
        Role::TextField | Role::Choice | Role::Check => ("input", None),
        Role::TextArea => ("textarea", None),
        Role::ChoiceGroup => ("div", Some("radiogroup")),
        Role::Dialog => ("dialog", None),
        Role::Status => ("div", Some("status")),
        Role::Alert => ("div", Some("alert")),
        Role::Log => ("div", Some("log")),
        Role::Tree => ("div", Some("tree")),
        Role::TreeItem => ("div", Some("treeitem")),
        Role::Tabs => ("div", Some("tablist")),
        Role::Tab => ("a", Some("tab")),
        Role::Progress => ("div", Some("progressbar")),
        Role::Meter => ("div", Some("meter")),
        Role::Time => ("time", None),
        Role::Code => ("pre", None),
        Role::Quote => ("blockquote", None),
        Role::Separator => ("hr", None),
        Role::Menu => ("div", Some("menu")),
        Role::MenuItem => ("div", Some("menuitem")),
        Role::Disclosure => ("details", None),
        Role::Image => ("img", None),
        Role::Figure | Role::Drawing => ("figure", None),
    }
}

fn shortcut(e: &mut Element, shortcut: Option<Shortcut>, primary: Primary) {
    if let Some(shortcut) = shortcut {
        let modifier = match shortcut.modifier {
            Modifier::Plain => "",
            Modifier::Primary => match primary {
                Primary::Control => "Control+",
                Primary::Meta => "Meta+",
            },
            Modifier::Alt => "Alt+",
        };
        let key = match shortcut {
            Shortcut::ESCAPE => "Escape".into(),
            Shortcut::LEFT => "ArrowLeft".into(),
            Shortcut::RIGHT => "ArrowRight".into(),
            _ => char::from(shortcut.key.to_ascii_uppercase()).to_string(),
        };
        e.set("aria-keyshortcuts", &format!("{modifier}{key}"));
    }
}

#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "over a dozen other roles all use their first accessible role when overriding the element (ui/web/elements.md, 5)"
)]
fn override_element(e: &mut Element, made: &Made, look: &Look<'_>) {
    let a = &made.attribute;
    if let Some((_, _, _, tag)) = look
        .elements
        .iter()
        .find(|(owner, role, style, _)| *owner == style.owner && *role == a.role && a.styles.as_slice().contains(style))
    {
        e.tag = (*tag).into();
        let aria = match a.role {
            Role::Page | Role::Text | Role::Slot => "generic",
            Role::TextArea => "textbox",
            Role::Time => "time",
            Role::Code => "code",
            Role::Disclosure => "group",
            role => std::str::from_utf8(accessible(role).first().expect("every role maps")).expect("ASCII role"),
        };
        e.set("role", aria);
    }
}

/// The menu supplies the context that makes its item a field's option (ui/web/elements.md).
pub(crate) fn option_element(element: &mut Element, node: skein_ui::NodeId) {
    let element = crate::page::semantic_mut(element);
    element.set("role", "option");
    element.set("id", &format!("skein-ui-option-{}", node.0));
}
