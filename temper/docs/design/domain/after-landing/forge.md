Contract: what a tier's verdict writes on the forge, its `temper/verdict/<tier>` status and its comments on members' pull requests, and what `read_ci` answers of a landing the log holds; branch protection, the people reading a repository and the agents reading `read_ci` depend on it.

# After landing at the forge

- **A verdict's status** on the run's tip, `temper/verdict/<tier>`:
  success for green, failure for red with the blamed tests counted in
  its description, its link the run; pending while its run is held, saying why.
- **A comment on each member's pull request,** once per tier verdict:
  "cleared by run N", or "red: tests X, Y" and, once one lands, "repaired
  by #M". Keyed, as every comment of temper's.
- **Posted by the run's task, after its verdict is kept:** once the
  verdict is judged and kept, the run's task posts the status,
  then the comments, one write at a time, in order, and ends done. It
  lives while it posts, so the tier's next run starts once it has
  posted. A tip judged by its receipt posts as a dispatched run does.
- **The status's words,** its description cut to the forge's 140 bytes
  at a character's boundary:
  - green, the range cleared:
    `success`, `run N passed`, or `run N passed by receipt`;
  - red, failures left at the tip once rerun: `failure`, `run N
    failed: B blamed, I inherited`, B the distinct failing tests blamed
    on the range's landings, owned or suspected, I the run's other
    failures, inherited; B `many` where a landing's blame is many, and
    I `many` where the run's failures are many and no
    landing's blame is;
  - pending, before a hold of its run: the hold's WHY, `held after N
    runner faults, last: KIND` or `held after M minutes waiting for a
    runner`, posted again at each hold.

  Its link is the judged run's whole part's forge run, never a
  rerun's or a probe's; a receipt's run for a tip judged by its
  receipt; for the pending status, the run part's last forge run, or
  none where none was found.
- **The comments,** on each pull request of each member of a landing in
  the run's range, oldest landing first, then on each member of a red
  landing this run repairs, in the order
  the repairs are found. A member is a change of temper's the landing
  brought, with its pull request, read from the landing log, else from the landing's `Verification` row and the change's row;
  a landing temper did not make has none, nor has one the log no longer
  holds, past `landings_pending`, that no `Verification` row names: its
  verdict posts its status and no comment. A change with no pull
  request is skipped. A comment's first line, TIER the tier's name:
  - `Cleared by TIER run N.` for a landing the verdict blames nothing;
  - `Red: TIER run N blames this landing for X, Y.` for one that owns
    failures, `for many tests` where they are many, and `for many tests;
    its report names X, Y and K more.` where its run's report kept names;
  - `Suspected: TIER run N suspects this landing of X, Y.` under "tell
    all", `of many tests` and `of many tests; its report names
    X, Y and K more.` as above;
  - `Repaired by #M: TIER run N passed the failures blamed on this
    landing.`, M the pull request of the change in the run's range
    that names the red landing, the newest's, or
    `Repaired: TIER run N passed the failures blamed on this landing.`
    where none names it.

  Then, after a blank line, `Run: URL`, the status's link, where there
  is one. Test ids are written whole, in order, while the comment and
  its key fit the forge client's `op_bytes`, then `and K more`; for a many's names, the
  remainder is `and K more`, or, for a report cut at the read's bound,
  `and K more, its report cut at the read's bound` (`and more, …` where
  K is 0), K counting its more too.
- **Keys:** each write a keyed effect of the run's task:
  purpose tag 8, operation 6 for the status, its part 0 for the
  verdict's and, for a pending one, the count of the run's holds so
  far, 1 for the first (a release resets the faults, not
  this count, which the run's posting keeps until its verdict, so
  each hold posts its own); operation 7 for a comment, its
  part the comment's index in the order above, from 0, so that a
  restart posts each at most once.
- **What is posted is kept** on the tier's record from the verdict to
  its last post: what the status says, and each comment's
  pull request and what it says, so a restart posts the rest, with the
  same words under the same keys, whatever its changes have become
  meanwhile.
- **A refused write is left:** a status or a comment the forge refuses
  (a pull request locked or gone, the write refused) is skipped and the
  next posted; it never holds the tier or its task. An uncertain write
  is settled by the forge client, as any is.
- **Nothing is posted** for a run with no verdict: a run of a tier
  following goal branches, a run dropped, or a
  person's hold.
