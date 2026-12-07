# Steady pages

Draft, 2026-11-29, from a session with the user that day. Of a project's
Home on dev.fabrig.ai: "it makes too many network calls both for loading
and updating, ideally we should have it make just a handful of calls (a
few upon loading and some more for updates) and their number should be
stable and not grow with the size of in-flight workload", as Work and
Changes too; of a tab not looked at for a while, "at least looking at it
again should be fast"; and of Work, "the Work page too makes a lot of
requests once loaded, to keep up-to-date, several per second".
`archive/page-round-trips.md` holds Work's load to a budget. This draft holds an
open page to one while it stays open, Home's load to Work's, and a tab
shown again to one. It revises `archive/page-round-trips.md`'s sections 4 (a part
not made), 5 (the needs' selection) and 7 (its tests), answers its section
10, and wins where they differ. Home's look is `home-at-a-glance.md`'s.

## 1. In one page

- **A delivery says something new** (section 3): a watch's document equal
  to the one its client last took is not sent, a part not made is made
  again rather than sent missing, and no mark is lost. The rule is jig's,
  so every page gains.
- **A page reads again only what changed** (section 4): a project's needs
  come from one watch of the inbox by project, on Home and Work alike, in
  place of reads after the rail's deliveries.
- **Home on Work's budget** (section 5): the inbox's rows carry what their
  cards draw, Decided for you's rows theirs, and the status is drawn from
  its first delivery.
- **A tab shown again draws at once** (section 6): it draws what it holds,
  says nothing of a stream it let go itself, and gets back only what
  changed.
- **Proved by focused tests** (section 7), whatever the project's size.

## 2. What an open page costs today

Two recordings of fabrig's project on dev.fabrig.ai that day, read outside
this repository, give the figures; the code gives the causes.

- **Work, left open a minute** (59 s, no act): 128 reads after its batch,
  about two a second, 126 of them the same 19 bytes: the needs' selection
  (`archive/page-round-trips.md`, 5). It is read again at every `Changed` of the
  rail's `inbox` handle after its first, and jig also tells `Changed` as a
  watch goes behind and back (jig's `client/domain/client/watches.md`).
  The engine delivered that watch about twice a second with nothing in it
  changed. The milestones' list was delivered 174 times, 82 of them
  unchanged, 9.5 MB; another document 200 times, never changing.
- **Home, left open 80 s:** 115 requests, each answered in 2 to 7 s, and
  569 deliveries, 11.8 MB.
  - The goals' list went 115 times between its rows with their parts, 80
    KB, and without them, 3 KB, on the wire; the parts already decoded
    stay drawn (`../client/forge/parts.md`, 5).
  - Home's own `inbox` watch, beside the rail's, was delivered 132 times,
    each identical to the last, and each delivery started Home's needs
    again: the needs and the updates read by the project, the needs paged,
    then each card read, and sometimes its whole text or its source task
    (`../client/pages/home.md`, 1.1, *Needs you*). It never settled: in
    80 s Needs you was never drawn, and the headline said the project's
    name where its needs belong.
- **The brief** is drawn only once the `Looked` request has ended,
  answered, refused or unknown, and `status` is delivered
  (`../client/pages/home.md`, 1.1): at 9.6 s, then replaced at 42.9 s by
  the one the look had started.
- **A hidden tab** lets its stream go a minute after it is hidden (skein's
  `ui/web/effects.md`, 1), as any drop: the rail says "Offline" and the
  watches are held behind. Shown again, it reconnects as after any drop,
  opens every watch again, each delivering its whole document, and Home's
  needs start over.
- **The engine's own work grows with the project:** `status`'s queue count
  is the `changes` subject's view, built whole to be counted
  (`../client/forge/records-status.md`, 1).

## 3. A delivery says something new

jig's whole-document watches (jig's `client/domain/contract/watches.md`,
1.2); a turn's text read by offset keeps its own rules.

- **Equal is not sent:** the engine keeps the digest of the document a
  watch's client last took, over everything the client draws from: the
  layout, the subject, the window, each row's identity and fields, its
  parts, and the document's marks, an ended group's among them. A delivery
  made equal to it is not sent. Deliveries stay whole documents,
  level-triggered, nothing missed.
- **No mark is lost:** a watch marked while its document is being made
  makes it again once that one is sent or skipped. The digest moves when
  a delivery is taken, as today's one-in-flight rule counts it.
- **A part not made is made again:** a row's part refused as `busy` is
  compared as the part last sent for that row, and the engine marks the
  watch again when the load that refused it frees, so no part is left
  stale. A part that has nothing to be made from says so, apart from one
  not made. Per row and part kind the engine keeps a digest, never the
  part, and drops it as the row leaves the window.
- **What marks a watch is unchanged:** a decision touching a party's
  entries still marks its inbox, and the engine still makes the document
  to compare it. The wire and the client are spared; the engine's time is
  not (section 10).

## 4. A page reads again only what changed

- **A project's needs, one watch:** jig's `inbox` subject is watched by
  project, as the read filters it, by project membership before the
  window, a row of several projects in each; with its totals and its cut.
  Home's needs and Work's needs' selection both come from it, so the
  selection is no read at all, and its race with the rail's watch goes, the
  departure `archive/page-round-trips.status.md` records for it. The rail keeps
  its party-wide watch for its count.
- **A delivery starts no read** but what its own document asks: an ended
  group's mark moving, or a row whose card the page opens.
- **What a delivery starts goes in one exchange,** as a page's load does
  (`archive/page-round-trips.md`, 3).

## 5. Home on Work's budget

- **The inbox's rows carry their cards** (`archive/page-round-trips.md`, 10, its
  default): each row of the project's `inbox` watch carries jig's own
  fields for its card, the question and its choices, the proposal, the
  escalation, the person task, the held task and why, the result, to their
  bounds, with a continuation where the text is cut; and temper's part,
  its source's line and from line, made by the engine's root as task rows'
  parts are, under the same visibility, bounds and marks. Approvals and
  findings keep their own subjects, merged in Needs you's order
  (`../client/pages/needs-you.md`, 1).
