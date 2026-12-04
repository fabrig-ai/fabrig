# Landed drafts

Retired (`../../draft/ways-only.md`, 2.5 and 7): under ways a draft is no
kind of work but what a way's start takes, a chat's `documents` or words
naming a path, so no client marks a draft ready or lists landed drafts,
and no page starts a goal from one (`../../client/pages/goal.md`, 3). What
the connector kept for them before is below, until the store job that
drops it (`../../draft/ways-only.md`, 9).

## 1. Its row

- **The rows written before** stay in the store's family 41,
  `LandedDraft` (`../../protocol/store.md`, 2), as they were written: a
  draft's repository and path, its project, branch, commit, title,
  writer, time, chat, goal and whether it was ready. No request writes
  them any more, and the engine keeps no view of them.
- **Dropped at open:** the store job `landed-drafts` erases every row
  at the first open of the build that declares it, and a later build
  drops the family once dev.fabrig.ai has run it
  (`../../protocol/store-versions.md`, 1).

## 2. Saying so: `SetDraft`

- **Gone:** the clients' wire carries no `SetDraft` and no answer of one,
  `drafted` or `draft_refused`, and the engine no act that makes, moves or
  erases a row (`../../client/forge/records-requests.md`, 1).

## 3. Its document: the subject `drafts`

- **Gone:** the clients' wire carries no subject `drafts` and no
  `DraftsPanel` (`../../client/forge/records.md`, 10).

## 4. Open questions

None.
