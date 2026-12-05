use crate::{Scheme, look, theme};
use skein_ui::{Region, Style};
use skein_ui_screen::{Align, Arrange, Border, Glyphs, Mark, Paint, Place, RegionLook, Rgb, StyleLook};

const fn rgb(red: u8, green: u8, blue: u8) -> Rgb {
    Rgb { red, green, blue }
}
fn fore(colour: Rgb) -> Paint {
    Paint { fore: Some(colour), ..Paint::NONE }
}

#[test]
#[expect(clippy::too_many_lines, reason = "the design's region and token rows check both complete themes")]
#[expect(clippy::disallowed_methods, reason = "theme assertions inspect every optional paint slot")]
fn the_themes_are_valid_and_name_every_look() {
    assert_eq!(skein_ui::look::check(&[look::NAMES, temper_client_view_words::look::NAMES]), None);
    assert_eq!(look::OWNER.number, 65_538);
    assert_eq!(look::LINK, skein_lib::Token::new(1));
    assert_eq!(look::NAMES.prefix, b"tui");
    let mut failures = skein_lib::List::with_capacity(80);
    for (scheme, dim, faint, accent, good, alarm, amber, background) in [
        (
            Scheme::Dark,
            rgb(0x9a, 0x93, 0x88),
            rgb(0x6a, 0x65, 0x5c),
            rgb(0xb1, 0xb9, 0xf9),
            rgb(0x8f, 0xc2, 0x8f),
            rgb(0xf2, 0x8b, 0x82),
            rgb(0xe8, 0xa5, 0x57),
            rgb(0x19, 0x18, 0x16),
        ),
        (
            Scheme::Light,
            rgb(0x7a, 0x73, 0x6a),
            rgb(0xb5, 0xae, 0xa3),
            rgb(0xb8, 0x66, 0x4e),
            rgb(0x3f, 0x7d, 0x4e),
            rgb(0xb8, 0x66, 0x4e),
            rgb(0x94, 0x56, 0x0a),
            rgb(0xff, 0xfe, 0xfd),
        ),
    ] {
        let [.., (_, code), (_, keyword), (_, string)] = theme::palette(scheme);
        for background in [Some(background), None] {
            let back = Some(background.map_or_else(|| theme::neutral_band(scheme), theme::band));
            let theme = theme(scheme, background);
            assert!(theme.valid());
            assert_eq!(theme.placeholder, fore(faint));
            assert_eq!(theme.heading, Paint { bold: true, ..Paint::NONE });
            assert_eq!(theme.strong, Some(look::STRONG));
            assert_eq!(theme.emphasis, Some(look::EMPHASIS));
            assert_eq!(theme.code, Some(look::CODE));
            assert_eq!(theme.block, Some(look::CODE_BLOCK));
            assert_eq!(theme.keyword, Some(look::KEYWORD));
            assert_eq!(theme.string, Some(look::STRING));
            assert_eq!(theme.comment, Some(look::COMMENT));
            assert_eq!(theme.added, Some(look::ADDED));
            assert_eq!(theme.removed, Some(look::REMOVED));
            assert_eq!(theme.link, Some(look::LINK_LABEL));
            assert_eq!(theme.quote, Some(look::QUOTE));
            assert_eq!(theme.glyphs, Glyphs { focus: '❯', mask: '•' });
            if theme.active != (Paint { back, ..Paint::NONE }) {
                failures.push((scheme, "active")).unwrap();
            }
            assert!(theme.regions.windows(2).any(|pair| {
                let [header, tabs] = pair else { unreachable!("two adjacent region looks") };
                header.region == look::HEADER && tabs.region == look::TABS
            }));
            let corners = ['╭', '╮', '╰', '╯'];
            for (number, name, place, arrange, border, pad) in [
                (
                    0,
                    "tui-top",
                    Place::Top,
                    Arrange::Lines,
                    Some(Border { corners, across: '─', down: '│', paint: fore(faint), title: true, sides: true }),
                    1,
                ),
                (1, "tui-bottom", Place::Bottom, Arrange::Spread, None, 1),
                (2, "tui-sections", Place::Body, Arrange::Lines, None, 1),
                (3, "tui-working", Place::Bottom, Arrange::Lines, None, 0),
                (
                    4,
                    "tui-box",
                    Place::Bottom,
                    Arrange::Lines,
                    Some(Border { corners, across: '─', down: '│', paint: fore(faint), title: true, sides: false }),
                    0,
                ),
                (5, "tui-list", Place::Bottom, Arrange::Lines, None, 0),
                (7, "tui-header", Place::Top, Arrange::Lines, None, 1),
                (11, "tui-tabs", Place::Top, Arrange::Lines, None, 1),
                (8, "tui-header-line", Place::Body, Arrange::Spread, None, 0),
                (12, "tui-point-inset", Place::Body, Arrange::Lines, None, 1),
                (
                    6,
                    "tui-pane",
                    Place::Side { percent: 50 },
                    Arrange::Lines,
                    Some(Border {
                        corners, across: '─', down: '│', paint: fore(faint), title: false, sides: false
                    }),
                    1,
                ),
            ] {
                let region = Region { owner: look::OWNER, number };
                let want = RegionLook { region, place, arrange, border, pad, paint: Paint::NONE };
                let mut found = None;
                for row in &theme.regions {
                    if row.region == region {
                        found = Some(row);
                    }
                }
                if found != Some(&want) || look::NAMES.region(region) != Some(name.as_bytes()) {
                    failures.push((scheme, name)).unwrap();
                }
            }
            let dim_mark = Some(Mark { glyph: '▸', paint: fore(dim), gap: 1 });
            let star = Some(Mark { glyph: '✦', paint: fore(accent), gap: 1 });
            for (token, name, paint, align, band, mark, described, spaced, label) in [
                (
                    look::STRONG.token,
                    "tui-strong",
                    Paint { bold: true, ..Paint::NONE },
                    Align::Start,
                    false,
                    None,
                    None,
                    false,
                    true,
                ),
                (
                    look::EMPHASIS.token,
                    "tui-emphasis",
                    Paint { italic: true, ..Paint::NONE },
                    Align::Start,
                    false,
                    None,
                    None,
                    false,
                    true,
                ),
                (0, "tui-title", Paint { bold: true, ..fore(accent) }, Align::Start, false, None, None, false, true),
                (1, "tui-hint", fore(dim), Align::Start, false, None, None, false, true),
                (look::WARN.token, "tui-warn", fore(amber), Align::Start, false, None, None, false, true),
                (2, "tui-live", fore(good), Align::Start, false, None, None, false, true),
                (3, "tui-waiting", fore(dim), Align::Start, false, None, None, false, true),
                (4, "tui-down", fore(alarm), Align::Start, false, None, None, false, true),
                (5, "tui-refused", fore(alarm), Align::Start, false, None, None, false, true),
                (6, "tui-name", Paint { bold: true, ..Paint::NONE }, Align::Start, false, None, None, false, true),
                (7, "tui-faint", fore(faint), Align::Start, false, None, None, false, true),
                (look::ADDED.token, "tui-added", fore(good), Align::Start, false, None, None, false, true),
                (look::REMOVED.token, "tui-removed", fore(alarm), Align::Start, false, None, None, false, true),
                (look::HUNK_RULE.token, "tui-hunk-rule", fore(faint), Align::Start, false, None, None, false, true),
                (look::TURN_MARK.token, "tui-turn-mark", fore(accent), Align::Start, false, None, None, false, true),
                (8, "tui-address", fore(dim), Align::End, false, None, None, false, true),
                (9, "tui-byline", fore(dim), Align::End, false, None, None, false, true),
                (10, "tui-head", Paint { bold: true, ..Paint::NONE }, Align::Start, false, None, None, false, true),
                (11, "tui-signal", fore(accent), Align::Start, false, None, None, false, true),
                (look::WHY.token, "tui-why", fore(accent), Align::Start, false, None, None, false, true),
                (
                    12,
                    "tui-said",
                    Paint { back, ..Paint::NONE },
                    Align::Start,
                    true,
                    Some(Mark { glyph: '❯', paint: Paint { bold: true, ..fore(accent) }, gap: 1 }),
                    None,
                    false,
                    true,
                ),
                (13, "tui-agent", Paint::NONE, Align::Start, false, star, None, false, true),
                (14, "tui-run", fore(dim), Align::Start, false, dim_mark, None, false, true),
                (
                    look::RUN_OFF.token,
                    "tui-run-off",
                    fore(dim),
                    Align::Start,
                    false,
                    Some(Mark { glyph: ' ', paint: fore(dim), gap: 1 }),
                    None,
                    false,
                    true,
                ),
                (15, "tui-run-failed", fore(alarm), Align::Start, false, None, None, false, true),
                (
                    look::RESULT.token,
                    "tui-result",
                    Paint::NONE,
                    Align::Start,
                    false,
                    Some(Mark { glyph: '└', paint: fore(faint), gap: 2 }),
                    None,
                    false,
                    true,
                ),
                (17, "tui-running", fore(dim), Align::Start, false, None, None, false, true),
                (18, "tui-end", Paint { reverse: true, ..Paint::NONE }, Align::Start, false, None, None, false, true),
                (19, "tui-field", Paint::NONE, Align::Start, false, None, None, false, false),
                (
                    20,
                    "tui-list-head",
                    Paint { bold: true, ..Paint::NONE },
                    Align::Start,
                    false,
                    None,
                    None,
                    false,
                    true,
                ),
                (
                    21,
                    "tui-option",
                    Paint { bold: true, ..Paint::NONE },
                    Align::Start,
                    false,
                    None,
                    Some(fore(dim)),
                    false,
                    true,
                ),
                (22, "tui-note", fore(dim), Align::Start, false, None, None, false, true),
                (23, "tui-spaced", Paint::NONE, Align::Start, false, None, None, true, true),
                (
                    24,
                    "tui-command",
                    Paint { bold: true, ..Paint::NONE },
                    Align::Start,
                    false,
                    None,
                    Some(fore(dim)),
                    false,
                    true,
                ),
                (
                    25,
                    "tui-bullets",
                    Paint::NONE,
                    Align::Start,
                    false,
                    Some(Mark { glyph: '•', paint: fore(faint), gap: 1 }),
                    None,
                    false,
                    true,
                ),
                (
                    26,
                    "tui-rows",
                    Paint::NONE,
                    Align::Start,
                    false,
                    Some(Mark { glyph: ' ', paint: Paint::NONE, gap: 1 }),
                    None,
                    false,
                    true,
                ),
                (
                    27,
                    "tui-picked",
                    Paint { back, ..fore(accent) },
                    Align::Start,
                    true,
                    Some(Mark { glyph: '❯', paint: fore(accent), gap: 1 }),
                    None,
                    false,
                    true,
                ),
                (28, "tui-rule-title", Paint::NONE, Align::End, false, None, None, false, true),
                (
                    look::STEP_DONE.token,
                    "tui-step-done",
                    Paint::NONE,
                    Align::Start,
                    false,
                    Some(Mark { glyph: '✓', paint: fore(good), gap: 1 }),
                    None,
                    false,
                    true,
                ),
                (
                    look::STEP_NOW.token,
                    "tui-step-now",
                    Paint { bold: true, ..Paint::NONE },
                    Align::Start,
                    false,
                    Some(Mark { glyph: '▸', paint: fore(accent), gap: 1 }),
                    None,
                    false,
                    true,
                ),
                (
                    look::BOX_STEP.token,
                    "tui-box-step",
                    Paint::NONE,
                    Align::Start,
                    false,
                    Some(Mark { glyph: '▸', paint: fore(accent), gap: 1 }),
                    None,
                    false,
                    true,
                ),
                (
                    look::STEP_AHEAD.token,
                    "tui-step-ahead",
                    fore(dim),
                    Align::Start,
                    false,
                    Some(Mark { glyph: '·', paint: fore(faint), gap: 1 }),
                    None,
                    false,
                    true,
                ),
                (
                    look::MARK_VIOLET.token,
                    "tui-mark-violet",
                    fore(rgb(0x8e, 0x2c, 0xf8)),
                    Align::Start,
                    false,
                    None,
                    None,
                    false,
                    true,
                ),
                (
                    look::MARK_CYAN.token,
                    "tui-mark-cyan",
                    fore(rgb(0x00, 0xc4, 0xfe)),
                    Align::Start,
                    false,
                    None,
                    None,
                    false,
                    true,
                ),
                (
                    look::MARK_BLUE.token,
                    "tui-mark-blue",
                    fore(rgb(0x1b, 0x76, 0xfd)),
                    Align::Start,
                    false,
                    None,
                    None,
                    false,
                    true,
                ),
                (look::CODE.token, "tui-code", fore(code), Align::Start, false, None, None, false, true),
                (
                    look::CODE_BLOCK.token,
                    "tui-code-block",
                    Paint::NONE,
                    Align::Start,
                    false,
                    Some(Mark { glyph: '▎', paint: fore(faint), gap: 0 }),
                    None,
                    false,
                    true,
                ),
                (look::KEYWORD.token, "tui-keyword", fore(keyword), Align::Start, false, None, None, false, true),
                (look::STRING.token, "tui-string", fore(string), Align::Start, false, None, None, false, true),
                (
                    look::COMMENT.token,
                    "tui-comment",
                    Paint { italic: true, ..fore(dim) },
                    Align::Start,
                    false,
                    None,
                    None,
                    false,
                    true,
                ),
                (look::ADDED.token, "tui-added", fore(good), Align::Start, false, None, None, false, true),
                (look::REMOVED.token, "tui-removed", fore(alarm), Align::Start, false, None, None, false, true),
                (
                    look::LINK_LABEL.token,
                    "tui-link",
                    Paint { underline: true, ..fore(accent) },
                    Align::Start,
                    false,
                    None,
                    Some(fore(faint)),
                    false,
                    true,
                ),
                (
                    look::QUOTE.token,
                    "tui-quote",
                    Paint { italic: true, ..Paint::NONE },
                    Align::Start,
                    false,
                    Some(Mark { glyph: '▎', paint: fore(faint), gap: 1 }),
                    None,
                    false,
                    true,
                ),
                (look::TAB.token, "tui-tab", fore(dim), Align::Start, false, None, None, false, true),
                (
                    look::TAB_OPEN.token,
                    "tui-tab-open",
                    Paint { bold: true, ..fore(accent) },
                    Align::Start,
                    false,
                    None,
                    None,
                    false,
                    true,
                ),
                (look::TAB_COUNT.token, "tui-tab-count", fore(accent), Align::Start, false, None, None, false, true),
                (look::TAB_OVERDUE.token, "tui-tab-overdue", fore(alarm), Align::Start, false, None, None, false, true),
                (
                    look::CHAT_WAITING.token,
                    "tui-chat-waiting",
                    fore(accent),
                    Align::Start,
                    false,
                    None,
                    None,
                    false,
                    true,
                ),
                (
                    look::CHAT_WORKING.token,
                    "tui-chat-working",
                    fore(good),
                    Align::Start,
                    false,
                    None,
                    None,
                    false,
                    true,
                ),
                (look::CHAT_IDLE.token, "tui-chat-idle", fore(dim), Align::Start, false, None, None, false, true),
                (look::CHAT_CLOSED.token, "tui-chat-closed", fore(faint), Align::Start, false, None, None, false, true),
                (
                    look::NEED_QUESTION.token,
                    "tui-need-question",
                    fore(accent),
                    Align::Start,
                    false,
                    None,
                    None,
                    false,
                    true,
                ),
                (look::NEED_MONEY.token, "tui-need-money", fore(amber), Align::Start, false, None, None, false, true),
                (
                    look::NEED_SIGN_OFF.token,
                    "tui-need-sign-off",
                    fore(good),
                    Align::Start,
                    false,
                    None,
                    None,
                    false,
                    true,
                ),
                (look::NEED_OTHER.token, "tui-need-other", fore(dim), Align::Start, false, None, None, false, true),
                (
                    look::HEADLINE.token,
                    "tui-headline",
                    Paint { bold: true, ..Paint::NONE },
                    Align::Start,
                    false,
                    None,
                    None,
                    false,
                    true,
                ),
                (
                    look::POINTS.token,
                    "tui-points",
                    Paint::NONE,
                    Align::Start,
                    false,
                    Some(Mark { glyph: '•', paint: fore(dim), gap: 1 }),
                    None,
                    false,
                    true,
                ),
            ] {
                let style = Style { owner: look::OWNER, token };
                let active_name = if style == look::COMMAND { Some(Paint::NONE) } else { None };
                let want = StyleLook {
                    style,
                    paint,
                    align,
                    band,
                    label,
                    mark,
                    described,
                    option_description_indent: None,
                    active_name,
                    focused_value: if style == look::FIELD { Some(Paint::NONE) } else { None },
                    spaced,
                    pinned: style == look::SAID,
                };
                let mut found = None;
                for row in &theme.styles {
                    if row.style == style {
                        found = Some(row);
                    }
                }
                if found != Some(&want) || look::NAMES.style(style) != Some(name.as_bytes()) {
                    failures.push((scheme, name)).unwrap();
                }
            }
            assert_eq!(theme.base.back, None);
            assert_eq!(theme.focus.back, None);
            assert_eq!(theme.placeholder.back, None);
            assert!(theme.regions.iter().all(|look| look.paint.back.is_none()));
            assert!(theme.styles.iter().all(|row| {
                let expected_back = if [look::SAID, look::PICKED].contains(&row.style) { back } else { None };
                row.paint.back == expected_back
                    && (!row.pinned || row.style == look::SAID)
                    && row.mark.is_none_or(|mark| mark.paint.back.is_none())
                    && row.described.is_none_or(|paint| paint.back.is_none())
                    && row.active_name.is_none_or(|paint| paint.back.is_none())
            }));
        }
    }
    assert!(failures.is_empty(), "theme rows: {failures:?}");
}

