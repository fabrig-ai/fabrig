Contract: the lines a change writes to claim a finding or revert a claimed fix, and their check as its push is admitted; the agents and people writing commits and pull request bodies, the stock charters' words and the worker's `admit` ask depend on it.

# A change's claims on findings

## 1. A claim

- **Its lines,** each a whole line, a trailing carriage return dropped:
  - `Fixes-finding: N`, N the finding's number in the project of the
    change's repository, in decimal digits alone, as the landing log
    reads it today;
  - `Finding-test: N TEST`, the test of finding N's claim: TEST, after
    one space, the rest of the line, 1 to `forge.tiers.test_id_bytes`
    bytes of UTF-8 with no control character, the test's id as its
    repository's gate and tier reports name it: a JUnit case's
    `classname.name`, or a line of a lines report.
- **Where:** in its pull request's body, the change row's `body` as
  today, and in the trailers of the change's own commits, in each
  member repository it delivers to: the commits its delivered head
  holds that the base of its check doesn't, the merge base of
  `refs/temper/landing` and the head, as a check's base is found. A commit's trailers are its message's last
  paragraph as `temper-protocol-member-message` reads trailers.
- **`Fixes #n`,** in the home alone, names the finding whose issue is n
  once findings have issues; until then it names none.
- **Counted once:** the same finding named twice, in one source or two,
  is one claim; a change claims at most 8, as the landing log keeps
  them.
- **Its test's repository** is the one whose commit holds the
  `Finding-test` line, or the change's for its pull request's body.
- **Judged by its reviewer,** not by a run: whether the test reproduces
  the finding, and whether it failed before the fix, are the review's


## 2. Checked at delivery

- **At the push's admission:** for a change's checked delivery, the worker reads the claim
  lines and the revert lines of the change's own commits in that
  repository and sends them with its `admit` ask; the engine
  judges them with its pull request body's lines before it admits the
  push. A refusal is `unadmitted`, its words below, so the run reads
  `temper did not admit the push to BRANCH: the change's claims: WHY`
  and delivers again once it has fixed them.
- **In this order,** the first that fails refusing:
  1. a `Finding-test` line naming a finding no `Fixes-finding` line of
     the change claims: `Finding-test names finding N, which no
     Fixes-finding line claims`;
  2. more than 8 findings: `a change claims at most 8 findings; this
     one claims K: N1, N2, …`, cut at a number's end to the words'
     bound;
  3. a finding the project doesn't have: `finding P/N does not exist`;
  4. two different tests for one finding, across its commits and its
     body: `finding P/N is named with two tests: A and B`;
  5. a finding proved by `test` whose claim names no test: `finding P/N
     is proved by a test: name it in a line Finding-test: N TEST`;
  6. a test in a repository none of whose gates or tiers lists the
     tests it runs: `finding P/N's test: no gate or
     tier of OWNER/NAME lists the tests it runs`.
- **Admitted,** the change's row keeps the claims, each finding with its
  test where its proof is `test`, and the reverted commits, replacing
  what an earlier delivery's admission kept. A `Finding-test` line for a
  finding proved otherwise is kept on no claim.
- **Not judged:** a save, a job's push and a design delivery send no
  lines, and their admission keeps what the row holds; a worker of the
  previous layout sends none, and the row keeps its body's claims alone,
  as before.
- **Not checked here:** whether the change's head lists the test. A
  test no run lists is sent back after landing.

## 3. A revert ends a claim

- **Read with the claims:** the worker sends, with a delivery's claim
  lines, each commit a commit of the change's own reverts by git's own
  line, `This reverts commit SHA.`, SHA 40 or 64 hexadecimal digits, in
  its message; the row keeps them, at most 16.
- **At the reverting change's landing,** in the decision that records
  it: each
  finding of the project whose current claim's commits hold a reverted
  commit loses its claim. One `claimed` goes back `new` to its owner
  why `its claim was reverted by #M`, M the reverting change's pull
  request (`by change T` with none); one not yet claimed keeps its
  state, with no claim.
- **A closed finding stays closed:** proved or cleared, its failure
  again is filed anew, as a red's is.
- **At its own landing,** into whatever branch: a change that reverts a
  fix means to remove it, and carrying reverts through enclosing
  landings would need a record of them on every branch, which nothing
  else needs.
