# box-ripgrep: execution

2026-12-02. How [box-ripgrep.md](box-ripgrep.md) gets built. It designs nothing: its goal writes its own design from the draft as it runs, and lands whole, with its own tests. Plans use the focused and fuzzy suites alone, world tests among them; walks come after landing, on the user's word. Main stays redeployable to dev.fabrig.ai at every landing, and each build talks to the one before it.

## 1. The goals

| Goal | Draft parts | Needs | State |
|---|---|---|---|
| R1, ripgrep fetched by the box: ripgrep 16.0.0's pin in `temper-fetch`, its three platforms' digests and sizes; the box's background fetch at its start where no `rg` is found, by Forgejo's machine and host into the cache, bounded by the pin's size, under a lock, retried while the box runs, seen in the box's log alone; the cache's directory appended to the agents' `PATH` in a box that fetches; smith's start refused, naming ripgrep, where its run is offered `list` or `search` and no `rg` is found, `/usr/bin/rg` the fallback only where it is a file; the refusal's words kept on the task's hold | 3, 4, 5, 6 | the files on fabrig.ai, there since 2026-12-02 | not started; waits for the user's approval |

## 2. Order

- **On the user's approval,** alone.
- **After landing:** a walk, on the user's word, starts a box on a machine with no `rg` and sees its first coding run search and list with the fetched one, nothing of the fetch shown on the web or the TUI; and starts one with the fetch refused, its coding run held with the refusal's words.