#[test]
fn way_tags_take_the_webs_word_colours_without_ground() {
    for (style, name, dark, light) in [
        (look::WAY_1, b"tui-way-1", rgb(0xa9, 0xc8, 0xff), rgb(0x1e, 0x40, 0xaf)),
        (look::WAY_2, b"tui-way-2", rgb(0xcb, 0xbd, 0xfd), rgb(0x5b, 0x34, 0xc9)),
        (look::WAY_3, b"tui-way-3", rgb(0xcb, 0xd5, 0xe1), rgb(0x33, 0x41, 0x55)),
        (look::WAY_4, b"tui-way-4", rgb(0x99, 0xf6, 0xe4), rgb(0x0f, 0x76, 0x6e)),
        (look::WAY_5, b"tui-way-5", rgb(0xfc, 0xd3, 0x4d), rgb(0x92, 0x40, 0x0e)),
        (look::WAY_6, b"tui-way-6", rgb(0xf9, 0xa8, 0xd4), rgb(0x9d, 0x17, 0x4d)),
    ] {
        assert_eq!(look::NAMES.style(style), Some(name.as_slice()));
        for (scheme, colour) in [(Scheme::Dark, dark), (Scheme::Light, light)] {
            let theme = theme(scheme, None);
            let mut paint = None;
            for row in &theme.styles {
                if row.style == style {
                    paint = Some(row.paint);
                    break;
                }
            }
            assert_eq!(paint, Some(fore(colour)), "{scheme:?}: {style:?}");
        }
    }
}

