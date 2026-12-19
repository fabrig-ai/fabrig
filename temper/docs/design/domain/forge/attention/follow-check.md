Contract: the follow check's dispatch: the workflow a follow names is run at each follow change's head with the inputs `temper_commit`, `temper_key` and `temper_follows`, and reports as a tier's run does; a project's follow workflow, which reads those inputs, depends on it.

# A follow's check

Every follow change carries a gate of its own, which runs the follow's workflow against the source commit it follows. Follows are in this area's map, [`README.md`](README.md).

- **A gate of the change's own** (`../change/README.md`), carried by every
  follow change: blocking, exact, run once CI passes at the head, as
  gates are, and judged on the change under the queue and under the turn
  alike (`../../README.md`).
- **Dispatched by the change,** as a gate is (`../../README.md`), on
  its own branch at its head: the follow's `workflow`, with the inputs
  `temper_commit`, the head, `temper_key`, its key in hexadecimal, and
  `temper_follows`, the newest commit the change follows, its last in
  parameter 18, as 40 or 64 lowercase hexadecimal digits. The run is
  found and followed as there.
- **Its key** is a gate's receipt key (`../../README.md`), its gate's name `follow.N`, its
  definition the check's three members, its tree the head's whole, and
  the followed commit's 32 bytes (a SHA-1 one padded) after the
  definition's, so two followed commits never share a receipt. Its
  receipt is kept in `Receipt` and reused at the same key (`../../README.md`).
- **Its report** is a tier's run's (`../../README.md`):
  passed, or its failing tests by id from the artifact; a failed run that
  names none, or an artifact absent or unreadable, is a fault.
