# The full-screen shell's keys

The full-screen shell ([screen.md](screen.md)) decodes the terminal's
input as keys and reads each key as a command on the view's tree.

## 1. Decoding

`skein_ui_screen_terminal::Decoder` turns the input's bytes into keys,
`Key`, step code bounded by the longest sequence it reads (16 bytes) and
the most bytes of a paste:

| Bytes | Key |
|---|---|
| a UTF-8 character but the controls below | `Char` |
| `\r`, or `\n` | `Enter` |
| `\t`; `ESC [ Z` | `Tab`; `BackTab` |
| `0x7f`, or `0x08` | `Backspace` |
| `ESC 0x7f`, or `ESC 0x08` | `AltBackspace` |
| `ESC [ 3 ~` | `Delete` |
| `ESC [ A` to `D`, or `ESC O A` to `D` | `Up`, `Down`, `Right`, `Left` |
| `ESC [ 1 ; 5 D`; `ESC [ 1 ; 5 C` | `ControlLeft`; `ControlRight` |
| `ESC [ 1 ; 3 D`; `ESC [ 1 ; 3 C` | `AltLeft`; `AltRight` |
| `ESC [ H`, `ESC [ 1 ~`, `ESC O H`; `ESC [ F`, `ESC [ 4 ~`, `ESC O F` | `Home`; `End` |
| `ESC [ 5 ~`; `ESC [ 6 ~` | `PageUp`; `PageDown` |
| `ESC [ 5 ; 3 ~`; `ESC [ 6 ; 3 ~` | `AltPageUp`; `AltPageDown` |
| `0x01` to `0x1a` but the above | `Control` and its letter |
| `ESC` and a byte that alone is `Control` and its letter | `ControlAlt` and the letter |
| `0x1f` | `ControlUnderscore` |
| `ESC` and a printable character | `Alt` and the character |
| `ESC` alone at the end of a read | `Escape` |
| `ESC [ 200 ~` ... `ESC [ 201 ~` | `Paste` and the bytes between, as one key; past the most, `PasteTooLong` |

- **Split across reads:** a sequence or a character begun in one read
  ends in the next; only `ESC` at a read's end with nothing after it is
  `Escape`.
- **`ESC` and another control byte,** `\t`, `\r`, `\n`, `0x00`, `0x1c`
  to `0x1f` or `ESC` again, is no key, the pair dropped: only a byte
  that alone is `Control` and its letter takes Alt, `0x08` and `0x7f`
  being `AltBackspace`, so Ctrl-Alt-v, which a terminal sends as `ESC 0x16`, is
  `ControlAlt` and `v` (the user's finding of 2026-12-06, Emacs's vterm
  passing it through). Ctrl-Shift-v reaches a terminal as Ctrl-v, so
  no key tells them apart.
- **Bounded:** a sequence that is none of these, or longer than 16 bytes,
  is dropped whole; a paste past the settings' most bytes is dropped
  whole through its end and is `PasteTooLong`, which no field takes, so
  that an application says so and never takes a paste cut.
