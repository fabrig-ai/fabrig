# Store refusal words

The opening words below are what the store's open refusals print;
`src/tests/words.rs` pins them to `OpenRefusal::words()`. `<deployment>` stands
for the deployment's directory and `<bridge>` for `FLOOR_BRIDGE`.

## 1. Deployment directory and maps

### `OlderBuild { why: Directory }`

  > `<deployment>` holds a store from an older build, in the layout
  > before generations (`store/`, `secrets/` or `transcripts/` at its
  > top), and this start has changed nothing in it. No build translates
  > a store from before generations, build `<bridge>` included, so every
  > start refuses this one until it is moved. To start afresh, stop the service, move
  > `store/`, `secrets/` and `transcripts/` out of `<deployment>`
  > together, and start again: nothing is deleted, and the next start
  > makes a new, empty store. The new store has no tasks, sign-ins,
  > accounts or keys, and every client signs in again.

### `Format`

  > `<deployment>` holds a store whose <family> family is at another
  > version than this build's, and this start has changed nothing in it.
  > No build translates a store from before the baseline, build
  > `<bridge>` included, so every start refuses this one until it is
  > moved. To start afresh, stop the service,
  > move `active`, `generations/` and `transcripts/` out of `<deployment>`
  > together, and start again: nothing is deleted, and the next start
  > makes a new, empty store. The new store has no tasks, sign-ins,
  > accounts or keys, and every client signs in again.

### `Deployment`

  > The store in `<deployment>` names another deployment than its header
  > does, so its files come from two deployments, and this start has
  > changed nothing in it. Restore `<deployment>` whole from one backup,
  > or, to start afresh, stop the service, move `active`, `generations/`
  > and `transcripts/` out of `<deployment>` together, and start again:
  > nothing is deleted, and the next start makes a new, empty store.

### `Numbers`

  > The store in `<deployment>` does not end at the commit its header
  > records, so a file was lost, cut or restored apart from the others,
  > and this start has changed nothing in it. Restore `<deployment>` whole
  > from one backup, or, to start afresh, stop the service, move `active`,
  > `generations/` and `transcripts/` out of `<deployment>` together, and
  > start again: nothing is deleted, and the next start makes a new,
  > empty store.

### `Failed`

  > A file in `<deployment>` could not be read or written, or its store
  > could not be recovered, while this start opened it, and the start
  > stopped there. Check the disk's space and the directory's permissions,
  > and start again. If the next start fails the same way, restore
  > `<deployment>` from a backup.

## 2. Older layout

### `Older::Layout(Settings)`

  > `<deployment>` holds a store from an older build, whose settings
  > family's layout differs from this build's, and this start has
  > changed nothing in it. No build translates a store from before the
  > baseline, build `<bridge>` included, so every start refuses this one
  > until it is moved. To
  > start afresh, stop the service, move `active`, `generations/` and
  > `transcripts/` out of `<deployment>` together, and start again:
  > nothing is deleted, and the next start makes a new, empty store.
  > The new store has no tasks, sign-ins, accounts or keys, and every
  > client signs in again.

## 3. Opening and restart

- `Busy`: "Another process has `<deployment>` open, and this start has
  changed nothing in it. Stop that process first, then start again."
- `Unreadable`: "The `active` file in `<deployment>` does not name a
  generation, and this start has changed nothing in it. Restore
  `<deployment>` from a backup, or write `active` again to name a
  generation under `generations/` that stands, and start again."
- `Missing`: "The generation `active` names in `<deployment>` has lost
  its `store/` or `secrets/`, and this start has changed nothing in it.
  Restore `<deployment>` from a backup, or write `active` again to name
  a generation under `generations/` that stands, and start again."
- `Unnamed`: "`<deployment>` holds generations that no `active` names,
  and this start has changed nothing in it. Name one again from a
  backup of `<deployment>`, or write `active` to name the generation
  under `generations/` to open, and start again."
- `Checkpoints`: "`<deployment>` holds checkpoints but no `active` names a
  generation, and this start has changed nothing in it. Restore
  `<deployment>` from a backup or from one of its checkpoints, or, to
  start afresh, move `checkpoints/` out of `<deployment>`, and start
  again."