#[test]
fn the_palette_names_eleven_colours_in_order() {
    let mut failures = skein_lib::List::with_capacity(2);
    for (scheme, colours) in [
        (
            Scheme::Dark,
            [
                rgb(0x19, 0x18, 0x16),
                rgb(0xe8, 0xe3, 0xda),
                rgb(0x9a, 0x93, 0x88),
                rgb(0x6a, 0x65, 0x5c),
                rgb(0xb1, 0xb9, 0xf9),
                rgb(0x8f, 0xc2, 0x8f),
                rgb(0xf2, 0x8b, 0x82),
                rgb(0xe8, 0xa5, 0x57),
                rgb(0x80, 0xcb, 0xc4),
                rgb(0xd8, 0xa0, 0xdf),
                rgb(0xe3, 0xc2, 0x7a),
            ],
        ),
        (
            Scheme::Light,
            [
                rgb(0xff, 0xfe, 0xfd),
                rgb(0x34, 0x31, 0x2c),
                rgb(0x7a, 0x73, 0x6a),
                rgb(0xb5, 0xae, 0xa3),
                rgb(0xb8, 0x66, 0x4e),
                rgb(0x3f, 0x7d, 0x4e),
                rgb(0xb8, 0x66, 0x4e),
                rgb(0x94, 0x56, 0x0a),
                rgb(0x24, 0x70, 0x6b),
                rgb(0x9c, 0x4a, 0x8c),
                rgb(0x80, 0x60, 0x0f),
            ],
        ),
    ] {
        let [bg, ink, dim, faint, accent, good, alarm, amber, code, keyword, string] = colours;
        let want = [
            ("bg", bg),
            ("ink", ink),
            ("dim", dim),
            ("faint", faint),
            ("accent", accent),
            ("good", good),
            ("alarm", alarm),
            ("amber", amber),
            ("code", code),
            ("keyword", keyword),
            ("string", string),
        ];
        if theme::palette(scheme).as_slice() != want {
            failures.push(scheme).unwrap();
        }
    }
    assert!(failures.is_empty(), "palette rows: {failures:?}");
}

