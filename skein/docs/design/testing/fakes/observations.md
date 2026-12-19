Contract: the fake forge's observation stream, JSON lines read in another process; temper's fake forge's `--observations` file, the judge that reads it back, and a reader of another build depend on it.

# The fake forge's observations, written out

The fake forge's domain observes what changes; this is the line format
that carries those observations to a referee in another process. Its
encoder and reader are `skein-fake-forge-forgejo`'s `observations`
module, which lists each variant's members in their order; the fakes'
map is [`README.md`](README.md).

- **Every change is observed,** content and all, and so is every write the
  forge refused, but a creation refused for a spent item sequence,
  in a bounded queue a referee drains (`pop_observation`). A
  full queue drops and counts (`observations_lost`).
- **Written out, each is a JSON line,** for a referee in another process,
  such as temper's fake forge's `--observations` file (temper's
  `protocol/setup/playground/README.md`). The protocol layer's `observations` holds the
  encoding, since the domain has no JSON: `encode` writes a `Recorded`, an
  observation or a checkpoint, as one object and a newline, and
  `decode` reads one back exactly. For example:

      {"observation":"moved","repository":"temper/widget","branch":"landing","from":3,"to":4,"by":2,"forward":true}
      {"observations_lost":0}

  - **Lines come in drain order,** the order `pop_observation` gave them,
    which is the order the forge made them.
  - **The object's first member** is `observation`, the variant's name in
    lower case, as `moved` or `wiki`, and the rest are its fields by their
    names, in their order.
  - **A moved line also says `forward`,** which the writer computes as it
    drains, from `Domain::is_ancestor`: whether `to` descends from `from`,
    or, for a branch made again (`from` null), from the `at` of that
    branch's last deleted line; `null` if there is neither. The writer
    keeps each deleted branch's `at` until the branch is made again, up
    to the domain's `Limits::branches` per repository, forgetting the
    oldest past it. It is the only member not in the observation itself,
    since a reader in another process has no domain to ask.
  - **A checkpoint,** `{"observations_lost":N}`, is the count lost so
    far, 0 included: cumulative, one at each flush. A writer ends each
    flush with one, and flushes in each pass that observed or lost
    anything and once at its stop: a file is whole up to its last
    checkpoint. A stopped writer's last line is a checkpoint, so a stream
    that does not end with one is truncated, and a judge reading it rules
    Undecided. temper's writer sends nothing of a pass before its flush
    is written (temper's `protocol/setup/playground/README.md`), so a reader
    that has seen a reply, or what it caused, finds what it observed.
  - **A number,** a commit, a user, an item, an id, a revision or a
    position, is a JSON integer, exact to `u64`; a flag is `true` or
    `false`, an absent value `null`, a list an array, and an opened pull
    request's `branches` an object of its fields.
  - **A name,** a repository's, a branch's, a label's, a context's or a
    page's, is a string. Content, a title, a body or a page's content, is
    base64, so its bytes cross whole, as on the git route. A
    name that is not UTF-8 has no line: `encode` answers none, and the
    writer counts it with the lost.
  - **An enum** is its variant's name in snake case: a `kind`, a
    `verdict`, a `state`, and a refusal's `what`, its operation
    (`create_issue` to `create`). A refusal's `error` is an object: its
    `name`, the error's in snake case, then its fields: `reset`, in
    nanoseconds as the domain's `Time` holds it, for `rate_limited`; `what` for
    `missing`; and `number`, `head` and `position` for `already_queued`.
  - **A reader** takes the members in any order and refuses an unknown,
    a repeated or a missing one, naming it. So a reader older than its
    writer fails by name rather than misreading.
