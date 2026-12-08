//! How work runs' parts in both shells (temper/docs/design/client/pages/settings-workflow.md, 1).
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "ordinary tests inspect semantic drawings and terminal lines"
)]
use super::fixtures as f;
use crate::look;
use skein_lib::List;
use skein_ui::{Node, Role, Style, Tree};
use temper_client_domain as d;

pub(crate) fn subtree<'a>(tree: &'a Tree, node: &Node) -> &'a [Node] {
    let at = tree.nodes().iter().position(|n| core::ptr::eq(n, node)).unwrap();
    &tree.nodes()[at..at.checked_add(usize::try_from(node.size).unwrap()).unwrap()]
}
pub(crate) fn styled(tree: &Tree, style: Style) -> &[Node] {
    subtree(tree, tree.nodes().iter().find(|n| n.styles.as_slice().contains(&style)).unwrap())
}
pub(crate) fn children(nodes: &[Node]) -> Vec<&Node> {
    let mut at = 1;
    let mut result = Vec::new();
    while at < nodes.len() {
        let node = &nodes[at];
        result.push(node);
        at = at.checked_add(usize::try_from(node.size).unwrap()).unwrap();
    }
    result
}
pub(crate) fn named<'a>(nodes: &'a [Node], role: Role, name: &[u8]) -> &'a Node {
    nodes
        .iter()
        .find(|n| n.role == role && n.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("missing {role:?}: {}", String::from_utf8_lossy(name)))
}

#[test]
fn budgets_draw_the_period_in_reader_time_and_standing_roles() {
    use d::pages::how::{self, Facts, Period, Read, Standing};
    // Tuesday 1970-01-06 10:00 at UTC+12, still Monday in UTC.
    let next = skein_lib::Wall::from_nanos(424_800_000_000_000);
    for (period, expected) in [
        (Some(Period { week: true, next: Some(next) }), Some("a week · renews Tuesday")),
        (Some(Period { week: false, next: Some(next) }), Some("each period · renews Tuesday")),
        (Some(Period { week: false, next: None }), Some("each period")),
        (None, None),
    ] {
        let mut words = f::words();
        words.zone_minutes = 720_i32;
        let facts = Facts {
            standing_too_large: None,
            rules: List::with_capacity(0),
            period,
            standing: Box::new([
                Standing { number: 2, title: b"Owns tests".as_slice().into(), left: 28, budget: 40 },
                Standing { number: 9, title: b"Owns docs".as_slice().into(), left: 5, budget: 12 },
            ]),
            home_repository: false,
            read: Read::Reading,
            roles: false,
            classes: false,
            several: false,
        };
        let mut builder = skein_ui::Builder::new(&f::tree_limits());
        crate::pages::how::draw_budgets(&mut builder, &words, &how::parts(&facts));
        let tree = builder.finish();
        let nodes = tree.nodes();
        named(nodes, Role::Heading { level: 2 }, b"Budgets");
        if let Some(expected) = expected {
            named(nodes, Role::Text, expected.as_bytes());
        } else {
            assert_eq!(children(styled(&tree, look::SETTINGS_SECTION_HEAD)).len(), 1);
        }
        let rows: Vec<_> = nodes.iter().filter(|n| n.styles.as_slice().contains(&look::HOW_ROW)).collect();
        assert_eq!(rows.len(), 2);
        for (row, title, small, figure) in [
            (rows[0], b"Owns tests".as_slice(), "a standing role · 28 left", b"40".as_slice()),
            (rows[1], b"Owns docs".as_slice(), "a standing role · 5 left", b"12".as_slice()),
        ] {
            let row = subtree(&tree, row);
            named(row, Role::Text, title);
            named(row, Role::Text, small.as_bytes());
            named(row, Role::Text, figure);
        }
        let empty = Facts { standing: Box::default(), ..facts };
        let mut builder = skein_ui::Builder::new(&f::tree_limits());
        crate::pages::how::draw_budgets(&mut builder, &words, &how::parts(&empty));
        assert_eq!((builder.finish().nodes()).len(), 0);
    }
}

#[test]
fn budget_rows_cut_the_standing_tasks_title_in_both_shells() {
    use d::pages::how::{self, Facts, Read, Standing};
    for (title, cut) in f::row_titles() {
        let facts = Facts {
            standing_too_large: None,
            rules: List::uncapped(),
            period: None,
            standing: Box::new([Standing { number: 2, title: title.into(), left: 28, budget: 40 }]),
            home_repository: false,
            read: Read::Reading,
            roles: false,
            classes: false,
            several: false,
        };
        for words in [f::browser_words(), f::words()] {
            let mut b = skein_ui::Builder::new(&f::tree_limits());
            crate::pages::how::draw_budgets(&mut b, &words, &how::parts(&facts));
            let tree = b.finish();
            named(tree.nodes(), Role::Text, cut);
            assert!(skein_lib::bytes::find(&f::text(&tree), cut).is_some());
        }
    }
}