- **`read_ci` reads a logged landing's red**: the host
  tool's `read_ci what=checks` at a commit its repository's landing log
  holds answers the forge's checks, then one row for each
  tier whose entry there is red: its context `temper/verdict/<tier>`,
  failed, its description `TIER run N found this landing red: X, Y.`,
  the ids its entry keeps, owned or suspected alike, or `TIER run N
  found this landing red: many tests; its report names X, Y and K
  more.` for a many with names (`many tests.` with none); its ids
  written whole while the description fits the forge client's
  `op_bytes`, then `and K more`; its
  link the whole execution's that its entry keeps, empty
  where it keeps none, and no job: its run's job attempts are rows of
  their own (below). Any
  caller reads them, not a repair alone. They are kept
  before the forge's own rows within the client's `rows`, after a
  landing repair's gate rows, so that the forge's rows give way first, as they do to the
  gate's. Inherited failures are not the tip's to show: they are the red
  of the landing that first failed them, read at its commit while the
  log keeps it.
- **`read_ci` reads a judged landing's job attempts**: at a
  commit the landing log holds, after the red rows, a row for each job
  attempt the repository's recent tier job attempts keep of the run each of its
  entries names, cleared or red, oldest first, in the entries' order:
  its context `temper/tier/TIER/NAME`, NAME the job's name; passed for
  an outcome `passed` or `skipped`, failed for `failed` or `cancelled`,
  pending for `unfinished`; its description `TIER run N PART, forge run
  NUMBER, attempt A: OUTCOME.`, PART `judged run`, `failed-test rerun`
  or `bisection probe`; its link the forge run's; and its job the
  attempt as `read_ci what=job` takes it: the commit the part tested,
  the API's run id, the job's id and the attempt, so that the answer
  writes its `read_ci what=job` line as for any pinned row. So the
  judged run, its rerun at the same tip and a fault's next attempt read
  apart, each with its own run or attempt. An entry whose run no kept
  attempt names has one row instead, its context `temper/tier/TIER`,
  passed where the entry is cleared and failed where it is red, its
  description `TIER run N: none of its job attempts is kept here
  (judged by receipt, or older than the 128 kept).`, no link and no
  job. They take the rows and bytes the red rows leave, before the
  forge's own rows, which give way first; those that don't fit are
  left out whole, the answer saying how many where the gate's and red
  rows leave room for that count, and leaving it out too where they
  don't. Any caller reads them;
  the gate's rows and every other answer of `read_ci` stay as they
  were.
- **`read_ci what=tests` reads named outcomes**: at a commit the landing log holds, for
  each of its tier entries in order, the outcome of each named test in
  the run's whole part, read from the forge then. Its answer, a line each, ID the
  test as named, in the call's order, each once:
  - `TIER run N, its whole run: forge run NUMBER LINK, run id ID, at
    COMMIT, artifact NAME:`, COMMIT the whole execution's tested commit
    in full; then `passed: ID`, `failed: ID`, `skipped: ID` or `not
    observed: ID` for each test, and, where the read was cut, the line
    `Its artifact was cut at the read's bound: a test past the cut is
    not observed.` after them;
  - where nothing was read, `TIER: no observed result: WHY.`, then `not
    observed: ID` for each test. WHY is `it has not judged this landing
    yet` (verifying); `run N keeps no whole run` (an entry from before
    the whole execution was kept); `it is no longer configured`; `it
    names no JUnit results` (no results artifact, and a `lines`
    report); `the forge no longer has artifact NAME of forge run
    NUMBER, or never had it` (`Error::Missing`); `artifact NAME is no
    JUnit report temper reads`; or `artifact NAME could not be read:
    ERROR`, ERROR as a forge read's refusal names it;
  - at a commit the log doesn't hold, the one line `The landing log
    holds no landing at COMMIT: no tier's outcome is kept for it.`

  Whole lines are kept while they fit the host answer's bound, then
  `K more lines not shown.`; a refused read never holds the others.
  Its reads are admitted as `read_ci`'s others are, on the repository,
  one `Read::Artifact` per entry that names a source, in the entries'
  order; nothing is kept or judged, and no finding or verdict moves.
- **Not CI:** temper reads none of its `temper/verdict/<tier>`
  statuses back as a commit's CI unless the landing branch's rule
  requires one, so a red verdict on
  main's tip holds no landing.

