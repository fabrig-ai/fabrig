# copy: status

2026-12-05. Where the tree's code lags or departs from [copy.md](copy.md).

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
- **Not yet:** 10, *The pane* and *The quiet line*: Esc does not fold
  the pane; the quiet line says "pane: half · Ctrl-o widens" and
  "since BRANCH · PgUp PgDn scroll · Ctrl-o folds" [in flight: change
  34991].
- **Not yet:** 10, *A busy forge* and *The last turn*: a read whose
  forge read was refused busy is drawn as a refusal, "connector
  admission busy", and not asked again; with no turn answer held, the
  last turn draws nothing [in flight: change 34987].
