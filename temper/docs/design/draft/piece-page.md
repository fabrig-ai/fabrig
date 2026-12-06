# A piece of work's own page

Draft, 2026-12-06, from a session with the user that day, whose
decisions it records. From two of the user's journeys on the web: a
line of Home's In flight opened the task's page, `/tasks/N`, which draws
a milestone or a goal in its own way, and on both the person read words
written for the agents. The user asked for `/work/N` instead, opened
from Home's lists and from the Work page: nice and in harmony with the
latest pages, written for a person, lean, the same page whatever way
started the work while its parts can be explored at any depth, and a
timeline of the work's own events. Its look was drawn first and the
user took it as drawn; this draft says it in words.

## 1. What there is today

- **Home's lines open `Task { task }`** (`../client/pages/work.md`, 1,
  *A line in flight*; the Landed rows too). That address draws a
  milestone's page (`../client/pages/milestone.md`, 3), a goal's
  (`../client/pages/goal.md`, 2) or a task's (`../client/pages/task.md`,
  2 and 3), each its own layout and words.
- **Words for agents reach the person there:** the goal's "What it is
  for" is its brief whole, with code spans, paths and a commit trailer;
  a milestone's headline joins its counts to a goal's first line and
  that goal's report headline, cut mid-title; the parts' rows carry the
  agents' own sentences under each title.
- **A piece of work** is a work root whose recipes are a way's, a chat
  excluded (`ended-work.md`, 1). The tasks below a root share its
  `work`: a milestone's goals and their changes are all of the
  milestone's work, so a goal inside a milestone is no piece of its own
  but a part of one.
- **A task's report note** is already the person's line where one is
  written: its headline is "one line a person reads first", naming no
  task, change or pull request by number
  (`../domain/agent/agents.md`, 3, *A goal's report*;
  `../domain/agent/charter.md`, 4). Its body (`Left:`, `Risk:`,
  `Decided:`, the paragraphs) is read by the closer and by the agents.

## 2. Its address

- **`Work { task }`, at `/work/<task>`,** `<task>` the number in decimal,
  as `Task { task }` is (`../client/web/addresses.md`, 1). `work` joins
  temper's reserved first segments there, so no project can be named
  `work`. Any task may be opened at it: a piece, a part at any depth, a
  task with no parts.
- **What opens it:** the name in a line of Home's In flight, a row of
  Home's Landed (its piece, or the change where it names none), the
  Work page's In flight and Ended rows once that page is built
  (`ended-work.md`, 5), a part's row on this page and the trail (both
  in section 3). Home's tag button still unfolds a line's direct tasks in place.
- **`Task { task }` stays,** reached from this page's Details: the
  brief, budget, model, transcript and the goal's and milestone's own
  pages, as today. Folding those into one detail page is later
  (section 7).

## 3. The page, top to bottom

`main.temper-main.temper-work-page`, the column Home's work pages share
(760 px), its parts 40 px apart (28 px on a phone). Every colour is a
stylesheet variable, so night follows.

1. **The head,** its parts 14 px apart:
   - **A top row:** the trail at left, 13 px `--gf-muted`: "PROJECT ·
     Work" (a link to the project's Work page, or to Home until that
     page exists), then, for a task below its root, each task on its
     requester chain from the root down to this one's requester, as
     long as the chain stays in the task's `work`, each a link to its
     `Work`, "›" between them in `--gf-faint`, each title cut with an
     ellipsis past 40 characters. At right, while the task is live, its
     acts as quiet text buttons, 13 px `--gf-muted`, 3 px by 10 px, a
     6 px radius and the hover's ground: Pause or Resume, and Close, as
     a task's page has them (`../client/pages/task.md`, 4).
   - **The title row,** 6 px below: the tag (item 5), then the title, the
     task's own first line, 24 px on 1.3, weight 500, letter spacing
     -0.01 em, 12 px apart, centred on each other.
   - **The now line** (section 4.1), 16 px on 1.6, `--gf-ink-2`, at most 660 px
     wide.
   - **The progress,** 4 px further down, where it has parts: Home's
     segmented bar (`../client/pages/work.md`, 1, *Bar*), the column's
     full width and 6 px high, one segment per part, then 10 px below
     a facts line. With no parts the facts line stands alone.
   - **The facts line,** 13 px `--gf-muted`, items 8 px apart with a
     `--gf-line-2` "·" between: the state's word as Home's line says it,
     in `--gf-signal` where Home's is, and in `--gf-good` with a ✓ for
     landed or done; the owed reds' mark, Home's "1 red"; the parts'
     count, "2 of 3 landed" where every done part landed on a landing
     branch, else "3 of 4 done"; then "since" and when it started, in
     the clock form (`../client/view.md`, 6). Ended: the outcome, "✓
     landed at 01:31", "✓ done at …", "✕ failed at …" or "– closed at
     …", and a landing's short commit, 12 px mono `--gf-faint`.
