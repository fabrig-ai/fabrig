//! The docs fast lane's copies of the stock ways differ from them only as the entry documents.
use temper_protocol_ways::{Into, gallery, read_way, stock_ways};

const DOCS_FAST_LANE: &[u8] = b"docs-fast-lane";

fn gallery_file(entry: &[u8], path: &[u8]) -> &'static [u8] {
    gallery()
        .iter()
        .find(|row| row.name == entry)
        .expect("gallery entry")
        .files
        .iter()
        .find(|file| file.path == path)
        .expect("gallery file")
        .text
}

#[test]
fn the_fast_lanes_ways_omit_only_the_stocks_ci_into_base_and_changes_review_cap() {
    for name in [b"land".as_slice(), b"change", b"milestone"] {
        let stock = stock_ways().iter().find(|way| way.name == name).expect("stock way");
        let path = [b".temper/ways/", name, b".toml"].concat();
        let copy = read_way(name, gallery_file(DOCS_FAST_LANE, &path)).expect("gallery way");
        let mut expected = read_way(name, stock.text).expect("stock way");
        let mut base_landings = expected.tasks.iter_mut().filter(|recipe| recipe.into == Some(Into::Base)).peekable();
        assert!(base_landings.peek().is_some(), "the stock way has a landing into base");
        for recipe in base_landings {
            assert_eq!(recipe.landing.ci.take(), Some(true), "stock's landing into base sets CI");
        }
        let name = core::str::from_utf8(name).expect("stock way name");
        let omissions = if name == "change" {
            let review =
                expected.tasks.iter_mut().find(|recipe| recipe.name.as_ref() == b"review").expect("stock review");
            assert_eq!(review.max_verdicts.take(), Some(1), "stock Change caps its review at one verdict");
            "CI into base and max_verdicts on Change's review"
        } else {
            "CI into base"
        };
        assert_eq!(copy, expected, "{name} omits only {omissions}");
    }
}
