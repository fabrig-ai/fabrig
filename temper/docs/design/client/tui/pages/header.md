# The TUI's header

The user's request `tui-14` of 2026-11-15, after pi's, drawn as its
mockups by `tui-16` of the same day: a blank row and two lines at the
top of the launchpad and, in front of a box, of the welcome and the
starting screen (`../box.md`), where those drew the framed region
`tui-top`; then a blank row. Illustrative, in front, at 150 by 39, and
out of front, the first row blank in both:

```

  ▄█▀▀   temper 0.0.0 (b948f40d6df1)
 ▄█▄█▄█  temper box · a whole deployment on this machine
```

```

  ▄█▀▀   temper 0.0.0 (b948f40d6df1)
 ▄█▄█▄█  127.0.0.1:8367
```

- **The region** `tui-header` (`../theme.md`, *Its regions*): at the
  top, a blank row, then its two lines, no border and a padding of 1, so
  that the mark starts at the window's second column, the column the
  body's sections start at (`tui-sections`, padding 1), and the mark's
  lower row lines up with the body's text (the user: "let's reduce the
  left side padding of the text to 1 blank instead of 2"); a blank row
  under it, before the body's first section. The blank row on top is
  the header's own, wherever the header stands (the user: "I'll put a
  blank line on top"). It holds nothing but the mark and its two lines:
  no project, no state, no notice.
- **The mark,** fabrig.ai's factory, its smoke, chimney and sawtooth
  roof: six cells by two lines, in half blocks as pi draws its logo,
  each cell two square pixels, the upper and the lower. Its pixels, six
  by four, top to bottom, `C` cyan `#00C4FE` (`tui-mark-cyan`), `B`
  blue `#1B76FD` (`tui-mark-blue`), `V` violet `#8E2CF8`
  (`tui-mark-violet`), `.` none:

  ```
  ..CCC.
  .BC...
  .B.V.V
  BBVVVV
  ```

  A cell with no pixel is a space; with both of one colour, `█` in it;
  with the upper alone, `▀`, and with the lower alone, `▄`, in its
  colour; with two colours, `▀` in the upper's on the lower's as its
  background, which no cell of this mark has. Its rows are so ` ▄█▀▀ `,
  blue, cyan, cyan and cyan, and `▄█▄█▄█`, blue, blue and violet four
  times. Its colours are the brand's, the same in both themes, drawn at
  the terminal's depth (`../theme.md`, *The colours' depth*).
- **A terminal that can't draw it:** Apple's Terminal, where pi falls
  back too, its block elements drawn with gaps between rows: the binary
  reads `TERM_PROGRAM`, and `Apple_Terminal` there is `Start.plain`
  (`../host.md`, 1). With it the mark and the two cells after it are
  left out, and the two lines start at the region's padding, one column
  in, as the body's sections do: the word "temper" alone stands where
  the mark was. The blank row on top stands as with the mark.
- **Its first line,** two cells after the mark: "temper" (`tui-name`),
  then a space and the build as `temper --version` prints it after
  "temper ", its version and commit, "0.0.0 (b948f40d6df1)"
  (`tui-hint`): `Start.version`. An empty one, a recording's from
  before it, draws "temper" alone.
- **Its second line,** under the first's start: in front of a box,
  "temper box" (`tui-name`; the view's word, `../../pages/welcome.md`,
  1, *Its frame*), " · " (`tui-faint`) and "a whole deployment on this
  machine" (`tui-hint`), the TUI's own words, where the browser's
  welcome keeps "on this machine, to try it" (the user's word);
  elsewhere, the place the TUI is on, as the origin names it
  (`tui-hint`): `place(origin, false)`, a box out of front among them
  (`../directory.md`, 1, *Naming the place*).
- **What the framed top held** goes under it: on the launchpad,
  "Connecting to PLACE" (PLACE as the second line names it), out of
  date in front and a sign-in not kept (`launchpad.md`, 1, *Before a
  project*), or with a project the tab row; the headline, the brief
  and its byline and the playground's banner are the Status
  tab's (`launchpad.md`, 3); on the welcome, out of date, its first
  section (`../box.md`, *The welcome*). The project's name and
  "playground" are the quiet line's alone (`README.md`, section 1, *The quiet line*;
  `../box.md`).
- **Narrow:** a line wider than the window, its padding counted, is cut
  at its end by skein (skein's `ui/screen.md`, 5.2); the mark is never
  left out for the width.
- **Not the header:** the sign-in screen keeps its framed top, which
  holds its form, and a talk its framed head, which holds the role
  (`talk.md`, section 1); a chat has no header. The request named the
  welcome and the launchpad, and neither of those two holds what the
  header holds.
- **Its tests:** rows of the view for the blank row on top, the mark's
  cells, columns and tokens, the plain start at column 1, the two places
  and an empty version; golden frames at 80 by 24, dark and light, of
  the launchpad and the welcome with it, and at 150 by 39 of the welcome
  in front, the request's frame (`tui-16`'s rows, `../box.md`, *The
  welcome*).
