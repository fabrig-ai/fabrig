# copy: status

2026-12-02. Where the tree's code lags or departs from [copy.md](copy.md).

- **Not yet:** 1: the launchpad's box asks Ask temper, its placeholder
  "Ask for a change, or ask temper.", and `/change` starts a chat of
  the old kind [in flight: change 30236].
- **Not yet:** 2: the root's chat page watches no copy and keeps no
  accept [in flight: change 30235].
- **Not yet:** 3 and 5, *The chat's own change*: no first line, and no
  "TN · STATE" on the quiet line [in flight: change 30240].
- **Not yet:** 3, *What it is*: the forge row's `Adoption` names no
  landing branch, so no read gives BRANCH [in flight: change 30266].
- **Not yet:** 4, 5, 6 and 7: no offer is drawn, accepted, refused or
  set aside in the terminal, and no accepted line drawn [in flight:
  change 30239].
- **Not yet:** 8: the terminal sends no `Attend` [in flight: change
  30240].
- **Not yet:** 9: the root's close cancels a chat's delegates [in
  flight: change 30235].
- **Not yet:** 9: `/close` is offered only on a chat with no delegate,
  and its list names no work [in flight: change 30240].
- **Departs:** 8: on an immediate quit, the terminal clears its attend
  deadline and sends no `Act::Attend { chat, leave: true }`, because
  native shutdown closes the transport in the same step. The engine's
  lease ends attendance within 90 seconds. Every other way of leaving
  sends the leave, including a staged box stop, `/new`, Left at the
  box's start and leaving for another screen.
