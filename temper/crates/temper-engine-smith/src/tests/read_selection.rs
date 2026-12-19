//! A worker's read names what it reads by its contract and input, whatever the tool's name: the repository's
//! default branch fills an unnamed one, and an empty branch prefix is refused in words that name what to read.
#![expect(clippy::disallowed_macros, reason = "the case texts name the one commit they pin")]
use super::*;
use crate::Decoded;
use skein_forge::api;

const DIGITS: &str = "abcdef0123456789abcdef0123456789abcdef01";

fn file(head: [u8; 32]) -> engine::Tool {
    engine::Tool::ReadNamed {
        repository: None,
        read: api::Read::File { head, path: b"file".as_slice().into(), max_bytes: 0 },
    }
}

fn branch_file(branch: &[u8]) -> engine::Tool {
    engine::Tool::ReadBranchFile {
        repository: None,
        branch: branch.into(),
        path: b"file".as_slice().into(),
        max_bytes: 0,
    }
}

fn named(read: api::Read) -> engine::Tool {
    engine::Tool::ReadNamed { repository: None, read }
}

#[test]
fn every_contract_selects_the_same_read_whatever_the_tools_name() {
    let current = crate::wire::VERSION;
    let by_commit = format!(r#"{{"what":"file","commit":"{DIGITS}","path":"file"}}"#);
    let former = format!(r#"{{"head":"{DIGITS}","path":"file"}}"#);
    let rows: [(u16, &str, &str, engine::Tool); 12] = [
        (1, "read_file", &former, file(SHA1_HEAD)),
        (2, "read_file", &former, file(SHA1_HEAD)),
        (3, "read_file", &former, file(SHA1_HEAD)),
        (4, "read_file", &former, file(SHA1_HEAD)),
        (current, "read_forge", &by_commit, file(SHA1_HEAD)),
        (current, "read_forge", r#"{"what":"file","branch":"main","path":"file"}"#, branch_file(b"main")),
        (9, "read_forge", r#"{"what":"file","branch":"main","path":"file"}"#, branch_file(b"main")),
        // A file read naming no branch asks for the repository's default one, which the engine fills.
        (current, "read_forge", r#"{"what":"file","path":"file"}"#, branch_file(b"")),
        (current, "read_forge", r#"{"what":"branch"}"#, named(api::Read::Branch { branch: Box::new([]) })),
        (current, "read_forge", r#"{"what":"protection"}"#, named(api::Read::Protection { branch: Box::new([]) })),
        (
            current,
            "read_forge",
            r#"{"what":"branches","prefix":""}"#,
            named(api::Read::Branches { prefix: Box::new([]) }),
        ),
        (current, "read_branches", r#"{"prefix":""}"#, named(api::Read::Branches { prefix: Box::new([]) })),
    ];
    for (contract, tool, input, expected) in rows {
        let Decoded::Call(call) = decoded_for_contract(contract, tool.as_bytes(), input.as_bytes()).unwrap() else {
            panic!("v{contract} {tool} {input}: answered at decode")
        };
        assert_eq!(call.tool, expected, "v{contract} {tool} {input}");
    }
}

#[test]
fn a_read_by_what_alone_keeps_its_members_for_the_engine_to_bound() {
    let current = crate::wire::VERSION;
    let checks = format!(r#"{{"what":"checks","commit":"{DIGITS}"}}"#);
    for (tool, input, expected) in
        [("read_issues", r#"{"what":"items"}"#, "Items"), ("read_ci", checks.as_str(), "Checks")]
    {
        let Decoded::Call(call) = decoded_for_contract(current, tool.as_bytes(), input.as_bytes()).unwrap() else {
            panic!("{tool} {input}: answered at decode")
        };
        let engine::Tool::ReadNamed { repository: None, read } = call.tool else { panic!("{tool}: a named read") };
        assert!(format!("{read:?}").starts_with(expected), "{tool}: {read:?}");
    }
}

#[test]
fn an_empty_branch_prefix_is_refused_naming_what_to_read_instead() {
    const EMPTY: &str = "Forge read failed: empty. read_forge what=branches needs a nonempty prefix, as temper/ for temper's branches. read_forge what=settings names the default branch, and read_forge what=branch reads one branch by its name.";
    let read = api::Read::Branches { prefix: Box::new([]) };
    let refused = engine::CallAnswer::ForgeRead(Box::new(Err(api::Error::Empty)));
    let rendered = crate::answer_for_read(&refused, &read, 4096, crate::ForgeReadBounds::STOCK);
    assert!(rendered.error());
    assert_eq!(rendered.text(), EMPTY.as_bytes());
}