#[test]
fn the_base_leaves_the_terminals_colours_alone() {
    assert_eq!([Scheme::Dark, Scheme::Light].map(|scheme| theme(scheme, None).base), [Paint::NONE, Paint::NONE]);
}

#[test]
fn the_focus_names_only_the_accent_foreground() {
    for (scheme, accent) in [(Scheme::Dark, rgb(0xb1, 0xb9, 0xf9)), (Scheme::Light, rgb(0xb8, 0x66, 0x4e))] {
        let [("bg", bg), ..] = theme::palette(scheme) else { unreachable!("the first colour is the background") };
        for background in [Some(bg), None] {
            assert_eq!(theme(scheme, background).focus, fore(accent), "{scheme:?}, {background:?}");
        }
    }
}

#[expect(clippy::disallowed_types, clippy::float_arithmetic, reason = "WCAG 2 computes fractional sRGB luminance")]
fn relative_luminance(colour: Rgb) -> f64 {
    fn linear(channel: u8) -> f64 {
        let srgb = f64::from(channel) / f64::from(u8::MAX);
        if srgb <= 0.04045 { srgb / 12.92 } else { ((srgb + 0.055) / 1.055).powf(2.4) }
    }
    0.2126 * linear(colour.red) + 0.7152 * linear(colour.green) + 0.0722 * linear(colour.blue)
}