- `Unmatched`: "`<deployment>` holds an unfinished restore whose files no
  longer match its intent, `restore`, and this start has changed nothing
  in it. Something outside the engine changed them: restore
  `<deployment>` from a backup, or copy one of its checkpoints into
  place, and start again."
- `Unfinished`: "`<deployment>` holds a restore that has not finished,
  and this rehearsal has changed nothing in it. Start the deployment,
  or take a checkpoint of it, which finishes the restore, then rehearse
  again."

- `OlderBuild { why: Unleveled }`: "`<deployment>` holds a store from before
  the baseline, the first build whose stores later builds upgrade, and this
  start has changed nothing in it. No build translates a store from before
  the baseline, build `<bridge>` included, so every start refuses this one
  until it is moved. To start
  afresh, stop the service, move `active`, `generations/` and `transcripts/`
  out of `<deployment>` together, and start again: nothing is deleted, and
  the next start makes a new, empty store. The new store has no tasks,
  sign-ins, accounts or keys, and every client signs in again."
- `OlderBuild { why: Behind }`: "`<deployment>` holds a store from an
  older build, at levels behind this build's, and this start has
  changed nothing in it. This build keeps none of the jobs that bring it
  there: start build
  `<bridge>` on it and let it open, which brings it to this
  build's levels, then start this build."
- `OlderBuild { why: Floor }`: "`<deployment>` holds a
  store older than this build opens: it has no floor, or one below this
  build's, and this start has changed nothing in it. Start build
  `<bridge>` on it and let it open, then this build."
- `OlderBuild { why: Unregistered }`: "`<deployment>`
  holds a store older than this build opens: it has no registry of its
  layouts, and this start has changed nothing in it. Start build
  `<bridge>` on it and let it open, then this build."

- `Ahead`: "`<deployment>` holds a store from a later build, at levels
  past this build's, and this start has changed nothing in it. No job runs
  backwards: start the later build again, or restore `<deployment>` from a
  backup this build made."
- `Set`: "This build's owner sets do not check, and this start has
  changed nothing in `<deployment>`. The build is wrong: start the build
  before it again."
- `Check { why: Load }`: "The check before the switch found a record the
  restart could not load within the deployment's limits in the copy of the
  store this start upgraded in `<deployment>`, and the generation it
  upgraded from stays active, unchanged. Every start of this build checks a fresh copy
  the same way: start the build before it again, which opens that generation
  as it was."
- `Check { why: Private }`: "The check before the switch found a file in the
  secrets' store of the copy this start upgraded in `<deployment>` that is
  not private to the service's user, and the generation it upgraded from
  stays active, unchanged. A start makes its copy's files private, so another
  process or user changed one: make sure nothing else writes in
  `<deployment>`, and start again."
- `Layout`: "`<deployment>` holds values at a layout this build cannot
  read, and this start has changed nothing in it. Start the build before
  it again, or a later build whose schema converts that layout, by its
  defaults and former names or by a written job."
- `Layout { why: Unkept }`: "`<deployment>` holds
  values a later build wrote that this build cannot keep, and this
  start has changed nothing in it. Start the later build again, or,
  with it, restore a checkpoint of `<deployment>` taken before it
  started, then start this build."
- `Layout { why: Unread }`: "`<deployment>` holds
  values at an older layout that this build cannot read, and this
  start has changed nothing in it. Start the build before it again, or
  a later build whose written job converts that layout."
- `Job`: "A job this build runs at open refused a record while this
  start upgraded the store in `<deployment>`, and the generation it
  upgraded from stays active, unchanged. Every start of this build
  refuses the same record: start the build before it again, which opens
  that generation as it was."

## 4. Open for a checkpoint

- `Empty`: "`<deployment>` holds no deployment to take a checkpoint
  of: no `active` names a generation, and nothing in it has changed."
- `Upgrade`: "The store in `<deployment>` needs an upgrade before it
  serves, so this build takes no checkpoint of it, and nothing in it
  has changed. Take it with the build that served it, or start this
  build, which upgrades it, and take one while it serves."

## 5. A role's holder

- `NotAPerson { party }`: "party N isn't a person who can hold a role here",
  where N is the refused party's number.
