use super::*;
use crate::way_pages::copy::tests::charter_bases;

const CHAT: u64 = 52;
const WAY: &[u8] = b"second-opinion";
const WAY_PATH: &[u8] = b".temper/ways/second-opinion.toml";
const EXPERT_PATH: &[u8] = b".temper/charters/data-safety-reviewer.md";
const IMPLEMENTER_PATH: &[u8] = b".temper/charters/implementer.md";
const REVIEWER_PATH: &[u8] = b".temper/charters/reviewer.md";
const INVALID_WORDS: &[u8] = &[0xff];

fn answer(name: &[u8], tree: &Reading, bases: &[CharterBase]) -> WaysAnswer {
    match stock(name) {
        Ok(stock) => stock.answer(tree, CHAT, name.into(), bases),
        Err(words) => WaysAnswer::Refused(words),
    }
}

fn taken(name: &[u8], tree: &Reading, bases: &[CharterBase]) -> TakenStock {
    let WaysAnswer::Take(stock) = answer(name, tree, bases) else { panic!("expected stock files") };
    *stock
}

#[test]
fn a_way_gives_the_cli_file_list_in_order() {
    let bases = charter_bases();
    let cli = way_copy(WAY).unwrap();
    let tree = Reading::from_files(&[]);
    let stock = taken(WAY, &tree, &bases);
    assert_eq!((stock.commit, stock.task, stock.name.as_ref(), stock.kind), (tree.head(), CHAT, WAY, StockKind::Way));
    let paths = [WAY_PATH, EXPERT_PATH, IMPLEMENTER_PATH, REVIEWER_PATH];
    let [way, expert, implementer, reviewer] = stock.files.as_ref() else { panic!("four files of second-opinion") };
    assert_eq!([way, expert, implementer, reviewer].map(|file| file.path.as_ref()), paths);
    let [cli_way, cli_expert] = cli.entry.files else { panic!("two gallery files") };
    for (file, gallery) in [(way, cli_way), (expert, cli_expert)] {
        assert_eq!((file.path.as_ref(), file.content.as_deref()), (gallery.path, Ok(gallery.text)));
    }
    let asked = super::stock(WAY).unwrap().charter_names(&tree, WAY);
    assert!(cli.charters.iter().eq(asked.iter()));
    for ((file, name), base) in [implementer, reviewer].into_iter().zip(&cli.charters).zip(&bases) {
        assert_eq!(name, &base.name);
        let expected = stock_charters::copy(&base.instructions, &base.parts).unwrap();
        assert_eq!(file.content.as_deref(), Ok(expected.as_ref()));
    }
}

#[test]
fn a_way_only_gives_paths_missing_from_the_copy() {
    let held = [
        (WAY_PATH, b"our way".as_slice()),
        (EXPERT_PATH, b"our expert"),
        (IMPLEMENTER_PATH, b"our implementer"),
        (REVIEWER_PATH, b"our reviewer"),
    ];
    let bases = charter_bases();
    for (files, expected) in [
        (held.get(..1).unwrap(), [EXPERT_PATH, IMPLEMENTER_PATH, REVIEWER_PATH].as_slice()),
        (held.as_slice(), [].as_slice()),
    ] {
        let tree = Reading::from_files(files);
        let taken = taken(WAY, &tree, &bases);
        assert_eq!(taken.files.len(), expected.len());
        for (file, &path) in taken.files.iter().zip(expected) {
            assert_eq!(file.path.as_ref(), path);
        }
    }
}

#[test]
fn a_named_charter_uses_the_last_copyable_base() {
    const CODER: &[u8] = b"coder";
    const WORDS: &[u8] = b"Write a small patch.\n";
    let [mut earlier, mut chosen] = charter_bases();
    earlier.name = CODER.into();
    chosen.name = CODER.into();
    chosen.instructions = WORDS.into();
    let invalid = CharterBase { name: CODER.into(), instructions: INVALID_WORDS.into(), parts: Box::default() };
    let tree = Reading::from_files(&[]);
    let stock = taken(CODER, &tree, &[earlier, chosen, invalid]);
    assert_eq!(stock.kind, StockKind::Charter);
    let [file] = stock.files.as_ref() else { panic!("one coder file") };
    assert_eq!((file.path.as_ref(), file.content.as_deref()), (b".temper/charters/coder.md".as_slice(), Ok(WORDS)));
}

#[test]
fn missing_and_unwritable_charters_leave_other_files_available() {
    let mut bases = charter_bases();
    bases[0].instructions = INVALID_WORDS.into();
    let tree = Reading::from_files(&[]);
    for (bases, words) in [
        (&bases[1..], b"the deployment has no charter implementer".as_slice()),
        (&bases[..], b"charter implementer's words can't be written as a file"),
    ] {
        let stock = taken(WAY, &tree, bases);
        let [way, expert, implementer, reviewer] = stock.files.as_ref() else { panic!("all way file paths") };
        assert!(way.content.is_ok() && expert.content.is_ok() && reviewer.content.is_ok());
        assert_eq!(implementer.path.as_ref(), IMPLEMENTER_PATH);
        assert_eq!(implementer.content, Err(words.into()));
    }
}

#[test]
fn names_that_are_neither_ways_nor_charters_are_refused() {
    let tree = Reading::from_files(&[]);
    let bases = charter_bases();
    for (name, words) in [
        (b"docs-fast-lane".as_slice(), b"read_ways: docs-fast-lane is a default of ways.toml, not a way; read_docs way-gallery shows its files".as_slice()),
        (b"fast", b"read_ways: the gallery has no way named fast, nor the deployment a charter; its ways: land, change, goal, milestone, owner-approved-milestone, second-opinion, hotfix, night-batch, careful-newcomer, one-landing-milestone"),
    ] {
        assert_eq!(answer(name, &tree, &bases), WaysAnswer::Refused(words.into()));
    }
}
