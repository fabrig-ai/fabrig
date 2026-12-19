Contract: the browser's kept `look` record, a chat's terminal look with its theme and font and the chosen palette; every later bundle a browser loads reads the record an earlier one wrote.

# A chat's terminal: its kept look

A chat's terminal is a browser's other look of a chat's pages, `Chat`,
`NewChat` and `Ask` (the map, [`README.md`](README.md)). The person's
choice of it is kept per browser, and this is that record's form.
`temper-client-shell-web`'s `records` (`encode_look`, `decode_look`)
writes and reads it.

- *Its look, kept per browser:* `pages::terminal::Look { terminal, theme, font, night }`
  on `Pages`, the same on every chat the browser opens, so that another chat,
  `/chats`, `/new` and Start over open in it. `theme` is `Dark` or `Light`,
  `font` `DejaVu` or `Plex`; `night` is the browser palette, either `Automatic`
  for this load or `Chosen` with the switch. It is
  separate from the terminal's own theme. The kept store's `look` record
  starts with three bytes, one per terminal
  setting in that order (`1` for the terminal, `Light` and `Plex`, `0` for
  their alternatives). A fourth byte keeps the chosen palette: `0` for day
  and `1` for night. Three bytes keep only the terminal settings; the palette
  then takes the load's automatic default. An absent or invalid record also
  uses that default, with the terminal off, `Dark`, and `DejaVu`.
  The clock's pick is never written, even when a terminal setting is changed.
  `terminal::Act::Night`, the night switch's press on any page, chooses the
  opposite of the palette on screen and saves it; it asks no full screen.
  A setting change writes in the step that made it, through a host duty.
  A refused write does not undo the current look. Another tab reads the record
  at its own start; the terminal shells draw no night.
- *Its bytes* are the ASCII digits `0` and `1`; a record of fewer than three
  bytes or more than four, or holding any other byte, is invalid.
