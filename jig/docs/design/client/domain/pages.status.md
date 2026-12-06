# pages: status

2026-11-19. Where jig's code lags or departs from [pages.md](pages.md).


- **Not yet:** 3, *Live and bounded*: the needs past the engine's cached prefix are read from the store, which holds none [in flight: change 7577].
- **Not yet:** 5.1: a task's title is its spec's first line, a renamed task's name beside it [in flight: change 36854].

- **Not yet:** 6.5: the policy section shows no template overrides. 7: connectors' request budgets. 12.1: `pages::owed` is no function of its own: `after_page` builds the owed cards inline (`jig/crates/jig-client-view/src/tree/pages.rs`), so an application cannot place them apart.
