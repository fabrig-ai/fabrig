# The TUI's Status tab

This document holds the launchpad's Status tab, split from
[`launchpad.md`](launchpad.md).

## 1. Status

The fourth tab (the user's request of 2026-12-05: "read on demand
… as a small version of the web's Home"), named Status since it holds
more than the brief (the user's word of 2026-12-06): the project's
headline, its brief whole, the person's work in flight and the project's
ended work. Illustrative, at 80 columns:

```
 Chats 12   Needs you 3   Team 4   Status                          Tab switches
                                   ──────
 Three pieces of work landed since you last looked. Three things need you.

  • CSV export is in review, its last two changes queued to land.
  • Porter is held on its budget, and the kache change broke two of the suites
    that Prover is repairing.
                                           Written by the status agent at 07:42

 Your work in flight
   goal       Porter's budget       held: budget            0 of 2    yesterday
   milestone  Monthly totals and…   waiting on 2 delegates  1 of 3  today 07:50
   goal       csv-export            ✶ Working               2 of 3  today 07:42

 Ended
   change     Index ended work                              26 min  ✓ landed
   milestone  Store shape                                      3 h  ✓ done
   Show more
```

- **Read on demand:** nothing of it is read until its tab first shows
  on the project's launchpad. The host gives the root
  `boundary::Event::StatusTab { shown: true }` in the report after which
  the Status tab first stands on the screen, and `shown: false` in the
  one after which it no longer does, another tab, another page or the
  launchpad left among them (`../host.md`, 1, *The launchpad's reads*).
  The root opens the tab's reads (`launchpad.md`, 2) at the first `shown: true` on the
  project's launchpad and keeps them from then; the browser, which
  gives none, reads Home's status as ever.
- **While it reads:** until the project's status has answered
  (`../../pages/README.md`, 4: delivered, too large, or none to ask for
  a project To begin), a blank row and "Reading PROJECT's brief…"
  (`tui-hint`), alone; then its parts together, so that none above the
  work moves. Each is drawn as its read answers after that.
- **The headline:** Home's landed sentence and its needs sentence, as
  the browser's Home on the project says them
  (`shared::home_headline`, `launchpad.md`, 2, *The view's words*), "4 pieces of work
  landed since you last looked. One thing needs you.", one paragraph,
  bold (`tui-headline`), never the brief's sentence, the headline being
  code's.
- **The brief whole,** as the web's Home draws its brief
  (`../../pages/home.md`, 1.1, *The brief*), the user's request of
  2026-12-05: the project's latest brief, new to the person or not
  (its status's `brief`, where `home::Facts::brief()` holds only a new
  one), a blank row under the headline, then its points, every one in
  order, each a bullet (`tui-points`): a "•" in the dim colour one
  column in from the headline's first, a space, then the point's words,
  wrapping under its own words and never cut, where the web draws at
  most four, each cut to its line; then the byline in the web's words,
  `HomeByline`'s "Written by the status agent at HH:MM" (`tui-byline`,
  aligned to the end), HH:MM the brief's `at` in the view's clock
  (`../../view.md`, 6, *clock*). With no brief, none of them; refused
  as too large, the refusal's line in their place. While the project's
  status agent is off, no brief part at all: no points, byline, writing
  line, or deferred or unpaid line, the headline, Your work in flight
  and Ended drawn as with it on (`../../pages/home-status-agent.md`, 3).
- **Your work in flight** (the same request, after a milestone of the
  user's was missing from "Your goals"): the head "Your work in flight"
  (`tui-head`) and under it `pages::launchpad::work` (`launchpad.md`, 2), the person's
  own pieces of work in the project that have not ended: the pieces
  Work's In flight lists (`../../pages/work.md`, 1, *What goes where*:
  a task naming its way in `recipes` that is its own work, a milestone
  one row with its goals inside it, a chat none), those whose requester
  is the person or whose `WorkPart` holds a `source_chat`, which it
  holds only for whoever accepted the offer that started it in their
  chat (`../../forge/parts.md`, 3); in In flight's order, what needs
  attention first (waits on you, held, failed, repairing, then reds
  owed), then newest started; in the window (`launchpad.md`, 1). Each row, its columns
  aligned down the list (`launchpad.md`, 1, *Their rows*): the way's tag, its
  `recipes.name` ("milestone", "goal", "change", "land"), in a column
  as wide as the widest tag, painted by the way's place in the
  project's offer, `tui-way-1` to `tui-way-6` (`../theme.md`, 1, *The
  ways' colours*), past six or no longer offered `tui-hint`; its
  title, cut at a word with "…"; its state, as a chat's (`launchpad.md`, 4), the view's
  `shared::chat_state` of its line (`StatusTab::line`) painted by its kind, but where
  In flight's line says its piece is moving: a change says what In flight's line says
  of it, its step or its way's word ("implementing", "repairing", "in review",
  `../../pages/work.md`, 1, *A change's step*), and a piece that is no change says its
  way's word where its root's part sends one (*A way's word*, there), each painted as
  working, the same piece reading the same on the web and here;
  "N of M" (`tui-hint`), its `delegates_done` and `delegates_total`,
  where it has direct tasks; and its last activity, dated, at the row's
  end. Enter, Right or `o` on one opens its page on the web
  (`/tasks/T`), as `/web` does (`launchpad.md`, 7, *The list*). Left out with none and
  until its reads answer; refused as too large, the refusal's line under
  the head.
- **Ended** is the project's history below Your work in flight, not a
  personal filter on it. It draws the web list's order and facts
  (`../../pages/work.md`, 1, *The Work page*): way, title, short age
  since it ended and marked outcome. Use the same way colours as the
  live list, leaving the tag blank when unnamed. Full titles open the
  task page through the usual row keys; summary-only rows have no
  opener. The rows share Status's window. With a continuation, even on
  an empty cut page, the last selectable row is "Show more", with
  Enter or Right asking for the next page (`keys.md`, 3). The composer
  keeps its keys. Leave out the section with neither rows nor a cursor.
- **The look** (`../../pages/home.md`, 1.1, *The look*): the
  launchpad's looks go only while the Status tab shows, since only it shows
  what a look says was seen: the first once the status is delivered
  after the tab's reads open, the entry look, whose sitting the headline
  counts from; then one every 10 minutes while it shows; none while
  another tab shows or the launchpad is left; one at once as it shows
  again, as Home shown again after being hidden. So "since you last
  looked" counts from the person's last sight of the Status tab, or of the web's
  Home.
- **Reaching it:** Tab, or `4` from the list (`keys.md`, 2); no
  command opens it, `/brief` gone (`README.md`, 2, *Offered*).

## 2. Open questions

None: what the tab leaves open is `launchpad.md`'s.
