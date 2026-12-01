use crate::files::Walked;
use crate::manifest::parse_manifest;
use crate::names::{Scan, scan};
use crate::tree::Inventory;
use crate::tree::graph::{all_crates, breaches};
use crate::tree::vocabulary::{PARTS, forbidden_words, vocabulary_breaches, vocabulary_part, workspace_vocabulary};
use skein_scratch::Scratch;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[test]
fn workspace_fixture_omits_only_dependency_sources() {
    let word = ["g", "it"].concat();
    let url = format!("https://{word}.example.org/ai/skein.{word}");
    let manifest = format!("[workspace]\n[workspace.dependencies]\nskein-lib = {{ {word} = \"{url}\" }}\n");
    let source = workspace_vocabulary(&manifest);
    assert_eq!(source, "[workspace]\n[workspace.dependencies]\nskein-lib = {  }\n");
    assert_eq!(vocabulary_breaches(Path::new("fixture/Cargo.toml"), &source, &forbidden_words()).len(), 0);

    let commented = format!("{manifest}# {word} = \"{url}\"\n");
    let source = workspace_vocabulary(&commented);
    assert!(source.ends_with(&format!("# {word} = \"{url}\"\n")));
    assert_eq!(vocabulary_breaches(Path::new("fixture/Cargo.toml"), &source, &forbidden_words()).len(), 3);

    let other = format!("[workspace]\nlabel = '{word}'\n{word} = true\n");
    assert_eq!(workspace_vocabulary(&other), other);
    let quoted = format!("[workspace]\n[workspace.dependencies.skein-lib]\n\"{word}\" = '{url}'\nversion = \"1\"\n");
    assert_eq!(workspace_vocabulary(&quoted), "[workspace]\n[workspace.dependencies.skein-lib]\n\nversion = \"1\"\n");
}

#[test]
fn fixtures_name_the_path_and_the_breach() {
    let forbidden = ["tem", "per"].concat();
    let manifest =
        format!("[package]\nname = \"jig-sample\"\n[dependencies]\n{forbidden} = {{ path = \"../example\" }}\n");
    let parsed = parse_manifest(PathBuf::from("fixture/Cargo.toml"), &manifest);
    let failures = breaches(&[parsed], all_crates);
    assert_eq!(failures, [format!("fixture/Cargo.toml: {forbidden}")]);

    let workspace_manifest =
        format!("[package]\nname = \"jig-sample\"\n[dependencies]\n{forbidden}.workspace = true\n");
    let parsed = parse_manifest(PathBuf::from("fixture/workspace/Cargo.toml"), &workspace_manifest);
    let failures = breaches(&[parsed], all_crates);
    assert_eq!(failures, [format!("fixture/workspace/Cargo.toml: {forbidden}")]);

    let word = ["for", "ge"].concat();
    let source = format!("const SUBJECT: &str = \"{word}\";");
    let failures = vocabulary_breaches(Path::new("fixture/src/lib.rs"), &source, &forbidden_words());
    assert_eq!(failures, [format!("fixture/src/lib.rs:1: {word}")]);
}

#[test]
fn one_source_walk_checks_all_patterns_in_quotes_comments_and_name_boundaries() {
    use std::fmt::Write as _;

    let words = forbidden_words();
    let mut source = String::new();
    for word in &words {
        write!(source, " {word} {word}Upper x{word} {word}lower _{word} é{word} ").expect("fixture string");
        write!(source, "\n// {word}\nconst SUBJECT: &str = r#\"{word}\"#;\n").expect("fixture string");
    }
    let path = Path::new("fixture/patterns.rs");
    let lower = source.to_ascii_lowercase();
    let mut expected = Vec::new();
    for word in &words {
        for (at, _) in lower.match_indices(word) {
            let before = source[..at].chars().next_back();
            let after = source[at + word.len()..].chars().next();
            let word_char = |ch: char| ch.is_ascii_alphanumeric();
            if !before.is_some_and(word_char)
                && (!after.is_some_and(word_char) || after.is_some_and(char::is_uppercase))
            {
                let line = source[..at].matches('\n').count() + 1;
                expected.push(format!("{}:{line}: {word}", path.display()));
            }
        }
    }
    expected.sort();
    for mode in [Scan::Vocabulary, Scan::Names] {
        let mut actual = scan(path, &source, &words, mode);
        actual.sort();
        assert_eq!(actual, expected, "all patterns retain the independent boundary definition");
    }
}