#[test]
fn how_hides_only_the_money_line_from_what_reaches_you() {
    use jig_client::contract::Budgets;
    use temper_client_view_kit as kit;
    let (mut root, watch, ..) = kit::root_at_with_classes(
        d::Address::Settings { project: f::PROJECT },
        &f::limits(),
        b"Shop",
        None,
        None,
        None,
        Some(&[]),
        true,
        Some(&temper_protocol_reaches::Classes::stock()),
    );
    for (budgets, visible) in [(Budgets::On, true), (Budgets::Off, false)] {
        let mut me = kit::fixture_me(b"Shop");
        me.budgets = budgets;
        kit::deliver_me(&mut root, watch, me);
        // The classes are read, but the browser doesn't show their columns.
        let browser = super::too_large::shown(&root, &f::browser_words());
        named(browser.nodes(), Role::Heading { level: 2 }, b"What reaches you");
        assert!(!browser.nodes().iter().any(|n| n.styles.as_slice().contains(&look::HOW_REACHES)));
        assert!(
            !browser
                .nodes()
                .iter()
                .any(|n| n.name.as_deref() == Some(b"Written in .temper/ways.toml; a change there changes it."))
        );

        let terminal = super::too_large::shown(&root, &f::words());
        let wait = named(terminal.nodes(), Role::Group, b"Always waits for you");
        let items: Vec<_> = subtree(&terminal, wait)
            .iter()
            .filter(|n| n.role == Role::Item)
            .map(|n| n.name.as_deref().expect("wait item names its subject"))
            .collect();
        let always = [
            b"money past a budget".as_slice(),
            "what can’t be undone: rewriting history, a force-push, deleting unlanded work".as_bytes(),
            b"changes to this page",
            "anything an agent can’t place".as_bytes(),
        ];
        assert_eq!(items, if visible { &always[..] } else { &always[1..] });
    }
}

#[test]
fn repositories_refusal_replaces_only_the_forge_repositories() {
    use f::connect_forge as forge;
    use temper_client_protocol_wire::{self as wire, v1 as w};

    let rows = forge::first_rows(forge::connected(), forge::made());
    let (mut root, watch) =
        temper_client_view_kit::forge_root_watch(d::Address::Repositories { project: f::PROJECT }, rows.clone());
    let draw = |root: &d::Domain| {
        let limits = f::tree_limits();
        let mut b = skein_ui::Builder::new(&limits);
        crate::pages::settings::repositories(
            &mut b,
            root,
            &f::browser_words(),
            &mut crate::bindings::Bindings::new(limits.bindings),
            f::PROJECT,
            &crate::forge_sign_in::Forges::new(),
            &mut crate::forge::bindings::Bindings::new(200, 8, temper_client_view_kit::FORGE, limits.text_per_node),
        );
        b.finish()
    };
    let before = draw(&root);
    let loaded =
        before.nodes().iter().find(|node| node.role == Role::Heading { level: 2 }).unwrap().name.as_deref().unwrap();
    assert_ne!(loaded, b"Repositories");
    f::root_event(
        &mut root,
        d::Event::Client { event: jig_client::Event::Up { up: temper_client_view_kit::oversized_family(watch, 16) } },
    );
    let tree = draw(&root);
    named(tree.nodes(), Role::Heading { level: 2 }, b"Repositories");
    named(tree.nodes(), Role::Status, b"This couldn't be shown: it's too large to read.");
    let details = named(tree.nodes(), Role::Disclosure, b"Details");
    assert_eq!(&*f::nodes_text(subtree(&tree, details)), b"Repositories: Owned.record passes its bound of 16.");
    for node in before.nodes() {
        if node.role == Role::Link && node.name.as_deref().is_some_and(|s| s.starts_with(b"Add")) {
            named(tree.nodes(), Role::Link, node.name.as_deref().unwrap());
        }
    }
    let bytes =
        wire::forges(&w::Forges { playground_revision: 0, forges: rows, full: List::with_capacity(0), linked: false });
    let up = jig_client::Up::FamilyDelivered {
        watch,
        record: jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
        digest: [2; 32],
    };
    f::root_event(&mut root, d::Event::Client { event: jig_client::Event::Up { up } });
    let healed = draw(&root);
    named(healed.nodes(), Role::Heading { level: 2 }, loaded);
    assert!(f::find(&healed, Role::Disclosure, b"Details").is_none());
}
