# Findings on Home

This document holds findings, drawn, split from [`home.md`](home.md).

## 1. Findings, drawn

- **Findings, drawn** as context for questions (`needs-you-terminal.md`, 1,
  **A group of findings**). Home draws no standalone finding cards, and no
  finding adds to its Needs you count. A question with findings counts
  once like any other question (`needs-you-state.md`, 1). The cards appear
  where Home's Needs you is, on Home on All projects
  (`home-across-projects.md`, 1); a project's Home draws no needs
  (`home.md`, 1, *What left it*). The TUI's launchpad
  (`../tui/pages/launchpad.md`) keeps its own lines.
  - *Severity, drawn:* a glyph of three bars, a `temper-severity` span
    with `temper-severity-low`, `temper-severity-medium` or
    `temper-severity-high`, holding three empty spans, 3 px wide and 5,
    8 and 11 px tall, bottom-aligned, gap 1.5 px: one filled for low, two
    for medium, three for high, the rest at .28 opacity, in `--gf-faint`
    for low, `--temper-amber` for medium and `--gf-signal` for high. The
    mockup's `data-severity` is a class here, since a view node holds no
    data attribute. Its name and its hint, so its label and its tooltip,
    are its word: "low severity", "medium severity", "high severity".
    It is the browser's alone: in the terminal it prints nothing, and a
    part that draws it says the severity's word there where its own words
    don't already (*A finding's row*; 1, *Its line*). One view function draws
    it, `findings::severity(b: &mut Builder, words: &Words, severity:
    w::Severity)`, public in `temper-client-view-work`'s
    `pages::findings`, for every part here and for the triager's groups
    after them (`../../draft/home-for-a-person.md`, 5).
  - *A chip of findings,* `temper-chip` with `temper-chip-low`,
    `temper-chip-medium` or `temper-chip-high`, takes its highest
    severity's ground: low `--gf-hover`; medium `--temper-amber-pale`, its
    ink `--temper-amber`, its border that amber at 35%; high
    `--gf-signal-pale`, its ink `--gf-signal-ink`, its border
    `--gf-signal-line`; medium and high in weight 500. It holds the glyph,
    then its words. `findings::chip(b: &mut Builder, words: &Words,
    severity: w::Severity, label: &[u8])`, beside `severity`.
  - *A finding's row,* in `temper-finding-rows`, a list with a rule above
    it, a row an item with a rule under it, padding 9 px 0, gap 12 px,
    14.5 px: its glyph; its title as text, not a link; its kind, only
    where the rows' findings are of more than one kind; and its age, its
    span since it was filed, at the right in `temper-finding-when`, 12 px
    in the mono face, faint: "qa · 1 d", or "1 d". In the terminal:
    "TITLE · high · qa · 1 d".
  - *A group's card,* a question about a group of the triager's findings
    (`needs-you-terminal.md`, 1, **A group of findings**;
    `../../draft/home-for-a-person.md`, 5), a `temper-need-card` on Home
    in its place among the cards, as `home.html`'s first three draw it:
    - *its from line,* mono, `temper-need-from`: on Home on All projects
      the project's chip; then its chip of findings, "3 bugs", "3 CI
      faults", on its highest severity's ground, its count its rows' in
      digits and its noun, or "3 findings", "1 finding" with none; then
      its phrase, " · " and "the oldest 1 d", its oldest row's span (`../view.md`, 6),
      or its one row's span alone: "in temper · the oldest 1 d", or "the
      oldest 23 h" with no phrase; " · later" on a card marked later;
    - *its question,* in `temper-ask-question`, as a question's card has
      it;
    - *its rows,* in `temper-finding-rows`, a row a finding in its line's
      order (*A finding's row*), each kind said only where the rows hold
      more than one ("qa · 1 d" beside "review · 16 h"; "1 d" where all
      are flakes); a row's title is text, no link (`needs-you.md`, 1, *A
      group of findings*);
    - *its context,* in `temper-ask-context` and `temper-group-context`,
      14 px, muted, no margin, where it has one;
    - *its reason line,* a question's (`needs-you.md`, 1, *Why it reached
      you*), unless Home on All projects says it once (`home-across-projects.md`, 1, *Needs you*);
    - *its acts,* a question's: its choices, the recommended one first and
      primary with "recommended", the others quiet, then "Tell it something
      else", the link that opens *Needs you* at its card; a choice answers
      in place, with its held send and its Undo.
    - *On a phone,* as another question's card: its from line, its
      question, its recommended act full width, then "More"; its rows,
      context and reason line are left to *Needs you*.
    - *In the terminal,* its parts print as words: the from line "3 bugs ·
      in temper · the oldest 1 d", its question, a row a line "TITLE · high
      · qa · 1 d", its context, then its choices and "Tell it something
      else" as a question's.
    - *Its line:* on Home on
      All projects, as the fourth of four open cards, *More*'s line draws
      its glyph, its highest severity's, then its from line's words, "3
      bugs in temper · the oldest 1 d"; in the terminal "One more: 3 bugs ·
      high · in temper · the oldest 1 d" (`home-across-projects.md`, 1).

## 2. Open questions

None.