- **Decided for you's rows** carry their task's title, lineage and ending in
  temper's `decided` document, marked as those change, in place of a read
  per task (`../client/pages/home-decisions.md`, 1).
- **Status from its first delivery:** the intro is drawn from `status` as
  soon as it comes, never waiting for the look. `home-at-a-glance.md`,
  section 3 says which sitting its headline counts, so the look moves
  nothing on the page.
- **The queue counted, not built:** `status`'s `queued` equals the
  `changes` view's queue, every member untruncated, both landing ways and
  their eligibility, kept as the queues move, from the same rules.
- **The budget:** Home's cold open, a reload among them, is drawn whole in
  two waves of two requests after its page and bundle, as Work's
  (`archive/page-round-trips.md`, 2), whatever the project's size: the stream, then
  one batch. The look is the person's act, sent beside the batch, outside
  the count as kept requests are, and only once To begin is gone.

## 6. A tab shown again

- **Drawn at once:** a tab shown draws what it holds, at once, and says
  nothing of the stream it let go. "Offline" is the link failing to come
  back, never a stream the tab let go.
- **Kept where it costs nothing:** where the browser shows the page's
  stream shares one connection with others, HTTP/2 or later, a hidden tab
  keeps it; its deliveries, now only of changes, are taken and not drawn,
  and the page draws once when shown. Where it can't tell, or over
  HTTP/1.1, where each stream holds one of the six or so connections an
  origin gets, it lets the stream go after its delay. dev.fabrig.ai
  answered over HTTP/2 on 2026-11-29.
- **Coming back** is a resume through skein, jig and temper, not a drop:
  the new stream's hello checks the party and the layout again; then one
  batch reopens the page's watches, each naming the digest of the document
  the client decoded and holds. Each is admitted afresh, its visibility
  checked, and answered unchanged only where the document made now, parts
  made, equals it; otherwise it is delivered whole, as a first delivery.
  An ended group's mark that moved asks its read, as on any delivery.
- **A frozen tab** whose stream survived carries on; one the browser
  discarded opens cold.

## 7. Proving it

Focused tests beside Work's budget, on a small project and on one at the
client's bounds, each a test contract the goal that builds it names:

- **Home's cold open** in its two waves, drawn whole, under each of its
  states, the look in either order with `status`'s first delivery.
- **An open page,** Home, Work, Goals and Changes: no request across a run
  of deliveries that change nothing; at most one exchange for a change in
  a list or a new need; a need replaced outside the rail's window drawn.
- **A tab:** kept and hidden, it draws nothing until shown, then once; let
  go, it comes back in one batch, drawn from what changed alone, with no
  "Offline" between.
- **jig's watches:** an equal delivery not sent; a mark during an equal
  making kept; a part busy then freed delivered; an ended group's mark
  moving with unchanged rows sent; a reopening matching, not matching, and
  no longer visible; and a fuzzy world in which, once quiet, the last
  document a client took is the subject's state.

## 8. Upgrades

- **The client wire's layout moves,** named by its fingerprint, no version
  moving (`../protocol/wires.md`, 9): an inbox watched by project, its
  rows' fields and part, a watch reopened by digest and answered
  unchanged. At dev.fabrig.ai's redeploy an open page of the build before
  is refused by name and reloads once.
- **Nothing stored moves:** the digests live with the watches, in memory,
  and `queued` is made again at start.

## 9. Not this draft's

- **Home's look and words:** `home-at-a-glance.md`.
- **A second visit drawn at once** from answers kept in the browser
  (`archive/page-round-trips.md`, 9).
- **The bundle's weight** (`archive/page-round-trips.md`, 9).

## 10. Open questions

- **Narrower marks:** a decision touching a party's entries marks its
  inbox even when no row of it changes, and the engine makes the document
  to find it equal. Default: compare first (section 3), and narrow the
  marks only if the engine's time shows it.
- **One stream for an origin's tabs over HTTP/1.1,** shared between them.
  Default: no; such a tab lets its stream go, as today.
