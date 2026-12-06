# shared-behaviour: status

2026-12-06. Where the tree's code lags or departs from [shared-behaviour.md](shared-behaviour.md).

- **Not yet:** 1, *A task's title on a line* and *A task's words after its title*: pages choose a chat's name over its title place by place, and whether words are only the title is judged by the name's presence, not against the title drawn [in flight: change 36856].



- **Not yet:** 1, *A task's title on a line* and *A task's words after its
  title*: a goal's and a task's rows and the lineage bar draw titles
  whole, and an agent's task's brief repeats one-line words [in flight:
  change 6356].
- **Not yet:** 1, *A task's words after its title*: Needs you's held,
  funds and person task cards draw their words whole after the from line
  that names their title, not only those past their first line [in
  flight: change 7579].

- **Design departs:** 1, *Budgets off*, from the request for a budgets
  switch of 2026-12-04, decided by its goal's designer: the switch
  reaches pages through jig's `me`, where the request asked that
  temper's deployment read carry it as it carries the welcome, because
  the switch is jig's, every party reads `me`, and a watched `me` moves
  live when it changes, where the deployment read is read once a link
  goes live and moves with no change; so the request's "without a
  reload" holds.

- **Design departs:** `goal.md`, 2, `../view.md`, 6, and `settings.md`, 2, from the request `ui-away`
  of 2026-11-05, each decided by its plan's cut, for the user to see:
  -  every clock in the browser reads in the person's zone, where the request
    asks it of one clock, because `TimeForm::Clock` is one form. The offset is read once, at start,
    so a change of daylight saving shows at the next load. The terminal stays universal (`../README.md`, section 5).
  - the whole document: "Limits" focuses What reaches you's heading, by a count in `Pages`, and a
    browser brings it into view. `#away` is no anchor: `Address` holds none, so no
    address reaches the section.
  - the whole document: "That was overturned already." is words the request does not name.
  - the whole document: a row whose task has ended says "landed…" or "ended…", overturned or not,
    its took still struck, where the request's list has "Overturned: it asks you
    again" first: a refused message leaves the row marked, and its task won't ask.

- **Departs:** *Decided for you*, its *Overturn*: an `Overturn` whose outcome is no
  answer, unknown after a restart or its link lost, toasts "That was overturned
  already." and sends no message (`temper-client-domain`'s `forge/decided.rs`,
  `overturned`), where the section has those words for a refusal: if it
  committed, the row stands marked and its task has heard nothing. A message that
  fails for any reason, a lost link's too, toasts "It has ended; a new goal can
  undo it." (`overturn_told`), where the section has them for a
  task that ended: a live task then hears nothing, and its marked row says
  "Overturned: it asks you again" and offers no second Overturn. Seen by reading;
  no test holds either and no reason is recorded. The message's question is cut
  at a character boundary to fit 512 bytes (`forge/decided.rs`, `overturn_words`),
  where the section has it whole, because the smallest deployed composer admits
  that (`../view.md`, 4).
