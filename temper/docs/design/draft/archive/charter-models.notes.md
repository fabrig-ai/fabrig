# charter-models: notes

The reasons behind [charter-models.md](charter-models.md), read from the code on
2026-12-14.

- **N1. One list doing two jobs.** A charter's `alternatives` is both the order
  a task given no choice falls back through and its runs' sub-agents. jig's
  `Domain::default_llm_at` (`jig-domain-tasks/src/llm.rs`) makes the first
  model the authority allows the main and every other the sub-agents;
  `Core::task_llm` (`jig-domain-core/src/runs/llm.rs`) walks the same list as
  the ladder's candidates and `with_main` puts the rest back as sub-agents;
  `Selection::chosen` writes them into the run policy's `alternatives`, which
  `assignment` sends to smith as its sub-agents' models. temper's room
  (`temper-engine-domain-room/src/lib.rs`) prices the same list as the
  sub-agents' offer. So a separate `subagents` must be read at each of those
  places, and the order kept where it is, so that no stored charter moves.
- **N2. A later member falls to the choice's own first before the
  charter's.** A stored choice with no `later` means every run takes it
  (`jig/docs/design/domain/tasks/README.md`, 3). Reading its absent `later`
  as the charter's would change what every such task runs, and would turn a
  start's `--model` on a goal into that model for the designer alone. The
  work's layer outranks the charter's, and within one layer the later phase
  falls to the first, as a recipe's `later` stays over a start's `--model`
  (`temper/docs/design/domain/ways/values.md`, 1). The cost: a recipe naming
  Opus with no effort runs the charter's first-phase effort on every run.
- **N3. The chat's link carries no models.** The draft was first written
  from a base where jig's `CharterCapabilities::inherit`
  (`jig-domain-core-vocabulary/src/settings.rs`) copied charter 2's
  `model` and `alternatives` to charter 17, and the stock gave charters 2
  and 4 Opus 5.5 then Sol. Main at `a4f0947749`, read on 2026-12-14, copies
  hosts, `inspect`, `modify`, `shell` and `agents` alone, "the target's
  models ... remain its own", and ../../protocol/configuration/stock.md, 3 and 8 give charters 2 and 4
  Sol then Sonnet and the chat its own models (the user, 2026-12-14). So
  charter 17's `subagents` and `later` are its own. The link applies only
  where charter 17 is a default or an overlay; temper sets it at its start
  (`temper-engine-domain-settings/src/startup.rs`). No jig design document
  names it.
- **N4. A resuming charter keeps its `later`.** jig already takes a task's
  choice's first on every run of a charter that has come to resume, and a
  start whose new default leaves an overlaid charter failing a check is
  refused (`jig/docs/design/domain/engine/overlays.md`, 4). Refusing a charter
  for `resume` with `later` would let a release that adds a `later` stop a
  deployment that overlays `resume`.
- **N5. From the review, 2026-12-14** (a second reader on GPT-6.2 Sol). Taken:
  the room counts every record of a phase's order and sub-agents, a model in
  both counted twice, since jig carries a main and a sub-agent record apart
  (`jig-protocol-charter/src/assignment.rs`); the checks for a main left to
  the charter per phase; a named account constraining each phase's fallback
  rather than fixing a main, so a held goal still takes the later effort;
  a change's roles kept whole, since the `change` tool's text and temper's
  change record hold a main and sub-agents with no `later`; `sub_agents = []`
  told from absent, which the way reader collapses today
  (`temper-protocol-ways/src/way_llm.rs`); that going back is refused, since
  Keep drops an added field only at its default, which the user then took
  as fine, asking only that a new build read the old store; the people
  store's choice; a member's origin in the task's document, since a named
  member can equal the charter's.
- **N6. Two documents at the mark.** jig's tasks README is 47,860 bytes and
  temper's ways README 49,054 bytes, so the goals that edit them split them
  first (`DESIGN.md`, 2). The `task` help
  page is 12,281 bytes of its 12,288 and is condensed by the change that adds
  to it.