fn vocabulary_fixture(word: &str) -> Scratch {
    let fixture = Scratch::new("jig-vocabulary");
    let family = fixture.path().join("jig/crates/sample");
    for directory in ["schema", "src/generated"] {
        fs::create_dir_all(family.join(directory)).expect("fixture directory is created");
    }
    fs::write(family.join("schema/example.schema"), format!("record {word} {{}}")).expect("fixture schema is written");
    fs::write(family.join("src/lib.rs"), format!("{} {word}", " ".repeat(256))).expect("fixture source is written");
    fs::write(family.join("src/generated/example.rs"), word).expect("fixture generated source is written");
    fixture
}

#[test]
fn vocabulary_fixture_reports_schema_and_source_past_a_byte_split() {
    let word = ["for", "ge"].concat();
    let fixture = vocabulary_fixture(&word);
    let walked = Walked::new(fixture.path());
    let input = Inventory::new(walked.files());
    let files: Vec<_> = input.source_parts().iter().flatten().collect();
    assert_eq!(files.len(), 2, "generated sources are replaced by their schema");
    let total = files.iter().map(|source| source.bytes.len()).sum::<usize>();
    assert!(total / PARTS < 256, "the word follows a byte split");
    let failures: Vec<_> = (0..PARTS).flat_map(|part| vocabulary_part(&input, part)).collect();
    assert_eq!(
        failures,
        [
            format!("{}:1: {word}", fixture.path().join("jig/crates/sample/schema/example.schema").display()),
            format!("{}:1: {word}", fixture.path().join("jig/crates/sample/src/lib.rs").display()),
        ]
    );
}

#[test]
fn vocabulary_inventory_matches_the_per_part_byte_split() {
    let fixture = Scratch::new("jig-vocabulary-parts");
    fs::create_dir(fixture.path().join("jig")).expect("fixture directory is created");
    let sources = [("a.rs", 0), ("b.rs", 2), ("c.rs", 30), ("d.rs", 94), ("e.rs", 19), ("f.rs", 0)];
    let mut files = Vec::new();
    for (name, chars) in sources {
        let path = Path::new("jig").join(name);
        let source = "é".repeat(chars);
        fs::write(fixture.path().join(&path), &source).expect("fixture source is written");
        files.push((path, source.len()));
    }
    let walked = Walked::new(fixture.path());
    let input = Inventory::new(walked.files());
    let total: usize = files.iter().map(|(_, bytes)| bytes).sum();
    for (part, entries) in input.source_parts().iter().enumerate() {
        let mut before = 0;
        let expected: Vec<_> = files
            .iter()
            .filter_map(|(path, bytes)| {
                let start = before;
                before += bytes;
                ((start * PARTS / total).min(PARTS - 1) == part).then_some((path.as_path(), *bytes))
            })
            .collect();
        let listed: Vec<_> = entries.iter().map(|source| (source.path, source.bytes.len())).collect();
        assert_eq!(listed, expected, "part {part}");
    }
}

#[test]
fn banned_words_are_reported_in_identifiers_comments_and_strings() {
    let path = Path::new("fixture/words.rs");
    for word in [["leg", "acy"].concat(), ["hist", "orical"].concat()] {
        let upper = word.to_ascii_uppercase();
        let source = format!(
            "fn read_{word}() {{}}\nstruct {upper}Call;\n// {word}\n/* current\n {upper} */\n\
             const TEXT: &str = \"{word}\";\nconst RAW: &str = r#\"current\n{upper}\"#;\n"
        );
        let expected = [
            format!("fixture/words.rs:1: identifier read_{word}"),
            format!("fixture/words.rs:2: identifier {upper}Call"),
            format!("fixture/words.rs:3: comment {word}"),
            format!("fixture/words.rs:5: comment {upper}"),
            format!("fixture/words.rs:6: string {word}"),
            format!("fixture/words.rs:8: string {upper}"),
        ];
        assert_eq!(scan(path, &source, &[], Scan::Names), expected);
        let current = format!("fn {word}ness() {{}} // x{word}\nconst TEXT: &str = \"{word}s\";");
        assert_eq!(scan(path, &current, &[], Scan::Names).len(), 0);
    }
}
