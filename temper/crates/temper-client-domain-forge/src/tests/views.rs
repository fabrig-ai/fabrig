use crate::views::{Part, parts};

#[test]
#[expect(clippy::disallowed_methods, reason = "the table borrows ASCII fixture bytes as text for the splitter")]
fn only_top_level_one_line_view_fences_split_text() {
    let long = block_text("view", 513);
    let long = core::str::from_utf8(&long).unwrap();
    let at_address_bound = block_text("view", 512);
    let at_address_bound = core::str::from_utf8(&at_address_bound).unwrap();
    let limit = "```view\na\n```\n".repeat(17);
    let at_limit = "```view\na\n```\n".repeat(16);
    let mut bounded = [Part::View(b"a"); 16];
    *bounded.last_mut().unwrap() = Part::Text(&limit[15 * "```view\na\n```\n".len()..]);
    let rows: &[(&str, &str, &[Part<'_>])] = &[
        ("one", "```view\nway Free\n```", &[Part::View(b"way Free")]),
        ("two", "```view\na\n```\n~~~view\nb\n~~~", &[Part::View(b"a"), Part::View(b"b")]),
        (
            "paragraphs",
            "Before\n\n```view\n a \n```\n\nAfter",
            &[Part::Text("Before\n\n"), Part::View(b"a"), Part::Text("\nAfter")],
        ),
        ("two lines", "```view\na\nb\n```", &[Part::Text("```view\na\nb\n```")]),
        ("indented", " ```view\na\n```", &[Part::Text(" ```view\na\n```")]),
        ("list", "- ```view\n  a\n  ```", &[Part::Text("- ```view\n  a\n  ```")]),
        ("in text fence", "````text\n```view\na\n```\n````", &[Part::Text("````text\n```view\na\n```\n````")]),
        ("tilde", "~~~view\na\n~~~~", &[Part::View(b"a")]),
        ("unclosed", "```view\na", &[Part::Text("```view\na")]),
        ("mermaid", "```mermaid\na\n```", &[Part::Text("```mermaid\na\n```")]),
        ("address at bound", at_address_bound, &[Part::View(&at_address_bound.as_bytes()[8..520])]),
        ("indented close", "```view\na\n ```", &[Part::Text("```view\na\n ```")]),
        (
            "quoted before view",
            "> ```view\n> a\n> ```\n```view\nb\n```",
            &[Part::Text("> ```view\n> a\n> ```\n"), Part::View(b"b")],
        ),
        ("long address", long, &[Part::Text(long)]),
        ("at bound", &at_limit, &[Part::View(b"a"); 16]),
        ("past bound", &limit, &bounded),
        ("empty", "", &[]),
        ("blank address", "```view\n \n```", &[Part::Text("```view\n \n```")]),
        ("blank body line", "```view\na\n\n```", &[Part::Text("```view\na\n\n```")]),
        ("trim info CRLF", "``` view \r\n a \r\n```\r\n", &[Part::View(b"a")]),
        ("short close", "````view\na\n```", &[Part::Text("````view\na\n```")]),
        ("unlike close", "```view\na\n~~~", &[Part::Text("```view\na\n~~~")]),
        ("close with info", "```view\na\n```text", &[Part::Text("```view\na\n```text")]),
        ("other tag", "```views\na\n```", &[Part::Text("```views\na\n```")]),
    ];
    for (name, text, expected) in rows {
        assert_eq!(parts(text).as_slice(), *expected, "{name}");
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the fixture borrows its ASCII block as text")]
fn chat_fences_split_only_bounded_top_level_words() {
    const CHAT_BYTES: usize = 4096; // Ask temper, 1, The hand-off.
    const WORDS: &[u8] = b"Help me add a landing rule.\nRequire two reviews on main.";
    const REPLY: &str =
        "Here you go:\n```chat\nHelp me add a landing rule.\nRequire two reviews on main.\n```\nPress it.";
    const MIXED: &str = "```view\nway Free\n```\n~~~chat\n A line \n\nNext line.\n~~~";
    let limit = block_text("chat", CHAT_BYTES);
    let limit = core::str::from_utf8(&limit).unwrap();
    let over = block_text("chat", CHAT_BYTES + 1);
    let over = core::str::from_utf8(&over).unwrap();
    let rows: &[(&str, &[Part<'_>])] = &[
        (REPLY, &[Part::Text("Here you go:\n"), Part::Chat(WORDS), Part::Text("Press it.")]),
        (MIXED, &[Part::View(b"way Free"), Part::Chat(b" A line \n\nNext line.")]),
        (limit, &[Part::Chat(&limit.as_bytes()[8..8 + CHAT_BYTES])]),
    ];
    for (text, expected) in rows {
        assert_eq!(parts(text).as_slice(), *expected);
    }
    for text in [
        " ```chat\nwords\n```",
        "> ```chat\n> words\n> ```",
        "- Item\n  ```chat\n  words\n  ```",
        "````text\n```chat\nwords\n```\n````",
        "```chat\n```",
        "```chat\n \n```",
        "```chat more\nwords\n```",
        over,
    ] {
        assert_eq!(parts(text).as_slice(), &[Part::Text(text)]);
    }
}

fn block_text(info: &str, bytes: usize) -> Box<[u8]> {
    let room = bytes.checked_add(info.len()).unwrap().checked_add(b"```\n\n```".len()).unwrap();
    let mut writer = skein_lib::Writer::new(room);
    writer.put(b"```").unwrap();
    writer.put(info.as_bytes()).unwrap();
    writer.put(b"\n").unwrap();
    for _ in 0..bytes {
        writer.put(b"a").unwrap();
    }
    writer.put(b"\n```").unwrap();
    writer.finish()
}
