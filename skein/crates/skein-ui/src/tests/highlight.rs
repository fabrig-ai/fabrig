use crate::highlight::{Class, Language, Lexer, Span};
use crate::{Builder, Role, Run, Style, Tree, flow, look, markdown};

// A reader's code node needs at most one language style (highlight.md, 1).
const ONE_STYLE: u32 = 1;
const NO_STYLES: u32 = 0;

fn read(input: &[u8], styles_per_node: u32, growing: bool) -> Tree {
    let limits = crate::Limits {
        styles_per_node,
        drawing_bytes: u32::try_from(input.len()).unwrap(),
        ..crate::tests::fixtures::LIMITS
    };
    let mut builder = Builder::new(&limits);
    builder.open(Role::Page);
    if growing {
        markdown::read_growing(input, 0, |_| {}, &mut builder);
    } else {
        markdown::read(input, 0, &mut builder);
    }
    builder.close();
    builder.finish()
}

fn check_code(tree: &Tree, styles: &[Style], body: &[u8]) {
    let mut nodes = tree.nodes().iter();
    assert_eq!(nodes.next().unwrap().role, Role::Page);
    let code = nodes.next().unwrap();
    assert_eq!(code.role, Role::Code);
    assert_eq!(code.styles.as_slice(), styles);
    let body_node = nodes.next().unwrap();
    assert_eq!(body_node.role, Role::Text);
    assert_eq!(body_node.text.len(), u32::from(!body.is_empty()));
    for run in &body_node.text {
        assert_eq!(run.run, Run::Code);
        assert_eq!(run.text.as_ref(), body);
    }
    assert!(nodes.next().is_none());
}

#[test]
fn a_closed_fence_carries_the_language_on_its_code_node() {
    for (input, language, body) in [
        (b"```rust\nfn demo() {}\n```\n".as_slice(), Language::Rust, b"fn demo() {}\n".as_slice()),
        (b"```rs\nfn demo() {}\n```\n", Language::Rust, b"fn demo() {}\n"),
        (b"```RUST\nfn demo() {}\n```\n", Language::Rust, b"fn demo() {}\n"),
        (b"```rust,ignore\nfn demo() {}\n```\n", Language::Rust, b"fn demo() {}\n"),
        (b"``` \trust extra\nfn demo() {}\n```\n", Language::Rust, b"fn demo() {}\n"),
        (b"```rust\r\nfn demo() {}\r\n```\r\n", Language::Rust, b"fn demo() {}\r\n"),
        (b"```diff\n+a\n```\n", Language::Diff, b"+a\n"),
    ] {
        check_code(&read(input, ONE_STYLE, false), &[language.style()], body);
    }
}

#[test]
fn a_fence_without_a_token_stays_code() {
    for (input, styles, body) in [
        (b"```text\nabc\n```\n".as_slice(), ONE_STYLE, b"abc\n".as_slice()),
        (b"```\nabc\n```\n", ONE_STYLE, b"abc\n"),
        (b"```rust1234567890123\nabc\n```\n", ONE_STYLE, b"abc\n"),
        (b"```mermaid\ngraph LR\na-->b\na-->c\n```\n", ONE_STYLE, b"graph LR\na-->b\na-->c\n"),
        (b"```rust\nabc\n```\n", NO_STYLES, b"abc\n"),
    ] {
        check_code(&read(input, styles, false), &[], body);
    }
}

#[test]
fn a_mermaid_fence_in_the_subset_is_still_a_drawing() {
    let tree = read(b"```mermaid\ngraph LR\na-->b\n```\n", ONE_STYLE, false);
    let mut nodes = tree.nodes().iter();
    assert_eq!(nodes.next().unwrap().role, Role::Page);
    assert_eq!(nodes.next().unwrap().role, Role::Drawing);
}

#[test]
fn a_growing_fence_keeps_its_language_through_the_close() {
    for (input, body) in [
        (b"```rust\n".as_slice(), b"".as_slice()),
        (b"```rust\nfn demo() {}\n", b"fn demo() {}\n"),
        (b"```rust\nfn demo() {}\n``", b"fn demo() {}\n"),
        (b"```rust\nfn demo() {}\n```\n", b"fn demo() {}\n"),
    ] {
        check_code(&read(input, ONE_STYLE, true), &[Language::Rust.style()], body);
    }
}

