# status-agent: status

2026-12-07. Where the tree's code lags or departs from [status-agent.md](status-agent.md).

- **Not yet:** 1: the stock's `status.txt` keeps its earlier words, a
  goal's line says "delegates done", and no goal's or role's line counts
  the questions it has open to a person [in flight: change 8561].
- **Not yet:** 2: a look checks for a brief, and starts or defers a
  run, whatever the project's switch says [in flight: change 38840].




- **Departs:** 1: a person's first run's words count their span from the
  epoch: `temper-engine-domain-forge/src/status/words.rs`, `specification`,
  takes `Wall::EPOCH` with no brief, so the agent reads "Since the last brief:"
  and some half a million hours, where a brief has never been written. This
  section names no span for a first brief, the plan's test gives its row a brief
  (`its_words_say_what_landed_since_the_brief`), and no reason is recorded.
- **Design departs:** 1, from the request `ui-home-status` of 2026-11-05,
  each decided by its plan's cut, for the user to see:
  - 1: `PersonBrief.running`, a field the request doesn't name, so that "none
    running" survives a restart and a run held past an hour never stops the next.
  - 1: a run is a procedure, funded from the person's pool, that delegates
    charter 9, where the request has an agent's task, because jig's connector
    task takes the project's whole ceiling as its authority and can't narrow
    it, and an agent reading change titles should not hold merge authority. So
    a project whose policy's delegation doesn't name charter 9 has no brief.
  - 1: a run's task is kept, where the request has it forgotten once read,
    because jig forgets a result only for a person's request (`README.md`, section 11).
  - 1: a live goal's "landed and total changes" are its delegates done and
    total, because the forge keeps no count a goal, and "failures the forge holds
    since" are what each tier holds now, because it keeps no times on them.
