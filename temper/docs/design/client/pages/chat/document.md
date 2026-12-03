# A chat's document

## 1. Its document

- **An Ask temper chat's document** (the greenfield mock's `chat.html`; the look request
  `configure-chat-draft`): an Ask temper chat keeps one Markdown document
  beside its conversation, which its agent writes (`../../../domain/agent/agents.md`, 3).
  No other chat's page draws one (`../../../draft/ways-only.md`, 2.5 and 7): a
  chat in its own copy keeps its documents in its copy
  (`../../../domain/documents/README.md`), which no page draws yet, and a chat of
  the old kinds on the record, a design session's among them, reads as its
  conversation alone.
  It is the lowest-numbered note in the chat's own scope whose description
  does not begin `work:`; working notes are never drawn, and a chat with only
  working notes has no document. Its description is its title, its body Markdown,
  its name the mock's `slug` of the title, 28 characters, plus `.md`:
  `away-mode.md`. There are no file drafts: a document
  is always a chat's. Ask temper's agent writes it with `document`
  (`../../../domain/agent/ask-temper.md`, 3), whose answer's first line is a `note` answer's:
  wherever this part names a `note` call, a `document` call is read alike, by
  that line.
  - *Offered:* `pages::chat_offers_draft(root, task)`, which the bar, the pane and
    the domain's taking of the write-up all read, is true on an Ask temper chat, its
    chip's executor the charter of template 5 as `me` lists it
    (`../home-to-begin.md`, 1), and false on any other. No client reads kind 7's
    `drafts` (`../settings.md`, 2) any more.
  - *Read live, with no new watch:* `Read::Notes { scope: NoteScope::Task {
    project, task }, description: None, after: None }`, on the same retries as an
    activity read, once the task's document has arrived, and again when the
    thread shows a `note` call not seen before and when the run's state moves off
    a call to `note`. One read is out at a time; a read wanted while one is out
    is asked once more on its answer. The page watches the task and its run, and
    only the task's own run writes the note, so nothing else moves it. The newest
    answer replaces the document, and a read refused or empty leaves it as it
    was.
  - *Its mode:* `Mode { Chat, Split, Draft }`, the page's state for that chat, kept
    while the page is open, with or without a document; a chat opened again starts in Chat.
    Nothing stores it; the terminal's look, which is
    another thing, is kept per browser (`terminal.md`, 1).
  - *The tool line:* a `note` call whose answer parses (`../../../domain/agent/agents.md`,
    3) is a `.turn-tool` in the conversation: the pen, "Wrote" for a first
    write, else "Edited"; `.file` NAME; a `.turn-tool` detail, "64 lines" or "+18
    −6"; "Show", a button. It isn't counted in a run, and ends one; a failed one is a call of its
    run. The domain parses the words, as
    `delegation::results` does. "Show" moves to Split (on a phone, Draft) unless
    already in Split or Draft, and moves the focus to the section holding that
    call's `first`, which brings it into view and flashes it (`.doc-sec.flash`,
    `@keyframes flash`).
  - *The bar* (`README.md`, 1, *A chat's bar*; the look request `chat-bar`,
    2026-11-12): at its far right, `.seg`, a group named "The
    draft", "Chat", "Split" and "Draft", each its icon (`chat.svg`, `split.svg`,
    `doc.svg`), the chosen `aria-pressed`, on every chat with a document, and on
    one with none while `chat_offers_draft` and the chat hasn't ended: where
    "+ Draft" stood, which no bar draws now. `NewChat` draws none. `Ask`,
    before an Ask temper chat's first message, has nothing to write up and
    draws none. `Ctrl+\`, skein's primary key (⌘ on a Mac), steps through
    those shown, the next mode's button carrying the shortcut. On
    a phone, Chat and Draft alone; Split left on a wide screen shows as Draft.
    Before the group, no "Start goal…" (`../goal.md`, 3), but "Start over",
    before Pause and Close, on every Ask temper chat that hasn't ended, with
    or without a document: it asks "Start over?", "A new
    Ask temper chat starts. This one stays in Chats." through `crate::confirm`
    (`../../root.md`, 1.6, *The sheet*), closes the chat with
    the chat's own close, which stays in Chats, Closed, its conversation and
    document kept, and opens `Ask { project }`. The composer's hint gains
    " · Ctrl+\ switches the draft" while the group shows.
  - *The layout,* one for both kinds of chat, from `configure-chat-draft`'s rules:
    `temper-mode-chat`, `-split` and `-draft` on the session. Chat: the
    conversation alone. Split: the conversation and the document in two halves, the
    document on white behind a rule, the rail folded to a 56-pixel strip holding the
    star, a link to `Home`, and "Show the rail", drawn as `files/menu.svg`, which
    opens the rail over the page until a press outside it or Escape. Draft: the
    document alone, the rail back, the composer kept at the foot on white. The pane
    keeps a scrollbar's gutter on both edges, so that its column and the composer
    share a centre. On a phone the document takes the screen's width. In the
    terminal, in Chat, the conversation alone; in Split or Draft, the document after
    it as a region named its title.
  - *The pane,* `.temper-doc`, `.temper-doc-inner`: a column of at most 640 pixels.
    Its line, `.temper-doc-path`: at its left "T7 · not proposed yet", "Proposal 12 · waits for an owner" or
    "Accepted at 14:03", from its proposal cards; at its right "edited 1 min ago",
    `TimeForm::Ago`, lower case, or, while the chat's run is live, what the run
    is doing in its place (*What the run is doing*, below). The body is split at each `#` and `##` line, each
    section read by `skein_ui::markdown::read(.., 1, b)` into a slot, `.temper-doc-sec`, keyed
    by its heading and its place among its namesakes, so that a change keeps the others'
    nodes. `#`, level 2, is drawn as the mock's `.doc-inner h1`, and `##`, level 3, as its `h2`; the first section's first
    paragraph as `.doc-muted`. Tables as `configure-chat-draft`'s. A fenced block
    reads as code, but for a flow (`skein/docs/design/ui/markdown.md`, 1), which is drawn.
    temper's page routes skein-ui's owner to its drawing code and gives its names
    beside temper's, so a flow draws in any Markdown a person reads here, a turn's as
    a document's. Its look is `../../web/look.md`'s.
  - *The tint,* `.temper-doc-changed`: the section holding the newest `note` call's
    `first`, or for a first write the first `##` section; under it `.temper-doc-note`
    "Added by T4 3 min ago" or "Changed by T4 just now".
  - *Empty,* Split or Draft on a chat with no document: the pane, a region named
    "Draft"; its path's left "TN · no draft yet"; its right empty, or, once the write-up is
    asked and until its document arrives, what the run is doing (below);
    `.temper-doc-empty` "The draft appears here as you write it
    together."; under it `.temper-doc-acts` with "Write it up from this chat",
    `.temper-doc-write-up`, while the chat hasn't ended and no write-up is asked.
  - *What the run is doing* (the look request `draft-corner`, the person's
    words of 2026-11-16): the path's right, in Split and in Draft, from the
    write-up's ask until its document arrives, and on a chat with a document
    while its run is live (`conversation.md`, 2, *while it runs*), in place
    of "edited ...": what the run is doing, " · ", then the whole seconds
    since the run was asked, "thinking · 2 s", "reading proposal t3/4 · 4 s",
    "writing · 11 s", seconds however many, never minutes:
    - *the draft's own call,* "writing": while the call under way, the run's
      `call` (jig's `RunState`), is `document` or `note`, or while the run's
      text names such a call being written, its `writing` (jig's
      `RunText`, a `WritingCall`). A backend that delivers no input while
      the model composes a call shows the word for the call itself, which
      is the engine's and jig's, not the pane's;
    - *another call under way,* its present form as the conversation's run
      line words it while it runs (`conversation.md`, 2): "reading proposal
      t3/4", "checking template 2", any other tool its name;
    - *no call under way,* between calls and before the first, "thinking".

    A call's words stay at least a second from when they first show, so
    that a fast read can be seen; what follows sooner shows when that
    second is out, the state the run is in then. The seconds count from the
    person's words that asked the run: the press of "Write it up from this
    chat" on this page, or, on a page opened later, the time of that
    message's line; on a chat with a document, the line before the run's
    first turn, as `conversation.md`, 2 measures a run. In a browser they
    tick each second, the view asking to be built again at the next whole
    second while the words show; there is no pulse, the ticking seconds
    being the liveness, in the path's faint mono, and the line keeps both
    its sides on one row. The terminal prints the same words after the
    path and " · ", the seconds those at its print, and asks for no tick.
    On a phone, Draft is the pane alone, with the same words. Once the
    document has arrived and no run is live, the right is "edited ..."
    again; a run that ends with no document leaves the right empty.
  - *"Write it up from this chat"* (the look request `chat-bar`): sends the
    chat the message "Write this up as a draft beside us.", the person's own,
    shown in the chat as any other: one act, one request (`../../root.md`,
    1.6). It is the domain's write-up act, `AddDraft`: the chat is writing,
    the pane's right says what its run is doing (*What the run is doing*,
    above) and the button goes, the mode it was pressed in
    kept (from Chat, the terminal look's "+ Draft", it goes to Split,
    `terminal.md`, 1, *The top line*); refused, nothing is writing, the button
    stays and the composer says why, as for a message. On a chat only this
    act sends those words: choosing a mode sends nothing. The `.meta-line`,
    when the thread is empty: "A chat that writes NAME. Say what it should
    hold."
- **No goal starts from a document:** "Start goal…" and its sheet are gone
  (`../goal.md`, 3).

## 2. Open questions

- **A document's drawing after landing** (`../README.md`): temper/ui looks at a flow
  in a chat and in its document, including both layouts and the narrow
  fallback (`../../web/README.md`, section 3). Default: skein's acceptance cases
  and temper's host test hold the scene's bytes; the rendered comparison
  follows landing.

- **What the run is doing, after landing** (1, *What the run is doing*):
  temper/ui compares the look request `draft-corner`'s pages with main at
  1440, 1000 and 420 px (`../../web/look-requests.md`, 4): "thinking",
  a call under way and "writing", each with its seconds, in Draft and in
  Split, on a phone, and a live run once the document exists; the path's
  line holding both its sides on one row; and the terminal's print. The
  request's states are hand-made pages, no recording having caught a
  write-up mid-run. Owner: temper/ui. Default: each difference a finding
  filed back under the request's trailer.
