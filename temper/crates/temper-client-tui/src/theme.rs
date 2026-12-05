//! The TUI's two themes (temper/docs/design/client/tui/theme.md and temper/docs/design/client/tui/box.md).
use crate::look;
use alloc::boxed::Box;
use skein_lib::List;
use skein_ui_screen::{Align, Arrange, Border, Glyphs, Mark, Paint, Place, RegionLook, Rgb, StyleLook, Theme};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scheme {
    Dark,
    Light,
}

impl Scheme {
    /// The terminal's background luma (temper/docs/design/client/tui/theme.md).
    #[must_use]
    pub const fn of_background(background: Rgb) -> Self {
        let red = u32::from_be_bytes([0, 0, 0, background.red]);
        let green = u32::from_be_bytes([0, 0, 0, background.green]);
        let blue = u32::from_be_bytes([0, 0, 0, background.blue]);
        // Eight-bit components bound the sum by 2_550_000.
        let luma = red
            .saturating_mul(2126)
            .saturating_add(green.saturating_mul(7152))
            .saturating_add(blue.saturating_mul(722));
        if luma > 1_275_000 { Self::Light } else { Self::Dark }
    }
}

/// The theme kept in the TUI's small store (temper/docs/design/client/tui/theme.md).
pub const THEME_KEY: &[u8] = b"theme";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeChoice {
    Auto,
    Light,
    Dark,
}

impl ThemeChoice {
    pub const ALL: [ThemeChoice; 3] = [ThemeChoice::Auto, ThemeChoice::Light, ThemeChoice::Dark];

    #[must_use]
    pub const fn print(self) -> &'static [u8] {
        match self {
            Self::Auto => b"auto",
            Self::Light => b"light",
            Self::Dark => b"dark",
        }
    }

    #[must_use]
    pub fn read(bytes: &[u8]) -> ThemeChoice {
        if bytes == b"light" {
            Self::Light
        } else if bytes == b"dark" {
            Self::Dark
        } else {
            Self::Auto
        }
    }

    #[must_use]
    pub const fn scheme(self, terminal: Option<Scheme>) -> Scheme {
        match self {
            Self::Auto => match terminal {
                Some(scheme) => scheme,
                None => Scheme::Dark,
            },
            Self::Light => Scheme::Light,
            Self::Dark => Scheme::Dark,
        }
    }
}

const fn rgb(red: u8, green: u8, blue: u8) -> Rgb {
    Rgb { red, green, blue }
}
const fn fore(colour: Rgb) -> Paint {
    Paint { fore: Some(colour), ..Paint::NONE }
}

pub const BAND_STEP: u8 = 20;

/// Move each channel toward the ink, saturating (temper/docs/design/client/tui/theme.md).
#[must_use]
pub const fn band(background: Rgb) -> Rgb {
    match Scheme::of_background(background) {
        Scheme::Dark => Rgb {
            red: background.red.saturating_add(BAND_STEP),
            green: background.green.saturating_add(BAND_STEP),
            blue: background.blue.saturating_add(BAND_STEP),
        },
        Scheme::Light => Rgb {
            red: background.red.saturating_sub(BAND_STEP),
            green: background.green.saturating_sub(BAND_STEP),
            blue: background.blue.saturating_sub(BAND_STEP),
        },
    }
}

/// The neutral band when the terminal did not answer its background.
#[must_use]
pub const fn neutral_band(scheme: Scheme) -> Rgb {
    match scheme {
        Scheme::Dark => rgb(0x3a, 0x3a, 0x3a),
        Scheme::Light => rgb(0xee, 0xee, 0xee),
    }
}

