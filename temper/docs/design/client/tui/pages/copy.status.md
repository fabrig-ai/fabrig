# copy: status

2026-12-12. Where the tree's code lags or departs from [copy.md](copy.md).


- **Not yet:** 5, *While it is asked*: nothing is drawn while an accept is asked, and an Enter meanwhile sends nothing and says nothing [in flight: change 39951].
- **Not yet:** 6, `landing` and `not_landed`, and *Accepted already*: the wire has neither, and an accepted offer is refused "it has landed" [in flight: change 39949].

- **Design departs:** 10, *Each run's* and *A turn's changes in the
  conversation*: the request has every turn that changed files end
  with its row; a chat opened again draws one for its latest ended run
  alone, and one for each run that ends while it is open, since the
  engine keeps the latest attempt's turn span alone
  (`../../../domain/copies/changes.md`, 2), and keeping each turn's
  would take a stored field, a wire variant and a forge-reading read
  per past turn as a chat opens. Ctrl-o shows the whole change and the
  last turn either way. Decided for Free, 2026-12-05.
- **Design departs:** 10, *Loading the diff*: the request has a bar
  with how much has arrived replace the line after about a second, or
  else "Loading the diff · 28 KB so far"; the line says the time waited
  instead ("Loading the diff · 3 s"), since the terminal holds nothing
  of a read's answer until it is whole: the engine answers once its
  forge reads are in, and jig's client hands each answer up whole, so a
  bar or a byte count would stand still, then jump. The request's own
  words make the line or a time all that is honest there. Decided for
  Free, 2026-12-06.


- **Departs:** 8: on an immediate quit, the terminal clears its attend
  deadline and sends no `Act::Attend { chat, leave: true }`, because
  native shutdown closes the transport in the same step. The engine's
  lease ends attendance within 90 seconds. Every other way of leaving
  sends the leave, including a staged box stop, `/new`, Left at the
  box's start and leaving for another screen.
- **Design departs:** 2 and 10, *Its reads*: the user's request of
  2026-12-05 put the pane's work in `temper-client-tui` alone; its reads
  are the root's (`temper-client-domain-pages`, `Chat::copy_changes`),
  since every read a page draws is the root's and the TUI makes none,
  made where the root serves the terminal alone, so the browser stays
  unmoved as the request wants. The base span asks its diff at half
  too, where the request read it without: the root reads no width and
  half shows as all below `HALVES`, and the diff adds no forge read.
  The goal's designer's choice, 2026-12-05.
