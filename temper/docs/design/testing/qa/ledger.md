Contract: the stored form of landed QA's ledger, `ledger.json` in QA's home; every later build of `temper-qa` reads a ledger an earlier one wrote, and the loop, the holder and the agents' commands share it under its lock.

# The ledger

The one record of landed QA's state for a project: its landings, cases,
builds, agent sessions, passes, findings, gaps, notes and lines, kept by code,
written through its operations alone, by the loop and by the agents'
commands. What its operations allow is the code's
(`temper/crates/temper-qa-tool/src/ledger.rs` and its tests); this
document is the form they store.

## 1. The document

One JSON object, decoded by `temper/crates/temper-qa-tool/src/document.rs`,
`pass_document.rs` and `gap_document.rs`. Times are whole seconds since
the Unix epoch; numbers of landings, cases, sessions, passes, findings,
notes and lines count from 1 in the order they are recorded and are
never reused. A field shown as absent is left out, never written as
`null`. An unknown field, at any level, is refused by name.

**Versions and upgrades:** the ledger has no version field. Before
v0.1.0 it changes in place, as every stored format does: a later build
adds records and fields, and a document a newer build cannot read is
refused by name. Every field added after the first ledger is absent or
empty in a document an older build wrote, so such a document reads as it
is: `passes`, `findings`, `notes`, `place_waits` and `gaps`, absent as
none; a case's `outcomes`, `blocks` and `line`; a pass's `requests`; a
finding's `checks`; and a case's and a pass's `kind` and a session's
`deployments`, each absent for a box's.

### 1.1 The head

`head`: the last commit of main the watcher read, absent before its
first read.

### 1.2 Landings

`landings`, in the order the watcher recorded them, main's order. Each:

- `number`; `commit`, its merge's; `goal`, the goal's task number;
  `pull`, its pull request's number where the merge names one; `title`;
  `seen`, the time it was recorded;
- `answer`: absent until triage answers, then `none` with its `why`, or
  `cases` or `gap`;
- `triaged`: absent, or the time it was triaged, with `unanswered`
  true where its triage recorded nothing twice;
- `sessions`: how many triage sessions ended for it with no answer.

### 1.3 Cases

`cases`. Each:

- `number`; `surface`, `ctl`, `web` or `tui`; `page`, a page of that
  surface, or for `ctl` a group of ctl's tools;
- `kind`: `deployment` where its setup is a deployment's, absent for a
  box's, so that a pass at a place takes it only at a place of that
  kind;
- `asks`, at least one, in the order recorded: each the `landing` that
  asked, its `setup`, what it `adds` to the setup (possibly empty), and
  its `steps`, each a `do` with its `expect` and, where the page shows it
  word for word, `see`;
- `state`: `queued`; `assigned`, taken by a pass that has not yet ended
  it; `passed`; `failed`; or `blocked`, blocked twice and out of the
  queue; or `gap`, out of the queue at once;
- `pass`: the pass it is assigned to, failed in or passed in, absent
  while `queued`;
- `blocks`: how many pass sessions ended it blocked, absent for none;
- `outcomes`: each outcome recorded for it, in order, each its
  `session`, `time`, `result` (`passed`, `failed`, `blocked` or `gap`),
  `notes` and `findings`, the numbers it names, possibly none;
- `queued`, the time of its first ask; `line`, true once its wait for a
  build has been a line.

A case's landings are its asks' landings, each once.

### 1.4 Builds

`builds`, in the order kept. Each:

- `commit`; `kept`, the time; `state`, `kept` or `deleted`, with
  `deleted`, the time;
- `holds`: absent until the watcher has read a head that holds the
  commit, then the numbers of the landings whose merges the commit
  holds; `order`, set with it, the number of commits the commit holds,
  so that of two kept builds the newer has the greater;
- `held`: absent, or the number of the `running` pass holding it. A
  `held` naming a pass that is not `running`, a waiting pass's in a
  ledger an earlier build wrote, is read as absent, and the next save
  drops it, so the build falls under the deletion rule at once.

A deleted build's record keeps its `holds`, so that the landings since a
copy's build stay known.

### 1.5 Sessions

`sessions`. Each:

- `number`; `kind`, `triage` or `pass`; `landing`, for triage; `pass`,
  for a pass; `effort`;
