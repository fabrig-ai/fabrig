//! The TUI's look names (temper/docs/design/client/tui/theme.md and temper/docs/design/client/tui/box.md).
use skein_lib::Token;
use skein_ui::{Owner, Region, Style, look::Names};

pub const OWNER: Owner = Owner { number: 65_538 };
pub const TOP: Region = Region { owner: OWNER, number: 0 };
pub const BOTTOM: Region = Region { owner: OWNER, number: 1 };
pub const SECTIONS: Region = Region { owner: OWNER, number: 2 };
pub const WORKING: Region = Region { owner: OWNER, number: 3 };
pub const BOX: Region = Region { owner: OWNER, number: 4 };
pub const LIST: Region = Region { owner: OWNER, number: 5 };
pub const PANE: Region = Region { owner: OWNER, number: 6 };
pub const HEADER: Region = Region { owner: OWNER, number: 7 };
pub(crate) const HEADER_LINE: Region = Region { owner: OWNER, number: 8 };
/// Sign-in's place and address each keep one clipped row.
pub(crate) const SIGN_IN_LINE: Region = Region { owner: OWNER, number: 9 };
/// The welcome's startup row keeps one line, even before any link is available.
pub(crate) const BOX_ROW: Region = Region { owner: OWNER, number: 10 };
pub const TITLE: Style = Style { owner: OWNER, token: 0 };
pub const HINT: Style = Style { owner: OWNER, token: 1 };
pub const LIVE: Style = Style { owner: OWNER, token: 2 };
pub const WAITING: Style = Style { owner: OWNER, token: 3 };
pub const DOWN: Style = Style { owner: OWNER, token: 4 };
pub const REFUSED: Style = Style { owner: OWNER, token: 5 };
pub const NAME: Style = Style { owner: OWNER, token: 6 };
pub const FAINT: Style = Style { owner: OWNER, token: 7 };
pub const ADDRESS: Style = Style { owner: OWNER, token: 8 };
pub const BYLINE: Style = Style { owner: OWNER, token: 9 };
pub const HEAD: Style = Style { owner: OWNER, token: 10 };
pub const SIGNAL: Style = Style { owner: OWNER, token: 11 };
pub const SAID: Style = Style { owner: OWNER, token: 12 };
pub const AGENT: Style = Style { owner: OWNER, token: 13 };
pub const RUN: Style = Style { owner: OWNER, token: 14 };
pub const RUN_FAILED: Style = Style { owner: OWNER, token: 15 };
pub const RESULT: Style = Style { owner: OWNER, token: 16 };
pub const RUNNING: Style = Style { owner: OWNER, token: 17 };
pub const END: Style = Style { owner: OWNER, token: 18 };
pub const FIELD: Style = Style { owner: OWNER, token: 19 };
pub const LIST_HEAD: Style = Style { owner: OWNER, token: 20 };
pub const OPTION: Style = Style { owner: OWNER, token: 21 };
pub const NOTE: Style = Style { owner: OWNER, token: 22 };
pub const SPACED: Style = Style { owner: OWNER, token: 23 };
/// Command names use plain weight while active, with descriptions kept in their own paint.
pub const COMMAND: Style = Style { owner: OWNER, token: 24 };
pub const BULLETS: Style = Style { owner: OWNER, token: 25 };
pub const ROWS: Style = Style { owner: OWNER, token: 26 };
pub const PICKED: Style = Style { owner: OWNER, token: 27 };
pub const RULE_TITLE: Style = Style { owner: OWNER, token: 28 };
pub const STEP_DONE: Style = Style { owner: OWNER, token: 29 };
pub const STEP_NOW: Style = Style { owner: OWNER, token: 30 };
pub const STEP_AHEAD: Style = Style { owner: OWNER, token: 31 };
pub const MARK_CYAN: Style = Style { owner: OWNER, token: 32 };
pub const MARK_BLUE: Style = Style { owner: OWNER, token: 33 };
pub const WHY: Style = Style { owner: OWNER, token: 34 };
pub const MARK_VIOLET: Style = Style { owner: OWNER, token: 35 };
/// The same mark as `STEP_NOW`, with bold confined to the step's words.
pub(crate) const BOX_STEP: Style = Style { owner: OWNER, token: 36 };
pub const RUN_OFF: Style = Style { owner: OWNER, token: 37 };
pub const OFFER: Style = Style { owner: OWNER, token: 38 };
pub const STRONG: Style = Style { owner: OWNER, token: 39 };
pub const EMPHASIS: Style = Style { owner: OWNER, token: 40 };
pub const NEED_PATH: Style = Style { owner: OWNER, token: 41 };
pub const CODE: Style = Style { owner: OWNER, token: 42 };
pub const CODE_BLOCK: Style = Style { owner: OWNER, token: 43 };
pub const KEYWORD: Style = Style { owner: OWNER, token: 44 };
pub const STRING: Style = Style { owner: OWNER, token: 45 };
pub const COMMENT: Style = Style { owner: OWNER, token: 46 };
pub const ADDED: Style = Style { owner: OWNER, token: 47 };
pub const REMOVED: Style = Style { owner: OWNER, token: 48 };
pub const LINK_LABEL: Style = Style { owner: OWNER, token: 49 };
pub const QUOTE: Style = Style { owner: OWNER, token: 50 };
pub const HUNK_RULE: Style = Style { owner: OWNER, token: 51 };
pub const TURN_MARK: Style = Style { owner: OWNER, token: 52 };
pub const TABS: Region = Region { owner: OWNER, number: 11 };
pub const TAB: Style = Style { owner: OWNER, token: 53 };
pub const TAB_OPEN: Style = Style { owner: OWNER, token: 54 };
pub const TAB_COUNT: Style = Style { owner: OWNER, token: 55 };
pub const TAB_OVERDUE: Style = Style { owner: OWNER, token: 56 };
pub const CHAT_WAITING: Style = Style { owner: OWNER, token: 57 };
pub const CHAT_WORKING: Style = Style { owner: OWNER, token: 58 };
pub const CHAT_IDLE: Style = Style { owner: OWNER, token: 59 };
pub const CHAT_CLOSED: Style = Style { owner: OWNER, token: 60 };
pub const NEED_QUESTION: Style = Style { owner: OWNER, token: 61 };
pub const NEED_MONEY: Style = Style { owner: OWNER, token: 62 };
pub const NEED_SIGN_OFF: Style = Style { owner: OWNER, token: 63 };
pub const NEED_OTHER: Style = Style { owner: OWNER, token: 64 };
pub const HEADLINE: Style = Style { owner: OWNER, token: 65 };
pub const POINTS: Style = Style { owner: OWNER, token: 66 };
pub const WAY_1: Style = Style { owner: OWNER, token: 67 };
pub const WAY_2: Style = Style { owner: OWNER, token: 68 };
pub const WAY_3: Style = Style { owner: OWNER, token: 69 };
pub const WAY_4: Style = Style { owner: OWNER, token: 70 };
pub const WAY_5: Style = Style { owner: OWNER, token: 71 };
pub const WAY_6: Style = Style { owner: OWNER, token: 72 };
pub const WARN: Style = Style { owner: OWNER, token: 73 };
pub const THINKING: Style = Style { owner: OWNER, token: 74 };
pub(crate) const THINKING_MARK: Style = Style { owner: OWNER, token: 75 };
pub(crate) const POINT_INSET: Region = Region { owner: OWNER, number: 12 };
pub const WAITS_ON: Region = Region { owner: OWNER, number: 13 };
/// The points' inset inside `tui-sections`, in addition to the list mark and its gap.
pub(crate) const POINT_PAD: u16 = 1;
pub const NAMES: Names<'static> = Names {
    owner: OWNER,
    prefix: b"tui",
    styles: &[
        b"tui-title",
        b"tui-hint",
        b"tui-live",
        b"tui-waiting",
        b"tui-down",
        b"tui-refused",
        b"tui-name",
        b"tui-faint",
        b"tui-address",
        b"tui-byline",
        b"tui-head",
        b"tui-signal",
        b"tui-said",
        b"tui-agent",
        b"tui-run",
        b"tui-run-failed",
        b"tui-result",
        b"tui-running",
        b"tui-end",
        b"tui-field",
        b"tui-list-head",
        b"tui-option",
        b"tui-note",
        b"tui-spaced",
        b"tui-command",
        b"tui-bullets",
        b"tui-rows",
        b"tui-picked",
        b"tui-rule-title",
        b"tui-step-done",
        b"tui-step-now",
        b"tui-step-ahead",
        b"tui-mark-cyan",
        b"tui-mark-blue",
        b"tui-why",
        b"tui-mark-violet",
        b"tui-box-step",
        b"tui-run-off",
        b"tui-offer",
        b"tui-strong",
        b"tui-emphasis",
        b"tui-path",
        b"tui-code",
        b"tui-code-block",
        b"tui-keyword",
        b"tui-string",
        b"tui-comment",
        b"tui-added",
        b"tui-removed",
        b"tui-link",
        b"tui-quote",
        b"tui-hunk-rule",
        b"tui-turn-mark",
        b"tui-tab",
        b"tui-tab-open",
        b"tui-tab-count",
        b"tui-tab-overdue",
        b"tui-chat-waiting",
        b"tui-chat-working",
        b"tui-chat-idle",
        b"tui-chat-closed",
        b"tui-need-question",
        b"tui-need-money",
        b"tui-need-sign-off",
        b"tui-need-other",
        b"tui-headline",
        b"tui-points",
        b"tui-way-1",
        b"tui-way-2",
        b"tui-way-3",
        b"tui-way-4",
        b"tui-way-5",
        b"tui-way-6",
        b"tui-warn",
        b"tui-thinking",
        b"tui-thinking-mark",
    ],
    regions: &[
        b"tui-top",
        b"tui-bottom",
        b"tui-sections",
        b"tui-working",
        b"tui-box",
        b"tui-list",
        b"tui-pane",
        b"tui-header",
        b"tui-header-line",
        b"tui-sign-in-line",
        b"tui-box-row",
        b"tui-tabs",
        b"tui-point-inset",
        b"tui-waits-on",
    ],
};
/// The link field's binding token under OWNER.
pub const LINK: Token = Token::new(1);
/// The named sign-in screen's button, in the screen's default button look.
pub const ASK_AGAIN: Token = Token::new(2);
pub const TYPE_CODE: Token = Token::new(3);
