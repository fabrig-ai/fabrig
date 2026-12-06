# Every call shown

What Ctrl-t shows in a conversation the TUI draws, a chat's or a talk's:
every run's calls, each with its result whole, in place of each run's
one line (`chat.md`, 1, *a run of calls*).

## 1. Every call shown

The user's request of 2026-12-01, for a view of
every call whole: Ctrl-t shows every run's calls, each with its
result whole, on every conversation the TUI draws, a chat's and a talk's alike, until it is pressed again. It
is the TUI's state, `Tui::calls_shown`, for the TUI's run: nothing
is stored, and it goes when the TUI closes. Ctrl-t works there
whatever the box holds, whatever list stands and whatever the pane
shows; elsewhere it does nothing, and the state stands for the next
conversation. Ctrl-o stays the draft pane's (`design-session.md`,
section 1). Illustrative, at 150 columns, at a run's end:

```
▸ see task 28860
  └  task 28860 · waiting to retry
     requested by: task 28859, jig's core children become private to the engine
     executor: a job, kind 6
     delegates: 0 live

✦ There are five goals in flight in fabrig. …
 ● Live · fabrig · Claude Opus 5.5                    every call shown · Ctrl-t hides them
```

- *A run opens* into its calls, in order, each an entry of its own in
  the run line's place, its look (`tui-run`): "▸", the tool
  (`tui-name`), a space and its argument as the opened row names it
  (`../../pages/chat/conversation.md`, 1, *opened*), the row's cuts kept: "▸ see task 19176 tree".
- *Its result,* under it where it has one, whole: "└", two spaces
  and the result's first line, then each further line on a row of its
  own, all in the line's dim; a failed call's first line after
  "failed: ", the whole result in `tui-run-failed`.
  - *Five columns in,* every row of every line, its first line's
    after "└  " and each line's wraps included, as the agent's
    bullets hang under their words (the user's request of
    2026-12-01). The indent is the rows' margin, never spaces in the
    result's text: the result is an item under `tui-result`, whose
    mark is "└" (`tui-faint`'s paint) with a gap of two columns
    (skein's `ui/screen.md`, 3, *a mark*), its first line beside the
    mark and each further line a paragraph hanging after the gap
    (skein's `ui/screen.md`, 5.3, *A mark*). A line wider than its
    room wraps as skein wraps a paragraph, within that margin
    (skein's `ui/screen.md`, 5.1). Illustrative, at 120 columns:

    ```
    ▸ see task 19179
      └  task 19179, A task's record keeps one part per kind of executor · a goal · idle
         report: The design is written and four steps are being built in order: the executor part with a person's and a
         procedure's state, then a hosted run, then an …
    ```
  - *What it holds:* what the run's turn holds, within the receiving
    bounds (`../../view.md`, 4), and no read is made for it: the
    call's result block (`Block::Result`'s `summary` in
    `Turn.messages[].blocks`: a text result as written, a typed one as
    jig's transcript decoder sums it up, `jig-protocol-transcript`'s
    `summary.rs`), else its outcome line (`Call.outcome`), else none.
    Bytes the engine withholds or never kept stay out. A `see`
    result's last line for the agent, "see: " and the addresses it
    offers ("see: task N · task N activity · task N tree"), is not
    drawn, nor are a result's trailing empty lines.
- *While a run runs,* the call under way stands last, a call with no
  result, its "▸" blinking as the run's line's would (`chat.md`, 1, *a run of
  calls*, *The blink*); its time is not drawn.
- *Not opened:* every other entry stands as it is. A call a
  delegate's start line or a card stands for stays that line, and a document's write stays undrawn
  (`chat.md`, 1, *not drawn*). An accepted `finish` is the agent's reply:
  the activity page gives its words as the turn's text (jig's
  `jig-protocol-transcript`, its finish reply), drawn as the agent's
  text, and its result, whose call no run holds, is not drawn.
- *The quiet line* says so at its right, "every call shown" and
  "Ctrl-t hides them" (`README.md`, section 1, *The quiet line*).
  While the calls are folded and the conversation holds a run of
  calls (`chat.md`, 1, *a run of calls*), while it runs or once it has
  ended, it says "Ctrl-t shows every call" in their place, before
  " · 1 needs you", so that the key is found where it works (the
  user's request of 2026-12-01: "I saw no hint about it being
  available"); `/help` lists it too. A conversation with no run
  drawn has no hint, since Ctrl-t would open nothing; a call a start
  line or a card stands for and a document's write are no run. The hint stands
  wherever the shown words would, whatever the pane shows, and goes
  first in a narrow window, as they do (`README.md`, section 1, *A
  narrow terminal*). Illustrative, at 100 columns:

  ```
   ● Live · fabrig · Claude Opus 5.5 · high                    Ctrl-t shows every call · 1 needs you
  ```
- *Departs from the browser,* whose opened run keeps an outcome's
  first line and never a result's body
  (`../../pages/chat/conversation.md`, 1, *opened*): the request asked the TUI for every
  call whole, and the browser stays as it is.

## 2. Open questions

None.