#[expect(clippy::disallowed_types, clippy::float_arithmetic, reason = "WCAG 2 computes fractional contrast")]
fn assert_contrast(scheme: Scheme, bg: Rgb, colours: &[(&str, Rgb)]) {
    // The minimum in temper/docs/design/client/tui/theme.md, section 1.
    const MIN_CONTRAST: f64 = 4.5;
    for &(name, colour) in colours {
        let ink = relative_luminance(colour);
        for (ground, colour) in [("bg", bg), ("band", theme::band(bg)), ("neutral band", theme::neutral_band(scheme))] {
            let paper = relative_luminance(colour);
            let contrast = (ink.max(paper) + 0.05_f64) / (ink.min(paper) + 0.05_f64);
            assert!(contrast >= MIN_CONTRAST, "{scheme:?} {name} against {ground}: {contrast:.2}:1");
        }
    }
}

#[test]
fn the_code_colours_contrast_with_the_ground_and_band() {
    for scheme in [Scheme::Dark, Scheme::Light] {
        let [(_, bg), .., code, keyword, string] = theme::palette(scheme);
        assert_contrast(scheme, bg, &[code, keyword, string]);
    }
}

#[test]
fn amber_contrasts_with_the_ground_and_band() {
    for scheme in [Scheme::Dark, Scheme::Light] {
        let [(_, bg), .., amber, _, _, _] = theme::palette(scheme);
        assert_contrast(scheme, bg, &[amber]);
    }
}

