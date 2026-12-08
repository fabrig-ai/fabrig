use super::{BODY, END, HEAD, MAX_DEPTH, MAX_INPUT, MAX_NODES, prepare, project};

// A single opaque green RGBA pixel. The PNG has one IDAT with a five-byte scanline.
const PIXEL: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAEElEQVR4AQEFAPr/ACCQYP8D9AIQTmO9/QAAAABJRU5ErkJggg==";
const CHILD_POLICY: &str = concat!(
    "<!doctype html><html><head><meta charset=\"utf-8\">",
    "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'none'; ",
    "style-src 'unsafe-inline'; img-src data:; connect-src 'none'; form-action 'none'; ",
    "base-uri 'none'; object-src 'none'; frame-src 'none'\">",
    "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">",
);

#[test]
fn projects_responsive_markup_after_the_child_policy() {
    let input = format!(
        r#"<!DOCTYPE html><html><head><title>Menu</title><style>
        .panel {{ display: grid; grid-template-columns: 1fr 2fr; gap: .75rem; background: #e4efed; }}
        .panel > #menu, article {{ font-family: system-ui, sans-serif; }}
        @media (max-width: 600px) {{ .panel {{ grid-template-columns: 1fr; }} }}
        </style></head><body class="view"><main class="panel"><h1 id="menu" style="color: #246;">Café</h1><img src="{PIXEL}" alt="Swatch" width="1" /></main></body></html>"#
    );
    let expected = format!(
        concat!(
            "{}<style>",
            ".panel{{display:grid;grid-template-columns:1fr 2fr;gap:.75rem;background:#e4efed;}}",
            ".panel>#menu,article{{font-family:system-ui,sans-serif;}}",
            "@media (max-width:600px){{.panel{{grid-template-columns:1fr;}}}}",
            "</style></head><body class=\"view\"><main class=\"panel\"><h1 id=\"menu\" style=\"color:#246;\">Café</h1>",
            "<img src=\"{}\" alt=\"Swatch\" width=\"1\"></main></body></html>"
        ),
        CHILD_POLICY, PIXEL
    );
    assert_eq!(prepare(input.as_bytes()).as_deref(), Some(expected.as_str()));
}

#[test]
fn escapes_text_attributes_and_inline_css_in_their_contexts() {
    let input = concat!(
        "<style>p{font-family:'Open Sans',serif}</style>",
        r#"<p title="&quot; &amp; &lt;small&gt;" style="font-family:&quot;Open Sans&quot;,sans-serif;color:#AABBCC">&lt;b&#62; &amp; &apos; &unrecognised;</p>"#,
    );
    let expected = format!(
        "{HEAD}<style>p{{font-family:\"Open Sans\",serif;}}</style>{BODY}>{}{END}",
        concat!(
            r#"<p title="&quot; &amp; &lt;small&gt;" style="font-family:&quot;Open Sans&quot;,sans-serif;color:#aabbcc;">"#,
            "&lt;b&gt; &amp; &#39; &amp;unrecognised;</p>",
        )
    );
    assert_eq!(prepare(input.as_bytes()).as_deref(), Some(expected.as_str()));
}

#[test]
fn omits_separable_elements_attributes_and_unapproved_css() {
    let input = concat!(
        "<head><base href='unused/'><meta http-equiv='refresh' content='0'><link rel='stylesheet' href='unused.css'>",
        "<style>@import 'unused.css';@font-face{font-family:unused;src:url(unused.woff2)}",
        "@supports (display:grid){p{color:yellow}}p:hover{color:red}",
        "p{--spacing:1px;color:theme(white);background-image:url(unused.png);font-family:'Not; Allowed';color:green}",
        "@media (min-width:40em){p{width:var(--spacing);color:#333}}",
        "@media (orientation:portrait){p{color:red}}</style></head>",
        "<body><form action='unused'><button>Hidden</button></form><iframe src='unused'>Hidden</iframe>",
        "<object data='unused'><p>Hidden</p></object><script>discarded text</script><svg><text>Hidden</text></svg>",
        "<template><p>Hidden</p></template><future-panel><style>p{color:orange}</style>Hidden</future-panel>",
        "<img src='unused.png'><img src='data:image/svg+xml,omitted'>",
        "<a href='unused' target='_blank' download onclick='omitted' style='cursor:url(unused.cur);text-align:left'>Label</a></body>",
    );
    let expected = format!(
        "{HEAD}<style>p{{color:green;}}@media (min-width:40em){{p{{color:#333;}}}}</style>{BODY}><a style=\"text-align:left;\">Label</a>{END}"
    );
    assert_eq!(prepare(input.as_bytes()).as_deref(), Some(expected.as_str()));
}

#[test]
fn refuses_text_or_grammar_that_cannot_be_separated() {
    let cases: [(&str, &[u8]); 6] = [
        ("UTF-8", b"<p>\xff</p>"),
        ("NUL", b"<p>\0</p>"),
        ("HTML nesting", b"<div><p>Text</div></p>"),
        ("HTML attribute", b"<p class='text>Text</p>"),
        ("CSS block", b"<style>p{color:blue</style><p>Text</p>"),
        ("CSS quoted value", b"<style>p{font-family:'Text}</style>"),
    ];
    for (name, bytes) in cases {
        assert_eq!(prepare(bytes), None, "{name}");
    }
}

#[test]
fn bounds_input_nodes_and_nesting_before_projecting() {
    let text_room = MAX_INPUT - "<script></script>".len();
    let input = |size| format!("<script>{}</script>", "x".repeat(size));
    let nests = |depth| format!("{}{}", "<div>".repeat(depth), "</div>".repeat(depth));
    for (kind, exact, excess) in [
        ("bytes", input(text_room), input(text_room + 1)),
        ("nodes", "<!--note-->".repeat(MAX_NODES), "<!--note-->".repeat(MAX_NODES + 1)),
        ("depth", nests(MAX_DEPTH), nests(MAX_DEPTH + 1)),
    ] {
        assert!(prepare(exact.as_bytes()).is_some(), "{kind} at the bound");
        assert_eq!(prepare(excess.as_bytes()), None, "{kind} past the bound");
    }
}

#[test]
fn bounds_expanded_output_across_all_document_sections() {
    let input = b"<head><style>body{display:block}</style></head><body class=view>&&</body>";
    let expected = format!("{HEAD}<style>body{{display:block;}}</style>{BODY} class=\"view\">&amp;&amp;{END}");
    let needed = expected.len();
    assert_eq!(project(input, needed).as_deref(), Some(expected.as_str()));
    assert_eq!(project(input, needed - 1), None);
}
