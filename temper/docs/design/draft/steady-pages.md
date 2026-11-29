# Steady pages

Draft, 2026-11-29, from a session with the user that day. Of a project's
Home on dev.fabrig.ai: "it makes too many network calls both for loading
and updating, ideally we should have it make just a handful of calls (a
few upon loading and some more for updates) and their number should be
stable and not grow with the size of in-flight workload", as Work and
Changes too; of a tab not looked at for a while, "at least looking at it
again should be fast"; and of Work, "the Work page too makes a lot of
requests once loaded, to keep up-to-date, several per second".
`page-round-trips.md` holds Work's load to a budget. This draft holds an
open page to one while it stays open, Home's load to Work's, and a tab
shown again to one, and answers that draft's section 10. Home's look is
`home-at-a-glance.md`'s.

## 1. In one page

- **A delivery says something new** (section 3): a watch's document equal
  to the one its client last took is not sent, and a row's part the
  engine couldn't make this time counts as the one it last sent. The rule
  is jig's, so every page gains.
- **A page reads again only what changed** (section 4): no read follows a
  delivery that changed nothing it depends on, and what one delivery
  starts goes in one exchange.
- **Home on Work's budget** (section 5): the inbox's rows carry what their
  cards draw, as task rows carry their parts; Home's needs come from one
  watch; its status is drawn from its first delivery.
- **A tab shown again draws at once** (section 6): it keeps what it drew,
  says nothing of a stream it let go itself, and reopens its watches
  naming what it holds, so that only what changed comes back.
- **Proved by focused tests** (section 7): each page's load in its waves,
  an open page's update in one exchange or none, a tab's return in one
  batch, whatever the project's size.

## 2. What an open page costs today

Two recordings of fabrig's project on dev.fabrig.ai that day, read outside
this repository; the figures are theirs.

- **Work, left open a minute** (59 s, no act): 128 reads after its batch,
  about two a second, 126 of them the same 19 bytes: the needs' selection
  (`page-round-trips.md`, 5), read again at every delivery of the rail's
  `inbox` watch, which the engine sent about twice a second with nothing
  in it changed. The milestones' list was delivered 174 times, 82 of them
  unchanged, 9.5 MB; another document 200 times, never changing.
- **Home, left open 80 s:** 115 requests, each answered in 2 to 7 s, and
  569 deliveries, 11.8 MB.
  - The goals' list flipped 115 times between its rows with their parts,
    80 KB, and without them, 3 KB (`../client/forge/parts.md`, 5); one
    milestone's row 108 times, with its headline and without.
  - The inbox's two watches, the rail's and Home's own, were delivered
    135 and 132 times, each identical to the last, and each delivery
    started Home's needs again: two reads by the project, their pages, then
    a read per card (`../client/pages/home.md`, 1.1, *Needs you*).
  - It never settled: in 80 s Needs you was never drawn, and the headline
    said the project's name where its needs belong.
- **The brief** is drawn only once `Looked` is answered and `status`
  delivered (`../client/pages/home.md`, 1.1): at 9.6 s, then replaced at
  42.9 s by the one the look had started.
- **A hidden tab** lets its stream go a minute after it is hidden (skein's
  `ui/web/effects.md`, 1), and the rail says the page is offline. Shown
  again, it opens a new stream and every watch again, each delivering its
  whole document, and Home's needs start over.
- **The engine's own work grows with the project:** `status`'s queue count
  is the `changes` subject's, built whole to be counted
  (`../client/forge/records.md`, 11).

## 3. A delivery says something new

- **Equal is not sent** (jig's `client/domain/contract/watches.md`, 1.2):
  beside a watch's mark and window, the engine keeps the digest of the
  document its client last took. A delivery computed equal to it is not
  sent, and the watch waits for its next mark. Deliveries stay whole
  documents, level-triggered, with nothing missed: the next one sent has
  every change.
- **A part not made is no change** (jig's
  `client/domain/contract/parts.md`): a row whose part is `busy` this time
  is compared as if it carried the part last sent for it. A delivery whose
  only difference is parts not made is not sent; one with another change
  is sent with them not made, and the client keeps the parts it decoded
  (`../client/forge/parts.md`, 5). Per row, the engine keeps a digest,
  never the part.
- **What marks a watch is unchanged:** a decision touching a party's
  entries still marks its inbox, and the engine still computes the
  document. The comparison spares the wire and the client; narrowing the
  marks is section 10's.
- **A watch reopened naming what it holds** (section 6) is answered
  unchanged, with no document, where its digest matches.

## 4. A page reads again only what changed

- **A read follows a change, never a delivery alone:** the needs'
  selection is read again when the inbox's document changed or `me`'s
  `needs_total` moved, which section 3 makes the same as a delivery; the
  client also counts a move only where the document's bytes differ from
  the last it took, so an engine of the version before costs no reads.
- **One delivery, one exchange at most:** the reads a delivery starts go
  in one batch, as a page's load does (`page-round-trips.md`, 3).
- **Ended groups by their mark** stay as they are
  (`../client/forge/parts.md`, 6).

## 5. Home on Work's budget

- **The inbox's rows carry their cards** (`page-round-trips.md`, 10, its
  default): each row of jig's `inbox` subject, its watch's and its read's,
  carries what its card draws, the question, proposal, escalation, person
  task or result and its source's line, as an application's part made by
  the engine's root through its connector, marked when what it is made
  from changes, as task rows carry theirs (`page-round-trips.md`, 4). No
  read per card.
