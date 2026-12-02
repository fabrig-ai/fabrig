# box-ripgrep: status

2026-12-02. Where the design lags or departs from [box-ripgrep.md](box-ripgrep.md).

- **Design departs:**
  - 4.1 and 5: an agents' environment with no `PATH` fetches nothing and gains none ([../../protocol/setup/box.md](../../protocol/setup/box.md), 1; [../../protocol/configuration/figures.md](../../protocol/configuration/figures.md), 6), where the draft fetches wherever that `PATH` holds no `rg` and appends to it. A `PATH` of the cache's one directory would hide every other program from the agents' commands, which a shell finds by its own default where there is no `PATH`. The goal's designer chose it, 2026-12-02. The draft's intent holds for every box whose agents have a `PATH`, which a person's shell always gives.
  - 6: the hold's words are the refusal's, then the tail of the agent's error output, cut to jig's 128 bytes, as every refused start's are (jig's `jig/docs/design/domain/hosts/charters.md`, 4), where the draft has the refusal's words alone. The refusal's words come first, and a card that shows a hold's first clause shows them up to their `; `. The goal's designer kept it, 2026-12-02: it is how every refused start's reason is kept, and changing it would change every one.
- **Open:** none.
