use super::fixtures::{self, OWNER};
use crate::{
    dom::{self, Element},
    mapping::{self, Primary, Words},
    page::{Op, Page},
};
use skein_ui::{
    Builder, Fraction, Made, Modifier, NodeId, Picture, Region, Role, Run, Shortcut, State, Style, TextRun, Value, View,
};

const ROLES: &[(Role, &str, &[&[u8]])] = &[
    (Role::Page, "<div></div>", &[b"generic"]),
    (Role::ColumnHeader, r#"<th data-node="1" scope="col"></th>"#, &[b"columnheader", b"LayoutTableCell"]),
    (Role::RowHeader, r#"<th data-node="1" scope="row"></th>"#, &[b"rowheader", b"LayoutTableCell"]),
    (Role::Select, r#"<select data-node="1"></select>"#, &[b"combobox"]),
    (Role::Option, r#"<option data-node="1"></option>"#, &[b"option"]),
    (Role::Banner, r#"<header data-node="1"></header>"#, &[b"banner"]),
    (Role::Navigation, r#"<nav data-node="1"></nav>"#, &[b"navigation"]),
    (Role::Main, r#"<main data-node="1"></main>"#, &[b"main"]),
    (Role::Complementary, r#"<aside data-node="1"></aside>"#, &[b"complementary"]),
    (Role::ContentInfo, r#"<footer data-node="1"></footer>"#, &[b"contentinfo"]),
    (Role::Form, r#"<form data-node="1"></form>"#, &[b"form"]),
    (Role::Search, r#"<search data-node="1"></search>"#, &[b"search"]),
    (Role::Region, r#"<section data-node="1"></section>"#, &[b"region"]),
    (Role::Group, r#"<div data-node="1" role="group"></div>"#, &[b"group"]),
    (Role::Heading { level: 1 }, r#"<h1 data-node="1"></h1>"#, &[b"heading"]),
    (Role::Heading { level: 2 }, r#"<h2 data-node="1"></h2>"#, &[b"heading"]),
    (Role::Heading { level: 3 }, r#"<h3 data-node="1"></h3>"#, &[b"heading"]),
    (Role::Heading { level: 4 }, r#"<h4 data-node="1"></h4>"#, &[b"heading"]),
    (Role::Heading { level: 5 }, r#"<h5 data-node="1"></h5>"#, &[b"heading"]),
    (Role::Heading { level: 6 }, r#"<h6 data-node="1"></h6>"#, &[b"heading"]),
    (Role::Heading { level: 7 }, r#"<div data-node="1" role="heading" aria-level="7"></div>"#, &[b"heading"]),
    (Role::Paragraph, r#"<p data-node="1"></p>"#, &[b"paragraph"]),
    (Role::Text, r#"<span data-node="1"></span>"#, &[b"StaticText"]),
    (Role::List, r#"<ul data-node="1"></ul>"#, &[b"list"]),
    (Role::Item, r#"<li data-node="1"></li>"#, &[b"listitem"]),
    (Role::Table, r#"<table data-node="1"></table>"#, &[b"table", b"LayoutTable"]),
    (Role::Row, r#"<tr data-node="1"></tr>"#, &[b"row", b"LayoutTableRow"]),
    (Role::Cell, r#"<td data-node="1"></td>"#, &[b"cell", b"LayoutTableCell"]),
    (Role::Term, r#"<div data-node="1" role="term"></div>"#, &[b"term"]),
    (Role::Description, r#"<div data-node="1" role="definition"></div>"#, &[b"definition"]),
    (Role::Button, r#"<button data-node="1" type="button"></button>"#, &[b"button"]),
    (Role::Link, r#"<a data-node="1" href=""></a>"#, &[b"link"]),
    (Role::TextField, r#"<input data-node="1" type="text">"#, &[b"textbox", b"spinbutton", b"Date", b"InputTime"]),
    (Role::TextArea, r#"<textarea data-node="1"></textarea>"#, &[b"textbox"]),
    (
        Role::Choice,
        r#"<input data-node="1" type="radio" id="skein-ui-label-1"><label for="skein-ui-label-1"></label>"#,
        &[b"radio"],
    ),
    (Role::ChoiceGroup, r#"<div data-node="1" role="radiogroup"></div>"#, &[b"radiogroup"]),
    (
        Role::Check,
        r#"<input data-node="1" type="checkbox" id="skein-ui-label-1"><label for="skein-ui-label-1"></label>"#,
        &[b"checkbox"],
    ),
    (Role::Dialog, r#"<dialog data-node="1" tabindex="-1"></dialog>"#, &[b"dialog"]),
    (Role::Status, r#"<div data-node="1" role="status"></div>"#, &[b"status"]),
    (Role::Alert, r#"<div data-node="1" role="alert"></div>"#, &[b"alert"]),
    (Role::Log, r#"<div data-node="1" role="log"></div>"#, &[b"log"]),
    (Role::Tree, r#"<div data-node="1" role="tree"></div>"#, &[b"tree"]),
    (Role::TreeItem, r#"<div data-node="1" role="treeitem"></div>"#, &[b"treeitem"]),
    (Role::Tabs, r#"<div data-node="1" role="tablist"></div>"#, &[b"tablist"]),
    (Role::Tab, r#"<a data-node="1" role="tab" href=""></a>"#, &[b"tab"]),
    (Role::Progress, r#"<div data-node="1" role="progressbar"></div>"#, &[b"progressbar"]),
    (Role::Time, r#"<time data-node="1"></time>"#, &[b"time"]),
    (Role::Code, r#"<pre data-node="1"><code></code></pre>"#, &[b"generic"]),
    (Role::Quote, r#"<blockquote data-node="1"></blockquote>"#, &[b"blockquote"]),
    (Role::Separator, r#"<hr data-node="1">"#, &[b"separator"]),
    (
        Role::Menu,
        r#"<button type="button" aria-haspopup="menu" aria-controls="skein-ui-menu-1" aria-expanded="false"></button><div data-node="1" role="menu" id="skein-ui-menu-1" hidden=""></div>"#,
        &[b"menu", b"listbox"],
    ),
    (Role::MenuItem, r#"<div data-node="1" role="menuitem"></div>"#, &[b"menuitem", b"option"]),
    (Role::Disclosure, r#"<details data-node="1"><summary></summary></details>"#, &[b"group", b"DisclosureTriangle"]),
    (Role::Image, r#"<span data-node="1"></span>"#, &[b"image", b"StaticText"]),
    (Role::Figure, r#"<figure data-node="1"></figure>"#, &[b"figure"]),
    (Role::Slot, r#"<div data-node="1"></div>"#, &[b"generic"]),
    (Role::Drawing, r#"<figure data-node="1"></figure>"#, &[b"figure"]),
];

#[test]
fn each_role_maps_to_its_element() {
    let fixture = fixtures::made(Role::Text);
    let look = fixtures::look();
    for (role, expected, _) in ROLES {
        let mut made = fixture.clone();
        made.attribute.role = *role;
        assert_eq!(
            dom::print(&mapping::element(&made, &look, b"/bundle/digest/", Primary::Control, &Words::ENGLISH)),
            *expected,
            "{role:?}"
        );
    }
}

#[test]
fn each_role_has_its_accessible_roles() {
    for (role, _, expected) in ROLES {
        assert_eq!(mapping::accessible(*role), *expected, "{role:?}");
    }
}

#[derive(Clone, Copy, Debug)]
enum Property {
    State(State),
    CompletedDescription,
    Options,
    Placeholder,
    Hint,
    Sort(skein_ui::Sort),
    Fraction(Option<Fraction>),
    Count,
    Order,
    Position,
    Spans(skein_ui::Spans),
    Description,
    Entry(skein_ui::EntryKind),
    Focus,
    Address,
    Name,
    Style,
    Region,
    Shortcut(Modifier),
    Primary(Primary),
    NamedKey(Shortcut),
    Value,
    Picture,
    External,
    Run(Run),
}

const LINK: Run = Run::Link { to: skein_lib::Token::new(1) };

const PROPERTIES: &[(Role, Property, &str)] = &[
    (
        Role::Menu,
        Property::Options,
        r#"<div data-node="1" role="listbox" id="skein-ui-options-1"><div data-node="2" role="option" id="skein-ui-option-2"></div><div data-node="3" role="option" id="skein-ui-option-3"></div></div>"#,
    ),
    (Role::List, Property::Order, r#"<ol data-node="1" start="4"></ol>"#),
    (
        Role::Progress,
        Property::Fraction(Some(Fraction { done: 42, total: 100 })),
        r#"<div data-node="1" role="progressbar" aria-valuetext="Words &amp; &lt;b&gt;" aria-valuemin="0" aria-valuemax="100" aria-valuenow="42" data-progress="42">Words &amp; &lt;b&gt;</div>"#,
    ),
    (
        Role::Progress,
        Property::Fraction(Some(Fraction { done: 100, total: 100 })),
        r#"<div data-node="1" role="progressbar" aria-valuetext="Words &amp; &lt;b&gt;" aria-valuemin="0" aria-valuemax="100" aria-valuenow="100" data-progress="100">Words &amp; &lt;b&gt;</div>"#,
    ),
    (
        Role::Progress,
        Property::Fraction(Some(Fraction { done: 1, total: 3 })),
        r#"<div data-node="1" role="progressbar" aria-valuetext="Words &amp; &lt;b&gt;" aria-valuemin="0" aria-valuemax="3" aria-valuenow="1" data-progress="33">Words &amp; &lt;b&gt;</div>"#,
    ),
    (
        Role::Progress,
        Property::Fraction(Some(Fraction { done: 2, total: 3 })),
        r#"<div data-node="1" role="progressbar" aria-valuetext="Words &amp; &lt;b&gt;" aria-valuemin="0" aria-valuemax="3" aria-valuenow="2" data-progress="66">Words &amp; &lt;b&gt;</div>"#,
    ),
    (
        Role::Progress,
        Property::Fraction(Some(Fraction { done: u64::MAX, total: u64::MAX })),
        r#"<div data-node="1" role="progressbar" aria-valuetext="Words &amp; &lt;b&gt;" aria-valuemin="0" aria-valuemax="18446744073709551615" aria-valuenow="18446744073709551615" data-progress="100">Words &amp; &lt;b&gt;</div>"#,
    ),
    (
        Role::Progress,
        Property::Fraction(None),
        r#"<div data-node="1" role="progressbar" aria-valuetext="Words &amp; &lt;b&gt;">Words &amp; &lt;b&gt;</div>"#,
    ),
    (Role::TextField, Property::State(State::Required), r#"<input data-node="1" type="text" required="">"#),
    (Role::TextArea, Property::State(State::Required), r#"<textarea data-node="1" required=""></textarea>"#),
    (Role::Select, Property::State(State::Required), r#"<select data-node="1" required=""></select>"#),
    (
        Role::Check,
        Property::State(State::Required),
        r#"<input data-node="1" type="checkbox" required="" id="skein-ui-label-1"><label for="skein-ui-label-1"></label>"#,
    ),
    (
        Role::ChoiceGroup,
        Property::State(State::Required),
        r#"<div data-node="1" role="radiogroup" aria-required="true"></div>"#,
    ),
    (
        Role::ColumnHeader,
        Property::Sort(skein_ui::Sort::Ascending),
        r#"<th data-node="1" scope="col" aria-sort="ascending"></th>"#,
    ),
    (
        Role::ColumnHeader,
        Property::Sort(skein_ui::Sort::Descending),
        r#"<th data-node="1" scope="col" aria-sort="descending"></th>"#,
    ),
    (
        Role::ColumnHeader,
        Property::Spans(skein_ui::Spans { rows: 2, columns: 3 }),
        r#"<th data-node="1" scope="col" rowspan="2" colspan="3"></th>"#,
    ),
    (Role::Option, Property::Name, r#"<option data-node="1">Words &amp; &lt;b&gt;</option>"#),
    (Role::Option, Property::State(State::Selected), r#"<option data-node="1" selected=""></option>"#),
    (Role::Select, Property::State(State::Disabled), r#"<select data-node="1" disabled=""></select>"#),
    (Role::Table, Property::Count, r#"<table data-node="1" aria-rowcount="20"></table>"#),
    (Role::Item, Property::Position, r#"<li data-node="1" aria-posinset="7"></li>"#),
    (Role::TreeItem, Property::Position, r#"<div data-node="1" role="treeitem" aria-posinset="7"></div>"#),
    (Role::Row, Property::Position, r#"<tr data-node="1" aria-rowindex="7"></tr>"#),
    (
        Role::Cell,
        Property::Spans(skein_ui::Spans { rows: 2, columns: 3 }),
        r#"<td data-node="1" rowspan="2" colspan="3"></td>"#,
    ),
    (Role::Cell, Property::Spans(skein_ui::Spans { rows: 1, columns: 1 }), r#"<td data-node="1"></td>"#),
    (
        Role::Region,
        Property::Description,
        r#"<section data-node="1" aria-describedby="skein-ui-description-1"></section><span id="skein-ui-description-1">Help &amp; &lt;b&gt;</span>"#,
    ),
    (
        Role::Cell,
        Property::Description,
        r#"<td data-node="1" aria-describedby="skein-ui-description-1"><span id="skein-ui-description-1">Help &amp; &lt;b&gt;</span></td>"#,
    ),
    (
        Role::Disclosure,
        Property::Description,
        r#"<details data-node="1"><summary><span id="skein-ui-description-1"> Help &amp; &lt;b&gt;</span></summary></details>"#,
    ),
    (Role::TextField, Property::Entry(skein_ui::EntryKind::Text), r#"<input data-node="1" type="text">"#),
    (Role::TextField, Property::Entry(skein_ui::EntryKind::Number), r#"<input data-node="1" type="number">"#),
    (Role::TextField, Property::Entry(skein_ui::EntryKind::Email), r#"<input data-node="1" type="email">"#),
    (Role::TextField, Property::Entry(skein_ui::EntryKind::Telephone), r#"<input data-node="1" type="tel">"#),
    (Role::TextField, Property::Entry(skein_ui::EntryKind::Url), r#"<input data-node="1" type="url">"#),
    (Role::TextField, Property::Entry(skein_ui::EntryKind::Date), r#"<input data-node="1" type="date">"#),
    (Role::TextField, Property::Entry(skein_ui::EntryKind::Time), r#"<input data-node="1" type="time">"#),
    (Role::TextField, Property::Entry(skein_ui::EntryKind::Secret), r#"<input data-node="1" type="password">"#),
    (Role::Heading { level: 1 }, Property::Focus, r#"<h1 data-node="1" tabindex="-1"></h1>"#),
    (Role::Image, Property::Address, r#"<img data-node="1" alt="" src="/a.png">"#),
    (Role::Button, Property::State(State::Disabled), r#"<button data-node="1" type="button" disabled=""></button>"#),
    (Role::Region, Property::State(State::Disabled), r#"<section data-node="1" aria-disabled="true"></section>"#),
    (Role::Region, Property::State(State::Expanded), r#"<section data-node="1" aria-expanded="true"></section>"#),
    (
        Role::Disclosure,
        Property::State(State::Expanded),
        r#"<details data-node="1" open="" data-default-open=""><summary></summary></details>"#,
    ),
    (Role::Region, Property::State(State::Busy), r#"<section data-node="1" aria-busy="true"></section>"#),
    (Role::Region, Property::State(State::Current), r#"<section data-node="1" aria-current="true"></section>"#),
    (Role::Link, Property::State(State::Current), r#"<a data-node="1" aria-current="page" href=""></a>"#),
    (Role::Region, Property::State(State::Invalid), r#"<section data-node="1" aria-invalid="true"></section>"#),
    (
        Role::Button,
        Property::State(State::Pressed),
        r#"<button data-node="1" type="button" aria-pressed="true"></button>"#,
    ),
    (
        Role::Check,
        Property::State(State::Pressed),
        r#"<input data-node="1" type="checkbox" checked="" id="skein-ui-label-1"><label for="skein-ui-label-1"></label>"#,
    ),
    (Role::Tab, Property::State(State::Selected), r#"<a data-node="1" role="tab" href="" aria-selected="true"></a>"#),
    (
        Role::Choice,
        Property::State(State::Selected),
        r#"<input data-node="1" type="radio" checked="" id="skein-ui-label-1"><label for="skein-ui-label-1"></label>"#,
    ),
    (
        Role::TextArea,
        Property::State(State::SubmitsOnEnter),
        r#"<textarea data-node="1" enterkeyhint="send"></textarea>"#,
    ),
    (Role::Region, Property::Name, r#"<section data-node="1" aria-label="Words &amp; &lt;b&gt;"></section>"#),
    (Role::Button, Property::Name, r#"<button data-node="1" type="button">Words &amp; &lt;b&gt;</button>"#),
    (Role::Disclosure, Property::Name, r#"<details data-node="1"><summary>Words &amp; &lt;b&gt;</summary></details>"#),
    (
        Role::Check,
        Property::Name,
        r#"<input data-node="1" type="checkbox" id="skein-ui-label-1"><label for="skein-ui-label-1">Words &amp; &lt;b&gt;</label>"#,
    ),
    (Role::Image, Property::Name, r#"<span data-node="1">Words &amp; &lt;b&gt;</span>"#),
    (Role::Region, Property::Style, r#"<section data-node="1" class="test-mark"></section>"#),
    (Role::Region, Property::Region, r#"<section data-node="1" data-region="test-region"></section>"#),
    (
        Role::Button,
        Property::Shortcut(Modifier::Alt),
        r#"<button data-node="1" type="button" aria-keyshortcuts="Alt+K"></button>"#,
    ),
    (
        Role::Button,
        Property::Shortcut(Modifier::Plain),
        r#"<button data-node="1" type="button" aria-keyshortcuts="K"></button>"#,
    ),
    (Role::TextField, Property::Value, r#"<input data-node="1" type="text" value="&lt;value&gt;">"#),
    (Role::TextArea, Property::Value, r#"<textarea data-node="1">&lt;value&gt;</textarea>"#),
    (Role::Image, Property::Picture, r#"<img data-node="1" alt="" src="/bundle/digest/pictures/test/picture.png">"#),
    (
        Role::Link,
        Property::External,
        r#"<a data-node="1" href="https://example.com/" rel="noopener noreferrer" target="_blank"></a>"#,
    ),
    (Role::Text, Property::Run(Run::Plain), r#"<span data-node="1">&lt;run&gt;</span>"#),
    (Role::Text, Property::Run(Run::Emphasis), r#"<span data-node="1"><em>&lt;run&gt;</em></span>"#),
    (Role::Text, Property::Run(Run::Strong), r#"<span data-node="1"><strong>&lt;run&gt;</strong></span>"#),
    (Role::Text, Property::Run(Run::Code), r#"<span data-node="1"><code>&lt;run&gt;</code></span>"#),
    (Role::Text, Property::Run(LINK), r#"<span data-node="1"><a href="">&lt;run&gt;</a></span>"#),
    (
        Role::Button,
        Property::NamedKey(Shortcut::ESCAPE),
        r#"<button data-node="1" type="button" aria-keyshortcuts="Escape"></button>"#,
    ),
    (
        Role::Button,
        Property::NamedKey(Shortcut::LEFT),
        r#"<button data-node="1" type="button" aria-keyshortcuts="ArrowLeft"></button>"#,
    ),
    (
        Role::Button,
        Property::NamedKey(Shortcut::RIGHT),
        r#"<button data-node="1" type="button" aria-keyshortcuts="ArrowRight"></button>"#,
    ),
    (
        Role::Button,
        Property::Primary(Primary::Control),
        r#"<button data-node="1" type="button" aria-keyshortcuts="Control+K"></button>"#,
    ),
    (
        Role::Button,
        Property::Primary(Primary::Meta),
        r#"<button data-node="1" type="button" aria-keyshortcuts="Meta+K"></button>"#,
    ),
    (
        Role::Disclosure,
        Property::State(State::FoldsAway),
        r#"<details data-node="1" data-folds-away=""><summary></summary></details>"#,
    ),
    (Role::Form, Property::State(State::FoldsAway), r#"<form data-node="1" data-folds-away=""></form>"#),
    (
        Role::Dialog,
        Property::State(State::FoldsAway),
        r#"<dialog data-node="1" tabindex="-1" closedby="any"></dialog>"#,
    ),
    (
        Role::Button,
        Property::State(State::ToLogEnd),
        r#"<button data-node="1" type="button" data-to-log-end=""></button>"#,
    ),
    (
        Role::Item,
        Property::State(State::Completed),
        r#"<li data-node="1"><span id="skein-ui-state-1"> completed</span></li>"#,
    ),
    (
        Role::Item,
        Property::CompletedDescription,
        r#"<li data-node="1" aria-describedby="skein-ui-description-1"><span id="skein-ui-state-1"> completed</span><span id="skein-ui-description-1">Help &amp; &lt;b&gt;</span></li>"#,
    ),
    (
        Role::TextField,
        Property::Placeholder,
        r#"<label for="skein-ui-label-1">Words &amp; &lt;b&gt;</label><input data-node="1" type="text" placeholder="Hint &amp; &lt;b&gt;" id="skein-ui-label-1">"#,
    ),
    (
        Role::TextArea,
        Property::Placeholder,
        r#"<textarea data-node="1" aria-label="Words &amp; &lt;b&gt;" placeholder="Hint &amp; &lt;b&gt;"></textarea>"#,
    ),
    (
        Role::Heading { level: 1 },
        Property::Hint,
        r#"<h1 data-node="1" aria-label="Words &amp; &lt;b&gt;" title="Hint &amp; &lt;b&gt;"></h1>"#,
    ),
    (
        Role::Button,
        Property::Hint,
        r#"<button data-node="1" type="button" title="Hint &amp; &lt;b&gt;">Words &amp; &lt;b&gt;</button>"#,
    ),
];

fn property(made: &mut Made, property: Property) {
    match property {
        Property::State(state) => {
            made.attribute.states.push(state).expect("fixture state capacity");
        }
        Property::Options => {
            made.attribute.states.push(State::Options).expect("fixture state capacity");
        }
        Property::CompletedDescription => {
            made.attribute.states.push(State::Completed).expect("fixture state capacity");
            made.attribute.description = Some(b"Help & <b>".as_slice().into());
        }
        Property::Placeholder => {
            made.attribute.name = Some(b"Words & <b>".as_slice().into());
            made.attribute.placeholder = Some(b"Hint & <b>".as_slice().into());
        }
        Property::Hint => {
            made.attribute.name = Some(b"Words & <b>".as_slice().into());
            made.attribute.hint = Some(b"Hint & <b>".as_slice().into());
        }
        Property::Fraction(fraction) => {
            made.attribute.fraction = fraction;
            made.text = vec![TextRun { run: Run::Plain, text: b"Words & <b>".as_slice().into() }].into_boxed_slice();
        }
        Property::Sort(sort) => made.attribute.sort = Some(sort),
        Property::Order => made.attribute.ordered = Some(4),
        Property::Count => made.attribute.count = Some(20),
        Property::Position => made.attribute.position = Some(7),
        Property::Spans(spans) => made.attribute.spans = Some(spans),
        Property::Description => made.attribute.description = Some(b"Help & <b>".to_vec().into_boxed_slice()),
        Property::Entry(kind) => made.attribute.entry = Some(kind),
        Property::Focus => made.attribute.focus = Some(1),
        Property::Address => {
            made.attribute.source = Some(skein_ui::Source::Address(b"/a.png".to_vec().into_boxed_slice()));
        }
        Property::Name => made.attribute.name = Some(b"Words & <b>".to_vec().into_boxed_slice()),
        Property::Style => {
            made.attribute.styles.push(Style { owner: OWNER, token: 0 }).expect("fixture style capacity");
        }
        Property::Region => made.attribute.region = Some(Region { owner: OWNER, number: 0 }),
        Property::Shortcut(modifier) => made.attribute.shortcut = Some(Shortcut { key: b'k', modifier }),
        Property::Primary(_) => made.attribute.shortcut = Some(Shortcut { key: b'k', modifier: Modifier::Primary }),
        Property::NamedKey(shortcut) => made.attribute.shortcut = Some(shortcut),
        Property::Value => made.value = Some(Value { text: b"<value>".to_vec().into_boxed_slice(), written: 1 }),
        Property::Picture => {
            made.attribute.source = Some(skein_ui::Source::Picture(Picture { owner: OWNER, number: 0 }));
        }
        Property::External => made.attribute.external = Some(b"https://example.com/".to_vec().into_boxed_slice()),
        Property::Run(run) => {
            made.text = vec![TextRun { run, text: b"<run>".to_vec().into_boxed_slice() }].into_boxed_slice();
        }
    }
}

fn property_element(made: &Made, look: &crate::Look<'_>, primary: Primary, case: Property) -> Element {
    let mut element = mapping::element(made, look, b"/bundle/digest/", primary, &Words::ENGLISH);
    if let Property::Options = case {
        for id in [skein_ui::NodeId(2), skein_ui::NodeId(3)] {
            let mut item = fixtures::made(Role::MenuItem);
            item.id = id;
            let mut option = mapping::element(&item, look, b"/bundle/digest/", primary, &Words::ENGLISH);
            mapping::option_element(&mut option, id);
            element.append(option);
        }
    }
    element
}

#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "over a dozen other properties all keep the fixture's Control primary modifier"
)]
fn each_state_and_property_maps_to_its_attribute() {
    let fixture = fixtures::made(Role::Text);
    let look = fixtures::look();
    for (role, case, expected) in PROPERTIES {
        let mut made = fixture.clone();
        made.attribute.role = *role;
        property(&mut made, *case);
        let primary = match case {
            Property::Primary(primary) => *primary,
            _ => Primary::Control,
        };
        assert_eq!(dom::print(&property_element(&made, &look, primary, *case)), *expected, "{role:?}: {case:?}");
    }
}

#[test]
fn a_progress_value_can_be_exposed_without_body_text() {
    let mut builder = Builder::new(&fixtures::LIMITS);
    builder.open(Role::Progress);
    builder.name(b"Empty");
    builder.run(Run::ValueText, b"No work yet");
    builder.close();
    let tree = builder.finish();
    let mut made = Made::of(tree.get(0).expect("the progress bar"));
    made.id = NodeId(1);
    let element = mapping::element(&made, &fixtures::look(), b"/", Primary::Control, &Words::ENGLISH);
    assert_eq!(
        dom::print(&element),
        r#"<div data-node="1" role="progressbar" aria-label="Empty" aria-valuetext="No work yet"></div>"#,
    );
}

fn bound_button(builder: &mut Builder, state: Option<State>) {
    builder.open(Role::Button);
    builder.name(b"Details");
    builder.bind(fixtures::binding(1));
    if let Some(state) = state {
        builder.state(state);
    }
    builder.close();
}

#[test]
fn a_bound_button_maps_only_its_explicit_disclosure_state() {
    let look = fixtures::look();
    for (state, expected) in [
        (Some(State::Collapsed), r#"<button data-node="1" type="button" aria-expanded="false">Details</button>"#),
        (Some(State::Expanded), r#"<button data-node="1" type="button" aria-expanded="true">Details</button>"#),
        (None, r#"<button data-node="1" type="button">Details</button>"#),
    ] {
        let mut builder = Builder::new(&fixtures::LIMITS);
        bound_button(&mut builder, state);
        let tree = builder.finish();
        let mut made = Made::of(tree.get(0).expect("bound button"));
        made.id = NodeId(1);
        assert_eq!(dom::print(&mapping::element(&made, &look, b"/", Primary::Control, &Words::ENGLISH)), expected);
    }
}

#[test]
fn changing_a_bound_buttons_disclosure_state_patches_its_attribute() {
    const BUTTON: NodeId = NodeId(1); // The only node in the tree.
    let limits = &fixtures::LIMITS;
    let mut view = View::new(limits);
    let mut page = Page::new(fixtures::look(), limits, b"/", Primary::Control);
    let mut shown = 0;
    page.apply(&fixtures::patches(&mut view, shown, |b| bound_button(b, None)), &mut Vec::new());
    for (state, expanded) in [
        (Some(State::Collapsed), Some("false")),
        (Some(State::Expanded), Some("true")),
        (None, None),
        (Some(State::Expanded), Some("true")),
        (Some(State::Collapsed), Some("false")),
        (None, None),
    ] {
        shown += 1;
        let patches = fixtures::patches(&mut view, shown, |b| bound_button(b, state));
        let mut ops = Vec::new();
        page.apply(&patches, &mut ops);
        assert!(
            matches!(ops.as_slice(), [Op::Attributes { node: BUTTON, element, own_content_changed: false }]
                if element.attribute("aria-expanded") == expanded),
            "expected only aria-expanded={expanded:?} on the same button, got {ops:?}"
        );
    }
}

#[test]
fn every_node_maps_as_the_golden_page() {
    let mut limits = fixtures::LIMITS;
    limits.nodes = 128;
    let mut builder = skein_ui::Builder::new(&limits);
    builder.open(Role::Page);
    for (role, _, _) in ROLES.iter().skip(1) {
        builder.open(*role);
        builder.close();
    }
    builder.close();
    let tree = builder.finish();
    let look = fixtures::look();
    let mut page = Element::new("div");
    for node in tree.nodes().iter().skip(1) {
        let mut made = Made::of(node);
        made.id = skein_ui::NodeId(1);
        page.append(mapping::element(&made, &look, b"/bundle/digest/", Primary::Control, &Words::ENGLISH));
    }
    let mut fixture = fixtures::made(Role::Text);
    for (role, case, _) in PROPERTIES {
        if let Property::Primary(Primary::Meta) = case {
            continue;
        }
        fixture.attribute.role = *role;
        let mut made = fixture.clone();
        property(&mut made, *case);
        page.append(property_element(&made, &look, Primary::Control, *case));
    }
    assert_eq!(dom::print(&page), include_str!("golden/mapping.html").trim_end());
}

#[test]
fn an_override_keeps_the_nodes_role_and_name() {
    let mut made = fixtures::made(Role::Region);
    made.attribute.name = Some(b"Groceries".as_slice().into());
    made.attribute.styles.push(Style { owner: OWNER, token: 0 }).expect("fixture style fits");
    let look = crate::Look {
        elements: &[(OWNER, Role::Region, Style { owner: OWNER, token: 0 }, "article")],
        ..fixtures::look()
    };
    let element = mapping::element(&made, &look, b"/", Primary::Control, &Words::ENGLISH);
    assert_eq!(
        dom::print(&element),
        r#"<article data-node="1" role="region" aria-label="Groceries" class="test-mark"></article>"#
    );
}

#[test]
fn named_fields_use_a_visible_label_and_text_areas_keep_their_aria_label() {
    for (role, expected) in [
        (
            Role::TextField,
            r#"<label for="skein-ui-label-1">Words &amp; &lt;b&gt;</label><input data-node="1" type="text" id="skein-ui-label-1">"#,
        ),
        (Role::TextArea, r#"<textarea data-node="1" aria-label="Words &amp; &lt;b&gt;"></textarea>"#),
    ] {
        let mut made = fixtures::made(role);
        property(&mut made, Property::Name);
        assert_eq!(
            dom::print(&mapping::element(&made, &fixtures::look(), b"/", Primary::Control, &Words::ENGLISH)),
            expected
        );
    }
}

#[test]
fn a_disclosures_description_follows_its_name_in_the_summary() {
    let mut made = fixtures::made(Role::Disclosure);
    made.attribute.name = Some(b"3 tool calls".as_slice().into());
    made.attribute.description = Some("read · grep · edit".as_bytes().into());
    assert_eq!(
        dom::print(&mapping::element(&made, &fixtures::look(), b"/", Primary::Control, &Words::ENGLISH)),
        r#"<details data-node="1"><summary>3 tool calls<span id="skein-ui-description-1"> read · grep · edit</span></summary></details>"#
    );
}

#[test]
fn only_opted_in_disclosures_wrap_their_summary_names() {
    let opted_in = fixtures::wrapped_disclosure_look();
    let other_owner = Style { owner: skein_ui::Owner { number: 2 }, ..fixtures::MARK };
    for (role, style, look, name, expected) in [
        (
            Role::Disclosure,
            Some(fixtures::MARK),
            opted_in,
            Some(b"Read <file>".as_slice()),
            r#"<details data-node="1" class="test-mark"><summary title="Show &amp; tell"><span id="skein-ui-disclosure-name-1">Read &lt;file&gt;</span><span id="skein-ui-description-1"> 2 s</span></summary></details>"#,
        ),
        (
            Role::Disclosure,
            Some(fixtures::MARK),
            opted_in,
            None,
            r#"<details data-node="1" class="test-mark"><summary title="Show &amp; tell"><span id="skein-ui-description-1"> 2 s</span></summary></details>"#,
        ),
        (
            Role::Disclosure,
            None,
            opted_in,
            Some(b"Read <file>".as_slice()),
            r#"<details data-node="1" title="Show &amp; tell"><summary>Read &lt;file&gt;<span id="skein-ui-description-1"> 2 s</span></summary></details>"#,
        ),
        (
            Role::Disclosure,
            Some(other_owner),
            opted_in,
            Some(b"Read <file>".as_slice()),
            r#"<details data-node="1" title="Show &amp; tell"><summary>Read &lt;file&gt;<span id="skein-ui-description-1"> 2 s</span></summary></details>"#,
        ),
        (
            Role::Disclosure,
            Some(fixtures::MARK),
            fixtures::look(),
            Some(b"Read <file>".as_slice()),
            r#"<details data-node="1" title="Show &amp; tell" class="test-mark"><summary>Read &lt;file&gt;<span id="skein-ui-description-1"> 2 s</span></summary></details>"#,
        ),
        (
            Role::Region,
            Some(fixtures::MARK),
            opted_in,
            Some(b"Read <file>".as_slice()),
            r#"<section data-node="1" aria-label="Read &lt;file&gt;" title="Show &amp; tell" class="test-mark" aria-describedby="skein-ui-description-1"></section><span id="skein-ui-description-1">2 s</span>"#,
        ),
    ] {
        let mut made = fixtures::made(role);
        if let Some(style) = style {
            made.attribute.styles.push(style).expect("fixture style fits");
        }
        made.attribute.name = name.map(Into::into);
        made.attribute.description = Some(b"2 s".as_slice().into());
        made.attribute.hint = Some(b"Show & tell".as_slice().into());
        assert_eq!(dom::print(&mapping::element(&made, &look, b"/", Primary::Control, &Words::ENGLISH)), expected);
    }
}

#[test]
fn a_menu_button_has_its_own_words_and_name() {
    let mut made = fixtures::made(Role::Menu);
    made.attribute.name = Some(b"Stock ways".as_slice().into());
    made.attribute.button = Some(skein_ui::MenuButton {
        words: b"You approve".as_slice().into(),
        name: b"Way shown: You approve".as_slice().into(),
    });
    assert_eq!(
        dom::print(&mapping::element(&made, &fixtures::look(), b"/", Primary::Control, &Words::ENGLISH)),
        include_str!("golden/menu-button-closed.html").trim_end()
    );
}

#[test]
fn a_menu_item_shows_its_description_in_a_span_of_its_own() {
    let mut made = fixtures::made(Role::MenuItem);
    made.attribute.name = Some(b"Chat & <b>".as_slice().into());
    made.attribute.description = Some(b"Ask & <b>".as_slice().into());
    assert_eq!(
        dom::print(&mapping::element(&made, &fixtures::look(), b"/", Primary::Control, &Words::ENGLISH)),
        concat!(
            "<div data-node=\"1\" role=\"menuitem\" aria-label=\"Chat &amp; &lt;b&gt;\" ",
            "aria-describedby=\"skein-ui-description-1\"><span>Chat &amp; &lt;b&gt;</span>",
            "<span id=\"skein-ui-description-1\">Ask &amp; &lt;b&gt;</span></div>"
        )
    );
}

#[test]
fn a_primary_backslash_names_the_platform_modifier() {
    let mut made = fixtures::made(Role::Button);
    made.attribute.shortcut = Some(Shortcut { key: b'\\', modifier: Modifier::Primary });
    for (primary, expected) in [
        (Primary::Control, r#"<button data-node="1" type="button" aria-keyshortcuts="Control+\"></button>"#),
        (Primary::Meta, r#"<button data-node="1" type="button" aria-keyshortcuts="Meta+\"></button>"#),
    ] {
        assert_eq!(dom::print(&mapping::element(&made, &fixtures::look(), b"/", primary, &Words::ENGLISH)), expected);
    }
}

#[test]
fn a_meter_maps_its_range_and_words_on_default_and_override_tags() {
    let mut made = fixtures::made(Role::Progress);
    made.attribute.role = Role::Meter;
    made.attribute.name = Some(b"Week".as_slice().into());
    made.attribute.fraction = Some(Fraction { done: 2900, total: 10000 });
    made.text = vec![TextRun { run: Run::Plain, text: b"29% used".as_slice().into() }].into();
    let element = mapping::element(&made, &fixtures::look(), b"/", Primary::Control, &Words::ENGLISH);
    assert_eq!(dom::print(&element), include_str!("golden/meter.html").trim_end());
    assert_eq!(mapping::accessible(Role::Meter), &[b"meter".as_slice()]);
    made.attribute.styles.push(Style { owner: OWNER, token: 0 }).expect("fixture style fits");
    let look =
        crate::Look { elements: &[(OWNER, Role::Meter, Style { owner: OWNER, token: 0 }, "span")], ..fixtures::look() };
    let element = mapping::element(&made, &look, b"/", Primary::Control, &Words::ENGLISH);
    assert_eq!(element.tag, "span");
    assert_eq!(element.attribute("role"), Some("meter"));
    assert_eq!(element.attribute("aria-valuetext"), Some("29% used"));
}

#[test]
fn only_empty_text_markers_opt_into_aria_hidden() {
    let look = crate::Look { decorative_text: &[fixtures::MARK], ..fixtures::look() };
    for (mark, run, expected) in [
        (true, false, r#"<span data-node="1" aria-hidden="true" class="test-mark"></span>"#),
        (true, true, r#"<span data-node="1" class="test-mark">&lt;run&gt;</span>"#),
        (false, false, r#"<span data-node="1"></span>"#),
    ] {
        let mut made = fixtures::made(Role::Text);
        if mark {
            property(&mut made, Property::Style);
        }
        if run {
            property(&mut made, Property::Run(Run::Plain));
        }
        let element = mapping::element(&made, &look, b"/", Primary::Control, &Words::ENGLISH);
        assert_eq!(dom::print(&element), expected);
    }
}