#[test]
fn the_dark_accent_and_alarm_contrast_with_the_ground_and_band() {
    let [(_, bg), _, _, _, accent, _, alarm, ..] = theme::palette(Scheme::Dark);
    assert_contrast(Scheme::Dark, bg, &[accent, alarm]);
    assert!(
        relative_luminance(alarm.1) > relative_luminance(rgb(0xe0, 0x8a, 0x68)),
        "alarm must read lighter than #e08a68"
    );
}

#[test]
fn the_background_luma_chooses_the_scheme() {
    // Grays straddle half of white: 127 * 10_000 = 1_270_000,
    // 128 * 10_000 = 1_280_000; the threshold is 1_275_000.
    // Black, white, two solarized grounds, two theme grounds, two grays.
    const BACKGROUNDS: usize = 8;
    const ROWS: [(Rgb, Scheme); BACKGROUNDS] = [
        (rgb(0, 0, 0), Scheme::Dark),
        (rgb(255, 255, 255), Scheme::Light),
        (rgb(0x00, 0x2b, 0x36), Scheme::Dark),
        (rgb(0xfd, 0xf6, 0xe3), Scheme::Light),
        (rgb(0x19, 0x18, 0x16), Scheme::Dark),
        (rgb(0xff, 0xfe, 0xfd), Scheme::Light),
        (rgb(0x7f, 0x7f, 0x7f), Scheme::Dark),
        (rgb(0x80, 0x80, 0x80), Scheme::Light),
    ];
    const CLASSIFIED: [Scheme; BACKGROUNDS] = [
        Scheme::of_background(ROWS[0].0),
        Scheme::of_background(ROWS[1].0),
        Scheme::of_background(ROWS[2].0),
        Scheme::of_background(ROWS[3].0),
        Scheme::of_background(ROWS[4].0),
        Scheme::of_background(ROWS[5].0),
        Scheme::of_background(ROWS[6].0),
        Scheme::of_background(ROWS[7].0),
    ];
    assert_eq!(CLASSIFIED, ROWS.map(|(_, scheme)| scheme));
}

