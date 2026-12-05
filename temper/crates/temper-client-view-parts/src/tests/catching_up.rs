//! A forge's progress stays visible in its collapsed row (client/forge/deployment.md).
use super::fixtures as f;
use temper_client_protocol_wire::v1 as w;

#[test]
fn a_forges_row_shows_catching_up_counts_and_clears_them() {
    let zero =
        w::CatchingUp { fresh: 0, gathers: 0, ci: 0, goal_files: 0, lost_writers: 0, goal_branches: 0, uncertain: 0 };
    for (state, expected) in [
        (
            Some(w::CatchingUp { fresh: 3, uncertain: 2, ..zero.clone() }),
            Some("Catching up: 3 fresh reads, 2 uncertain writes"),
        ),
        (Some(w::CatchingUp { goal_branches: 1, ..zero.clone() }), Some("Catching up: 1 goal-branch read")),
        (
            Some(w::CatchingUp {
                fresh: 1,
                gathers: 1,
                ci: 1,
                goal_files: 1,
                lost_writers: 1,
                goal_branches: 1,
                uncertain: 1,
            }),
            Some(
                "Catching up: 1 fresh read, 1 landing read, 1 CI read, 1 goal-file read, 1 lost-writer read, 1 goal-branch read, 1 uncertain write",
            ),
        ),
        (
            Some(w::CatchingUp {
                fresh: 2,
                gathers: 2,
                ci: 2,
                goal_files: 2,
                lost_writers: 2,
                goal_branches: 2,
                uncertain: 2,
            }),
            Some(
                "Catching up: 2 fresh reads, 2 landing reads, 2 CI reads, 2 goal-file reads, 2 lost-writer reads, 2 goal-branch reads, 2 uncertain writes",
            ),
        ),
        (Some(zero), Some("Catching up")),
        (None, None),
    ] {
        let mut rows = f::connect_forge::rows(f::connect_forge::connected(), w::Offer::Offered);
        rows.get_mut(1).unwrap().catching_up = state;
        let root = f::forge_root(temper_client_domain::Address::Forges, rows);
        let mut b = skein_ui::Builder::new(&f::tree_limits());
        crate::forge::forges::main(
            &mut b,
            &root,
            &f::words(),
            &mut crate::bindings::Bindings::new(f::tree_limits().bindings),
            &mut crate::forge::bindings::Bindings::new(200, 8, f::FORGE, f::tree_limits().text_per_node),
            &crate::forge_sign_in::Forges::new(),
            None,
            &mut crate::words::Times::new(f::NOW),
        );
        let tree = b.finish();
        let mut line = None;
        for node in tree.nodes() {
            if let Some(description) = &node.description
                && let Some(start) = skein_lib::bytes::find(description, b"Catching up")
            {
                assert!(line.is_none(), "only the catching-up forge has a line");
                line = Some(description.get(start..).unwrap());
            }
        }
        let expected = match expected {
            Some(expected) => Some(expected.as_bytes()),
            None => None,
        };
        assert_eq!(line, expected);
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test selects rendered nodes and checks the held forge state")]
fn forges_refusal_replaces_rows_but_is_not_an_ended_delivery() {
    use jig_client::{Family, Up};
    use skein_lib::List;
    use skein_ui::Role;
    use temper_client_domain::{self as d, Address};
    use temper_client_protocol_wire as wire;

    let mut rows = f::connect_forge::rows(f::connect_forge::connected(), w::Offer::Offered);
    rows.get_mut(1).unwrap().catching_up = Some(w::CatchingUp {
        fresh: 1,
        gathers: 0,
        ci: 0,
        goal_files: 0,
        lost_writers: 0,
        goal_branches: 0,
        uncertain: 0,
    });
    let (mut root, watch) = f::forge_root_watch(Address::Forges, rows.clone());
    let draw = |root: &d::Domain| {
        let limits = f::tree_limits();
        let mut b = skein_ui::Builder::new(&limits);
        crate::forge::forges::main(
            &mut b,
            root,
            &f::browser_words(),
            &mut crate::bindings::Bindings::new(limits.bindings),
            &mut crate::forge::bindings::Bindings::new(200, 8, f::FORGE, limits.text_per_node),
            &crate::forge_sign_in::Forges::new(),
            None,
            &mut crate::words::Times::new(f::NOW),
        );
        b.finish()
    };
    let caught = |tree: &skein_ui::Tree| {
        tree.nodes().iter().any(|node| {
            node.description.as_deref().is_some_and(|s| skein_lib::bytes::find(s, b"Catching up").is_some())
        })
    };
    let up = |root: &mut d::Domain, up| f::root_event(root, d::Event::Client { event: jig_client::Event::Up { up } });
    let notice = b"This couldn't be shown: it's too large to read.";
    assert!(caught(&draw(&root)));
    up(&mut root, f::oversized_family(watch, 65_536));
    let tree = draw(&root);
    assert!(!caught(&tree));
    assert!(f::find(&tree, Role::Heading { level: 1 }, b"Forges").is_some());
    assert!(f::find(&tree, Role::Status, notice).is_some());
    let ended = crate::cards::refusal_words(&f::browser_words(), &jig_client::contract::Refusal::NotOffered);
    assert!(skein_lib::bytes::find(&f::text(&tree), &ended).is_none());
    let details = tree
        .nodes()
        .iter()
        .position(|node| node.role == Role::Disclosure && node.name.as_deref() == Some(b"Details"))
        .unwrap();
    assert_eq!(
        &*f::node_text(&tree, details.checked_add(1).unwrap()),
        b"Your forges: Owned.record passes its bound of 65536."
    );
    let d::forge::forges::State::Rows(_) = root.forges() else { panic!("the held rows remain available") };

    let rows =
        wire::forges(&w::Forges { playground_revision: 0, forges: rows, full: List::with_capacity(0), linked: false });
    let delivery = |bytes, digest| Up::FamilyDelivered {
        watch,
        record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
        digest,
    };
    up(&mut root, delivery(rows, [2; 32]));
    let tree = draw(&root);
    assert!(caught(&tree));
    assert!(f::find(&tree, Role::Status, notice).is_none());

    up(&mut root, delivery(Box::new([]), [3; 32]));
    let d::forge::forges::State::Ended = root.forges() else { panic!("the local decoder still ends the watch") };
    let tree = draw(&root);
    assert!(skein_lib::bytes::find(&f::text(&tree), &ended).is_some());
    assert!(f::find(&tree, Role::Status, notice).is_none());
}
