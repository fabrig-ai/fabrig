# A chat's pane

**The design session is retired.** For a draft, start a chat in its own
copy (`copy.md`, 1); it writes documents there and can offer a way to
start work (`../../../draft/ways-only.md`, 7). The pane below still
holds Ask temper's document, and on a chat in a copy the copy's changes
(`copy.md`, 10).

## 1. The pane

An Ask temper chat's document beside its conversation, in the terminal
(`../../pages/chat/document.md`, 1): the pane, its marks, a reply's choices
and the quiet line's pane parts. On a chat in a copy the pane holds the
copy's changes instead, in these states, by Ctrl-o and Esc and below `HALVES`
as here, its head, its words and its quiet line's parts being
`copy.md`, 10's. The design session it was drawn for is
gone from the terminal (`../../../draft/ways-only.md`, 2.5 and 7): `/draft`
and `/goal` are no command, the launchpad offers neither, and a design
session on the record, opened from the launchpad's Chats
(`launchpad.md`, 4), reads as any chat (`chat.md`, 1), with no pane and
no "drafter", as the web reads it.

- **The pane's states,** the chat page's mode as the root keeps it
  (`pages::chat::Chat::mode`, `../../pages/README.md`, *Its mode*), of which the TUI keeps
  nothing: `Mode::Chat`, folded, the conversation alone; `Mode::Split`,
  half, the conversation in the body and the draft in the side region
  `tui-pane` beside it (`../theme.md`; skein's `ui/screen.md`, 5.2, *A side
  region*); `Mode::Draft`, all, the draft in the body in the
  conversation's place, the conversation not drawn. The foot (the box,
  a list or the quiet line) stands under each, and the working row
  under the conversation, or above the box at all (`working-row.md`,
  section 1).
  The pane can show while the chat has a document or writes one
  (`Chat::draft`, `Chat::writing`), and on every chat in a copy
  (`copy.md`, 10); otherwise every mode draws as folded.
  - *Too narrow for two halves:* below 80 columns,
    `temper_client_tui::HALVES`, half shows as all and the quiet line
    says "pane: all": at 80 each half keeps 38 columns of words, the
    conversation's after its two-column indent and the pane's after its
    divider and padding, the narrowest the halves read at.
  - *Ctrl-o* cycles them on a chat whose pane can show, whatever the box
    holds and whatever list stands: the host reads the key before
    skein's key reader (`temper_client_tui::pane_key(view)`, from the
    tree last built), and the TUI's event is the root's `Act::Mode` with
    the next state after the one shown: folded to half, or to all where
    too narrow; half to all; all to folded. With no pane to show, Ctrl-o
    does nothing. It is Ctrl-o, the user's word of 2026-11-27, since
    Ctrl-p is Up as in Emacs (skein's `ui/keys.md`, 2).
  - *Esc* folds the pane straight to folded, from half or from all, on
    a chat whose pane shows, a document's or a copy's changes alike (the
    user's request of 2026-12-05: from half, going back to the whole
    chat by Ctrl-o passed through the whole-screen draft; as Esc leaves
    Claude Code's Ctrl-o view): the TUI's event is the root's
    `Act::Mode` with folded, `Mode::Chat`. It comes after a standing
    list and a reply's choices, which Esc closes or sets aside first,
    and before stopping the agent's turn, which a second Esc does
    (`chat.md`, 1, *Leaving and stopping*); folded, or with no pane to
    show, Esc does what it did. Ctrl-o keeps its cycle.
  - *The body as the state changes:* entering all, the host sets the
    body's scroll to its first row and stops following its end (skein's
    `ui/screen.md`, 5.2, `Focus::scroll` and `Focus::follow`); leaving
    all, it follows the conversation's end again: the draft reads from
    its head, the conversation from its newest words. PgUp and PgDn,
    and Ctrl-v and Alt-v, page the body in each state: the conversation
    folded and at half, the pane at all.
  - *The pane's keys,* Emacs's keys for paging the other window (the
    user's request of 2026-12-06: at half the pane's diff ran far below
    the window and nothing scrolled it): Ctrl-Alt-v and Alt-PgDn page
    the pane down, Alt-PgUp up, while the box keeps the focus (skein's
    `ui/keys.md`, 2, *The other window's keys*). At half they page the
    side region (skein's `ui/screen.md`, 5.2, *A side region*); at all,
    half below `HALVES` among it, the pane being the body, they page it
    as PgUp and PgDn do, its follow included; folded, or with no pane
    to show, they do nothing.
    The host reads them before any list's keys or the box's, as Ctrl-o
    (`../host.md`, 1, *A key*), so they page the pane whatever holds
    the focus: the box, a list standing under it, the list of what the
    chat waits on. The conversation stays where it was.
  - *Its place:* at half the pane opens at its first rows and keeps its
    scroll while it shows: a turn's diff arriving or growing, or a
    document written again, leaves the rows shown as they were, within
    its last row. Folding it, or widening it to all, lets its scroll go,
    so that it opens at its head again.
- **The draft,** at half and at all alike, from the chat's document as
  the web reads it (`../../pages/README.md`, *A chat's document*: the same reads, no new
  watch), in `temper-client-tui`'s `view/pane.rs`:
  - *its head:* the document's name, the slug of its title and ".md"
    (`document::slug`), as "raft-to-vsr" and ".md" make the name (`tui-name`); while the chat
    writes a draft and none is read yet, "untitled.md" and " · writing"
    (`tui-hint`); then a blank row;
  - *its sections:* the body split at each `#` and `##` line outside a
    fence (`document::sections`), each read as Markdown by skein-ui's
    reader as an agent's text is, its headings bold without their `#`s
    (`../theme.md`, 2, *Its headings*), inside a group under
    `tui-bullets`, so that its Markdown is painted as the conversation's,
    a list's bullet the faint "•" (`../theme.md`, 2, *Inline Markdown*),
    a blank row between two sections; at half,
    from the first section marked new, else from the first, those
    before it left out, since the pane opens at its first rows; at
    all, every section from the first;
  - *"new":* two spaces and "new" (`tui-signal`) after the heading of
    each section the last turn wrote, on its row, inside the heading and
    so bold too. The last turn is the
    conversation after the person's last words; its writes, each
    successful `note` or `document` call on the chat's document there
    (`document::tool_write`), in order. A first write marks every
    section; a later one, `NoteChange::Later { added, removed, first }`,
    marks the sections holding its lines `first` to `first + added − 1`,
    or the one holding `first` where it added none, each line moved by
    the turn's later writes above it, `added − removed` each. A turn
    that wrote nothing marks none, and the marks stand until the next
    turn's writes. `temper_client_tui::marked(body, writes)`, pure,
    gives the sections' indexes. No diff is drawn.
  - *a flow* (`skein/docs/design/ui/markdown.md`, 1) prints as its fenced
    text: a fenced block whose info string is `mermaid` lays as a code
    block of its lines, never a drawing, in the pane and in all alone;
    the conversation reads as it does.
  - *empty:* while the chat writes a draft and none is read yet, the
    head and "The draft appears here as you write it together."
    (`tui-hint`), the browser's words (`../../pages/README.md`, *Empty*).
  - *not drawn:* the web's tint, its note "Changed by T4 just now" and
    "Show"; the path's `docs/design/draft/`; and in the conversation a
    write's line (`chat.md`, section 1, *not drawn*).
- **A reply's choices,** on a chat whose pane can show a document, not
  a chat in a copy for its changes alone, as its agent
  asks them: one question at a time, as numbered choices, the
  recommendation first with its reason, "Tell me something else" last:
  - *Which:* the chat's last committed agent text, with no words of the
    person's after it and the chat not working, whose text ends, past
    white space, with a numbered list of the items 1 to N, N at least 2,
    whose last item's words are "Tell me something else" or "Tell it
    something else", a full stop after them allowed;
    `temper_client_tui::reply_choices(text)`, pure, reads it. Any other
    reply reads as today.
  - *Each choice,* the items 1 to N − 1: the item's first line, its
    Markdown `**` and `__` dropped, cut at the first ` — `, ` – `, ` - `
    or `: ` into its words, before, and its reason, after, trimmed;
    with none of them, the whole is its words.
  - *Drawn* as the chat's question is (above): the list under the box
    in the quiet line's place, with no head, since the reply's question
    stands just above it; its choices numbered "1. ", "2. ", the first,
    the recommendation, active, each its words as its name and its
    reason as its words (`tui-option`); then "N. Tell it something
    else", the TUI's words (`chat.md`, section 2). A held question of
    the chat's wins over it, and any list a command or a walk opens
    stands in its place. The reply itself prints in the conversation as
    written, its list included.
  - *Choosing,* Enter on the active choice, or Enter on the box's words
    when they are a choice's number alone ("1"): the TUI's event
    `Event::Answer { words }`, the choice's words sent as the person's
    message, `Act::MessageWords` then `Act::Send`, and the box cleared.
  - *Set aside:* "Tell it something else", by Enter or its number, Esc,
    or words typed that are no choice's number: `Event::ReplyAside {
    turn }`, the list gone for that reply, the box the person's own, its
    words sent as any message; `Tui` keeps the reply's turn, and the
    list stands again only for a newer reply.
- **The quiet line,** on a chat whose pane can show (`README.md`, section 1, *The
  quiet line*):
  - *at its left,* as on any chat;
  - *at its right,* after "paused · a message resumes it" where the
    person paused the chat: the pane's state, "pane: folded", "pane:
    half" or "pane: all", as shown; " · " and what the keys do, folded
    "Ctrl-o opens", at half "Alt-PgUp PgDn scroll it · Ctrl-o widens ·
    Esc folds" (the user's words of 2026-12-06), at all "Ctrl-o or Esc
    folds", in `tui-hint`; then the count of what needs the person, as
    before;
  - *narrow:* the keys' words go first, each part with its " · ":
    Ctrl-o's and Esc's together, then at half "Alt-PgUp PgDn scroll
    it", which stands longest, the pane's keys having no other word on
    the line and the whole being 64 columns, so that "pane: half ·
    Alt-PgUp PgDn scroll it" still stands where Ctrl-o's words no longer
    fit; then as `README.md`, section 1, *A narrow terminal* says.