/// The named palette shared by the terminal and its journey pages (temper/docs/design/client/tui/journeys.md, 6.4).
#[must_use]
pub const fn palette(scheme: Scheme) -> [(&'static str, Rgb); 11] {
    const LIGHT_ACCENT: Rgb = rgb(0xb8, 0x66, 0x4e);
    match scheme {
        Scheme::Dark => [
            ("bg", rgb(0x19, 0x18, 0x16)),
            ("ink", rgb(0xe8, 0xe3, 0xda)),
            ("dim", rgb(0x9a, 0x93, 0x88)),
            ("faint", rgb(0x6a, 0x65, 0x5c)),
            ("accent", rgb(0xb1, 0xb9, 0xf9)),
            ("good", rgb(0x8f, 0xc2, 0x8f)),
            ("alarm", rgb(0xf2, 0x8b, 0x82)),
            ("amber", rgb(0xe8, 0xa5, 0x57)),
            ("code", rgb(0x80, 0xcb, 0xc4)),
            ("keyword", rgb(0xd8, 0xa0, 0xdf)),
            ("string", rgb(0xe3, 0xc2, 0x7a)),
        ],
        Scheme::Light => [
            ("bg", rgb(0xff, 0xfe, 0xfd)),
            ("ink", rgb(0x34, 0x31, 0x2c)),
            ("dim", rgb(0x7a, 0x73, 0x6a)),
            ("faint", rgb(0xb5, 0xae, 0xa3)),
            ("accent", LIGHT_ACCENT),
            ("good", rgb(0x3f, 0x7d, 0x4e)),
            ("alarm", LIGHT_ACCENT),
            ("amber", rgb(0x94, 0x56, 0x0a)),
            ("code", rgb(0x24, 0x70, 0x6b)),
            ("keyword", rgb(0x9c, 0x4a, 0x8c)),
            ("string", rgb(0x80, 0x60, 0x0f)),
        ],
    }
}

// Every token starts with the screen's neutral layout, then names only its differences.
fn style(style: skein_ui::Style, paint: Paint) -> StyleLook {
    StyleLook {
        style,
        paint,
        align: Align::Start,
        band: false,
        label: true,
        mark: None,
        described: None,
        option_description_indent: None,
        active_name: None,
        focused_value: None,
        spaced: false,
        pinned: false,
    }
}
fn region(region: skein_ui::Region, place: Place, arrange: Arrange, pad: u16, border: Option<Border>) -> RegionLook {
    RegionLook { region, place, arrange, pad, border, paint: Paint::NONE }
}
#[must_use]
pub fn theme(scheme: Scheme, background: Option<Rgb>) -> Theme {
    let palette = palette(scheme);
    let [_, _, _, (_, faint), (_, accent), ..] = palette;
    let back = match background {
        Some(background) => band(background),
        None => neutral_band(scheme),
    };
    let band_paint = Paint { back: Some(back), ..Paint::NONE };
    let border =
        Border {
            corners: ['╭', '╮', '╰', '╯'], across: '─', down: '│', paint: fore(faint), title: true, sides: true
        };
    Theme {
        base: Paint::NONE,
        focus: fore(accent),
        placeholder: fore(faint),
        active: band_paint,
        heading: Paint { bold: true, ..Paint::NONE },
        strong: Some(look::STRONG),
        emphasis: Some(look::EMPHASIS),
        code: Some(look::CODE),
        block: Some(look::CODE_BLOCK),
        keyword: Some(look::KEYWORD),
        string: Some(look::STRING),
        comment: Some(look::COMMENT),
        added: Some(look::ADDED),
        removed: Some(look::REMOVED),
        link: Some(look::LINK_LABEL),
        quote: Some(look::QUOTE),
        regions: Box::new([
            region(look::HEADER, Place::Top, Arrange::Lines, 1, None),
            region(look::TABS, Place::Top, Arrange::Lines, 1, None),
            region(look::HEADER_LINE, Place::Body, Arrange::Spread, 0, None),
            region(look::SIGN_IN_LINE, Place::Body, Arrange::Spread, 0, None),
            region(look::BOX_ROW, Place::Body, Arrange::Spread, 0, None),
            region(look::TOP, Place::Top, Arrange::Lines, 1, Some(border)),
            region(look::BOTTOM, Place::Bottom, Arrange::Spread, 1, None),
            region(look::SECTIONS, Place::Body, Arrange::Lines, 1, None),
            region(look::POINT_INSET, Place::Body, Arrange::Lines, look::POINT_PAD, None),
            region(look::WORKING, Place::Bottom, Arrange::Lines, 0, None),
            region(look::WAITS_ON, Place::Bottom, Arrange::Lines, 0, None),
            region(look::BOX, Place::Bottom, Arrange::Lines, 0, Some(Border { title: true, sides: false, ..border })),
            region(look::LIST, Place::Bottom, Arrange::Lines, 0, None),
            region(
                look::PANE,
                Place::Side { percent: crate::view::pane::SIDE_PERCENT },
                Arrange::Lines,
                crate::view::pane::SIDE_PAD,
                Some(Border { title: false, sides: false, ..border }),
            ),
        ]),
        styles: styles(scheme, &palette, band_paint),
        glyphs: Glyphs { focus: '❯', mask: '•' },
    }
}

fn styles(scheme: Scheme, palette: &[(&str, Rgb); 11], band_paint: Paint) -> Box<[StyleLook]> {
    let common = common_styles(palette, band_paint);
    let markdown = markdown_styles(palette);
    let copy = copy_styles(palette);
    let launchpad = launchpad_styles(palette);
    let ways = way_styles(scheme);
    let output = output_styles(palette);
    let thinking = thinking_styles(palette);
    let groups = [common.as_slice(), &markdown, &copy, &launchpad, &ways, &output, &thinking];
    let mut count = 0_usize;
    for group in groups {
        count = count.saturating_add(group.len());
    }
    let mut styles = List::allocated(u32::try_from(count).expect("the theme's token count fits u32"));
    for group in groups {
        for &row in group {
            styles.push(row).expect("room for every token in the theme");
        }
    }
    styles.into_boxed()
}

fn common_styles(palette: &[(&str, Rgb); 11], band_paint: Paint) -> [StyleLook; 43] {
    let &[_, _, (_, dim), (_, faint), (_, accent), (_, good), (_, alarm), (_, amber), ..] = palette;
    let star = Some(Mark { glyph: '✦', paint: fore(accent), gap: 1 });
    let bold = Paint { bold: true, ..Paint::NONE };
    [
        style(look::STRONG, bold),
        style(look::EMPHASIS, Paint { italic: true, ..Paint::NONE }),
        style(look::TITLE, Paint { bold: true, ..fore(accent) }),
        style(look::HINT, fore(dim)),
        style(look::WARN, fore(amber)),
        style(look::LIVE, fore(good)),
        style(look::WAITING, fore(dim)),
        style(look::DOWN, fore(alarm)),
        style(look::REFUSED, fore(alarm)),
        style(look::NAME, bold),
        style(look::FAINT, fore(faint)),
        StyleLook { align: Align::End, ..style(look::ADDRESS, fore(dim)) },
        StyleLook { align: Align::End, ..style(look::BYLINE, fore(dim)) },
        style(look::HEAD, bold),
        style(look::SIGNAL, fore(accent)),
        StyleLook {
            band: true,
            pinned: true,
            mark: Some(Mark { glyph: '❯', paint: Paint { bold: true, ..fore(accent) }, gap: 1 }),
            ..style(look::SAID, band_paint)
        },
        StyleLook { mark: star, ..style(look::AGENT, Paint::NONE) },
        StyleLook { mark: Some(Mark { glyph: '▸', paint: fore(dim), gap: 1 }), ..style(look::RUN, fore(dim)) },
        StyleLook { mark: Some(Mark { glyph: ' ', paint: fore(dim), gap: 1 }), ..style(look::RUN_OFF, fore(dim)) },
        style(look::RUN_FAILED, fore(alarm)),
        StyleLook { mark: Some(Mark { glyph: '└', paint: fore(faint), gap: 2 }), ..style(look::RESULT, Paint::NONE) },
        style(look::RUNNING, fore(dim)),
        style(look::END, Paint { reverse: true, ..Paint::NONE }),
        StyleLook { label: false, focused_value: Some(Paint::NONE), ..style(look::FIELD, Paint::NONE) },
        style(look::LIST_HEAD, bold),
        style(look::WHY, fore(accent)),
        style(look::NEED_PATH, fore(accent)),
        StyleLook { described: Some(fore(dim)), ..style(look::OPTION, bold) },
        StyleLook { described: Some(fore(dim)), option_description_indent: Some(5), ..style(look::OFFER, bold) },
        StyleLook { described: Some(fore(dim)), active_name: Some(Paint::NONE), ..style(look::COMMAND, bold) },
        style(look::NOTE, fore(dim)),
        StyleLook { spaced: true, ..style(look::SPACED, Paint::NONE) },
        StyleLook {
            mark: Some(Mark { glyph: '✓', paint: fore(good), gap: 1 }), ..style(look::STEP_DONE, Paint::NONE)
        },
        StyleLook {
            mark: Some(Mark { glyph: '▸', paint: fore(accent), gap: 1 }),
            ..style(look::BOX_STEP, Paint::NONE)
        },
        StyleLook { mark: Some(Mark { glyph: '▸', paint: fore(accent), gap: 1 }), ..style(look::STEP_NOW, bold) },
        StyleLook {
            mark: Some(Mark { glyph: '·', paint: fore(faint), gap: 1 }), ..style(look::STEP_AHEAD, fore(dim))
        },
        style(look::MARK_CYAN, fore(rgb(0x00, 0xc4, 0xfe))),
        style(look::MARK_BLUE, fore(rgb(0x1b, 0x76, 0xfd))),
        style(look::MARK_VIOLET, fore(rgb(0x8e, 0x2c, 0xf8))),
        StyleLook {
            mark: Some(Mark { glyph: '•', paint: fore(faint), gap: 1 }), ..style(look::BULLETS, Paint::NONE)
        },
        StyleLook { mark: Some(Mark { glyph: ' ', paint: Paint::NONE, gap: 1 }), ..style(look::ROWS, Paint::NONE) },
        StyleLook {
            band: true,
            mark: Some(Mark { glyph: '❯', paint: fore(accent), gap: 1 }),
            ..style(look::PICKED, Paint { fore: Some(accent), ..band_paint })
        },
        StyleLook { align: Align::End, ..style(look::RULE_TITLE, Paint::NONE) },
    ]
}

fn markdown_styles(palette: &[(&str, Rgb); 11]) -> [StyleLook; 9] {
    let &[_, _, (_, dim), (_, faint), (_, accent), (_, good), (_, alarm), _, (_, code), (_, keyword), (_, string)] =
        palette;
    [
        style(look::CODE, fore(code)),
        StyleLook {
            mark: Some(Mark { glyph: '▎', paint: fore(faint), gap: 0 }),
            ..style(look::CODE_BLOCK, Paint::NONE)
        },
        style(look::KEYWORD, fore(keyword)),
        style(look::STRING, fore(string)),
        style(look::COMMENT, Paint { italic: true, ..fore(dim) }),
        style(look::ADDED, fore(good)),
        style(look::REMOVED, fore(alarm)),
        StyleLook {
            described: Some(fore(faint)),
            ..style(look::LINK_LABEL, Paint { underline: true, ..fore(accent) })
        },
        StyleLook {
            mark: Some(Mark { glyph: '▎', paint: fore(faint), gap: 1 }),
            ..style(look::QUOTE, Paint { italic: true, ..Paint::NONE })
        },
    ]
}

fn copy_styles(palette: &[(&str, Rgb); 11]) -> [StyleLook; 2] {
    let &[_, _, _, (_, faint), (_, accent), ..] = palette;
    [style(look::HUNK_RULE, fore(faint)), style(look::TURN_MARK, fore(accent))]
}

fn launchpad_styles(palette: &[(&str, Rgb); 11]) -> [StyleLook; 14] {
    let &[_, _, (_, dim), (_, faint), (_, accent), (_, good), (_, alarm), (_, amber), ..] = palette;
    [
        style(look::TAB, fore(dim)),
        style(look::TAB_OPEN, Paint { bold: true, ..fore(accent) }),
        style(look::TAB_COUNT, fore(accent)),
        style(look::TAB_OVERDUE, fore(alarm)),
        style(look::CHAT_WAITING, fore(accent)),
        style(look::CHAT_WORKING, fore(good)),
        style(look::CHAT_IDLE, fore(dim)),
        style(look::CHAT_CLOSED, fore(faint)),
        style(look::NEED_QUESTION, fore(accent)),
        style(look::NEED_MONEY, fore(amber)),
        style(look::NEED_SIGN_OFF, fore(good)),
        style(look::NEED_OTHER, fore(dim)),
        style(look::HEADLINE, Paint { bold: true, ..Paint::NONE }),
        StyleLook { mark: Some(Mark { glyph: '•', paint: fore(dim), gap: 1 }), ..style(look::POINTS, Paint::NONE) },
    ]
}

fn way_styles(scheme: Scheme) -> [StyleLook; 6] {
    let [one, two, three, four, five, six] = match scheme {
        Scheme::Dark => [
            rgb(0xa9, 0xc8, 0xff),
            rgb(0xcb, 0xbd, 0xfd),
            rgb(0xcb, 0xd5, 0xe1),
            rgb(0x99, 0xf6, 0xe4),
            rgb(0xfc, 0xd3, 0x4d),
            rgb(0xf9, 0xa8, 0xd4),
        ],
        Scheme::Light => [
            rgb(0x1e, 0x40, 0xaf),
            rgb(0x5b, 0x34, 0xc9),
            rgb(0x33, 0x41, 0x55),
            rgb(0x0f, 0x76, 0x6e),
            rgb(0x92, 0x40, 0x0e),
            rgb(0x9d, 0x17, 0x4d),
        ],
    };
    [
        style(look::WAY_1, fore(one)),
        style(look::WAY_2, fore(two)),
        style(look::WAY_3, fore(three)),
        style(look::WAY_4, fore(four)),
        style(look::WAY_5, fore(five)),
        style(look::WAY_6, fore(six)),
    ]
}

fn thinking_styles(palette: &[(&str, Rgb); 11]) -> [StyleLook; 2] {
    let &[_, _, (_, dim), (_, faint), ..] = palette;
    [
        style(look::THINKING, Paint { italic: true, ..fore(faint) }),
        StyleLook {
            mark: Some(Mark { glyph: '∴', paint: fore(dim), gap: 1 }),
            ..style(look::THINKING_MARK, Paint::NONE)
        },
    ]
}

fn output_styles(palette: &[(&str, Rgb); 11]) -> [StyleLook; 3] {
    use temper_client_view_words::look as job;
    let &[_, _, (_, dim), _, _, _, (_, alarm), ..] = palette;
    [
        style(job::OUTPUT_STDERR, Paint { underline: true, ..fore(alarm) }),
        style(job::OUTPUT_GAP, fore(dim)),
        style(job::OUTPUT_END, fore(dim)),
    ]
}
