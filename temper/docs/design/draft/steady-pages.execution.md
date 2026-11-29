# steady-pages: execution

2026-11-29. How [steady-pages.md](steady-pages.md) gets built. It designs nothing: each goal writes its own design from the draft as it runs, and lands whole, with its own tests. Each is a goal the user approves. Plans use the focused and fuzzy suites alone; walks come after landing.

## 1. The goals

Each moves the client's wire, so at dev.fabrig.ai's redeploy after it lands an open page is refused by name and reloads (`steady-pages.md`, section 8). None needs an operator's step.

| Goal | Draft parts | Needs | State |
|---|---|---|---|
| S1, deliveries that say something new: jig's watch keeping the digest of the document its client last took and, per row, of the part last sent; a delivery equal to it, a part not made counting as the one last sent, not sent; a watch opened naming a digest answered unchanged where it matches; focused tests, and a fuzzy world in which a quiet subject's last delivery equals its state | 3, 6's reopening, 7's jig tests | none | not started |
| S2, Home on its budget, and reads after changes alone: jig's inbox rows carrying their cards' parts, its watch filtered by project; Decided for you's rows carrying theirs; Home's needs from one watch; the needs' selection read again only as the inbox's document or `needs_total` moves; the reads a delivery starts in one batch; `status` drawn at its first delivery; `queued` kept as a count; Home's budget test, and the open-page tests of Home, Work, Goals and Changes | 4, 5, 7 | none | not started |
| S3, a tab shown again: its stream kept while hidden over HTTP/2 and later, the page drawn when shown; no offline for a stream let go; its watches reopened in one batch naming their digests; its tests | 6, 7 | S1 | not started |

## 2. Order

- **S1 and S2 at once,** in parallel: S1 is jig's engine and wire, S2 temper's client and jig's inbox. S2's tests compare documents in the client, so they hold before S1 lands.
- **S3 after S1,** whose digests it names.
- **Home's look after S2** (`home-at-a-glance.execution.md`): its Needs you lines draw S2's rows.
- **Priority:** the user's, at approval.
