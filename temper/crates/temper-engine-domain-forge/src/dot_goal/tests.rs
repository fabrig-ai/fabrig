use super::*;

const HEAD: Commit = [3; 32];
const OTHER_HEAD: Commit = [4; 32];

fn entry(name: &[u8], kind: EntryKind) -> Entry {
    Entry { name: name.into(), kind }
}

fn file(head: Commit, path: &[u8]) -> Answer {
    Answer::File { head, path: path.into(), bytes: Box::new([]), truncated: false }
}

#[test]
fn a_probe_keeps_the_first_32_regular_markdown_names() {
    const KEPT: [&[u8]; 32] = [
        b"00.md", b"01.md", b"02.md", b"03.md", b"04.md", b"05.md", b"06.md", b"07.md", b"08.md", b"09.md", b"10.md",
        b"11.md", b"12.md", b"13.md", b"14.md", b"15.md", b"16.md", b"17.md", b"18.md", b"19.md", b"20.md", b"21.md",
        b"22.md", b"23.md", b"24.md", b"25.md", b"26.md", b"27.md", b"28.md", b"29.md", b"30.md", b"31.md",
    ];
    const OTHERS: u32 = 5; // Excess Markdown, non-Markdown, directory, link and submodule.
    let mut entries = vec![
        entry(b"32.md", EntryKind::File),
        entry(b"00.txt", EntryKind::File),
        entry(b"00-dir.md", EntryKind::Directory),
        entry(b"00-link.md", EntryKind::Link),
        entry(b"00-submodule.md", EntryKind::Submodule),
    ];
    for name in KEPT.into_iter().rev() {
        entries.push(entry(name, EntryKind::File));
    }
    let answer = Answer::Directory {
        head: HEAD,
        path: b".goal".as_slice().into(),
        entries: entries.into_boxed_slice(),
        truncated: true,
    };
    assert_eq!(answered(HEAD, &answer), Some(Probe::Holds { files: KEPT.map(Box::from).into(), others: OTHERS }));
}

#[test]
fn a_probe_counts_a_non_directory_as_one_other() {
    assert_eq!(answered(HEAD, &file(HEAD, b".goal")), Some(Probe::Holds { files: Box::new([]), others: 1 }));
}

#[test]
fn a_probe_rejects_answers_not_pinned_to_its_path_and_commit() {
    for answer in [file(OTHER_HEAD, b".goal"), file(HEAD, b".other"), Answer::Done] {
        assert_eq!(answered(HEAD, &answer), None, "{answer:?}");
    }
}

#[test]
fn a_probe_tells_missing_from_a_failed_read() {
    for (error, expected) in [(Error::Missing, Some(Probe::None)), (Error::Forbidden, None)] {
        assert_eq!(result(HEAD, &Err(error)), expected, "{error:?}");
    }
}
