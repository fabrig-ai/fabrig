# documentation: status

2026-12-08. Where temper's code lags or departs from [documentation.md](documentation.md).


- **Design departs:** 4, 5 and 7, from the request for a budgets switch of
  2026-12-04, decided by its goal's designer: the request asked that,
  while budgets are off, the help the UI offers list neither `budget` nor
  `weekly-budget` and that other pages not link to them. The web UI and
  the TUI offer no help listing and render no help page (7), and no word
  of theirs names a budget's page, which a test of theirs holds
  (`../client/pages/shared-behaviour.md`, 1, *Budgets off*); the help
  `temper help`, `read_docs` and `see help` serve reads no configuration
  and is the same for every run (1, 4 and 5), and agents' tools stay as
  they are while budgets are off, so the pages and their links are
  unchanged.



Section 5 has no known gap in an asking charter reading the same pages
through `see help`, with `read_docs` absent from that charter's offer.

Sections 2.2 and 8 have the help and generated reference naming Ask
temper, template 5 and charter 11, with the seven-charter stock and its
executor list. No configuring-chat help or reference migration remains.

Section 8 has no known gap in the reference page `see`: `temper-engine-smith`'s
table of addresses (`see/addresses.rs`, `GROUPS`) renders it, a row an
address with its line and its `Next:` addresses, and `temper-box-shell`'s step test
`the_page_see_is_what_the_addresses_render` holds
`crates/temper-docs/help/reference/see.md` equal to that rendering. The same table
gives an unknown address's line and each answer's `see:` line.

## Gaps and departures

- **Not yet:** 2.4: settings help must explain the owner's initially empty project list, that an unconfined shell has the worker account's access, and that editing the list does not contain an attempt already assigned. [in flight: change 39466]

- **Not yet:** 2.4: the concepts `finding` and `qa`: nothing they describe is built, no finding, mark or QA pass and no ctl group `finding` or `qa` (`../domain/findings.status.md`). Each joins the table with the part that builds it.
- **Not yet:** 2.4: the help walk `upgrade` is not written. The commands `temper-box upgrade --check` and `--back` and a start's job lines are built (`binaries.md`, 1 and 2).
- **Not yet:** 9: every area's errors brought to the rule, each with its remedy: the forge's connect refusals that ctl renders still say a bare `busy` or `no key` (`temper-client-domain/src/forge/forges.rs`, `connect_refusal`).

- **Not yet:** 2.2: of the map's pages (`../draft/archive/agent-docs.md`, section 4), the concepts `finding` and `qa`, the walk `upgrade` and the recipes "review before landing" and "a tester that cannot land" are not written.
