fn fnord<'a>(s: &'a str) -> &'static str {
    let raw = "a\"b // c"; // tail
    let letters = ['a', '\n', 'é', '\u{2192}', '\x21', '\''];
    /* retained across
       "two lines" */ return raw;
}
