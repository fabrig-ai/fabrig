# documentation: status

2026-11-19. Where temper's code lags or departs from [documentation.md](documentation.md).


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

- **Not yet:** 2.4: the concepts `finding` and `qa`: nothing they describe is built, no finding, mark or QA pass and no ctl group `finding` or `qa` (`../domain/findings.status.md`). Each joins the table with the part that builds it.
- **Not yet:** 2.4: the help walk `upgrade` is not written. The commands `temper-box upgrade --check` and `--back` and a start's job lines are built (`binaries.md`, 1 and 2).
- **Not yet:** 9: every area's errors brought to the rule, each with its remedy: the forge's connect refusals that ctl renders still say a bare `busy` or `no key` (`temper-client-domain/src/forge/forges.rs`, `connect_refusal`).

- **Not yet:** 2.2: of the map's pages (`../draft/archive/agent-docs.md`, section 4), the concepts `finding` and `qa`, the walk `upgrade` and the recipes "review before landing" and "a tester that cannot land" are not written.
- **Not yet:** 1, 2.1, 6 and 8: the pages are still under `temper/docs/help/`, which `temper-docs` embeds by `../` paths, and the generated pages' tests compare with the checked-in file by path [in flight: change 24663].
- **Not yet:** 3: the reference example is still under `temper/docs/examples/reference/`, and `temper-docs` has no `reference` module; its readers embed the files by path [in flight: change 24664].
