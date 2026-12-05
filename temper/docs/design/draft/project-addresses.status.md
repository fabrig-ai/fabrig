# project-addresses: status

2026-12-05. Where the design lags or departs from [project-addresses.md](project-addresses.md).

- **Design lags:**
  - 2, 3: jig's shape of a project's name allows any UTF-8 of 1 to 64 bytes but control characters, white space at an end and digits alone, and reserves no word (jig's `domain/model.md`, 6.1); a seed's given name is "Project N" (jig's `protocol/configuration-engine.md`, 1).
  - 4: the welcome offers "My project" and a repository's name as it is (`../client/pages/welcome.md`, 1).
  - 5: a project's pages are at `/projects/<n>/…`, and the codec reads numbers, not the person's projects (`../client/web/addresses.md`, 1).
- **Open:** 8.1, how jig learns temper's words; 8.2, the cap; 8.3, a rename's old address; 8.4, names stored out of the shape.