2. **Needs you,** only while a need in the task's tree waits on the
   person: one box per need, newest first, Needs you's box at its
   smallest (`../client/pages/needs-you.md`, 1). `--gf-surface`, a 1 px
   `--gf-line` border, a 12 px radius, 16 px by 20 px inside (14 px at
   the foot), and the soft shadow `0 1px 2px rgba(0,0,0,.04), 0 8px
   22px rgba(0,0,0,.06)`. In it, 6 px apart:
   - "Needs you", and " · " and the asking part's title where the asker
     is below this task, 12 px `--gf-signal`, after a 6 px
     `--gf-signal` dot;
   - the question as Needs you's row reads it, 17 px on 1.4, weight
     500, and at its right "Answer", a link to the need's own page, 6 px
     by 14 px, a 1 px `--gf-signal-line` border, an 8 px radius, the
     `--gf-signal-pale` ground and 13 px `--gf-signal-ink` words;
   - "asked at" and the clock, 12 px `--gf-faint`.

   A part that is the asking itself, as a held closer
   (`jig/docs/design/domain/tasks/lifecycle-endings.md`, 3), shows here
   alone, never as a part.
3. **Parts,** where it has any: the section head Home's sections have,
   "Parts · N", with no byline, then one line per direct delegate, in
   the order they were made, cancelled ones and closers left out, in
   Home's In flight grid and line (`../client/pages/work.md`, 1, *A line
   in flight*):
   - **live:** the tag, the title (a link, item 4), the owed reds' mark, the
     part's own bar over its parts and its count, and its state's word;
   - **ended:** the tag, the title, the reds' mark, the bar's column
     empty, the clock it ended in the count's column, and the outcome:
     "✓ landed" or "✓ done", the ✓ in `--gf-good`; "– set aside" for a
     part that ended done with nothing kept (a change ended with no
     change), "✕ failed" with the ✕ in `--gf-signal`, "– closed", the
     marks of these two in `--gf-muted`.
4. **A part's link:** to its own `Work` when it is tracked or has
   delegates of its own, live or ended, as its summary counts them;
   else to its `Task`, where its transcript is. Any depth is reached
   this way, each page's trail leading back up, and a wrong guess costs
   nothing, since `Work` draws a task with no parts too.
5. **The tag:** a piece's way, as Home's line draws it, coloured by the
   way's place in the project's offer (`../client/pages/work.md`, 1,
   *Tag*). A part's: its retained recipe name, coloured as the project's
   way of the same name where one is offered, else in the style of a
   direct task's recipe tag. A task with no recipe name shows none.
6. **The timeline** (sections 4.2 and 5), the section head "Timeline", then its lines,
   newest first, grouped by day:
   - a list in a grid of three columns, 48 px, 22 px and the rest, 10 px
     apart, and a 1 px `--gf-line-2` rail down the middle column from the
     first line to the last;
   - a day's label, "Today", "Yesterday", else the weekday and date as
     the clock form spells them, 11 px on 18 px, weight 600, letter
     spacing 0.06 em, upper case, `--gf-faint`, in the third column, 14 px
     above it (2 px for the first) and 4 px below;
   - a line, 7 px above and below, 14 px on 22 px `--gf-ink-2`: the clock,
     12 px mono `--gf-muted`, right-aligned; a dot of 9 px on the rail,
     aligned with the first line of words and ringed by 3 px of the
     page's ground; the words, with each title a link in `--gf-ink`,
     underlined only on hover, and a short commit last in 12 px mono
     `--gf-faint`;
   - its dots: a 2 px `--gf-ink-2` ring for the start; `--gf-good` filled
     for landed or done; `--gf-signal` filled for a need asked; a 2 px
     `--gf-signal` ring for a red or a conflict; `--gf-ink` filled for
     the person's own act; a 2 px `--gf-line-2` ring for a part set
     aside or closed; `--gf-line-2` filled for the rest;
   - the newest 12 lines, then "Show earlier" in the look of Home's
     folded "N more", reading the next page of each read behind it.
