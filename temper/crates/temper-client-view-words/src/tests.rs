//! Tests staged for the words (temper/docs/design/client/view-crates.md, 4.3).
mod accounts;
mod cards;
mod connect_forge;
mod fixtures;
mod frame;
mod look;
mod paths;
mod rail;
pub(crate) mod times;
mod waits;
pub(crate) mod words;

#[test]
fn capacity_checks_follow_the_public_connector() {
    let mut words = fixtures::words();
    let connector = words.connector;
    let ordinary = words.ordinary_capacity();
    let classes = words.classes_capacity();
    let follows = words.follows_capacity();
    words.connector = u16::MAX;
    assert_eq!(words.ordinary_capacity(), None);
    assert_eq!(words.classes_capacity(), classes);
    assert_eq!(words.follows_capacity(), follows);
    assert_eq!(words.capacity(), None);
    assert!(crate::Limits::of(&fixtures::limits(), &words).is_none());
    words.connector = connector;
    assert_eq!(words.ordinary_capacity(), ordinary);
    assert_eq!(words.classes_capacity(), classes);
    assert_eq!(words.follows_capacity(), follows);
}

#[test]
fn the_stock_english_capacities_and_view_limits_agree_with_the_walk() {
    use crate::words::{Shell, Words};
    let mut domain = fixtures::limits();
    domain.client.domain.text = 512;
    for shell in [Shell::Terminal, Shell::Browser] {
        let words = Words::english(temper_client_protocol_wire::FORGE, domain.client.domain.text, shell).unwrap();
        let mut walked = words.clone();
        walked.walk_capacities();
        assert_eq!(words.ordinary_capacity(), walked.ordinary_capacity(), "{shell:?} ordinary");
        assert_eq!(words.classes_capacity(), walked.classes_capacity(), "{shell:?} classes");
        assert_eq!(words.follows_capacity(), walked.follows_capacity(), "{shell:?} follows");
        assert_eq!(crate::Limits::of(&domain, &words).unwrap(), crate::Limits::of(&domain, &walked).unwrap());
    }
}

#[test]
fn english_refuses_the_first_text_bound_that_overflows_a_form() {
    use crate::words::{Shell, Words};
    use skein_ui::phrases::Invalid;
    let connector = temper_client_protocol_wire::FORGE;
    for shell in [Shell::Terminal, Shell::Browser] {
        Words::english(connector, 536_870_890, shell).expect("the preceding bound fits");
        assert_eq!(Words::english(connector, 536_870_891, shell).err(), Some(Invalid::Overflow));
    }
}

#[test]
fn validity_accepts_stock_limits_and_refuses_invalid_edges() {
    // The structural axes shipped by the terminal and browser limit readers.
    const STOCK_TEXT: u32 = 512;
    const STOCK_LONG_TEXT: u32 = 131_072;
    const STOCK_DOCUMENT_BYTES: u64 = 16_777_216;
    const STOCK_ROWS: u32 = 16;
    const STOCK_READS: u32 = 32;
    const STOCK_DELEGATES: u32 = 80;
    const STOCK_PROJECTS: u32 = 9;
    let mut domain = fixtures::limits();
    let receiving = &mut domain.client.domain;
    receiving.text = STOCK_TEXT;
    receiving.long_text = STOCK_LONG_TEXT;
    receiving.turn_text = STOCK_LONG_TEXT;
    receiving.document_bytes = STOCK_DOCUMENT_BYTES;
    receiving.rows = STOCK_ROWS;
    receiving.reads = STOCK_READS;
    receiving.delegates = STOCK_DELEGATES;
    receiving.projects = STOCK_PROJECTS;
    let words =
        crate::words::Words::english(temper_client_protocol_wire::FORGE, STOCK_TEXT, crate::words::Shell::Terminal)
            .expect("stock vocabulary fits");
    let limits = crate::Limits::of(&domain, &words).expect("stock card capacity fits");
    assert!(crate::valid(&limits, &domain, &words));
    domain.client.domain.rows = u32::MAX; // Checked account/node row counts overflow.
    assert!(!crate::valid(&limits, &domain, &words));
    assert!(crate::Limits::of(&domain, &words).is_none());
}

#[test]
fn validity_accepts_large_ui_edges_and_refuses_overflowing_scene_capacity() {
    let domain = fixtures::limits();
    let words = fixtures::words();
    let mut limits = crate::Limits::of(&domain, &words).unwrap();
    limits.tree.nodes = 1 << 31_u32;
    limits.tree.drawing_bytes = 1 << 31_u32;
    assert!(crate::valid(&limits, &domain, &words));
    limits.tree.scene_marks = u32::MAX;
    limits.tree.styles_per_node = 2;
    assert!(!crate::valid(&limits, &domain, &words));
}