- **The terminal's answers,** once the terminal has asked its background
  (`terminal.md`, section 1), which sets its decoder so (`Decoder::answers`): from then
  on `ESC ]` begins an answer, read through BEL or `ESC \`, never a key,
  whenever it comes, a late one included. One of the form `ESC ] 11 ;
  rgb:R/G/B`, each component 1 to 4 hex digits of either case, is the
  background's answer (`Decoder::background`), each component scaled to
  8 bits: its first two digits, or its one digit doubled. Another `11`
  answer is the background's too, unreadable; any other answer is
  dropped; one past 64 bytes is dropped whole, through its end. Before
  `answers`, `ESC ]` is `Alt` and `]`, as the table has it.
- **`Escape` while the background is awaited:** from `answers` until the
  terminal's background is no longer `Waiting` (`terminal.md`, section 1), an `ESC` at a
  read's end with nothing after it is held, since it may begin the
  answer; the wait's end, by an answer, an unreadable one or the wait
  passing, gives a held `ESC` as `Escape`. From then on an `ESC` alone at
  a read's end is `Escape`, as the table has it, so a late answer split
  right after its `ESC` reads as `Escape` and its characters; one read
  whole is never a key.

## 2. The key reader

`skein_ui_screen_terminal::command(key, tree, focus, deleted, limits)`:
from one key, the view's last tree, the shell's focus, the last deletion
(*The last deletion*) and skein-ui's limits, one command: an act on a
node (skein-ui's `Act`), the focus or the scroll moved, closing, or
nothing. Pure, step code under the subset. `ControlUnderscore` is left
for the application and makes no command here.

| Key | With the focus | Does |
|---|---|---|
| `Control` `c` | anywhere | closes (`terminal.md`, section 1) |
| `Tab`, `Down` | anywhere | the focus to the next node a person acts on, bound and enabled, in preorder, from the first after the last |
| `BackTab`, `Up` | anywhere | the focus to the one before, from the last after the first |
| `PageUp`, `PageDown` | anywhere | the body's scroll by its rows less one (`Focus::rows`), at least one; `PageUp` clears `Focus::follow`; the frame that shows the body's last row sets it again (`screen.md`, 5.2) |
| `AltPageUp`, `AltPageDown` | anywhere | the side region's scroll (`Focus::side_scroll`, `screen.md`, 5.2, *A side region*) by its rows less one (`Focus::side_rows`), at least one; nothing where the last frame laid no side region, its rows 0 |
| `Up`, `Down` | a text field or area an options menu follows | the active item to the one before or after, among the menu's enabled items, wrapping from first to last or last to first |
| `Enter` | a text field or area an options menu follows | `Press` of the active item, in place of the field's `Submit` |
| `Tab` | a text field or area an options menu follows | `Input` of the field's value as the active item's name, the caret at its end, where the value is a beginning of that name; else as any `Tab` |
| `Enter` | a button, a link, a tab, a menu item, an option | `Press` |
| `Enter`, `Char` space | a check, a choice | `Toggle` |
| `Enter` | a text field or area that submits on enter | `Submit` |
| `Char` space | a button, a link, a tab, a menu item, an option | `Press` |
| `Char`, `Paste` | a text field or area | `Input` of its value with the text put in at the caret, the caret after it; in a text field a paste's line breaks are spaces, and its last ones are dropped |
| `Backspace`, `Delete` | a text field or area | `Input` of its value without the character before or after the caret |
| `Left`, `Right`, `Home`, `End` | a text field or area | the caret moved, by a character or to an end |
| `Control` `a`; `Control` `e` | a text field or area | as `Home`; as `End` |
| `Control` `b`; `f`; `d` | a text field or area | as `Left`; `Right`; `Delete` |
| `Alt` `b`, `AltLeft`; `Alt` `f`, `AltRight` | a text field or area | as `ControlLeft`; as `ControlRight` |
| `ControlLeft`; `ControlRight` | a text field or area | the caret moved back to the start of the word before it; forward past the end of the word after it; to the value's start or end where there is none (*Words*) |
| `AltBackspace`; `Alt` `d` | a text field or area | `Input` of its value without what `ControlLeft`; `ControlRight` would move the caret across |
| `Control` `w` | a text field or area | `Input` of its value without the blanks just before the caret and the run of non-blanks before them (*Words*) |
| `Control` `k` | a text field or area | `Input` of its value without the text from the caret to its end; in a text area to its line's end, or the line break the caret is at |
| `Control` `u` | a text field or area | `Input` of its value without the text from its start, in a text area its line's start, to the caret |
| `Control` `y` | a text field or area | as `Paste` of the last deletion; nothing while it is empty |
| `Control` `p`; `Control` `n` | anywhere | as `Up`; as `Down`, in each row above that takes those keys |
| `Control` `v`; `Alt` `v` | anywhere | as `PageDown`; as `PageUp` |
| `ControlAlt` `v` | anywhere | as `AltPageDown` |
| `Char` a letter or a digit | none, or not a field | `Press` of the first enabled node naming it as a shortcut with no modifier (README.md, 6.1) |
| `Control`, `Alt` and a letter or a digit | anywhere | `Press` of the first enabled node naming it with the primary modifier or with Alt (README.md, 6.1) |
| `Escape` | anywhere | `Press` as README.md, 6.1 says of Escape |
| any other | | nothing |

- **A field an options menu follows:** its rows above win over those
  for anywhere, while the menu has an enabled item; Escape there is as
  anywhere, so that the application closes the menu by a node it names
  Escape for (README.md, 6.1).
- **An act only where its role takes it** (README.md, section 6), on a
  bound, enabled node, so the view never refuses a key's act for its
  role.
- **A value within its bound:** an `Input` whose value would pass the
  limits' text of a node is not made: the key does nothing.
- **The primary modifier** is Control: the terminal reads keys as
  Control and Alt on every platform (`screen.md`, section 11).
- **Emacs's keys,** Control and `a`, `e`, `p` or `n`, which Claude Code
  and Codex take as a terminal sends them, Emacs's vterm among them (the
  user's word of 2026-11-27), a shell's editing keys, as readline
  and Emacs take them (the user's word of 2026-12-02), Emacs's
  pages, `Control` `v` down and `Alt` `v` up (the user's word of
  2026-12-06), and Emacs's page of the other window
  (`scroll-other-window`), `ControlAlt` `v` down (the user's word of
  2026-12-06): each is read
  before any other row, so that it never reaches a node's shortcut; all
  but `Control` `p`, `n` and `v`, `Alt` `v` and `ControlAlt` `v` are so
  only while a text field or area has the focus, and shortcuts'
  letters, or nothing, elsewhere. A page key's alias is that key under
  another name, never a scroll of its own: it moves the body's scroll
  and its follow (`Focus::follow`) exactly as `PageDown` or `PageUp`
  does, and `ControlAlt` `v` the side region's scroll exactly as
  `AltPageDown` does.
  `skein_ui_screen_terminal::alias(key: &Key, tree: &Tree, focus:
  &Focus) -> Option<Key>`, pure, gives the key one stands for in the
  rows above, and `None` for any other key, those with no key of their
  own among them (`Control` `w`, `k`, `u`, `y`, `Alt` `d`), so that an
  application that reads some keys before the key reader reads them
  alike.
- **The other window's keys,** `AltPageUp`, `AltPageDown` and
  `ControlAlt` `v`, page the side region while the focus stays where it
  is, as Emacs pages the other window: a terminal can't tell
  Ctrl-Shift-v from Ctrl-v, so `AltPageUp` alone pages it up. With no
  side region laid they do nothing, so a screen that lays none ignores
  them as it does any key it doesn't read; an application that shows
  the other window in the body reads them before the key reader, as
  `PageUp` and `PageDown` there. `ControlAlt` and any other letter
  makes no command here.
- **Words** are runs of letters and digits, Unicode's
  (`char::is_alphanumeric`), as Emacs's are: any other character, a
  line break among them, and a byte not of UTF-8 lie between them, so
  a word move crosses lines. `Control` `w`'s word is a shell's: it runs
  back to the previous blank, a space, a tab or a line break. In a field
  whose entry is `Secret` (tree.md, 1.4) the whole value is one word,
  and `Control` `w` deletes to its start, so that the mask shows no
  word's edge.
- **The last deletion,** `deleted: &mut Box<[u8]>`, is the key reader's
  alone: the shell keeps it beside its focus, empty at its start, and
  the renderer never reads it. Each `Input` that `AltBackspace`, `Alt`
  `d`, `Control` `w`, `k` or `u` makes puts the text it takes out in
  its place; one that would take out nothing is not made and leaves it.
  `Backspace`, `Delete` and `Control` `d`, a character at a time, never
  change it, and `Control` `y` puts it back as often as it is pressed.
  Only the last is kept, never a ring, and two deletions in a row are
  not joined (the user's word of 2026-12-02). It is not in `Focus`,
  which the renderer reads and copies.
