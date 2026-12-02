# engine: status

2026-12-01. Where jig's code lags or departs from [README.md](README.md).

- **Design departs:** 3: the vocabulary's child modules re-export the children's checks of one value against its limits or of its encoded size, where `skein/docs/foundation/programming-model.md`, 4.6 keeps a function that reads a domain's limits in the domain, and `temper/docs/design/draft/jig-domain-api.md`, 10 names values alone. Why: the protocol layer checks what it decodes against those limits before the engine takes it, and with the children private nothing else could reach the checks; they read no state and decide only the value's validity. Decided by goal 19176's designer, 2026-11-30.
- **Not yet:** 2: the engine's own slots' worker root, with `smith-inline-agent`, remains `../hosts/README.status.md` (Not yet, 3).