- `started`; `ended`, absent while it runs; `exit`, how it ended: its
  code (`{"code": N}`), its signal (`{"signal": N}`), `bound`, `lost` or
  `unstarted`; `tokens`, where its command reported them;
- for triage, what its commands check against, given at its start:
  `pages`, the pages of each surface, `ctl`'s groups among them,
  `setups`, the catalogue's names, and `deployments`, those of them of a
  deployment's kind, absent for none;
- for a pass, `before`, what its start or resume changed, so that an
  unstarted end undoes it exactly: the pass's `state`, `place` and
  `build` before it, absent for a start, and each case it took or
  assigned again, its `number`, `state` and `pass` before it.

A session's time is `ended` less `started`. A pass session has recorded
something once an outcome, a finding, a check, a gap or a note names it.

### 1.6 Lines

`lines`. Each: `number`, `time`, `area`, `words`, and `given`, true once
given to `notify`.

### 1.7 Passes

`passes`. Each:

- `number`; `place`, the place's directory as `qa.json` writes it;
  `kind`, `deployment` for a pass started at a deployment's place,
  absent for a box's; `build`, the commit of the build it holds or last
  held; `state`, `running`, `waiting` or `ended`; `started`; `ended`, the
  time it ended;
- `cases`: the numbers of every case it took, in the order taken, at its
  start, at a resume, by a join or moved to it;
- `sessions`: its sessions' numbers, in order; its first is its start's,
  each later one a resume's;
- `requests`: in order, each made at a session's end:
  - `number`, from 1 within the pass; `time`, when made;
  - `findings`: the open findings it carries, possibly none;
  - `recipes`: the names of the setups it carries, each added or changed
    in the pass's setups since its build's commit, possibly none;
  - `filed`: absent until the deployment's command put it on main, then
    the time;
  - `goal`: the task number of the goal started on it, absent for a
    request with no finding and until filed;
  - `ended`: absent, or the time the deployment said its goal ended
    without landing.

A pass's goal is its last request's.

### 1.8 Findings

`findings`. Each:

- `number`; `pass`; `case`; `session`; `time`;
- what its agent gave: `title`; `severity`, `low`, `medium` or `high`;
  `area`; `setup`; `lines`, the drive lines from that setup that
  reproduce it; `expected`; `seen`; `evidence`, the file names kept
  under `evidence/N/` in the home;
- from its case, when recorded: `surface`, `page` and `landings`;
- `state`: `open`; `linked`, with `to`, the open finding it matched;
  `closed`, with `closed`, the commit of the build it no longer held on,
  and `closed_time`; or `handed`, handed on after two goals;
- `goals`: the goals of the filed requests that carried it, in order;
- `checks`: each check of a resumed session, in order: `session`,
  `time`, `commit`, the build it ran on, `holds`, true or false, and
  `notes`.

### 1.9 Notes

`notes`, what a pass's agent noticed off the green path. Each: `number`,
`pass`, `session`, `time`, `words`.

### 1.10 Waits for a place

`place_waits`, in order: each a span when a pass could have started and
no place was free: `from`, when it began, and `to`, when it ended,
absent while it lasts.

### 1.11 Gaps

`gaps`, optional, absent as none. Each:

- `number`, from 1, never reused; `kind`, `ctl`, `fake` or `qa`;
  `why`, the agent's nonempty words; `owner`, resolved by kind when
  recorded;
- `landing`, the session's for triage, or the case's first ask's for
  a pass; `case`, only for a pass's gap;
- `session` and `time` of its record;
- `state`, `open`, `filed` or `closed`; `filed`, the time the request
  succeeded, absent until then; `closed`, absent until closed, then
  an object with `landing`, the closing landing, and `time`.

The gap's session and earlier brief keep its earlier answer beside a
landing's new triage; the gap stays recorded after closure.

## 2. Its lock and writes

- **Every operation that records** takes an exclusive lock on
  `ledger.lock` (`std::fs::File::lock`), reads `ledger.json`, applies
  itself, writes the whole document to `ledger.tmp` in the home (0600),
  renames it over `ledger.json` and releases the lock. A refusal writes
  nothing. A read alone (`show`, `lines`, `report`, a holder's watch)
  takes the lock too, so it never reads half a write.
- **An absent `ledger.json`** is an empty ledger; one that does not
  parse is refused, `ledger.json: WHY`, and nothing is written over it.
