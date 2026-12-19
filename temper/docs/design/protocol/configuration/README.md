# Configuration

## Purpose

What temper's processes are told when they start, and how a deployment
is configured while it runs. It serves operators, who write a few lines
of `temper.toml` per binary and pass three directories; owners, who
change how work runs, limits included, as settings in the store; and
the engine and workers, which build themselves from the stock, the
file, the settings and the figures derived from them.

## Ideas

- **The file:** `temper.toml`, one per binary, flat TOML read through
  one table that also renders help, the `configuration` page and
  `init`'s one-line file. It keeps only what a start needs before its
  store opens and what belongs to the machine: listeners, the first
  owner, sign-in, programs, environment. The code builds the start's
  document from it; no person writes JSON, and `temper.json` is refused.
- **Formats:** every file a person writes names a format number, absent
  1; older formats are converted as read, newer ones refused by name.
- **The stock:** the binary's defaults for every setting: charters,
  templates, policies, rules, models, LLM providers, ways, the agents'
  figures and every limit, sized from the work of fabrig's development
  for 40 live goals. A deployment runs it until an owner changes it.
- **Settings:** jig's mechanism (a kind, a scope, a number; the stock
  under stored changes; a change one decision checked whole) with
  temper's own kinds beside jig's, judged by the forge's connector.
  Retired kinds stay declared so stored items decode, and refuse new
  values. Numbered kinds split 1 to 32 for the stock, 33 to 64 for a
  deployment's own.
- **Limits as settings:** two kinds, jig's `limits` and temper's
  `temper-limits`, lists of named overrides with reasons. Each limit
  applies at once (a few raises), live (time bounds and per-use
  ceilings) or at the next start. A limit reached names its setting and
  the held work resumes by itself; `limits-held` starts a deployment a
  setting would refuse.
- **Derived figures:** carriers sized from the agent's largest turn T
  and its tool payload P, counts scaled from `live_goals`, computed at
  start between the stock and the overrides; an override below its
  derivation is refused, naming both.
- **Workers' figures:** the engine composes each worker's limits,
  places and agent figures (the `agents` setting and the providers'
  endpoints) and sends them at each opening; temper writes the agent's
  configuration from them. No worker file holds a limit.
- **Kept copies:** a setting a start needs before its store opens is
  copied into the data directory (`providers.setting`, `agents.setting`,
  `local.setting`) at each change; a change of one applies at the next
  start.
- **The reference:** a profile of settings over the stock, never a stock
  of its own, kept in `temper-docs` and applied by an owner.

## Invariants

- Reading is strict and names the place: a key by `temper.toml:LINE`,
  a limit by its setting (`(setting temper-limits)`), an item by kind,
  scope and number.
- The store is sized from the stock alone, for 100 live goals; no
  setting moves its bounds, and `live_goals` is at most 100.
- A change naming a limit is checked at entry by the start's own
  resolution, so an accepted setting is one the next start takes; the
  figures in force are always a resolution the start's checks passed.
- A lowering below what the store holds refuses the start, naming it.
- No secret sits in `temper.toml` or the configuration directory.
- Run confinement is the deployment's `run-confinement` setting alone;
  no file or flag overrides it.
- A task keeps its charter's revision; rules, policies and landing rules
  are read at their newest.

## Edges

- **jig:** its configuration parts and reader, its settings mechanism and
  kinds, its limits and names tables, its worker figures record.
- **smith:** the agent's profile and endpoints, from which T and P derive.
- **skein:** the arguments' rule the directories follow, and the shell kit's facts.
- **Forge** (`../../domain/forge/README.md`): owns temper's kinds,
  judges them and holds forge limits; landing rules there.
- **Clients:** settings pages, the Limits page and Needs you's raise;
  `temper ctl settings`; Ask temper proposes settings.
- **Setup** (`../setup/README.md`): `init`, the box and a forge's place,
  chosen at set-up rather than configured.

## Decisions

- TOML for the file, flat and named by meaning: a person writes a few
  lines; JSON stays the code's.
- Settings in the store, not the file: changed while running, reviewed,
  with history; turned down a settings repository for now (`unbuilt.md`).
- One stock sized for real work, not profiles a document chooses;
  `small` lives in a test fixtures crate.
- The store sized for 100 live goals at once: bounds are admissions, so
  the larger store costs nothing at rest.
- A failed start is rescued by an operator's `limits-held`, never by
  dropping an owner's setting.
- Needs you's raise is the owner's own change, not a proposal: nothing
  runs when a limit is reached.
- `live_goals` and `tool_payload` are temper's kind's: their formulas are
  temper's, one home per figure.
- A worker's places, a forge's place, providers and the welcome left the
  file for settings or set-up; their old names are refused with words
  saying where they went.
- Shipped means released: no format moves before temper's first release.

## In the code

- `temper-config-shell`: the table (`rows`, `MOVED`), the reader, the
  renderers and format moves.
- `temper-shell`'s `directories`: the three directories.
- `temper-settings-form`: the settings file's and pages' forms of each
  kind.
- `temper-engine-service-stock`: the stock (`stock`, providers, charters).
- `temper-engine-service-vocabulary`: temper's `limits` (`stock`,
  `derive`, `names`) and `figures::compose`.
- `temper-service-core`'s `derived`: the formulas.
- `temper-engine-service-startup` and `temper-engine-shell`'s `serve` and
  `stopped`: resolution, checks, `limits-held`.
- `temper-engine-service-component`'s `limit_settings`: what a change
  takes at once.
- `temper-engine-domain-settings`, `temper-engine-domain-limits`: the
  root's setting decisions and child limits.
- `temper-docs`: the reference's files and the help reference pages.

## Contracts

- [`file.md`](file.md): `temper.toml`, its keys, refusals, notices and
  the three directories.
- [`file-formats.md`](file-formats.md): the format rule of every file a
  person writes.
- [`settings-kinds.md`](settings-kinds.md): temper's settings kinds.
- [`limit-settings.md`](limit-settings.md): limits as settings and
  `limits-held`.
- [`reference.md`](reference.md): the reference's configuration.

## Open questions

- Unbuilt work and the questions awaiting the user:
  [`unbuilt.md`](unbuilt.md).