7. **Tell it,** while the task is live and the person may message it:
   Home's Ask line (`../client/pages/home.md`, 1.1), "Tell it" its label,
   "Add to it, change its plan, or ask it something" its placeholder,
   "Send" its button. Sent, as a goal's page sends words to its task
   today (`../client/pages/goal.md`, 2), a change of plan becoming an
   amendment shown first.
8. **The foot,** 16 px under the last part, 12 px `--gf-faint`: the
   way's own `headline` and `line` from the project's ways, "Land: The
   change you made together, checked by CI, lands in main."
   (`.temper/ways/land.toml`), by the piece's retained recipe set name,
   none where the project no longer offers it; then "Details", a link to
   its `Task`, underlined in `--gf-line-2`.

**On a phone,** under 760 px: the tag above the title, the title at
21 px; "Answer" under the question, at its left; the timeline's columns
40 px, 18 px and the rest, 8 px apart; the parts as Home's lines are on a
phone; no Tell it line, as Home has no Ask line there.

## 4. Words for a person

The page draws no word written for an agent. Everything on it is a
title, a now line, a need's question as Needs you words it, a state's
word, a way's line, or a sentence of the timeline's, which code writes.

### 4.1 The now line

- **Its agent's,** where the task has one: the headline of its report
  note (`../domain/agent/agents.md`, 3), read as a goal's page reads it,
  for any task, whatever its way: the note's scope is the task, so the
  read is kind-blind. The body, `Left:` and the rest, stay on Details.
- **Else the code's,** by its state: live with no parts, "Getting
  started: reading what was asked."; live with parts, "N of M parts
  done." or "N of M landed.", then " TITLE waits on you." where a need
  in its tree does, the asking part's title; landed, "Landed at
  HH:MM."; done, "Done at HH:MM."; failed, "Failed at HH:MM."; closed,
  "Closed by you at HH:MM." or "Closed at HH:MM.".
- **No second field.** The headline is already written for a person by
  every stock charter's words (`../domain/agent/charter.md`, 4, *Words
  a person reads first*), so a person's field beside the agents' stays
  at its default (`home-for-a-person.md`, 10). Where headlines still read
  as agents' after this lands, that field is the next step.

### 4.2 The timeline's sentences

Each line is one event, its words the code's, its holes titles:

