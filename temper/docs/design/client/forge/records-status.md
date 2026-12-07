# The forge's records: what changed

This document holds the records of the subject `status`, split from
[`records.md`](records.md).

## 1. What changed

- **What changed since the person last looked, the subject `status`:** of
  the project's scope, for a party with a role there, its window unused;
  on the wire `Watching`'s `status`, `StatusSubject`: `project`. `Home`
  watches it while open. Its document, `ProjectStatus`, is each watcher's
  own, the core naming the watcher's party (`../../domain/forge/attention.md`, 2):
  - `project`;
  - `landed`, u64, the changes landed into every landing branch of the
    project; `last_landed`, the time of the latest, option;
  - `brief`, option, `StatusBrief`, the watcher's own brief: `points`,
    one to four, each at most 200 bytes, and their `tones`; `purposes`, at most four
    `StatusPurpose { name, pieces }`, a name of at most 80 bytes and at
    most 16 task numbers; `at`; `landed` and `main`, the counts it
    covers (`../../domain/forge/status-agent.md`, 1, *Heard*);
  - `unpaid`, bool: whether the watcher's last
    status run found nothing to pay for it (`../../domain/forge/status-agent.md`,
    1, *When nothing pays*);
  - `previous`, option, the party's last look of the sitting before, as
    of the read; and `seen`, u64, the `landed` count then;
  - `queued`, u32, what the subject `changes` counts, every member of its
    queues untruncated, the rows listed and `more` (`records.md`, 9): kept by the forge
    domain, memory-only, per project, counted by the same rules that make
    that document's queues, both landing ways and their eligibility
    (`../../domain/forge/queues.md`), never by making the document. It is
    counted again for a project in each decision that marks the
    project's `changes`, and for every project at start once the forge's
    rows are restored; a count that moves marks `status`. So it always
    equals what `changes`, made then, counts, and `changes` is marked
    wherever a queue's members can move. Home's tile and foot instead add
    `waiting` and in-flight `members` in the `changes` document's `home`
    queue (`records.md`, 9). `red`, whether the home repository's landing branch is red;
    and `branch`, its name, at most 1024 bytes, empty with no home;
  - `main`, u64, the pieces of work landed into main, a goal once and a
    change of no goal once (`../../domain/forge/attention.md`, 2);
    `last_main`, the time of the latest, option; `seen_main`, u64, the
    `main` count at `previous`. A page reads these for what landed;
    `landed`, `last_landed` and `seen` count every landing branch;
  - `read`, option, when the watcher last read their brief, and
    `read_main`, u64, `main` then; `writing`, bool, a run of theirs in
    flight; `recent_main`, at most 512 times, the pieces of work landed
    into main in the 26 hours before the read, oldest first;
  - `writing_since`, option, none when absent: the wall at which that
    run began, none where `writing` is false, so that Home says how long
    the brief has been written (`../pages/home-writing.md`, 1);
  - `brief_deferred`, bool, a brief deferred by cooldown for this sitting;
  - `status_agent`, bool, last, `= false`: whether the project's status
    agent is on (`../../domain/forge/status-agent.md`, 2), so that every
    page drawing a brief learns it from this document
    (`../pages/home-status-agent.md`). While it is false, `writing` and
    `brief_deferred` are false.

  Times are nanoseconds since the epoch. It is marked with the subject
  `changes`, and at a look, a run asked, a brief and a change of the
  project's status agent switch. A field moved here
  changes the client wire's layout, its version frozen
  (`../../protocol/wires.md`, 9): an older page is refused by name and
  reloads. A field added last with a default, as `status_agent` is, is
  read from an older layout by a derived plan, at its default.
- **`Looked { project, act }`,** a FORGE request on the project's
  scope, `act` the `LookAct` `look`, `read` or `refresh`: the page's
  look, Dashboard chosen, or Brief's Refresh (`../pages/home.md`, 1;
  `../../domain/forge/attention.md`, 2). Its outcome is `looked`; past the
  bound of looks it is refused too large.

## 2. Open questions

None: what the forge's records leave open is `records.md`'s.
