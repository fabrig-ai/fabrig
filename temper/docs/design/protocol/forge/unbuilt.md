# The forge's protocol layer: unbuilt

What the area's old documents and the draft it converted asked for that the code does not build, one item a line, with the document it came from.

- A Forgejo forge with a webhook secret and no webhooks' listener is handed no secret and polls alone, but nothing names it in the log, where it should be named once (the forge protocol's README, engine.md and their status files).
- A GitHub `Connect` while the clients' listener is at port 0 is not refused (engine.md and its status file).
- Rows in jig's secrets' store of a forge with no record are left as they are, but not named once in the log at start (the forge protocol's README, engine.md and their status files).
- A removed forge's git identity keeps its grant in jig's accounts until a restart: the removal takes its values out of temper's identities' table alone, so a Forgejo identity's unbounded grant holds its room in jig's table (engine.md and its status files).
- The idle cost check: over an idle span, the calls made held to a bound computed from the limits (the keep-up listings every `poll`, held pull requests on their backoff, the slow pass every `slow`), where the worlds compare history sizes alone (the forge protocol's README and its status files).
- A deleted or suspended GitHub installation, or a listing that finds a repository left its installation, marks the adoptions it covers; the root keeps each installation's suspended flag but marks no adoption (engine.md and engine.status.md).
- The agent's job-log read taking a step, to read the end of another step's log of the same attempt, each answer listing the job's steps (number, name, status) (ci-on-forgejo-17).
- The agent's job-log read taking a search: Forgejo's `logs?attempt=<a>&q=<string>`, with `qi=true` to ignore case and `step` when one is named, answering the lines that hold the string up to the tool's limit and `truncated` when more came (ci-on-forgejo-17).
- Question: may a repair's agent answer that a failure is flaky and ask for a re-run instead of pushing a head? The default was no: a repair pushes a head or fails, and only the runner's failures are re-run (ci-on-forgejo-17).
- Question: should `reruns` be set per project, for a project with an unreliable runner? The default was one bound for every change, in configuration (ci-on-forgejo-17).
