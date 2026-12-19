# jig: unbuilt across areas

Asked for and not built, where the work spans jig's areas or is the example application's, one line each, naming the document it came from. Each area's own work is in the `unbuilt.md` beside its map. The map is [`README.md`](README.md).

## The example application, `ops`

- Reads charged to the observability connector's request budget: each read's answer is bounded in bytes and counted as a call to the fake production, but `jig-ops-domain-observability` keeps no request budget to charge. From the example application's design (`examples.md`) and its status file.
- The request story through `ops`'s root: Q asks an environment chat for a week's staging environment, its cost is proposed and accepted from Q's pool, the week's timer wakes the provisioning task, and its closing tears the environment down; only the infrastructure connector's own world covers the teardown on release. From the example application's design (`examples.md`) and its status file.
- The queue for the staging pool's last slot, where a second request waits until the first environment is torn down, and the month of alerts, where a watch runs across a period's reset and its live triages keep the period that funded them, as `ops` stories. From the example application's design (`examples.md`) and its status file.
- Crash cuts for every `ops` story: the conformance world crashes at each commit only the alert, the night and the person on call's stories; the shrinking pool, the narrowed policy and the standing task run uncut. From the example application's design (`examples.md`) and its status file.

## Crates' names

- The views child's world, `jig/tests/views`, runs in the engine's tests under a client crate's name, `jig-client-views-world`, with no reason written; the crates' naming rules give a crate in the engine's process the engine's name. From jig's crate names document (`crate-names.md`) and its status file.

## Questions

- Question: whether `ops`'s watch is a procedure that makes triage tasks, as built, or a coordinator agent, woken rarely, that triages itself. From the example application's design (`examples.md`).
- Question: whether the observability connector's classification, with a wake policy batching what it lets through, is enough before a cheap model triages `ops`'s alerts. From the example application's design (`examples.md`).
- Question: whether a task keeps its template's grace as a value, so that closing a chat honours its own template's grace at the price of a stored format; default: a deployment's close gives the grace `ops` configures, and a person's close that of the chat template the client offers. From the example application's design (`examples.md`).