#[test]
fn the_band_steps_toward_the_ink_and_saturates() {
    assert_eq!(theme::BAND_STEP, 20);
    for (background, expected) in [
        (rgb(0x19, 0x18, 0x16), rgb(0x2d, 0x2c, 0x2a)),
        (rgb(0xff, 0xfe, 0xfd), rgb(0xeb, 0xea, 0xe9)),
        (rgb(0x00, 0x2b, 0x36), rgb(0x14, 0x3f, 0x4a)),
        (rgb(0xff, 0x00, 0x00), rgb(0xff, 0x14, 0x14)),
        (rgb(0x00, 0xff, 0xff), rgb(0x00, 0xeb, 0xeb)),
    ] {
        assert_eq!(theme::band(background), expected, "{background:?}");
    }
}

#[test]
fn a_theme_without_a_background_uses_its_neutral_band() {
    for (scheme, neutral) in [(Scheme::Dark, rgb(0x3a, 0x3a, 0x3a)), (Scheme::Light, rgb(0xee, 0xee, 0xee))] {
        assert_eq!(theme::neutral_band(scheme), neutral, "{scheme:?}");
        assert_eq!(theme(scheme, None).active.back, Some(neutral), "{scheme:?}");
    }
}

#[test]
fn a_theme_choice_prints_reads_and_draws_its_scheme() {
    use theme::{THEME_KEY, ThemeChoice};
    assert_eq!(THEME_KEY, b"theme");
    assert_eq!(ThemeChoice::ALL, [ThemeChoice::Auto, ThemeChoice::Light, ThemeChoice::Dark]);
    for (choice, bytes) in
        [(ThemeChoice::Auto, b"auto".as_slice()), (ThemeChoice::Light, b"light"), (ThemeChoice::Dark, b"dark")]
    {
        assert_eq!(choice.print(), bytes);
        assert_eq!(ThemeChoice::read(bytes), choice);
        for terminal in [None, Some(Scheme::Light), Some(Scheme::Dark)] {
            let expected = match choice {
                ThemeChoice::Auto => terminal.unwrap_or(Scheme::Dark),
                ThemeChoice::Light => Scheme::Light,
                ThemeChoice::Dark => Scheme::Dark,
            };
            assert_eq!(choice.scheme(terminal), expected, "{choice:?}, {terminal:?}");
        }
    }
    for bytes in [b"".as_slice(), b"junk", b"Light", b"dark\n"] {
        assert_eq!(ThemeChoice::read(bytes), ThemeChoice::Auto);
    }
}
