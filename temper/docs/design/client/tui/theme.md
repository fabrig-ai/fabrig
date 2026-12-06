# The TUI's theme

- **Two themes,** dark and light, `skein_ui_screen::Theme`s that
  `temper-client-tui` gives by its `Scheme` (`Dark`, `Light`), whole
  (skein's `ui/screen.md`, section 3), from the browser's chat terminal
  (`../web/look.md`, *A chat's terminal*) and the palette its
  stylesheet, `temper.css`, holds there, but for the dark theme's
  accent and alarm and the code colours, the TUI's own (section 1).

## 1. The terminal's own colours.

- **The terminal's own colours.** The base is the terminal's defaults: a
  paint with no colour, which skein draws as SGR 39 and 49 (skein's
  `ui/screen.md`, sections 3 and 7), so that the terminal's ground and
  body text show through and the TUI paints only its accents, as Claude
  Code does. No region names a background, and one paint does: the band
  under the person's words, a list's active item and the launchpad's
  picked row, on every terminal (*The band*, below). The palette:

  | Colour | Dark | Light | What it paints |
  |---|---|---|---|
  | bg | `#191816` | `#fffefd` | nothing on a terminal: the stand-in for its default background on a journey's page (`journeys.md`, 6.4) |
  | ink | `#e8e3da` | `#34312c` | nothing on a terminal: the stand-in for its default text there |
  | dim | `#9a9388` | `#7a736a` | the hints, "Connecting", the sign-in's progress, the address, the byline, a run's line, the working row's words, an option's words, the notes |
  | faint | `#6a655c` | `#b5aea3` | the border and the rules, the placeholder, the separator " · " |
  | accent | `#b1b9f9` | `#b8664e` | the title, the focus and the picked row, "✦", what needs the person, the mark before the person's words |
  | good | `#8fc28f` | `#3f7d4e` | "Live" |
  | alarm | `#f28b82` | `#b8664e` | "Offline", "Signed out", "Out of date", "Refused", a refusal, a failed run |
  | amber | `#e8a557` | `#94560a` | a need for money's "$" on the launchpad |
  | code | `#80cbc4` | `#24706b` | inline code in the agents' Markdown |
  | keyword | `#d8a0df` | `#9c4a8c` | a code block's keywords |
  | string | `#e3c27a` | `#80600f` | a code block's strings |

  `theme::palette` gives the colours by these names, in the table's
  order, so that a colour two names share, the light theme's accent
  and alarm, is named by the first, accent, on a journey's page
  (`journeys.md`, 6.4).

  The terminal's `--line` is left out: a border's glyphs in it would
  barely show, and so is its `--sel`: the band is the terminal's own
  ground, moved, or the theme's neutral band (below). Beside the palette, the mark's three brand
  colours, the same in both themes: cyan `#00C4FE`, blue `#1B76FD` and
  violet `#8E2CF8` (`pages/README.md`, 3).
- **The dark theme's accent and alarm,** the user's request of
  2026-12-02: the browser terminal's salmon, `#e08a68`, read poorly as
  the focus, worst on the band, and as much in the TUI's other parts.
  The accent is the light blue-grey Claude Code's dark theme draws its
  selected item in; the alarm, a warm red lighter than `#e08a68`, keeps
  what is wrong apart from the focus. Each reads at a contrast of at
  least 4.5:1, WCAG 2's ratio `(L1 + 0.05) / (L2 + 0.05)` of the two
  colours' relative luminances, against the dark `bg`, against its
  band, `theme::band` of it, and against the dark neutral band
  (section 2, *The band*): the accent 6.0 and the alarm 4.8 there. The light theme,
  which drew no complaint, keeps `#b8664e` for both, as the browser
  does: two names, one colour.
- **The code colours,** the user's request of 2026-12-04, as Claude
  Code and Codex colour the Markdown the agents write: inline code in a
  soft teal, a colour of its own, since the dark accent is already
  Claude Code's code periwinkle; a code block's keywords in a soft
  violet and its strings in a soft gold, hues apart from the accent,
  good and alarm, so that code reads as neither the focus, "Live" nor
  what is wrong. A comment takes the dim colour, a diff's lines good and
  alarm. Each of the three reads at least 4.5:1, as the dark accent
  does, against its theme's `bg`, its band and its neutral band, in
  both themes, the light ones darker for it: on the neutral band, dark
  6.1, 5.4 and 6.6, light 5.0, 4.8 and 5.0.
- **The amber,** the user's request of 2026-12-05, which marks each
  kind of need in a colour of its own on the launchpad (`pages/launchpad.md`,
  5): a warm amber for money, a hue apart from the accent, good and
  alarm, which the other kinds take, and from the code colours, so that
  "$" reads as none of them. It reads at least 4.5:1 against its
  theme's `bg`, its band and its neutral band, as the code colours do:
  dark 8.4, 6.6 and 5.4, light 5.8, 4.9 and 5.0.
- **The tab row and the states,** the same request: each new paint of
  the launchpad's is a token of its own (section 2, *Its tokens*), so
  that each changes alone, though most take a colour another token
  takes. In the light theme the alarm is the accent (above), so Needs
  you's count reads the same there whether or not a need is overdue:
  the palette stays as it is, and the overdue count keeps a token of its
  own for the day it changes (the user, 2026-12-05).
- **The ways' colours,** the user's request of 2026-12-05: a piece's
  tag on the launchpad's Status tab (`pages/launchpad.md`, 3, *Your work in
  flight*) takes the colour of its way's place in the project's offer,
  the words' colours of Work's tag table (`../pages/work.md`, 1, *A line
  in flight*), its Night words in the dark theme and its Day words in
  the light, with no ground, so that a way reads in the colour the web
  gives it. Past six, or no longer offered, a tag is `tui-hint`'s. They
  stand beside the palette, as the mark's colours do:

  | Place | Dark | Light | Token |
  |---|---|---|---|
  | 1 | `#a9c8ff` | `#1e40af` | `tui-way-1` |
  | 2 | `#cbbdfd` | `#5b34c9` | `tui-way-2` |
  | 3 | `#cbd5e1` | `#334155` | `tui-way-3` |
  | 4 | `#99f6e4` | `#0f766e` | `tui-way-4` |
  | 5 | `#fcd34d` | `#92400e` | `tui-way-5` |
  | 6 | `#f9a8d4` | `#9d174d` | `tui-way-6` |

## 2. Palette bands, regions and tokens

- **The band,** `temper_client_tui::theme(scheme, background)`'s, on
  every terminal (the user's request of 2026-12-05, so that the person's
  words stand out as Claude Code and Codex draw a prompt, on a
  background across the row): one paint, meaning one thing everywhere,
  under the person's words, a list's active item and the launchpad's
  picked row.
  - *where the terminal answered its background* at start (OSC 11,
    `Start.background`, `host.md`, 1), that background moved one step toward the
    ink: each of its red, green and blue moved by 20
    (`theme::BAND_STEP`), saturating, toward 255 on a dark ground and
    toward 0 on a light one, the ground's lightness read as the scheme's
    is (`Scheme::of_background`), whatever the theme drawn, so that an
    equal step in lightness keeps the ground's hue.
  - *where it didn't* (emacs vterm never answers, section 4), the
    theme's neutral band, `theme::neutral_band(scheme)`: a grey with no
    hue, `#3a3a3a` in the dark theme and `#eeeeee` in the light one,
    xterm's 256-colour greys 237 and 255, so that a terminal of 256
    colours draws it exactly. The light one lies toward 0 from every
    light ground, as the answered band does there.
  - *Why a neutral grey,* not the palette's `bg` moved one step: that
    is `#2d2c2a`, within 3 of each channel of the browser's `--sel`
    (`#2a2825`), the fixed colour of the user's concern of 2026-11-08
    that made the band conditional, since it reads as black on a dark
    terminal whose ground is not the palette's. `#3a3a3a` lies above
    the common dark grounds, from black through `#282c34` and
    `#2e3440` (a band reads lighter than its ground there), and leaves
    the accent, alarm, amber and code colours at 4.5:1 or more on it
    (section 1); a ground lighter still, `#3f3f3f`, draws it a shade
    darker, never black. The light theme's is neutral for the same
    reasons, and keeps its code colours and amber at 4.5:1 or more.
  - *On it,* the person's words in the terminal's own text colour, the
    full ink, after "❯" in the accent and bold (`tui-said`); the band
    covers their rows alone, across the row (the conversation's width,
    at half the conversation's half), no band row above or below them
    (the user's pick of 2026-12-05: "it saves some space, and it
    basically keeps the current layout"). A list's active item lies on
    it under the focus's mark and paint, and the launchpad's picked row
    under its own (`tui-picked`).
  - *The theme drawn and the terminal's own:* where no answer came, a
    theme drawn against the terminal's scheme (Dark taken on a light
    terminal) lays the terminal's own dark ink on the dark neutral band,
    as every other part of the TUI reads wrong there; `/theme` takes the
    terminal's (`pages/README.md`, 2, *`/theme`*).
- **Its regions,** placed by name (skein's `ui/screen.md`, 5.2):

  | Region | Place | Arranged | Border | Padding | Holds |
  |---|---|---|---|---|---|
  | `tui-header` | top | lines | none | 1 | the header: a blank row, its mark and two lines, a blank row under it (`pages/README.md`, 3) |
  | `tui-top` | top | lines | `╭ ╮ ╰ ╯`, `─`, `│`, faint, its title in it, with sides | 1 | signing in's lines |
  | `tui-tabs` | top | lines | none | 1 | the launchpad's tab row and the rule under its open tab (`pages/launchpad.md`, 1, *The tab row*) |
  | `tui-sections` | body | lines | none | 1 | the launchpad's open tab and notes |
  | `tui-pane` | side, `Side { percent: 50 }` | lines | `│` down, faint, no sides, no title | 1 | an Ask temper chat's document at half (`pages/design-session.md`, 1), or a chat in a copy's changes (`pages/copy.md`, 10) |
  | `tui-working` | bottom | lines | none | 0 | a blank row, then the working row, where no conversation is drawn: an Ask temper chat's document at all (`pages/chat.md`, 1, *The working row*) |
  | `tui-waits-on` | bottom | lines | none | 0 | a chat's waiting row, or its list of what it waits on, just above the box's rule (`pages/waiting.md`, 1 and 2) |
  | `tui-box` | bottom | lines | `─`, faint, no sides: a rule above, its title in it, one below | 0 | the box, and a send's refusal under it; on a chat, the chat's title, drawn in its rule |
  | `tui-list` | bottom | lines | none | 0 | a list in the quiet line's place |
  | `tui-bottom` | bottom | spread | none | 1 | signing in's bottom row; the quiet line |

  A chat's conversation and notes are in the body, unplaced, from the
  row's start, the working row's blank row and row after them, and so
  is its draft at all.
- **Its tokens,** under the TUI's owner, its names' prefix `tui` (skein's
  `ui/README.md`, section 8), each look a paint over the region's and, where
  the table says, an alignment, a band, a mark, a description's paint,
  rows between children or no label (skein's `ui/screen.md`, 3):

  | Token | Paint | Else | Carried by |
  |---|---|---|---|
  | `tui-strong` | bold, no colour | | a strong run |
  | `tui-emphasis` | italic, no colour | | an emphasis run |
  | `tui-title` | accent, bold | | "temper" in signing in's title |
  | `tui-mark-cyan` | `#00C4FE`, both themes | | the mark's cyan cells (`pages/README.md`, 3) |
  | `tui-mark-blue` | `#1B76FD`, both themes | | the mark's blue cells |
  | `tui-mark-violet` | `#8E2CF8`, both themes | | the mark's violet cells |
  | `tui-hint` | dim | | hints, the quiet line's words; the header's build and place; on the launchpad "Tab switches", a row's time, a need's "asked AGO", a role's areas and line, a piece's "N of M" and its tag past six or no longer offered, the lines "↑ N more" and "↓ N more" and the keys after them, "/needs", a row's keys, "Enter opens · r rename · d close · ? keys", and the box's words while its list holds the focus; the keys screen's words (`pages/keys.md`, 5 and 6); the chat's number; a delegate's start and end words and its ended state in a chat, and the waiting row's "◷", words, state, time and hint, and its list's states, times and tags with no way (`pages/waiting.md`); "talking with " in a talk's rule; in a printed view, code's mark and words, a way's line and " · now", a card's `who`, "Drawing ADDRESS…"; the launchpad's "Reading PROJECT…" and "Reading PROJECT's brief…" (`pages/launchpad.md`, 2 and 3); the working row's " · Esc stops it" and " · Esc folds the pane"; a turn's time in the conversation, "Worked for TIME · HH:MM" (`pages/chat.md`, 1, *a turn's time*) |
  | `tui-live` | good | | "Live" |
  | `tui-waiting` | dim | | "Connecting", the sign-in's progress |
  | `tui-down` | alarm | | "Offline" and why (`pages/README.md`, *The link's state*), "Signed out", "Out of date", "Refused" |
  | `tui-refused` | alarm | | a refusal |
  | `tui-name` | bold | | "temper" and "temper box" in the header; the project's name, a role's name on the launchpad's Team, a chat's heading; a printed way's or card's name; an ended run's counts, and a shown call's tool (`pages/chat.md`, 1) |
  | `tui-faint` | faint | | " · " in a title and the header, and before a delegate's state on its end line, its waiting row and its list; a printed branch's bar `┃`; the "└" before a run's call under way; a command of the list whose name the box's words don't begin, name and words (`pages/README.md`, 2, *The list*) |
  | `tui-address` | dim | aligned to the end | the place in the rule above the box |
  | `tui-byline` | dim | aligned to the end | "Written by the status agent at HH:MM" |
  | `tui-headline` | bold | | the Status tab's headline on the launchpad (`pages/launchpad.md`, 3) |
  | `tui-points` | none | the mark `•`, dim, one column in, its words a space after it and wrapping under them | the group of the Status tab's points, each an item |
  | `tui-way-1` to `tui-way-6` | the way's colour of its place (section 1, *The ways' colours*) | | a piece's tag on the Status tab; a delegate's tag on a chat's list of what it waits on (`pages/waiting.md`, 2) |
  | `tui-head` | bold | | the launchpad's "Open", "Closed" and "Your work in flight"; the keys screen's "Keys" and its groups' heads (`pages/keys.md`, 6); a printed proposal's "Before" and "After" |
  | `tui-signal` | accent | | the quiet line's count of what needs the person, a need's "overdue" on the launchpad, "Proposal"; a printed person's ring `○`; a draft's section's "new"; the working row's mark, "✦" or a frame of it (`pages/chat.md`, 1, *Its mark moves*) |
| `tui-why` | accent | | a walked need's reason line (`pages/launchpad.md`, 6) |
  | `tui-said` | the band | a band; the mark `❯`, accent, bold; pinned (skein's `ui/screen.md`, 3), so that the last prompt above the window holds the conversation's top row (`pages/chat.md`, 1, *The prompt pinned*) | the person's words |
  | `tui-agent` | none | the mark `✦`, accent | the agent's texts, a delegate's words, its start and end lines, a proposal's card |
  | `tui-run` | dim | the mark `▸`, dim | a run's line and its call under way; a shown call and its result |
  | `tui-run-off` | dim | the mark " ", a space | a run's line, or a shown call under way, while its mark blinks off |
  | `tui-run-failed` | alarm | | a failed run's description; a shown failed call's result |
  | `tui-result` | none | the mark `└`, faint, with a gap of two columns, so that every row of the item stands three columns after the mark's own (skein's `ui/screen.md`, 3, *a mark*) | a shown call's result (`pages/chat.md`, 1, *Every call shown*) |
  | `tui-running` | dim | | the working row's "Working" and its time, and a chat's waiting words, after the row's mark and a space |
  | `tui-thinking` | faint, italic | | a turn's thinking in the conversation, after its "∴" (`pages/thinking.md`, 1) |
  | `tui-warn` | amber | | a run end's line while its runs can't start, "⚠ Couldn't start its run · trying again …" (`pages/run-end.md`, 1) |
  | `tui-end` | reverse | | the end of the words being written |
  | `tui-field` | none | no label; focused, its value and caret in no paint (`focused_value`) | the box's text area, and a chat's name renamed on its launchpad row (`pages/keys.md`, 4) |
  | `tui-list-head` | bold | | a list's head |
  | `tui-option` | bold | its description dim | a list choice: its name, and its words as its description |
  | `tui-command` | bold | active name plain; its description dim | a command: its name, and its words as its description |
  | `tui-note` | dim | | a note |
  | `tui-spaced` | none | a blank row between two children | the parts of the launchpad's open tab: Chats' open and closed, Needs you's rows and the other projects' line, the Status tab's headline, its points with their byline, and its work (`pages/launchpad.md`, 1); the conversation's entries; an agent's text's blocks, on its `tui-bullets` group (`pages/chat.md`, 1, *Its blocks stand apart*) |
  | `tui-bullets` | none | the mark `•`, faint | the group around an agent's text's Markdown blocks, and around the document pane's sections (`pages/design-session.md`, 1) |
  | `tui-rows` | none | the mark " ", a space | the rows of the launchpad's open tab |
  | `tui-picked` | accent, over the band | a band; the mark `❯`, accent | the row picked in the launchpad's list (`pages/launchpad.md`, 7, *The list*): its title and time; its state and a need's mark keep their own paints |
  | `tui-tab` | dim | | a tab's name and count on the launchpad's tab row, but the open tab's (`pages/launchpad.md`, 1, *The tab row*) |
  | `tui-tab-open` | accent, bold | | the open tab's name and count, and the rule `─` under them |
  | `tui-tab-count` | accent | | Needs you's count on the tab row, open or not |
  | `tui-tab-overdue` | alarm | | Needs you's count while a need of it is overdue |
  | `tui-chat-waiting` | accent | | a chat's or a piece's state "waiting on you" on the launchpad (`pages/launchpad.md`, 4), and a delegate's on a chat's waiting row and list (`pages/waiting.md`, 3) |
  | `tui-chat-working` | good | | a chat's or a piece's state at work, "Working", and the moving star before it |
  | `tui-chat-idle` | dim | | a chat's or a piece's other state on the launchpad |
  | `tui-chat-closed` | faint | | a closed chat's row on the launchpad: its title, state and time |
  | `tui-need-question` | accent | | a question's mark "?" on the launchpad's Needs you (`pages/launchpad.md`, 5) |
  | `tui-need-money` | amber | | money's mark "$" |
  | `tui-need-sign-off` | good | | a sign-off's mark "✓" |
  | `tui-need-other` | dim | | another kind's mark "•" |
  | `tui-rule-title` | none | aligned to the end | each part of a chat's title in the rule above the box |
  | `tui-code` | code | | inline code (skein's `ui/highlight.md`, 3) |
  | `tui-code-block` | none | the mark `▎`, faint, with no gap | a fenced block of code: the bar before each of its lines |
  | `tui-keyword` | keyword | | a code block's keywords (skein's `ui/highlight.md`, 2) |
  | `tui-string` | string | | a code block's strings |
  | `tui-comment` | dim, italic | | a code block's comments |
  | `tui-added` | good | | a Markdown diff's added lines; in a copy's changes, a diff's added line with its "+", and a count of lines added, "+41" (`pages/copy.md`, 10) |
  | `tui-removed` | alarm | | a Markdown diff's removed lines; in a copy's changes, a diff's removed line with its "−", and a count of lines removed, "−9" |
  | `tui-link` | accent, underlined | its description faint | a link's label; its address after it, faint |
  | `tui-quote` | italic | the mark `▎`, faint, with a gap of one | a quote's words, and the bar before each of its rows |
  | `tui-hunk-rule` | faint | | in a copy's changes, the rule opening a diff's hunk, "─ PATH · line L ───" |
  | `tui-turn-mark` | accent | | in a copy's changes, the "●" before a file the last turn changed |

  The diff's green and red are the palette's good and alarm in both
  themes. The copy's changes use the chat's Markdown diff colours (the
  user's request of 2026-12-05). Each colour has its own token, so either
  changes alone.
- **Inline Markdown,** in both themes, the Markdown the agents write as
  Claude Code and Codex paint it (the user's request of 2026-12-04,
  agreed with its mock on 2026-12-05): the screen takes `tui-strong`
  and `tui-emphasis` for strong and emphasis runs, and `tui-code`,
  `tui-code-block`, `tui-keyword`, `tui-string`, `tui-comment`,
  `tui-added`, `tui-removed`, `tui-link` and `tui-quote` for the rest
  (skein's `ui/highlight.md`, 3), from the theme, not from tokens on
  the text node: the same node can hold a bold label, plain words, an
  italic word and code. Inline code shows no backticks, in the code
  colour; a fenced block stands behind a faint bar, its lines touching
  it, its keywords, strings and comments coloured where skein's lexer
  knows its language and the terminal's own ink where it doesn't; a
  diff's added lines are green and its removed lines red; a link's
  label is in the accent and underlined, its address faint after it; a
  quote's bar is faint and its words italic; a list's bullet is faint
  (`tui-bullets`). The runs keep the colours under them in the
  conversation and the document pane alike (skein's `ui/screen.md`, 3
  and 5.3). A terminal that ignores italic or underline shows the words
  plain, with no added marks.
  - *A bar, not a band:* a block stands behind its bar, never on the
    band (*The band*), since the band is the person's words' and a
    list's active item's, and a block on it would read as the person's.
- **Its headings,** the user's request of 2026-12-02: the theme's
  heading paint (skein's `ui/screen.md`, 3) is bold, with no colour, in
  both themes and at every level, and the screen lays a heading as its
  words alone, without the `#`s (skein's `ui/screen.md`, 5.3), which counted
  the TUI's level, two below the text's (`markdown::read`'s base of 2):
  an agent's `##` drew `####`. The paint is the theme's own, apart from
  `tui-name` and `tui-head`, which the TUI's own words carry, and from
  `tui-title`'s accent, so each changes alone. It lies on an agent's
  texts' headings (`pages/chat.md`, 1, *the agent's texts*), a draft's
  in the pane, with the "new" after one, accent and bold
  (`pages/design-session.md`, 1, *"new"*), and the sign-in's first line
  (`pages/sign-in.md`); a region's title, in its border, keeps its own
  token alone (`tui-title`, `tui-rule-title`).

## 3. Focus, selection and glyphs

- **Its glyphs, its focus and the active choice:** `❯` the focus mark,
  `•` the mask. The focus is shown by the mark and the accent, the
  focus's paint the accent's foreground with no background of its own,
  as Claude Code shows it; in a spread row, which keeps no focus
  columns, the accent alone. The box's words and its caret's cell are
  the terminal's own ink: `tui-field` names a focused value's paint of
  none (skein's `ui/screen.md`, section 3, `focused_value`), so the
  accent lies on its "❯" alone (the user's request of 2026-11-09); the
  sign-in's link field keeps the focus's paint. The active choice of a list is shown as
  skein lays it (`skein/docs/design/ui/screen.md`, 5.3): the focus's mark and paint over
  the active paint, the theme's band across the list (*The band*).
  Command names use
  `active_name: Some(Paint::NONE)` (skein's `ui/screen.md`, 3), so the
  active command name is plain and inactive names are bold in both schemes.
  Descriptions stay plain; question choices keep their bold names. Reverse video is
  the fallback should the mark and the accent not show the focus
  (`../README.md`, section 5).

## 4. Choosing the theme and colour depth

- **The scheme,** the terminal's word, dark or light, found before
  `Start`, which carries it, or none (`host.md`, 1): from `COLORFGBG` where its
  last field, the background the
  terminal declares, is a number, light for 7 or 15 and dark for any
  other, read by the binary; else from the terminal's own background,
  asked at start (skein's `ui/terminal.md`, section 1) and waited for at
  most 200 ms, `limits::BACKGROUND` (`README.md`, 4): light where
  `Scheme::of_background` finds the answer light, its luma `2126 R +
  7152 G + 722 B` above 1,275,000, half of white's, else dark; with no
  answer within the wait, none (emacs vterm never answers). The
  background is asked whatever
  `COLORFGBG` says, for the band (*The band*), and `Start` carries the
  answer, or none. The answer is never read as a key, and
  a recording keeps the scheme, or none, and the answer among its
  start's facts (`journeys.md`, 3.2).
- **The theme chosen,** the user's request of 2026-11-09:
  `temper_client_tui::ThemeChoice`, `Auto`, `Light` or `Dark`. Auto,
  the default, draws in the terminal's scheme, dark where it says none
  (`ThemeChoice::scheme`); Light and Dark in theirs. The host gives the
  root the chosen scheme as its look's theme (`host.md`, 1, *The look*); from
  then on the TUI draws in the theme the root's look names.
  - *Kept in the TUI's small store,* the native shell's `store` (`directory.md`, 1),
    as the browser keeps its look in its own: the record `theme`
    (`temper_client_tui::THEME_KEY`), its bytes `auto`, `light` or
    `dark` (`ThemeChoice::print` and `read`). The host takes it out of
    `Start.kept` before the root is given the rest, since jig's store
    reads only its own records; one absent or unreadable reads as Auto,
    so the next run starts in the theme the last one took.
  - *Written* when the person takes a theme (`pages/README.md`, 2, *`/theme`*), Auto
    included: a `jig_client::Request::Save` of that record alone, among
    the report's duties' requests, after the root's. The native shell
    answers each `Save` and `Erase` once, in the order asked (jig's
    `jig-client-shell-native`), so the host keeps, in that order, which
    writes were its own, and gives the root the answers to the root's
    writes alone. A failed write says nothing; the next one is whole.
- **The colours' depth,** chosen by the binary: 24-bit where
  `COLORTERM` is `truecolor` or `24bit`, else the 256 indexed ones
  (skein's `ui/screen.md`, section 7).
