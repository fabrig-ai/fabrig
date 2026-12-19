Contract: the query forms of the Waits, Goals and Tasks addresses and the address of a piece's page; people's links and bookmarks, notifications and the browser's addresses depend on them.

# The pages' address queries

The pages define these parts of their browser addresses; the paths they follow, and every other page's, are the browser's (the web area's map, [`../web/README.md`](../web/README.md)). `temper-client-domain-forge`'s `address` parses and prints them, and a page's link prints its address in this form.

## Waits

`Waits { project, filter }`, at `/<project>/waits`, its filter, `WaitsFilter { kind: Option<WaitKind>, mine: bool, due: Option<u32> }`, in its query: `kind=KIND`, KIND a kind as jig names it (`party`, `sign-off`); `mine=1`; `due=SECONDS`, from 1 to 2,592,000, 30 days; any of them together. A query that doesn't parse is the address's as any page's is.

## Goals

Goals, at `/<project>/goals`, has the filter in its address: `GoalsFilter`, All, Needs, Live or Ended, whose query is `?state=needs`, `?state=live` or `?state=ended`. Choosing one is a move.

## Tasks

For project P (its name), the list opens at `/P/tasks` and task N at `/P/tasks/N`. Both addresses can carry the list's picks: one `kind=` for each picked kind (percent-encoded name) and one `state=` for each picked phase (lowercase: `stuck`, `running`, `queued`, `idle`, `waiting`, `closing`, `paused`). Ignore unreadable fields, including any old `order=` field, and take each picked value once. Omit unpicked filters; print kinds in kind order, then phases in state order. The old `/P/tasks?task=N` opens that task at its canonical address. Switching projects starts a fresh list and clears the open task. Only a selected task's address accepts the bare `raw` field; print it after the census fields. Its absence is compact. Changing this mode replaces the current history entry through navigation without reopening the task or replacing its transcript reads. A row link opens compact; reload and Back and Forward retain the mode of the entry.

## A piece's page

`Work { task }` opens at `/work/<task>`, by the same decimal and canonical rules as `Task { task }`. The address holds no project: the task's document says which. Any task the person may read opens here, live or ended, whatever its kind. `/<project>/work` opens the project's Work overview, not this task.