#[test]
fn language_styles_follow_the_flow_styles_and_round_trip() {
    // Flow's five styles occupy tokens 0 through 4.
    const FIRST_CODE_STYLE: u16 = 5;
    let languages: &[(Language, &[u8])] = &[
        (Language::Rust, b"skein-ui-code-rust"),
        (Language::Python, b"skein-ui-code-python"),
        (Language::JavaScript, b"skein-ui-code-javascript"),
        (Language::TypeScript, b"skein-ui-code-typescript"),
        (Language::Go, b"skein-ui-code-go"),
        (Language::C, b"skein-ui-code-c"),
        (Language::Cpp, b"skein-ui-code-cpp"),
        (Language::Java, b"skein-ui-code-java"),
        (Language::Shell, b"skein-ui-code-shell"),
        (Language::Json, b"skein-ui-code-json"),
        (Language::Toml, b"skein-ui-code-toml"),
        (Language::Yaml, b"skein-ui-code-yaml"),
        (Language::Diff, b"skein-ui-code-diff"),
    ];
    assert_eq!(look::check(&[flow::NAMES]), None);
    for (token, &(language, name)) in (FIRST_CODE_STYLE..).zip(languages) {
        let style = Style { owner: flow::OWNER, token };
        assert_eq!(language.style(), style);
        assert_eq!(Language::of_style(style), Some(language));
        assert_eq!(flow::NAMES.style(style), Some(name));
    }
}

#[test]
fn style_tokens_outside_the_language_range_name_no_language() {
    for style in [
        flow::STRONG,
        Style { owner: flow::OWNER, token: u16::MAX },
        Style { owner: crate::Owner { number: 0 }, token: Language::Rust.style().token },
    ] {
        assert_eq!(Language::of_style(style), None);
    }
}

type Mark<'a> = (&'a [u8], Class);
type Lines<'a> = &'a [&'a [Mark<'a>]];

use Class::{Added, Comment as C, Keyword as K, Removed, String as S};