| Event | Its words |
|---|---|
| the task made by the person | "Started by you." and, from a chat, "Started by you, from your chat “TITLE”." (the chat's title, its name where it was renamed) |
| the task made by a task | "Planned by TITLE." (the requester's) |
| its first delegates made, one batch | "Planned N parts." with their titles where two or three |
| a part made later | "TITLE added." |
| a part's first attempt | "TITLE started.", two or more at one minute in one line |
| a part ended | "TITLE landed.", "TITLE done.", "TITLE set aside.", "TITLE failed.", "TITLE closed." |
| the task's own end | "Landed on main.", "Done.", "Failed.", "Closed by you." |
| a need asked of a person in its tree | "TITLE asks you QUESTION" where the asker is a part, "Asks you QUESTION" where it is this task |
| a need answered | "You answered: CHOICE." or "You answered." |
| words the person sent it | "You added to it: “FIRST WORDS…”" |
| amended | "You changed its plan." or "TITLE changed its plan." |
| held, released | "Paused by you.", "Resumed.", "Held: REASON." as Needs you words a hold |
| its change ready, conflicted, resolved, checks started, passed, landed | "Ready to land.", "Conflicted with main.", "The conflict with main was resolved.", "Checks started for landing.", "Checks passed.", "Landed on main." |
| a red blamed on it, cleared | "N tests failed after TITLE landed.", "The red after TITLE landed cleared." |

A part's own runs and the events below a part are that part's page's,
never this one's. "main" is the change's landing branch by its name.

## 5. Its reads

All by the task's number, whatever its way; none names a label, a
template or an executor:

- **the task's document,** its requester chain up the same `work` for
  the trail, each requester read once by number;
- **its direct delegates:** its tree's depth-1 rows and its ended
  delegates' page (`Read::Ended`), merged by number as a goal's page
  merges them (`../client/pages/goal.md`, 2), with each part's own
  summary for its bar, count and whether it has delegates;
- **its report note,** as a goal's page reads it, again when the
  document's `last_activity` moves;
- **its needs:** the inbox filtered to the task's tree
  (`jig/docs/design/client/domain/contract/reads.md`, 1), open ones for
  the box, and answered ones for the timeline;
- **its history and its parts' changes:** jig's history read of the
  task with `subtree: false`, and of each direct delegate the same way,
  a page at a time as the timeline opens further
  (`jig/docs/design/domain/tasks/lifecycle.md`, 12); its changes and
  holds make lines, its attempts only "started";
- **its landings:** the forge's read `History`, filtered by change
  (`../domain/landing-history.md`, 5.1), for the task where it is a
  change and for each direct delegate that is one, its kinds mapped to
  the sentences of section 4.2;
- **its reds:** the forge's `findings` filtered by the task
  (`../domain/red-findings.md`, 10). Its filter takes goals and
  milestones today; it takes any piece too, a finding blamed on a piece
  where a landing it blames names that piece in the landing log's
  provenance, `WorkLanding` (`../client/pages/work.md`, 1, *The landing
  window*), and on a part where the landing's change is that part;
- **the project's ways,** for the tag's place and the foot's line.

The page reads again as a goal's does: its watches on the task's
document and tree, and its reads again when `last_activity` moves.

## 6. Way-blind, and contextual

- **The same page for every task.** What differs between a milestone,
  a goal, a land, a change and a project's own way is only what its
  task has: parts or none, a report note or none, a change or none.
- **A test of it:** a project with a way of its own, whose start recipe
  is a change and whose root starts two delegates of its own, shows the
  same page with its parts, its timeline and its landing.

## 7. Not here

- **The terminal's page** for the same, after the web's has been used.
- **The task's own pages** (`Task { task }`): the goal's, the
  milestone's and a task's stay as Details; folding them into the
  Tasks page's detail is later.
- **A person's field** beside the report headline (section 4.1).
- **Filtering or searching the timeline.**

## 8. Tests

- **The address:** `/work/N` reads and writes `Work { task }`; `work` is
  reserved; Home's In flight names and Landed rows, and the Work page's
  rows once built, write `/work/N`.
- **The page, in the client's domain:** a milestone with two landed
  parts and a live one waiting on the person draws the head, one need
  box, three part lines and its timeline in order; one of its parts,
  opened, draws its trail back to the milestone and its own parts; an
  ended land piece draws its outcome and commit, no parts and no Tell
  it; a piece just started draws the code's now line; a project's own
  way draws the same as the stock ways (section 6).
- **The words:** a page's text holds no task or pull request number, no
  brief and no report body; a closer is never a part; the code's now
  lines and 6.2's sentences, each event kind once.
- **A part's link:** tracked or with delegates to `Work`, else to
  `Task`.
- **The timeline:** merged newest first across its reads, equal times by
  task then event number, grouped by day; 12 lines then "Show earlier";
  a part's inner events are absent.
- **The browser:** a story opening a piece from Home and a part from the
  piece, written and compiled; it runs after landing.

## 9. How it lands

One goal, the web's page and its address, Home's links moved to it, the
findings filter by piece, and `../client/pages/address-contracts.md`,
`../client/web/addresses.md` and `../client/pages/work.md` rewritten,
and a new page document for it beside them, in the same landing. Where the Work
page's goal has landed first, its rows link to `Work` in this goal; where
this lands first, that goal links to it.
