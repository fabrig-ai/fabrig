# A turn's thinking in a conversation

What an OpenAI run thought before its words, its reasoning summary,
drawn in a conversation the TUI draws, a chat's and a talk's alike: the
user's request of 2026-12-05, "let's do what codex does, off by
default, but can be turned on". Each committed turn of such a run
holds its summary (fabrig commit 52196a0a68, "Compact task transcripts
with OpenAI reasoning summaries"), which the web's Tasks transcript
draws (`../../pages/tasks.md`, 3, *Reasoning summary*). Codex 0.169
shows none by default, and with summaries on puts each heading where
"Working" stood. Claude's runs have none, and show nothing new. Every
frame below is illustrative.

## 1. In the conversation

Illustrative, at 100 columns, thinking shown:

```
❯ I don't see your offer

∴ Checking the saved work. The run parked before delivering, so the offer was never made.
  I need to see whether the tree holds the last edits and finish the brief's… Ctrl-t shows it whole

▸ Bash ×2

✶ Checking which exits land first · 22 s
```

- **Only once shown:** while Config's Thinking is "shown in the
  conversation" (`config.md`, 2; `Tui::thinking_shown()`), and nothing
  of it while hidden, the default, but under Ctrl-t (*Every call
  shown*, below).
- **Where:** each turn's summary once, at its turn: after what the
  agent read, the person's words that turn answers, and before the
  turn's words or calls, as the Tasks transcript places it. A summary
  ends the run of calls before it (`chat.md`, 1, *a run of calls*), as
  a delegate's start line does: several turns' summaries in a row of
  calls stand each at its turn, the calls between them a run each.
- **Its look:** "∴ " (`tui-hint`) in the entry's glyph place, then the
  summary's words two columns in, in `tui-thinking`, faint and italic
  (`../theme.md`, 2, *Its tokens*):
  - *its lines:* each of its line breaks starts a row, and its blank
    lines are left out, so a heading and its words stand on rows one
    after the other; a line wider than the conversation wraps at the
    entry's indent as skein wraps a paragraph (skein's `ui/screen.md`,
    5.1);
  - *its headings:* a bold run, `**words**`, standing alone on its line
    or opening it, is drawn bold, its `**` markers left out, as the
    Tasks transcript prints them; other text is drawn as written, never
    read as Markdown;
  - *cut at three rows:* a summary that takes more rows shows its first
    three, the third ending at a word with "…" and " Ctrl-t shows it
    whole" (`tui-hint`), the words cut back by as many words as make
    room for them.
- **Whole under Ctrl-t:** while every call is shown (`chat.md`, 1,
  *Every call shown*), each summary stands whole at its turn, with no
  cut and no hint, whatever Config's Thinking says: Ctrl-t is the view
  of everything a run did.
- **What it reads:** a committed turn's thinking block
  (`c::Block::Thinking`, jig's `jig-client-domain`), present where the
  page asked its thread with thinking and the receiving bounds left
  room for it (`jig/docs/design/client/domain/client/conversations.md`,
  2, *An opt-in display summary*). The TUI's chat page, a chat's and a talk's,
  asks for it always, so that Config and Ctrl-t show it without a read
  of their own; the browser's chat page does not. A turn whose summary
  did not fit, a turn a withhold scrubbed (the same section, *Withheld
  archive copies*), a Claude run's turn, and the words being written,
  which carry no reasoning (`smith/docs/design/protocol/channel.md`, 4,
  *A piece of live content*), show none.
- **Its words** are the TUI's own: "∴", " Ctrl-t shows it whole".

## 2. In the working row

- **While the agent works** (`chat.md`, 1, *The working row*, *While
  the agent works*) and thinking is shown: the newest summary's last
  heading takes the place of "Working", its words without their
  markers, in `tui-running`, the row's mark, time and Esc hint as they
  are: "✶ Checking the brief's exit tests · 22 s · Esc stops it". The
  newest summary is that of the latest committed turn of the run under
  way that has one, read among the lines after the run's beginning; a
  summary with no heading gives its first line instead; a run with none
  says "Working". While the row says what a run waits on, its own
  command (`chat.md`, 1, *While it waits on its own command*), it says
  that instead.
- **Cut at a word to the row:** the words take what the row leaves
  after its mark, time and hint, cut at a word with "…" where longer,
  as the row's hint and time give way first (`chat.md`, 1, *A narrow
  window*): never wrapping.
- **Hidden thinking** leaves the row saying "Working", as before.

## 3. Open questions

- **A live heading:** Codex shows each heading as it streams; smith's
  live content carries no reasoning yet
  (`smith/docs/design/protocol/channel.md`, 4), so the row shows the
  last committed turn's, a turn late. Showing
  them as they stream needs a producer of live reasoning in smith and
  skein's providers.
