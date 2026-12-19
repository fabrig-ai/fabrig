Contract: what a landing by turn writes on the forge, its pull request, its gate statuses and its members' merged marks; branch protection, the people reading a repository and the forge's own detection of merges depend on it.

# Landings at the forge

## 1. What the forge shows

- **The round's pull request,** the landing's own: from the top's
  branch into the train's branch, titled `Land #N: TITLE`, N and TITLE
  the member's pull request's number and title, for a stack of one, and
  `Land K changes: #N1, #N2, …` for a stack of K, the numbers in its
  order, as many as the title's bound holds whole; its body naming the
  round and its base, then a line per member in the stack's order: its
  change, pull request, head and prefix, then, after a search, the
  search's line. It is merged by the turn, or
  closed as its round ends unlanded or its search cuts the stack.
- **Each gate as a commit status on the candidate,** and on each prefix
  a search probed,
  `temper/gate/<name>`: pending with its key's first 16 hexadecimal
  digits once dispatched; success or failure with the run as its link
  once its receipt is made; success with the receipt's run as its link
  when a receipt held with no run. A fast-forward makes the branch's
  commit the candidate, so the branch shows the statuses that proved
  it, and protection may require them.
- **A merged member's pull request is marked merged** by the forge's
  detection of a manual merge (Forgejo's "autodetect manual merge",
  which adoption reads): its head is in the branch, its merge
  commit its prefix. temper writes nothing to it at the turn.
- **A squashed member's is recorded merged** by the landing at its
  squash commit, Forgejo's "manually merged" with that
  commit, which needs the repository to allow a manual merge.
