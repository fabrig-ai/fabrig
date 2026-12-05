//! The Settings rail fallback is a native disclosure for each non-bar stop.
#![expect(clippy::disallowed_methods, clippy::disallowed_types, reason = "tree assertions use ordinary Rust")]

use crate::{common::ways, look};
use skein_lib::List;
use skein_ui::{Builder, Role};
use temper_client_protocol_wire::v1::{Actor, BranchPath, Card, Fact, Opens, PathStep, Stop};

#[test]
fn settings_rail_fallback_exposes_engine_card_words_without_project_acts() {
    let w = super::fixtures::browser_words();
    let mut b = Builder::new(&super::fixtures::tree_limits());
    let path = BranchPath {
        repository: None,
        branch: b"release/next".as_slice().into(),
        gathered: None,
        stops: List::from_boxed(Box::new([
            Stop {
                actor: Actor::Agent,
                step: PathStep::Repair,
                words: b"repair".as_slice().into(),
                needed: true,
                over: b"tests, review".as_slice().into(),
                opens: Opens::Turn,
                card: Card {
                    name: b"builder".as_slice().into(),
                    who: b"a model takes the repair".as_slice().into(),
                    line: Some(b"Repairs what the checks found.".as_slice().into()),
                    facts: List::from_boxed(Box::new([Fact {
                        label: b"Model".as_slice().into(),
                        value: b"Opus".as_slice().into(),
                    }])),
                },
            },
            Stop {
                actor: Actor::Bar,
                step: PathStep::Branch,
                words: b"release/next".as_slice().into(),
                needed: false,
                over: Box::default(),
                opens: Opens::Nothing,
                card: Card { name: Box::default(), who: Box::default(), facts: List::with_capacity(0), line: None },
            },
        ])),
    };
    ways::rail(&mut b, &path, &w);
    let tree = b.finish();
    let nodes = tree.nodes();
    assert!(nodes.iter().all(|node| node.binding.is_none()));
    let toggles: Vec<_> = nodes.iter().filter(|node| node.role == Role::Disclosure).collect();
    assert_eq!(toggles.len(), 1, "the final bar is not a disclosure");
    assert_eq!(toggles[0].name.as_deref(), Some(b"repair (tests, review, when needed)".as_slice()));
    for (role, words) in [
        (Role::Heading { level: 3 }, b"Repair".as_slice()),
        (Role::Paragraph, b"a model takes the repair"),
        (Role::Paragraph, b"Repairs what the checks found."),
        (Role::Term, b"Model"),
        (Role::Description, b"Opus"),
    ] {
        assert!(
            nodes.iter().any(|node| node.role == role && node.name.as_deref() == Some(words)),
            "{role:?} {words:?}"
        );
    }
    assert!(nodes.iter().any(|node| node.styles.as_slice().contains(&look::WAY_RAIL_KEY_MODEL)));
    for absent in [look::WAY_RAIL_KEY_PERSON, look::WAY_RAIL_KEY_CODE] {
        assert!(!nodes.iter().any(|node| node.styles.as_slice().contains(&absent)));
    }
}

#[test]
fn a_crowded_settings_rail_shows_the_stop_disclosures_and_key_without_a_drawing() {
    use {
        Actor::{Bar, Code, Person},
        PathStep::{Approve, Ask, Branch, Check, Merge, Verify},
    };
    let rows = [
        (Person, Ask, b"you talk".as_slice()),
        (Code, Check, b"CI"),
        (Person, Approve, b"a release-maintainer approves"),
        (Person, Approve, b"a security-maintainer approves"),
        (Person, Approve, b"a repository-maintainer approves"),
        (Person, Approve, b"an infrastructure-maintainer approves"),
        (Code, Merge, b"merge"),
        (Code, Verify, b"verify"),
        (Bar, Branch, b"main"),
    ];
    let path = BranchPath {
        repository: None,
        branch: b"main".as_slice().into(),
        gathered: None,
        stops: List::from_boxed(Box::new(rows.clone().map(|(actor, step, words)| Stop {
            actor,
            step,
            words: words.into(),
            needed: false,
            over: Box::default(),
            opens: Opens::Nothing,
            card: Card {
                name: Box::default(),
                who: Box::default(),
                line: Some(words.into()),
                facts: List::with_capacity(0),
            },
        }))),
    };
    let w = super::fixtures::browser_words();
    let mut b = Builder::new(&super::fixtures::tree_limits());
    ways::rail(&mut b, &path, &w);
    let tree = b.finish();
    let nodes = tree.nodes();
    assert!(nodes.iter().all(|node| node.drawing.is_none()));
    let figure = nodes.iter().position(|node| node.styles.as_slice().contains(&look::WAY_RAIL_FIGURE)).unwrap();
    assert_eq!(nodes[figure].role, Role::Figure);
    let key = figure + usize::try_from(nodes[figure].size).unwrap();
    assert!(nodes[key].styles.as_slice().contains(&look::WAY_RAIL_KEY));
    for mark in [look::WAY_RAIL_KEY_PERSON, look::WAY_RAIL_KEY_CODE] {
        assert!(nodes[key..].iter().any(|node| node.styles.as_slice().contains(&mark)));
    }
    let list = &nodes[figure + 1..key];
    assert_eq!(list[0].role, Role::List);
    assert!(list[0].styles.as_slice().contains(&look::WAY_RAIL_STOPS));
    let toggles: Vec<_> = (0..list.len()).filter(|&i| list[i].role == Role::Disclosure).collect();
    assert_eq!(toggles.len(), rows.len() - 1, "the final bar is not a disclosure");
    for (i, (_, _, words)) in toggles.into_iter().zip(rows) {
        assert_eq!(list[i].name.as_deref(), Some(words));
        let content = &list[i + 1..i + usize::try_from(list[i].size).unwrap()];
        assert!(content[0].styles.as_slice().contains(&look::WAY_RAIL_CARD));
        assert!(content.iter().any(|node| node.role == Role::Paragraph && node.name.as_deref() == Some(words)));
    }
}
