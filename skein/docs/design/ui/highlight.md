# Highlighting Markdown

How a shell sets Markdown's code, links and quotes apart from its
words, as the terminals of Claude Code and Codex paint them (checked
2026-12-04; neither model sends colours, the clients colour the
Markdown): a fenced block's language, which skein-ui's reader keeps as a
style token (1); a cheap lexer, skein-ui's `highlight`, that classes a
block's lines by its language (2); and the full-screen shell's paints
for both and for inline code, links and quotes, by its theme (3). The
tree's words are the same in every shell: the text shell paints none of
it, and the browser's stylesheet names none of the tokens, so its look
is unmoved.

## 1. A code block's language

- **Its word:** the fence's info string, past its backticks and the
  spaces and tabs after them, up to the next space, tab or comma (so
  that `rust,ignore` names Rust), its ASCII letters read in lower case.
  A word past 16 bytes names nothing.
- **The languages,** a closed set, each by its names:

  | Language | Names |
  |---|---|
  | rust | `rust`, `rs` |
  | python | `python`, `py`, `python3` |
  | javascript | `javascript`, `js`, `jsx`, `mjs`, `cjs` |
  | typescript | `typescript`, `ts`, `tsx` |
  | go | `go`, `golang` |
  | c | `c`, `h` |
  | cpp | `cpp`, `c++`, `cc`, `cxx`, `hpp` |
  | java | `java` |
  | shell | `sh`, `bash`, `zsh`, `shell` |
  | json | `json`, `jsonc` |
  | toml | `toml` |
  | yaml | `yaml`, `yml` |
  | diff | `diff`, `patch` |

- **Its token:** the code node of a fence whose word names a language
  carries that language's style token, skein-ui's own (`tree.md`, 1.3),
  named `skein-ui-code-` and the language's first name
  (`skein-ui-code-rust`) among skein-ui's own names: a look, as CommonMark's renderers give a
  `language-` class, never a fact (`README.md`, section 8). A closed fence
  carries it, and one still open whose opening line has ended
  (`markdown.md`, *a fence still open*), so a block keeps its look as it
  grows and once it closes. Any other word, or none, makes no token, and
  the block is code alone. A `mermaid` fence is a flow (`markdown.md`, 1),
  and one past the flow's subset stays code with no token.
- **Counted:** one style token on the node, within `styles_per_node`
  (`README.md`, section 13); the reader's bounds on nodes and text are
  unchanged.

## 2. The classes

`skein_ui::highlight`'s lexer, step code under the subset: a block's
lines in order, each classed whole, from its start to its end, into
spans of one class or none.

- **The classes:** a language's keywords, strings and comments; a diff's
  added and removed lines. Every other byte has none.
- **A keyword:** a word, the longest run of ASCII letters, digits and
  `_`, that is one of its language's reserved words as its reference
  names them, or one of its literal names (`true`, `false`, `null`,
  `None`, `nil`, where the language has them), compared as written. A
  word inside a longer word is none.
- **A string:** from a quote to the same quote that no backslash
  escapes, both quotes in it, or to the line's end where none closes it.
  `"` in every language; `'` in each but Rust, where it opens a
  character only when one character or one escape and a `'` follow
  (`'a'`, `'\n'`, `'\u{2192}'`), so that a lifetime, `'a`, is none; `` ` ``
  in JavaScript, TypeScript, Go and shell. A triple quote reads as its
  quotes do, every byte of it a string's.
- **A comment:** from its marker to the line's end: `//` in Rust,
  JavaScript, TypeScript, Go, C, C++, Java and JSON; `#` in Python,
  shell, TOML and YAML, where it starts the line or follows a space or a
  tab. A block comment, `/*` to `*/`, in the languages that take `//`
  but JSON, may close on a later line of its block.
- **First come:** inside a string or a comment, no other class starts.
- **A diff,** line by line: a line starting `+` is added and one starting
  `-` removed, whole, its sign included; a file's head, `+++ ` or `--- `,
  and every other line are none.
- **One state, line to line:** what carries from one line to the next is
  whether a block comment is open; a string or a line comment ends with
  its line. A cut line (`screen.md`, 5.1) is still read whole.
- **Bounded:** one pass over each line's bytes with no allocation, a
  word compared only when no longer than its language's longest keyword.
- **Fed real text:** its tests read a block of each language kept as a
  file beside them, and check each class at its bytes.

## 3. The screen's paints

The full-screen shell's theme may name a style token for each of
Markdown's paints, beside strong and emphasis (`screen.md`, 3, *Inline
runs*): inline code (`code`), a code block (`block`), each class of 2
(`keyword`, `string`, `comment`, `added`, `removed`), an external link
(`link`) and a quote (`quote`). As for strong and emphasis, only the
token's look is read, a token with no look paints nothing, and with no
token named the screen lays what `screen.md`, 5.3 says, but for a code
block's backticks (below).

- **Inline code:** a code run outside a code block takes the code
  token's paint and lays no backticks: the paint sets it apart. A
  table's columns and a line's wrap count it as it is laid.
- **A code block:** its run is its body and lays no backticks, whatever
  the theme names. With the block token named, its paint lies on the
  block's lines and its look's mark (`screen.md`, 3, *a mark*) stands in
  place of the four spaces: its glyph in its paint, then its gap's spaces,
  then the line, cut at the room (`screen.md`, 5.1); a blank line shows
  the glyph alone. A mark's gap may be none, so a bar may touch its code.
- **Its classes:** a block carrying a language's token (1) lays each
  span of 2 in its class's token's paint over the block's.
- **A link** with an external address, as Markdown makes one
  (`markdown.md`): its label takes the link token's paint; its address
  follows as before, ` <URL>`, in the token's look's description paint
  (`described`) where it gives one, else the label's; an address its
  label already says, byte for byte, is not laid again.
- **A quote:** with the quote token named, its paint lies on the quote's
  words, and its look's mark stands in place of `> ` before every row its
  lines take, a wrap's too, then its gap: a bar down its side.
- **Tested** by goldens of a theme naming every token and of one naming
  none: inline code, a block of a known language and one of an unknown,
  a diff, a link, a quote, each in a paragraph's company.

## 4. Open questions

- **More languages** (SQL, HTML, CSS, Kotlin, Swift), and numbers as a
  class, wait for a request: each is a row of 1 and its rules in 2.
- **The browser** could take the language tokens as classes for its own
  highlighting; its look is unmoved until one asks.
