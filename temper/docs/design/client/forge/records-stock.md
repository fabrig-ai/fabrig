# The stock's records

Provisional, 2026-12-07, from `../../domain/forge/temper-dir-stock.md`,
sections 4 and 6. The fields that carry a project running by temper's
stock, and a repository's file a start couldn't take, to the clients:
each added last, with its default, to a record of [`records.md`](records.md),
so no version moves (`AGENTS.md`, 2).

## 1. The fields

- **`Approvals.stock`** (`records.md`, 12), after `follows`: list 8,
  empty by default. One row for each project the watcher holds role 0
  in, as a person, whose home's `.temper/` runs by the stock
  (`../../domain/forge/temper-dir-stock.md`, 2), by project number; a
  project past eight gives none. Each is a `StockNeed`:
  - `project`, u32;
  - `commit`, text of at most 64 bytes, the cause's commit in lowercase
    hex;
  - `words`, text of at most 1,024 bytes, its fault;
  - `since`, u64, nanoseconds since the epoch, when the engine began
    running the stock for the project.

  The subject is marked at each decision that moves a project's
  `.temper/` in force or its cause, and at a change of a person's role
  in a project.
- **`WaysPanel.stock`** (`records.md`, 13), after `classes`: option, none
  by default, a `FileRefusal`. Where the project runs by the stock, it
  holds the cause's commit and fault; `offered`, `own_ways` and
  `classes` are then the stock's. The `ways` subject is marked as
  `approvals` is.
- **`SettingAnswer.stock`** (`records.md`, 13), last: the same, for a
  read of kind 4, 5 or 14 of a project, and none for any other.
- **`RepositoryFile.not_taken`** (`records.md`, 13), after `refused`:
  option, none by default, a `FileRefusal`. It holds the stored file this
  start couldn't take and its fault
  (`../../domain/forge/temper-dir-stock.md`, 6); the row's `stored`
  holds that file, and its `taken` none.

## 2. Where they are drawn

How work runs (`../pages/settings-workflow.md`, 1), Needs you's card
(`../pages/needs-you.md`, 1, *The open cards*), and `temper ctl
settings show` (`../ctl/tools-reads.md`, 1).

## 3. Testing

Each record round-trips with every new field at its bound, and a value
of the layout before decodes with each at its default.

## 4. Later

- **A refused read under the last good revision** on the wire, beside
  the stock's (`../../domain/forge/temper-dir.md`, 8, *Seen by a
  person*).
