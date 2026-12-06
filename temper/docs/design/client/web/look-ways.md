# Ways of working's look

Ways of working's look is split from [the browser's look](look.md).

The preset controls drawn in this look are retired
(`../../draft/ways-only.md`, 7). The path and stop cards still apply;
see `../pages/settings-workflow.md`, 1, for the current page.

## 1. Ways of working

- **A path's look** (`../pages/chat/conversation.md`, 3) is
  `ask-temper-ways`'s rules for the path, in `temper.css`:
  `.temper-ways-path` and its marks, under `/* ==== ui: chats ==== */`,
  which a reply's views and the chat's document use. Where skein draws an
  element otherwise than the request's page (a scene's stop a `<g>` with
  no ARIA, one SVG laid out by width where the page has two), the
  selector names what is drawn and keeps the request's declarations.
  Ask temper's page draws no ways (`../pages/ask-temper.md`, 1, the look
  request `ask-opening`): the rules of its former opening, the ways'
  region, head, card, legend, foot and last line (`.temper-ways` and
  `.temper-way-*`, the lede `.temper-ways-lede`, `.temper-starter-ways`),
  go with it, under the session's frame and under Settings', which draws
  none of them; a rule another page's markup still matches stays.
  A path's marks take no stroke but their own rules', as the request's
  page has none: skein's default stroke for a scene's marks (skein's
  `ui/web/README.md`, 10) gives way under `.temper-ways-path` by one rule of the
  path's, scoped to its drawn figure, `stroke: none` on the marks skein's
  rule names, outweighing skein's rule and outweighed by every mark's own
  (the line's, the boundary's, a person's ring, the halo, the caret, a
  focused stop's area); skein's rule stays as it is.
  Who acts is the whole story's marks (`web/whole-story/whole-story.css`,
  `.ways-*`; `../../draft/surfaces.md`, 13), orange the person's alone: a
  person's ring `--gf-paper` stroked `--gf-signal` at 2; an agent's star
  `--gf-ink`, and outlined when needed, `--gf-paper` stroked `--gf-ink`
  at 1.3 with round joins; code's square `--gf-muted`, and outlined,
  `--gf-paper` stroked `--gf-muted` at 1.3; a stop's small words 10 px
  in `--gf-faint`; the legend's agent "✦" in `--gf-ink` and its agent
  when needed the outlined star. The line's base is `--gf-line-2` at
  1.5; each rise's fade (`../pages/chat/conversation.md`, 3) is the look request's, its
  stops coloured by their tokens: a person's `--gf-signal` at .8 at its
  mark, .28 at the dotted line, `--gf-line-2` at the base; an agent's
  `--gf-ink` at .3 and .1, the whole story's lighter tone for an agent
  (`.ways-rise.a`), then `--gf-line-2`. Night takes the same tokens'
  night values.
- **How work runs' look** (`../pages/settings.md`, 2, *The page*) is the whole
  story's `web/whole-story/how.html`, its `whole-story.css` rules taken
  exactly, values and all, in `temper.css` under `/* ==== ui: how ==== */`,
  which stands after the ways' rules under Settings' marker, scoped under
  the project's frame on tokens of its own, `temper-how-*`:
  - *its column and catalogue* follow `look-settings.md`, 1, *Choosing ways*;
  - *its head* is the tabs, with Settings' intro styles only for To begin
    (`../pages/settings-workflow.md`, 1);
  - *a section's head,* `.shead`: its title and, at its right,
    `temper-how-way`, "the way: NAME", as `.shead span`;
  - *the ways,* the ways rail of `../pages/settings-workflow.md`, 1, in
    the settings look (`look-settings.md`, 1), who acts by its marks
    alone: no lanes, no pills, no colour of its own;
  - *Roles,* `whole-story.css`' `.rows` and `.role` rules taken exactly:
    a role's row `.role > summary`'s grid, 200 px for the name, its line
    small and muted, the model at its right with a "›" turning down while
    open; opened, `.role > dl`'s terms and `.role-more`'s link under its
    hairline; at 760 px and under the line under the name, the terms
    stacked; on tokens of its own, `temper-how-roles`, `temper-how-role`,
    `temper-how-role-line`, `temper-how-role-model` and
    `temper-how-role-more`;
  - *Budgets' row,* `temper-how-row`, `.row`'s grid with the first column
    200 px, its small words muted and its figure at its right;
  - *What reaches you,* `whole-story.css`' `.grid3`, `.box` and `.who`
    rules taken exactly, on tokens of its own: `temper-how-reaches`, the
    columns' grid, `repeat(auto-fit, minmax(240px, 1fr))` with a gap of
    16, so two boxes share the width and a phone stacks them;
    `temper-how-reach`, a box, its lines `.small` with no bullets' margin
    of their own; `temper-how-who-agent` and `temper-how-who-person`, the
    chip and its mark, `.who.a`'s star (`--star`, `--gf-ink`) and
    `.who.p`'s ring (`--gf-signal`); `temper-how-reach-note`, the box's
    last line, `.small.muted`; its rows under the grid Settings'
    `.setting` rows;
  - *Rules by path,* `whole-story.css`' `.shead a`, `.scroll` and `.tbl`
    rules taken exactly, on tokens of its own: `temper-how-add`, "+ A
    rule" at the head's right; `temper-how-rules`, the `.scroll` box
    that scrolls the table across on a phone; `temper-how-table`, the
    `.tbl` table, its header cells small and muted, its rows on
    hairlines; `temper-how-paths`, a row's paths, `.mono`; a row's
    sign-off What reaches you's chip, `temper-how-who-person`; an empty
    cell's "–" `.muted`; `temper-how-rules-note`, the note under it,
    `.small.muted`;
  - *What follows a landing,* `whole-story.css`' `.grid2`, `.box`, `.box
    h3`, `.chips` and `.who.c` rules taken exactly, on tokens of its own:
    `temper-how-follows`, the boxes' grid, `repeat(auto-fit, minmax(300px,
    1fr))` with a gap of 16; `temper-how-follow`, a box, its title `.box
    h3`'s 17 px at 600, its words and its lag's line `.small`, the lag's
    `.small.muted`; `temper-how-chips`, its chips' row, wrapping with a gap
    of 6; `temper-how-who-code`, code's chip, `.who.c`'s 7 px square with
    corners of 1.5 on `--gf-muted`, beside What reaches you's
    `temper-how-who-agent`;
  - *Budgets' head,* the period's words at the section head's right, as
    `temper-how-way` is;
  - *on a phone,* at 760 px and under, the column takes the frame's phone
    width and the ways rail its stop list (`look-settings.md`, 1).

## 2. Open questions

None.
