# The launchpad's Config tab

The person's terminal preferences, one per row, on the launchpad's
fifth tab, after Status (`launchpad.md`, 1, *The tab row*): the user's
request of 2026-12-05, "a Config tab, which we will then use for other
things too, where you can set your preference", first for whether the
agent's thinking shows in a conversation (`thinking.md`), and the theme
`/theme` chooses. Every frame below is illustrative.

## 1. The tab

Illustrative, at 100 columns, the list holding the focus on its first
row:

```
 Chats 4   Needs you 1   Team 1   Status   Config                                     Tab switches
                                           ──────
   Thinking   hidden                             what the agent thinks, before its words
   Theme      auto                               light or dark, or as your terminal says
```

- **Its name,** "Config", the TUI's own word, the tab row's last, with
  no count (`launchpad.md`, 1, *The tab row*). `5` opens it as `1` to
  `4` open the others, and Tab after Status reaches it, Chats coming
  after it (`keys.md`, 2).
- **Its rows,** one per preference, in this order, each an item of the
  tab's list as every tab's rows are (`launchpad.md`, 1, *Their rows*),
  the row picked in the picked paint, with three columns aligned down
  the tab: its name (`tui-name`), its value, and a one-line hint of what
  it changes (`tui-hint`), last, at the row's end, cut at a word with
  "…" where the row would not hold it, and left out where not one word
  of it fits:
  - *Thinking:* "hidden", the default, or "shown in the conversation";
    its hint "what the agent thinks, before its words".
  - *Theme:* "auto", "light" or "dark", the choice `/theme` makes
    (`README.md`, 2, *`/theme`*), which stays; its hint "light or dark,
    or as your terminal says".
- **Its words** are the TUI's own (`README.md`, *Its words*): no view
  says them.
- **Nothing to read:** the tab draws the TUI's own state, so it stands
  at once, with no "Reading" line, and the notes follow it as on every
  tab (`launchpad.md`, 7).

## 2. Changing a preference

- **Enter or Space** on a row, while the list holds the focus, changes
  that row's preference to its next value, and the row says it in the
  same frame: Thinking "hidden" and "shown in the conversation" in
  turn; Theme "auto", "light", "dark", then "auto" again. Right does
  what Enter does, as on every row (`keys.md`, 2). Up, Down and the
  list's other keys move as on every tab; no other key acts on a
  Config row.
- **Applied at once:** a theme taken here is the theme `/theme` takes,
  the root's look and the screen redrawn in it (`../theme.md`, 4), with
  no notice, since the row says it; thinking shown or hidden changes
  every conversation the TUI draws from its next frame (`thinking.md`).
- **Kept as the theme is kept** (`../theme.md`, 4, *Kept in the TUI's
  small store* and *Written*; `../journeys.md`'s `save` line): each
  preference is a record of the TUI's small store, written alone when
  it changes, read at the TUI's start and carried to a new engine's
  directory with the theme (`../directory.md`, 1, *The theme stays the
  person's*). Thinking's record is `thinking`
  (`temper_client_tui::THINKING_KEY`), its bytes `shown` or `hidden`;
  one absent or unreadable reads as hidden. The theme's is the record
  `/theme` writes.
- **The TUI's state** holds each preference for its run, read from the
  records at start: `Tui::thinking_shown()` says whether thinking
  shows, beside the theme chosen it already holds.

## 3. Open questions

- **More preferences** come as rows, in the order the person meets
  them; the request names the tab as their place, and names none yet
  beyond these two.
