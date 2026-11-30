# adoption-person: status

2026-11-30. Where the tree's code lags or departs from [adoption-person.md](adoption-person.md).

- **Not yet:** 2 and 3: no person's own link: no `PersonLink` family, no
  `linked_person` or `linked_user`, and the lookups read the box's link
  and seeds alone [in flight: change 27102].
- **Not yet:** 4: no start, return, exchange or finishing code in the
  service, and no `GET /forges/N/link` [in flight: change 27104].
- **Not yet:** 4: no `LinkClient` or `LinkAccount`, and no `temper ctl
  forge link-client` or `forge link` [in flight: change 27120].

- **Not yet:** 1, *Only under a box*: a link restored by a connector built
  without `--box` survives when its person remains the deployment's sole
  owner. `temper-engine-domain-forge/src/link.rs`, `owner`, clears only a
  different person; `person_of` blocks new links outside the box, but
  `forges.rs`, `link`, still returns the retained one and the root's
  `forge_person` uses it. No story covers that transition.