#[expect(clippy::disallowed_macros, reason = "the test compiles in one checked-in snippet per language")]
const FIXTURES: &[(Language, &[u8], Lines<'_>)] = &[
    (
        Language::Rust,
        include_bytes!("highlight/rust.rs"),
        &[
            &[(b"fn", K)],
            &[(b"let", K), (br#""a\"b // c""#, S), (b"// tail", C)],
            &[
                (b"let", K),
                (b"'a'", S),
                (br"'\n'", S),
                ("'é'".as_bytes(), S),
                (br"'\u{2192}'", S),
                (br"'\x21'", S),
                (br"'\''", S),
            ],
            &[(b"/* retained across", C)],
            &[(br#"       "two lines" */"#, C), (b"return", K)],
            &[],
        ],
    ),
    (
        Language::Python,
        include_bytes!("highlight/python.py"),
        &[
            &[(b"def", K)],
            &[(b"\"\"\"Say hello.\"\"\"", S)],
            &[(b"if", K), (b"is", K), (b"None", K), (b"# no recipient", C)],
            &[(b"return", K), (b"'hello # world'", S)],
        ],
    ),
    (
        Language::JavaScript,
        include_bytes!("highlight/javascript.js"),
        &[
            &[(b"export", K), (b"function", K)],
            &[(b"if", K), (b"null", K), (b"return", K), (b"`missing // marker`", S), (b"// fallback", C)],
            &[(b"return", K)],
            &[],
        ],
    ),
    (
        Language::TypeScript,
        include_bytes!("highlight/typescript.ts"),
        &[
            &[(b"/* type note */", C), (b"interface", K), (b"string", K)],
            &[(b"const", K), (b"null", K), (b"null", K), (b"// nothing chosen", C)],
        ],
    ),
    (
        Language::Go,
        include_bytes!("highlight/go.go"),
        &[
            &[(b"package", K)],
            &[],
            &[(b"func", K), (b"return", K), (b"nil", K)],
            &[(b"func", K), (b"return", K), (b"`text // not a comment`", S)],
        ],
    ),
    (
        Language::C,
        include_bytes!("highlight/c.c"),
        &[
            &[],
            &[(b"static", K), (b"bool", K), (b"const", K), (b"char", K)],
            &[(b"return", K), (br"'\0'", S), (b"/* nonempty */", C)],
            &[],
        ],
    ),
    (
        Language::Cpp,
        include_bytes!("highlight/cpp.cpp"),
        &[
            &[(b"auto", K), (b"const", K), (b"void", K)],
            &[(b"return", K), (b"reinterpret_cast", K), (b"const", K), (b"char", K), (b"// view as text", C)],
            &[],
        ],
    ),
    (
        Language::Java,
        include_bytes!("highlight/java.java"),
        &[
            &[(b"final", K), (b"class", K)],
            &[(b"synchronized", K)],
            &[(b"return", K), (br#""a\\b""#, S), (b"// escaped backslash", C)],
            &[],
            &[],
        ],
    ),
    (
        Language::Shell,
        include_bytes!("highlight/shell.sh"),
        &[
            &[(b"# a small script", C)],
            &[(b"if", K), (b"then", K)],
            &[(br#""$1 # text""#, S), (b"# inline note", C)],
            &[(b"# b", C)],
            &[(b"# tab note", C)],
            &[(b"fi", K)],
        ],
    ),
    (
        Language::Json,
        include_bytes!("highlight/json.jsonc"),
        &[
            &[],
            &[(b"// Build options", C)],
            &[(br#""label""#, S), (br#""a\"b""#, S)],
            &[],
            &[(br#""ready""#, S), (b"true", K)],
            &[(br#""fallback""#, S), (b"null", K)],
            &[],
        ],
    ),
    (
        Language::Toml,
        include_bytes!("highlight/toml.toml"),
        &[&[(b"# Report options", C)], &[(b"'report # one'", S)], &[(b"false", K)]],
    ),
    (
        Language::Yaml,
        include_bytes!("highlight/yaml.yaml"),
        &[&[(b"# Build options", C)], &[(br#""draft # one""#, S)], &[(b"True", K)], &[(b"null", K), (b"# wait", C)]],
    ),
    (
        Language::Diff,
        include_bytes!("highlight/diff.patch"),
        &[&[], &[], &[], &[], &[], &[(b"-x", Removed)], &[(b"+x", Added)]],
    ),
];

#[test]
#[expect(clippy::disallowed_methods, reason = "the fixture oracle splits LF-terminated snippets into lines")]
fn real_code_is_classed_at_each_byte() {
    for &(language, file, lines) in FIXTURES {
        let mut lexer = Lexer::new(language);
        let input = file.strip_suffix(b"\n").unwrap().split(|byte| *byte == b'\n');
        assert_eq!(input.clone().count(), lines.len(), "{language:?}");
        for (line, marks) in input.zip(lines) {
            check_line(&mut lexer, line, marks);
        }
    }
}

#[expect(clippy::disallowed_macros, reason = "the oracle puts expected paints against each fixture byte")]
fn check_line(lexer: &mut Lexer, line: &[u8], marks: &[Mark<'_>]) {
    let mut expected = vec![None; line.len()];
    let mut from = 0;
    for &(text, class) in marks {
        let start = skein_lib::bytes::find_from(line, text, from).unwrap();
        let end = start.checked_add(text.len()).unwrap();
        expected[start..end].fill(Some(class));
        from = end;
    }
    let mut at = 0;
    while at < line.len() {
        let span = lexer.span(line, at);
        assert!(span.end > at && span.end <= line.len(), "{lexer:?}: {line:?} at {at}: {span:?}");
        for (offset, class) in expected.iter().enumerate().take(span.end).skip(at) {
            assert_eq!(span.class, *class, "{lexer:?}: {line:?} at byte {offset}");
        }
        at = span.end;
    }
}

#[test]
fn an_escaped_quote_does_not_end_the_string_span() {
    let quoted = br#""a\"b // c""#;
    assert_eq!(Lexer::new(Language::Rust).span(quoted, 0), Span { end: quoted.len(), class: Some(Class::String) });
}

#[test]
fn a_string_still_open_does_not_carry_to_the_next_line() {
    let mut lexer = Lexer::new(Language::Rust);
    let open = br#""a\"b"#;
    check_line(&mut lexer, open, &[(open, Class::String)]);
    check_line(&mut lexer, b"let word = true;", &[(b"let", Class::Keyword), (b"true", Class::Keyword)]);
}
