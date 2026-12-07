# steady-pages: execution

2026-11-29. How [steady-pages.md](steady-pages.md) gets built. It designs nothing: each goal writes its own design from the draft as it runs, and lands whole, with its own tests. Each is a goal the user approves. Plans use the focused and fuzzy suites alone; walks come after landing, on the user's word.

## 1. The goals

Each moves the client wire's layout, named by its fingerprint with no version moving, so at dev.fabrig.ai's redeploy after it lands an open page is refused by name and reloads once (`steady-pages.md`, section 8). None stores anything new or needs an operator's step.

| Goal | Draft parts | Needs | Walk after landing | State |
|---|---|---|---|---|
| S1, jig's watches: a delivery equal to the last taken not sent, over a digest of all the client draws from; no mark lost during a making; a busy part made again when its load frees, and a part with nothing to make it from said so; a watch reopened naming a digest, admitted afresh and answered unchanged or whole; the `inbox` subject watched by project before its window, its rows carrying jig's own card fields with a continuation, and an application's part; their focused tests and the fuzzy world | 3, 4's watch, 5's rows, 6's reopening, 7's jig tests | none | none | built by goal 24627 (jig's `client/domain/contract/watches.md`, 1.2; `client/domain/contract/parts.md`, 3 and 5; `client/domain/contract/cards.md`; `client/domain/client/watches.md`, 1; `protocol/client/README.md`, section 5; `domain/engine/views.md`, 2) |
| S2, temper on it: Home's needs and Work's needs' selection from the project's inbox watch, with temper's part of a card; Decided for you's rows carrying their task's facts in the `decided` document; `status` drawn at its first delivery, the look beside the batch; `queued` kept from the `changes` view's rules; the reads a delivery starts in one batch; Home's budget and the open-page tests | 4, 5, 7 | S1 | Home and Work left open a minute on dev.fabrig.ai, counting requests | built by goal 24630 (`../client/forge/parts.md`, 2 to 5; `../client/forge/records.md`, 6, and `../client/forge/records-status.md`, 1; `../client/pages/needs-you-state.md`, 1; `../client/pages/home.md`, 1.1; `../client/pages/home-decisions.md`, 1; `../client/pages/work.md`, 1) |
| S3, a tab shown again: skein's hidden tab keeping its stream where the connection is shared and drawing when shown; a resume, not a drop, through skein, jig and temper, its watches reopened in one batch; "Offline" for a link that fails alone; its tests on Home and Work | 6, 7 | S1, S2 | a tab hidden ten minutes, then shown | built by goal 24631 (skein's `ui/web/effects.md`, 1; jig's `client/domain/client/watches.md`, 2; jig's `protocol/browser/README.md`, 10; `../client/web/shell.md`, 1; `../client/pages/work.md`, 1, *Its budget*) |

## 2. Order

- **S1 first:** jig's watch contract and its wire, which S2 and S3 build on, in one goal so that one owner settles them.
- **S2 after S1, then S3** after both: S3's return is proved on Home as S2 leaves it.
- **Home's look** (`home-at-a-glance.execution.md`): H1 runs beside S1; H2 waits for S2.
- **Changed journey pages:** the journeys whose recorded pages change are recorded again by the goal that changes them, as `../client/web/journeys.md` says.
- **Priority:** the user's, at approval.
