use crate::routing::{tree_branch, tree_branch_with_prefix};

const BRANCH_BYTES: u32 = 128;

#[test]
fn a_tree_branch_follows_its_prefix_its_root_and_its_own_number() {
    for (prefix, root, marker, task, attempt, expected) in [
        (b"temper/".as_slice(), 7, b'g', 7, None, Some(b"temper/7/g7".as_slice())),
        (b"temper/", 3, b'g', 9, None, Some(b"temper/3/g9")),
        (b"team/temper-", 7, b'g', 7, None, Some(b"team/temper-7/g7")),
        (b"temper/", 3, b'r', 9, Some(2), Some(b"temper/3/r9-2")),
        (b"/temper/", 3, b'g', 9, None, None),
        (b"temper//x/", 3, b'g', 9, None, None),
        (b"temper/", 3, b'/', 9, None, None),
    ] {
        let got = tree_branch_with_prefix(prefix, root, marker, task, attempt, BRANCH_BYTES);
        assert_eq!(got.as_deref(), expected, "{prefix:?} {root} {}{task}", char::from(marker));
    }
    let mut repository = super::adopted();
    repository.prefix = b"team/temper-".as_slice().into();
    let branch = tree_branch(&repository, 5, b'g', 5, None, BRANCH_BYTES);
    assert_eq!(branch.as_deref(), Some(b"team/temper-5/g5".as_slice()), "an adopted repository's prefix");
    let exact = b"team/temper-5/g5".len();
    let fits = |bytes: usize| tree_branch(&repository, 5, b'g', 5, None, u32::try_from(bytes).unwrap()).is_some();
    assert!(fits(exact) && !fits(exact - 1), "the name is bounded by its limit");
}