- **Home's needs from one watch:** the inbox watched filtered by the
  project, its rows whole, in place of Home's party-wide watch, its reads
  by the project and their pages. The rail keeps its own watch for its
  count.
- **Decided for you's rows** carry what they draw the same way, in place
  of a read per row (`../client/pages/home-decisions.md`, 1).
- **Status from its first delivery:** the intro is drawn from `status` as
  soon as it is delivered, without waiting for `Looked`'s answer; the look
  is still sent once on entering. `home-at-a-glance.md`, section 3 says
  what the intro reads, and it is never blank: its headline is the
  client's.
- **The queue counted as a count:** `status`'s `queued` is kept as the
  landing queue moves, not by building `changes` whole.
- **The budget:** Home's cold open, a reload among them, is drawn whole in
  two waves of two requests after its page and bundle, as Work's
  (`page-round-trips.md`, 2), whatever the project's size: the stream,
  then one batch.

## 6. A tab shown again

- **Kept over HTTP/2 and later:** where one connection carries the origin's
  streams, a hidden tab keeps its stream. Its deliveries, now only of
  changes, are taken and not drawn; the page draws once, when shown. Over
  HTTP/1.1, where each stream holds one of the six or so connections an
  origin gets, it lets its stream go after its delay, as today (skein's
  `ui/web/effects.md`, 1). The platform tells the application which it
  has. dev.fabrig.ai answered over HTTP/2 on 2026-11-29.
- **A stream let go is not offline:** the page keeps drawing what it holds
  and the rail says nothing of it. Offline is a stream that fails to come
  back, or a watch refused.
- **Coming back:** the new stream's hello, then one batch reopening the
  page's watches, each naming the digest of the document it holds. Those
  unchanged answer so, and only what changed is delivered; Home's needs
  don't start over. A browser that froze the hidden tab whole comes back
  the same way.

## 7. Proving it

Focused tests beside Work's budget (`page-round-trips.md`, 7), on a small
project and on one at the client's bounds:

- **Home's cold open** in its two waves, drawn whole, under each of its
  states.
- **An open page,** Home, Work, Goals and Changes, sends nothing across a
  run of deliveries that change nothing, at most one exchange for a change
  in a list or a new need, and draws the change.
- **A hidden tab** with its stream kept draws nothing until shown, then
  once; one whose stream went comes back in one batch, drawn whole from
  the deliveries of what changed alone, with no offline drawn between.
- **jig's watches:** a mark that leaves the document equal sends nothing;
  a row whose part is busy sends nothing; a reopening naming a matching
  digest is answered unchanged; and in a fuzzy world of decisions, the
  last document a client took always equals the subject's state once
  quiet.

## 8. Upgrades

- **The client wire moves:** a watch's opening names a digest and its
  answer may be unchanged; the inbox's rows gain their parts. At
  dev.fabrig.ai's redeploy an open page of the version before is refused
  by name and reloads (`page-round-trips.md`, 8).
- **Nothing stored moves:** the digests live with the watches, in memory.

## 9. Not this draft's

- **Home's look and words:** `home-at-a-glance.md`.
- **A second visit drawn at once** from answers kept in the browser
  (`page-round-trips.md`, 9).
- **The bundle's weight** (`page-round-trips.md`, 9).

## 10. Open questions

- **Narrower marks:** a decision touching a party's entries marks its
  inbox even when no row of it changes, and the engine computes the
  document to find it equal. Default: compare first (section 3), and
  narrow the marks only if the engine's time shows it.
- **One stream for an origin's tabs over HTTP/1.1,** shared between them.
  Default: no; such a tab lets its stream go, as today.
